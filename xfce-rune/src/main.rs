//! The Xfce frontend of bootc-installer. `bootc-wizard` has everything but the look, which is
//! in `draw.rs`.

mod draw;
#[cfg(test)]
mod tests;

use std::sync::Arc;
use std::time::Duration;

use bootc_wizard::access::ScreenReader;
use bootc_wizard::start::Start;
use bootc_wizard::wizard::Desktop;
use rune_xfce::Application;

use draw::{Installer, ask, read_theme, set_theme, theme_files, watch_theme};

const DESKTOP: Desktop = Desktop {
    app_id: "org.tunaos.InstallerXfce",
    keyboard: &["setxkbmap", "-layout", "{layout}", "-variant", "{variant}"],
    network_settings: &["nm-connection-editor"],
    phone: false,
    screen_reader: ScreenReader::Setting,
    scales: false,
};

fn main() {
    let start = Start::from_args(DESKTOP);
    Application::new(DESKTOP.id(), start.title())
        .size(800.0, 600.0)
        .run(move |handle| {
            draw::add_icons();
            let files = theme_files();
            let theme = read_theme(&files);
            set_theme(theme);
            let window = handle.clone();
            watch_theme(files, theme, Duration::from_secs(1), move |theme| {
                window.update(move |_, _| set_theme(theme));
            });
            Installer(start.open(Arc::new(move |job| {
                handle.update(move |app: &mut Installer, ev| ask(app, ev, job));
            })))
        });
}
