//! What the wizard starts with: the medium, the product and the computer.

use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

use bootc_shared::branding::{self, Branding};
use bootc_shared::image_catalog::{self, Catalog, ImageLeaf};
use bootc_shared::probe::{self, Facts};
use bootc_shared::{fishermand, hardware, model, names, offline, preflight};
use serde_json::Value;

use crate::pages::eula::{self, Agreement};

/// What a list offers: the value for the recipe and what a person reads.
pub type Choices = Vec<(String, String)>;

/// The lists of the language, keyboard and time zone pages, and what the session has now.
#[derive(Default)]
pub struct Regions {
    pub lists: [Choices; 3],
    pub current: [String; 3],
}

pub struct System {
    /// Installs over the daemon and not with a recipe on fisherman's standard input.
    pub daemon: bool,
    /// Plays a transcript and changes nothing.
    pub demo: bool,
    pub brand: &'static Branding,
    pub facts: Facts,
    /// Why there are no facts.
    pub probe_error: Option<String>,
    pub catalog: Catalog,
    /// The families of images, each with a line about it, for the tour on the first page.
    pub tour: Vec<(String, String)>,
    /// The recipe the medium's builder left, which says how the live image is laid out.
    pub operator: Option<Value>,
    pub has_nvidia: bool,
    pub intel_rst: bool,
    pub regions: Regions,
    /// What the product says about software that isn't finished; empty when it says nothing.
    pub disclaimer: Option<String>,
    pub agreement: Option<Agreement>,
}

/// Whether `TUNA_INSTALLER_DRY_RUN` asks for a run that installs nothing.
pub fn dry_run() -> bool {
    let asked = std::env::var("TUNA_INSTALLER_DRY_RUN").unwrap_or_default();
    !["", "0"].contains(&asked.as_str())
}

impl System {
    pub fn load() -> Self {
        let daemon = fishermand::use_daemon();
        let (facts, probe_error) = match if daemon { probe_daemon() } else { probe::run() } {
            Ok(facts) => (facts, None),
            Err(error) => (Facts::default(), Some(error)),
        };
        let (release, experiment) = branding::release_facts();
        Self {
            daemon,
            demo: dry_run(),
            catalog: image_catalog::load_catalog().unwrap_or_default(),
            tour: tour(),
            operator: model::read_operator_recipe(image_catalog::etc_dir()),
            has_nvidia: hardware::has_nvidia_gpu(),
            intel_rst: if daemon {
                facts.intel_rst
            } else {
                remapped_disks()
            },
            regions: Regions::load(),
            disclaimer: branding::is_prerelease(release).then(|| experiment.clone()),
            agreement: eula::load(),
            brand: branding::get(),
            facts,
            probe_error,
        }
    }

    pub fn product(&self) -> &str {
        &self.brand.name
    }

    /// The catalog's entry for the live image.
    pub fn live_entry(&self) -> Option<&ImageLeaf> {
        let at = self.catalog.find(&self.facts.live_image)?;
        self.catalog.leaves.get(at)
    }

    pub fn is_offline(&self, imgref: &str) -> bool {
        self.facts.offline_images.iter().any(|i| i == imgref)
    }
}

pub fn probe_daemon() -> Result<Facts, String> {
    let ask = || {
        let mut conn = fishermand::connect("io.tunaos.Fisherman")?;
        let gates = fishermand::requirements(&mut conn)?;
        Ok::<_, fishermand::Error>((fishermand::probe(&mut conn)?, gates))
    };
    let (probe, gates) = ask().map_err(|e| e.to_string())?;
    fishermand::daemon_probe_to_facts(&probe, &gates)
}

/// Whether the firmware hides NVMe disks behind Intel RST. `fisherman probe` doesn't say.
fn remapped_disks() -> bool {
    let devices = std::fs::read_dir("/sys/bus/pci/devices");
    let mut devices = devices.into_iter().flatten().flatten();
    devices.any(|device| {
        let count = std::fs::read_to_string(device.path().join("remapped_nvme"));
        count.is_ok_and(|n| n.trim().parse::<i64>().is_ok_and(|n| n > 0))
    })
}

/// The roots of the catalog that say what they are.
fn tour() -> Vec<(String, String)> {
    let texts = image_catalog::manifest_paths().into_iter();
    let mut texts = texts.filter_map(|path| std::fs::read_to_string(path).ok());
    let catalog = texts.find(|text| image_catalog::parse_manifest(text).is_ok());
    tour_of(&catalog.unwrap_or_default())
}

pub fn tour_of(catalog: &str) -> Vec<(String, String)> {
    let catalog: Value = serde_json::from_str(catalog).unwrap_or_default();
    let roots = catalog["images"].as_array().into_iter().flatten();
    let text = |node: &Value, key: &str| node[key].as_str().unwrap_or("").trim().to_owned();
    let slides = roots.map(|root| {
        let about = ["desc", "subtitle"].map(|key| text(root, key));
        let about = about.into_iter().find(|line| !line.is_empty());
        (text(root, "name"), about.unwrap_or_default())
    });
    slides
        .filter(|(name, about)| !name.is_empty() && !about.is_empty())
        .collect()
}

/// What a command prints, by line; nothing when it can't run or fails.
fn lines(argv: &[&str]) -> Vec<String> {
    let argv = offline::host_command(argv);
    let output = Command::new(&argv[0]).args(&argv[1..]).output();
    let output = output.ok().filter(|o| o.status.success());
    let text = output.map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
    let text = text.unwrap_or_default();
    let lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    lines.map(str::to_owned).collect()
}

impl Regions {
    /// The lists of `localectl` and `timedatectl`, or what the files of the system say where
    /// those are missing.
    fn load() -> Self {
        let mut languages = preflight::load_locales();
        if languages.is_empty() {
            languages.push("en_US.UTF-8".into());
        }
        let label = |layout: &String| match names::keymap(layout) {
            // The list has the names alone; the layout's own is for the recipe.
            name if name != *layout => name
                .trim_end_matches(&format!(" ({layout})"))
                .trim_end()
                .to_owned(),
            name => name,
        };
        let mut keyboards = preflight::load_keymaps();
        let sorted = keyboards.is_empty();
        if sorted {
            keyboards = xkb_layouts();
        }
        let mut keyboards: Choices = keyboards
            .into_iter()
            .map(|l| (l.clone(), label(&l)))
            .collect();
        if sorted {
            keyboards.sort_by_key(|(_, name)| name.to_lowercase());
        }
        let mut zones = preflight::load_timezones();
        if zones.is_empty() {
            zones = zoneinfo();
        }
        let mut zones: Choices = zones
            .into_iter()
            .map(|z| (z.clone(), names::timezone(&z)))
            .collect();
        zones.sort_by_key(|(_, name)| name.to_lowercase());
        let languages = languages
            .into_iter()
            .map(|l| (l.clone(), names::language(&l)));
        Self {
            lists: [languages.collect(), keyboards, zones],
            current: [language(), keyboard(), timezone()],
        }
    }
}

fn language() -> String {
    let set = ["LC_ALL", "LANG"]
        .into_iter()
        .filter_map(|v| std::env::var(v).ok());
    let mut set = set.filter(|value| !value.is_empty());
    set.next().unwrap_or_else(|| "en_US.UTF-8".into())
}

fn keyboard() -> String {
    let query = lines(&["setxkbmap", "-query"]);
    let layout = query.iter().find_map(|line| line.strip_prefix("layout:"));
    let layout = layout
        .and_then(|l| l.trim().split(',').next())
        .unwrap_or("");
    if layout.is_empty() { "us" } else { layout }.into()
}

fn timezone() -> String {
    let target = std::fs::read_link("/etc/localtime").unwrap_or_default();
    let target = target.to_string_lossy();
    let zone = target.split_once("/zoneinfo/").map(|(_, zone)| zone);
    zone.unwrap_or("UTC").into()
}

/// The layouts the XKB rules list.
fn xkb_layouts() -> Vec<String> {
    let rules = std::fs::read_to_string("/usr/share/X11/xkb/rules/evdev.lst").unwrap_or_default();
    let section = rules
        .split('!')
        .find_map(|s| s.trim_start().strip_prefix("layout\n"));
    let layouts = section.unwrap_or("").lines();
    let layouts = layouts.filter_map(|line| line.split_whitespace().next());
    let mut layouts: Vec<String> = layouts.filter(|l| *l != "custom").map(Into::into).collect();
    if layouts.is_empty() {
        let usual = [
            "us", "gb", "de", "fr", "es", "it", "pt", "br", "ru", "pl", "cz", "se", "no", "dk",
            "fi", "hu", "gr", "tr", "ua", "il", "ara", "jp", "cn",
        ];
        layouts = usual.map(Into::into).into();
    }
    layouts
}

fn zoneinfo() -> Vec<String> {
    fn walk(base: &Path, below: &str, found: &mut BTreeSet<String>) {
        for entry in std::fs::read_dir(base.join(below))
            .into_iter()
            .flatten()
            .flatten()
        {
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = if below.is_empty() {
                name
            } else {
                format!("{below}/{name}")
            };
            if entry.path().is_dir() {
                if !path.starts_with("posix") && !path.starts_with("right") {
                    walk(base, &path, found);
                }
            } else if path.contains('/') {
                found.insert(path);
            }
        }
    }
    let mut found = BTreeSet::from(["UTC".to_owned()]);
    walk(Path::new("/usr/share/zoneinfo"), "", &mut found);
    found.into_iter().collect()
}

/// Runs a command of the host and says whether it worked. A dry run turns nothing off and
/// changes nothing.
pub fn succeeds(argv: &[&str]) -> bool {
    if dry_run() {
        return true;
    }
    let argv = offline::host_command(argv);
    let output = Command::new(&argv[0]).args(&argv[1..]).output();
    output.is_ok_and(|o| o.status.success())
}
