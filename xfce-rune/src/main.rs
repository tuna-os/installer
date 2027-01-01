//! The Xfce frontend of bootc-installer. `bootc-wizard` has everything but the look, which is
//! in `draw.rs`.

mod draw;
#[cfg(test)]
mod tests;

use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;

use bootc_wizard::access::ScreenReader;
use bootc_wizard::start::Start;
use bootc_wizard::wizard::Desktop;
use bootc_wizard::xsettings::{self, theme_files, watch_theme};
use rune_xfce::Application;

use draw::{Installer, THEME, ask};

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
            let window = handle.clone();
            watch_theme(theme_files(), Duration::from_secs(1), move |theme| {
                window.update(move |_, _| THEME.store(theme, Relaxed));
            });
            Installer(start.open(Arc::new(move |job| {
                handle.update(move |app: &mut Installer, ev| ask(app, ev, job));
            })))
        });
}
