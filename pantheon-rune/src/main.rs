//! The Pantheon frontend of bootc-installer. `bootc-wizard` has everything but the look, which
//! is in `draw.rs`.

mod draw;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use bootc_wizard::access::ScreenReader;
use bootc_wizard::start::Start;
use bootc_wizard::wizard::Desktop;

use draw::{Installer, ask};

const DESKTOP: Desktop = Desktop {
    app_id: "org.tunaos.InstallerPantheon",
    keyboard: &[
        "gsettings",
        "set",
        "org.gnome.desktop.input-sources",
        "sources",
        "[('xkb', '{id}')]",
    ],
    network_settings: &["gio", "open", "settings://network"],
    phone: false,
    screen_reader: ScreenReader::Unknown,
    scales: false,
};

fn main() {
    let start = Start::from_args(DESKTOP);
    rune_pantheon::application(DESKTOP.id(), start.title())
        .size(860.0, 640.0)
        .run(move |handle| {
            draw::add_icons();
            Installer(start.open(Arc::new(move |job| {
                handle.update(move |app: &mut Installer, ev| ask(app, ev, job));
            })))
        });
}
