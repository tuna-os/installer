//! Xfce's `xsettings.xml`, for what the toolkit can't see of it: the GTK theme, which a frontend
//! hears change while it is open, and the window scaling that Xfce does 200 % with.

use std::path::PathBuf;
use std::time::Duration;

/// Bit 0 of a theme: it is dark.
pub const DARK: u8 = 1;
/// Bit 1 of a theme: it has high contrast.
pub const HIGH_CONTRAST: u8 = 2;

/// The value of a property of `xsettings.xml`. `None` when it is absent or empty.
pub fn setting<'a>(xml: &'a str, name: &str) -> Option<&'a str> {
    let name = format!("name=\"{name}\"");
    let line = xml.lines().find(|l| l.contains(&name))?;
    line.split("value=\"")
        .nth(1)?
        .split('"')
        .next()
        .filter(|value| !value.is_empty())
}

/// Where `xsettings.xml` may be: the user's, then the system's (`/run/host` in a Flatpak).
pub fn theme_files() -> Vec<PathBuf> {
    const FILE: &str = "xfce4/xfconf/xfce-perchannel-xml/xsettings.xml";
    let var = |name| std::env::var_os(name).map(PathBuf::from);
    let home = var("HOME").map(|home| home.join(".config"));
    let user = var("HOST_XDG_CONFIG_HOME").or(home);
    let system = ["/run/host/etc/xdg", "/etc/xdg"].map(PathBuf::from);
    let dirs = user.into_iter().chain(system);
    dirs.map(|dir| dir.join(FILE)).collect()
}

/// The user's `xsettings.xml`, then the system's. The ones that can't be read are left out.
pub fn files() -> Vec<String> {
    let read = |file: PathBuf| std::fs::read_to_string(file).ok();
    theme_files().into_iter().filter_map(read).collect()
}

/// The theme that `xsettings.xml` names, as [`DARK`] and [`HIGH_CONTRAST`]. `None` when the
/// file names no theme.
pub fn theme_of(xml: &str) -> Option<u8> {
    let name = setting(xml, "ThemeName")?.to_ascii_lowercase();
    // `HighContrastInverse` is the dark one of the two.
    let dark = name.ends_with("-dark") || name == "highcontrastinverse";
    let contrast = name.starts_with("highcontrast");
    Some(if dark { DARK } else { 0 } | if contrast { HIGH_CONTRAST } else { 0 })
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

/// The scale of the window on X11, from the `xsettings.xml` files, the first first. Xfce does
/// 200 % with its window scaling factor, which the toolkit doesn't read: it takes the DPI only.
/// `None` without window scaling, so that the toolkit finds the scale by itself. As it then
/// doesn't read the DPI any more, that is in the scale.
pub fn x11_scale(files: &[String]) -> Option<f64> {
    let number = |name| {
        let value = files.iter().find_map(|xml| setting(xml, name))?;
        value.parse::<i32>().ok()
    };
    let factor = number("WindowScalingFactor").filter(|&factor| factor > 1)?;
    let dpi = number("DPI").filter(|&dpi| dpi > 0).unwrap_or(96);
    Some(f64::from(factor) * f64::from(dpi) / 96.0)
}

/// Gives Xfce's window scaling to the toolkit, which reads `WINIT_X11_SCALE_FACTOR` on X11 and
/// nowhere else. One that the user has set stays.
///
/// # Safety
///
/// It writes the environment, so no other thread may run yet.
pub unsafe fn scale_as_xfce() {
    const VAR: &str = "WINIT_X11_SCALE_FACTOR";
    if std::env::var_os(VAR).is_none()
        && let Some(scale) = x11_scale(&files())
    {
        // SAFETY: the caller has no other thread.
        unsafe { std::env::set_var(VAR, scale.to_string()) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(name: &str, value: &str) -> String {
        format!("<property name=\"{name}\" type=\"int\" value=\"{value}\"/>")
    }

    fn factor(value: &str) -> String {
        of("WindowScalingFactor", value)
    }

    #[test]
    fn xfces_window_scaling_is_the_scale_on_x11() {
        assert_eq!(x11_scale(&[factor("2")]), Some(2.0));
        assert_eq!(x11_scale(&[factor("1")]), None);
        assert_eq!(x11_scale(&[factor("0")]), None);
        assert_eq!(x11_scale(&[factor("big")]), None);
        assert_eq!(
            x11_scale(&[of("DPI", "120")]),
            None,
            "the toolkit reads DPI"
        );
        assert_eq!(x11_scale(&[]), None);
        // The override replaces the toolkit's own reading of the DPI, so it is in the scale.
        let both = factor("2") + "\n" + &of("DPI", "120");
        assert_eq!(x11_scale(&[both]), Some(2.5));
        assert_eq!(
            x11_scale(&[factor("2") + "\n" + &of("DPI", "-1")]),
            Some(2.0)
        );
        // The user's file first, then the system's, for each setting.
        assert_eq!(x11_scale(&[factor("1"), factor("2")]), None);
        assert_eq!(x11_scale(&[factor("2"), of("DPI", "144")]), Some(3.0));
    }

    #[test]
    fn an_empty_value_is_as_good_as_none_and_the_next_file_answers() {
        assert_eq!(setting(&of("ThemeName", ""), "ThemeName"), None);
        assert_eq!(
            setting(&of("ThemeName", "Adwaita"), "ThemeName"),
            Some("Adwaita")
        );
        assert_eq!(x11_scale(&[factor(""), factor("2")]), Some(2.0));
        assert_eq!(
            x11_scale(&[factor("2") + "\n" + &of("DPI", ""), of("DPI", "144")]),
            Some(3.0)
        );
    }

    #[test]
    fn the_theme_is_read_from_the_settings() {
        let theme = |name| theme_of(&of("ThemeName", name));
        assert_eq!(theme("Greybird-dark"), Some(DARK));
        assert_eq!(theme("Adwaita-Dark"), Some(DARK));
        assert_eq!(theme("Greybird"), Some(0));
        assert_eq!(theme("HighContrast"), Some(HIGH_CONTRAST));
        assert_eq!(theme("HighContrastInverse"), Some(DARK | HIGH_CONTRAST));
        assert_eq!(theme_of(&of("ThemeName", "")), None);
    }

    #[test]
    fn a_rewritten_settings_file_is_heard() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("xsettings.xml");
        // A rename leaves no moment when the file is empty.
        let write = |name: &str| {
            let next = dir.path().join("next.xml");
            std::fs::write(&next, of("ThemeName", name)).unwrap();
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
