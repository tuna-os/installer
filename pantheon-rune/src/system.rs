//! What is known about the computer and the medium before the first page.

use std::path::Path;

use bootc_shared::fishermand::{self, Connection};
use bootc_shared::image_catalog::{self, Catalog, ImageLeaf};
use bootc_shared::model::{self, Machine};
use bootc_shared::preflight::{self, SessionRegion};
use bootc_shared::probe::{self, Facts};
use bootc_shared::validate::Problem;
use bootc_shared::{branding, eula, hardware, names, offline};
use serde_json::Value;

use crate::i18n::tr;

#[derive(Default)]
pub struct System {
    pub facts: Facts,
    /// Why there are no facts.
    pub probe_error: Option<String>,
    pub catalog: Catalog,
    /// The operator's recipe on the medium.
    pub operator: Option<Value>,
    pub has_nvidia: bool,
    /// Intel RST hides disks.
    pub rst: bool,
    pub languages: Vec<String>,
    /// XKB layouts with their names.
    pub keyboards: Vec<(String, String)>,
    pub timezones: Vec<String>,
    pub session: SessionRegion,
    /// The terms of use, or why they can't be read. None when the medium has none.
    pub eula: Option<Result<String, String>>,
    /// The disclaimer, on a medium that isn't a release.
    pub disclaimer: Option<String>,
}

impl System {
    pub fn load(daemon: bool) -> Self {
        let (facts, probe_error) = match probe(daemon) {
            Ok(facts) => (facts, None),
            Err(error) => (Facts::default(), Some(error)),
        };
        Self {
            // The daemon reports it; nothing else does.
            rst: facts.intel_rst || (!daemon && remapped_nvme(Path::new("/sys/bus/pci/devices"))),
            facts,
            probe_error,
            catalog: image_catalog::load_catalog().unwrap_or_default(),
            operator: model::read_operator_recipe(image_catalog::etc_dir()),
            has_nvidia: hardware::has_nvidia_gpu(),
            languages: languages(preflight::load_locales()),
            keyboards: keyboards(preflight::load_keymaps()),
            timezones: timezones(preflight::load_timezones()),
            session: session(),
            eula: eula::load(),
            disclaimer: disclaimer(),
        }
    }

    pub fn machine(&self) -> Machine {
        Machine {
            has_nvidia: self.has_nvidia,
            is_live: self.facts.is_live,
            offline_images: self.facts.offline_images.clone(),
        }
    }

    /// What installing the running system goes by. `None` when neither the catalog nor the
    /// medium says how that is laid out.
    pub fn live_leaf(&self) -> Option<ImageLeaf> {
        let live = &self.facts.live_image;
        let leaf = self.catalog.find(live).map(|i| &self.catalog.leaves[i]);
        image_catalog::live_leaf(leaf, live, self.operator.as_ref())
    }

    /// Whether a catalog of the operator's lacks the running system, and nothing else says how
    /// to lay it out. A guess could erase the disk for a system that doesn't boot.
    pub fn live_is_unlisted(&self) -> bool {
        self.catalog.operator
            && self.catalog.find(&self.facts.live_image).is_none()
            && !image_catalog::names_whole_layout(self.operator.as_ref())
    }
}

/// Reaches the daemon, or says why not.
pub fn daemon(interface: &str) -> Result<Connection, String> {
    fishermand::connect(interface).map_err(|e| format!("cannot reach fishermand: {e}"))
}

/// The interface most calls go to.
pub const FISHERMAN: &str = "io.tunaos.Fisherman";

pub fn probe(use_daemon: bool) -> Result<Facts, String> {
    if !use_daemon {
        return probe::run();
    }
    let mut conn = daemon(FISHERMAN)?;
    let probe = fishermand::probe(&mut conn).map_err(|e| e.to_string())?;
    let gates = fishermand::requirements(&mut conn).map_err(|e| e.to_string())?;
    fishermand::daemon_probe_to_facts(&probe, &gates)
}

/// What the daemon finds wrong with a config and with the choices for the installed system.
pub fn daemon_validate(
    config: Value,
    choices: Value,
    partial: bool,
) -> Result<Vec<Problem>, String> {
    let mut conn = daemon(FISHERMAN)?;
    let reply = fishermand::validate(&mut conn, config, partial).map_err(|e| e.to_string())?;
    let mut problems = fishermand::daemon_problems(&reply);
    if choices.as_object().is_some_and(|c| !c.is_empty()) {
        let reply = fishermand::configure_target(&mut conn, choices).map_err(|e| e.to_string())?;
        problems.extend(fishermand::daemon_problems(&reply));
    }
    Ok(problems)
}

fn remapped_nvme(devices: &Path) -> bool {
    let devices = std::fs::read_dir(devices).into_iter().flatten().flatten();
    let counts =
        devices.filter_map(|d| std::fs::read_to_string(d.path().join("remapped_nvme")).ok());
    counts
        .filter_map(|n| n.trim().parse::<u32>().ok())
        .any(|n| n > 0)
}

fn disclaimer() -> Option<String> {
    let (release, experiment) = branding::release_facts();
    branding::is_prerelease(release).then(|| match experiment.as_str() {
        "" => tr(
            "This is pre-release software. It may break, and it may lose data. Do not install \
             it on a computer that matters.",
        ),
        text => text.into(),
    })
}

/// C and POSIX are locales, and no person's language.
fn languages(found: Vec<String>) -> Vec<String> {
    let found = match found.is_empty() {
        true => vec!["en_US.UTF-8".into()],
        false => found,
    };
    let named = |locale: &String| !["C", "POSIX"].contains(&locale.split('.').next().unwrap_or(""));
    found.into_iter().filter(named).collect()
}

fn keyboards(found: Vec<String>) -> Vec<(String, String)> {
    let mut known = xkb_layouts();
    if found.is_empty() {
        known.sort_by_key(|(_, name)| name.to_lowercase());
        return known;
    }
    let name = |id: String| {
        let known = known.iter().find(|(known, _)| *known == id);
        let name = known.map_or(&id, |(_, name)| name).clone();
        (id, name)
    };
    found.into_iter().map(name).collect()
}

/// The layouts that the rules of XKB name.
fn xkb_layouts() -> Vec<(String, String)> {
    let lists = ["evdev", "base"].map(|list| format!("/usr/share/X11/xkb/rules/{list}.lst"));
    let text = lists
        .iter()
        .find_map(|path| std::fs::read_to_string(path).ok());
    parse_layouts(&text.unwrap_or_default())
}

fn parse_layouts(rules: &str) -> Vec<(String, String)> {
    let lines = rules.lines().skip_while(|l| l.trim() != "! layout").skip(1);
    lines
        .take_while(|l| !l.starts_with('!'))
        .filter_map(|line| line.trim().split_once(char::is_whitespace))
        .filter(|(id, _)| *id != "custom")
        .map(|(id, name)| (id.into(), name.trim().into()))
        .collect()
}

fn timezones(found: Vec<String>) -> Vec<String> {
    let mut zones = found;
    if zones.is_empty() {
        let base = Path::new("/usr/share/zoneinfo");
        walk(base, base, &mut zones);
        zones.push("UTC".into());
    }
    zones.sort();
    zones.sort_by_key(|zone| names::timezone(zone).to_lowercase());
    zones
}

/// Finds the zones in the folders of `base`. Files right in it are other names for some.
fn walk(base: &Path, folder: &Path, zones: &mut Vec<String>) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        let name = path.strip_prefix(base).unwrap_or(&path).to_string_lossy();
        if name.starts_with("posix") || name.starts_with("right") {
            continue;
        }
        if path.is_dir() {
            walk(base, &path, zones);
        } else if name.contains('/') {
            zones.push(name.into_owned());
        }
    }
}

/// The language, keyboard and time zone of the session.
fn session() -> SessionRegion {
    let var = |name| std::env::var(name).ok().filter(|v: &String| !v.is_empty());
    let zone = std::fs::read_link("/etc/localtime").ok();
    let zone = zone.and_then(|z| {
        let zone = z.to_string_lossy();
        Some(zone.split_once("/zoneinfo/")?.1.to_owned())
    });
    let query = std::process::Command::new("setxkbmap")
        .arg("-query")
        .output();
    let query = query.map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
    let query = query.unwrap_or_default();
    let layout = query.lines().find_map(|l| l.strip_prefix("layout:"));
    let layout = layout.and_then(|l| l.split(',').next()).map(str::trim);
    SessionRegion {
        locale: var("LC_ALL")
            .or_else(|| var("LANG"))
            .unwrap_or_else(|| "en_US.UTF-8".into()),
        keyboard: layout.filter(|l| !l.is_empty()).unwrap_or("us").into(),
        timezone: zone.unwrap_or_else(|| "UTC".into()),
    }
}

/// Runs a program of the host and waits for its exit code. None when it can't start.
pub fn run_on_host(argv: &[&str]) -> Option<i32> {
    let argv = offline::host_command(argv);
    let status = std::process::Command::new(&argv[0])
        .args(&argv[1..])
        .status();
    status.ok()?.code()
}

/// Opens the desktop's network settings and waits until they close. False when there are none.
/// `gio` opens those of elementary OS; it is last, as every desktop has it.
pub fn network_settings() -> bool {
    const SCRIPT: &str = "try() { command -v \"$1\" >/dev/null 2>&1 && exec \"$@\"; }
try nm-connection-editor
try gnome-control-center wifi
try systemsettings kcm_networkmanagement
try cosmic-settings network
try gio open settings://network
exit 127";
    !matches!(run_on_host(&["sh", "-c", SCRIPT]), None | Some(127))
}

pub fn is_uefi() -> bool {
    Path::new("/sys/firmware/efi").exists()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layouts_come_from_the_rules() {
        let rules = "! model\n  pc105 Generic\n\n! layout\n  custom  A user-defined layout\n  \
                     de  German\n  gb  English (UK)\n\n! variant\n  neo  de: Neo\n";
        let layouts = parse_layouts(rules);
        let german = ("de".to_owned(), "German".to_owned());
        assert_eq!(layouts, [german, ("gb".into(), "English (UK)".into())]);
    }

    #[test]
    fn languages_are_ones_people_speak() {
        let found = ["C.UTF-8", "POSIX", "de_DE.UTF-8"].map(String::from);
        assert_eq!(languages(found.into()), ["de_DE.UTF-8"]);
        assert_eq!(languages(Vec::new()), ["en_US.UTF-8"]);
    }

    #[test]
    fn rst_shows_in_sysfs() {
        let dir = std::env::temp_dir().join(format!("pantheon-rune-rst-{}", std::process::id()));
        let device = dir.join("0000:00:17.0");
        std::fs::create_dir_all(&device).unwrap();
        assert!(!remapped_nvme(&dir));
        std::fs::write(device.join("remapped_nvme"), "0\n").unwrap();
        assert!(!remapped_nvme(&dir));
        std::fs::write(device.join("remapped_nvme"), "1\n").unwrap();
        assert!(remapped_nvme(&dir));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
