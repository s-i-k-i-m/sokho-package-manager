use sokho_core::{
    is_elevated, split_command_args, AnyInstall, Scope, SearchOrigin, SokhoEngine, SourceMode,
};
use std::path::Path;
use std::process::Command;

const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, PartialEq, Eq)]
struct Cli {
    scope: Scope,
    json: bool,
    command: Commands,
}

#[derive(Debug, PartialEq, Eq)]
enum Commands {
    Search {
        query: String,
        sources: Option<String>,
        offline: bool,
    },
    Install {
        target: String,
        local: bool,
        any: bool,
        interactive: bool,
        name: Option<String>,
        executable: Option<String>,
        args: Option<String>,
        sha256: Option<String>,
        no_winget: bool,
    },
    Uninstall {
        package: String,
    },
    List,
    Path {
        add: bool,
    },
    SelfInstall {
        add_path: bool,
    },
    Clean,
}

enum ParseOutcome {
    Run(Cli),
    Help,
    Version,
}

fn help_text() -> &'static str {
    "\
SPM (SOKHO Package Manager) - search everywhere & install any Windows program

Usage:
  spm [OPTIONS] <COMMAND>

Commands:
  search [QUERY]        جستجوی همه‌جا (رجیستری، winget، msstore، scoop، گیت‌هاب، سیستم)
  install <TARGET>      نصب برنامه از رجیستری، winget، scoop:..، github:..، URL یا فایل
  uninstall <PACKAGE>   حذف بسته نصب‌شده
  list                  نمایش بسته‌های نصب‌شده
  path [--add]          نمایش یا افزودن پوشه شیم‌ها به PATH
  self-install          نصب SPM در پوشه bin (--add-path برای افزودن به PATH)
  clean                 پاک‌سازی فایل‌های موقت دانلود

Global Options:
  --scope <user|machine>  محدوده نصب (پیش‌فرض: user)
  --json                  خروجی JSON
  -h, --help              نمایش راهنما
  -V, --version           نمایش نسخه

Search Options:
  --source <LIST>         فیلتر منابع با کاما: all,registry,winget,msstore,scoop,choco,github,installed,local
  --offline               فقط جستجو در منابع محلی (registry,installed,local)

Install Options:
  --local                 فایل مانیفست محلی (.json)
  --any                   اجبار به نصب مستقیم از URL یا فایل
  --interactive           اجرای نصب‌کننده با رابط گرافیکی
  --name <NAME>           نام نمایشی دلخواه
  --exe <FILE>            نام/مسیر فایل اجرایی داخل بسته
  --args <ARGS>           آرگومان‌های نصب‌کننده (مثلاً --args \"/VERYSILENT\")
  --sha256 <HASH>         بررسی هش SHA-256 فایل منبع
  --no-winget             استفاده نکردن از winget"
}

fn next_flag_value<'a>(
    flag: &str,
    inline: Option<&'a str>,
    iter: &mut std::iter::Peekable<std::slice::Iter<'a, String>>,
) -> Result<String, String> {
    if let Some(val) = inline {
        return Ok(val.to_string());
    }
    iter.next()
        .cloned()
        .ok_or_else(|| format!("مقدار برای گزینه '{flag}' مشخص نشده است."))
}

fn parse_scope(value: &str) -> Result<Scope, String> {
    match value.trim().to_ascii_lowercase().as_str() {
        "user" => Ok(Scope::User),
        "machine" => Ok(Scope::Machine),
        other => Err(format!("محدوده نامعتبر '{other}' (فقط user یا machine)")),
    }
}

fn parse_search_origins(sources: Option<&str>, offline: bool) -> Result<Vec<SearchOrigin>, String> {
    if offline {
        return Ok(SearchOrigin::offline().to_vec());
    }
    let Some(raw) = sources else {
        return Ok(SearchOrigin::all().to_vec());
    };
    let mut out = Vec::new();
    for part in raw.split(',') {
        let p = part.trim();
        if p.is_empty() {
            continue;
        }
        if p.eq_ignore_ascii_case("all") {
            return Ok(SearchOrigin::all().to_vec());
        }
        let origin = SearchOrigin::parse(p)
            .ok_or_else(|| format!("منبع جستجوی ناشناخته: '{p}'"))?;
        if !out.contains(&origin) {
            out.push(origin);
        }
    }
    if out.is_empty() {
        return Err("حداقل یک منبع جستجو مشخص کنید.".to_string());
    }
    Ok(out)
}

fn parse_args(raw: &[String]) -> Result<ParseOutcome, String> {
    let mut scope = Scope::User;
    let mut json = false;
    let mut positional: Vec<String> = Vec::new();

    let mut sources: Option<String> = None;
    let mut offline = false;
    let mut local = false;
    let mut any = false;
    let mut interactive = false;
    let mut name: Option<String> = None;
    let mut executable: Option<String> = None;
    let mut args_opt: Option<String> = None;
    let mut sha256: Option<String> = None;
    let mut no_winget = false;
    let mut add = false;
    let mut add_path = false;
    let mut after_double_dash = false;

    let mut iter = raw.iter().peekable();
    while let Some(token) = iter.next() {
        if after_double_dash {
            positional.push(token.clone());
            continue;
        }
        if token == "--" {
            after_double_dash = true;
            continue;
        }
        if token == "-h" || token == "--help" {
            return Ok(ParseOutcome::Help);
        }
        if token == "-V" || token == "--version" {
            return Ok(ParseOutcome::Version);
        }
        if token == "--json" {
            json = true;
            continue;
        }
        if let Some(val) = token.strip_prefix("--scope=") {
            scope = parse_scope(val)?;
            continue;
        }
        if token == "--scope" {
            let val = next_flag_value("--scope", None, &mut iter)?;
            scope = parse_scope(&val)?;
            continue;
        }

        if token.starts_with('-') && token.len() > 1 {
            let (flag, inline) = match token.split_once('=') {
                Some((f, v)) => (f, Some(v)),
                None => (token.as_str(), None),
            };
            match flag {
                "--offline" if inline.is_none() => offline = true,
                "--source" | "--sources" => {
                    sources = Some(next_flag_value(flag, inline, &mut iter)?)
                }
                "--local" if inline.is_none() => local = true,
                "--any" if inline.is_none() => any = true,
                "--interactive" if inline.is_none() => interactive = true,
                "--no-winget" if inline.is_none() => no_winget = true,
                "--add" if inline.is_none() => add = true,
                "--add-path" if inline.is_none() => add_path = true,
                "--name" => name = Some(next_flag_value(flag, inline, &mut iter)?),
                "--exe" | "--executable" => {
                    executable = Some(next_flag_value(flag, inline, &mut iter)?)
                }
                "--args" => args_opt = Some(next_flag_value(flag, inline, &mut iter)?),
                "--sha256" => sha256 = Some(next_flag_value(flag, inline, &mut iter)?),
                _ => return Err(format!("گزینه ناشناخته: {token}")),
            }
            continue;
        }

        positional.push(token.clone());
    }

    if positional.is_empty() {
        return Ok(ParseOutcome::Help);
    }

    let sub = positional[0].as_str();
    let rest = &positional[1..];
    let ensure_no_install_flags = |cmd: &str| -> Result<(), String> {
        if local
            || any
            || interactive
            || name.is_some()
            || executable.is_some()
            || args_opt.is_some()
            || sha256.is_some()
            || no_winget
        {
            return Err(format!("گزینه‌های نصب برای دستور '{cmd}' معتبر نیستند."));
        }
        Ok(())
    };
    let ensure_no_search_flags = |cmd: &str| -> Result<(), String> {
        if sources.is_some() || offline {
            return Err(format!("گزینه‌های جستجو برای دستور '{cmd}' معتبر نیستند."));
        }
        Ok(())
    };

    let command = match sub {
        "search" => {
            ensure_no_install_flags("search")?;
            if add || add_path {
                return Err("گزینه نامعتبر برای دستور 'search'.".to_string());
            }
            let query = rest.join(" ");
            Commands::Search {
                query,
                sources,
                offline,
            }
        }
        "install" => {
            ensure_no_search_flags("install")?;
            if add || add_path {
                return Err("گزینه نامعتبر برای دستور 'install'.".to_string());
            }
            if rest.len() != 1 {
                return Err("دستور install دقیقاً یک هدف می‌گیرد: spm install <TARGET>".to_string());
            }
            Commands::Install {
                target: rest[0].clone(),
                local,
                any,
                interactive,
                name,
                executable,
                args: args_opt,
                sha256,
                no_winget,
            }
        }
        "uninstall" => {
            ensure_no_install_flags("uninstall")?;
            ensure_no_search_flags("uninstall")?;
            if add || add_path {
                return Err("گزینه نامعتبر برای دستور 'uninstall'.".to_string());
            }
            if rest.len() != 1 {
                return Err(
                    "دستور uninstall دقیقاً یک نام/شناسه می‌گیرد: spm uninstall <PACKAGE>"
                        .to_string(),
                );
            }
            Commands::Uninstall {
                package: rest[0].clone(),
            }
        }
        "list" => {
            ensure_no_install_flags("list")?;
            ensure_no_search_flags("list")?;
            if add || add_path || !rest.is_empty() {
                return Err("دستور list آرگومان اضافی نمی‌گیرد.".to_string());
            }
            Commands::List
        }
        "path" => {
            ensure_no_install_flags("path")?;
            ensure_no_search_flags("path")?;
            if add_path || !rest.is_empty() {
                return Err("دستور path فقط --add را می‌پذیرد.".to_string());
            }
            Commands::Path { add }
        }
        "self-install" => {
            ensure_no_install_flags("self-install")?;
            ensure_no_search_flags("self-install")?;
            if add || !rest.is_empty() {
                return Err("دستور self-install فقط --add-path را می‌پذیرد.".to_string());
            }
            Commands::SelfInstall { add_path }
        }
        "clean" => {
            ensure_no_install_flags("clean")?;
            ensure_no_search_flags("clean")?;
            if add || add_path || !rest.is_empty() {
                return Err("دستور clean آرگومان اضافی نمی‌گیرد.".to_string());
            }
            Commands::Clean
        }
        other => return Err(format!("دستور ناشناخته: '{other}'. از --help استفاده کنید.")),
    };

    Ok(ParseOutcome::Run(Cli {
        scope,
        json,
        command,
    }))
}

fn print_json<T: serde::Serialize>(value: &T) {
    match serde_json::to_string_pretty(value) {
        Ok(text) => println!("{text}"),
        Err(err) => {
            eprintln!("خطا در ساخت JSON: {err}");
            std::process::exit(1);
        }
    }
}

fn fail(json: bool, message: impl std::fmt::Display) -> ! {
    if json {
        let obj = serde_json::json!({ "error": message.to_string() });
        eprintln!(
            "{}",
            serde_json::to_string_pretty(&obj)
                .unwrap_or_else(|_| format!("{{\"error\":\"{message}\"}}"))
        );
    } else {
        eprintln!("{message}");
    }
    std::process::exit(1);
}

fn has_package_prefix(target: &str) -> bool {
    let lower = target.trim().to_ascii_lowercase();
    ["scoop:", "github:", "msstore:", "winget:", "choco:"]
        .iter()
        .any(|p| lower.starts_with(p))
}

fn looks_like_source(target: &str) -> bool {
    let trimmed = target.trim();
    if has_package_prefix(trimmed) {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("file://")
        || lower.contains('\\')
        || Path::new(trimmed).exists()
    {
        return true;
    }
    if lower.contains('/') {
        // مثل ./app یا dir/app.zip؛ اما نام owner/repo برای گیت‌هاب را فایل در نظر نگیر
        return lower.starts_with('.')
            || lower.starts_with('/')
            || lower.contains(':');
    }
    const SOURCE_EXTS: &[&str] = &[
        ".exe", ".msi", ".msix", ".appx", ".msu", ".zip", ".7z", ".rar", ".tar", ".gz", ".tgz",
        ".xz", ".bz2", ".zst", ".json",
    ];
    SOURCE_EXTS.iter().any(|ext| lower.ends_with(ext))
}

fn command_needs_elevation(command: &Commands) -> bool {
    matches!(
        command,
        Commands::Install { .. }
            | Commands::Uninstall { .. }
            | Commands::Path { add: true }
            | Commands::SelfInstall { .. }
            | Commands::Clean
    )
}

/// اجرای دوباره برنامه با پنجره UAC و انتظار برای پایان آن
fn relaunch_elevated() -> std::io::Result<i32> {
    let exe = std::env::current_exe()?;
    let args: Vec<String> = std::env::args().skip(1).collect();
    let ps_quote = |s: &str| format!("'{}'", s.replace('\'', "''"));
    let script = if args.is_empty() {
        format!(
            "$p = Start-Process -FilePath {} -Verb RunAs -Wait -PassThru; exit $p.ExitCode",
            ps_quote(&exe.display().to_string())
        )
    } else {
        let ps_args = args
            .iter()
            .map(|a| ps_quote(a))
            .collect::<Vec<_>>()
            .join(", ");
        format!(
            "$p = Start-Process -FilePath {} -ArgumentList @({ps_args}) -Verb RunAs -Wait -PassThru; exit $p.ExitCode",
            ps_quote(&exe.display().to_string())
        )
    };
    let status = Command::new("powershell")
        .args(["-NoProfile", "-Command", &script])
        .status()?;
    Ok(status.code().unwrap_or(1))
}

fn main() {
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    let cli = match parse_args(&raw_args) {
        Ok(ParseOutcome::Help) => {
            println!("{}", help_text());
            return;
        }
        Ok(ParseOutcome::Version) => {
            println!("spm {VERSION}");
            return;
        }
        Ok(ParseOutcome::Run(cli)) => cli,
        Err(err) => {
            eprintln!("خطا: {err}");
            std::process::exit(2);
        }
    };

    // محدوده machine برای دستورات تغییردهنده به مدیر نیاز دارد
    if cli.scope == Scope::Machine && command_needs_elevation(&cli.command) && !is_elevated() {
        if cli.json {
            fail(true, sokho_core::SokhoError::AdminRequired);
        }
        println!("دسترسی مدیر لازم است. پنجره UAC باز می‌شود...");
        match relaunch_elevated() {
            Ok(code) => std::process::exit(code),
            Err(err) => fail(false, format!("اجرای دوباره با دسترسی مدیر ناموفق بود: {err}")),
        }
    }

    let engine = match SokhoEngine::new(cli.scope) {
        Ok(e) => e,
        Err(err) => fail(cli.json, format!("خطا در راه‌اندازی موتور SPM: {err}")),
    };

    match cli.command {
        Commands::Search {
            query,
            sources,
            offline,
        } => {
            let origins = match parse_search_origins(sources.as_deref(), offline) {
                Ok(list) => list,
                Err(err) => fail(cli.json, err),
            };
            if !cli.json && !query.trim().is_empty() && !offline && sources.is_none() {
                println!("در حال جستجو در همه منابع برای '{query}' ...");
            }
            let results = engine.search_sources(&query, &origins);
            if cli.json {
                print_json(&results);
                return;
            }
            if results.is_empty() {
                println!("موردی با عبارت '{query}' پیدا نشد.");
                println!("برای نصب مستقیم از لینک یا فایل: spm install <URL یا فایل>");
                return;
            }
            println!("{} نتیجه پیدا شد:", results.len());
            for hit in results {
                let ver = if hit.version.is_empty() {
                    String::new()
                } else {
                    format!(" v{}", hit.version)
                };
                println!("[{}] {} ({}){}", hit.source_detail, hit.name, hit.id, ver);
                if !hit.summary.is_empty() {
                    println!("    {}", hit.summary);
                }
                if hit.installable && !hit.install_target.is_empty() {
                    println!("    نصب: spm install {}", hit.install_target);
                }
            }
        }
        Commands::Install {
            target,
            local,
            any,
            interactive,
            name,
            executable,
            args,
            sha256,
            no_winget,
        } => {
            let is_source = looks_like_source(&target);
            let prefixed = has_package_prefix(&target);
            let known = !is_source && !prefixed && engine.find_manifest(&target).is_some();

            if !local && !cli.json {
                println!("در حال دریافت و نصب '{target}' ...");
            }

            let result = if local {
                engine.install(&target, SourceMode::Local)
            } else if prefixed {
                engine.install_smart(&target)
            } else if is_source || any || executable.is_some() {
                if any && known && !is_source {
                    engine.install(&target, SourceMode::Registry)
                } else {
                    let mut request = AnyInstall::new(&target);
                    request.name = name;
                    request.executable = executable;
                    request.sha256 = sha256;
                    request.silent = !interactive;
                    request.args = args.map(|a| split_command_args(&a)).unwrap_or_default();
                    engine.install_any(&request)
                }
            } else if known {
                engine.install(&target, SourceMode::Registry)
            } else if no_winget {
                engine
                    .install_from_scoop(&target)
                    .or_else(|_| {
                        if target.contains('/') && !target.contains('\\') {
                            engine.install_from_github(&target)
                        } else {
                            Err(sokho_core::SokhoError::PackageNotFound(target.clone()))
                        }
                    })
            } else {
                engine.install_smart(&target)
            };

            match result {
                Ok(pkg) => {
                    if cli.json {
                        print_json(&pkg);
                        return;
                    }
                    println!(
                        "نصب انجام شد: {} v{} [{:?} / {:?} / {}]",
                        pkg.name,
                        pkg.version,
                        pkg.scope,
                        pkg.source_mode,
                        pkg.kind.as_str()
                    );
                    if pkg.kind.is_system() {
                        println!("این بسته با نصب‌کننده ویندوز نصب شد و شیم ندارد.");
                        println!("مسیر فایل نصب: {}", pkg.install_dir.display());
                    } else {
                        println!("مسیر شیم: {}", pkg.shim_path.display());
                    }
                }
                Err(err) => {
                    if !cli.json {
                        eprintln!("خطا در نصب: {err}");
                        eprintln!("راهنما: spm search <نام> ، یا spm install <URL یا فایل>");
                        std::process::exit(1);
                    }
                    fail(true, format!("خطا در نصب: {err}"));
                }
            }
        }
        Commands::Uninstall { package } => match engine.uninstall(&package) {
            Ok(pkg) => {
                if cli.json {
                    print_json(&pkg);
                    return;
                }
                println!("حذف شد: {} ({:?})", pkg.name, pkg.scope);
            }
            Err(err) => fail(cli.json, format!("خطا در حذف: {err}")),
        },
        Commands::List => match engine.list() {
            Ok(items) => {
                if cli.json {
                    print_json(&items);
                    return;
                }
                if items.is_empty() {
                    println!("هیچ بسته‌ای در محدوده {:?} نصب نشده است.", engine.scope());
                    return;
                }
                for item in items {
                    println!(
                        "- {} ({}) v{} | {:?} | {} | {}",
                        item.name,
                        item.id,
                        item.version,
                        item.source_mode,
                        item.kind.as_str(),
                        item.shim_path.display()
                    );
                }
            }
            Err(err) => fail(cli.json, format!("خطا در خواندن لیست: {err}")),
        },
        Commands::Path { add } => {
            if add {
                match engine.add_shims_to_path() {
                    Ok(changed) => {
                        if cli.json {
                            print_json(&serde_json::json!({
                                "path": engine.shims_dir(),
                                "changed": changed,
                                "scope": engine.scope(),
                            }));
                            return;
                        }
                        if changed {
                            println!(
                                "پوشه شیم‌ها به PATH اضافه شد: {}",
                                engine.shims_dir().display()
                            );
                            println!("ترمینال‌های باز را دوباره باز کنید.");
                        } else {
                            println!("پوشه شیم‌ها از قبل در PATH بود.");
                        }
                    }
                    Err(err) => fail(cli.json, format!("خطا در به‌روزرسانی PATH: {err}")),
                }
                return;
            }

            let in_path = engine.is_shims_in_path();
            if cli.json {
                print_json(&serde_json::json!({
                    "path": engine.shims_dir(),
                    "in_path": in_path,
                    "scope": engine.scope(),
                }));
                return;
            }
            println!("پوشه شیم‌ها: {}", engine.shims_dir().display());
            if in_path {
                println!("وضعیت PATH: موجود است.");
            } else {
                println!("وضعیت PATH: موجود نیست. برای افزودن: spm path --add");
            }
        }
        Commands::SelfInstall { add_path } => {
            let exe = match std::env::current_exe() {
                Ok(path) => path,
                Err(err) => fail(cli.json, format!("خطا در پیدا کردن فایل اجرایی: {err}")),
            };
            match engine.install_binary(&exe, "spm.exe") {
                Ok(target) => {
                    let mut path_changed = None;
                    if add_path {
                        match engine.add_dir_to_path(&engine.bin_dir(), engine.scope()) {
                            Ok(changed) => path_changed = Some(changed),
                            Err(err) => fail(cli.json, format!("خطا در به‌روزرسانی PATH: {err}")),
                        }
                    }
                    if cli.json {
                        print_json(&serde_json::json!({
                            "binary": target,
                            "bin_dir": engine.bin_dir(),
                            "path_changed": path_changed,
                            "scope": engine.scope(),
                        }));
                        return;
                    }
                    println!("SPM نصب شد: {}", target.display());
                    if let Some(changed) = path_changed {
                        if changed {
                            println!(
                                "پوشه bin به PATH اضافه شد. ترمینال را دوباره باز کنید."
                            );
                        } else {
                            println!("پوشه bin از قبل در PATH بود.");
                        }
                    }
                }
                Err(err) => fail(cli.json, format!("خطا در نصب SPM: {err}")),
            }
        }
        Commands::Clean => match engine.clean_downloads() {
            Ok(removed) => {
                if cli.json {
                    print_json(&serde_json::json!({ "removed_files": removed }));
                    return;
                }
                println!("تعداد {removed} فایل موقت دانلود پاک شد.");
            }
            Err(err) => fail(cli.json, format!("خطا در پاک‌سازی دانلودها: {err}")),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vec_s(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn parses_install_with_global_flags_anywhere() {
        let ParseOutcome::Run(cli) = parse_args(&vec_s(&[
            "install",
            "tool.zip",
            "--json",
            "--scope=machine",
            "--exe",
            "bin/tool.exe",
            "--args",
            r#"/D="C:\Program Files\App" /S"#,
            "--sha256",
            "abcd",
        ]))
        .unwrap() else {
            panic!("expected Run");
        };
        assert_eq!(cli.scope, Scope::Machine);
        assert!(cli.json);
        assert_eq!(
            cli.command,
            Commands::Install {
                target: "tool.zip".into(),
                local: false,
                any: false,
                interactive: false,
                name: None,
                executable: Some("bin/tool.exe".into()),
                args: Some(r#"/D="C:\Program Files\App" /S"#.into()),
                sha256: Some("abcd".into()),
                no_winget: false,
            }
        );
    }

    #[test]
    fn parses_search_without_query_and_with_sources() {
        let ParseOutcome::Run(cli) = parse_args(&vec_s(&["search"])).unwrap() else {
            panic!("expected Run");
        };
        assert_eq!(
            cli.command,
            Commands::Search {
                query: String::new(),
                sources: None,
                offline: false
            }
        );

        let ParseOutcome::Run(cli2) = parse_args(&vec_s(&[
            "search",
            "video",
            "player",
            "--source",
            "winget,github",
        ]))
        .unwrap() else {
            panic!("expected Run");
        };
        assert_eq!(
            cli2.command,
            Commands::Search {
                query: "video player".into(),
                sources: Some("winget,github".into()),
                offline: false
            }
        );
    }

    #[test]
    fn detects_sources_even_when_missing() {
        assert!(looks_like_source(r"C:\missing\setup.exe"));
        assert!(looks_like_source("./app.zip"));
        assert!(looks_like_source("archive.7z"));
        assert!(looks_like_source("https://example.com/a"));
        assert!(!looks_like_source("7zip"));
        assert!(!looks_like_source("VideoLAN.VLC"));
        assert!(!looks_like_source("scoop:Main/fd"));
        assert!(!looks_like_source("github:ip7z/7zip"));
        assert!(!looks_like_source("ip7z/7zip"));
    }
}
