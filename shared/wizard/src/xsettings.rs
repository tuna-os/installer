//! Xfce's `xsettings.xml`, for what the toolkit can't see of it: the dark theme, and the window
//! scaling that Xfce does 200 % with.

use std::path::PathBuf;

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

/// The user's `xsettings.xml`, then the system's (`/run/host` in a Flatpak). The ones that
/// can't be read are left out.
pub fn files() -> Vec<String> {
    const FILE: &str = "xfce4/xfconf/xfce-perchannel-xml/xsettings.xml";
    let var = |name| std::env::var_os(name).map(PathBuf::from);
    let home = var("HOME").map(|home| home.join(".config"));
    let user = var("HOST_XDG_CONFIG_HOME").or(home);
    let system = ["/run/host/etc/xdg", "/etc/xdg"].map(PathBuf::from);
    let dirs = user.into_iter().chain(system);
    dirs.filter_map(|dir| std::fs::read_to_string(dir.join(FILE)).ok())
        .collect()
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
    use super::{setting, x11_scale};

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
}
