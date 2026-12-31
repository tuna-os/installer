//! What the medium says: its recipe, the product, and the facts about the computer.

use std::io::Read;
use std::path::Path;
use std::sync::OnceLock;

use bootc_shared::branding::{self, Branding, LogoSource, logo_source};
use bootc_shared::image_catalog::{self, Catalog, ImageLeaf};
use bootc_shared::model::Machine;
use bootc_shared::probe::{Facts, SECURE_BOOT_VAR, secure_boot_off_at};
use bootc_shared::{fishermand, hardware, offline};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::region::Regions;
use crate::screen::Paragraph;
use crate::{credits, eula, legacy};

/// The name of the app's own icon, shown when a product has no logo.
pub const APP_ICON: &str = "org.bootcinstaller.Installer";

/// A step of the wizard, as the recipe lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub key: String,
    pub template: String,
}

pub struct System {
    /// The medium's recipe. On live media `imgref` names the image that runs.
    pub recipe: Map<String, Value>,
    pub steps: Vec<Step>,
    pub brand: Branding,
    /// The recipe's own words for the first page, where the branding file has none.
    pub welcome_title: Option<String>,
    pub welcome_subtitle: Option<String>,
    pub facts: Facts,
    /// Why there are no facts.
    pub probe_error: Option<String>,
    pub catalog: Catalog,
    /// The images the medium's recipe lists besides the catalog's.
    pub recipe_leaves: Vec<ImageLeaf>,
    pub machine: Machine,
    /// Installs over fishermand, and not with a recipe for the deprecated command.
    pub daemon: bool,
    /// Plays a transcript and changes nothing.
    pub demo: bool,
    pub regions: Regions,
    /// What the product says about software that isn't finished; empty when it says nothing.
    pub disclaimer: Option<String>,
    /// The terms of the medium. Empty ones could not be read, and there is no way on then.
    pub agreement: Option<Vec<Paragraph>>,
    /// Whether a disk has a filesystem; nothing when the host can't tell.
    pub has_filesystem: fn(&str) -> Option<bool>,
    /// Who the product names; empty when it has no credits to show.
    pub credits: Vec<Paragraph>,
}

fn recipe_paths() -> Vec<String> {
    if let Ok(path) = std::env::var("BOOTC_CUSTOM_RECIPE") {
        return vec![path];
    }
    let etc = image_catalog::etc_dir();
    let product = |name| format!("{etc}/{name}/recipe.json");
    let mut paths: Vec<_> = ["bootc-installer", "bootcos-installer", "vanilla-installer"]
        .map(product)
        .into();
    paths.push("/app/share/bootc-installer/recipe.json".into());
    paths
}

/// A recipe the wizard can use: an object whose `steps` are objects.
fn parse_recipe(text: &str) -> Result<Map<String, Value>, String> {
    let recipe: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let Value::Object(recipe) = recipe else {
        return Err("Recipe is not a dictionary".into());
    };
    let steps = recipe.get("steps").and_then(Value::as_object);
    let steps = steps.ok_or("Recipe has no 'steps' dictionary")?;
    match steps.iter().find(|(_, step)| !step.is_object()) {
        Some((key, _)) => Err(format!("Step {key} is not a dictionary")),
        None => Ok(recipe),
    }
}

/// The recipe of the medium, or an empty one: then the wizard has all its pages.
fn load_recipe() -> Map<String, Value> {
    let paths = recipe_paths();
    for path in paths.iter().filter(|p| Path::new(p).exists()) {
        let text = std::fs::read_to_string(path).map_err(|e| e.to_string());
        match text.and_then(|t| parse_recipe(&t)) {
            Ok(recipe) => return recipe,
            Err(error) => eprintln!("{path}: {error}"),
        }
    }
    Map::new()
}

/// A command of a step's `display-conditions`: it holds when it succeeds and prints anything
/// but `1`.
fn condition_holds(command: &str) -> bool {
    let output = std::process::Command::new("timeout")
        .args(["60", "sh", "-c", command])
        .output();
    output.is_ok_and(|o| {
        let said = [o.stdout, o.stderr].concat();
        o.status.success() && !said.is_empty() && said != b"1"
    })
}

fn steps(recipe: &Map<String, Value>) -> Vec<Step> {
    let steps = recipe.get("steps").and_then(Value::as_object);
    let steps = steps.into_iter().flatten().filter(|(_, step)| {
        let conditions = step.get("display-conditions").and_then(Value::as_array);
        let mut conditions = conditions.into_iter().flatten().filter_map(Value::as_str);
        conditions.all(condition_holds)
    });
    let step = |(key, step): (&String, &Value)| Step {
        key: key.clone(),
        template: step
            .get("template")
            .and_then(Value::as_str)
            .unwrap_or("")
            .into(),
    };
    steps.map(step).collect()
}

fn recipe_leaves(recipe: &Map<String, Value>) -> Vec<ImageLeaf> {
    let Some(images) = recipe.get("images").filter(|i| i.is_array()) else {
        return Vec::new();
    };
    let manifest = json!({ "images": images }).to_string();
    let parsed = image_catalog::parse_manifest(&manifest).unwrap_or_default();
    parsed.leaves
}

/// The first four digits of a hash of the computer's serial number, the same at each start.
fn hostname_suffix() -> &'static str {
    static SUFFIX: OnceLock<String> = OnceLock::new();
    SUFFIX.get_or_init(|| {
        let read = |file: &str| std::fs::read_to_string(format!("/sys/class/dmi/id/{file}")).ok();
        let serial = ["product_serial", "board_serial"]
            .into_iter()
            .filter_map(read);
        let serial = serial.map(|s| s.trim().to_owned()).find(|s| !s.is_empty());
        let serial = serial.unwrap_or_else(|| {
            let mut random = [0; 4];
            let read =
                std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut random));
            if let Err(error) = read {
                eprintln!("/dev/urandom: {error}");
            }
            format!("{random:02x?}")
        });
        let hash = Sha256::digest(serial.as_bytes());
        format!("{:02x}{:02x}", hash[0], hash[1])
    })
}

/// A name for a computer on the network, by RFC 1123.
fn hostname(stem: &str, suffix: &str) -> String {
    let stem = stem
        .to_lowercase()
        .replace(|c: char| !c.is_ascii_alphanumeric(), "-");
    match stem.trim_matches('-') {
        "" => format!("localhost-{suffix}"),
        stem => format!("{stem}-{suffix}"),
    }
}

impl System {
    /// A name for this computer that starts with `stem`, or with the product's when that is
    /// empty. The model of the computer is not in it: it would tell the network.
    pub fn suggest_hostname(&self, stem: &str) -> String {
        let stem = if stem.is_empty() {
            &self.brand.default_hostname
        } else {
            stem
        };
        hostname(stem, hostname_suffix())
    }

    /// Reads all of it from this computer.
    pub fn load() -> Self {
        let daemon = fishermand::use_daemon();
        if !daemon {
            // Say it: in a sandbox that can't see the socket, nothing else would.
            let socket = fishermand::socket_path("io.tunaos.Fisherman");
            eprintln!("fishermand at {socket} is not used: the fisherman command installs");
        }
        let (facts, error) = match if daemon {
            probe_daemon()
        } else {
            legacy::probe()
        } {
            Ok(facts) => (facts, None),
            Err(error) => (Facts::default(), Some(error)),
        };
        let catalog = image_catalog::load_catalog().unwrap_or_default();
        let mut system = Self::new(load_recipe(), branding::get().clone(), facts, catalog);
        system.machine.has_nvidia = hardware::has_nvidia_gpu();
        system.probe_error = error;
        system.daemon = daemon;
        system.demo = is_demo();
        system.regions = Regions::load();
        let (release, experiment) = branding::release_facts();
        system.disclaimer = branding::is_prerelease(release).then(|| experiment.clone());
        system.agreement = eula::load();
        system
    }

    /// Merges them: a branding file names the product before the recipe does, and the recipe
    /// before `os-release`. On live media the running image is the one to install, so there is
    /// no image step.
    pub fn new(
        mut recipe: Map<String, Value>,
        mut brand: Branding,
        facts: Facts,
        catalog: Catalog,
    ) -> Self {
        let said = |recipe: &Map<String, Value>, key: &str| {
            let text = recipe.get(key).and_then(Value::as_str);
            text.filter(|t| !t.is_empty() && !brand.from_file)
                .map(str::to_owned)
        };
        let (name, logo) = (said(&recipe, "distro_name"), said(&recipe, "distro_logo"));
        let title = said(&recipe, "welcome_title");
        let subtitle = said(&recipe, "welcome_subtitle");
        let store = said(&recipe, "store_url");
        if let Some(name) = name {
            brand.name = name;
        }
        if let Some(store) = store {
            brand.store_url = store;
        }
        brand.logo = match logo {
            Some(logo) => logo,
            None if brand.logo.is_empty() => APP_ICON.into(),
            None => brand.logo,
        };
        // A Flatpak sees the files of the host elsewhere.
        if let LogoSource::File(path) = logo_source(&brand.logo, offline::in_flatpak()) {
            brand.logo = path;
        }
        let mut steps = steps(&recipe);
        if facts.is_live {
            steps.retain(|s| s.template != "image");
            let named = |key: &str| {
                recipe
                    .get(key)
                    .and_then(Value::as_str)
                    .is_some_and(|v| !v.is_empty())
            };
            if !named("local_imgref") && !named("imgref") && !facts.live_image.is_empty() {
                recipe.insert("imgref".into(), json!(facts.live_image));
            }
        }
        let credits = credits::load(&brand, offline::in_flatpak());
        Self {
            credits,
            welcome_title: title,
            welcome_subtitle: subtitle,
            machine: Machine {
                has_nvidia: false,
                is_live: facts.is_live,
                offline_images: facts.offline_images.clone(),
            },
            recipe_leaves: recipe_leaves(&recipe),
            recipe,
            steps,
            brand,
            facts,
            probe_error: None,
            catalog,
            daemon: false,
            demo: false,
            regions: Regions::default(),
            disclaimer: None,
            agreement: None,
            has_filesystem,
        }
    }

    /// A text field of the medium's recipe, or empty.
    pub fn text(&self, key: &str) -> &str {
        self.recipe
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
    }

    /// Whether the medium's recipe lets the wizard ask about this. One that lists no steps
    /// leaves nothing out.
    pub fn asks(&self, template: &str) -> bool {
        let live_image = template == "image" && self.facts.is_live;
        let all = self.recipe.get("steps").is_none();
        !live_image && (all || self.steps.iter().any(|step| step.template == template))
    }

    /// The images to choose from: the medium's own first.
    pub fn images(&self) -> impl Iterator<Item = &ImageLeaf> {
        self.recipe_leaves.iter().chain(&self.catalog.leaves)
    }

    /// Whether the wizard makes the first account when no image page asks which image.
    pub fn needs_account(&self) -> bool {
        let imgref = self.text("imgref");
        let own = self.recipe_leaves.iter().find(|l| l.imgref == imgref);
        if let Some(leaf) = own {
            return leaf.needs_user_creation;
        }
        // A lone entry that names no image is about the one image there is.
        let names = ["imgref", "tag", "registry", "children"];
        let images = self.recipe.get("images").and_then(Value::as_array);
        if let Some([only]) = images.map(Vec::as_slice)
            && !names.iter().any(|k| only.get(k).is_some())
        {
            let said = only.get("needs_user_creation").and_then(Value::as_bool);
            return said.unwrap_or(true);
        }
        self.catalog.needs_user_creation(imgref)
    }
}

/// Whether `TUNA_INSTALLER_DRY_RUN` or `BOOTC_DEMO` asks for a run that installs nothing.
pub fn is_demo() -> bool {
    let asks = |name| std::env::var(name).is_ok_and(|asked| !["", "0"].contains(&asked.as_str()));
    asks("TUNA_INSTALLER_DRY_RUN") || asks("BOOTC_DEMO")
}

/// Whether the computer runs from its battery alone.
pub fn on_battery() -> bool {
    let supplies = std::fs::read_dir("/sys/class/power_supply");
    let supplies = supplies.into_iter().flatten().flatten();
    let supplies = supplies.map(|supply| {
        ["type", "scope", "status", "online"].map(|name| {
            let text = std::fs::read_to_string(supply.path().join(name));
            text.unwrap_or_default().trim().to_owned()
        })
    });
    let supplies: Vec<_> = supplies.collect();
    // A mouse has a battery too.
    let battery = |s: &[String; 4]| s[0] == "Battery" && s[1] != "Device" && s[2] == "Discharging";
    let plugged = |s: &[String; 4]| s[0] != "Battery" && s[3] == "1";
    supplies.iter().any(battery) && !supplies.iter().any(plugged)
}

/// Whether `device` or one of its partitions has a filesystem, as the host's `lsblk` says it.
pub fn has_filesystem(device: &str) -> Option<bool> {
    let ask = ["timeout", "10", "lsblk", "-no", "FSTYPE", "--", device];
    let argv = offline::host_command(&ask);
    let output = std::process::Command::new(&argv[0])
        .args(&argv[1..])
        .output()
        .ok()?;
    let found = !output.stdout.trim_ascii().is_empty();
    output.status.success().then_some(found)
}

/// What the daemon says about this computer.
pub fn probe_daemon() -> Result<Facts, String> {
    let ask = || {
        let mut conn = fishermand::connect("io.tunaos.Fisherman")?;
        let gates = fishermand::requirements(&mut conn)?;
        Ok::<_, fishermand::Error>((fishermand::probe(&mut conn)?, gates))
    };
    let (probe, gates) = ask().map_err(|e| e.to_string())?;
    let mut facts = fishermand::daemon_probe_to_facts(&probe, &gates)?;
    // Not under test: what the machine that runs the tests has is not what they are about.
    let var = Path::new(SECURE_BOOT_VAR);
    facts.secure_boot_off = !cfg!(test) && secure_boot_off_at(var);
    Ok(facts)
}

/// Runs a command of the host and says whether it worked. A demo changes nothing.
pub fn succeeds(argv: &[&str]) -> bool {
    is_demo() || run(&offline::host_command(argv))
}

/// The same for a command that already says how to reach the host.
pub fn run(argv: &[String]) -> bool {
    let output = std::process::Command::new(&argv[0])
        .args(&argv[1..])
        .output();
    output.is_ok_and(|o| o.status.success())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn system(recipe: Value, branding: Option<Value>, facts: Facts) -> System {
        let recipe = parse_recipe(&recipe.to_string()).unwrap();
        let file = branding.and_then(|b| b.as_object().cloned());
        let brand = branding::from_sources(file.as_ref(), Some("NAME=Hatos\nID=hatos\n"), "");
        System::new(recipe, brand, facts, Catalog::default())
    }

    #[test]
    fn a_branding_file_names_the_product_before_the_recipe() {
        let recipe = json!({"distro_name": "Recipe OS", "welcome_title": "Hi", "steps": {}});
        let s = system(recipe.clone(), None, Facts::default());
        assert_eq!(
            (s.brand.name.as_str(), s.welcome_title.as_deref()),
            ("Recipe OS", Some("Hi"))
        );
        let s = system(recipe, Some(json!({"name": "File OS"})), Facts::default());
        assert_eq!(s.brand.name, "File OS");
        assert_eq!(s.welcome_title, None);
    }

    #[test]
    fn without_a_name_the_recipe_leaves_it_to_os_release() {
        let s = system(json!({"steps": {}}), None, Facts::default());
        assert_eq!(
            (s.brand.name.as_str(), s.brand.logo.as_str()),
            ("Hatos", APP_ICON)
        );
    }

    #[test]
    fn live_media_install_the_image_that_runs() {
        let recipe = json!({"steps": {"i": {"template": "image"}, "d": {"template": "disk"}}});
        let live = Facts {
            is_live: true,
            live_image: "example.org/os:1".into(),
            ..Facts::default()
        };
        let s = system(recipe.clone(), None, live);
        assert_eq!(
            s.steps,
            [Step {
                key: "d".into(),
                template: "disk".into()
            }]
        );
        assert_eq!(s.text("imgref"), "example.org/os:1");
        let s = system(recipe, None, Facts::default());
        assert_eq!(s.steps.len(), 2);
    }

    #[test]
    fn a_step_shows_when_its_conditions_hold() {
        let recipe = json!({"steps": {
            "a": {"template": "disk", "display-conditions": ["echo yes"]},
            "b": {"template": "user", "display-conditions": ["echo yes", "false"]},
            "c": {"template": "image", "display-conditions": ["true"]},
        }});
        let s = system(recipe, None, Facts::default());
        let keys: Vec<_> = s.steps.iter().map(|s| s.key.as_str()).collect();
        assert_eq!(keys, ["a"]);
        assert!(s.asks("disk") && !s.asks("user"));
    }

    #[test]
    fn steps_keep_the_order_of_the_recipe() {
        let s = system(
            json!({"steps": {"z": {}, "a": {}, "m": {}}}),
            None,
            Facts::default(),
        );
        let keys: Vec<_> = s.steps.iter().map(|s| s.key.as_str()).collect();
        assert_eq!(keys, ["z", "a", "m"]);
    }

    #[test]
    fn a_hostname_is_one_the_network_takes() {
        assert_eq!(hostname("hatos", "1a2b"), "hatos-1a2b");
        assert_eq!(hostname("Hat OS!", "1a2b"), "hat-os-1a2b");
        assert_eq!(hostname("", "1a2b"), "localhost-1a2b");
    }

    #[test]
    fn a_recipe_without_steps_is_refused() {
        assert!(parse_recipe("{}").is_err());
        assert!(parse_recipe("[]").is_err());
        assert!(parse_recipe(r#"{"steps": {"a": 1}}"#).is_err());
    }

    #[test]
    fn the_recipes_own_image_says_who_makes_the_account() {
        let images = json!([{"needs_user_creation": false}]);
        let s = system(
            json!({"steps": {}, "images": images}),
            None,
            Facts::default(),
        );
        assert!(!s.needs_account());
        let s = system(json!({"steps": {}}), None, Facts::default());
        assert!(s.needs_account());
    }
}
