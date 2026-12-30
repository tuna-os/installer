//! The name of the computer and its first account.

use bootc_shared::rules;
use rune_pantheon::rune::{El, col, row};
use rune_pantheon::{Build, CheckButton, Entry, Event, HeaderLabel};
use serde_json::json;

use super::{Field, form, reveal};
use crate::app::Installer;
use crate::checks::Topic;
use crate::i18n::tr;

#[derive(Default)]
pub struct State {
    /// What the user typed. The image or the product names the computer until then.
    pub hostname: Option<String>,
    pub username: String,
    pub fullname: String,
    pub password: String,
    pub again: String,
    shown: [bool; 2],
    pub autologin: bool,
}

impl State {
    /// For pictures.
    pub fn fill(&mut self, username: &str, fullname: &str, password: &str) {
        (self.username, self.fullname) = (username.into(), fullname.into());
        (self.password, self.again) = (password.into(), password.into());
    }
}

pub fn complete(app: &Installer) -> bool {
    let id = &app.identity;
    let wrong = |fields: &[&str]| app.checks.problem(Topic::Account, fields).is_some();
    let account = rules::account_complete(&id.username, &id.password, &id.again);
    !wrong(&["hostname"]) && (!app.needs_account() || account && !wrong(&["user"]))
}

pub fn enter(app: &mut Installer, ev: &mut Event<'_>) {
    let mut partial = json!({"hostname": app.hostname()});
    if app.needs_account() {
        partial["user"] = json!({"username": app.identity.username});
    }
    let choices = match app.daemon && app.identity.autologin {
        true => json!({"autologin": true}),
        false => json!({}),
    };
    app.check(Topic::Account, partial, choices, ev);
}

pub fn view(app: &Installer, content: El, b: &mut Build<'_, Installer>) -> El {
    let id = &app.identity;
    let next = |app: &mut Installer, ev: &mut Event<'_>| app.next(ev);
    let wrong = |fields: &[&str]| app.checks.problem(Topic::Account, fields);
    let hostname_wrong = wrong(&["hostname"]);
    let hostname = Entry::new("hostname", tr("Hostname"), app.hostname())
        .wrong(hostname_wrong.is_some())
        .on_submit(next)
        .on_change(|app: &mut Installer, text, ev| {
            app.identity.hostname = Some(text);
            enter(app, ev);
        });
    let hostname = Field::new(tr("Hostname"), hostname.build(b)).problem(hostname_wrong);
    let mut content = content.child(form(vec![hostname], true, b));
    if app.needs_account() {
        content = content.child(account(app, wrong(&["user"]), b));
    }
    if app.daemon {
        let auto = CheckButton::new("autologin", tr("Sign in automatically"), id.autologin)
            .on_toggle(|app: &mut Installer, on, ev| {
                app.identity.autologin = on;
                enter(app, ev);
            });
        content = content.child(auto.build(b));
    }
    content
}

fn account(app: &Installer, wrong: Option<String>, b: &mut Build<'_, Installer>) -> El {
    let id = &app.identity;
    let next = |app: &mut Installer, ev: &mut Event<'_>| app.next(ev);
    let username = Entry::new("username", tr("User name"), &id.username)
        .wrong(wrong.is_some())
        .on_submit(next)
        .on_change(|app: &mut Installer, text, ev| {
            app.identity.username = text;
            enter(app, ev);
        });
    let fullname = Entry::new("fullname", tr("Full name"), &id.fullname)
        .on_submit(next)
        .on_change(|app: &mut Installer, text, _| app.identity.fullname = text);
    let secret = |i: usize, key: &'static str, label: String, value: &str| {
        let shown = id.shown[i];
        let (icon, what) = reveal(shown);
        Entry::new(key, label, value)
            .secret(!shown)
            .on_submit(next)
            .end_icon(
                format!("{key}-reveal"),
                icon,
                what,
                move |app: &mut Installer, _| {
                    app.identity.shown[i] = !shown;
                },
            )
    };
    let password = secret(0, "password", tr("Password"), &id.password)
        .on_change(|app: &mut Installer, text, _| app.identity.password = text);
    let again = secret(1, "password-again", tr("Confirm password"), &id.again)
        .on_change(|app: &mut Installer, text, _| app.identity.again = text);
    let differ = !id.again.is_empty() && id.password != id.again;
    let differ = differ.then(|| tr("The passwords do not match."));
    let fields = vec![
        Field::new(tr("Username"), username.build(b)).problem(wrong),
        Field::new(tr("Full name"), fullname.build(b)),
        Field::new(tr("Password"), password.build(b)),
        Field::new(tr("Confirm password"), again.build(b)).problem(differ),
    ];
    let account = col()
        .w_full()
        .gap(6.0)
        .child(HeaderLabel::new(tr("Your account")).build(b))
        .child(form(fields, true, b));
    row().w_full().pt(6.0).child(account)
}
