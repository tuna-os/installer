//! The name of the computer and who uses it.

use bootc_shared::rules;
use bootc_shared::validate::Problem;
use rune_xfce::rune::{El, col};
use rune_xfce::{Build, CheckButton, Entry, Event, error, frame, grid};
use serde_json::json;

use super::encryption::{field_label, show_words};
use super::page;
use crate::app::Installer;
use crate::ask::About;
use crate::i18n::tr;

#[derive(Default)]
pub struct Account {
    pub hostname: String,
    /// The user typed the name; until then it is the image's.
    named: bool,
    pub username: String,
    pub fullname: String,
    pub password: String,
    pub again: String,
    pub shown: [bool; 2],
    pub autologin: bool,
    /// What is wrong with the hostname and the username.
    problems: [String; 2],
}

impl Account {
    pub fn new(hostname: &str) -> Self {
        Self {
            hostname: hostname.into(),
            ..Self::default()
        }
    }
}

pub fn enter(app: &mut Installer, ev: &mut Event<'_>) {
    if !app.account.named {
        let own = app.leaf().map(|leaf| leaf.default_hostname.clone());
        let own = own.filter(|name| !name.is_empty());
        app.account.hostname = own.unwrap_or_else(|| app.system.brand.default_hostname.clone());
    }
    check(app, ev);
}

fn check(app: &mut Installer, ev: &mut Event<'_>) {
    let mut partial = app.account_recipe();
    if app.system.daemon {
        partial["autologin"] = json!(app.account.autologin);
    }
    app.check(About::Account, partial, ev, |app, problems| {
        app.account.problems = ["hostname", "user.username"].map(|field| {
            let found = problems.iter().find(|p| p.field == field);
            found.map(Problem::render).unwrap_or_default()
        });
    });
}

pub fn is_complete(app: &Installer) -> bool {
    let account = &app.account;
    let [hostname, username] = &account.problems;
    let user = username.is_empty()
        && rules::account_complete(&account.username, &account.password, &account.again);
    hostname.is_empty() && (user || !app.needs_account())
}

type Set = fn(&mut Account, String);

/// A field of this page. Enter goes on from each.
fn entry(key: &str, name: &str, value: &str, set: Set) -> Entry<Installer> {
    Entry::new(key, tr(name), value)
        .on_change(move |app: &mut Installer, text, ev| {
            set(&mut app.account, text);
            check(app, ev);
        })
        .on_enter(Installer::next)
}

fn password(at: usize, account: &Account, b: &mut Build<'_, Installer>) -> El {
    let shown = account.shown[at];
    let field = match at {
        0 => entry("password", "Password", &account.password, |a, text| {
            a.password = text;
        }),
        _ => entry(
            "password-again",
            "Confirm password",
            &account.again,
            |a, text| {
                a.again = text;
            },
        ),
    };
    let toggle = move |app: &mut Installer, _: &mut Event<'_>| app.account.shown[at] ^= true;
    field.password(shown, show_words(shown), toggle).build(b)
}

pub fn view(app: &Installer, b: &mut Build<'_, Installer>) -> El {
    let account = &app.account;
    let [hostname_problem, username_problem] = &account.problems;
    // A field, and below it what is wrong with it.
    let below = |b: &Build<'_, Installer>, field: El, problem: &str| match problem {
        "" => field,
        problem => col()
            .w_full()
            .gap(6.0)
            .child(field)
            .child(error(b, problem)),
    };
    let hostname = entry("hostname", "Hostname", &account.hostname, |a, text| {
        a.hostname = text;
        a.named = true;
    });
    let hostname = hostname.invalid(!hostname_problem.is_empty()).build(b);
    let hostname = below(b, hostname, hostname_problem);
    let name = grid(12.0, 6.0, vec![(field_label(b, tr("Hostname")), hostname)]);
    let mut all = page(b, tr("Name this computer")).child(name);
    if app.needs_account() {
        let username = entry("username", "User name", &account.username, |a, text| {
            a.username = text;
        });
        let username = username.invalid(!username_problem.is_empty()).build(b);
        let username = below(b, username, username_problem);
        let fullname = entry("fullname", "Full name", &account.fullname, |a, text| {
            a.fullname = text;
        });
        let differ = !account.again.is_empty() && account.again != account.password;
        let problem = match differ {
            true => tr("The passwords do not match."),
            false => String::new(),
        };
        let again = password(1, account, b);
        let again = below(b, again, &problem);
        let fields = vec![
            (field_label(b, tr("Username")), username),
            (field_label(b, tr("Full name")), fullname.build(b)),
            (field_label(b, tr("Password")), password(0, account, b)),
            (field_label(b, tr("Confirm password")), again),
        ];
        let fields = col()
            .w_full()
            .px(12.0)
            .py(12.0)
            .child(grid(12.0, 6.0, fields));
        all = all.child(frame(b, tr("Your account"), fields).mt(6.0));
    }
    if app.system.daemon {
        // A recipe has no word for it.
        let sign_in = tr("Sign in automatically");
        let sign_in = CheckButton::new("autologin", sign_in, account.autologin);
        all = all.child(
            sign_in
                .on_toggle(|app: &mut Installer, on, ev| {
                    app.account.autologin = on;
                    check(app, ev);
                })
                .build(b),
        );
    }
    all
}
