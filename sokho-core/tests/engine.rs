use sokho_core::{
    classify_source, parse_winget_search_output, path_contains, sanitize_component,
    select_github_release_asset, sha256_bytes, sha256_file, split_command_args, AnyInstall,
    PackageKind, Scope, SearchOrigin, SokhoEngine, SokhoError, SourceMode,
};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn test_root(name: &str) -> PathBuf {
    let id = COUNTER.fetch_add(1, Ordering::SeqCst);
    let root = std::env::temp_dir().join(format!(
        "sokho-test-{}-{}-{}",
        name,
        std::process::id(),
        id
    ));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    root
}

fn manifest(
    id: &str,
    name: &str,
    version: &str,
    source: &Path,
    executable: &str,
    sha256: &str,
    scopes: Vec<Scope>,
) -> sokho_core::PackageManifest {
    sokho_core::PackageManifest {
        id: id.to_string(),
        name: name.to_string(),
        version: version.to_string(),
        source_url_or_path: source.display().to_string(),
        executable: executable.to_string(),
        sha256: sha256.to_string(),
        allowed_scopes: scopes,
        silent_args: Vec::new(),
        aliases: Vec::new(),
    }
}

fn write_manifest(root: &Path, manifest: &sokho_core::PackageManifest) -> PathBuf {
    let path = root.join("manifest.json");
    fs::write(&path, serde_json::to_string_pretty(manifest).unwrap()).unwrap();
    path
}

fn demo_payload(dir: &Path) -> PathBuf {
    let tools = dir.join("payload").join("bin");
    fs::create_dir_all(&tools).unwrap();
    fs::write(tools.join("hello.exe"), b"fake-binary").unwrap();
    dir.join("payload")
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for byte in data {
        crc ^= *byte as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

fn push_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn push_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

/// ساخت ZIP ساده با روش stored (0) یا deflate (8)
fn make_zip(path: &Path, entries: &[(&str, &[u8], bool)]) {
    let mut body: Vec<u8> = Vec::new();
    let mut central: Vec<u8> = Vec::new();

    for (name, data, deflate) in entries {
        let offset = body.len() as u32;
        let (method, payload): (u16, Vec<u8>) = if *deflate {
            let mut encoder =
                flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
            encoder.write_all(data).unwrap();
            (8, encoder.finish().unwrap())
        } else {
            (0, data.to_vec())
        };
        let crc = crc32(data);

        push_u32(&mut body, 0x0403_4b50);
        push_u16(&mut body, 20);
        push_u16(&mut body, 0);
        push_u16(&mut body, method);
        push_u16(&mut body, 0);
        push_u16(&mut body, 0);
        push_u32(&mut body, crc);
        push_u32(&mut body, payload.len() as u32);
        push_u32(&mut body, data.len() as u32);
        push_u16(&mut body, name.len() as u16);
        push_u16(&mut body, 0);
        body.extend_from_slice(name.as_bytes());
        body.extend_from_slice(&payload);

        push_u32(&mut central, 0x0201_4b50);
        push_u16(&mut central, 20);
        push_u16(&mut central, 20);
        push_u16(&mut central, 0);
        push_u16(&mut central, method);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u32(&mut central, crc);
        push_u32(&mut central, payload.len() as u32);
        push_u32(&mut central, data.len() as u32);
        push_u16(&mut central, name.len() as u16);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u32(&mut central, 0);
        push_u32(&mut central, offset);
        central.extend_from_slice(name.as_bytes());
    }

    let cd_offset = body.len() as u32;
    let count = entries.len() as u16;
    body.extend_from_slice(&central);
    push_u32(&mut body, 0x0605_4b50);
    push_u16(&mut body, 0);
    push_u16(&mut body, 0);
    push_u16(&mut body, count);
    push_u16(&mut body, count);
    push_u32(&mut body, central.len() as u32);
    push_u32(&mut body, cd_offset);
    push_u16(&mut body, 0);

    fs::write(path, body).unwrap();
}

#[test]
fn sha256_matches_known_vectors() {
    assert_eq!(
        sha256_bytes(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256_bytes(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    let long = vec![b'a'; 1000];
    assert_eq!(
        sha256_bytes(&long),
        "41edece42d63e8d9bf515a9ba6932e1c20cbc9f5a5d134645adb5db1b9737ea3"
    );
}

#[test]
fn sha256_file_matches_bytes() {
    let root = test_root("sha-file");
    let file = root.join("data.bin");
    fs::write(&file, b"abc").unwrap();
    assert_eq!(sha256_file(&file).unwrap(), sha256_bytes(b"abc"));
}

#[test]
fn installs_local_directory_and_creates_shim() {
    let root = test_root("dir");
    let engine = SokhoEngine::with_root(&root, Scope::User).unwrap();
    let payload = demo_payload(&root);

    let entry = manifest(
        "test.hello",
        "hello",
        "1.0.0",
        &payload,
        "hello.exe",
        "",
        vec![Scope::User],
    );
    let manifest_path = write_manifest(&root, &entry);
    let installed = engine
        .install(manifest_path.to_str().unwrap(), SourceMode::Local)
        .unwrap();

    assert!(installed.install_dir.join("hello.exe").exists());
    assert!(installed.shim_path.exists());
    let shim = fs::read_to_string(&installed.shim_path).unwrap();
    assert!(shim.contains("hello.exe"));

    let listed = engine.list().unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, "test.hello");
}

#[test]
fn installs_zip_with_stored_and_deflate_entries() {
    let root = test_root("zip");
    let engine = SokhoEngine::with_root(&root, Scope::User).unwrap();
    let zip_path = root.join("hello.zip");
    make_zip(
        &zip_path,
        &[
            ("hello-1.0/hello.exe", b"fake-binary", false),
            ("hello-1.0/README.txt", b"readme text here", true),
        ],
    );

    let entry = manifest(
        "test.ziphello",
        "ziphello",
        "1.0.0",
        &zip_path,
        "hello.exe",
        "",
        vec![],
    );
    let manifest_path = write_manifest(&root, &entry);
    let installed = engine
        .install(manifest_path.to_str().unwrap(), SourceMode::Local)
        .unwrap();

    assert!(installed.install_dir.join("hello.exe").exists());
    assert!(installed
        .install_dir
        .join("hello-1.0")
        .join("hello.exe")
        .exists());
    assert_eq!(
        fs::read_to_string(installed.install_dir.join("hello-1.0").join("README.txt")).unwrap(),
        "readme text here"
    );
}

#[test]
fn rejects_unsafe_zip_path() {
    let root = test_root("zip-slip");
    let engine = SokhoEngine::with_root(&root, Scope::User).unwrap();
    let zip_path = root.join("evil.zip");
    make_zip(&zip_path, &[("../evil.exe", b"evil", false)]);

    let entry = manifest(
        "test.evil",
        "evil",
        "1.0.0",
        &zip_path,
        "evil.exe",
        "",
        vec![],
    );
    let manifest_path = write_manifest(&root, &entry);
    let err = engine
        .install(manifest_path.to_str().unwrap(), SourceMode::Local)
        .unwrap_err();
    assert!(matches!(err, SokhoError::Zip(_)));
    assert!(!root.join("evil.exe").exists());
    assert!(engine.list().unwrap().is_empty());
}

#[test]
fn rejects_wrong_checksum_and_leaves_no_install() {
    let root = test_root("sha");
    let engine = SokhoEngine::with_root(&root, Scope::User).unwrap();
    let payload = demo_payload(&root);

    let entry = manifest(
        "test.bad",
        "bad",
        "1.0.0",
        &payload.join("bin").join("hello.exe"),
        "hello.exe",
        &"00".repeat(32),
        vec![],
    );
    let manifest_path = write_manifest(&root, &entry);

    let err = engine
        .install(manifest_path.to_str().unwrap(), SourceMode::Local)
        .unwrap_err();
    assert!(matches!(err, SokhoError::ChecksumMismatch(..)));
    assert!(engine.list().unwrap().is_empty());
    assert!(!engine.packages_dir().join("test.bad").exists());
}

#[test]
fn accepts_correct_checksum_case_insensitive() {
    let root = test_root("sha-ok");
    let engine = SokhoEngine::with_root(&root, Scope::User).unwrap();
    let payload = demo_payload(&root);
    let exe = payload.join("bin").join("hello.exe");
    let hash = sha256_file(&exe).unwrap();

    let entry = manifest(
        "test.good",
        "good",
        "2.0.0",
        &exe,
        "hello.exe",
        &hash.to_uppercase(),
        vec![],
    );
    let manifest_path = write_manifest(&root, &entry);
    let installed = engine
        .install(manifest_path.to_str().unwrap(), SourceMode::Local)
        .unwrap();
    assert!(installed.install_dir.join("hello.exe").exists());
}

#[test]
fn blocks_scope_not_allowed() {
    let root = test_root("scope");
    let engine = SokhoEngine::with_root(&root, Scope::Machine).unwrap();
    let payload = demo_payload(&root);

    let entry = manifest(
        "test.useronly",
        "useronly",
        "1.0.0",
        &payload,
        "hello.exe",
        "",
        vec![Scope::User],
    );
    let manifest_path = write_manifest(&root, &entry);
    let err = engine
        .install(manifest_path.to_str().unwrap(), SourceMode::Local)
        .unwrap_err();
    assert!(matches!(err, SokhoError::ScopeNotAllowed(..)));
}

#[test]
fn uninstall_removes_files_and_package_folder() {
    let root = test_root("uninstall");
    let engine = SokhoEngine::with_root(&root, Scope::User).unwrap();
    let payload = demo_payload(&root);

    let entry = manifest(
        "test.remove",
        "remove",
        "1.0.0",
        &payload,
        "hello.exe",
        "",
        vec![],
    );
    let manifest_path = write_manifest(&root, &entry);
    let installed = engine
        .install(manifest_path.to_str().unwrap(), SourceMode::Local)
        .unwrap();

    let removed = engine.uninstall("remove").unwrap();
    assert_eq!(removed.id, installed.id);
    assert!(!installed.shim_path.exists());
    assert!(!installed.install_dir.exists());
    assert!(!engine.packages_dir().join("test.remove").exists());
    assert!(engine.list().unwrap().is_empty());
    assert!(matches!(
        engine.uninstall("remove").unwrap_err(),
        SokhoError::NotInstalled(..)
    ));
}

#[test]
fn reinstall_replaces_existing_version() {
    let root = test_root("reinstall");
    let engine = SokhoEngine::with_root(&root, Scope::User).unwrap();
    let payload = demo_payload(&root);

    let entry = manifest("test.re", "re", "1.0.0", &payload, "hello.exe", "", vec![]);
    let manifest_path = write_manifest(&root, &entry);
    engine
        .install(manifest_path.to_str().unwrap(), SourceMode::Local)
        .unwrap();
    engine
        .install(manifest_path.to_str().unwrap(), SourceMode::Local)
        .unwrap();
    assert_eq!(engine.list().unwrap().len(), 1);
}

#[test]
fn missing_source_gives_clear_error() {
    let root = test_root("missing");
    let engine = SokhoEngine::with_root(&root, Scope::User).unwrap();

    let entry = manifest(
        "test.nofile",
        "nofile",
        "1.0.0",
        &root.join("nope.zip"),
        "nope.exe",
        "",
        vec![],
    );
    let manifest_path = write_manifest(&root, &entry);
    let err = engine
        .install(manifest_path.to_str().unwrap(), SourceMode::Local)
        .unwrap_err();
    assert!(matches!(err, SokhoError::InvalidSource(..)));
}

#[test]
fn missing_executable_is_reported() {
    let root = test_root("noexe");
    let engine = SokhoEngine::with_root(&root, Scope::User).unwrap();
    let payload = demo_payload(&root);

    let entry = manifest(
        "test.noexe",
        "noexe",
        "1.0.0",
        &payload,
        "absent.exe",
        "",
        vec![],
    );
    let manifest_path = write_manifest(&root, &entry);
    let err = engine
        .install(manifest_path.to_str().unwrap(), SourceMode::Local)
        .unwrap_err();
    assert!(matches!(err, SokhoError::ExecutableMissing(_)));
    assert!(engine.list().unwrap().is_empty());
}

#[test]
fn corrupted_manifest_is_an_error() {
    let root = test_root("badmanifest");
    let engine = SokhoEngine::with_root(&root, Scope::User).unwrap();
    let path = root.join("bad.json");
    fs::write(&path, "{ not json").unwrap();
    let err = engine
        .install(path.to_str().unwrap(), SourceMode::Local)
        .unwrap_err();
    assert!(matches!(err, SokhoError::Json(_)));
}

#[test]
fn search_matches_name_and_id() {
    let root = test_root("search");
    let engine = SokhoEngine::with_root(&root, Scope::User).unwrap();

    assert!(engine.search("7zip").iter().any(|p| p.id == "sokho.7zip"));
    assert!(engine.search("GIT").iter().any(|p| p.name == "Git"));
    assert!(engine.search("zzz").is_empty());
    assert_eq!(engine.search("").len(), engine.registry_catalog().len());
}

#[test]
fn registry_lookup_by_name_and_id() {
    let root = test_root("registry");
    let engine = SokhoEngine::with_root(&root, Scope::User).unwrap();

    assert!(engine.find_manifest("sokho.7zip").is_some());
    assert!(engine.find_manifest("GIT").is_some());
    assert!(engine.find_manifest("unknown").is_none());
    assert!(matches!(
        engine.install("unknown", SourceMode::Registry).unwrap_err(),
        SokhoError::PackageNotFound(..)
    ));
}

#[test]
fn paths_follow_root() {
    let root = test_root("paths");
    let engine = SokhoEngine::with_root(&root, Scope::Machine).unwrap();

    assert_eq!(engine.root(), root.as_path());
    assert_eq!(engine.packages_dir(), root.join("packages"));
    assert_eq!(engine.shims_dir(), root.join("shims"));
    assert_eq!(engine.downloads_dir(), root.join("downloads"));
    assert_eq!(engine.state_path(), root.join("state.json"));
    assert_eq!(
        engine.is_shims_in_path(),
        path_contains(
            &std::env::var("PATH").unwrap_or_default(),
            &engine.shims_dir()
        )
    );
}

#[test]
fn aliases_resolve_short_names() {
    let root = test_root("aliases");
    let engine = SokhoEngine::with_root(&root, Scope::User).unwrap();

    assert_eq!(engine.find_manifest("7zip").unwrap().id, "sokho.7zip");
    assert_eq!(engine.find_manifest("NPP").unwrap().id, "sokho.notepadpp");
    assert_eq!(engine.find_manifest("chrome").unwrap().id, "sokho.chrome");
    assert_eq!(engine.find_manifest("node").unwrap().id, "sokho.nodejs");
    assert!(engine.search("browser").iter().any(|p| p.id == "sokho.chrome"));
    assert!(engine.find_manifest("no-such-app").is_none());
}

#[test]
fn path_contains_is_case_and_slash_insensitive() {
    let dir = Path::new(r"C:\Tools\Sokho\shims");
    assert!(path_contains(r"C:\Windows;C:\tools\sokho\shims", dir));
    assert!(path_contains(r"C:/Tools/Sokho/shims/", dir));
    assert!(path_contains(r#""C:\Tools\Sokho\shims""#, dir));
    assert!(!path_contains(r"C:\Windows;C:\Other", dir));
    assert!(!path_contains("", dir));
}

#[test]
fn classifies_sources_by_extension() {
    assert_eq!(classify_source("https://x/app.msi?x=1"), PackageKind::Msi);
    assert_eq!(classify_source(r"C:\tmp\setup.exe"), PackageKind::Installer);
    assert_eq!(classify_source("https://x/tool.zip"), PackageKind::Portable);
    assert_eq!(classify_source("https://x/tool.7z"), PackageKind::Archive);
    assert_eq!(classify_source("https://x/tool.tar.gz"), PackageKind::Archive);
    assert_eq!(classify_source("https://x/tool"), PackageKind::Portable);
    assert!(PackageKind::Msi.is_system());
    assert!(PackageKind::Installer.is_system());
    assert!(!PackageKind::Portable.is_system());
}

#[test]
fn sanitizes_names_for_paths() {
    assert_eq!(sanitize_component("My App 1.2!"), "My-App-1.2");
    assert_eq!(sanitize_component("   "), "package");
    assert_eq!(sanitize_component("../../etc"), "etc");
}

#[test]
fn install_any_local_zip_finds_executable() {
    let root = test_root("any-zip");
    let engine = SokhoEngine::with_root(&root, Scope::User).unwrap();
    let zip_path = root.join("tool-1.0.zip");
    make_zip(&zip_path, &[("tool/bin/tool.exe", b"binary", true)]);

    let pkg = engine
        .install_any(&AnyInstall::new(zip_path.display().to_string()))
        .unwrap();

    assert_eq!(pkg.kind, PackageKind::Portable);
    assert_eq!(pkg.name, "tool-1.0");
    assert!(pkg.install_dir.join("tool.exe").exists());
    assert!(pkg.shim_path.exists());
    assert_eq!(engine.list().unwrap().len(), 1);
}

#[test]
fn install_any_copies_unknown_file_without_shim() {
    let root = test_root("any-file");
    let engine = SokhoEngine::with_root(&root, Scope::User).unwrap();
    let file = root.join("notes.txt");
    fs::write(&file, b"hello").unwrap();

    let mut request = AnyInstall::new(file.display().to_string());
    request.name = Some("Notes Pack".to_string());
    let pkg = engine.install_any(&request).unwrap();

    assert_eq!(pkg.name, "Notes Pack");
    assert!(pkg.install_dir.join("notes.txt").exists());
    assert_eq!(
        pkg.shim_path.file_name().unwrap().to_string_lossy(),
        ".sokho-installed"
    );
}

#[test]
fn install_any_checks_sha256() {
    let root = test_root("any-sha");
    let engine = SokhoEngine::with_root(&root, Scope::User).unwrap();
    let file = root.join("data.bin");
    fs::write(&file, b"abc").unwrap();

    let mut bad = AnyInstall::new(file.display().to_string());
    bad.sha256 = Some("00".repeat(32));
    assert!(matches!(
        engine.install_any(&bad).unwrap_err(),
        SokhoError::ChecksumMismatch(..)
    ));

    let mut good = AnyInstall::new(file.display().to_string());
    good.sha256 = Some(sha256_bytes(b"abc"));
    assert!(engine.install_any(&good).is_ok());
}

#[test]
fn install_any_rejects_empty_source() {
    let root = test_root("any-empty");
    let engine = SokhoEngine::with_root(&root, Scope::User).unwrap();
    assert!(matches!(
        engine.install_any(&AnyInstall::new("   ")).unwrap_err(),
        SokhoError::InvalidSource(_)
    ));
}

#[test]
fn install_any_missing_path_is_error() {
    let root = test_root("any-missing");
    let engine = SokhoEngine::with_root(&root, Scope::User).unwrap();
    let missing = root.join("nope.zip");
    assert!(matches!(
        engine.install_any(&AnyInstall::new(missing.display().to_string())).unwrap_err(),
        SokhoError::InvalidSource(_)
    ));
}

#[test]
fn streaming_sha256_handles_large_multiblock_file() {
    let root = test_root("sha-stream");
    let file = root.join("large.bin");
    let data = vec![b'x'; 200_000];
    fs::write(&file, &data).unwrap();
    assert_eq!(sha256_file(&file).unwrap(), sha256_bytes(&data));
}

#[test]
fn upgrade_removes_old_version_and_old_shim() {
    let root = test_root("upgrade");
    let engine = SokhoEngine::with_root(&root, Scope::User).unwrap();

    let dir1 = root.join("p1");
    fs::create_dir_all(&dir1).unwrap();
    fs::write(dir1.join("oldname.exe"), b"v1").unwrap();
    let m1 = write_manifest(
        &root,
        &manifest("test.up", "up", "1.0.0", &dir1, "oldname.exe", "", vec![]),
    );
    let inst1 = engine.install(m1.to_str().unwrap(), SourceMode::Local).unwrap();
    assert!(inst1.install_dir.exists());
    assert!(inst1.shim_path.exists());

    let dir2 = root.join("p2");
    fs::create_dir_all(&dir2).unwrap();
    fs::write(dir2.join("newname.exe"), b"v2").unwrap();
    let m2 = write_manifest(
        &root,
        &manifest("test.up", "up", "2.0.0", &dir2, "newname.exe", "", vec![]),
    );
    let inst2 = engine.install(m2.to_str().unwrap(), SourceMode::Local).unwrap();

    assert!(!inst1.install_dir.exists());
    assert!(!inst1.shim_path.exists());
    assert!(inst2.install_dir.join("newname.exe").exists());
    assert!(inst2.shim_path.exists());
    assert_eq!(engine.list().unwrap().len(), 1);
}

#[test]
fn failed_reinstall_preserves_existing_install() {
    let root = test_root("preserve");
    let engine = SokhoEngine::with_root(&root, Scope::User).unwrap();
    let payload = demo_payload(&root);

    let good = write_manifest(
        &root,
        &manifest("test.keep", "keep", "1.0.0", &payload, "hello.exe", "", vec![]),
    );
    let installed = engine.install(good.to_str().unwrap(), SourceMode::Local).unwrap();

    let broken = write_manifest(
        &root,
        &manifest(
            "test.keep",
            "keep",
            "1.0.0",
            &root.join("missing.zip"),
            "hello.exe",
            "",
            vec![],
        ),
    );
    assert!(engine.install(broken.to_str().unwrap(), SourceMode::Local).is_err());
    assert!(installed.install_dir.join("hello.exe").exists());
    assert_eq!(engine.list().unwrap().len(), 1);
}

#[test]
fn rejects_executable_path_traversal() {
    let root = test_root("exe-traversal");
    let engine = SokhoEngine::with_root(&root, Scope::User).unwrap();
    let payload = demo_payload(&root);
    let m = write_manifest(
        &root,
        &manifest(
            "test.trav",
            "trav",
            "1.0.0",
            &payload,
            "../../evil.exe",
            "",
            vec![],
        ),
    );
    let err = engine.install(m.to_str().unwrap(), SourceMode::Local).unwrap_err();
    assert!(matches!(err, SokhoError::ExecutableMissing(_)));
}

#[test]
fn extracts_extensionless_zip_by_magic_bytes() {
    let root = test_root("magic-zip");
    let engine = SokhoEngine::with_root(&root, Scope::User).unwrap();
    let bin_path = root.join("download_blob");
    make_zip(&bin_path, &[("app/mytool.exe", b"bin", true)]);

    let pkg = engine
        .install_any(&AnyInstall::new(bin_path.display().to_string()))
        .unwrap();
    assert_eq!(pkg.kind, PackageKind::Portable);
    assert!(pkg.install_dir.join("mytool.exe").exists());
    assert!(pkg.shim_path.exists());
}

#[test]
fn skips_uninstaller_and_picks_main_executable() {
    let root = test_root("pick-exe");
    let engine = SokhoEngine::with_root(&root, Scope::User).unwrap();
    let zip_path = root.join("myeditor.zip");
    make_zip(
        &zip_path,
        &[
            ("a_uninstall.exe", b"unins", false),
            ("sub/myeditor.exe", b"editor", false),
        ],
    );

    let mut req = AnyInstall::new(zip_path.display().to_string());
    req.name = Some("myeditor".to_string());
    let pkg = engine.install_any(&req).unwrap();
    assert!(pkg
        .shim_path
        .file_name()
        .unwrap()
        .to_string_lossy()
        .eq_ignore_ascii_case("myeditor.cmd"));
}

#[test]
fn handles_file_url_with_spaces_and_reserved_names() {
    let root = test_root("file-url");
    let engine = SokhoEngine::with_root(&root, Scope::User).unwrap();
    let spaced = root.join("My App Folder");
    fs::create_dir_all(&spaced).unwrap();
    let zip_path = spaced.join("app.zip");
    make_zip(&zip_path, &[("app.exe", b"app", false)]);

    let url = format!(
        "file:///{}",
        zip_path.to_string_lossy().replace('\\', "/").replace(' ', "%20")
    );
    let pkg = engine.install_any(&AnyInstall::new(url)).unwrap();
    assert!(pkg.install_dir.join("app.exe").exists());
    assert_eq!(sanitize_component("CON"), "package");
    assert_eq!(sanitize_component("nul.txt"), "package");
}

#[test]
fn split_command_args_respects_quotes() {
    let parts = split_command_args(r#"/D="C:\Program Files\My App" /VERYSILENT"#);
    assert_eq!(parts, vec![r#"/D=C:\Program Files\My App"#, "/VERYSILENT"]);
}

#[test]
fn install_binary_overwrites_existing_binary() {
    let root = test_root("self-bin");
    let engine = SokhoEngine::with_root(&root, Scope::User).unwrap();
    let src1 = root.join("v1.exe");
    let src2 = root.join("v2.exe");
    fs::write(&src1, b"version1").unwrap();
    fs::write(&src2, b"version2").unwrap();

    let dst1 = engine.install_binary(&src1, "spm.exe").unwrap();
    let dst2 = engine.install_binary(&src2, "spm.exe").unwrap();
    assert_eq!(dst1, dst2);
    assert_eq!(fs::read(&dst2).unwrap(), b"version2");
    assert!(engine.bin_dir().join("sokho.cmd").exists());
}

#[test]
fn parses_winget_and_msstore_search_table() {
    let sample = "\r   - \r   \\ \r\n\
Name             Id                 Version    Match        Source\r\n\
-------------------------------------------------------------------\r\n\
VLC              XPDM1ZW6815MQM     Unknown                 msstore\r\n\
VLC media player VideoLAN.VLC       3.0.24     Moniker: vlc winget\r\n\
Very Long App…   Some.LongApp       1.2.3      Tag: vlc     winget\r\n\
<additional entries truncated due to result limit>\r\n";

    let hits = parse_winget_search_output(sample);
    assert_eq!(hits.len(), 3);
    assert_eq!(hits[0].origin, SearchOrigin::MsStore);
    assert_eq!(hits[0].id, "XPDM1ZW6815MQM");
    assert_eq!(hits[0].install_target, "msstore:XPDM1ZW6815MQM");

    assert_eq!(hits[1].origin, SearchOrigin::Winget);
    assert_eq!(hits[1].id, "VideoLAN.VLC");
    assert_eq!(hits[1].version, "3.0.24");
    assert_eq!(hits[1].install_target, "VideoLAN.VLC");

    assert_eq!(hits[2].id, "Some.LongApp");
}

#[test]
fn selects_best_windows_asset_from_github_release() {
    let assets = vec![
        serde_json::json!({
            "name": "tool-linux-x86_64.tar.gz",
            "browser_download_url": "https://example.com/tool-linux-x86_64.tar.gz"
        }),
        serde_json::json!({
            "name": "tool-windows-x64.zip.sha256",
            "browser_download_url": "https://example.com/tool-windows-x64.zip.sha256"
        }),
        serde_json::json!({
            "name": "tool-windows-arm64.zip",
            "browser_download_url": "https://example.com/tool-windows-arm64.zip"
        }),
        serde_json::json!({
            "name": "tool-windows-x86_64.msi",
            "browser_download_url": "https://example.com/tool-windows-x86_64.msi"
        }),
    ];
    let picked = select_github_release_asset(&assets).unwrap();
    assert_eq!(picked, "https://example.com/tool-windows-x86_64.msi");
}

#[test]
fn offline_search_finds_registry_and_installed_packages() {
    let root = test_root("search-offline");
    let engine = SokhoEngine::with_root(&root, Scope::User).unwrap();
    let payload = demo_payload(&root);
    let m = write_manifest(
        &root,
        &manifest(
            "test.customtool",
            "CustomTool",
            "1.0.0",
            &payload,
            "hello.exe",
            "",
            vec![],
        ),
    );
    engine.install(m.to_str().unwrap(), SourceMode::Local).unwrap();

    let hits = engine.search_sources("customtool", &[SearchOrigin::Installed]);
    assert!(hits.iter().any(|h| h.id == "test.customtool" && !h.installable));

    let reg_hits = engine.search_sources("7zip", SearchOrigin::offline());
    assert!(reg_hits
        .iter()
        .any(|h| h.origin == SearchOrigin::Registry && h.id == "sokho.7zip"));
}

#[test]
fn parses_search_origin_aliases() {
    assert_eq!(SearchOrigin::parse("winget"), Some(SearchOrigin::Winget));
    assert_eq!(SearchOrigin::parse("store"), Some(SearchOrigin::MsStore));
    assert_eq!(SearchOrigin::parse("gh"), Some(SearchOrigin::GitHub));
    assert_eq!(SearchOrigin::parse("chocolatey"), Some(SearchOrigin::Chocolatey));
    assert_eq!(SearchOrigin::parse("unknown"), None);
}
