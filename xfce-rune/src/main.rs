//! The Xfce frontend of bootc-installer. `bootc-wizard` has everything but the look, which is
//! in `draw.rs`.

mod draw;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use bootc_wizard::access::ScreenReader;
use bootc_wizard::start::Start;
use bootc_wizard::wizard::Desktop;
use bootc_wizard::xsettings;
use rune_xfce::Application;

use draw::{Installer, ask};

const DESKTOP: Desktop = Desktop {
    app_id: "org.tunaos.InstallerXfce",
    keyboard: &["setxkbmap", "-layout", "{layout}", "-variant", "{variant}"],
    network_settings: &["nm-connection-editor"],
    phone: false,
    screen_reader: ScreenReader::Setting,
    scales: false,
};

fn main() {
    // SAFETY: this is the first thing that runs, on the only thread.
    unsafe { xsettings::scale_as_xfce() };
    let start = Start::from_args(DESKTOP);
    Application::new(DESKTOP.id(), start.title())
        .size(800.0, 600.0)
        .run(move |handle| {
            draw::add_icons();
            Installer(start.open(Arc::new(move |job| {
                handle.update(move |app: &mut Installer, ev| ask(app, ev, job));
            })))
        });
}
