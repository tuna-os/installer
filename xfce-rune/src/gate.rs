//! What a computer that can't run the system well, or at all, gets instead of the wizard.

use bootc_shared::branding;
use bootc_shared::hardware::{self, GateKind};
pub use bootc_wizard::gate::{find, id, overrides, shut};
use rune_xfce::rune::El;
use rune_xfce::{Build, Button, actions, label, unmarked};

use crate::app::Installer;
use crate::i18n::tr;
use crate::pages::page;
use crate::system::succeeds;

/// What each gate says, and the variable that opens it.
fn about(gate: GateKind) -> (String, &'static str) {
    match gate {
        GateKind::Ram => (tr("Not enough memory"), "requirements_ram"),
        GateKind::Cpu => (tr("Not enough processing power"), "requirements_cpu"),
        GateKind::Unsupported => (tr("Unsupported firmware"), "requirements_uefi"),
    }
}

/// Goes past the gate, to the next that is shut or to the wizard.
fn open(app: &mut Installer) {
    let mut open = overrides();
    // The gates come in this order, so the one before the processor's is open.
    open.ram = true;
    open.cpu |= app.gate == Some(GateKind::Cpu);
    app.gate = shut(&app.system.facts.unmet, &open);
}

pub fn view(gate: GateKind, app: &Installer, b: &mut Build<'_, Installer>) -> El {
    let (title, key) = about(gate);
    let lines = ["requirements_title", key].map(|key| app.system.brand.text(key));
    let body = lines.into_iter().filter(|line| !line.is_empty());
    let body = body.collect::<Vec<_>>().join("\n\n");
    let close = Button::new("close", tr("Close")).autofocus();
    let close = close.on_press(|_, ev| ev.close()).build(b);
    let other = if hardware::gate_overridable(gate) {
        Button::new("continue", unmarked(&tr("C_ontinue anyway")))
            .on_press(|app: &mut Installer, _| open(app))
    } else {
        Button::new("power-off", unmarked(&tr("_Power off"))).on_press(|_, _| power_off())
    };
    page(b, title)
        .h_full()
        .child(label(b, body).grow(1.0))
        .child(actions([close, other.build(b)]))
}

pub fn power_off() {
    succeeds(&["systemctl", "poweroff"]);
}

/// The title of the window.
pub fn window_title() -> String {
    let product = branding::name();
    crate::i18n::tr_with("{product} Installer", &[("product", product)])
}
