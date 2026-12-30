//! The windows that come before the wizard on a computer that can't run the system well, or at
//! all.

use adw::Event;
use bootc_shared::hardware::{self, GateKind, Overrides};

use crate::app::Installer;
use crate::system;

/// The gates in the order they show in.
const GATES: [GateKind; 3] = [GateKind::Ram, GateKind::Cpu, GateKind::Unsupported];

/// The name of a gate, in the readiness stamp and for `--page`.
pub fn id(gate: GateKind) -> &'static str {
    match gate {
        GateKind::Ram => "requirements-ram",
        GateKind::Cpu => "requirements-cpu",
        GateKind::Unsupported => "requirements-uefi",
    }
}

pub fn find(name: &str) -> Option<GateKind> {
    GATES.into_iter().find(|gate| id(*gate) == name)
}

pub fn class(gate: GateKind) -> &'static str {
    match gate {
        GateKind::Ram => "BootcRamWindow",
        GateKind::Cpu => "BootcCpuWindow",
        GateKind::Unsupported => "BootcUnsupportedWindow",
    }
}

/// The gates that `IGNORE_RAM` and `IGNORE_CPU` open.
pub fn overrides() -> Overrides {
    let ignored = |gate| hardware::override_env(gate).and_then(std::env::var_os);
    Overrides {
        ram: ignored(GateKind::Ram).is_some(),
        cpu: ignored(GateKind::Cpu).is_some(),
    }
}

/// The first gate that is shut, by what fisherman found. It found nothing when it couldn't be
/// asked, and then nothing is shut.
pub fn shut(unmet: &[String], overrides: &Overrides) -> Option<GateKind> {
    let shut = hardware::blocking_gates(unmet, overrides);
    GATES.into_iter().find(|gate| shut.contains(gate))
}

pub fn build(app: &mut Installer) {
    for gate in GATES {
        let class = class(gate);
        let button = match hardware::gate_overridable(gate) {
            true => "btn_continue",
            false => "btn_poweroff",
        };
        app.ui
            .connect(&format!("{class}/{button}"), "clicked", "gate");
        let line = id(gate).replace('-', "_");
        let lines = ["requirements_title", &line].map(|key| app.system.brand.text(key));
        let lines: Vec<String> = lines.into_iter().filter(|l| !l.is_empty()).collect();
        let label = format!("{class}/description_label");
        app.ui.set(&label, "label", lines.join("\n"));
    }
}

/// The button of the gate that shows: to go on anyway, or to power off when that can't work.
pub fn pressed(app: &mut Installer, ev: &mut Event<'_>) {
    match app.gate {
        Some(GateKind::Ram) => app.overrides.ram = true,
        Some(GateKind::Cpu) => app.overrides.cpu = true,
        Some(GateKind::Unsupported) if app.is_demo() => return ev.close(),
        Some(GateKind::Unsupported) => {
            system::spawn(&hardware::poweroff_command());
            return;
        }
        None => return,
    }
    app.open(ev);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_gate_after_the_other() {
        let unmet = ["uefi", "cpu", "ram"].map(String::from);
        let mut open = Overrides::default();
        assert_eq!(shut(&unmet, &open), Some(GateKind::Ram));
        open.ram = true;
        assert_eq!(shut(&unmet, &open), Some(GateKind::Cpu));
        open.cpu = true;
        assert_eq!(shut(&unmet, &open), Some(GateKind::Unsupported));
        assert_eq!(shut(&[], &Overrides::default()), None);
    }
}
