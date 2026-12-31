//! The GNOME frontend of bootc-installer. `bootc-wizard` has everything but the look, which is
//! in `draw.rs`.

mod draw;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use adw::Application;
use bootc_wizard::access::ScreenReader;
use bootc_wizard::start::Start;
use bootc_wizard::wizard::Desktop;

use draw::{Installer, ask};

const DESKTOP: Desktop = Desktop {
    app_id: "org.bootcinstaller.Installer",
    keyboard: &[
        "gsettings",
        "set",
        "org.gnome.desktop.input-sources",
        "sources",
        "[('xkb', '{id}')]",
    ],
    network_settings: &["gnome-control-center", "wifi"],
    phone: true,
    screen_reader: ScreenReader::Unknown,
    scales: false,
};

fn main() {
    let start = Start::from_args(DESKTOP);
    Application::new(DESKTOP.id(), start.title())
        .size(860.0, 660.0)
        .run(move |handle| {
            adw::icon::add(bootc_wizard::icon::Icon::built_in());
            Installer(start.open(Arc::new(move |job| {
                handle.update(move |app: &mut Installer, ev| ask(app, ev, job));
            })))
        });
}
