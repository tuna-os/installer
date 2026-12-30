//! The GNOME frontend of bootc-installer, made with rune-adwaita.
//!
//! `bootc-installer-gnome [--autoinstall RECIPE] [--page NAME]`. It shows the interface files
//! of the GTK frontend, `bootc_installer/gtk/*.blp`, and leaves what every frontend has in
//! common to `bootc-shared`.

mod app;
mod autoinstall;
mod checks;
mod credits;
#[cfg(feature = "e2e")]
mod drive;
mod files;
mod gate;
mod i18n;
mod pages;
mod preview;
mod run;

use adw::Application;

use app::Installer;
use bootc_shared::fishermand::{self, Backend};
use bootc_wizard::{companion, recipe, system};
use system::System;

include!(concat!(env!("OUT_DIR"), "/icons.rs"));

/// Why this frontend can't install with the backend that the environment names, if it names one.
/// It has the recipe on fisherman's standard input, and not the daemon.
fn refusal() -> Option<String> {
    let named = |name: &str| std::env::var(name).ok();
    let (backend, _) = fishermand::backend_from(&named, &|_| false);
    (backend == Backend::Daemon).then(|| {
        "The GNOME installer does not support the backend 'daemon'. Unset TUNA_INSTALLER_BACKEND, \
         BOOTC_INSTALLER_BACKEND and TUNA_USE_FISHERMAND, or set TUNA_INSTALLER_BACKEND=legacy."
            .into()
    })
}

fn main() {
    if let Some(refusal) = refusal() {
        eprintln!("{refusal}");
        std::process::exit(2);
    }
    // SAFETY: nothing else runs yet. Left open, `bootc-shared` would take the daemon where its
    // socket is.
    unsafe { std::env::set_var("TUNA_INSTALLER_BACKEND", "legacy") };
    let args: Vec<String> = std::env::args().collect();
    let value = |long: &str, short: &str| {
        let at = args.iter().position(|a| a == long || a == short)?;
        args.get(at + 1).cloned()
    };
    let recipe = value("--autoinstall", "-a").or_else(|| {
        let mut args = args.iter();
        args.find_map(|a| a.strip_prefix("--autoinstall=").map(str::to_owned))
    });
    if recipe.is_none() && args.iter().any(|a| a == "--autoinstall" || a == "-a") {
        eprintln!("--autoinstall needs the path of a recipe");
        std::process::exit(2);
    }
    let page = value("--page", "").or_else(|| std::env::var("BOOTC_PREVIEW_SCREEN").ok());
    i18n::use_language(&pages::language::session_locale());
    let system = match System::load() {
        Ok(system) => system,
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    };
    Application::new(system::app_id(), i18n::tr("bootc Installer"))
        .size(900.0, 680.0)
        .run(move |handle| {
            adw::icon::add(ICONS.iter().copied());
            let mut app = Installer::new(system, Some(handle.clone()));
            app.autoinstall = recipe;
            if let Some(gate) = page.as_deref().and_then(gate::find) {
                app.preview_gate(gate);
            }
            let page = page.and_then(|name| pages::Page::find(&name));
            handle.update(move |app: &mut Installer, ev| {
                if let Some(page) = page {
                    app.preview(page, ev);
                }
                app.start(ev);
            });
            #[cfg(feature = "e2e")]
            drive::start(handle);
            app
        });
}
