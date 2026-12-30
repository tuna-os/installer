//! The GNOME frontend of bootc-installer, made with rune-adwaita.
//!
//! `bootc-installer-gnome [--autoinstall RECIPE] [--page NAME]`. It shows the interface files
//! of the GTK frontend, `bootc_installer/gtk/*.blp`, and leaves what every frontend has in
//! common to `bootc-shared`.

mod app;
mod checks;
mod credits;
mod files;
mod i18n;
mod pages;
mod preview;
mod recipe;
mod run;
mod system;

use adw::Application;

use app::Installer;
use system::System;

include!(concat!(env!("OUT_DIR"), "/icons.rs"));

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let value = |long: &str, short: &str| {
        let at = args.iter().position(|a| a == long || a == short)?;
        args.get(at + 1).cloned()
    };
    let page = value("--page", "").or_else(|| std::env::var("BOOTC_PREVIEW_SCREEN").ok());
    i18n::use_language(&pages::language::session_locale());
    let system = match System::load() {
        Ok(system) => system,
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    };
    Application::new(system::APP_ID, i18n::tr("bootc Installer"))
        .size(900.0, 680.0)
        .run(move |handle| {
            adw::icon::add(ICONS.iter().copied());
            let app = Installer::new(system, Some(handle.clone()));
            let page = page.and_then(|name| pages::Page::find(&name));
            handle.update(move |app: &mut Installer, ev| {
                if let Some(page) = page {
                    app.preview(page, ev);
                }
                app.start(ev);
            });
            app
        });
}
