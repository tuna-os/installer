//! Shows one page or dialog filled as if the user had come to it, for a picture. The picks are
//! those of `frontends/pantheon/tests/gui/capture-screens.py`, so that the two can be compared.

use bootc_shared::rules::Outcome;
use bootc_wizard::{gate, run};
use rune_pantheon::Event;

use crate::app::Installer;
use crate::dialogs::Asking;
use crate::i18n::tr;
use crate::pages::Page;

/// What shows beside the pages of the wizard: the recovery page with a key, how an install can
/// end, and the dialogs.
const MORE: [&str; 9] = [
    "recovery-key",
    "cancelled",
    "failed",
    "ask-cancel",
    "ask-exit",
    "ask-erase",
    "power-off",
    "log",
    "qr-code",
];
/// The key of `shared/walkthrough/capture_fixtures.py`. It opens nothing.
const RECOVERY_KEY: &str = "mkta-rdcw-nnhu-fnbx-kwnv-oixz-ahhh-uahf";

pub fn knows(name: &str) -> bool {
    MORE.contains(&name) || gate::find(name).is_some() || Page::find(name).is_some()
}

pub fn names() -> String {
    let pages = Page::ORDER.map(Page::name);
    let gates = gate::GATES.map(gate::id);
    [&pages[..], &MORE, &gates].concat().join(", ")
}

pub fn show(app: &mut Installer, name: &str, ev: &mut Event<'_>) {
    app.gate = gate::find(name);
    let page = match name {
        "recovery-key" | "qr-code" => Page::Recovery,
        "cancelled" | "failed" | "power-off" | "log" => Page::Done,
        "ask-cancel" | "ask-exit" => Page::Progress,
        "ask-erase" => Page::Confirm,
        name => Page::find(name).unwrap_or(Page::Welcome),
    };
    app.picture(page);
    match page {
        Page::Confirm => {
            app.region.pick_last();
            app.identity.fill("jo", "Jo Fisher", "correct horse");
        }
        // The machine that takes the other pictures can't change its clock either.
        Page::Timezone => app.region.deny_clock(),
        Page::Eula => {
            let unreadable = || Err(tr("The terms could not be loaded."));
            app.system.eula.get_or_insert_with(unreadable);
        }
        Page::Identity => app.identity.fill("jo", "Jo Fisher", "correct horse"),
        Page::Progress => run::half_way().for_each(|line| app.install.line(line)),
        Page::Done => {
            app.install.outcome = Some(match name {
                "cancelled" => Outcome::Cancelled,
                "failed" => Outcome::Failed,
                _ => Outcome::Succeeded,
            });
            if name == "failed" {
                let error = r#"{"type":"error","message":"no space left on device",
                    "disk_changed":true}"#;
                app.install.line(&error.replace('\n', ""));
            }
        }
        _ => {}
    }
    if name != "progress" {
        app.enter(page, ev);
    }
    if matches!(name, "recovery-key" | "qr-code") {
        app.recovery.key = RECOVERY_KEY.into();
    }
    app.asking = match name {
        "ask-cancel" => Some(Asking::Cancel),
        "ask-exit" => Some(Asking::Exit),
        "ask-erase" => Some(Asking::Erase { left: 3 }),
        "power-off" => Some(Asking::PowerOff),
        "log" => Some(Asking::Log {
            text: "=== install started ===\nPartitioning disk\n".into(),
            copied: false,
        }),
        "qr-code" => Some(Asking::QrCode),
        _ => None,
    };
}
