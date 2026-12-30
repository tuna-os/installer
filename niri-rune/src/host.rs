//! What the wizard asks of the computer: fisherman or its daemon, the live session, the network.

use std::process::Command;

use bootc_shared::fishermand::{self, Connection};
use bootc_shared::image_catalog::{self, Catalog};
use bootc_shared::model::{self, DiskInfo};
use bootc_shared::offline::{self, Use};
use bootc_shared::preflight::{self, SessionRegion};
use bootc_shared::probe::{self, DiskData, Facts};
use bootc_shared::validate::{self, Problem};
use bootc_shared::{hardware, plan, source_check};
use serde_json::Value;

const FISHERMAN: &str = "io.tunaos.Fisherman";
const CRYPT_ENROLL: &str = "io.systemd.CryptEnroll";

/// A disk to install to.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Disk {
    pub info: DiskInfo,
    pub data: DiskData,
    /// How much an install needs, on a disk that is too small for one.
    pub needs: Option<String>,
}

/// What the hardware check said.
#[derive(Clone, Debug, Default)]
pub struct Probed {
    pub facts: Facts,
    pub disks: Vec<Disk>,
    /// The filesystem of the live medium, which the daemon copies. Empty without a daemon, or when
    /// it could not be read.
    pub medium: String,
    pub has_nvidia: bool,
}

/// The settings of the live session, and what they can be.
#[derive(Clone, Debug, Default)]
pub struct Session {
    pub now: SessionRegion,
    pub locales: Vec<String>,
    pub keymaps: Vec<String>,
    pub timezones: Vec<String>,
}

/// The answer about the image of a recipe, and this computer's own images.
#[derive(Clone, Debug, Default)]
pub struct Source {
    pub check: Value,
    pub store: Value,
}

/// Something the desktop or the system does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    PowerOff,
    Restart,
    FirmwareSetup,
    NetworkSettings,
}

/// The computer, or what a test has in place of it. Every call can take long.
pub trait Host: Send + Sync {
    /// Whether a daemon does the install.
    fn daemon(&self) -> bool;
    fn probe(&self) -> Result<Probed, String>;
    /// The images, and the operator's `recipe.json`.
    fn catalog(&self) -> (Catalog, Option<Value>);
    fn session(&self) -> Session;
    /// Changes the live session. The error says which settings failed.
    fn apply_session(&self, region: &SessionRegion) -> Result<(), String>;
    /// Tells the daemon about the installed system.
    fn configure(&self, params: Value) -> Result<(), String>;
    /// Whether the registry of `image` answers, or anything at all does.
    fn online(&self, image: &str) -> bool;
    /// What is wrong with a part of a recipe.
    fn validate(&self, partial: &Value) -> Result<Vec<Problem>, String>;
    fn plan(&self, recipe: &Value) -> Option<Value>;
    fn source(&self, recipe: &Value, is_live: bool) -> Source;
    /// A recovery key for the encrypted `disk`, already enrolled.
    fn recovery_key(&self, disk: &str, passphrase: &str) -> Result<String, String>;
    /// Hands the installed system over. True when the session goes on in it.
    fn handoff(&self) -> Result<bool, String>;
    fn order(&self, order: Order) -> Result<(), String>;
}

/// This computer. In a demo it only looks: nothing is changed.
pub struct Computer {
    pub daemon: bool,
    pub demo: bool,
}

fn connect(interface: &str) -> Result<Connection, String> {
    fishermand::connect(interface).map_err(|e| format!("cannot reach fishermand: {e}"))
}

/// Runs a command that says nothing but whether it worked.
fn run(argv: &[String]) -> Result<(), String> {
    let status = Command::new(&argv[0]).args(&argv[1..]).status();
    match status {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(status.to_string()),
        Err(error) => Err(error.to_string()),
    }
}

fn read(argv: &[&str]) -> String {
    let argv = offline::host_command(argv);
    let output = Command::new(&argv[0]).args(&argv[1..]).output();
    let output = output.ok().filter(|o| o.status.success());
    output
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default()
}

/// The filesystem of the partition the live medium started from, found as the daemon finds it:
/// `/` itself can be an overlay.
fn medium() -> String {
    let line = read(&["cat", "/proc/cmdline"]);
    let uuids = line
        .split_whitespace()
        .filter_map(|word| word.strip_prefix("root=UUID="))
        .filter(|uuid| !uuid.contains('/'));
    for uuid in uuids {
        let name = format!("--name=/dev/disk/by-uuid/{uuid}");
        let properties = read(&["udevadm", "info", "--query=property", &name]);
        let known = properties
            .lines()
            .filter_map(|line| line.strip_prefix("ID_FS_TYPE="))
            .find(|fs| ["btrfs", "ext4", "xfs"].contains(fs));
        if let Some(fs) = known {
            return fs.to_owned();
        }
    }
    String::new()
}

/// Marks the disks that are only too small as ones to show, and says how much each needs.
fn small_disks(probe: &mut Value) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let disks = probe.get_mut("disks").and_then(Value::as_array_mut);
    for disk in disks.into_iter().flatten() {
        let bytes = |key: &str| disk.get(key).and_then(Value::as_u64).unwrap_or(0);
        let (size, minimum) = (bytes("sizeBytes"), bytes("minimalSizeBytes"));
        let eligible = disk.get("eligible") == Some(&Value::Bool(true));
        let excluded = disk.get("excludedReason").and_then(Value::as_str) == Some("too_small");
        if excluded || (eligible && size > 0 && size < minimum) {
            let path = disk.get("path").and_then(Value::as_str).unwrap_or_default();
            found.push((path.to_owned(), plan::format_size(minimum)));
            disk["eligible"] = Value::Bool(true);
        }
    }
    found
}

impl Host for Computer {
    fn daemon(&self) -> bool {
        self.daemon
    }

    fn probe(&self) -> Result<Probed, String> {
        let (facts, small) = if self.daemon {
            let mut daemon = connect(FISHERMAN)?;
            let mut probe = fishermand::probe(&mut daemon).map_err(|e| e.to_string())?;
            let gates = fishermand::requirements(&mut daemon).map_err(|e| e.to_string())?;
            let small = small_disks(&mut probe);
            (fishermand::daemon_probe_to_facts(&probe, &gates)?, small)
        } else {
            (probe::run()?, Vec::new())
        };
        let mut data = facts.disk_data.iter().cloned();
        let disks = facts.disks.iter().map(|info| Disk {
            info: info.clone(),
            data: data.next().unwrap_or_default(),
            needs: small
                .iter()
                .find(|(path, _)| *path == info.path)
                .map(|(_, needs)| needs.clone()),
        });
        Ok(Probed {
            disks: disks.collect(),
            medium: if self.daemon { medium() } else { String::new() },
            has_nvidia: hardware::has_nvidia_gpu(),
            facts,
        })
    }

    fn catalog(&self) -> (Catalog, Option<Value>) {
        let operator = model::read_operator_recipe(image_catalog::etc_dir());
        (image_catalog::load_catalog().unwrap_or_default(), operator)
    }

    fn session(&self) -> Session {
        Session {
            now: preflight::load_session_region(),
            locales: preflight::load_locales(),
            keymaps: preflight::load_keymaps(),
            timezones: preflight::load_timezones(),
        }
    }

    fn apply_session(&self, region: &SessionRegion) -> Result<(), String> {
        if self.demo {
            return Ok(());
        }
        let mut failed = Vec::new();
        let mut apply = |name: &str, value: &str, command: fn(&str) -> Vec<String>| {
            let result = match value {
                "" => return false,
                _ => run(&command(value)),
            };
            let worked = result.is_ok();
            failed.extend(result.err().map(|why| format!("{name}: {why}")));
            worked
        };
        if apply(
            "keyboard",
            &region.keyboard,
            preflight::apply_keymap_command,
        ) {
            // For the X11 apps of the session. There can be none.
            let layout = offline::host_command(&["setxkbmap", &region.keyboard]);
            let _ = run(&layout);
        }
        apply("locale", &region.locale, preflight::apply_locale_command);
        apply(
            "timezone",
            &region.timezone,
            preflight::apply_timezone_command,
        );
        match failed.is_empty() {
            true => Ok(()),
            false => Err(failed.join("; ")),
        }
    }

    fn configure(&self, params: Value) -> Result<(), String> {
        if self.demo {
            return Ok(());
        }
        let reply = fishermand::configure_target(&mut connect(FISHERMAN)?, params);
        reply.map(|_| ()).map_err(|e| e.to_string())
    }

    fn online(&self, image: &str) -> bool {
        preflight::check_connectivity(image)
    }

    fn validate(&self, partial: &Value) -> Result<Vec<Problem>, String> {
        if !self.daemon {
            return validate::check(partial);
        }
        let config = fishermand::daemon_config_from_partial(partial);
        let reply = fishermand::validate(&mut connect(FISHERMAN)?, config, true);
        let reply = reply.map_err(|e| e.to_string())?;
        Ok(fishermand::daemon_problems(&reply))
    }

    fn plan(&self, recipe: &Value) -> Option<Value> {
        let answer = plan::request(recipe).ok()?;
        answer.plan.filter(|_| answer.valid)
    }

    fn source(&self, recipe: &Value, is_live: bool) -> Source {
        let request = source_check::Request::from_recipe(recipe, is_live);
        let output = probe::run_output(&request.probe_args()).ok();
        Source {
            check: source_check::check(output.as_deref(), &request),
            store: source_check::bootc_store(output.as_deref()),
        }
    }

    fn recovery_key(&self, disk: &str, passphrase: &str) -> Result<String, String> {
        let mut daemon = connect(CRYPT_ENROLL)?;
        let key = fishermand::make_recovery_key(&mut daemon).map_err(|e| e.to_string())?;
        fishermand::enroll_recovery(&mut daemon, disk, &key, passphrase)
            .map_err(|e| e.to_string())?;
        Ok(key)
    }

    fn handoff(&self) -> Result<bool, String> {
        let reply = fishermand::handoff(&mut connect(FISHERMAN)?, None);
        let reply = reply.map_err(|e| e.to_string())?;
        let yes = |key: &str| reply.get(key) == Some(&Value::Bool(true));
        match yes("started") {
            true => Ok(yes("sessionKeepsRunning")),
            false => Err("the handoff did not start".into()),
        }
    }

    fn order(&self, order: Order) -> Result<(), String> {
        if self.demo {
            return Ok(());
        }
        run(&match order {
            Order::PowerOff => hardware::poweroff_command(),
            Order::Restart => offline::host_command(&["systemctl", "reboot"]),
            Order::FirmwareSetup => hardware::firmware_setup_command(),
            Order::NetworkSettings => hardware::network_settings_command(),
        })
    }
}

/// The command that installs, without a daemon.
pub fn install_command(is_live: bool) -> Result<Vec<String>, String> {
    offline::fisherman(Use::Install, is_live)
}
