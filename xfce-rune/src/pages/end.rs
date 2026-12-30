//! After the install: the recovery key, the way into the new system, and how it went.

use std::path::PathBuf;

use bootc_shared::rules::Outcome;
use bootc_shared::{fishermand, offline, progress, source_check, validate};
use rune_xfce::rune::{El, col, row};
use rune_xfce::{
    Build, Button, CheckButton, Event, Expander, LinkButton, LogView, actions, error, label, mono,
    unmarked,
};

use super::{Page, body, page};
use crate::app::Installer;
use crate::dialogs::{self, Dialog};
use crate::i18n::{tr, tr_with};
use crate::system::succeeds;

/// The key that unlocks the disk when nothing else does. It is in no log.
#[derive(Default)]
pub struct RecoveryKey {
    pub key: String,
    noted: bool,
    /// It is on its way to the disk.
    saving: bool,
    problem: String,
}

/// The key of the shared progress fixture, which opens nothing.
const EXAMPLE: &str = "mkta-rdcw-nnhu-fnbx-kwnv-oixz-ahhh-uahf";

impl RecoveryKey {
    pub fn example() -> Self {
        Self {
            key: EXAMPLE.into(),
            ..Self::default()
        }
    }

    pub fn is_saved(&self) -> bool {
        self.noted && !self.key.is_empty() && !self.saving
    }
}

/// How the install ended.
pub struct Ended {
    pub outcome: Outcome,
    /// The last lines of its log.
    pub tail: String,
    /// Why the computer didn't restart.
    pub problem: String,
}

pub fn log_path() -> PathBuf {
    offline::log_dir().join("install.log")
}

/// Fisherman already said the key; the daemon makes it when it is asked.
pub fn enter_key(app: &mut Installer, ev: &mut Event<'_>) {
    app.key = RecoveryKey {
        key: app.run.progress.recovery_key.clone(),
        ..RecoveryKey::default()
    };
    if app.system.demo {
        app.key = RecoveryKey::example();
        return;
    }
    if !app.system.daemon {
        return;
    }
    let make = || {
        let mut conn = fishermand::connect("io.systemd.CryptEnroll")?;
        fishermand::make_recovery_key(&mut conn)
    };
    app.ask_daemon(ev, make, |app, key, _| match key {
        Some(key) => app.key.key = key,
        None => {
            app.key.problem = tr(
                "The installer could not make a recovery key. The disk is installed. Press Try \
                 again.",
            );
        }
    });
}

/// Puts the daemon's key on the disk before the page is left. Fisherman's own is there.
pub fn save_key(app: &mut Installer, ev: &mut Event<'_>) {
    if !app.system.daemon || app.system.demo {
        return app.advance(ev);
    }
    app.key.saving = true;
    app.key.problem.clear();
    let disk = app.disk.clone().unwrap_or_default();
    let key = app.key.key.clone();
    // Sealed to the TPM the disk has an empty passphrase so far.
    let picked = &app.encryption;
    let unlock = match validate::needs_passphrase(&picked.kind) {
        true => picked.passphrase.clone(),
        false => String::new(),
    };
    let save = move || {
        let mut conn = fishermand::connect("io.systemd.CryptEnroll")?;
        fishermand::enroll_recovery(&mut conn, &disk, &key, &unlock)
    };
    app.ask_daemon(ev, save, |app, saved, ev| {
        app.key.saving = false;
        if saved.is_some() {
            return app.advance(ev);
        }
        app.key.problem = tr(
            "The recovery key could not be saved to the disk. It does not unlock the disk yet. \
             Press Done to try again.",
        );
    });
}

pub fn key(app: &Installer, b: &mut Build<'_, Installer>) -> El {
    let brand = app.system.brand;
    let state = &app.key;
    let copy = Button::new("copy-key", brand.text("recovery_key_copy"));
    let copy = copy.on_press(|app: &mut Installer, ev| ev.tx.copy(app.key.key.clone()));
    let mut buttons = row().gap(8.0).child(copy.build(b));
    if !state.key.is_empty() {
        let code = Button::new("show-code", tr("Show QR Code for Recovery Key"));
        let code = code.on_press(|app: &mut Installer, _| app.dialog = Some(Dialog::Code));
        buttons = buttons.child(code.build(b));
    }
    let noted = CheckButton::new("key-noted", brand.text("recovery_key_ack"), state.noted)
        .on_toggle(|app: &mut Installer, on, _| app.key.noted = on);
    let mut all = page(b, brand.text("recovery_key_title"))
        .child(label(b, brand.text("recovery_key_body")))
        .child(mono(b, &state.key).selectable(true))
        .child(buttons)
        .child(noted.build(b));
    if !state.problem.is_empty() {
        all = all.child(error(b, &state.problem));
    }
    if app.system.daemon && state.key.is_empty() {
        let again = Button::new("try-again", unmarked(&tr("_Try again"))).on_press(enter_key);
        all = all.child(row().child(again.build(b)));
    }
    all
}

pub fn handoff(app: &Installer, b: &mut Build<'_, Installer>) -> El {
    let facts = &app.system.facts;
    let mode = match app.system.daemon {
        true => facts.handoff_mode.as_str(),
        false => "reboot",
    };
    let mut words = match mode {
        "migrate" => tr(
            "The system is installed. The live session becomes the installed system: \
                         nothing restarts, and what is open stays open.",
        ),
        "soft_reboot" => tr(
            "The system is installed. Continuing restarts userspace into it; the \
                             live session's files do not carry over.",
        ),
        _ => tr(
            "The system is installed. Continuing restarts the computer into it; remove the \
                 install media when asked.",
        ),
    };
    // One word is for the log and not for a person.
    if app.system.daemon && facts.handoff_reason.trim().contains(' ') {
        words = format!("{words} {}", facts.handoff_reason);
    }
    let later = Button::new("not-now", unmarked(&tr("N_ot now"))).on_press(Installer::advance);
    let go_on = Button::new("continue", tr("Continue")).suggested();
    let go_on = go_on.on_press(|app: &mut Installer, ev| {
        if !app.system.daemon || app.system.demo {
            return app.advance(ev);
        }
        let hand = || {
            let mut conn = fishermand::connect("io.tunaos.Fisherman")?;
            fishermand::handoff(&mut conn, None)
        };
        app.ask_daemon(ev, hand, |app, done, ev| {
            if done.is_some() {
                return app.advance(ev);
            }
            app.handoff_problem = tr(
                "The installed system could not be started from here. Press \
                                      Not now, then Restart.",
            );
        });
    });
    let mut all = page(b, tr("Handoff"))
        .child(label(b, words))
        .child(actions([later.build(b), go_on.build(b)]));
    if !app.handoff_problem.is_empty() {
        all = all.child(error(b, &app.handoff_problem));
    }
    all
}

/// Fisherman's message as a sentence.
fn sentence(message: &str) -> String {
    let message = message.trim();
    let mut letters = message.chars();
    let Some(first) = letters.next() else {
        return String::new();
    };
    let end = match message.ends_with(['.', '!', '?', '…']) {
        true => "",
        false => ".",
    };
    format!("{}{}{end}", first.to_uppercase(), letters.as_str())
}

/// What is said below the headline.
fn told(app: &Installer, ended: &Ended) -> Vec<String> {
    let brand = app.system.brand;
    let state = &app.run.progress;
    let path = log_path().display().to_string();
    let path = [("path", path.as_str())];
    let mut lines = Vec::new();
    match ended.outcome {
        Outcome::Succeeded => {
            lines.push(brand.text("done_subtitle"));
            // Only the new system can say that it started.
            if state.receipt.is_some() || !app.system.daemon {
                let receipt = source_check::receipt_lines(state.receipt.as_ref()).into_iter();
                lines.extend(receipt.map(|(key, value)| {
                    brand.text_with(&key, &[("value", &value), ("path", &value)])
                }));
            }
        }
        Outcome::Cancelled => lines.push(tr_with(
            "You stopped the installation. The target disk holds an incomplete system: start the \
             installer again to use it.\n\nFull log: {path}",
            &path,
        )),
        Outcome::Failed => {
            let error = state.error.as_ref();
            if app.system.daemon && error.is_some_and(|e| e.disk_changed.is_none()) {
                lines.push(tr("The installer may have changed the disk."));
            }
            let disk = progress::failure_lines(error).into_iter();
            lines.extend(disk.map(|key| brand.text(key)));
            let reason = error.map(|e| sentence(&e.message)).unwrap_or_default();
            let last = ended.tail.lines().last().unwrap_or("").trim();
            lines.push(if reason.is_empty() {
                last.into()
            } else {
                reason
            });
            lines.push(tr_with("Full log: {path}", &path));
        }
    }
    lines.retain(|line| !line.is_empty());
    lines
}

fn restart(app: &mut Installer, ev: &mut Event<'_>) {
    let daemon = app.system.daemon && !app.system.demo;
    let job = move || match daemon {
        true => fishermand::connect("io.systemd.Shutdown")
            .and_then(|mut conn| fishermand::reboot(&mut conn, false))
            .is_ok(),
        false => succeeds(&["systemctl", "reboot"]),
    };
    app.background(ev, job, |app, done, _| {
        if let Some(ended) = &mut app.ended {
            ended.problem = match done {
                true => String::new(),
                false => tr("Cannot restart right now. Try again."),
            };
        }
    });
}

pub fn done(app: &Installer, b: &mut Build<'_, Installer>) -> El {
    let brand = app.system.brand;
    let Some(ended) = &app.ended else {
        return body();
    };
    let installed = ended.outcome == Outcome::Succeeded;
    let headline = brand.text(match ended.outcome {
        Outcome::Succeeded => "done_title",
        Outcome::Cancelled => "done_cancelled_title",
        Outcome::Failed => "done_failed_title",
    });
    let mut all = body();
    if let Some(logo) = super::start::logo(app, b).filter(|_| installed) {
        all = all.child(logo);
    }
    all = all
        .child(rune_xfce::title(b, headline).mb(12.0))
        .child(label(b, told(app, ended).join("\n\n")));
    if ended.outcome == Outcome::Failed && !ended.tail.is_empty() {
        let details = Expander::new("details", unmarked(&tr("_Details")));
        all = all.child(details.build(b, |b| {
            let log = LogView::new("details-log", tr("Details"), ended.tail.as_str());
            col().w_full().h(140.0).child(log.mono().build(b))
        }));
    }
    if installed && !brand.store_url.is_empty() {
        let store = LinkButton::new(brand.text("store_label"), &brand.store_url);
        all = all.child(store.build(b));
    }
    if !ended.problem.is_empty() {
        all = all.child(error(b, &ended.problem));
    }
    all.child(col().grow(1.0).mb(-12.0))
        .child(actions(done_buttons(app, installed, b)))
}

fn done_buttons(app: &Installer, installed: bool, b: &Build<'_, Installer>) -> Vec<El> {
    let quit = |key: &str, words: String| Button::new(key, words).on_press(|_, ev| ev.close());
    let mut buttons = vec![quit("close", tr("Close"))];
    if installed {
        buttons.push(quit("not-now", unmarked(&tr("N_ot now"))));
    } else {
        let again = Button::new("try-again", unmarked(&tr("_Try again")));
        buttons.push(again.on_press(|app: &mut Installer, ev| app.show(Page::Confirm, ev)));
        let log = Button::new("view-log", unmarked(&tr("_View install log")));
        buttons.push(log.on_press(|app: &mut Installer, _| dialogs::show_log(app)));
    }
    let off = Button::new("power-off", unmarked(&tr("_Power off")));
    buttons.push(off.on_press(|app: &mut Installer, _| app.dialog = Some(Dialog::PowerOff)));
    if installed {
        let words = app.system.brand.text("done_restart");
        let words = if words.is_empty() {
            tr("Restart now")
        } else {
            words
        };
        buttons.push(Button::new("restart", words).suggested().on_press(restart));
    }
    buttons.into_iter().map(|button| button.build(b)).collect()
}

#[cfg(test)]
mod tests {
    use super::sentence;

    #[test]
    fn a_message_becomes_a_sentence() {
        assert_eq!(sentence("no space left "), "No space left.");
        assert_eq!(sentence("Is it on?"), "Is it on?");
        assert_eq!(sentence(" "), "");
    }
}
