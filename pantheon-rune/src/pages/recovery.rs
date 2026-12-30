//! The key that opens the disk when nothing else does.

use std::time::Duration;

use bootc_shared::{branding, fishermand, validate};
use rune_pantheon::rune::{El, row};
use rune_pantheon::{Build, Button, CheckButton, Event, Label};

use super::{is_encrypted, needs_passphrase, problem};
use crate::app::Installer;
use crate::dialogs::Asking;
use crate::i18n::tr;
use crate::system;

const CRYPT_ENROLL: &str = "io.systemd.CryptEnroll";
/// How long the key stays on the clipboard.
const CLIPBOARD: Duration = Duration::from_secs(120);

#[derive(Default)]
pub struct State {
    pub key: String,
    /// The user has it somewhere else.
    pub saved: bool,
    /// It is on its way to the disk.
    busy: bool,
}

impl State {
    /// Without a key there is nothing to go on with.
    pub fn complete(&self) -> bool {
        self.saved && !self.key.is_empty() && !self.busy
    }
}

/// Fisherman makes a key for a disk that the TPM opens, and the daemon for every encrypted one.
pub fn applies(app: &Installer) -> bool {
    match app.daemon {
        true => is_encrypted(app),
        false if app.install.succeeded() => !app.install.said.recovery_key.is_empty(),
        false => validate::needs_tpm2(&app.setup.encryption),
    }
}

pub fn enter(app: &mut Installer, ev: &mut Event<'_>) {
    app.recovery = State::default();
    if !app.daemon {
        app.recovery.key = app.install.said.recovery_key.trim().into();
        return;
    }
    if app.is_demo() {
        return;
    }
    let job = || {
        let mut conn = system::daemon(CRYPT_ENROLL)?;
        fishermand::make_recovery_key(&mut conn).map_err(|e| e.to_string())
    };
    app.background(ev, job, |app, key, _| match key {
        Ok(key) => app.recovery.key = key,
        Err(error) => {
            // What the daemon calls the error is for the log.
            eprintln!("there is no recovery key: {error}");
            app.failure = Some(tr("No recovery key. Do not continue without one."));
        }
    });
}

/// Goes on once the key opens the disk.
pub fn leave(app: &mut Installer, ev: &mut Event<'_>) {
    if !app.daemon || app.is_demo() {
        return app.advance(ev);
    }
    app.recovery.busy = true;
    app.failure = None;
    let disk = app
        .picked_disk()
        .map_or_else(String::new, |d| d.path.clone());
    let key = app.recovery.key.clone();
    let passphrase = match needs_passphrase(app) {
        true => app.setup.passphrase.clone(),
        false => String::new(),
    };
    let job = move || {
        let mut conn = system::daemon(CRYPT_ENROLL)?;
        fishermand::enroll_recovery(&mut conn, &disk, &key, &passphrase).map_err(|e| e.to_string())
    };
    app.background(ev, job, |app, result, ev| {
        app.recovery.busy = false;
        match result {
            Ok(_) => app.advance(ev),
            Err(error) => {
                eprintln!("the recovery key was not enrolled: {error}");
                app.failure = Some(tr(
                    "The recovery key could not be saved to the disk. It does not unlock the \
                     disk yet. Press Done to try again.",
                ));
            }
        }
    });
}

pub fn view(app: &Installer, content: El, b: &mut Build<'_, Installer>) -> El {
    let key = &app.recovery.key;
    let copy = Button::new("copy-key", branding::text("recovery_key_copy"))
        .enabled(!key.is_empty())
        .on_press(|app: &mut Installer, ev| {
            ev.tx.copy_secret(app.recovery.key.clone(), CLIPBOARD);
        });
    let mut buttons = row().w_full().gap(6.0).child(copy.build(b));
    if !key.is_empty() {
        let code = Button::new("show-code", tr("Show QR Code for Recovery Key"))
            .on_press(|app: &mut Installer, _| app.asking = Some(Asking::QrCode));
        buttons = buttons.child(code.build(b));
    }
    let saved = CheckButton::new(
        "saved",
        branding::text("recovery_key_ack"),
        app.recovery.saved,
    )
    .on_toggle(|app: &mut Installer, on, _| app.recovery.saved = on);
    let content = content
        .child(Label::new(branding::text("recovery_key_body")).build(b))
        .child(Label::new(key).mono().selectable().build(b))
        .child(buttons)
        .child(saved.build(b));
    match &app.failure {
        Some(words) => content.child(problem(words, b)),
        None => content,
    }
}
