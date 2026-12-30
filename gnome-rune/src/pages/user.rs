//! The first account.

use adw::Event;
use serde_json::json;

use super::encryption::set_strength;
use crate::app::Installer;
use crate::checks::Field;
use crate::files::{self, set_note};
use crate::i18n::{fill, tr};
use crate::recipe::{Account, Image};

const MIN_LENGTH: usize = 8;

const FULLNAME: &str = "user/fullname_entry";
const USERNAME: &str = "user/username_entry";
const PASSWORD: &str = "user/password_entry";
const AGAIN: &str = "user/password_confirmation";

#[derive(Default)]
pub struct State {
    /// The username that followed from the name; one typed by hand stays.
    suggested: String,
}

pub fn build(app: &mut Installer) {
    app.ui.connect(FULLNAME, "changed", "user.name");
    app.ui.connect(USERNAME, "changed", "user.username");
    app.ui.connect(PASSWORD, "changed", "user.typed");
    app.ui.connect(AGAIN, "changed", "user.typed");
    let group = "username_message";
    app.ui.append("user/username_group", "FieldMessage", group);
    show_feedback(app);
}

/// Fills in what a phone sent, once: what is typed here afterwards stays.
pub fn enter(app: &mut Installer, ev: &mut Event<'_>) {
    let Some(sent) = app.companion.received.take() else {
        return;
    };
    for (entry, text) in [
        (FULLNAME, &sent.fullname),
        (USERNAME, &sent.username),
        (PASSWORD, &sent.password),
        (AGAIN, &sent.password),
    ] {
        app.ui.set(entry, "text", text.as_str());
    }
    signal(app, "username", ev);
}

/// Whether the image leaves the first account to the installer.
pub fn applies(app: &Installer) -> bool {
    match &app.choices.image {
        Image::Listed(leaf) => leaf.needs_user_creation,
        Image::Custom(_) => true,
        Image::Medium => app.system.needs_account(),
    }
}

/// The first word of a name, with what a username can have.
fn suggest(fullname: &str) -> String {
    let first = fullname.to_lowercase();
    let first = first.split_whitespace().next().unwrap_or("");
    let fits = |c: &char| c.is_ascii_lowercase() || c.is_ascii_digit() || "_-".contains(*c);
    first.chars().filter(fits).collect()
}

/// How good a password is, as a word and its style class.
fn strength(password: &str) -> (String, &'static str) {
    let length = password.chars().count();
    let has = |kind: fn(char) -> bool| password.chars().any(kind);
    let points = [
        length >= MIN_LENGTH,
        length >= 12,
        has(|c| c.is_ascii_uppercase()),
        has(|c| c.is_ascii_digit()),
        has(|c| !c.is_ascii_alphanumeric()),
    ];
    match points.into_iter().filter(|p| *p).count() {
        0 | 1 => (tr("Weak"), "error"),
        2 => (tr("Fair"), "warning"),
        3 => (tr("Good"), "success"),
        _ => (tr("Strong"), "success"),
    }
}

/// The account as it is typed.
pub fn account(app: &Installer) -> Option<Account> {
    let text = |entry| app.ui.string(entry, "text");
    let account = Account {
        username: text(USERNAME).trim().into(),
        fullname: text(FULLNAME).trim().into(),
        password: text(PASSWORD),
    };
    (applies(app) && !account.username.is_empty()).then_some(account)
}

fn show_feedback(app: &mut Installer) {
    let password = app.ui.string(PASSWORD, "text");
    let again = app.ui.string(AGAIN, "text");
    let short = !password.is_empty() && password.chars().count() < MIN_LENGTH;
    let differs = !again.is_empty() && again != password;
    files::set_error(&mut app.ui, PASSWORD, short);
    files::set_error(&mut app.ui, AGAIN, differs);
    let least = MIN_LENGTH.to_string();
    let message = match short {
        true => fill(&tr("Password must be at least %d characters."), &[&least]),
        false => String::new(),
    };
    set_note(&mut app.ui, "user/password_length_error", &message);
    let message = match differs {
        true => tr("The passwords do not match."),
        false => String::new(),
    };
    set_note(&mut app.ui, "user/password_confirm_error", &message);
    let (message, class) = strength(&password);
    set_strength(app, "user/password_strength_label", &message, class);
    app.ui.set(
        "user/password_strength_row",
        "visible",
        !password.is_empty(),
    );
}

pub fn relabel(app: &mut Installer) {
    show_feedback(app);
}

pub fn complete(app: &Installer) -> bool {
    let password = app.ui.string(PASSWORD, "text");
    !app.ui.string(USERNAME, "text").trim().is_empty()
        && app.checks.ok(Field::Username)
        && password.chars().count() >= MIN_LENGTH
        && app.ui.string(AGAIN, "text") == password
}

pub fn signal(app: &mut Installer, what: &str, ev: &mut Event<'_>) {
    if what == "name" {
        let username = app.ui.string(USERNAME, "text");
        if username.is_empty() || username == app.user.suggested {
            app.user.suggested = suggest(&app.ui.string(FULLNAME, "text"));
            app.ui.set(USERNAME, "text", app.user.suggested.as_str());
        }
    }
    if ["name", "username"].contains(&what) {
        let username = app.ui.string(USERNAME, "text");
        let user = json!({ "user": { "username": username.trim() } });
        app.check(Field::Username, user, ev);
    }
    show_feedback(app);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_username_follows_from_the_first_name() {
        assert_eq!(suggest("Zoë O'Brien"), "zo");
        assert_eq!(suggest("Mary-Jane Doe"), "mary-jane");
        assert_eq!(suggest("  "), "");
    }

    #[test]
    fn each_kind_of_character_makes_a_password_better() {
        assert_eq!(strength("password").1, "error");
        assert_eq!(strength("password1").1, "warning");
        assert_eq!(strength("Passw0rd-and-more").1, "success");
    }
}
