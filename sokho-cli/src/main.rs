use clap::{Parser, Subcommand, ValueEnum};
use sokho_core::{Scope, SokhoEngine, SourceMode};

#[derive(Debug, Clone, Copy, ValueEnum)]
enum CliScope {
    User,
    Machine,
}

impl From<CliScope> for Scope {
    fn from(value: CliScope) -> Self {
        match value {
            CliScope::User => Scope::User,
            CliScope::Machine => Scope::Machine,
        }
    }
}

#[derive(Debug, Parser)]
#[command(name = "sokho", about = "SOKHO Package Manager for Windows")]
struct Cli {
    /// محدوده نصب: user یا machine
    #[arg(long, default_value = "user")]
    scope: CliScope,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// جستجو در رجیستری
    Search { query: String },
    /// نصب بسته از رجیستری یا فایل مانیفست محلی (--local)
    Install {
        target: String,
        #[arg(long)]
        local: bool,
    },
    /// حذف بسته نصب‌شده
    Uninstall { package: String },
    /// نمایش لیست بسته‌های نصب‌شده
    List,
}

fn main() {
    let cli = Cli::parse();
    let engine = match SokhoEngine::new(cli.scope.into()) {
        Ok(e) => e,
        Err(err) => {
            eprintln!("خطا در راه‌اندازی موتور SOKHO: {err}");
            std::process::exit(1);
        }
    };

    match cli.command {
        Commands::Search { query } => {
            let results = engine.search(&query);
            if results.is_empty() {
                println!("بسته‌ای با عبارت '{query}' پیدا نشد.");
                return;
            }
            for pkg in results {
                println!("{} ({}) - نسخه {}", pkg.name, pkg.id, pkg.version);
            }
        }
        Commands::Install { target, local } => {
            let mode = if local {
                SourceMode::Local
            } else {
                SourceMode::Registry
            };
            match engine.install(&target, mode) {
                Ok(pkg) => {
                    println!(
                        "نصب انجام شد: {} v{} [Scope: {:?}, Mode: {:?}]",
                        pkg.name, pkg.version, pkg.scope, pkg.source_mode
                    );
                    println!("مسیر شیم: {}", pkg.shim_path.display());
                }
                Err(err) => {
                    eprintln!("خطا در نصب: {err}");
                    std::process::exit(1);
                }
            }
        }
        Commands::Uninstall { package } => match engine.uninstall(&package) {
            Ok(pkg) => println!("حذف شد: {} ({:?})", pkg.name, pkg.scope),
            Err(err) => {
                eprintln!("خطا در حذف: {err}");
                std::process::exit(1);
            }
        },
        Commands::List => match engine.list() {
            Ok(items) => {
                if items.is_empty() {
                    println!("هیچ بسته‌ای در محدوده {:?} نصب نشده است.", engine.scope());
                    return;
                }
                for item in items {
                    println!(
                        "- {} ({}) v{} | {:?} | {}",
                        item.name,
                        item.id,
                        item.version,
                        item.source_mode,
                        item.shim_path.display()
                    );
                }
            }
            Err(err) => {
                eprintln!("خطا در خواندن لیست: {err}");
                std::process::exit(1);
            }
        },
    }
}