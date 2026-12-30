//! The Pantheon frontend of bootc-installer, made with rune-pantheon.
//!
//! `bootc-installer-pantheon [--autoinstall RECIPE] [--backend=daemon|legacy] [--page NAME]`.
//! What every frontend has in common comes from `bootc-shared` and `bootc-wizard`.

mod app;
mod autoinstall;
mod checks;
mod dialogs;
mod gates;
mod i18n;
mod install;
mod pages;
mod preview;
mod system;
#[cfg(test)]
mod tests;

use bootc_shared::{fishermand, i18n as shared_i18n};

use app::Installer;
use system::System;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let value = |long: &str, short: &str| {
        let named = args
            .iter()
            .find_map(|a| a.strip_prefix(&format!("{long}=")));
        let next = || {
            let at = args.iter().position(|a| a == long || a == short)?;
            args.get(at + 1).map(String::as_str)
        };
        named.or_else(next).map(str::to_owned)
    };
    if let Some(backend) = value("--backend", "--backend") {
        // SAFETY: nothing else runs yet.
        unsafe { std::env::set_var("TUNA_INSTALLER_BACKEND", backend) };
    }
    let recipe = value("--autoinstall", "-a");
    if recipe.is_none() && args.iter().any(|a| a == "--autoinstall" || a == "-a") {
        eprintln!("--autoinstall needs the path of a recipe");
        std::process::exit(2);
    }
    let page = value("--page", "--page");
    if let Some(page) = page.as_deref().filter(|p| !preview::knows(p)) {
        eprintln!(
            "there is no page {page}; the pages are {}",
            preview::names()
        );
        std::process::exit(2);
    }
    i18n::use_language(&shared_i18n::message_locale());
    let daemon = fishermand::use_daemon();
    let system = System::load(daemon);
    rune_pantheon::application(app::APP_ID, app::title())
        .size(800.0, 600.0)
        .min_size(480.0, 360.0)
        .run(move |handle| {
            let mut app = Installer::new(system, daemon, Some(handle.clone()));
            app.autoinstall = recipe;
            handle.update(move |app: &mut Installer, ev| match page {
                Some(page) => preview::show(app, &page, ev),
                None => app.start(ev),
            });
            app
        });
}
