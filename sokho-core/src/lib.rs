use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum SokhoError {
    #[error("خطای ورودی/خروجی: {0}")]
    Io(#[from] std::io::Error),
    #[error("خطای سریال‌سازی JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("بسته '{0}' یافت نشد")]
    PackageNotFound(String),
    #[error("بسته '{0}' در محدوده {1:?} نصب نیست")]
    NotInstalled(String, Scope),
    #[error("اسکوپ {0:?} برای بسته '{1}' مجاز نیست")]
    ScopeNotAllowed(Scope, String),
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub source_url_or_path: String,
    pub executable: String,
    pub sha256: String,
    pub allowed_scopes: Vec<Scope>,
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
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct StateFile {
    packages: HashMap<String, InstalledPackage>,
}

pub struct SokhoEngine {
    scope: Scope,
}

impl SokhoEngine {
    pub fn new(scope: Scope) -> Result<Self> {
        let engine = Self { scope };
        fs::create_dir_all(engine.packages_dir())?;
        fs::create_dir_all(engine.shims_dir())?;
        Ok(engine)
    }

    pub fn scope(&self) -> Scope {
        self.scope
    }

    /// مسیر بسته‌ها در محدوده User یا Machine
    pub fn packages_dir(&self) -> PathBuf {
        match self.scope {
            Scope::User => {
                let base = std::env::var_os("LOCALAPPDATA")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| PathBuf::from(r"C:\Users\Default\AppData\Local"));
                base.join("Sokho").join("packages")
            }
            Scope::Machine => PathBuf::from(r"C:\ProgramData\Sokho\packages"),
        }
    }

    /// مسیر شیم‌های اجرایی در محدوده User یا Machine
    pub fn shims_dir(&self) -> PathBuf {
        match self.scope {
            Scope::User => {
                let base = std::env::var_os("LOCALAPPDATA")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| PathBuf::from(r"C:\Users\Default\AppData\Local"));
                base.join("Sokho").join("shims")
            }
            Scope::Machine => PathBuf::from(r"C:\ProgramData\Sokho\shims"),
        }
    }

    fn state_path(&self) -> PathBuf {
        self.packages_dir()
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join("state.json")
    }

    fn load_state(&self) -> Result<StateFile> {
        let path = self.state_path();
        if !path.exists() {
            return Ok(StateFile::default());
        }
        let content = fs::read_to_string(path)?;
        Ok(serde_json::from_str(&content)?)
    }

    fn save_state(&self, state: &StateFile) -> Result<()> {
        let path = self.state_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let content = serde_json::to_string_pretty(state)?;
        fs::write(path, content)?;
        Ok(())
    }

    /// ایندکس نمونه رجیستری داخلی برای جستجو و نصب از مدل Registry
    pub fn registry_catalog(&self) -> Vec<PackageManifest> {
        vec![
            PackageManifest {
                id: "sokho.fd".to_string(),
                name: "fd-find".to_string(),
                version: "9.0.0".to_string(),
                source_url_or_path: "https://registry.sokho.local/packages/fd-9.0.0.zip".to_string(),
                executable: "fd.exe".to_string(),
                sha256: "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855".to_string(),
                allowed_scopes: vec![Scope::User, Scope::Machine],
            },
            PackageManifest {
                id: "sokho.jq".to_string(),
                name: "jq".to_string(),
                version: "1.7.1".to_string(),
                source_url_or_path: "https://registry.sokho.local/packages/jq-1.7.1.zip".to_string(),
                executable: "jq.exe".to_string(),
                sha256: "8c98a6f7f3a1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4e5f60718293a4b".to_string(),
                allowed_scopes: vec![Scope::User, Scope::Machine],
            },
        ]
    }

    pub fn search(&self, query: &str) -> Vec<PackageManifest> {
        let q = query.to_lowercase();
        self.registry_catalog()
            .into_iter()
            .filter(|p| p.id.to_lowercase().contains(&q) || p.name.to_lowercase().contains(&q))
            .collect()
    }

    pub fn load_manifest_from_file(&self, manifest_path: &Path) -> Result<PackageManifest> {
        let raw = fs::read_to_string(manifest_path)?;
        Ok(serde_json::from_str(&raw)?)
    }

    /// نصب بسته از مدل Registry (با شناسه/نام) یا Local (با مسیر فایل مانیفست JSON)
    pub fn install(&self, target: &str, mode: SourceMode) -> Result<InstalledPackage> {
        let manifest = match mode {
            SourceMode::Registry => self
                .registry_catalog()
                .into_iter()
                .find(|p| p.id.eq_ignore_ascii_case(target) || p.name.eq_ignore_ascii_case(target))
                .ok_or_else(|| SokhoError::PackageNotFound(target.to_string()))?,
            SourceMode::Local => self.load_manifest_from_file(Path::new(target))?,
        };

        if !manifest.allowed_scopes.is_empty() && !manifest.allowed_scopes.contains(&self.scope) {
            return Err(SokhoError::ScopeNotAllowed(self.scope, manifest.id));
        }

        let install_dir = self.packages_dir().join(&manifest.id).join(&manifest.version);
        fs::create_dir_all(&install_dir)?;

        // شبیه‌سازی استخراج باینری/فایل‌ها در پوشه نصب
        let exe_path = install_dir.join(&manifest.executable);
        if !exe_path.exists() {
            fs::write(
                &exe_path,
                format!("@echo off\r\necho Running {} v{} ({:?})\r\n", manifest.name, manifest.version, self.scope),
            )?;
        }

        // ساخت شیم (.cmd) در پوشه shims
        let shim_name = Path::new(&manifest.executable)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(&manifest.name);
        let shim_path = self.shims_dir().join(format!("{}.cmd", shim_name));
        let shim_script = format!("@echo off\r\n\"{}\" %*\r\n", exe_path.display());
        fs::write(&shim_path, shim_script)?;

        let record = InstalledPackage {
            id: manifest.id.clone(),
            name: manifest.name,
            version: manifest.version,
            scope: self.scope,
            source_mode: mode,
            install_dir,
            shim_path,
        };

        let mut state = self.load_state()?;
        state.packages.insert(manifest.id, record.clone());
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
        if removed.shim_path.exists() {
            let _ = fs::remove_file(&removed.shim_path);
        }
        if removed.install_dir.exists() {
            let _ = fs::remove_dir_all(&removed.install_dir);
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
}