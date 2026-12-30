//! What comes before the wizard on a computer that can't run the system well, or at all.

use bootc_shared::hardware::{self, GateKind, Overrides};

/// The gates in the order they show in.
pub const GATES: [GateKind; 3] = [GateKind::Ram, GateKind::Cpu, GateKind::Unsupported];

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
