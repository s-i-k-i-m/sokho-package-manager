use eframe::egui;
use sokho_core::{InstalledPackage, PackageManifest, Scope, SokhoEngine, SourceMode};

struct SokhoApp {
    scope: Scope,
    source_mode: SourceMode,
    query: String,
    local_manifest_path: String,
    search_results: Vec<PackageManifest>,
    installed: Vec<InstalledPackage>,
    status_log: String,
}

impl SokhoApp {
    fn new() -> Self {
        let scope = Scope::User;
        let mut app = Self {
            scope,
            source_mode: SourceMode::Registry,
            query: String::new(),
            local_manifest_path: String::new(),
            search_results: Vec::new(),
            installed: Vec::new(),
            status_log: "آماده به‌کار".to_string(),
        };
        app.refresh_data();
        app
    }

    fn refresh_data(&mut self) {
        match SokhoEngine::new(self.scope) {
            Ok(engine) => {
                self.search_results = engine.search(&self.query);
                match engine.list() {
                    Ok(list) => self.installed = list,
                    Err(e) => self.status_log = format!("خطا در دریافت لیست: {e}"),
                }
            }
            Err(e) => self.status_log = format!("خطا در مقداردهی Scope: {e}"),
        }
    }

    fn install_target(&mut self, target: &str, mode: SourceMode) {
        match SokhoEngine::new(self.scope).and_then(|e| e.install(target, mode)) {
            Ok(pkg) => {
                self.status_log = format!("نصب موفق {} v{} در {:?}", pkg.name, pkg.version, pkg.scope);
                self.refresh_data();
            }
            Err(e) => self.status_log = format!("خطا در نصب: {e}"),
        }
    }

    fn uninstall_target(&mut self, pkg_id: &str) {
        match SokhoEngine::new(self.scope).and_then(|e| e.uninstall(pkg_id)) {
            Ok(pkg) => {
                self.status_log = format!("حذف موفق {} از {:?}", pkg.name, pkg.scope);
                self.refresh_data();
            }
            Err(e) => self.status_log = format!("خطا در حذف: {e}"),
        }
    }
}

impl eframe::App for SokhoApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("SOKHO Package Manager");
            ui.separator();

            ui.horizontal(|ui| {
                ui.label("محدوده نصب:");
                if ui
                    .selectable_label(self.scope == Scope::User, "User")
                    .clicked()
                {
                    self.scope = Scope::User;
                    self.refresh_data();
                }
                if ui
                    .selectable_label(self.scope == Scope::Machine, "Machine")
                    .clicked()
                {
                    self.scope = Scope::Machine;
                    self.refresh_data();
                }

                ui.separator();
                ui.label("مدل منبع:");
                ui.selectable_value(&mut self.source_mode, SourceMode::Registry, "Registry");
                ui.selectable_value(&mut self.source_mode, SourceMode::Local, "Local");
            });

            ui.add_space(8.0);

            match self.source_mode {
                SourceMode::Registry => {
                    ui.horizontal(|ui| {
                        ui.label("جستجو:");
                        if ui.text_edit_singleline(&mut self.query).changed() {
                            self.refresh_data();
                        }
                    });

                    ui.add_space(6.0);
                    ui.label("نتایج رجیستری:");
                    let results = self.search_results.clone();
                    for pkg in results {
                        ui.horizontal(|ui| {
                            ui.label(format!("{} ({}) - v{}", pkg.name, pkg.id, pkg.version));
                            if ui.button("نصب").clicked() {
                                self.install_target(&pkg.id, SourceMode::Registry);
                            }
                        });
                    }
                }
                SourceMode::Local => {
                    ui.horizontal(|ui| {
                        ui.label("مسیر مانیفست محلی (.json):");
                        ui.text_edit_singleline(&mut self.local_manifest_path);
                        if ui.button("نصب محلی").clicked() {
                            let path = self.local_manifest_path.clone();
                            self.install_target(&path, SourceMode::Local);
                        }
                    });
                }
            }

            ui.separator();
            ui.label(format!("بسته‌های نصب‌شده ({:?}):", self.scope));
            let installed_list = self.installed.clone();
            for item in installed_list {
                ui.horizontal(|ui| {
                    ui.label(format!(
                        "{} v{} [{:?}] -> {}",
                        item.name,
                        item.version,
                        item.source_mode,
                        item.shim_path.display()
                    ));
                    if ui.button("حذف").clicked() {
                        self.uninstall_target(&item.id);
                    }
                });
            }

            ui.separator();
            ui.label(format!("وضعیت: {}", self.status_log));
        });
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions::default();
    eframe::run_native(
        "SOKHO Package Manager",
        options,
        Box::new(|_cc| Ok(Box::new(SokhoApp::new()))),
    )
}