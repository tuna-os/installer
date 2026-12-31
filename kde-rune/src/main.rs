//! The KDE frontend of bootc-installer. `bootc-wizard` has everything but the look, which is
//! in `draw.rs`.

mod draw;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use bootc_wizard::access::ScreenReader;
use bootc_wizard::icon::Icon;
use bootc_wizard::start::Start;
use bootc_wizard::wizard::Desktop;
use rune_plasma::{Application, FONTS, icon};

use draw::{Installer, ask};

/// Plasma reads its layouts from `kxkbrc`, and again when it gets this signal.
const SET_KEYBOARD: &str = r#"
set_to() { kwriteconfig6 --file kxkbrc --group Layout --key "$1" "$2"; }
set_to LayoutList "$1" && set_to VariantList "$2" && set_to Use true &&
dbus-send --session --type=signal /Layouts org.kde.keyboard.reloadConfig
"#;

const DESKTOP: Desktop = Desktop {
    app_id: "org.tunaos.InstallerKde",
    keyboard: &["sh", "-c", SET_KEYBOARD, "sh", "{layout}", "{variant}"],
    network_settings: &["kcmshell6", "kcm_networkmanagement"],
    phone: false,
    screen_reader: ScreenReader::Unknown,
    scales: false,
};

fn main() {
    let start = Start::from_args(DESKTOP);
    Application::new(DESKTOP.id(), start.title())
        .size(860.0, 660.0)
        .families(FONTS.0, FONTS.1)
        .run(move |handle| {
            icon::add(Icon::built_in());
            Installer(start.open(Arc::new(move |job| {
                handle.update(move |app: &mut Installer, ev| ask(app, ev, job));
            })))
        });
}
