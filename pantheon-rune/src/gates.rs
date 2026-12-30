//! What shows in place of the wizard on a computer that can't run the system well, or at all.

use bootc_shared::branding;
use bootc_shared::hardware::{self, GateKind};
use rune_pantheon::rune::{El, col, row};
use rune_pantheon::{Build, Button, ButtonStyle, Event, Placeholder};

use crate::app::Installer;
use crate::i18n::tr;

fn words(gate: GateKind) -> (String, &'static str) {
    match gate {
        GateKind::Ram => (tr("Not enough memory"), "requirements_ram"),
        GateKind::Cpu => (tr("Not enough processing power"), "requirements_cpu"),
        GateKind::Unsupported => (tr("Unsupported firmware"), "requirements_uefi"),
    }
}

pub fn view(_: &Installer, gate: GateKind, b: &mut Build<'_, Installer>) -> El {
    let (title, key) = words(gate);
    let lines = ["requirements_title", key].map(branding::text);
    let lines: Vec<String> = lines.into_iter().filter(|l| !l.is_empty()).collect();
    let what = Placeholder::new(title)
        .description(lines.join("\n\n"))
        .icon("dialog-warning");
    let close = Button::new("close", tr("Close")).on_press(|app: &mut Installer, ev| app.close(ev));
    let act = match hardware::gate_overridable(gate) {
        true => Button::new("continue", tr("Continue anyway"))
            .on_press(move |app: &mut Installer, ev| pass(app, gate, ev)),
        false => Button::new("power-off", tr("Power off"))
            .style(ButtonStyle::Destructive)
            .on_press(|app: &mut Installer, ev| app.power_off(ev)),
    };
    let actions = row().w_full().justify_end().gap(6.0);
    col()
        .w_full()
        .h_full()
        .px(12.0)
        .py(12.0)
        .gap(12.0)
        .child(col().w_full().grow(1.0).center().child(what.build(b)))
        .child(actions.child(close.build(b)).child(act.build(b)))
}

fn pass(app: &mut Installer, gate: GateKind, ev: &mut Event<'_>) {
    match gate {
        GateKind::Ram => app.overrides.ram = true,
        GateKind::Cpu => app.overrides.cpu = true,
        GateKind::Unsupported => return,
    }
    app.open(ev);
}
