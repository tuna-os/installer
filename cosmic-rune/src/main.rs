//! The COSMIC frontend of bootc-installer. `bootc-wizard` has everything but the look, which is
//! in `draw.rs`.

mod draw;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use bootc_wizard::access::ScreenReader;
use bootc_wizard::start::Start;
use bootc_wizard::wizard::Desktop;
use rune_libcosmic::rune_desktop::Application;
use rune_libcosmic::{FAMILIES, HEADER_HEIGHT};

use draw::{Installer, ask};

const DESKTOP: Desktop = Desktop {
    app_id: "org.tunaos.InstallerCosmic",
    keyboard: &["localectl", "set-x11-keymap", "{layout}", "", "{variant}"],
    network_settings: &["cosmic-settings", "network"],
    phone: false,
    screen_reader: ScreenReader::Status,
    scales: true,
};

fn main() {
    let start = Start::from_args(DESKTOP);
    Application::new(DESKTOP.id(), start.title())
        .size(900.0, 680.0)
        .min_size(640.0, 520.0)
        .families(FAMILIES.0, FAMILIES.1)
        .titlebar(HEADER_HEIGHT)
        .run(move |handle| {
            draw::add_icons();
            Installer(start.open(Arc::new(move |job| {
                handle.update(move |app: &mut Installer, ev| ask(app, ev, job));
            })))
        });
}
