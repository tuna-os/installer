use bootc_shared::rules::available_encryption_choices;
use bootc_shared::validate::needs_passphrase;
use rune_plasma::rune::El;
use rune_plasma::{
    FormCard, InlineMessage, MessageKind, Style, TextField, label, radio_group, wide_row,
};

use super::{B, FAR, card_width, middle, stacked};
use crate::i18n::tr;
use crate::installer::Installer;

/// The field of a card, with what is wrong with it.
fn row(b: &B<'_>, title: &str, field: TextField<Installer>, problem: Option<String>) -> El {
    let field = field.problem(problem.is_some()).build(b);
    let row = wide_row(b, title, field);
    match problem {
        Some(problem) => {
            let color = Style::of(&b.look).negative;
            row.child(label(b, problem).color(color))
        }
        None => row,
    }
}

/// `first`, and `second` where it must be typed again.
fn secrets(
    b: &B<'_>,
    card: FormCard,
    [first, second]: [(&'static str, String, &str); 2],
    shown: [bool; 2],
    mismatch: String,
    set: fn(&mut Installer, usize, Option<String>),
) -> FormCard {
    let differs = !second.2.is_empty() && first.2 != second.2;
    let mut card = card.no_lines();
    for (i, (id, title, value)) in [first, second].into_iter().enumerate() {
        // Kirigami's own words, which the catalogs of the installer don't have.
        let show = "Show Password";
        let field = TextField::new(id, title.clone(), value)
            .secret(shown[i], show, move |app: &mut Installer, _| {
                set(app, i, None);
            })
            .on_change(move |app: &mut Installer, text, _| set(app, i, Some(text)));
        let problem = (i == 1 && differs).then(|| mismatch.clone());
        // Two of them have more room between them than the rows of a list.
        let row = row(b, &title, field, problem);
        card = card.row(row.pb(16.0));
    }
    card
}

pub fn encryption(app: &Installer, b: &mut B<'_>) -> El {
    let width = card_width(b);
    let intro = tr(
        "Encryption protects your files if the disk is lost or stolen. It cannot be turned on later without reinstalling.",
    );
    let mut parts = vec![(middle(b, intro), FAR)];
    let current = &app.recipe.encryption.enc_type;
    if app.system.daemon {
        let text = tr(
            "This computer has no TPM 2.0 that can unlock the disk. Set a passphrase. You type it each time the computer starts.",
        );
        parts.push((
            InlineMessage::new(MessageKind::Information, text).build(b),
            FAR,
        ));
    } else {
        let choices = available_encryption_choices(app.system.machine.facts.tpm_usable);
        let choices: Vec<_> = choices
            .into_iter()
            .map(|kind| {
                let about = format!("{}_description", copy_key(kind));
                (
                    kind.to_owned(),
                    encryption_label(app, kind),
                    app.text(&about),
                )
            })
            .collect();
        let title = app.step.name();
        let group = radio_group(
            b,
            "encryption",
            &title,
            &choices,
            current,
            |app: &mut Installer, id, _| app.choose_encryption(&id),
        );
        parts.push((FormCard::new(width).row(group).build(b), FAR));
    }
    if needs_passphrase(current) {
        let card = secrets(
            b,
            FormCard::new(width),
            [
                (
                    "passphrase",
                    tr("Passphrase"),
                    &app.recipe.encryption.passphrase,
                ),
                (
                    "passphrase-again",
                    tr("Confirm passphrase"),
                    &app.passphrase.again,
                ),
            ],
            app.passphrase.shown,
            tr("Passphrases do not match."),
            |app, i, text| match (i, text) {
                (i, None) => app.passphrase.shown[i] = !app.passphrase.shown[i],
                (0, Some(text)) => {
                    app.recipe.encryption.passphrase = text;
                    app.check_fields();
                }
                (_, Some(text)) => app.passphrase.again = text,
            },
        );
        parts.push((card.build(b), super::NEAR));
        if app.recipe.keyboard.is_some() {
            let text = tr(
                "You type the passphrase with the keyboard layout of this session. The installed system reads it with the layout that you chose: use characters that are the same on both.",
            );
            parts.push((
                InlineMessage::new(MessageKind::Warning, text).build(b),
                super::NEAR,
            ));
        }
    }
    if let Some(problem) = app.problem("encryption") {
        parts.push((
            InlineMessage::new(MessageKind::Error, problem).build(b),
            super::NEAR,
        ));
    }
    stacked(b, parts)
}

fn copy_key(kind: &str) -> String {
    format!("encryption_{}", kind.replace('-', "_"))
}

pub fn encryption_label(app: &Installer, kind: &str) -> String {
    app.text(&format!("{}_label", copy_key(kind)))
}

pub fn account(app: &Installer, b: &mut B<'_>) -> El {
    let width = card_width(b);
    let mut parts = Vec::new();
    if !app.needs_account() {
        let text = tr("The selected image creates its own user account, so this step is optional.");
        let note = InlineMessage::new(MessageKind::Information, text);
        parts.push((note.build(b), FAR));
    }
    let intro =
        tr("Create the account you will sign in with. It can also administer this computer.");
    parts.push((middle(b, intro), FAR));
    let typed = &app.account;
    let title = tr("Full name (optional)");
    let field = TextField::new("fullname", title.clone(), &typed.fullname).on_change(
        |app: &mut Installer, text, _| {
            app.account.fullname = text;
            app.sync_user();
        },
    );
    let fullname = row(b, &title, field, None);
    let title = tr("Username");
    let field = TextField::new("username", title.clone(), &typed.username).on_change(
        |app: &mut Installer, text, _| {
            app.account.username = text;
            app.sync_user();
            app.check_fields();
        },
    );
    let username = row(b, &title, field, app.problem("user.username"));
    let names = FormCard::new(width).row(fullname).row(username);
    parts.push((names.build(b), FAR));
    let card = secrets(
        b,
        FormCard::new(width),
        [
            ("password", tr("Password"), &typed.password),
            ("password-again", tr("Confirm password"), &typed.again),
        ],
        typed.shown,
        tr("Passwords do not match."),
        |app, i, text| match (i, text) {
            (i, None) => app.account.shown[i] = !app.account.shown[i],
            (0, Some(text)) => {
                app.account.password = text;
                app.sync_user();
            }
            (_, Some(text)) => app.account.again = text,
        },
    );
    parts.push((card.build(b), FAR));
    stacked(b, parts)
}
