//! The Niri frontend of bootc-installer, made with rune-dux.
//!
//! `bootc-installer-niri [--page NAME]`. It looks like the QML frontend in `frontends/niri`, and
//! leaves what every frontend has in common to `bootc-shared`.

mod app;
mod choices;
mod host;
mod i18n;
mod install;
mod overlays;
mod pages;
mod picture;
mod preview;
mod session;
mod summary;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use bootc_shared::{branding, fishermand, i18n as messages};
use rune_dux::rune_desktop::Application;

use app::{APP_ID, Installer};
use host::Computer;

/// Whether to show an install without doing one.
fn is_demo() -> bool {
    std::env::var("BOOTC_DEMO").is_ok_and(|v| !["", "0"].contains(&v.as_str()))
}

/// The fonts, from the environment or the ones of the desktop.
fn fonts(variable: &str, own: &'static str) -> &'static str {
    match std::env::var(variable) {
        Ok(name) if !name.is_empty() => Box::leak(name.into_boxed_str()),
        _ => own,
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let page = args.iter().position(|a| a == "--page");
    let page = page.and_then(|at| args.get(at + 1).cloned());
    let page = page.or_else(|| std::env::var("BOOTC_PREVIEW_SCREEN").ok());
    let screen = page.as_deref().and_then(preview::Screen::find);
    if let (Some(page), None) = (&page, &screen) {
        eprintln!("there is no page called {page:?}");
        std::process::exit(2);
    }
    i18n::use_language(&messages::message_locale());
    let title = i18n::trf("%1 Installer", &[branding::name()]);
    let computer = Computer {
        daemon: screen.map_or_else(fishermand::use_daemon, preview::Screen::has_daemon),
        demo: is_demo(),
    };
    Application::new(APP_ID, title)
        .size(800.0, 600.0)
        .min_size(640.0, 480.0)
        .families(
            fonts("BOOTC_INSTALLER_FONT", rune_dux::FONTS),
            fonts("BOOTC_INSTALLER_CODE_FONT", rune_dux::CODE_FONTS),
        )
        .run(move |handle| {
            let mut app = Installer::new(Arc::new(computer), Some(handle.clone()));
            app.pictured = screen.is_some();
            handle.update(move |app: &mut Installer, ev| match screen {
                Some(screen) => screen.fill(app, ev),
                None => app.start(ev),
            });
            app
        });
}
