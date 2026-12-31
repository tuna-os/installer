//! The deprecated `fisherman` command, with a recipe on its standard input. fishermand is the
//! backend; this is for a computer without its socket and for `TUNA_INSTALLER_BACKEND=legacy`.

use bootc_shared::offline::{self, Use};
use bootc_shared::probe::{self, Facts};
use bootc_shared::validate::{self, Problem};
use bootc_shared::{hardware, plan};
use serde_json::Value;

use crate::run::{self, Batch};

pub fn probe() -> Result<Facts, String> {
    let mut facts = probe::run()?;
    facts.intel_rst |= hides_disks();
    Ok(facts)
}

/// Whether the firmware hides NVMe disks behind Intel RST. The command doesn't say.
fn hides_disks() -> bool {
    let devices = std::fs::read_dir("/sys/bus/pci/devices");
    let mut devices = devices.into_iter().flatten().flatten();
    devices.any(|device| {
        let count = std::fs::read_to_string(device.path().join("remapped_nvme"));
        count.is_ok_and(|n| n.trim().parse::<i64>().is_ok_and(|n| n > 0))
    })
}

pub fn check(partial: &Value) -> Result<Vec<Problem>, String> {
    validate::check(partial)
}

/// What the command says it will do, to bind the install to the disk that was confirmed.
pub fn plan(recipe: &Value) -> Option<Value> {
    let answer = plan::request(recipe).ok()?;
    answer.plan.filter(|_| answer.valid)
}

/// Whether it makes a recovery key: only when nobody chose a passphrase. A page that waits for
/// a key would else never end.
pub fn makes_key(encryption: &str) -> bool {
    encryption == "tpm2-luks"
}

/// A running command.
pub struct Process(u32);

impl Process {
    /// Starts it with `recipe`, bound to `plan`. `hear` gets what it says until it is over.
    pub fn start(
        recipe: &Value,
        plan: Option<&Value>,
        live: bool,
        hear: impl FnMut(Batch) + Send + 'static,
    ) -> Result<Self, String> {
        let argv = offline::fisherman(Use::Install, live)?;
        let recipe = plan::bind(recipe, plan).to_string().into_bytes();
        let id = run::start(&argv, recipe, hear).map_err(|e| format!("{}: {e}", argv[0]))?;
        Ok(Self(id))
    }

    pub fn stop(&self) {
        if let Err(error) = hardware::terminate_process_group(self.0) {
            eprintln!("fisherman can't be stopped: {error}");
        }
    }
}
