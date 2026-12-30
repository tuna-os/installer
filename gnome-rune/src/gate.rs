//! The windows that come before the wizard on a computer that can't run the system well, or at
//! all.

use adw::Event;
use bootc_shared::hardware::{self, GateKind};
pub use bootc_wizard::gate::{GATES, find, id, overrides, shut};

use crate::app::Installer;
use crate::system;

pub fn class(gate: GateKind) -> &'static str {
    match gate {
        GateKind::Ram => "BootcRamWindow",
        GateKind::Cpu => "BootcCpuWindow",
        GateKind::Unsupported => "BootcUnsupportedWindow",
    }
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
