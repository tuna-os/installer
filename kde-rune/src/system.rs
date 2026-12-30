//! What the wizard knows about this computer and this medium before it starts.

use std::collections::HashMap;

use bootc_shared::branding::{self, Branding};
use bootc_shared::image_catalog::{self, Catalog};
use bootc_shared::probe::{self, Facts};
use bootc_shared::rules::FIRSTBOOT_ENV;
use bootc_shared::{fishermand, model, offline, rules};
use serde_json::Value;

use crate::eula::{self, Section};
use crate::region::{self, Rows};

/// What only the daemon says about a disk.
#[derive(Clone, Debug, Default)]
pub struct DiskNote {
    pub systems: Vec<String>,
    /// Why the system doesn't fit beside what is there, in the words of `ListCandidateDevices`.
    pub fit: String,
}

/// What the backend says about this computer.
#[derive(Clone, Debug, Default)]
pub struct Machine {
    pub facts: Facts,
    /// Why there are no facts.
    pub error: String,
    /// By the path of the disk.
    pub notes: HashMap<String, DiskNote>,
    pub too_small: Vec<String>,
    /// How big a disk must be, or 0 when nobody says.
    pub minimal_bytes: u64,
}

pub struct System {
    pub daemon: bool,
    pub machine: Machine,
    pub brand: Branding,
    pub catalog: Catalog,
    /// The recipe of whoever made the medium.
    pub operator: Option<Value>,
    pub nvidia: bool,
    /// The program that asks for the account at the first boot, when one does.
    pub first_boot: bool,
    /// What to say about a pre-release, when this is one. It can be empty.
    pub prerelease: Option<String>,
    pub eula: Option<Option<Vec<Section>>>,
    pub languages: Rows,
    pub keyboards: Rows,
    pub timezones: Rows,
}

impl Machine {
    pub fn read(daemon: bool) -> Self {
        let answer = match daemon {
            true => ask_daemon(),
            false => probe::run().map(|facts| Self {
                facts,
                ..Self::default()
            }),
        };
        answer.unwrap_or_else(|error| Self {
            error,
            ..Self::default()
        })
    }

    /// From the replies of the daemon.
    pub fn of_daemon(doc: &Value, gates: &Value, candidates: &[Value]) -> Result<Self, String> {
        let facts = fishermand::daemon_probe_to_facts(doc, gates)?;
        let disks = doc["disks"].as_array().cloned().unwrap_or_default();
        let path = |d: &Value, key: &str| d[key].as_str().unwrap_or_default().to_owned();
        let mut notes: HashMap<String, DiskNote> = HashMap::new();
        for disk in &disks {
            let systems = disk.pointer("/existingData/operatingSystems");
            let systems = systems.and_then(Value::as_array).into_iter().flatten();
            let systems = systems.filter_map(|s| s.as_str().map(str::to_owned));
            let note = notes.entry(path(disk, "path")).or_default();
            note.systems = systems.collect();
        }
        for candidate in candidates {
            notes.entry(path(candidate, "node")).or_default().fit = path(candidate, "fit");
        }
        let small = |d: &Value| {
            let (size, least) = (d["sizeBytes"].as_u64(), d["minimalSizeBytes"].as_u64());
            let too_little = matches!((size, least), (Some(s), Some(l)) if s > 0 && s < l);
            d["excludedReason"] == "too_small" || (d["eligible"] == true && too_little)
        };
        // Named by the same code as the disks of the list, which takes only the eligible ones.
        let mut named = doc.clone();
        let small = disks.iter().filter(|d| small(d)).cloned().map(|mut d| {
            d["eligible"] = true.into();
            d
        });
        named["disks"] = small.collect();
        let too_small = fishermand::daemon_probe_to_facts(&named, gates)?.disks;
        let too_small = too_small.into_iter().map(|d| {
            let text = format!("{} {}", d.title, d.size_label);
            text.trim().to_owned()
        });
        let least = disks.iter().filter_map(|d| d["minimalSizeBytes"].as_u64());
        Ok(Self {
            facts,
            error: String::new(),
            notes,
            too_small: too_small.collect(),
            minimal_bytes: least.max().unwrap_or(0),
        })
    }
}

fn ask_daemon() -> Result<Machine, String> {
    let text = |e: fishermand::Error| e.to_string();
    let mut daemon = fishermand::connect("io.tunaos.Fisherman").map_err(text)?;
    let gates = fishermand::requirements(&mut daemon).map_err(text)?;
    let doc = fishermand::probe(&mut daemon).map_err(text)?;
    // Without it the sizes in the probe say what fits.
    let candidates = fishermand::connect("io.systemd.SysInstall")
        .and_then(|mut c| fishermand::list_candidate_devices(&mut c))
        .unwrap_or_default();
    Machine::of_daemon(&doc, &gates, &candidates)
}

/// Whether the installed system asks for the account itself. The unit of `plasma-setup` is
/// often there but off, and then nothing would ask.
fn first_boot(root: &str) -> bool {
    let tool = std::env::var(FIRSTBOOT_ENV).unwrap_or_default();
    rules::firstboot_owns_user_with(Some(&tool))
        && (tool.trim() != "plasma-setup" || is_enabled(root, "plasma-setup.service"))
}

fn is_enabled(root: &str, unit: &str) -> bool {
    let folders = ["/etc/systemd/system", "/usr/lib/systemd/system"].map(|d| format!("{root}{d}"));
    let files = folders.iter().map(|d| format!("{d}/{unit}"));
    let files: Vec<_> = files
        .filter(|f| std::fs::symlink_metadata(f).is_ok())
        .collect();
    let masked = |file: &String| {
        std::fs::read_link(file).is_ok_and(|to| to.as_os_str() == "/dev/null")
            || std::fs::metadata(file).is_ok_and(|m| m.len() == 0)
    };
    if files.is_empty() || files.iter().any(masked) {
        return false;
    }
    let entries = folders.iter().filter_map(|d| std::fs::read_dir(d).ok());
    entries.flatten().flatten().any(|entry| {
        let name = entry.file_name().to_string_lossy().into_owned();
        (name.ends_with(".wants") || name.ends_with(".requires"))
            && std::fs::symlink_metadata(entry.path().join(unit)).is_ok()
    })
}

fn prerelease() -> Option<String> {
    let (kind, text) = match std::env::var("TUNA_OS_RELEASE_FILE") {
        Ok(path) if !path.is_empty() => {
            let file = std::fs::read_to_string(path).unwrap_or_default();
            let mut keys = branding::parse_os_release(&file);
            let mut take = |key: &str| keys.remove(key).unwrap_or_default();
            (take("RELEASE_TYPE"), take("EXPERIMENT"))
        }
        _ => branding::release_facts().clone(),
    };
    branding::is_prerelease(&kind).then_some(text)
}

fn has_nvidia() -> bool {
    let root = std::env::var("BOOTC_INSTALLER_SYS_ROOT").unwrap_or_else(|_| "/sys".into());
    let devices = std::path::Path::new(&root).join("bus/pci/devices");
    bootc_shared::hardware::has_nvidia_gpu_in(&devices)
}

impl System {
    pub fn load(daemon: bool) -> Self {
        let root = if offline::in_flatpak() {
            "/run/host"
        } else {
            ""
        };
        Self {
            daemon,
            machine: Machine::read(daemon),
            brand: branding::get().clone(),
            catalog: image_catalog::load_catalog().unwrap_or_else(empty_catalog),
            operator: model::read_operator_recipe(image_catalog::etc_dir()),
            nvidia: has_nvidia(),
            first_boot: first_boot(root),
            prerelease: prerelease(),
            eula: eula::load(),
            languages: region::languages(),
            keyboards: region::keyboards(),
            timezones: region::timezones(),
        }
    }
}

pub fn empty_catalog() -> Catalog {
    Catalog {
        default_image: String::new(),
        leaves: Vec::new(),
        operator: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn a_unit_counts_only_when_it_will_run() {
        let root = std::env::temp_dir().join(format!("kde-rune-unit-{}", std::process::id()));
        let units = root.join("usr/lib/systemd/system");
        let wants = root.join("etc/systemd/system/graphical.target.wants");
        std::fs::create_dir_all(&units).unwrap();
        std::fs::create_dir_all(&wants).unwrap();
        let on = || is_enabled(root.to_str().unwrap(), "a.service");
        assert!(!on());
        std::fs::write(units.join("a.service"), "[Unit]").unwrap();
        assert!(!on());
        symlink(units.join("a.service"), wants.join("a.service")).unwrap();
        assert!(on());
        symlink("/dev/null", root.join("etc/systemd/system/a.service")).unwrap();
        assert!(!on());
        std::fs::remove_dir_all(root).unwrap();
    }
}
