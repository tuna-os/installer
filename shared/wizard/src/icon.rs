//! The pictures of the installer by what they mean. A renderer looks each up in the icon theme
//! of its desktop, by the first of [`Icon::names`] that is there, and falls back to
//! [`Icon::svg`], so that none is ever missing.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::OnceLock;

/// One of the installer's pictures.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[allow(missing_docs)]
pub enum Icon {
    Welcome,
    Language,
    Keyboard,
    Clock,
    Location,
    Network,
    Offline,
    Image,
    Terms,
    Disk,
    Nvme,
    Usb,
    Card,
    FreeSpace,
    Erase,
    Lock,
    Unlocked,
    Tpm,
    Passphrase,
    Key,
    User,
    Computer,
    Phone,
    Summary,
    Install,
    Success,
    Failure,
    Stopped,
    Restart,
    Refresh,
    Power,
    Memory,
    Firmware,
    Info,
    Warning,
    Copy,
    Battery,
    Accessibility,
}

/// An icon of lines, from the path of them.
macro_rules! drawn {
    ($lines:literal) => {
        concat!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16">"#,
            r#"<path fill="none" stroke="black" stroke-width="1.5" stroke-linecap="round" "#,
            r#"stroke-linejoin="round" d=""#,
            $lines,
            r#""/></svg>"#
        )
    };
}

type Row = (Icon, &'static str, &'static [&'static str], &'static str);

/// Each icon: its own name, the names to look for in a theme, and the one that is built in.
const ICONS: [Row; 38] = [
    (
        Icon::Welcome,
        "welcome",
        &["computer", "system-software-install"],
        drawn!("M3 3H13V10.5H3ZM1.5 13H14.5"),
    ),
    (
        Icon::Language,
        "language",
        &["preferences-desktop-locale"],
        drawn!(
            "M14.2 8A6.2 6.2 0 1 1 1.8 8A6.2 6.2 0 1 1 14.2 8M2 8H14M8 1.8C4.7 5.5 4.7 10.5 8 14.2C11.3 10.5 11.3 5.5 8 1.8"
        ),
    ),
    (
        Icon::Keyboard,
        "keyboard",
        &["input-keyboard", "preferences-desktop-keyboard"],
        drawn!("M1.8 4H14.2V12H1.8ZM4.2 6.6H4.3M7 6.6H7.1M9.8 6.6H9.9M12 6.6H12.1M5 9.5H11"),
    ),
    (
        Icon::Clock,
        "clock",
        &["preferences-system-time", "clock", "accessories-clock"],
        drawn!("M14.2 8A6.2 6.2 0 1 1 1.8 8A6.2 6.2 0 1 1 14.2 8M8 4.2V8L10.6 9.6"),
    ),
    (
        Icon::Location,
        "location",
        &["mark-location", "find-location"],
        drawn!(
            "M8 14.3C4.5 10.4 3.4 8.3 3.4 6.3A4.6 4.6 0 0 1 12.6 6.3C12.6 8.3 11.5 10.4 8 14.3M8 6.2V6.3"
        ),
    ),
    (
        Icon::Network,
        "network",
        &[
            "network-wireless",
            "network-wired",
            "preferences-system-network",
        ],
        drawn!("M1.8 6C5.4 2.6 10.6 2.6 14.2 6M4.2 8.8C6.4 6.8 9.6 6.8 11.8 8.8M8 12V12.1"),
    ),
    (
        Icon::Offline,
        "offline",
        &[
            "network-error",
            "network-offline",
            "preferences-system-network",
        ],
        drawn!(
            "M1.8 6C5.4 2.6 10.6 2.6 14.2 6M4.2 8.8C6.4 6.8 9.6 6.8 11.8 8.8M8 12V12.1M3 14L13 2"
        ),
    ),
    (
        Icon::Image,
        "image",
        &["package-x-generic", "system-software-install"],
        drawn!("M8 1.8L14 4.8V11.2L8 14.2L2 11.2V4.8ZM2 4.8L8 7.8L14 4.8M8 7.8V14.2"),
    ),
    (
        Icon::Terms,
        "terms",
        &["x-office-document", "text-x-generic"],
        drawn!("M3.5 1.8H9.5L12.5 4.8V14.2H3.5ZM6 7H10M6 9.5H10M6 12H8.5"),
    ),
    (
        Icon::Disk,
        "disk",
        &["drive-harddisk", "drive-harddisk-system"],
        drawn!("M2 9.5L4 3H12L14 9.5V13H2ZM2 9.5H14M11.3 11.3H11.4"),
    ),
    (
        Icon::Nvme,
        "nvme",
        &["drive-harddisk-solidstate", "drive-harddisk"],
        drawn!("M1.8 5H14.2V11H1.8ZM4 7H6.5V9H4ZM8.5 7H11V9H8.5"),
    ),
    (
        Icon::Usb,
        "usb",
        &[
            "drive-harddisk-usb",
            "drive-removable-media",
            "media-removable",
        ],
        drawn!("M5 6H11V14.2H5ZM6.2 6V1.8H9.8V6M8 9V11"),
    ),
    (
        Icon::Card,
        "card",
        &["media-flash", "media-memory-sd"],
        drawn!("M4 1.8H9.5L12.5 4.8V14.2H4ZM6.2 4.2V6M8.4 4.2V6"),
    ),
    (
        Icon::FreeSpace,
        "free-space",
        &["list-add", "folder-new", "drive-partition"],
        drawn!("M8 3V13M3 8H13"),
    ),
    (
        Icon::Erase,
        "erase",
        &["user-trash", "edit-delete"],
        drawn!("M2.5 4H13.5M6 4V2H10V4M4 4L4.7 14H11.3L12 4M6.7 6.8V11.2M9.3 6.8V11.2"),
    ),
    (
        Icon::Lock,
        "lock",
        &[
            "drive-harddisk-encrypted",
            "system-lock-screen",
            "changes-prevent",
            "channel-secure",
        ],
        drawn!("M3.5 7H12.5V14H3.5ZM5.5 7V4.5A2.5 2.5 0 0 1 10.5 4.5V7"),
    ),
    (
        Icon::Unlocked,
        "unlocked",
        &["changes-allow", "security-low"],
        drawn!("M3.5 7H12.5V14H3.5ZM5.5 7V4.5A2.5 2.5 0 0 1 10.3 3.6"),
    ),
    (
        Icon::Tpm,
        "tpm",
        &["security-high", "auth-fingerprint"],
        drawn!(
            "M8 1.8L13.5 4V8C13.5 11 11.3 13.2 8 14.2C4.7 13.2 2.5 11 2.5 8V4ZM5.5 8L7.3 9.8L10.7 6.2"
        ),
    ),
    (
        Icon::Passphrase,
        "passphrase",
        &["dialog-password", "input-dialpad"],
        drawn!("M1.8 5H14.2V11H1.8ZM4.5 8H4.6M8 8H8.1M11.4 8H11.5"),
    ),
    (
        Icon::Key,
        "key",
        &["dialog-password", "channel-secure"],
        drawn!(
            "M8.7 5.2A3.2 3.2 0 1 1 2.3 5.2A3.2 3.2 0 1 1 8.7 5.2M7.8 7.5L13.7 13.4M11 10.8L12.8 9"
        ),
    ),
    (
        Icon::User,
        "user",
        &["avatar-default", "preferences-desktop-user", "system-users"],
        drawn!(
            "M10.8 5A2.8 2.8 0 1 1 5.2 5A2.8 2.8 0 1 1 10.8 5M2.5 14.2C2.5 11.4 4.8 9.8 8 9.8C11.2 9.8 13.5 11.4 13.5 14.2Z"
        ),
    ),
    (
        Icon::Computer,
        "computer",
        &["computer"],
        drawn!("M1.8 2.5H14.2V10.5H1.8ZM8 10.5V13.5M5 13.5H11"),
    ),
    (
        Icon::Phone,
        "phone",
        &["phone"],
        drawn!("M4.5 1.8H11.5V14.2H4.5ZM7.5 12H8.5"),
    ),
    (
        Icon::Summary,
        "summary",
        &["view-list", "text-x-generic", "document-properties"],
        drawn!(
            "M2.5 4L3.5 5L5.3 3M2.5 8.2L3.5 9.2L5.3 7.2M2.5 12.4L3.5 13.4L5.3 11.4M8 4H13.8M8 8.2H13.8M8 12.4H13.8"
        ),
    ),
    (
        Icon::Install,
        "install",
        &[
            "browser-download",
            "folder-download",
            "system-software-install",
        ],
        drawn!("M8 1.8V9M5 6.2L8 9.2L11 6.2M2 10.5V14H14V10.5"),
    ),
    (
        Icon::Success,
        "success",
        &[
            "process-completed",
            "emblem-ok",
            "emblem-default",
            "dialog-positive",
        ],
        drawn!("M14.2 8A6.2 6.2 0 1 1 1.8 8A6.2 6.2 0 1 1 14.2 8M5.2 8.2L7.2 10.2L11 6"),
    ),
    (
        Icon::Failure,
        "failure",
        &["dialog-error"],
        drawn!(
            "M14.2 8A6.2 6.2 0 1 1 1.8 8A6.2 6.2 0 1 1 14.2 8M5.8 5.8L10.2 10.2M10.2 5.8L5.8 10.2"
        ),
    ),
    (
        Icon::Stopped,
        "stopped",
        &["process-stop", "media-playback-stop", "dialog-error"],
        drawn!("M14.2 8A6.2 6.2 0 1 1 1.8 8A6.2 6.2 0 1 1 14.2 8M5.2 8H10.8"),
    ),
    (
        Icon::Restart,
        "restart",
        &["system-reboot", "view-refresh"],
        drawn!("M13.5 8A5.5 5.5 0 1 1 11.5 3.8M11.8 1.5V4.2H9"),
    ),
    (
        Icon::Refresh,
        "refresh",
        &["view-refresh"],
        drawn!("M13.5 8A5.5 5.5 0 1 1 11.5 3.8M11.8 1.5V4.2H9"),
    ),
    (
        Icon::Power,
        "power",
        &["system-shutdown"],
        drawn!("M8 1.8V7.5M4.8 3.8A5.6 5.6 0 1 0 11.2 3.8"),
    ),
    (
        Icon::Memory,
        "memory",
        &["media-memory", "memory", "computer-fail"],
        drawn!(
            "M1.8 4.5H14.2V10.5H1.8ZM4.2 6.7V8.3M7 6.7V8.3M9.8 6.7V8.3M4 10.5V12.5M8 10.5V12.5M12 10.5V12.5"
        ),
    ),
    (
        Icon::Firmware,
        "firmware",
        &["computer-fail", "application-x-firmware", "cpu", "computer"],
        drawn!(
            "M4 4H12V12H4ZM6 1.8V4M10 1.8V4M6 12V14.2M10 12V14.2M1.8 6H4M1.8 10H4M12 6H14.2M12 10H14.2"
        ),
    ),
    (
        Icon::Info,
        "info",
        &["dialog-information"],
        drawn!("M14.2 8A6.2 6.2 0 1 1 1.8 8A6.2 6.2 0 1 1 14.2 8M8 7.6V11M8 5V5.1"),
    ),
    (
        Icon::Warning,
        "warning",
        &["dialog-warning"],
        drawn!("M8 2L14.5 13.5H1.5ZM8 6.5V9.5M8 11.6V11.7"),
    ),
    (
        Icon::Copy,
        "copy",
        &["edit-copy"],
        drawn!("M5.5 5.5H13.5V14H5.5ZM10.5 5.5V2H2.5V10.5H5.5"),
    ),
    (
        Icon::Battery,
        "battery",
        &["battery-caution", "battery"],
        drawn!("M1.8 5H12.2V11H1.8ZM14.2 7V9M4 7V9"),
    ),
    (
        Icon::Accessibility,
        "accessibility",
        &["preferences-desktop-accessibility", "accessibility"],
        drawn!(
            "M8 2.2V2.3M2.5 5.2L6.3 6.2V9.5L4.8 14M13.5 5.2L9.7 6.2V9.5L11.2 14M6.3 6.2H9.7M6.3 9.8H9.7"
        ),
    ),
];

impl Icon {
    fn row(self) -> &'static Row {
        &ICONS[self as usize]
    }

    /// Every icon.
    pub fn all() -> impl Iterator<Item = Self> {
        ICONS.iter().map(|(icon, ..)| *icon)
    }

    /// Its names in the freedesktop icon themes, the best first. A symbolic icon has
    /// `-symbolic` after the name.
    pub fn names(self) -> &'static [&'static str] {
        self.row().2
    }

    /// The name of the one that is built in.
    pub fn own_name(self) -> String {
        format!("installer-{}-symbolic", self.row().1)
    }

    /// The one that is built in, in black to be drawn in one colour.
    pub fn svg(self) -> &'static str {
        self.row().3
    }

    /// The first of its names that `has` finds in the theme with `suffix` (`-symbolic` or
    /// nothing) after it, else the name of the built-in one.
    pub fn resolve(self, suffix: &str, has: impl Fn(&str) -> bool) -> String {
        let names = self.names().iter().map(|name| format!("{name}{suffix}"));
        let mut names = names.filter(|name| has(name));
        names.next().unwrap_or_else(|| self.own_name())
    }

    /// Like [`Self::resolve`], and remembers it: a theme is not searched for every frame.
    pub fn name(self, suffix: &'static str, has: fn(&str) -> bool) -> String {
        thread_local! {
            static NAMES: RefCell<HashMap<(Icon, &'static str), String>> = RefCell::default();
        }
        let known = NAMES.with_borrow(|names| names.get(&(self, suffix)).cloned());
        known.unwrap_or_else(|| {
            let name = self.resolve(suffix, has);
            NAMES.with_borrow_mut(|names| names.insert((self, suffix), name.clone()));
            name
        })
    }

    /// The built-in ones with their names, for a renderer to add to its toolkit.
    pub fn built_in() -> Vec<(&'static str, &'static str)> {
        static ALL: OnceLock<Vec<(&str, &str)>> = OnceLock::new();
        let all = ALL.get_or_init(|| {
            let named = |icon: Self| (&*icon.own_name().leak(), icon.svg());
            Self::all().map(named).collect()
        });
        all.clone()
    }

    /// The icon of a disk, from how it is connected.
    pub fn of_disk(transport: &str, removable: bool) -> Self {
        match transport.to_ascii_lowercase().as_str() {
            "nvme" => Self::Nvme,
            "usb" => Self::Usb,
            "mmc" => Self::Card,
            _ if removable => Self::Usb,
            _ => Self::Disk,
        }
    }

    /// The icon of a type of `shared/recipe/encryption-choices.json`.
    pub fn of_encryption(kind: &str) -> Self {
        match kind {
            "none" => Self::Unlocked,
            "luks-passphrase" => Self::Passphrase,
            "tpm2-luks" => Self::Tpm,
            _ => Self::Lock,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_has_names_and_a_picture_of_its_own() {
        let mut own = std::collections::HashSet::new();
        for (at, icon) in Icon::all().enumerate() {
            assert_eq!(icon as usize, at, "{icon:?} is out of order");
            assert!(!icon.names().is_empty() && icon.svg().contains("<path"));
            assert!(own.insert(icon.own_name()), "{icon:?}");
        }
        assert_eq!(Icon::Accessibility as usize + 1, Icon::all().count());
    }

    #[test]
    fn without_a_theme_welcome_is_not_the_install_picture() {
        assert_ne!(Icon::Welcome.svg(), Icon::Install.svg());
    }

    #[test]
    fn a_theme_comes_before_the_built_in_one() {
        let has = |name: &str| name == "drive-harddisk-symbolic";
        assert_eq!(
            Icon::Nvme.resolve("-symbolic", has),
            "drive-harddisk-symbolic"
        );
        assert_eq!(Icon::Nvme.resolve("", has), "installer-nvme-symbolic");
    }

    #[test]
    fn a_disk_looks_like_what_it_is() {
        assert_eq!(Icon::of_disk("NVMe", false), Icon::Nvme);
        assert_eq!(Icon::of_disk("", true), Icon::Usb);
        assert_eq!(Icon::of_disk("SATA", false), Icon::Disk);
    }
}
