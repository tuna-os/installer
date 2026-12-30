//! What to know or to agree to before the choices.

use rune_pantheon::rune::{El, row};
use rune_pantheon::{Build, Button, CheckButton, Label, LogView};

use super::{button_bar, warning};
use crate::app::Installer;
use crate::i18n::tr;

fn power_off(b: &Build<'_, Installer>) -> El {
    Button::new("power-off", tr("Power off"))
        .on_press(|app: &mut Installer, ev| app.power_off(ev))
        .build(b)
}

pub fn prerelease(app: &Installer, content: El, b: &mut Build<'_, Installer>) -> El {
    let words = app.system.disclaimer.clone().unwrap_or_else(|| {
        tr(
            "This is pre-release software. It may break, and it may lose data. Do not install \
            it on a computer that matters.",
        )
    });
    content.child(Label::new(words).build(b))
}

pub fn eula(app: &Installer, content: El, b: &mut Build<'_, Installer>) -> El {
    let terms = app.system.eula.as_ref();
    let words = match terms {
        Some(Ok(terms)) => terms.clone(),
        // Nothing to accept, so the only way out is to power off.
        _ => tr("The terms could not be loaded."),
    };
    let terms_view = LogView::new("terms", tr("Terms of use"), words).document();
    let content = content.child(terms_view.build(b));
    if !matches!(terms, Some(Ok(_))) {
        return content.child(row().w_full().child(power_off(b)));
    }
    let accept = tr("I have read and accept the Terms of Use");
    let accept = CheckButton::new("accept", accept, app.eula_accepted)
        .on_toggle(|app: &mut Installer, on, _| app.eula_accepted = on);
    content.child(accept.build(b))
}

pub fn rst(content: El, b: &mut Build<'_, Installer>) -> El {
    let words = tr(
        "This computer uses Intel RST (RAID mode), which can hide disks. If the disk that you \
         want is not in the list of the next step, switch the storage to AHCI in the firmware \
         settings.",
    );
    content
        .child(warning(words, b))
        .child(button_bar().child(power_off(b)))
}
