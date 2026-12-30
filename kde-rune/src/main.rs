//! The KDE frontend of bootc-installer, made with rune-plasma.
//!
//! `bootc-installer-kde [--page NAME]`. It does what the Qt frontend in `frontends/kde` does,
//! and leaves what every frontend has in common to `bootc-shared` and `bootc-wizard`.

mod app;
mod eula;
mod i18n;
mod installer;
mod pages;
mod preview;
mod region;
mod run;
mod steps;
mod system;
#[cfg(test)]
mod tests;

use bootc_shared::fishermand;
use rune_plasma::{Application, FONTS, icon};

use installer::Installer;
use system::System;

/// Whether to show an install without doing one.
fn is_demo() -> bool {
    let demo = std::env::var("BOOTC_DEMO").unwrap_or_default();
    !["", "0"].contains(&demo.as_str())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let named = args.iter().position(|a| a == "--page");
    let page = named.map(|at| args.get(at + 1).cloned().unwrap_or_default());
    let page = page.map(|name| match preview::find(&name) {
        Some(step) => (name, step),
        None => {
            let names = preview::PAGES.map(|(name, _)| name);
            eprintln!("--page needs one of: {}", names.join(", "));
            std::process::exit(2);
        }
    });
    i18n::use_language(&bootc_shared::i18n::message_locale());
    if let Ok(folder) = std::env::var("BOOTC_INSTALLER_ICON_DIR") {
        icon::add_search_path(folder);
    }
    let demo = is_demo();
    let system = System::load(fishermand::use_daemon() && !demo && page.is_none());
    let (width, height) = app::SIZE;
    let (least_width, least_height) = app::LEAST;
    Application::new(app::ID, system.brand.name.clone())
        .size(width, height)
        .min_size(least_width, least_height)
        .families(FONTS.0, FONTS.1)
        .run(move |handle| {
            let mut app = Installer::new(system, Some(handle.clone()));
            app.demo = demo;
            app.pictured = page.is_some();
            handle.update(move |app: &mut Installer, ev| match &page {
                Some((name, step)) => preview::show(app, name, *step, ev),
                None => app.start(ev),
            });
            app
        });
}
