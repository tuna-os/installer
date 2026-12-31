//! The Niri frontend of bootc-installer. `bootc-wizard` has everything but the look, which is
//! in `draw.rs`.

mod draw;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use bootc_wizard::access::ScreenReader;
use bootc_wizard::start::Start;
use bootc_wizard::wizard::Desktop;
use rune_dux::rune_desktop::Application;

use draw::{Installer, ask};

const DESKTOP: Desktop = Desktop {
    app_id: "org.tunaos.InstallerNiri",
    // niri follows it, unless its configuration names a layout.
    keyboard: &["localectl", "set-x11-keymap", "{layout}", "", "{variant}"],
    network_settings: &["nm-connection-editor"],
    phone: false,
    screen_reader: ScreenReader::Unknown,
    scales: false,
};

fn main() {
    let start = Start::from_args(DESKTOP);
    Application::new(DESKTOP.id(), start.title())
        .size(860.0, 660.0)
        .families(rune_dux::FONTS, rune_dux::CODE_FONTS)
        .run(move |handle| {
            draw::add_icons();
            Installer(start.open(Arc::new(move |job| {
                handle.update(move |app: &mut Installer, ev| ask(app, ev, job));
            })))
        });
}
