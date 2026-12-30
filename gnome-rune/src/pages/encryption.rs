//! Whether and how the disk is encrypted.

use adw::Event;
use bootc_shared::validate;

use crate::app::Installer;
use crate::files::{self, set_header, set_note};
use crate::i18n::{fill, tr};
use crate::pages::keyboard;

pub const MIN_LENGTH: usize = 8;

#[derive(Default)]
pub struct State {
    /// The types this computer can use.
    offered: Vec<&'static str>,
}

const PASSPHRASE: &str = "encryption/encryption_pass_entry";
const AGAIN: &str = "encryption/encryption_pass_entry_confirm";

fn row(kind: &str) -> String {
    format!("encryption-{kind}")
}

pub fn build(app: &mut Installer) {
    let tpm = app.system.facts.tpm_usable;
    let choices = validate::choices().iter().filter(|c| tpm || !c.needs_tpm2);
    app.encryption.offered = choices.map(|c| c.enc_type.as_str()).collect();
    let offered = app.encryption.offered.clone();
    for kind in &offered {
        let row = row(kind);
        app.ui.append("encryption/choices_group", "PickRow", &row);
        let button = format!("{row}/select_button");
        if *kind != offered[0] {
            let first = format!("encryption-{}/select_button", offered[0]);
            app.ui.set_object(&button, "group", &first);
        }
        app.ui
            .connect(&button, "toggled", &format!("encryption.pick:{kind}"));
    }
    app.ui.connect(PASSPHRASE, "changed", "encryption.typed");
    app.ui.connect(AGAIN, "changed", "encryption.typed");
    // The strongest that also asks for a passphrase.
    let strong = |k: &&&str| **k != "none" && validate::needs_passphrase(k);
    let default = offered.iter().rfind(strong).or_else(|| offered.first());
    match default {
        Some(kind) => pick(app, kind),
        None => {
            let icon = "dialog-error-symbolic";
            files::add_fact(
                &mut app.ui,
                "encryption/choices_group",
                "no_encryption",
                "",
                "",
                icon,
            );
            app.ui.add_css_class("no_encryption", "error");
            app.ui.set(PASSPHRASE, "sensitive", false);
            app.ui.set(AGAIN, "sensitive", false);
        }
    }
}

/// The product's line about a type: its `label` or its `description`.
pub fn text(app: &Installer, kind: &str, what: &str) -> String {
    let key = format!("encryption_{}_{what}", kind.replace('-', "_"));
    app.system.brand.text(&key)
}

pub fn relabel(app: &mut Installer) {
    for kind in app.encryption.offered.clone() {
        let label = match text(app, kind, "label") {
            label if label.is_empty() => kind.to_owned(),
            label => label,
        };
        let about = text(app, kind, "description");
        app.ui.set(&row(kind), "title", label);
        app.ui.set(&row(kind), "subtitle", about);
    }
    if app.encryption.offered.is_empty() {
        let about =
            "The encryption configuration could not be loaded. Installation cannot continue.";
        app.ui.set(
            "no_encryption",
            "title",
            tr("Encryption options unavailable"),
        );
        app.ui.set("no_encryption", "subtitle", tr(about));
    }
    show_feedback(app);
}

pub fn pick(app: &mut Installer, kind: &str) {
    app.choices.encryption = kind.into();
    app.ui
        .set(&format!("{}/select_button", row(kind)), "active", true);
    let takes = validate::needs_passphrase(kind);
    app.ui.set(PASSPHRASE, "sensitive", takes);
    app.ui.set(AGAIN, "sensitive", takes);
    let icon = match kind {
        "none" => "changes-allow-symbolic",
        _ => "changes-prevent-symbolic",
    };
    set_header(&mut app.ui, "encryption", &[("icon-name", icon)]);
    typed(app);
}

fn typed(app: &mut Installer) {
    app.choices.passphrase = app.ui.string(PASSPHRASE, "text");
    show_feedback(app);
}

/// How good a passphrase is, as a message and its style class.
fn strength(passphrase: &str) -> (String, &'static str) {
    let has = |kind: fn(char) -> bool| passphrase.chars().any(kind);
    let kinds = [
        has(char::is_uppercase),
        has(char::is_lowercase),
        has(|c| c.is_ascii_digit()),
        has(|c| !c.is_alphanumeric()),
    ];
    let kinds = kinds.into_iter().filter(|k| *k).count();
    let length = passphrase.chars().count();
    if length < MIN_LENGTH {
        let least = MIN_LENGTH.to_string();
        let message = fill(&tr("Passphrase must be at least %d characters."), &[&least]);
        (message, "error")
    } else if kinds < 2 {
        (tr("Weak — make it longer or more complex"), "error")
    } else if length < 12 || kinds < 3 {
        (tr("Fair — consider making it longer"), "warning")
    } else {
        (tr("Strong passphrase"), "success")
    }
}

/// Shows a message in one of the colours of how good a password is.
pub fn set_strength(app: &mut Installer, label: &str, message: &str, class: &str) {
    for known in ["error", "warning", "success"] {
        app.ui.remove_css_class(label, known);
    }
    app.ui.add_css_class(label, class);
    set_note(&mut app.ui, label, message);
}

fn show_feedback(app: &mut Installer) {
    let used = validate::needs_passphrase(&app.choices.encryption);
    let passphrase = app.choices.passphrase.clone();
    let again = app.ui.string(AGAIN, "text");
    let differs = used && !again.is_empty() && again != passphrase;
    let short = used && !passphrase.is_empty() && passphrase.chars().count() < MIN_LENGTH;
    files::set_error(&mut app.ui, PASSPHRASE, short);
    files::set_error(&mut app.ui, AGAIN, differs);
    let message = match differs {
        true => tr("The passwords do not match."),
        false => String::new(),
    };
    set_note(&mut app.ui, "encryption/confirm_error_label", &message);
    let (message, class) = match used && !passphrase.is_empty() {
        true => strength(&passphrase),
        false => (String::new(), "error"),
    };
    set_strength(app, "encryption/strength_label", &message, class);
}

pub fn complete(app: &Installer) -> bool {
    let kind = &app.choices.encryption;
    let passphrase = &app.choices.passphrase;
    let good =
        || passphrase.chars().count() >= MIN_LENGTH && app.ui.string(AGAIN, "text") == *passphrase;
    app.encryption.offered.contains(&kind.as_str()) && (!validate::needs_passphrase(kind) || good())
}

/// Remembers how the passphrase was typed, for the console that asks for it at start.
pub fn leave(app: &mut Installer) {
    let used = validate::needs_passphrase(&app.choices.encryption);
    if used && app.is_live() && app.choices.keyboard.is_none() {
        app.choices.typed_with = keyboard::active();
    }
}

pub fn signal(app: &mut Installer, what: &str, which: &str, _: &mut Event<'_>) {
    match what {
        "pick"
            if app
                .ui
                .bool(&format!("{}/select_button", row(which)), "active") =>
        {
            pick(app, which);
        }
        "typed" => typed(app),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn longer_and_more_mixed_is_stronger() {
        assert_eq!(strength("Sh0rt!").1, "error");
        assert_eq!(strength("onlyletters").1, "error");
        assert_eq!(strength("letters123").1, "warning");
        assert_eq!(strength("Correct-Horse-7").1, "success");
    }
}
