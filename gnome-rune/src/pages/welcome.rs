//! The first page: install, or turn the computer off.

use std::path::Path;

use adw::Event;
use bootc_shared::branding::{LogoSource, logo_source};
use bootc_shared::{hardware, offline};

use crate::app::Installer;
use crate::files::set_header;
use crate::i18n::tr;
use crate::system::{self, APP_ICON};

const BLUETOOTH_SETTINGS: &str = "if command -v gnome-control-center >/dev/null 2>&1; then \
    exec gnome-control-center bluetooth; else exec blueman-manager; fi";

pub fn build(app: &mut Installer) {
    for (row, handler) in [
        ("welcome/row_install", "welcome.install"),
        ("welcome/row_bluetooth", "welcome.bluetooth"),
        ("welcome/row_poweroff", "welcome.poweroff"),
        ("BootcPoweroffDialog/row_poweroff", "welcome.poweroff_now"),
        ("BootcPoweroffDialog/row_reboot", "welcome.reboot"),
        ("BootcPoweroffDialog/row_firmware_setup", "welcome.firmware"),
    ] {
        app.ui.connect(row, "activated", handler);
    }
    app.ui.connect("welcome/btn_credits", "clicked", "credits");
    let pair = needs_bluetooth(Path::new("/sys/class"));
    app.ui.set("welcome/row_bluetooth", "visible", pair);
}

/// The product's logo, or the picture of its image when it has no logo of its own.
pub fn icon(app: &Installer) -> String {
    let logo = &app.system.brand.logo;
    if logo != APP_ICON {
        return icon_name(logo);
    }
    let icon = app.system.default_image_icon();
    icon_name(if icon.is_empty() { logo } else { &icon })
}

/// An icon of a branding file or a catalog, as a name or an absolute path.
pub fn icon_name(spec: &str) -> String {
    match logo_source(spec, offline::in_flatpak()) {
        LogoSource::File(path) => path,
        LogoSource::Theme(name) => name,
        LogoSource::None => String::new(),
    }
}

pub fn relabel(app: &mut Installer) {
    let icon = icon(app);
    let system = &app.system;
    let title = system.welcome_title.clone();
    let subtitle = system.welcome_subtitle.clone();
    let install = system.brand.text("welcome_install");
    let about = system.brand.text("welcome_install_subtitle");
    let values = [
        ("icon-name", &*icon),
        ("title", &title),
        ("subtitle", &subtitle),
    ];
    set_header(&mut app.ui, "welcome", &values);
    app.ui.set("welcome/row_install", "title", install);
    app.ui
        .set("welcome/row_install", "subtitle", with_minimum(&about));
}

/// Says how large the disk has to be, unless the product's own line does.
fn with_minimum(subtitle: &str) -> String {
    let minimum = tr("Requires a disk of at least 50 GiB.");
    match subtitle {
        "" => minimum,
        said if said.contains("50 GiB") => said.into(),
        said => format!("{said} {minimum}"),
    }
}

/// Whether there is a Bluetooth adapter and neither a USB keyboard nor a USB mouse.
fn needs_bluetooth(class: &Path) -> bool {
    let entries = |folder: &str, prefix: &'static str| {
        let entries = std::fs::read_dir(class.join(folder))
            .into_iter()
            .flatten()
            .flatten();
        entries.filter(move |e| e.file_name().to_string_lossy().starts_with(prefix))
    };
    let usb_input = |device: &Path| {
        let read = |file: &str| std::fs::read_to_string(device.join(file)).ok();
        let usb = read("phys").is_some_and(|p| p.to_lowercase().contains("usb"));
        let events = read("capabilities/ev");
        let events = events.and_then(|e| u64::from_str_radix(e.trim(), 16).ok());
        // EV_KEY or EV_REL.
        usb && events.is_some_and(|e| e & (1 << 1 | 1 << 2) != 0)
    };
    entries("bluetooth", "hci").next().is_some()
        && !entries("input", "event").any(|e| usb_input(&e.path().join("device")))
}

pub fn signal(app: &mut Installer, what: &str, ev: &mut Event<'_>) {
    match what {
        "install" => app.next(ev),
        "bluetooth" => _ = system::spawn_on_host(&["sh", "-c", BLUETOOTH_SETTINGS]),
        "poweroff" => app.ui.present("BootcPoweroffDialog"),
        "poweroff_now" => _ = system::spawn(&hardware::poweroff_command()),
        "reboot" => _ = system::spawn_on_host(&["systemctl", "reboot"]),
        "firmware" => _ = system::spawn(&hardware::firmware_setup_command()),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_minimum_is_said_once() {
        assert_eq!(with_minimum(""), "Requires a disk of at least 50 GiB.");
        assert_eq!(with_minimum("Needs 50 GiB."), "Needs 50 GiB.");
        assert_eq!(
            with_minimum("Fast."),
            "Fast. Requires a disk of at least 50 GiB."
        );
    }

    #[test]
    fn bluetooth_is_offered_without_a_usb_keyboard() {
        let class = std::env::temp_dir().join(format!("gnome-rune-bt-{}", std::process::id()));
        let device = class.join("input/event3/device");
        std::fs::create_dir_all(device.join("capabilities")).unwrap();
        assert!(!needs_bluetooth(&class));
        std::fs::create_dir_all(class.join("bluetooth/hci0")).unwrap();
        assert!(needs_bluetooth(&class));
        std::fs::write(device.join("phys"), "usb-0000:00:14.0-1/input0\n").unwrap();
        std::fs::write(device.join("capabilities/ev"), "120013\n").unwrap();
        assert!(!needs_bluetooth(&class));
        std::fs::remove_dir_all(class).unwrap();
    }
}
