use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fmt;
use std::fs;
use std::io::{self, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

static TEMP_SEQ: AtomicUsize = AtomicUsize::new(0);

#[derive(Debug)]
pub enum SokhoError {
    Io(std::io::Error),
    Json(serde_json::Error),
    PackageNotFound(String),
    NotInstalled(String, Scope),
    ScopeNotAllowed(Scope, String),
    InvalidSource(String),
    Download(String, String),
    Zip(String),
    Archive(String),
    InstallerFailed(String, i32),
    ChecksumMismatch(String, String, String),
    ExecutableMissing(String),
    PathUnsupported,
    AdminRequired,
}

impl fmt::Display for SokhoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "خطای ورودی/خروجی: {e}"),
            Self::Json(e) => write!(f, "خطای سریال‌سازی JSON: {e}"),
            Self::PackageNotFound(id) => write!(f, "بسته '{id}' یافت نشد"),
            Self::NotInstalled(id, scope) => write!(f, "بسته '{id}' در محدوده {scope:?} نصب نیست"),
            Self::ScopeNotAllowed(scope, id) => {
                write!(f, "اسکوپ {scope:?} برای بسته '{id}' مجاز نیست")
            }
            Self::InvalidSource(src) => {
                write!(f, "منبع بسته '{src}' معتبر نیست (باید فایل، پوشه یا آرشیو باشد)")
            }
            Self::Download(src, err) => write!(f, "دانلود منبع '{src}' ناموفق بود: {err}"),
            Self::Zip(msg) => write!(f, "خطای ZIP: {msg}"),
            Self::Archive(msg) => write!(f, "استخراج آرشیو ناموفق بود: {msg}"),
            Self::InstallerFailed(cmd, code) => {
                write!(f, "اجرای نصب‌کننده '{cmd}' ناموفق بود (کد خروج {code})")
            }
            Self::ChecksumMismatch(id, expected, actual) => write!(
                f,
                "checksum بسته '{id}' مطابقت ندارد: انتظار {expected}، دریافت {actual}"
            ),
            Self::ExecutableMissing(exe) => write!(f, "فایل اجرایی '{exe}' در بسته یافت نشد"),
            Self::PathUnsupported => {
                write!(f, "به‌روزرسانی PATH برای این محدوده در این سیستم پشتیبانی نمی‌شود")
            }
            Self::AdminRequired => write!(
                f,
                "برای این کار دسترسی مدیر لازم است. دستور را با sudo یا در پنجره مدیر اجرا کن"
            ),
        }
    }
}

impl std::error::Error for SokhoError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            Self::Json(e) => Some(e),
            _ => None,
        }
    }
}

impl From<std::io::Error> for SokhoError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

impl From<serde_json::Error> for SokhoError {
    fn from(err: serde_json::Error) -> Self {
        Self::Json(err)
    }
}

pub type Result<T> = std::result::Result<T, SokhoError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Scope {
    User,
    Machine,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SourceMode {
    Registry,
    Local,
}

/// نوع بسته: قابل حمل، نصب‌کننده MSI، نصب‌کننده EXE یا آرشیو
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum PackageKind {
    #[default]
    Portable,
    Msi,
    Installer,
    Archive,
}

impl PackageKind {
    /// بسته‌هایی که نصب‌کننده ویندوز اجرا می‌کنند و شیم ندارند
    pub fn is_system(self) -> bool {
        matches!(self, PackageKind::Msi | PackageKind::Installer)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            PackageKind::Portable => "portable",
            PackageKind::Msi => "msi",
            PackageKind::Installer => "installer",
            PackageKind::Archive => "archive",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    /// آدرس http(s)/file یا مسیر محلی: فایل ZIP، آرشیو، نصب‌کننده، فایل اجرایی یا پوشه
    pub source_url_or_path: String,
    /// نام فایل اجرایی داخل بسته؛ خالی یعنی خودکار پیدا شود
    #[serde(default)]
    pub executable: String,
    /// هش SHA-256 فایل منبع؛ رشته خالی یعنی بررسی انجام نشود
    #[serde(default)]
    pub sha256: String,
    #[serde(default)]
    pub allowed_scopes: Vec<Scope>,
    /// آرگومان‌های نصب بی‌صدا برای فایل‌های exe
    #[serde(default)]
    pub silent_args: Vec<String>,
    /// نام‌های کوتاه برای جستجو و نصب
    #[serde(default)]
    pub aliases: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstalledPackage {
    pub id: String,
    pub name: String,
    pub version: String,
    pub scope: Scope,
    pub source_mode: SourceMode,
    pub install_dir: PathBuf,
    pub shim_path: PathBuf,
    #[serde(default)]
    pub kind: PackageKind,
    /// فرمان حذف برای بسته‌های سیستمی
    #[serde(default)]
    pub uninstall_command: Option<String>,
}

/// درخواست نصب «هر چیزی» از URL یا فایل
#[derive(Debug, Clone)]
pub struct AnyInstall {
    pub source: String,
    pub name: Option<String>,
    pub executable: Option<String>,
    pub sha256: Option<String>,
    pub silent: bool,
    pub args: Vec<String>,
}

impl AnyInstall {
    pub fn new(source: impl Into<String>) -> Self {
        Self {
            source: source.into(),
            name: None,
            executable: None,
            sha256: None,
            silent: true,
            args: Vec::new(),
        }
    }
}

/// منبعی که نتیجه جستجو از آن پیدا شده است
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SearchOrigin {
    Registry,
    Winget,
    MsStore,
    Scoop,
    Chocolatey,
    GitHub,
    Installed,
    Local,
}

impl SearchOrigin {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Registry => "registry",
            Self::Winget => "winget",
            Self::MsStore => "msstore",
            Self::Scoop => "scoop",
            Self::Chocolatey => "choco",
            Self::GitHub => "github",
            Self::Installed => "installed",
            Self::Local => "local",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "registry" | "spm" | "sokho" => Some(Self::Registry),
            "winget" => Some(Self::Winget),
            "msstore" | "store" => Some(Self::MsStore),
            "scoop" => Some(Self::Scoop),
            "choco" | "chocolatey" => Some(Self::Chocolatey),
            "github" | "gh" => Some(Self::GitHub),
            "installed" => Some(Self::Installed),
            "local" | "path" | "disk" => Some(Self::Local),
            _ => None,
        }
    }

    pub fn all() -> &'static [Self] {
        &[
            Self::Registry,
            Self::Winget,
            Self::MsStore,
            Self::Scoop,
            Self::Chocolatey,
            Self::GitHub,
            Self::Installed,
            Self::Local,
        ]
    }

    pub fn offline() -> &'static [Self] {
        &[Self::Registry, Self::Installed, Self::Local]
    }
}

/// یک نتیجه واحد از جستجوی همه‌جانبه در منابع مختلف
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchHit {
    pub id: String,
    pub name: String,
    pub version: String,
    pub origin: SearchOrigin,
    pub source_detail: String,
    pub summary: String,
    pub install_target: String,
    pub installable: bool,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct StateFile {
    #[serde(default)]
    packages: HashMap<String, InstalledPackage>,
}

/// ریشه پیش‌فرض هر محدوده نصب
pub fn default_root(scope: Scope) -> PathBuf {
    match scope {
        Scope::User => {
            let base = std::env::var_os("LOCALAPPDATA")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(r"C:\Users\Default\AppData\Local"));
            base.join("Sokho")
        }
        Scope::Machine => {
            let base = std::env::var_os("ProgramData")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
            base.join("Sokho")
        }
    }
}

#[derive(Debug, Clone)]
pub struct SokhoEngine {
    scope: Scope,
    root: PathBuf,
}

struct DownloadResult {
    path: PathBuf,
    detected_name: Option<String>,
}

struct TempFileGuard(Option<PathBuf>);

impl TempFileGuard {
    fn new(path: Option<PathBuf>) -> Self {
        Self(path)
    }

    fn clear(&mut self) {
        if let Some(path) = self.0.take() {
            let _ = fs::remove_file(path);
        }
    }
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        self.clear();
    }
}

impl SokhoEngine {
    /// ریشه از متغیر محیطی SOKHO_ROOT خوانده می‌شود، وگرنه مسیر پیش‌فرض محدوده
    pub fn new(scope: Scope) -> Result<Self> {
        let root = std::env::var_os("SOKHO_ROOT")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| default_root(scope));
        Self::with_root(root, scope)
    }

    /// ساخت موتور با ریشه دلخواه (برای تست و نصب قابل حمل)
    pub fn with_root(root: impl Into<PathBuf>, scope: Scope) -> Result<Self> {
        let engine = Self {
            scope,
            root: root.into(),
        };
        fs::create_dir_all(engine.packages_dir())?;
        fs::create_dir_all(engine.shims_dir())?;
        fs::create_dir_all(engine.downloads_dir())?;
        Ok(engine)
    }

    pub fn scope(&self) -> Scope {
        self.scope
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn packages_dir(&self) -> PathBuf {
        self.root.join("packages")
    }

    pub fn shims_dir(&self) -> PathBuf {
        self.root.join("shims")
    }

    pub fn downloads_dir(&self) -> PathBuf {
        self.root.join("downloads")
    }

    pub fn state_path(&self) -> PathBuf {
        self.root.join("state.json")
    }

    /// پوشه bin ابزار SOKHO
    pub fn bin_dir(&self) -> PathBuf {
        self.root.join("bin")
    }

    fn load_state(&self) -> Result<StateFile> {
        let path = self.state_path();
        if !path.exists() {
            return Ok(StateFile::default());
        }
        let content = fs::read_to_string(path)?;
        if content.trim().is_empty() {
            return Ok(StateFile::default());
        }
        Ok(serde_json::from_str(&content)?)
    }

    fn save_state(&self, state: &StateFile) -> Result<()> {
        let path = self.state_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let content = serde_json::to_string_pretty(state)?;
        let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let tmp = path.with_file_name(format!("state.json.tmp.{}.{seq}", std::process::id()));
        fs::write(&tmp, &content)?;
        if fs::rename(&tmp, &path).is_err() {
            fs::write(&path, &content)?;
            let _ = fs::remove_file(&tmp);
        }
        Ok(())
    }

    /// پاک‌سازی کش دانلودها و بازگرداندن تعداد فایل‌های پاک‌شده
    pub fn clean_downloads(&self) -> Result<usize> {
        let dir = self.downloads_dir();
        if !dir.exists() {
            return Ok(0);
        }
        let mut removed = 0;
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_file() && fs::remove_file(&path).is_ok() {
                removed += 1;
            }
        }
        Ok(removed)
    }

    /// بسته‌های نمونه داخلی با آدرس‌های واقعی
    pub fn builtin_catalog(&self) -> Vec<PackageManifest> {
        fn entry(
            id: &str,
            name: &str,
            version: &str,
            url: &str,
            aliases: &[&str],
            silent_args: &[&str],
        ) -> PackageManifest {
            PackageManifest {
                id: id.to_string(),
                name: name.to_string(),
                version: version.to_string(),
                source_url_or_path: url.to_string(),
                executable: String::new(),
                sha256: String::new(),
                allowed_scopes: vec![Scope::User, Scope::Machine],
                silent_args: silent_args.iter().map(|a| a.to_string()).collect(),
                aliases: aliases.iter().map(|a| a.to_string()).collect(),
            }
        }

        vec![
            entry(
                "sokho.7zip",
                "7-Zip",
                "24.08",
                "https://www.7-zip.org/a/7z2408-x64.msi",
                &["7zip", "7z", "sevenzip"],
                &[],
            ),
            entry(
                "sokho.notepadpp",
                "Notepad++",
                "8.6.9",
                "https://github.com/notepad-plus-plus/notepad-plus-plus/releases/download/v8.6.9/npp.8.6.9.Installer.x64.exe",
                &["npp", "notepad"],
                &["/S"],
            ),
            entry(
                "sokho.git",
                "Git",
                "2.46.0",
                "https://github.com/git-for-windows/git/releases/download/v2.46.0.windows.1/Git-2.46.0-64-bit.exe",
                &["git", "git-bash"],
                &["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"],
            ),
            entry(
                "sokho.chrome",
                "Google Chrome",
                "latest",
                "https://dl.google.com/chrome/install/latest/chrome_installer.exe",
                &["chrome", "browser"],
                &["/silent", "/install"],
            ),
            entry(
                "sokho.nodejs",
                "Node.js",
                "20.18.0",
                "https://nodejs.org/dist/v20.18.0/node-v20.18.0-x64.msi",
                &["node", "nodejs", "npm"],
                &[],
            ),
            entry(
                "sokho.vscode",
                "VS Code",
                "latest",
                "https://update.code.visualstudio.com/latest/win32-x64-user/stable",
                &["vscode", "code"],
                &["/VERYSILENT", "/NORESTART", "/MERGETASKS=!runcode"],
            ),
        ]
    }

    /// لیست بسته‌ها: کاتالوگ داخلی + فایل رجیستری بیرونی (رجیستری بیرونی در صورت هم‌نامی جایگزین می‌شود)
    pub fn registry_catalog(&self) -> Vec<PackageManifest> {
        let mut items = self.builtin_catalog();
        if let Ok(extra) = self.external_catalog() {
            for pkg in extra {
                if let Some(pos) = items.iter().position(|x| x.id.eq_ignore_ascii_case(&pkg.id)) {
                    items[pos] = pkg;
                } else {
                    items.push(pkg);
                }
            }
        }
        items
    }

    /// خواندن رجیستری بیرونی از فایل یا URL (فرمت: آرایه مانیفست JSON)
    pub fn external_catalog(&self) -> Result<Vec<PackageManifest>> {
        let Some(source) = std::env::var_os("SOKHO_REGISTRY") else {
            return Ok(Vec::new());
        };
        let source = source.to_string_lossy().trim().to_string();
        if source.is_empty() {
            return Ok(Vec::new());
        }
        let text = if is_http_url(&source) {
            let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
            let stem = format!("registry-{}-{seq}.json", std::process::id());
            let dl = self.download_with_meta(&source, &stem)?;
            let _guard = TempFileGuard::new(Some(dl.path.clone()));
            fs::read_to_string(&dl.path)?
        } else if let Some(rest) = strip_file_scheme(&source) {
            fs::read_to_string(file_url_to_path(rest))?
        } else {
            fs::read_to_string(PathBuf::from(&source))?
        };
        Ok(serde_json::from_str(&text)?)
    }

    pub fn search(&self, query: &str) -> Vec<PackageManifest> {
        Self::filter_catalog(&self.registry_catalog(), query)
    }

    /// جستجوی موازی در همه منابع (رجیستری، winget/msstore، scoop، chocolatey، گیت‌هاب، نصب‌شده‌ها و سیستم محلی)
    pub fn search_everywhere(&self, query: &str) -> Vec<SearchHit> {
        self.search_sources(query, SearchOrigin::all())
    }

    /// جستجو در زیرمجموعه مشخصی از منابع به‌صورت موازی
    pub fn search_sources(&self, query: &str, origins: &[SearchOrigin]) -> Vec<SearchHit> {
        let q = query.trim();
        let wanted: HashSet<SearchOrigin> = origins.iter().copied().collect();
        if wanted.is_empty() {
            return Vec::new();
        }

        // اگر عبارت خالی است فقط منابع فوری محلی را برمی‌گردانیم
        if q.is_empty() {
            let mut hits = Vec::new();
            if wanted.contains(&SearchOrigin::Registry) {
                hits.extend(self.search_registry_hits(""));
            }
            if wanted.contains(&SearchOrigin::Installed) {
                hits.extend(self.search_installed_hits(""));
            }
            rank_search_hits(&mut hits, "");
            return hits;
        }

        let want_winget =
            wanted.contains(&SearchOrigin::Winget) || wanted.contains(&SearchOrigin::MsStore);
        let want_registry = wanted.contains(&SearchOrigin::Registry);
        let want_scoop = wanted.contains(&SearchOrigin::Scoop);
        let want_choco = wanted.contains(&SearchOrigin::Chocolatey);
        let want_github = wanted.contains(&SearchOrigin::GitHub);
        let want_installed = wanted.contains(&SearchOrigin::Installed);
        let want_local = wanted.contains(&SearchOrigin::Local);

        let mut hits = std::thread::scope(|s| {
            let h_reg = want_registry.then(|| s.spawn(|| self.search_registry_hits(q)));
            let h_wg = want_winget.then(|| {
                s.spawn(|| {
                    search_winget_hits(q)
                        .into_iter()
                        .filter(|h| wanted.contains(&h.origin))
                        .collect::<Vec<_>>()
                })
            });
            let h_scoop = want_scoop.then(|| s.spawn(|| self.search_scoop_hits(q)));
            let h_choco = want_choco.then(|| s.spawn(|| search_choco_hits(q)));
            let h_gh = want_github.then(|| s.spawn(|| search_github_hits(q)));
            let h_inst = want_installed.then(|| s.spawn(|| self.search_installed_hits(q)));
            let h_loc = want_local.then(|| s.spawn(|| search_local_hits(q)));

            let mut all = Vec::new();
            for handle in [h_reg, h_wg, h_scoop, h_choco, h_gh, h_inst, h_loc]
                .into_iter()
                .flatten()
            {
                if let Ok(part) = handle.join() {
                    all.extend(part);
                }
            }
            all
        });

        rank_search_hits(&mut hits, q);
        hits
    }

    fn search_registry_hits(&self, query: &str) -> Vec<SearchHit> {
        self.search(query)
            .into_iter()
            .map(|p| SearchHit {
                install_target: p.id.clone(),
                source_detail: "sokho".to_string(),
                summary: if p.aliases.is_empty() {
                    p.source_url_or_path
                } else {
                    format!("aliases: {}", p.aliases.join(", "))
                },
                id: p.id,
                name: p.name,
                version: p.version,
                origin: SearchOrigin::Registry,
                installable: true,
            })
            .collect()
    }

    fn search_installed_hits(&self, query: &str) -> Vec<SearchHit> {
        let q = query.trim().to_ascii_lowercase();
        let mut out = Vec::new();
        let mut seen = HashSet::new();

        if let Ok(spm_list) = self.list() {
            for item in spm_list {
                let hay_name = item.name.to_ascii_lowercase();
                let hay_id = item.id.to_ascii_lowercase();
                if q.is_empty() || hay_name.contains(&q) || hay_id.contains(&q) {
                    seen.insert(hay_name);
                    out.push(SearchHit {
                        id: item.id,
                        name: item.name,
                        version: item.version,
                        origin: SearchOrigin::Installed,
                        source_detail: format!("spm/{:?}", item.scope).to_lowercase(),
                        summary: item.install_dir.display().to_string(),
                        install_target: String::new(),
                        installable: false,
                    });
                }
            }
        }

        for app in list_windows_installed_apps() {
            let name_l = app.display_name.to_ascii_lowercase();
            if q.is_empty() || name_l.contains(&q) {
                if !seen.insert(name_l) {
                    continue;
                }
                let summary = if !app.install_location.is_empty() {
                    app.install_location
                } else {
                    app.uninstall_cmd
                };
                out.push(SearchHit {
                    id: app.key_name,
                    name: app.display_name,
                    version: if app.version.is_empty() {
                        "-".to_string()
                    } else {
                        app.version
                    },
                    origin: SearchOrigin::Installed,
                    source_detail: "windows".to_string(),
                    summary,
                    install_target: String::new(),
                    installable: false,
                });
            }
        }
        out.truncate(20);
        out
    }

    fn search_scoop_hits(&self, query: &str) -> Vec<SearchHit> {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        let slug = scoop_slug(query);
        let q_l = query.trim().to_ascii_lowercase();

        let (local_hits, direct_hits, main_names, extras_names) = std::thread::scope(|s| {
            let h_local = s.spawn(|| search_local_scoop_cli(query).unwrap_or_default());
            let h_main_probe = s.spawn(|| probe_scoop_bucket("Main", &slug));
            let h_extras_probe = s.spawn(|| probe_scoop_bucket("Extras", &slug));
            let h_nonp_probe = s.spawn(|| probe_scoop_bucket("Nonportable", &slug));
            let h_main_idx = s.spawn(|| self.load_or_refresh_scoop_index("Main"));
            let h_extras_idx = s.spawn(|| self.load_or_refresh_scoop_index("Extras"));

            let mut direct = Vec::new();
            for h in [h_main_probe, h_extras_probe, h_nonp_probe] {
                if let Ok(Some(hit)) = h.join() {
                    direct.push(hit);
                }
            }
            (
                h_local.join().unwrap_or_default(),
                direct,
                h_main_idx.join().unwrap_or_default(),
                h_extras_idx.join().unwrap_or_default(),
            )
        });

        for h in local_hits.into_iter().chain(direct_hits) {
            if seen.insert(h.install_target.to_ascii_lowercase()) {
                out.push(h);
            }
        }

        for (bucket, names) in [("Main", main_names), ("Extras", extras_names)] {
            for name in names {
                if out.len() >= 20 {
                    return out;
                }
                if name.to_ascii_lowercase().contains(&q_l) {
                    let target = format!("scoop:{bucket}/{name}");
                    if !seen.insert(target.to_ascii_lowercase()) {
                        continue;
                    }
                    out.push(SearchHit {
                        id: format!("{bucket}/{name}"),
                        name,
                        version: "latest".to_string(),
                        origin: SearchOrigin::Scoop,
                        source_detail: format!("scoop/{}", bucket.to_ascii_lowercase()),
                        summary: format!("Scoop {bucket} bucket"),
                        install_target: target,
                        installable: true,
                    });
                }
            }
        }
        out
    }

    fn load_or_refresh_scoop_index(&self, bucket: &str) -> Vec<String> {
        let cache_dir = self.downloads_dir().join("cache");
        let cache_file = cache_dir.join(format!("scoop-{}.txt", bucket.to_ascii_lowercase()));

        let fresh = fs::metadata(&cache_file)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| SystemTime::now().duration_since(t).ok())
            .map(|age| age < Duration::from_secs(24 * 3600))
            .unwrap_or(false);

        if fresh {
            if let Ok(text) = fs::read_to_string(&cache_file) {
                return text
                    .lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .map(|l| l.to_string())
                    .collect();
            }
        }

        if let Some(names) = fetch_scoop_bucket_names(bucket) {
            let _ = fs::create_dir_all(&cache_dir);
            let _ = fs::write(&cache_file, names.join("\n"));
            return names;
        }

        // اگر دانلود تازه ممکن نبود ولی کش قدیمی وجود داشت، همان را برگردان
        if let Ok(text) = fs::read_to_string(&cache_file) {
            return text
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(|l| l.to_string())
                .collect();
        }
        Vec::new()
    }

    /// فیلتر کردن کاتالوگ موجود بدون بارگذاری مجدد رجیستری
    pub fn filter_catalog(catalog: &[PackageManifest], query: &str) -> Vec<PackageManifest> {
        let q = query.trim().to_lowercase();
        let mut items: Vec<PackageManifest> = catalog
            .iter()
            .filter(|p| {
                q.is_empty()
                    || p.id.to_lowercase().contains(&q)
                    || p.name.to_lowercase().contains(&q)
                    || p.aliases.iter().any(|a| a.to_lowercase().contains(&q))
            })
            .cloned()
            .collect();
        items.sort_by(|a, b| a.name.cmp(&b.name));
        items
    }

    pub fn load_manifest_from_file(&self, manifest_path: &Path) -> Result<PackageManifest> {
        let raw = fs::read_to_string(manifest_path)?;
        Ok(serde_json::from_str(&raw)?)
    }

    pub fn find_manifest(&self, target: &str) -> Option<PackageManifest> {
        let target = target.trim();
        self.registry_catalog().into_iter().find(|p| {
            p.id.eq_ignore_ascii_case(target)
                || p.name.eq_ignore_ascii_case(target)
                || p.aliases
                    .iter()
                    .any(|alias| alias.eq_ignore_ascii_case(target))
        })
    }

    /// نصب بسته از رجیستری (شناسه/نام) یا مانیفست محلی
    pub fn install(&self, target: &str, mode: SourceMode) -> Result<InstalledPackage> {
        let manifest = match mode {
            SourceMode::Registry => self
                .find_manifest(target)
                .ok_or_else(|| SokhoError::PackageNotFound(target.to_string()))?,
            SourceMode::Local => self.load_manifest_from_file(Path::new(target))?,
        };
        self.install_manifest(manifest, mode, false)
    }

    /// نصب هر چیزی: URL یا فایل exe/msi/zip/7z/tar یا هر فایل دیگر
    pub fn install_any(&self, request: &AnyInstall) -> Result<InstalledPackage> {
        let source = request.source.trim().to_string();
        if source.is_empty() {
            return Err(SokhoError::InvalidSource(source));
        }
        let remote = is_remote(&source);
        let file_name = source_file_name(&source);
        let display_name = request
            .name
            .clone()
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| stem_of(&file_name));
        let id = format!(
            "sokho.any.{}",
            sanitize_component(&display_name).to_lowercase()
        );
        let manifest = PackageManifest {
            id,
            name: display_name,
            version: "latest".to_string(),
            source_url_or_path: source,
            executable: request.executable.clone().unwrap_or_default(),
            sha256: request.sha256.clone().unwrap_or_default(),
            allowed_scopes: vec![self.scope],
            silent_args: request.args.clone(),
            aliases: Vec::new(),
        };
        let mode = if remote {
            SourceMode::Registry
        } else {
            SourceMode::Local
        };
        self.install_manifest(manifest, mode, !request.silent)
    }

    fn install_manifest(
        &self,
        manifest: PackageManifest,
        mode: SourceMode,
        interactive: bool,
    ) -> Result<InstalledPackage> {
        if !manifest.allowed_scopes.is_empty() && !manifest.allowed_scopes.contains(&self.scope) {
            return Err(SokhoError::ScopeNotAllowed(self.scope, manifest.id));
        }

        let explicit_exe = manifest.executable.trim().to_string();
        if !explicit_exe.is_empty() && safe_zip_relative(&explicit_exe).is_none() {
            return Err(SokhoError::ExecutableMissing(explicit_exe));
        }

        let source = manifest.source_url_or_path.trim().to_string();
        if source.is_empty() {
            return Err(SokhoError::InvalidSource(source));
        }

        // 1) دریافت/تعیین مسیر محلی منبع (پیش از حذف نصب فعلی در صورت خرابی دانلود)
        let mut download_guard = TempFileGuard::new(None);
        let (source_path, resolved_name) = if is_http_url(&source) {
            let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
            let stem = format!(
                "{}-{}-{seq}-{}",
                sanitize_component(&manifest.id),
                sanitize_component(&manifest.version),
                source_file_name(&source)
            );
            let dl = self.download_with_meta(&source, &stem)?;
            let path = dl.path.clone();
            download_guard = TempFileGuard::new(Some(path.clone()));
            let name = dl
                .detected_name
                .unwrap_or_else(|| source_file_name(&source));
            (path, name)
        } else {
            let path = if let Some(rest) = strip_file_scheme(&source) {
                file_url_to_path(rest)
            } else {
                PathBuf::from(&source)
            };
            if !path.exists() {
                return Err(SokhoError::InvalidSource(source));
            }
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .map(sanitize_component)
                .unwrap_or_else(|| source_file_name(&source));
            (path, name)
        };

        // 2) بررسی هش پیش از هر تغییری در نصب قبلی (برای فایل‌ها)
        if source_path.is_file() {
            verify_file_hash(&manifest.id, &manifest.sha256, &source_path)?;
        }

        // 3) تشخیص نوع واقعی بسته (پسوند + هدر دانلود + بایت‌های جادویی)
        let (kind, effective_name) = if !explicit_exe.is_empty() {
            (PackageKind::Portable, resolved_name)
        } else {
            detect_effective_kind(&source_path, &resolved_name)
        };

        let id_dir = sanitize_component(&manifest.id);
        let ver_dir = sanitize_component(&manifest.version);
        let install_dir = self.packages_dir().join(&id_dir).join(&ver_dir);
        let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let staging_dir = self
            .packages_dir()
            .join(format!(".staging-{}-{seq}", std::process::id()));
        if staging_dir.exists() {
            let _ = fs::remove_dir_all(&staging_dir);
        }
        fs::create_dir_all(&staging_dir)?;

        let mut uninstall_command: Option<String> = None;
        let mut keep_installer_file = false;

        let stage_res = (|| -> Result<Option<PathBuf>> {
            if kind.is_system() {
                if !source_path.is_file() {
                    return Err(SokhoError::InvalidSource(source.clone()));
                }
                let staged_installer = staging_dir.join(&effective_name);
                fs::copy(&source_path, &staged_installer)?;

                let ext = extension_of(&effective_name);
                if matches!(ext.as_str(), "msix" | "appx" | "msixbundle" | "appxbundle") {
                    install_appx(&staged_installer)?;
                } else if ext == "msu" {
                    let mut args = vec![win_path(&staged_installer)];
                    if !interactive {
                        args.push("/quiet".to_string());
                        args.push("/norestart".to_string());
                    }
                    run_program("wusa.exe", &args)?;
                } else if kind == PackageKind::Msi {
                    // msiexec نیاز به مسیر نهایی برای دستور حذف دارد
                    keep_installer_file = true;
                    let final_installer = install_dir.join(&effective_name);
                    let args = msi_install_args(&staged_installer, interactive);
                    run_program("msiexec", &args)?;
                    uninstall_command = Some(format!(
                        "msiexec /x \"{}\" /qn /norestart",
                        win_path(&final_installer)
                    ));
                } else {
                    let before = snapshot_uninstall_entries(self.scope);
                    let args = if interactive {
                        Vec::new()
                    } else if !manifest.silent_args.is_empty() {
                        manifest.silent_args.clone()
                    } else {
                        vec!["/S".to_string()]
                    };
                    run_program(&win_path(&staged_installer), &args)?;
                    uninstall_command =
                        detect_new_uninstall_command(self.scope, &before, &manifest.name);
                }

                if !keep_installer_file {
                    let _ = fs::remove_file(&staged_installer);
                }
                Ok(None)
            } else {
                place_local_source(&source_path, &effective_name, &staging_dir)?;
                if explicit_exe.is_empty() {
                    if let Some((_name, original_path)) =
                        adopt_executable(&staging_dir, &manifest.name)?
                    {
                        return Ok(Some(original_path));
                    }
                    return Ok(None);
                }
                let rel_exe = safe_zip_relative(&explicit_exe)
                    .ok_or_else(|| SokhoError::ExecutableMissing(explicit_exe.clone()))?;
                let direct_path = staging_dir.join(&rel_exe);
                if direct_path.exists() {
                    return Ok(Some(direct_path));
                }
                let target_name = rel_exe
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(&explicit_exe);
                match find_file_recursive(&staging_dir, target_name) {
                    Some(found) => {
                        if let Some(parent) = direct_path.parent() {
                            fs::create_dir_all(parent)?;
                        }
                        link_or_copy(&found, &direct_path)?;
                        Ok(Some(found))
                    }
                    None => Err(SokhoError::ExecutableMissing(explicit_exe)),
                }
            }
        })();

        // فایل دانلود شده از downloads/ دیگر لازم نیست
        download_guard.clear();

        let staged_exe_target = match stage_res {
            Ok(target) => target,
            Err(err) => {
                let _ = fs::remove_dir_all(&staging_dir);
                return Err(err);
            }
        };

        // ثبت نشانگر نصب در پوشه استیج پیش از انتقال نهایی
        let marker_name = ".sokho-installed";
        fs::write(staging_dir.join(marker_name), b"sokho package marker")?;

        // جابجایی اتمیک از staging به install_dir
        if install_dir.exists() {
            fs::remove_dir_all(&install_dir)?;
        }
        if let Some(parent) = install_dir.parent() {
            fs::create_dir_all(parent)?;
        }
        if fs::rename(&staging_dir, &install_dir).is_err() {
            copy_dir_all(&staging_dir, &install_dir)?;
            let _ = fs::remove_dir_all(&staging_dir);
        }

        let mut shim_path = install_dir.join(marker_name);
        if let Some(staged_exe) = staged_exe_target {
            let rel_inside = staged_exe
                .strip_prefix(&staging_dir)
                .unwrap_or(Path::new(
                    staged_exe
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("app.exe"),
                ));
            let final_exe_path = install_dir.join(rel_inside);
            let shim_name = final_exe_path
                .file_stem()
                .and_then(|s| s.to_str())
                .filter(|s| !s.is_empty())
                .unwrap_or(&manifest.name);
            shim_path = self
                .shims_dir()
                .join(format!("{}.cmd", sanitize_component(shim_name)));
            let ext = extension_of(&final_exe_path.to_string_lossy());
            let shim_script = if matches!(ext.as_str(), "cmd" | "bat") {
                format!("@echo off\r\ncall \"{}\" %*\r\n", win_path(&final_exe_path))
            } else {
                format!("@echo off\r\n\"{}\" %*\r\n", win_path(&final_exe_path))
            };
            fs::write(&shim_path, shim_script)?;
        }

        let record = InstalledPackage {
            id: manifest.id.clone(),
            name: manifest.name,
            version: manifest.version,
            scope: self.scope,
            source_mode: mode,
            install_dir: install_dir.clone(),
            shim_path: shim_path.clone(),
            kind,
            uninstall_command,
        };

        let mut state = self.load_state()?;
        let previous = state.packages.insert(record.id.clone(), record.clone());
        self.save_state(&state)?;

        // پاک‌سازی نسخه قبلی اگر مسیر یا شیم تغییر کرده باشد
        if let Some(old) = previous {
            if old.shim_path != shim_path
                && old.shim_path.file_name().and_then(|n| n.to_str()) != Some(marker_name)
                && old.shim_path.exists()
            {
                let _ = fs::remove_file(&old.shim_path);
            }
            if old.install_dir != install_dir && old.install_dir.exists() {
                self.remove_package_dir(&old.install_dir);
            }
        }

        Ok(record)
    }

    /// پاک کردن پوشه نصب و پوشه شناسه بسته اگر خالی شد
    fn remove_package_dir(&self, install_dir: &Path) {
        let _ = fs::remove_dir_all(install_dir);
        if let Some(parent) = install_dir.parent() {
            if let Ok(mut entries) = fs::read_dir(parent) {
                if entries.next().is_none() {
                    let _ = fs::remove_dir(parent);
                }
            }
        }
    }

    /// دانلود فایل با curl (همراه با خواندن هدر و URL نهایی) و در صورت نبودن، با PowerShell
    pub fn download_file(&self, source: &str, cache_stem: &str) -> Result<PathBuf> {
        Ok(self.download_with_meta(source, cache_stem)?.path)
    }

    fn download_with_meta(&self, source: &str, cache_stem: &str) -> Result<DownloadResult> {
        fs::create_dir_all(self.downloads_dir())?;
        let target = self.downloads_dir().join(sanitize_component(cache_stem));
        let headers_path = target.with_file_name(format!(
            "{}.headers",
            target.file_name().and_then(|n| n.to_str()).unwrap_or("dl")
        ));
        let _ = fs::remove_file(&target);
        let _ = fs::remove_file(&headers_path);
        let _hdr_guard = TempFileGuard::new(Some(headers_path.clone()));

        let curl_error = match Command::new("curl")
            .arg("-fsSL")
            .arg("--retry")
            .arg("2")
            .arg("-D")
            .arg(&headers_path)
            .arg("-w")
            .arg("%{url_effective}")
            .arg("-o")
            .arg(&target)
            .arg(source)
            .output()
        {
            Ok(out) if out.status.success() && target.exists() => {
                let effective_url = String::from_utf8_lossy(&out.stdout).trim().to_string();
                let headers = fs::read_to_string(&headers_path).unwrap_or_default();
                let detected_name = filename_from_headers(&headers).or_else(|| {
                    if effective_url.is_empty() {
                        None
                    } else {
                        Some(source_file_name(&effective_url))
                    }
                });
                return Ok(DownloadResult {
                    path: target,
                    detected_name,
                });
            }
            Ok(out) => String::from_utf8_lossy(&out.stderr).trim().to_string(),
            Err(e) => format!("اجرای curl ناموفق بود: {e}"),
        };

        let script = format!(
            "$ProgressPreference = 'SilentlyContinue'; Invoke-WebRequest -Uri '{}' -OutFile '{}' -UseBasicParsing",
            escape_single_quotes(source),
            escape_single_quotes(&target.display().to_string())
        );
        let status = Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .status();
        match status {
            Ok(s) if s.success() && target.exists() => Ok(DownloadResult {
                path: target,
                detected_name: None,
            }),
            Ok(s) => Err(SokhoError::Download(
                source.to_string(),
                format!(
                    "curl: {curl_error} | powershell code: {}",
                    s.code().unwrap_or(-1)
                ),
            )),
            Err(e) => Err(SokhoError::Download(
                source.to_string(),
                format!("curl: {curl_error} | powershell: {e}"),
            )),
        }
    }

    /// نصب هر برنامه با winget (وقتی در رجیستری SOKHO نیست)
    pub fn install_via_winget(&self, package: &str) -> Result<InstalledPackage> {
        self.install_via_winget_with_source(package, None)
    }

    /// نصب از winget با امکان تعیین منبع (مثلاً winget یا msstore)
    pub fn install_via_winget_with_source(
        &self,
        package: &str,
        source: Option<&str>,
    ) -> Result<InstalledPackage> {
        let package = package.trim();
        if package.is_empty() || !winget_available() {
            return Err(SokhoError::PackageNotFound(package.to_string()));
        }

        let scope_arg = if matches!(source, Some("msstore")) {
            None
        } else {
            Some(match self.scope {
                Scope::User => "user",
                Scope::Machine => "machine",
            })
        };

        let mut used_name_flag = false;
        let mut output = run_winget_install(package, true, scope_arg, source)?;
        if !output.status.success() && !package.contains('.') && winget_not_found(&output) {
            used_name_flag = true;
            output = run_winget_install(package, false, scope_arg, source)?;
        }

        if !output.status.success() {
            let details = winget_error_details(&output);
            return Err(SokhoError::InstallerFailed(
                if details.is_empty() {
                    format!("winget install {package}")
                } else {
                    format!("winget ({package}): {details}")
                },
                output.status.code().unwrap_or(-1),
            ));
        }

        let id = format!("winget.{}", sanitize_component(package).to_lowercase());
        let install_dir = self.packages_dir().join(&id).join("latest");
        fs::create_dir_all(&install_dir)?;
        let marker = install_dir.join(".sokho-installed");
        fs::write(&marker, b"installed by winget")?;

        let flag = if used_name_flag { "--name" } else { "--id" };
        let record = InstalledPackage {
            id: id.clone(),
            name: package.to_string(),
            version: "latest".to_string(),
            scope: self.scope,
            source_mode: SourceMode::Registry,
            install_dir,
            shim_path: marker,
            kind: PackageKind::Installer,
            uninstall_command: Some(format!(
                "winget uninstall {flag} \"{}\" -e --silent --disable-interactivity",
                package.replace('"', "\\\"")
            )),
        };
        let mut state = self.load_state()?;
        state.packages.insert(id, record.clone());
        self.save_state(&state)?;
        Ok(record)
    }

    /// نصب بسته از مخازن Scoop (مانند `scoop:Main/fd` یا `fd`)
    pub fn install_from_scoop(&self, spec: &str) -> Result<InstalledPackage> {
        let raw = spec.trim();
        let cleaned = raw
            .strip_prefix("scoop:")
            .or_else(|| raw.strip_prefix("SCOOP:"))
            .unwrap_or(raw)
            .trim();
        if cleaned.is_empty() {
            return Err(SokhoError::PackageNotFound(spec.to_string()));
        }

        let (buckets, app_name): (Vec<&str>, &str) = match cleaned.split_once('/') {
            Some((b, a)) => (vec![b], a),
            None => (vec!["Main", "Extras", "Nonportable", "Versions"], cleaned),
        };
        let slug = scoop_slug(app_name);
        if slug.is_empty() {
            return Err(SokhoError::PackageNotFound(spec.to_string()));
        }

        let mut last_err = None;
        for bucket in buckets {
            match fetch_scoop_manifest(bucket, &slug) {
                Ok(val) => {
                    let manifest = scoop_json_to_manifest(bucket, &slug, &val)?;
                    return self.install_manifest(manifest, SourceMode::Registry, false);
                }
                Err(err) => last_err = Some(err),
            }
        }
        Err(last_err.unwrap_or_else(|| SokhoError::PackageNotFound(spec.to_string())))
    }

    /// نصب آخرین نسخه ویندوزی یک مخزن GitHub (`github:owner/repo` یا `owner/repo`)
    pub fn install_from_github(&self, spec: &str) -> Result<InstalledPackage> {
        let raw = spec.trim();
        let repo = raw
            .strip_prefix("github:")
            .or_else(|| raw.strip_prefix("GITHUB:"))
            .unwrap_or(raw)
            .trim()
            .trim_matches('/');
        let Some((owner, name)) = repo.split_once('/') else {
            return Err(SokhoError::PackageNotFound(spec.to_string()));
        };
        if owner.is_empty() || name.is_empty() || name.contains('/') {
            return Err(SokhoError::PackageNotFound(spec.to_string()));
        }

        let latest_url = format!("https://api.github.com/repos/{owner}/{name}/releases/latest");
        let release_json = match http_get_text(&latest_url, &github_headers(), 10) {
            Ok(txt) => serde_json::from_str::<serde_json::Value>(&txt)?,
            Err(_) => {
                let list_url =
                    format!("https://api.github.com/repos/{owner}/{name}/releases?per_page=1");
                let txt = http_get_text(&list_url, &github_headers(), 10)?;
                let arr: Vec<serde_json::Value> = serde_json::from_str(&txt)?;
                arr.into_iter()
                    .next()
                    .ok_or_else(|| SokhoError::PackageNotFound(spec.to_string()))?
            }
        };

        let tag = release_json
            .get("tag_name")
            .and_then(|v| v.as_str())
            .unwrap_or("latest")
            .trim_start_matches('v')
            .to_string();
        let assets = release_json
            .get("assets")
            .and_then(|v| v.as_array())
            .ok_or_else(|| SokhoError::PackageNotFound(format!("{repo} (release assets)")))?;

        let asset_url = select_github_release_asset(assets).ok_or_else(|| {
            SokhoError::InvalidSource(format!(
                "در آخرین انتشار '{repo}' فایل قابل نصب ویندوز پیدا نشد"
            ))
        })?;

        let manifest = PackageManifest {
            id: format!(
                "github.{}.{}",
                sanitize_component(owner).to_ascii_lowercase(),
                sanitize_component(name).to_ascii_lowercase()
            ),
            name: name.to_string(),
            version: if tag.is_empty() { "latest".to_string() } else { tag },
            source_url_or_path: asset_url,
            executable: String::new(),
            sha256: String::new(),
            allowed_scopes: vec![Scope::User, Scope::Machine],
            silent_args: Vec::new(),
            aliases: Vec::new(),
        };
        self.install_manifest(manifest, SourceMode::Registry, false)
    }

    /// نصب هوشمند بر اساس پیشوند منبع (`scoop:`، `github:`، `msstore:`، `winget:`، URL/فایل، رجیستری و Fallback)
    pub fn install_smart(&self, target: &str) -> Result<InstalledPackage> {
        let trimmed = target.trim();
        let lower = trimmed.to_ascii_lowercase();

        if lower.starts_with("scoop:") {
            return self.install_from_scoop(trimmed);
        }
        if lower.starts_with("github:") {
            return self.install_from_github(trimmed);
        }
        if let Some(rest) = trimmed
            .strip_prefix("msstore:")
            .or_else(|| trimmed.strip_prefix("MSSTORE:"))
        {
            return self.install_via_winget_with_source(rest, Some("msstore"));
        }
        if let Some(rest) = trimmed
            .strip_prefix("winget:")
            .or_else(|| trimmed.strip_prefix("WINGET:"))
        {
            return self.install_via_winget_with_source(rest, Some("winget"));
        }
        if let Some(rest) = trimmed
            .strip_prefix("choco:")
            .or_else(|| trimmed.strip_prefix("CHOCO:"))
        {
            return self.install_via_choco(rest);
        }

        if is_remote(trimmed) || Path::new(trimmed).exists() {
            return self.install_any(&AnyInstall::new(trimmed));
        }

        if self.find_manifest(trimmed).is_some() {
            return self.install(trimmed, SourceMode::Registry);
        }

        if winget_available() {
            if let Ok(pkg) = self.install_via_winget(trimmed) {
                return Ok(pkg);
            }
        }

        if let Ok(pkg) = self.install_from_scoop(trimmed) {
            return Ok(pkg);
        }

        if trimmed.contains('/') && !trimmed.contains('\\') {
            return self.install_from_github(trimmed);
        }

        Err(SokhoError::PackageNotFound(trimmed.to_string()))
    }

    /// نصب بسته با Chocolatey (در صورت نصب بودن choco روی سیستم)
    pub fn install_via_choco(&self, package: &str) -> Result<InstalledPackage> {
        let package = package.trim();
        if package.is_empty() || !choco_available() {
            return Err(SokhoError::PackageNotFound(package.to_string()));
        }
        let out = Command::new("choco")
            .args(["install", package, "-y", "--no-progress"])
            .output()
            .map_err(|e| {
                SokhoError::InstallerFailed(
                    format!("choco install {package}"),
                    e.raw_os_error().unwrap_or(-1),
                )
            })?;
        if !out.status.success() {
            let details = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(SokhoError::InstallerFailed(
                if details.is_empty() {
                    format!("choco install {package}")
                } else {
                    format!("choco ({package}): {details}")
                },
                out.status.code().unwrap_or(-1),
            ));
        }

        let id = format!("choco.{}", sanitize_component(package).to_lowercase());
        let install_dir = self.packages_dir().join(&id).join("latest");
        fs::create_dir_all(&install_dir)?;
        let marker = install_dir.join(".sokho-installed");
        fs::write(&marker, b"installed by chocolatey")?;

        let record = InstalledPackage {
            id: id.clone(),
            name: package.to_string(),
            version: "latest".to_string(),
            scope: self.scope,
            source_mode: SourceMode::Registry,
            install_dir,
            shim_path: marker,
            kind: PackageKind::Installer,
            uninstall_command: Some(format!(
                "choco uninstall \"{}\" -y --no-progress",
                package.replace('"', "\\\"")
            )),
        };
        let mut state = self.load_state()?;
        state.packages.insert(id, record.clone());
        self.save_state(&state)?;
        Ok(record)
    }

    pub fn uninstall(&self, package_id_or_name: &str) -> Result<InstalledPackage> {
        let mut state = self.load_state()?;
        let matched_key = state
            .packages
            .iter()
            .find(|(k, v)| {
                k.eq_ignore_ascii_case(package_id_or_name)
                    || v.name.eq_ignore_ascii_case(package_id_or_name)
            })
            .map(|(k, _)| k.clone())
            .ok_or_else(|| SokhoError::NotInstalled(package_id_or_name.to_string(), self.scope))?;

        let removed = state.packages.remove(&matched_key).unwrap();

        if let Some(command) = removed.uninstall_command.clone() {
            if let Err(err) = execute_uninstall_command(&command) {
                // ثبت بسته حفظ می‌شود تا حذف دوباره ممکن باشد
                state.packages.insert(matched_key, removed);
                self.save_state(&state)?;
                return Err(err);
            }
        }

        if removed.shim_path.exists() {
            let _ = fs::remove_file(&removed.shim_path);
        }
        if removed.install_dir.exists() {
            self.remove_package_dir(&removed.install_dir);
        }

        self.save_state(&state)?;
        Ok(removed)
    }

    pub fn list(&self) -> Result<Vec<InstalledPackage>> {
        let state = self.load_state()?;
        let mut items: Vec<InstalledPackage> = state.packages.into_values().collect();
        items.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(items)
    }

    /// آیا پوشه شیم‌ها در PATH فرایند جاری هست؟
    pub fn is_shims_in_path(&self) -> bool {
        let current = std::env::var("PATH").unwrap_or_default();
        path_contains(&current, &self.shims_dir())
    }

    /// افزودن پوشه شیم‌ها به PATH (کاربر یا سیستم بر اساس محدوده)
    pub fn add_shims_to_path(&self) -> Result<bool> {
        self.add_dir_to_path(&self.shims_dir(), self.scope)
    }

    /// افزودن پوشه به PATH محدوده مشخص شده
    pub fn add_dir_to_path(&self, dir: &Path, scope: Scope) -> Result<bool> {
        if scope == Scope::Machine && !is_elevated() {
            return Err(SokhoError::AdminRequired);
        }
        if let Some(value) = read_registry_path(scope)? {
            if path_contains(&value, dir) {
                return Ok(false);
            }
        }
        append_registry_path(scope, dir)?;
        Ok(true)
    }

    /// افزودن یک پوشه به PATH کاربر
    pub fn add_dir_to_user_path(&self, dir: &Path) -> Result<bool> {
        self.add_dir_to_path(dir, Scope::User)
    }

    /// افزودن یک پوشه به PATH سیستم (نیاز به مدیر)
    pub fn add_dir_to_machine_path(&self, dir: &Path) -> Result<bool> {
        self.add_dir_to_path(dir, Scope::Machine)
    }

    /// کپی برنامه فعلی SOKHO در پوشه bin تا در PATH قابل استفاده باشد
    pub fn install_binary(&self, exe: &Path, file_name: &str) -> Result<PathBuf> {
        fs::create_dir_all(self.bin_dir())?;
        let target = self.bin_dir().join(file_name);

        let same_file = match (fs::canonicalize(exe), fs::canonicalize(&target)) {
            (Ok(a), Ok(b)) => a == b,
            _ => false,
        };

        if !same_file {
            // اگر فایل اجرایی در حال اجراست، ابتدا نامش را تغییر می‌دهیم تا کپی روی ویندوز خطا ندهد
            let backup = target.with_extension("exe.old");
            let _ = fs::remove_file(&backup);
            let moved_old = target.exists() && fs::rename(&target, &backup).is_ok();
            if let Err(err) = fs::copy(exe, &target) {
                if moved_old {
                    let _ = fs::rename(&backup, &target);
                }
                return Err(err.into());
            }
            if moved_old {
                let _ = fs::remove_file(&backup);
            }
        }

        // نام قدیمی sokho هم کار کند
        let alias = self.bin_dir().join("sokho.cmd");
        let spm = self.bin_dir().join("spm.exe");
        if spm.exists() {
            fs::write(alias, format!("@echo off\r\n\"{}\" %*\r\n", win_path(&spm)))?;
        }
        Ok(target)
    }
}

fn place_local_source(source_path: &Path, effective_name: &str, dest_dir: &Path) -> Result<()> {
    if source_path.is_dir() {
        copy_dir_all(source_path, dest_dir)?;
        return Ok(());
    }
    if is_zip_file(source_path, effective_name) {
        extract_zip_file(source_path, dest_dir)?;
    } else if classify_file_name(effective_name) == PackageKind::Archive
        || sniff_archive_magic(source_path)
    {
        extract_archive(source_path, dest_dir)?;
    } else {
        fs::copy(source_path, dest_dir.join(sanitize_component(effective_name)))?;
    }
    Ok(())
}

fn msi_install_args(path: &Path, interactive: bool) -> Vec<String> {
    let mut args = vec!["/i".to_string(), win_path(path)];
    if !interactive {
        args.push("/qn".to_string());
        args.push("/norestart".to_string());
    }
    args
}

fn install_appx(path: &Path) -> Result<()> {
    let script = format!(
        "Add-AppxPackage -Path '{}'",
        escape_single_quotes(&win_path(path))
    );
    run_program(
        "powershell",
        &[
            "-NoProfile".to_string(),
            "-NonInteractive".to_string(),
            "-Command".to_string(),
            script,
        ],
    )
}

fn link_or_copy(src: &Path, dst: &Path) -> Result<()> {
    if fs::hard_link(src, dst).is_ok() {
        return Ok(());
    }
    fs::copy(src, dst)?;
    Ok(())
}

fn detect_effective_kind(path: &Path, file_name: &str) -> (PackageKind, String) {
    if path.is_dir() {
        return (PackageKind::Portable, file_name.to_string());
    }
    let ext = extension_of(file_name);
    if !ext.is_empty() {
        let by_name = classify_file_name(file_name);
        if by_name != PackageKind::Portable || ext == "zip" {
            return (by_name, file_name.to_string());
        }
    }

    // تشخیص بر اساس بایت‌های جادویی برای URLهای بدون پسوند (مثل VS Code)
    if let Some(magic_ext) = sniff_magic_extension(path) {
        let new_name = if ext.is_empty() {
            format!("{file_name}.{magic_ext}")
        } else {
            file_name.to_string()
        };
        return (classify_file_name(&new_name), new_name);
    }

    (classify_file_name(file_name), file_name.to_string())
}

fn sniff_magic_extension(path: &Path) -> Option<&'static str> {
    let mut file = fs::File::open(path).ok()?;
    let mut head = [0u8; 512];
    let n = file.read(&mut head).ok()?;
    let buf = &head[..n];

    if buf.starts_with(b"PK\x03\x04") || buf.starts_with(b"PK\x05\x06") {
        return Some("zip");
    }
    if buf.starts_with(b"7z\xBC\xAF\x27\x1C") {
        return Some("7z");
    }
    if buf.starts_with(b"Rar!") {
        return Some("rar");
    }
    if buf.starts_with(&[0x1F, 0x8B]) {
        return Some("gz");
    }
    if buf.starts_with(&[0xFD, 0x37, 0x7A, 0x58, 0x5A, 0x00]) {
        return Some("xz");
    }
    if buf.starts_with(b"BZh") {
        return Some("bz2");
    }
    if buf.starts_with(&[0x28, 0xB5, 0x2F, 0xFD]) {
        return Some("zst");
    }
    if buf.len() >= 263 && &buf[257..262] == b"ustar" {
        return Some("tar");
    }
    if buf.starts_with(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]) {
        return Some("msi");
    }
    if is_pe_executable(path) {
        return Some("exe");
    }
    None
}

fn is_pe_executable(path: &Path) -> bool {
    let Ok(mut file) = fs::File::open(path) else {
        return false;
    };
    let mut dos = [0u8; 64];
    if file.read_exact(&mut dos).is_err() || &dos[0..2] != b"MZ" {
        return false;
    }
    let pe_offset = u32::from_le_bytes([dos[60], dos[61], dos[62], dos[63]]) as u64;
    if pe_offset < 64 || pe_offset > 16 * 1024 * 1024 {
        return false;
    }
    if file.seek(SeekFrom::Start(pe_offset)).is_err() {
        return false;
    }
    let mut sig = [0u8; 4];
    file.read_exact(&mut sig).is_ok() && &sig == b"PE\0\0"
}

fn is_zip_file(path: &Path, name: &str) -> bool {
    if name.to_lowercase().ends_with(".zip") {
        return true;
    }
    matches!(sniff_magic_extension(path), Some("zip"))
}

fn sniff_archive_magic(path: &Path) -> bool {
    matches!(
        sniff_magic_extension(path),
        Some("7z" | "rar" | "gz" | "xz" | "bz2" | "zst" | "tar")
    )
}

fn filename_from_headers(headers: &str) -> Option<String> {
    let mut found = None;
    for line in headers.lines() {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        if !name.trim().eq_ignore_ascii_case("content-disposition") {
            continue;
        }
        for part in value.split(';') {
            let part = part.trim();
            if let Some(raw) = part
                .strip_prefix("filename=")
                .or_else(|| part.strip_prefix("FILENAME="))
            {
                let cleaned = raw.trim().trim_matches('"').trim();
                if !cleaned.is_empty() {
                    found = Some(sanitize_component(cleaned));
                }
            } else if let Some(raw) = part
                .strip_prefix("filename*=")
                .or_else(|| part.strip_prefix("FILENAME*="))
            {
                let after = raw.split("''").nth(1).unwrap_or(raw);
                let decoded = percent_decode(after.trim().trim_matches('"'));
                if !decoded.trim().is_empty() {
                    found = Some(sanitize_component(&decoded));
                }
            }
        }
    }
    found
}

fn run_winget_install(
    package: &str,
    by_id: bool,
    scope: Option<&str>,
    source: Option<&str>,
) -> Result<std::process::Output> {
    let flag = if by_id { "--id" } else { "--name" };
    let mut cmd = Command::new("winget");
    cmd.args(["install", flag, package, "-e"]);
    if let Some(src) = source {
        cmd.args(["--source", src]);
    }
    if let Some(sc) = scope {
        cmd.args(["--scope", sc]);
    }
    cmd.args([
        "--silent",
        "--disable-interactivity",
        "--accept-package-agreements",
        "--accept-source-agreements",
    ]);
    cmd.output().map_err(|e| {
        SokhoError::InstallerFailed(
            format!("winget install {package}"),
            e.raw_os_error().unwrap_or(-1),
        )
    })
}

fn winget_not_found(output: &std::process::Output) -> bool {
    // 0x8A150014 (-1978335212) = APPINSTALLER_CLI_ERROR_NO_APPLICATIONS_FOUND
    if output.status.code() == Some(-1978335212_i32) {
        return true;
    }
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
    .to_lowercase();
    combined.contains("no package found") || combined.contains("no applicable")
}

fn winget_error_details(output: &std::process::Output) -> String {
    let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if !err.is_empty() {
        return err;
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .rev()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.chars().all(|c| "-\\|/ ".contains(c)))
        .unwrap_or("")
        .to_string()
}

fn execute_uninstall_command(command: &str) -> Result<()> {
    let trimmed = command.trim();
    if trimmed.is_empty() {
        return Ok(());
    }

    let parts = split_command_args(trimmed);
    if let Some(first) = parts.first() {
        let exe_lower = first.to_lowercase();
        if exe_lower == "winget" || exe_lower == "winget.exe" {
            let out = Command::new("winget")
                .args(&parts[1..])
                .output()
                .map_err(|e| {
                    SokhoError::InstallerFailed(trimmed.to_string(), e.raw_os_error().unwrap_or(-1))
                })?;
            // کد -1978335212 یعنی بسته از قبل حذف شده است
            if out.status.success() || out.status.code() == Some(-1978335212_i32) {
                return Ok(());
            }
            return Err(SokhoError::InstallerFailed(
                trimmed.to_string(),
                out.status.code().unwrap_or(-1),
            ));
        }

        if exe_lower == "choco" || exe_lower == "choco.exe" {
            let out = Command::new("choco")
                .args(&parts[1..])
                .output()
                .map_err(|e| {
                    SokhoError::InstallerFailed(trimmed.to_string(), e.raw_os_error().unwrap_or(-1))
                })?;
            if out.status.success() {
                return Ok(());
            }
            return Err(SokhoError::InstallerFailed(
                trimmed.to_string(),
                out.status.code().unwrap_or(-1),
            ));
        }

        if exe_lower == "msiexec" || exe_lower == "msiexec.exe" {
            // اگر فایل msi دیگر موجود نباشد، یعنی بسته قبلا پاک شده یا مسیرش حذف شده
            if let Some(msi_arg) = parts.iter().find(|a| a.to_lowercase().ends_with(".msi")) {
                if !Path::new(msi_arg).exists() {
                    return Ok(());
                }
            }
            let out = Command::new("msiexec")
                .args(&parts[1..])
                .output()
                .map_err(|e| {
                    SokhoError::InstallerFailed(trimmed.to_string(), e.raw_os_error().unwrap_or(-1))
                })?;
            let code = out.status.code().unwrap_or(-1);
            // 1605 = ERROR_UNKNOWN_PRODUCT (از قبل حذف شده)، 3010 = نیاز به ریستارت
            if out.status.success() || code == 1605 || code == 3010 {
                return Ok(());
            }
            return Err(SokhoError::InstallerFailed(trimmed.to_string(), code));
        }

        // اگر فایل حذف‌کننده مستقیم (غیر از cmd) دیگر وجود نداشته باشد، قبلاً حذف شده
        if (first.contains('\\') || first.contains('/')) && !Path::new(first).exists() {
            return Ok(());
        }
    }

    let status = Command::new("cmd")
        .arg("/C")
        .arg(trimmed)
        .status()
        .map_err(|e| {
            SokhoError::InstallerFailed(trimmed.to_string(), e.raw_os_error().unwrap_or(-1))
        })?;
    if status.success() || status.code() == Some(3010) {
        return Ok(());
    }
    Err(SokhoError::InstallerFailed(
        trimmed.to_string(),
        status.code().unwrap_or(-1),
    ))
}

/// تقسیم رشته فرمان به آرگومان‌ها با پشتیبانی از کوتیشن
pub fn split_command_args(input: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut chars = input.chars().peekable();
    let mut token_started = false;

    while let Some(c) = chars.next() {
        match c {
            '"' => {
                in_quotes = !in_quotes;
                token_started = true;
            }
            '\\' if in_quotes && chars.peek() == Some(&'"') => {
                current.push('"');
                chars.next();
                token_started = true;
            }
            c if c.is_whitespace() && !in_quotes => {
                if token_started {
                    args.push(std::mem::take(&mut current));
                    token_started = false;
                }
            }
            _ => {
                current.push(c);
                token_started = true;
            }
        }
    }
    if token_started {
        args.push(current);
    }
    args
}

/// اجرای برنامه و بررسی کد خروج (0 یا 3010 = موفق)
fn run_program(program: &str, args: &[String]) -> Result<()> {
    let output = Command::new(program)
        .args(args)
        .output()
        .map_err(|e| {
            SokhoError::InstallerFailed(program.to_string(), e.raw_os_error().unwrap_or(-1))
        })?;
    let code = output.status.code().unwrap_or(-1);
    if output.status.success() || code == 3010 {
        return Ok(());
    }
    let details = String::from_utf8_lossy(&output.stderr).trim().to_string();
    Err(SokhoError::InstallerFailed(
        if details.is_empty() {
            program.to_string()
        } else {
            format!("{program}: {details}")
        },
        code,
    ))
}

/// بررسی وجود مسیر در رشته PATH (بدون حساسیت به حرف بزرگ/کوچک و اسلش پایانی)
pub fn path_contains(path_value: &str, dir: &Path) -> bool {
    let target = normalize_for_compare(&dir.to_string_lossy());
    path_value
        .split(';')
        .filter(|part| !part.trim().is_empty())
        .any(|part| normalize_for_compare(part.trim()) == target)
}

fn normalize_for_compare(value: &str) -> String {
    let trimmed = value.trim().trim_matches('"');
    let stripped = trimmed.trim_end_matches(['\\', '/']);
    stripped.replace('/', "\\").to_lowercase()
}

/// نام تمیز و امن برای پوشه و فایل
pub fn sanitize_component(value: &str) -> String {
    let cleaned: String = value
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_') {
                c
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches(['-', '.']).to_string();
    if trimmed.is_empty() || is_windows_reserved(&trimmed) {
        "package".to_string()
    } else {
        trimmed
    }
}

fn is_windows_reserved(name: &str) -> bool {
    let upper = name.split('.').next().unwrap_or(name).to_ascii_uppercase();
    matches!(
        upper.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

/// مسیر ویندوزی با بک‌اسلش برای اسکریپت و فرمان‌ها
fn win_path(path: &Path) -> String {
    path.display().to_string().replace('/', "\\")
}

fn is_http_url(source: &str) -> bool {
    let lower = source.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

fn strip_file_scheme(source: &str) -> Option<&str> {
    if source.len() >= 7 && source[..7].eq_ignore_ascii_case("file://") {
        Some(&source[7..])
    } else {
        None
    }
}

fn is_remote(source: &str) -> bool {
    is_http_url(source) || strip_file_scheme(source).is_some()
}

/// نام فایل از URL یا مسیر (بدون query)
fn source_file_name(source: &str) -> String {
    let without_query = source.split(['?', '#']).next().unwrap_or(source);
    let name = without_query
        .rsplit(['/', '\\'])
        .next()
        .filter(|n| !n.is_empty())
        .unwrap_or("package.bin");
    sanitize_component(&percent_decode(name))
}

fn stem_of(file_name: &str) -> String {
    let lower = file_name.to_ascii_lowercase();
    for compound in [".tar.gz", ".tar.bz2", ".tar.xz", ".tar.zst"] {
        if lower.ends_with(compound) && file_name.len() > compound.len() {
            return file_name[..file_name.len() - compound.len()].to_string();
        }
    }
    Path::new(file_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("package")
        .to_string()
}

fn extension_of(name: &str) -> String {
    Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

/// نوع بسته از پسوند نام فایل
pub fn classify_file_name(name: &str) -> PackageKind {
    match extension_of(name).as_str() {
        "msi" | "msix" | "appx" | "msixbundle" | "appxbundle" => PackageKind::Msi,
        "exe" | "msu" => PackageKind::Installer,
        "zip" => PackageKind::Portable,
        "7z" | "rar" | "tar" | "gz" | "tgz" | "xz" | "txz" | "bz2" | "tbz2" | "zst" => {
            PackageKind::Archive
        }
        _ => {
            let lower = name.to_ascii_lowercase();
            if lower.ends_with(".tar.gz")
                || lower.ends_with(".tar.xz")
                || lower.ends_with(".tar.bz2")
                || lower.ends_with(".tar.zst")
            {
                PackageKind::Archive
            } else {
                PackageKind::Portable
            }
        }
    }
}

/// نوع بسته از آدرس یا مسیر منبع
pub fn classify_source(source: &str) -> PackageKind {
    classify_file_name(&source_file_name(source))
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn file_url_to_path(rest: &str) -> PathBuf {
    let decoded = percent_decode(rest);
    if let Some(local) = decoded.strip_prefix('/') {
        let local = local.trim_start_matches('/');
        PathBuf::from(local.replace('/', "\\"))
    } else if !decoded.is_empty() && !decoded.starts_with("localhost/") {
        PathBuf::from(format!(r"\\{}", decoded.replace('/', "\\")))
    } else {
        let trimmed = decoded.strip_prefix("localhost/").unwrap_or(&decoded);
        PathBuf::from(trimmed.replace('/', "\\"))
    }
}

fn verify_file_hash(id: &str, expected: &str, path: &Path) -> Result<()> {
    let expected = expected.trim().to_ascii_lowercase();
    if expected.is_empty() {
        return Ok(());
    }
    let actual = sha256_file(path)?;
    if actual != expected {
        return Err(SokhoError::ChecksumMismatch(
            id.to_string(),
            expected,
            actual,
        ));
    }
    Ok(())
}

/// هش SHA-256 یک فایل به‌صورت جریانی (مصرف حافظه ثابت ۶۴ کیلوبایت)
pub fn sha256_file(path: &Path) -> Result<String> {
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(format_hex(&hasher.finalize()))
}

/// هش SHA-256 یک بایت‌آرایه
pub fn sha256_bytes(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    format_hex(&hasher.finalize())
}

fn format_hex(bytes: &[u8; 32]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(64);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0xf) as usize] as char);
    }
    out
}

struct Sha256 {
    state: [u32; 8],
    buffer: [u8; 64],
    buf_len: usize,
    total_len: u64,
}

impl Sha256 {
    fn new() -> Self {
        Self {
            state: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
                0x5be0cd19,
            ],
            buffer: [0u8; 64],
            buf_len: 0,
            total_len: 0,
        }
    }

    fn update(&mut self, mut data: &[u8]) {
        self.total_len = self.total_len.wrapping_add(data.len() as u64);
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buffer[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let block = self.buffer;
                Self::compress(&mut self.state, &block);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            let (block, rest) = data.split_at(64);
            Self::compress(&mut self.state, block.try_into().unwrap());
            data = rest;
        }
        if !data.is_empty() {
            self.buffer[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    fn finalize(mut self) -> [u8; 32] {
        let bit_len = self.total_len.wrapping_mul(8);
        self.buffer[self.buf_len] = 0x80;
        self.buf_len += 1;
        if self.buf_len > 56 {
            self.buffer[self.buf_len..64].fill(0);
            let block = self.buffer;
            Self::compress(&mut self.state, &block);
            self.buf_len = 0;
        }
        self.buffer[self.buf_len..56].fill(0);
        self.buffer[56..64].copy_from_slice(&bit_len.to_be_bytes());
        let block = self.buffer;
        Self::compress(&mut self.state, &block);

        let mut out = [0u8; 32];
        for (i, value) in self.state.iter().enumerate() {
            out[4 * i..4 * i + 4].copy_from_slice(&value.to_be_bytes());
        }
        out
    }

    fn compress(h: &mut [u32; 8], chunk: &[u8; 64]) {
        const K: [u32; 64] = [
            0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
            0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
            0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
            0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
            0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
            0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
            0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
            0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
            0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
            0xc67178f2,
        ];

        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[4 * i],
                chunk[4 * i + 1],
                chunk[4 * i + 2],
                chunk[4 * i + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = *h;

        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }

        let vals = [a, b, c, d, e, f, g, hh];
        for i in 0..8 {
            h[i] = h[i].wrapping_add(vals[i]);
        }
    }
}

struct ZipEntryMeta {
    name: String,
    flags: u16,
    method: u16,
    compressed_size: u64,
    offset: u64,
}

const ZIP_LOCAL: u32 = 0x0403_4b50;
const ZIP_CENTRAL: u32 = 0x0201_4b50;
const ZIP_EOCD: u32 = 0x0605_4b50;

fn read_u16(bytes: &[u8], at: usize) -> Option<u16> {
    let slice = bytes.get(at..at.checked_add(2)?)?;
    Some(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32(bytes: &[u8], at: usize) -> Option<u32> {
    let slice = bytes.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_zip_directory(file: &mut fs::File, file_len: u64) -> Result<Vec<ZipEntryMeta>> {
    if file_len < 22 {
        return Err(SokhoError::Zip("فایل ZIP خیلی کوچک است".to_string()));
    }
    let tail_len = file_len.min(65_557) as usize;
    let tail_start = file_len - tail_len as u64;
    file.seek(SeekFrom::Start(tail_start))?;
    let mut tail = vec![0u8; tail_len];
    file.read_exact(&mut tail)?;

    let mut eocd = None;
    let mut i = tail_len - 22;
    loop {
        if read_u32(&tail, i) == Some(ZIP_EOCD) {
            let comment_len = read_u16(&tail, i + 20).unwrap_or(0) as usize;
            if i + 22 + comment_len == tail_len {
                eocd = Some(i);
                break;
            }
        }
        if i == 0 {
            break;
        }
        i -= 1;
    }
    let eocd = eocd.ok_or_else(|| SokhoError::Zip("ساختار ZIP پیدا نشد".to_string()))?;

    let count = read_u16(&tail, eocd + 10)
        .ok_or_else(|| SokhoError::Zip("تعداد رکوردهای ZIP خوانده نشد".to_string()))?
        as usize;
    let cd_size = read_u32(&tail, eocd + 12)
        .ok_or_else(|| SokhoError::Zip("اندازه پوشه مرکزی خوانده نشد".to_string()))?
        as usize;
    let cd_offset = read_u32(&tail, eocd + 16)
        .ok_or_else(|| SokhoError::Zip("آفست پوشه مرکزی خوانده نشد".to_string()))?
        as u64;

    if count == u16::MAX as usize || cd_offset == u32::MAX as u64 || cd_size == u32::MAX as usize
    {
        return Err(SokhoError::Zip(
            "فایل‌های ZIP64 پشتیبانی نمی‌شوند".to_string(),
        ));
    }
    if cd_offset.saturating_add(cd_size as u64) > file_len {
        return Err(SokhoError::Zip("آفست پوشه مرکزی ZIP نامعتبر است".to_string()));
    }

    file.seek(SeekFrom::Start(cd_offset))?;
    let mut cd = vec![0u8; cd_size];
    file.read_exact(&mut cd)?;

    let mut cursor = 0usize;
    let mut entries = Vec::with_capacity(count);
    for _ in 0..count {
        if read_u32(&cd, cursor) != Some(ZIP_CENTRAL) {
            return Err(SokhoError::Zip("رکورد مرکزی ZIP نامعتبر است".to_string()));
        }
        let flags = read_u16(&cd, cursor + 8).unwrap_or(0);
        let method = read_u16(&cd, cursor + 10)
            .ok_or_else(|| SokhoError::Zip("روش فشرده‌سازی خوانده نشد".to_string()))?;
        let compressed_size = read_u32(&cd, cursor + 20)
            .ok_or_else(|| SokhoError::Zip("اندازه رکورد خوانده نشد".to_string()))?
            as u64;
        let name_len = read_u16(&cd, cursor + 28).unwrap_or(0) as usize;
        let extra_len = read_u16(&cd, cursor + 30).unwrap_or(0) as usize;
        let comment_len = read_u16(&cd, cursor + 32).unwrap_or(0) as usize;
        let offset = read_u32(&cd, cursor + 42)
            .ok_or_else(|| SokhoError::Zip("آفست رکورد خوانده نشد".to_string()))?
            as u64;
        if compressed_size == u32::MAX as u64 || offset == u32::MAX as u64 {
            return Err(SokhoError::Zip(
                "فایل‌های ZIP64 پشتیبانی نمی‌شوند".to_string(),
            ));
        }
        let name_start = cursor
            .checked_add(46)
            .ok_or_else(|| SokhoError::Zip("آفست نام نامعتبر است".to_string()))?;
        let name_end = name_start
            .checked_add(name_len)
            .ok_or_else(|| SokhoError::Zip("طول نام نامعتبر است".to_string()))?;
        let name_bytes = cd
            .get(name_start..name_end)
            .ok_or_else(|| SokhoError::Zip("نام رکورد خوانده نشد".to_string()))?;
        let name = String::from_utf8_lossy(name_bytes).to_string();
        entries.push(ZipEntryMeta {
            name,
            flags,
            method,
            compressed_size,
            offset,
        });
        cursor = name_end
            .checked_add(extra_len)
            .and_then(|v| v.checked_add(comment_len))
            .ok_or_else(|| SokhoError::Zip("سرریز در رکورد ZIP".to_string()))?;
    }
    Ok(entries)
}

fn stream_zip_entry(
    file: &mut fs::File,
    file_len: u64,
    entry: &ZipEntryMeta,
    out_path: &Path,
) -> Result<()> {
    if entry.flags & 1 != 0 {
        return Err(SokhoError::Zip(format!(
            "فایل رمزگذاری شده '{}' پشتیبانی نمی‌شود",
            entry.name
        )));
    }
    if entry.offset.saturating_add(30) > file_len {
        return Err(SokhoError::Zip(format!(
            "سرصفحه محلی '{}' کامل نیست",
            entry.name
        )));
    }
    file.seek(SeekFrom::Start(entry.offset))?;
    let mut local = [0u8; 30];
    file.read_exact(&mut local)?;
    if read_u32(&local, 0) != Some(ZIP_LOCAL) {
        return Err(SokhoError::Zip(format!(
            "سرصفحه محلی '{}' نامعتبر است",
            entry.name
        )));
    }
    let name_len = read_u16(&local, 26).unwrap_or(0) as u64;
    let extra_len = read_u16(&local, 28).unwrap_or(0) as u64;
    let data_start = entry
        .offset
        .checked_add(30)
        .and_then(|v| v.checked_add(name_len))
        .and_then(|v| v.checked_add(extra_len))
        .ok_or_else(|| SokhoError::Zip("آفست داده ZIP نامعتبر است".to_string()))?;

    if data_start.saturating_add(entry.compressed_size) > file_len {
        return Err(SokhoError::Zip(format!(
            "داده‌های '{}' کامل نیست",
            entry.name
        )));
    }
    file.seek(SeekFrom::Start(data_start))?;

    let mut out_file = BufWriter::new(fs::File::create(out_path)?);
    let limited = file.take(entry.compressed_size);
    match entry.method {
        0 => {
            let mut reader = limited;
            io::copy(&mut reader, &mut out_file)?;
        }
        8 => {
            let mut decoder = flate2::read::DeflateDecoder::new(BufReader::new(limited));
            io::copy(&mut decoder, &mut out_file).map_err(|e| {
                SokhoError::Zip(format!("باز کردن '{}' ناموفق بود: {e}", entry.name))
            })?;
        }
        other => {
            return Err(SokhoError::Zip(format!(
                "روش فشرده‌سازی {other} برای '{}' پشتیبانی نمی‌شود",
                entry.name
            )));
        }
    }
    out_file.flush()?;
    Ok(())
}

fn safe_zip_relative(name: &str) -> Option<PathBuf> {
    if name.contains('\0') {
        return None;
    }
    let trimmed = name.trim();
    if trimmed.starts_with(['/', '\\']) {
        return None;
    }
    let mut out = PathBuf::new();
    for part in trimmed.split(['/', '\\']) {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." || part.contains(':') {
            return None;
        }
        out.push(part);
    }
    Some(out)
}

fn extract_zip_file(zip_path: &Path, dest: &Path) -> Result<()> {
    let mut file = fs::File::open(zip_path)?;
    let file_len = file.metadata()?.len();
    let entries = read_zip_directory(&mut file, file_len)?;
    for entry in entries {
        if entry.name.ends_with(['/', '\\']) {
            if let Some(rel) = safe_zip_relative(&entry.name) {
                if !rel.as_os_str().is_empty() {
                    fs::create_dir_all(dest.join(rel))?;
                }
            }
            continue;
        }
        let rel = safe_zip_relative(&entry.name)
            .ok_or_else(|| SokhoError::Zip(format!("مسیر ناامن در ZIP: {}", entry.name)))?;
        if rel.as_os_str().is_empty() {
            continue;
        }
        let out_path = dest.join(rel);
        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent)?;
        }
        stream_zip_entry(&mut file, file_len, &entry, &out_path)?;
    }
    Ok(())
}

/// استخراج 7z/rar/tar/... با tar.exe ویندوز
fn extract_archive(file: &Path, dest: &Path) -> Result<()> {
    let output = Command::new("tar")
        .arg("-xf")
        .arg(file)
        .arg("-C")
        .arg(dest)
        .output();
    match output {
        Ok(out) if out.status.success() => Ok(()),
        Ok(out) => {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            Err(SokhoError::Archive(format!(
                "tar با کد {} تمام شد ({}): {}",
                out.status.code().unwrap_or(-1),
                file.display(),
                err
            )))
        }
        Err(e) => Err(SokhoError::Archive(format!("اجرای tar ناموفق بود: {e}"))),
    }
}

fn copy_dir_all(src: &Path, dest: &Path) -> Result<()> {
    let canon_dest = fs::canonicalize(dest).ok();
    fs::create_dir_all(dest)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let path = entry.path();
        if let (Some(cd), Ok(cp)) = (&canon_dest, fs::canonicalize(&path)) {
            if &cp == cd {
                continue;
            }
        }
        let target = dest.join(entry.file_name());
        if path.is_dir() {
            copy_dir_all(&path, &target)?;
        } else {
            fs::copy(&path, &target)?;
        }
    }
    Ok(())
}

fn find_file_recursive(dir: &Path, name: &str) -> Option<PathBuf> {
    let mut queue = VecDeque::from([dir.to_path_buf()]);
    while let Some(current) = queue.pop_front() {
        let Ok(rd) = fs::read_dir(&current) else {
            continue;
        };
        let mut entries: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                queue.push_back(path);
            } else if path
                .file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.eq_ignore_ascii_case(name))
                .unwrap_or(false)
            {
                return Some(path);
            }
        }
    }
    None
}

fn find_best_executable(dir: &Path, preferred_name: &str) -> Option<PathBuf> {
    let pref = sanitize_component(preferred_name).to_ascii_lowercase();
    let mut best: Option<(i32, PathBuf)> = None;
    let mut queue = VecDeque::from([(dir.to_path_buf(), 0i32)]);

    while let Some((current, depth)) = queue.pop_front() {
        let Ok(rd) = fs::read_dir(&current) else {
            continue;
        };
        let mut entries: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                queue.push_back((path, depth + 1));
                continue;
            }
            let ext = extension_of(&path.to_string_lossy());
            if !matches!(ext.as_str(), "exe" | "cmd" | "bat") {
                continue;
            }
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let mut score = depth * 10;
            if ext != "exe" {
                score += 5;
            }
            if !pref.is_empty() && (stem == pref || pref.contains(&stem) || stem.contains(&pref)) {
                score -= 20;
            }
            if stem.starts_with("unins")
                || stem.contains("uninstall")
                || stem.contains("crashpad")
                || stem.contains("vc_redist")
                || stem.contains("updater")
                || stem.contains("elevate")
            {
                score += 100;
            }
            if best.as_ref().map(|(b, _)| score < *b).unwrap_or(true) {
                best = Some((score, path));
            }
        }
    }
    best.map(|(_, p)| p)
}

/// لینک سخت یا کپی فایل اجرایی اصلی به ریشه پوشه نصب و برگرداندن نام و مسیر اصلی آن
fn adopt_executable(dir: &Path, preferred_name: &str) -> Result<Option<(String, PathBuf)>> {
    let Some(path) = find_best_executable(dir, preferred_name) else {
        return Ok(None);
    };
    let Some(name) = path
        .file_name()
        .and_then(|n| n.to_str())
        .map(|n| n.to_string())
    else {
        return Ok(None);
    };
    let target = dir.join(&name);
    if path != target {
        link_or_copy(&path, &target)?;
    }
    Ok(Some((name, path)))
}

#[cfg(windows)]
mod win32 {
    use super::{Scope, SokhoError, Result};
    use std::collections::HashMap;
    use std::ffi::c_void;
    use std::path::Path;

    const TOKEN_QUERY: u32 = 0x0008;
    const TOKEN_ELEVATION_CLASS: u32 = 20;
    const HKEY_CURRENT_USER: isize = -2147483647;
    const HKEY_LOCAL_MACHINE: isize = -2147483646;
    const KEY_READ: u32 = 0x20019;
    const KEY_SET_VALUE: u32 = 0x0002;
    const KEY_WOW64_64KEY: u32 = 0x0100;
    const KEY_WOW64_32KEY: u32 = 0x0200;
    const REG_EXPAND_SZ: u32 = 2;
    const ERROR_SUCCESS: i32 = 0;
    const ERROR_FILE_NOT_FOUND: i32 = 2;
    const ERROR_NO_MORE_ITEMS: i32 = 259;
    const HWND_BROADCAST: isize = 0xFFFF;
    const WM_SETTINGCHANGE: u32 = 0x001A;
    const SMTO_ABORTIFHUNG: u32 = 0x0002;

    #[repr(C)]
    struct TokenElevation {
        token_is_elevated: u32,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
        fn CloseHandle(hObject: *mut c_void) -> i32;
    }

    #[link(name = "advapi32")]
    extern "system" {
        fn OpenProcessToken(
            process_handle: *mut c_void,
            desired_access: u32,
            token_handle: *mut *mut c_void,
        ) -> i32;
        fn GetTokenInformation(
            token_handle: *mut c_void,
            token_information_class: u32,
            token_information: *mut c_void,
            token_information_length: u32,
            return_length: *mut u32,
        ) -> i32;
        fn RegOpenKeyExW(
            h_key: isize,
            lp_sub_key: *const u16,
            ul_options: u32,
            sam_desired: u32,
            phk_result: *mut isize,
        ) -> i32;
        fn RegQueryValueExW(
            h_key: isize,
            lp_value_name: *const u16,
            lp_reserved: *mut u32,
            lp_type: *mut u32,
            lp_data: *mut u8,
            lpcb_data: *mut u32,
        ) -> i32;
        fn RegSetValueExW(
            h_key: isize,
            lp_value_name: *const u16,
            reserved: u32,
            dw_type: u32,
            lp_data: *const u8,
            cb_data: u32,
        ) -> i32;
        fn RegEnumKeyExW(
            h_key: isize,
            dw_index: u32,
            lp_name: *mut u16,
            lpcch_name: *mut u32,
            lp_reserved: *mut u32,
            lp_class: *mut u16,
            lpcch_class: *mut u32,
            lpft_last_write_time: *mut u64,
        ) -> i32;
        fn RegCloseKey(h_key: isize) -> i32;
    }

    #[link(name = "user32")]
    extern "system" {
        fn SendMessageTimeoutW(
            h_wnd: isize,
            msg: u32,
            w_param: usize,
            l_param: isize,
            fu_flags: u32,
            u_timeout: u32,
            lpdw_result: *mut usize,
        ) -> isize;
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn env_hive_and_subkey(scope: Scope) -> (isize, &'static str) {
        match scope {
            Scope::User => (HKEY_CURRENT_USER, r"Environment"),
            Scope::Machine => (
                HKEY_LOCAL_MACHINE,
                r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment",
            ),
        }
    }

    pub fn is_elevated() -> bool {
        unsafe {
            let mut token: *mut c_void = std::ptr::null_mut();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
                return false;
            }
            let mut elevation = TokenElevation {
                token_is_elevated: 0,
            };
            let mut ret_len = 0u32;
            let ok = GetTokenInformation(
                token,
                TOKEN_ELEVATION_CLASS,
                (&mut elevation as *mut TokenElevation).cast(),
                std::mem::size_of::<TokenElevation>() as u32,
                &mut ret_len,
            );
            CloseHandle(token);
            ok != 0 && elevation.token_is_elevated != 0
        }
    }

    fn query_reg_string(hkey: isize, value_name: &str) -> Option<String> {
        let name_w = wide(value_name);
        let mut reg_type = 0u32;
        let mut size = 0u32;
        let res = unsafe {
            RegQueryValueExW(
                hkey,
                name_w.as_ptr(),
                std::ptr::null_mut(),
                &mut reg_type,
                std::ptr::null_mut(),
                &mut size,
            )
        };
        if res != ERROR_SUCCESS || size == 0 {
            return None;
        }
        let mut buf = vec![0u8; size as usize];
        let res = unsafe {
            RegQueryValueExW(
                hkey,
                name_w.as_ptr(),
                std::ptr::null_mut(),
                &mut reg_type,
                buf.as_mut_ptr(),
                &mut size,
            )
        };
        if res != ERROR_SUCCESS {
            return None;
        }
        let mut units: Vec<u16> = buf[..size as usize]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        if let Some(nul) = units.iter().position(|&c| c == 0) {
            units.truncate(nul);
        }
        Some(String::from_utf16_lossy(&units))
    }

    pub fn read_registry_path(scope: Scope) -> Result<Option<String>> {
        let (root, subkey) = env_hive_and_subkey(scope);
        let subkey_w = wide(subkey);
        let mut hkey = 0isize;
        let status = unsafe { RegOpenKeyExW(root, subkey_w.as_ptr(), 0, KEY_READ, &mut hkey) };
        if status == ERROR_FILE_NOT_FOUND {
            return Ok(None);
        }
        if status != ERROR_SUCCESS {
            return Err(SokhoError::PathUnsupported);
        }
        let val = query_reg_string(hkey, "Path");
        unsafe { RegCloseKey(hkey) };
        Ok(val)
    }

    pub fn append_registry_path(scope: Scope, dir: &Path) -> Result<()> {
        let current = read_registry_path(scope)?.unwrap_or_default();
        let current = current.trim_end_matches(';');
        let dir_str = dir.to_string_lossy();
        let new_value = if current.is_empty() {
            dir_str.to_string()
        } else {
            format!("{current};{dir_str}")
        };

        let (root, subkey) = env_hive_and_subkey(scope);
        let subkey_w = wide(subkey);
        let mut hkey = 0isize;
        let status =
            unsafe { RegOpenKeyExW(root, subkey_w.as_ptr(), 0, KEY_SET_VALUE, &mut hkey) };
        if status != ERROR_SUCCESS {
            return Err(if scope == Scope::Machine {
                SokhoError::AdminRequired
            } else {
                SokhoError::PathUnsupported
            });
        }

        let name_w = wide("Path");
        let val_w = wide(&new_value);
        let bytes: Vec<u8> = val_w.iter().flat_map(|u| u.to_le_bytes()).collect();
        let set_status = unsafe {
            RegSetValueExW(
                hkey,
                name_w.as_ptr(),
                0,
                REG_EXPAND_SZ,
                bytes.as_ptr(),
                bytes.len() as u32,
            )
        };
        unsafe { RegCloseKey(hkey) };
        if set_status != ERROR_SUCCESS {
            return Err(if scope == Scope::Machine {
                SokhoError::AdminRequired
            } else {
                SokhoError::PathUnsupported
            });
        }

        let env_w = wide("Environment");
        let mut result = 0usize;
        unsafe {
            SendMessageTimeoutW(
                HWND_BROADCAST,
                WM_SETTINGCHANGE,
                0,
                env_w.as_ptr() as isize,
                SMTO_ABORTIFHUNG,
                1000,
                &mut result,
            );
        }
        Ok(())
    }

    #[derive(Clone)]
    pub struct UninstallEntry {
        pub key_name: String,
        pub display_name: String,
        pub version: String,
        pub install_location: String,
        pub uninstall_cmd: String,
    }

    fn uninstall_roots(all_hives: bool) -> Vec<(isize, &'static str, u32)> {
        let mut roots = vec![(
            HKEY_CURRENT_USER,
            r"Software\Microsoft\Windows\CurrentVersion\Uninstall",
            KEY_READ,
        )];
        if all_hives {
            roots.push((
                HKEY_LOCAL_MACHINE,
                r"Software\Microsoft\Windows\CurrentVersion\Uninstall",
                KEY_READ | KEY_WOW64_64KEY,
            ));
            roots.push((
                HKEY_LOCAL_MACHINE,
                r"Software\Microsoft\Windows\CurrentVersion\Uninstall",
                KEY_READ | KEY_WOW64_32KEY,
            ));
        }
        roots
    }

    fn collect_uninstall_entries(all_hives: bool, require_uninstall: bool) -> HashMap<String, UninstallEntry> {
        let mut map = HashMap::new();
        for (hive, subkey, access) in uninstall_roots(all_hives) {
            let subkey_w = wide(subkey);
            let mut hkey = 0isize;
            if unsafe { RegOpenKeyExW(hive, subkey_w.as_ptr(), 0, access, &mut hkey) }
                != ERROR_SUCCESS
            {
                continue;
            }
            let mut idx = 0u32;
            loop {
                let mut name_buf = [0u16; 260];
                let mut name_len = name_buf.len() as u32;
                let res = unsafe {
                    RegEnumKeyExW(
                        hkey,
                        idx,
                        name_buf.as_mut_ptr(),
                        &mut name_len,
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                    )
                };
                if res == ERROR_NO_MORE_ITEMS {
                    break;
                }
                idx += 1;
                if res != ERROR_SUCCESS {
                    continue;
                }
                let child_name = String::from_utf16_lossy(&name_buf[..name_len as usize]);
                let child_w = wide(&child_name);
                let mut child_key = 0isize;
                if unsafe { RegOpenKeyExW(hkey, child_w.as_ptr(), 0, access, &mut child_key) }
                    != ERROR_SUCCESS
                {
                    continue;
                }
                let cmd = query_reg_string(child_key, "QuietUninstallString")
                    .or_else(|| query_reg_string(child_key, "UninstallString"));
                let display_name = query_reg_string(child_key, "DisplayName").unwrap_or_default();
                let version = query_reg_string(child_key, "DisplayVersion").unwrap_or_default();
                let install_location =
                    query_reg_string(child_key, "InstallLocation").unwrap_or_default();
                unsafe { RegCloseKey(child_key) };

                if require_uninstall && cmd.is_none() {
                    continue;
                }
                if !require_uninstall && display_name.trim().is_empty() {
                    continue;
                }
                let key_id = format!("{hive}:{access}:{child_name}");
                map.insert(
                    key_id,
                    UninstallEntry {
                        key_name: child_name,
                        display_name,
                        version,
                        install_location,
                        uninstall_cmd: cmd.unwrap_or_default(),
                    },
                );
            }
            unsafe { RegCloseKey(hkey) };
        }
        map
    }

    pub fn snapshot_uninstall_entries(scope: Scope) -> HashMap<String, UninstallEntry> {
        collect_uninstall_entries(scope == Scope::Machine || is_elevated(), true)
    }

    pub fn list_windows_installed_apps() -> Vec<UninstallEntry> {
        collect_uninstall_entries(true, false).into_values().collect()
    }

    pub fn detect_new_uninstall_command(
        scope: Scope,
        before: &HashMap<String, UninstallEntry>,
        package_name: &str,
    ) -> Option<String> {
        let after = snapshot_uninstall_entries(scope);
        let added: Vec<UninstallEntry> = after
            .into_iter()
            .filter(|(k, _)| !before.contains_key(k))
            .map(|(_, v)| v)
            .collect();
        if added.is_empty() {
            return None;
        }
        let target = package_name.to_ascii_lowercase();
        added
            .iter()
            .find(|e| {
                let dn = e.display_name.to_ascii_lowercase();
                !dn.is_empty() && (dn.contains(&target) || target.contains(&dn))
            })
            .or_else(|| (added.len() == 1).then(|| &added[0]))
            .map(|e| e.uninstall_cmd.clone())
    }
}

#[cfg(windows)]
use win32::{
    append_registry_path, detect_new_uninstall_command, list_windows_installed_apps,
    read_registry_path, snapshot_uninstall_entries,
};

#[cfg(not(windows))]
#[derive(Clone)]
struct UninstallEntry {
    key_name: String,
    display_name: String,
    version: String,
    install_location: String,
    uninstall_cmd: String,
}

#[cfg(not(windows))]
fn read_registry_path(_scope: Scope) -> Result<Option<String>> {
    Ok(std::env::var("PATH").ok())
}

#[cfg(not(windows))]
fn append_registry_path(_scope: Scope, _dir: &Path) -> Result<()> {
    Err(SokhoError::PathUnsupported)
}

#[cfg(not(windows))]
fn snapshot_uninstall_entries(_scope: Scope) -> HashMap<String, UninstallEntry> {
    HashMap::new()
}

#[cfg(not(windows))]
fn list_windows_installed_apps() -> Vec<UninstallEntry> {
    Vec::new()
}

#[cfg(not(windows))]
fn detect_new_uninstall_command(
    _scope: Scope,
    _before: &HashMap<String, UninstallEntry>,
    _package_name: &str,
) -> Option<String> {
    None
}

/// آیا برنامه با دسترسی مدیر اجرا شده است؟
pub fn is_elevated() -> bool {
    #[cfg(windows)]
    {
        win32::is_elevated()
    }
    #[cfg(not(windows))]
    {
        true
    }
}

/// آیا winget روی سیستم هست؟
pub fn winget_available() -> bool {
    Command::new("winget")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// آیا choco روی سیستم هست؟
pub fn choco_available() -> bool {
    Command::new("choco")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn escape_single_quotes(value: &str) -> String {
    value.replace('\'', "''")
}

fn github_headers() -> [(&'static str, &'static str); 2] {
    [
        ("User-Agent", "sokho-spm"),
        ("Accept", "application/vnd.github+json"),
    ]
}

fn url_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for b in input.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(*b as char);
        } else if *b == b' ' {
            out.push_str("%20");
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn http_get_text(url: &str, headers: &[(&str, &str)], timeout_secs: u32) -> Result<String> {
    let run_curl = |no_revoke: bool| {
        let mut cmd = Command::new("curl");
        cmd.arg("-fsSL")
            .arg("--compressed")
            .arg("--connect-timeout")
            .arg("3")
            .arg("-m")
            .arg(timeout_secs.to_string());
        if no_revoke {
            cmd.arg("--ssl-no-revoke");
        }
        for (k, v) in headers {
            cmd.arg("-H").arg(format!("{k}: {v}"));
        }
        cmd.arg(url).output()
    };

    match run_curl(false) {
        Ok(out) if out.status.success() => {
            return Ok(String::from_utf8_lossy(&out.stdout).to_string());
        }
        Ok(out) if out.status.code() == Some(35) => {
            if let Ok(retry) = run_curl(true) {
                if retry.status.success() {
                    return Ok(String::from_utf8_lossy(&retry.stdout).to_string());
                }
            }
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(SokhoError::Download(url.to_string(), err));
        }
        Ok(out) => {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(SokhoError::Download(
                url.to_string(),
                if err.is_empty() {
                    format!("curl code {}", out.status.code().unwrap_or(-1))
                } else {
                    err
                },
            ));
        }
        Err(e) => {
            let mut hdr_script = String::new();
            if !headers.is_empty() {
                let pairs: Vec<String> = headers
                    .iter()
                    .map(|(k, v)| {
                        format!(
                            "'{}'='{}'",
                            escape_single_quotes(k),
                            escape_single_quotes(v)
                        )
                    })
                    .collect();
                hdr_script = format!(" -Headers @{{{}}}", pairs.join("; "));
            }
            let script = format!(
                "$ProgressPreference = 'SilentlyContinue'; (Invoke-WebRequest -Uri '{}' -TimeoutSec {timeout_secs} -UseBasicParsing{hdr_script}).Content",
                escape_single_quotes(url)
            );
            let out = Command::new("powershell")
                .args(["-NoProfile", "-NonInteractive", "-Command", &script])
                .output()
                .map_err(|_| SokhoError::Download(url.to_string(), e.to_string()))?;
            if out.status.success() {
                Ok(String::from_utf8_lossy(&out.stdout).to_string())
            } else {
                Err(SokhoError::Download(
                    url.to_string(),
                    String::from_utf8_lossy(&out.stderr).trim().to_string(),
                ))
            }
        }
    }
}

fn search_winget_hits(query: &str) -> Vec<SearchHit> {
    if !winget_available() {
        return Vec::new();
    }
    let Ok(out) = Command::new("winget")
        .args([
            "search",
            query,
            "--count",
            "25",
            "--accept-source-agreements",
        ])
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&out.stdout);
    parse_winget_search_output(&text)
}

/// تحلیل جدول خروجی دستور `winget search`
pub fn parse_winget_search_output(raw: &str) -> Vec<SearchHit> {
    let lines: Vec<&str> = raw
        .split(['\r', '\n'])
        .map(|l| l.trim_end())
        .filter(|l| !l.trim().is_empty())
        .collect();

    let Some(sep_idx) = lines
        .iter()
        .position(|l| l.trim().len() >= 20 && l.trim().chars().all(|c| c == '-'))
    else {
        return Vec::new();
    };
    if sep_idx == 0 {
        return Vec::new();
    }
    let header = lines[sep_idx - 1];
    let col_id = find_header_col(header, "Id");
    let col_ver = find_header_col(header, "Version");
    let col_match = find_header_col(header, "Match");
    let col_source = find_header_col(header, "Source");

    let (Some(id_start), Some(ver_start)) = (col_id, col_ver) else {
        return Vec::new();
    };
    if id_start >= ver_start {
        return Vec::new();
    }

    let mut hits = Vec::new();
    for &line in &lines[sep_idx + 1..] {
        let trimmed = line.trim();
        if trimmed.starts_with('<') || trimmed.starts_with("No package found") {
            break;
        }
        let chars: Vec<char> = line.chars().collect();
        if chars.len() <= id_start {
            continue;
        }

        let mut name = slice_chars(&chars, 0, id_start).trim().to_string();
        let ver_end = col_match.or(col_source).unwrap_or(chars.len());
        let mut id = slice_chars(&chars, id_start, ver_start).trim().to_string();
        let mut version = slice_chars(&chars, ver_start, ver_end).trim().to_string();
        let mut summary = match (col_match, col_source) {
            (Some(m), Some(s)) if s > m => slice_chars(&chars, m, s).trim().to_string(),
            (Some(m), None) => slice_chars(&chars, m, chars.len()).trim().to_string(),
            _ => String::new(),
        };
        let mut source_name = col_source
            .map(|s| slice_chars(&chars, s, chars.len()).trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "winget".to_string());

        // اصلاح در صورت جابجایی ستون به‌دلیل کاراکترهای پهن یونیکد یا …
        if id.is_empty() || id.contains(char::is_whitespace) {
            if let Some((n, i, v, s, src)) = fallback_parse_winget_row(trimmed) {
                name = n;
                id = i;
                version = v;
                summary = s;
                source_name = src;
            } else {
                continue;
            }
        }

        if name.is_empty() {
            name = id.clone();
        }
        if version.is_empty() {
            version = "latest".to_string();
        }

        let is_store = source_name.eq_ignore_ascii_case("msstore");
        hits.push(SearchHit {
            install_target: if is_store {
                format!("msstore:{id}")
            } else {
                id.clone()
            },
            id,
            name,
            version,
            origin: if is_store {
                SearchOrigin::MsStore
            } else {
                SearchOrigin::Winget
            },
            source_detail: source_name.to_ascii_lowercase(),
            summary,
            installable: true,
        });
    }
    hits
}

fn find_header_col(header: &str, token: &str) -> Option<usize> {
    let h_chars: Vec<char> = header.chars().collect();
    let t_chars: Vec<char> = token.chars().collect();
    if t_chars.is_empty() || h_chars.len() < t_chars.len() {
        return None;
    }
    for i in 0..=h_chars.len() - t_chars.len() {
        let before_ok = i == 0 || h_chars[i - 1].is_whitespace();
        let after_ok = i + t_chars.len() == h_chars.len()
            || h_chars[i + t_chars.len()].is_whitespace();
        if before_ok
            && after_ok
            && h_chars[i..i + t_chars.len()]
                .iter()
                .zip(&t_chars)
                .all(|(a, b)| a.eq_ignore_ascii_case(b))
        {
            return Some(i);
        }
    }
    None
}

fn slice_chars(chars: &[char], start: usize, end: usize) -> String {
    if start >= chars.len() || start >= end {
        return String::new();
    }
    chars[start..end.min(chars.len())].iter().collect()
}

fn fallback_parse_winget_row(line: &str) -> Option<(String, String, String, String, String)> {
    let tokens: Vec<&str> = line.split_whitespace().collect();
    if tokens.len() < 3 {
        return None;
    }
    let mut end = tokens.len();
    let source = if matches!(tokens[end - 1], "winget" | "msstore") {
        end -= 1;
        tokens[end].to_string()
    } else {
        "winget".to_string()
    };

    // حذف ستون Match (مثلاً Tag: vlc یا Moniker: vlc)
    let mut match_txt = String::new();
    for i in (1..end).rev() {
        if matches!(tokens[i], "Tag:" | "Moniker:" | "Command:" | "Name:") {
            match_txt = tokens[i..end].join(" ");
            end = i;
            break;
        }
    }
    if end < 3 {
        return None;
    }
    let version = tokens[end - 1].to_string();
    let id = tokens[end - 2].to_string();
    let name = tokens[..end - 2].join(" ");
    Some((name, id, version, match_txt, source))
}

fn scoop_slug(input: &str) -> String {
    let s: String = input
        .trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else if c.is_whitespace() {
                '-'
            } else {
                '\0'
            }
        })
        .filter(|&c| c != '\0')
        .collect();
    s.trim_matches(['-', '.']).to_string()
}

fn search_local_scoop_cli(query: &str) -> Option<Vec<SearchHit>> {
    let out = Command::new("cmd")
        .args(["/C", "scoop", "search", query])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut bucket = "Main".to_string();
    let mut hits = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("Results") || trimmed.starts_with("Name") || trimmed.starts_with("---") {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix('\'') {
            if let Some((b, _)) = rest.split_once('\'') {
                bucket = b.to_string();
            }
            continue;
        }
        let parts: Vec<&str> = trimmed.split_whitespace().collect();
        if parts.len() >= 2 && !parts[0].contains('(') {
            let name = parts[0];
            let ver = parts[1].trim_matches(['(', ')']);
            let b = parts.get(2).copied().unwrap_or(&bucket);
            hits.push(SearchHit {
                id: format!("{b}/{name}"),
                name: name.to_string(),
                version: ver.to_string(),
                origin: SearchOrigin::Scoop,
                source_detail: format!("scoop/{}", b.to_ascii_lowercase()),
                summary: "Scoop local bucket".to_string(),
                install_target: format!("scoop:{b}/{name}"),
                installable: true,
            });
        }
    }
    Some(hits)
}

fn probe_scoop_bucket(bucket: &str, slug: &str) -> Option<SearchHit> {
    if slug.is_empty() {
        return None;
    }
    let manifest = fetch_scoop_manifest(bucket, slug).ok()?;
    let version = manifest
        .get("version")
        .and_then(|v| v.as_str())
        .unwrap_or("latest")
        .to_string();
    let desc = manifest
        .get("description")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    Some(SearchHit {
        id: format!("{bucket}/{slug}"),
        name: slug.to_string(),
        version,
        origin: SearchOrigin::Scoop,
        source_detail: format!("scoop/{}", bucket.to_ascii_lowercase()),
        summary: desc,
        install_target: format!("scoop:{bucket}/{slug}"),
        installable: true,
    })
}

fn fetch_scoop_manifest(bucket: &str, app: &str) -> Result<serde_json::Value> {
    let bucket_title = match bucket.to_ascii_lowercase().as_str() {
        "main" => "Main",
        "extras" => "Extras",
        "nonportable" => "Nonportable",
        "versions" => "Versions",
        _ => bucket,
    };
    let url = format!(
        "https://raw.githubusercontent.com/ScoopInstaller/{bucket_title}/master/bucket/{app}.json"
    );
    let text = http_get_text(&url, &[("User-Agent", "sokho-spm")], 4)?;
    Ok(serde_json::from_str(&text)?)
}

fn fetch_scoop_bucket_names(bucket: &str) -> Option<Vec<String>> {
    let tree_url = format!(
        "https://api.github.com/repos/ScoopInstaller/{bucket}/git/trees/master:bucket"
    );
    let tree_txt = http_get_text(&tree_url, &github_headers(), 6).ok()?;
    let tree_json: serde_json::Value = serde_json::from_str(&tree_txt).ok()?;
    let names: Vec<String> = tree_json
        .get("tree")?
        .as_array()?
        .iter()
        .filter_map(|item| {
            let p = item.get("path")?.as_str()?;
            p.strip_suffix(".json").map(|s| s.to_string())
        })
        .collect();
    Some(names)
}

fn scoop_first_string(val: Option<&serde_json::Value>) -> Option<String> {
    match val? {
        serde_json::Value::String(s) => Some(s.clone()),
        serde_json::Value::Array(arr) => arr.iter().find_map(|item| match item {
            serde_json::Value::String(s) => Some(s.clone()),
            serde_json::Value::Array(inner) => inner.first()?.as_str().map(|s| s.to_string()),
            _ => None,
        }),
        _ => None,
    }
}

fn scoop_json_to_manifest(
    bucket: &str,
    app: &str,
    val: &serde_json::Value,
) -> Result<PackageManifest> {
    let version = val
        .get("version")
        .and_then(|v| v.as_str())
        .unwrap_or("latest")
        .to_string();
    let arch64 = val.get("architecture").and_then(|a| a.get("64bit"));

    let raw_url = scoop_first_string(arch64.and_then(|a| a.get("url")))
        .or_else(|| scoop_first_string(val.get("url")))
        .ok_or_else(|| SokhoError::InvalidSource(format!("scoop:{bucket}/{app}")))?;

    let clean_url = raw_url.split('#').next().unwrap_or(&raw_url).to_string();
    let raw_hash = scoop_first_string(arch64.and_then(|a| a.get("hash")))
        .or_else(|| scoop_first_string(val.get("hash")))
        .unwrap_or_default();
    let sha256 = normalize_scoop_sha256(&raw_hash);

    let bin_raw = scoop_first_string(arch64.and_then(|a| a.get("bin")))
        .or_else(|| scoop_first_string(val.get("bin")))
        .unwrap_or_default();
    let executable = if bin_raw.is_empty() {
        String::new()
    } else {
        Path::new(&bin_raw)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(&bin_raw)
            .to_string()
    };

    Ok(PackageManifest {
        id: format!(
            "scoop.{}.{}",
            sanitize_component(bucket).to_ascii_lowercase(),
            sanitize_component(app).to_ascii_lowercase()
        ),
        name: app.to_string(),
        version,
        source_url_or_path: clean_url,
        executable,
        sha256,
        allowed_scopes: vec![Scope::User, Scope::Machine],
        silent_args: Vec::new(),
        aliases: Vec::new(),
    })
}

fn normalize_scoop_sha256(raw: &str) -> String {
    let trimmed = raw.trim();
    let candidate = trimmed
        .strip_prefix("sha256:")
        .or_else(|| trimmed.strip_prefix("SHA256:"))
        .unwrap_or(trimmed);
    if candidate.len() == 64 && candidate.chars().all(|c| c.is_ascii_hexdigit()) {
        candidate.to_ascii_lowercase()
    } else {
        String::new()
    }
}

fn search_choco_hits(query: &str) -> Vec<SearchHit> {
    let mut hits = Vec::new();
    let local_choco = choco_available();
    if local_choco {
        if let Ok(out) = Command::new("choco")
            .args(["search", query, "--limit-output"])
            .output()
        {
            if out.status.success() {
                for line in String::from_utf8_lossy(&out.stdout).lines().take(15) {
                    let Some((id, ver)) = line.trim().split_once('|') else {
                        continue;
                    };
                    if id.is_empty() {
                        continue;
                    }
                    hits.push(SearchHit {
                        id: id.to_string(),
                        name: id.to_string(),
                        version: ver.to_string(),
                        origin: SearchOrigin::Chocolatey,
                        source_detail: "choco".to_string(),
                        summary: "Chocolatey local source".to_string(),
                        install_target: format!("choco:{id}"),
                        installable: true,
                    });
                }
                if !hits.is_empty() {
                    return hits;
                }
            }
        }
    }

    let q_safe = url_encode(&query.replace('\'', ""));
    let url = format!(
        "https://community.chocolatey.org/api/v2/Packages()?$filter=IsLatestVersion%20and%20substringof(%27{q_safe}%27,tolower(Id))&$top=10&$select=Id,Version,Title"
    );
    let Ok(txt) = http_get_text(&url, &[("Accept", "application/json")], 3) else {
        return hits;
    };
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&txt) else {
        return hits;
    };
    let items = json
        .get("d")
        .and_then(|d| d.get("results").or(Some(d)))
        .and_then(|v| v.as_array());
    let Some(arr) = items else {
        return hits;
    };
    for item in arr {
        let Some(id) = item.get("Id").and_then(|v| v.as_str()) else {
            continue;
        };
        let version = item
            .get("Version")
            .and_then(|v| v.as_str())
            .unwrap_or("latest")
            .to_string();
        let title = item
            .get("Title")
            .and_then(|v| v.as_str())
            .unwrap_or(id)
            .to_string();
        hits.push(SearchHit {
            id: id.to_string(),
            name: title,
            version,
            origin: SearchOrigin::Chocolatey,
            source_detail: "chocolatey".to_string(),
            summary: if local_choco {
                "Chocolatey package".to_string()
            } else {
                "Chocolatey (نیازمند نصب choco)".to_string()
            },
            install_target: format!("choco:{id}"),
            installable: local_choco,
        });
    }
    hits
}

fn search_github_hits(query: &str) -> Vec<SearchHit> {
    let encoded = url_encode(query);
    let url = format!(
        "https://api.github.com/search/repositories?q={encoded}&per_page=8"
    );
    let Ok(txt) = http_get_text(&url, &github_headers(), 5) else {
        return Vec::new();
    };
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&txt) else {
        return Vec::new();
    };
    let Some(items) = json.get("items").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    let mut hits = Vec::new();
    for item in items {
        if item.get("archived").and_then(|v| v.as_bool()) == Some(true) {
            continue;
        }
        let Some(full_name) = item.get("full_name").and_then(|v| v.as_str()) else {
            continue;
        };
        let name = item
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or(full_name)
            .to_string();
        let stars = item
            .get("stargazers_count")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let desc = item
            .get("description")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        hits.push(SearchHit {
            id: full_name.to_string(),
            name,
            version: "release".to_string(),
            origin: SearchOrigin::GitHub,
            source_detail: format!("github ★{stars}"),
            summary: desc,
            install_target: format!("github:{full_name}"),
            installable: true,
        });
    }
    hits
}

/// انتخاب مناسب‌ترین فایل نصب ویندوز از دارایی‌های انتشار گیت‌هاب
pub fn select_github_release_asset(assets: &[serde_json::Value]) -> Option<String> {
    let mut best: Option<(i32, String)> = None;
    for asset in assets {
        let Some(name) = asset.get("name").and_then(|v| v.as_str()) else {
            continue;
        };
        let Some(url) = asset
            .get("browser_download_url")
            .and_then(|v| v.as_str())
        else {
            continue;
        };
        let lower = name.to_ascii_lowercase();
        if [
            ".sha256", ".sha512", ".md5", ".sig", ".asc", ".txt", ".md", ".blockmap", ".pdb",
            ".deb", ".rpm", ".dmg", ".pkg", ".appimage", ".apk", ".ipa", ".snap", ".flatpak",
        ]
        .iter()
        .any(|bad| lower.ends_with(bad))
        {
            continue;
        }
        if [
            "linux", "darwin", "macos", "osx", "freebsd", "openbsd", "netbsd", "android",
            "ubuntu", "debian", "fedora", "archlinux", "source",
        ]
        .iter()
        .any(|bad| lower.contains(bad))
        {
            continue;
        }

        let mut score = if lower.ends_with(".msi") {
            40
        } else if lower.ends_with(".exe") {
            35
        } else if lower.ends_with(".zip") {
            30
        } else if lower.ends_with(".7z") {
            25
        } else if lower.ends_with(".tar.gz") || lower.ends_with(".tgz") {
            15
        } else if lower.ends_with(".msix") || lower.ends_with(".appx") {
            28
        } else {
            continue;
        };

        if lower.contains("win64")
            || lower.contains("windows")
            || lower.contains("pc-windows")
            || lower.contains("win32")
            || lower.contains("-win")
            || lower.contains("_win")
        {
            score += 40;
        }
        if lower.contains("x86_64") || lower.contains("amd64") || lower.contains("x64") {
            score += 30;
        }
        if lower.contains("arm64") || lower.contains("aarch64") {
            score -= 25;
        }
        if lower.contains("portable") {
            score += 5;
        }

        if best.as_ref().map(|(b, _)| score > *b).unwrap_or(true) {
            best = Some((score, url.to_string()));
        }
    }
    best.map(|(_, url)| url)
}

fn search_local_hits(query: &str) -> Vec<SearchHit> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    let mut hits = Vec::new();
    let mut seen_paths = HashSet::new();

    // 1) جستجو در دایرکتوری‌های PATH
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let Ok(rd) = fs::read_dir(&dir) else {
                continue;
            };
            for entry in rd.flatten() {
                let path = entry.path();
                let Some(fname) = path.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                let ext = extension_of(fname);
                if !matches!(ext.as_str(), "exe" | "cmd" | "bat" | "ps1") {
                    continue;
                }
                if fname.to_ascii_lowercase().contains(&q) {
                    let key = path.to_string_lossy().to_ascii_lowercase();
                    if seen_paths.insert(key) {
                        hits.push(SearchHit {
                            id: fname.to_string(),
                            name: stem_of(fname),
                            version: "local".to_string(),
                            origin: SearchOrigin::Local,
                            source_detail: "PATH".to_string(),
                            summary: path.display().to_string(),
                            install_target: String::new(),
                            installable: false,
                        });
                        if hits.len() >= 15 {
                            return hits;
                        }
                    }
                }
            }
        }
    }

    // 2) جستجو در منوی استارت ویندوز
    let mut start_dirs = Vec::new();
    if let Some(appdata) = std::env::var_os("APPDATA") {
        start_dirs.push(
            PathBuf::from(appdata)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs"),
        );
    }
    if let Some(progdata) = std::env::var_os("ProgramData") {
        start_dirs.push(
            PathBuf::from(progdata)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs"),
        );
    }

    for root in start_dirs {
        let mut queue = VecDeque::from([(root, 0usize)]);
        while let Some((dir, depth)) = queue.pop_front() {
            if depth > 4 {
                continue;
            }
            let Ok(rd) = fs::read_dir(&dir) else {
                continue;
            };
            for entry in rd.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    queue.push_back((path, depth + 1));
                    continue;
                }
                let Some(fname) = path.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                if fname.to_ascii_lowercase().contains(&q) {
                    let key = path.to_string_lossy().to_ascii_lowercase();
                    if seen_paths.insert(key) {
                        hits.push(SearchHit {
                            id: fname.to_string(),
                            name: stem_of(fname),
                            version: "shortcut".to_string(),
                            origin: SearchOrigin::Local,
                            source_detail: "start-menu".to_string(),
                            summary: path.display().to_string(),
                            install_target: String::new(),
                            installable: false,
                        });
                        if hits.len() >= 25 {
                            return hits;
                        }
                    }
                }
            }
        }
    }

    // 3) فایل‌ها و پوشه‌های مسیر جاری
    if let Ok(rd) = fs::read_dir(".") {
        for entry in rd.flatten() {
            let path = entry.path();
            let Some(fname) = path.file_name().and_then(|n| n.to_str()).map(|s| s.to_string()) else {
                continue;
            };
            if fname.to_ascii_lowercase().contains(&q) {
                let abs = fs::canonicalize(&path).unwrap_or(path);
                let abs_str = abs.display().to_string();
                let clean_path = abs_str.strip_prefix(r"\\?\").unwrap_or(&abs_str).to_string();
                let installable = abs.is_file()
                    && matches!(
                        extension_of(&fname).as_str(),
                        "exe" | "msi" | "msix" | "appx" | "msu" | "zip" | "7z" | "rar" | "tar"
                            | "gz"
                    );
                hits.push(SearchHit {
                    id: fname.clone(),
                    name: stem_of(&fname),
                    version: "file".to_string(),
                    origin: SearchOrigin::Local,
                    source_detail: "cwd".to_string(),
                    summary: clean_path.clone(),
                    install_target: if installable {
                        clean_path
                    } else {
                        String::new()
                    },
                    installable,
                });
                if hits.len() >= 30 {
                    break;
                }
            }
        }
    }

    hits
}

fn origin_priority(origin: SearchOrigin) -> u8 {
    match origin {
        SearchOrigin::Registry => 0,
        SearchOrigin::Winget => 1,
        SearchOrigin::MsStore => 2,
        SearchOrigin::Scoop => 3,
        SearchOrigin::GitHub => 4,
        SearchOrigin::Chocolatey => 5,
        SearchOrigin::Installed => 6,
        SearchOrigin::Local => 7,
    }
}

fn hit_match_rank(hit: &SearchHit, q_lower: &str) -> u8 {
    if q_lower.is_empty() {
        return 1;
    }
    let name_l = hit.name.to_ascii_lowercase();
    let id_l = hit.id.to_ascii_lowercase();
    if name_l == q_lower || id_l == q_lower {
        0
    } else if name_l.starts_with(q_lower) || id_l.starts_with(q_lower) {
        1
    } else if name_l.contains(q_lower) || id_l.contains(q_lower) {
        2
    } else {
        3
    }
}

fn rank_search_hits(hits: &mut Vec<SearchHit>, query: &str) {
    let q_lower = query.trim().to_ascii_lowercase();
    let mut seen = HashSet::new();
    hits.retain(|h| seen.insert((h.origin, h.id.to_ascii_lowercase())));
    hits.sort_by(|a, b| {
        hit_match_rank(a, &q_lower)
            .cmp(&hit_match_rank(b, &q_lower))
            .then_with(|| origin_priority(a.origin).cmp(&origin_priority(b.origin)))
            .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
    });
}

