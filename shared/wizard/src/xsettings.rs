//! The GTK theme that Xfce's Appearance settings name. Xfce says nothing of it to the portal
//! that the toolkit asks, so a frontend for Xfce reads it here, and hears when it changes.

use std::path::PathBuf;
use std::time::Duration;

/// Bit 0 of a theme: it is dark.
pub const DARK: u8 = 1;
/// Bit 1 of a theme: it has high contrast.
pub const HIGH_CONTRAST: u8 = 2;

/// The theme that `xsettings.xml` names, as [`DARK`] and [`HIGH_CONTRAST`]. `None` when the
/// file names no theme.
pub fn theme_of(xml: &str) -> Option<u8> {
    let line = xml.lines().find(|l| l.contains("name=\"ThemeName\""))?;
    let name = line
        .split("value=\"")
        .nth(1)?
        .split('"')
        .next()?
        .to_ascii_lowercase();
    // `HighContrastInverse` is the dark one of the two.
    let dark = name.ends_with("-dark") || name == "highcontrastinverse";
    let contrast = name.starts_with("highcontrast");
    Some(if dark { DARK } else { 0 } | if contrast { HIGH_CONTRAST } else { 0 })
}

/// Where the theme may be named: the user's setting, then the system's (`/run/host` in a
/// Flatpak).
pub fn theme_files() -> Vec<PathBuf> {
    const FILE: &str = "xfce4/xfconf/xfce-perchannel-xml/xsettings.xml";
    let var = |name| std::env::var_os(name).map(PathBuf::from);
    let user = var("HOST_XDG_CONFIG_HOME").or(var("HOME").map(|home| home.join(".config")));
    let system = ["/run/host/etc/xdg", "/etc/xdg"].map(PathBuf::from);
    user.into_iter()
        .chain(system)
        .map(|dir| dir.join(FILE))
        .collect()
}

/// Reads the first of `files` that names a theme each `every`, on a thread of its own, and
/// says what it is at first and each time it changes. No theme is no bits.
pub fn watch_theme(files: Vec<PathBuf>, every: Duration, changed: impl Fn(u8) + Send + 'static) {
    std::thread::spawn(move || {
        let mut last = None;
        loop {
            let read = |file: &PathBuf| theme_of(&std::fs::read_to_string(file).ok()?);
            let now = files.iter().find_map(read).unwrap_or(0);
            if last.replace(now) != Some(now) {
                changed(now);
            }
            std::thread::sleep(every);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_theme_is_read_from_the_settings() {
        let of = |name| theme_of(&format!("<property name=\"ThemeName\" value=\"{name}\"/>"));
        assert_eq!(of("Greybird-dark"), Some(DARK));
        assert_eq!(of("Adwaita-Dark"), Some(DARK));
        assert_eq!(of("Greybird"), Some(0));
        assert_eq!(of("HighContrast"), Some(HIGH_CONTRAST));
        assert_eq!(of("HighContrastInverse"), Some(DARK | HIGH_CONTRAST));
        assert_eq!(
            theme_of("<property name=\"ThemeName\" type=\"empty\"/>"),
            None
        );
    }

    #[test]
    fn a_rewritten_settings_file_is_heard() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("xsettings.xml");
        // A rename leaves no moment when the file is empty.
        let write = |name: &str| {
            let next = dir.path().join("next.xml");
            let xml = format!("<property name=\"ThemeName\" value=\"{name}\"/>");
            std::fs::write(&next, xml).unwrap();
            std::fs::rename(next, &file).unwrap();
        };
        write("Greybird");
        let (tx, rx) = std::sync::mpsc::channel();
        watch_theme(
            vec![file.clone()],
            Duration::from_millis(10),
            move |theme| {
                let _ = tx.send(theme);
            },
        );
        let next = || rx.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!(next(), 0);
        for (name, theme) in [
            ("Adwaita-dark", DARK),
            ("HighContrast", HIGH_CONTRAST),
            ("HighContrastInverse", DARK | HIGH_CONTRAST),
            ("Greybird", 0),
        ] {
            write(name);
            assert_eq!(next(), theme, "{name}");
        }
    }
}
