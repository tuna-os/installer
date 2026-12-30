//! The language, keyboard and time zone of the installed system, each picked from a list.

use bootc_shared::validate::Problem;
use rune_xfce::rune::El;
use rune_xfce::{Build, CheckButton, Entry, Event, ListBox, dim, error, warning};
use serde_json::{Value, json};

use super::{Page, page};
use crate::app::Installer;
use crate::ask::About;
use crate::i18n::{tr, tr_with};
use crate::system::{self, succeeds};

/// What the three pages hold. Each has a language, a keyboard and a time zone, in this order.
pub struct Regions {
    /// Empty where the image keeps its own.
    pub picked: [String; 3],
    pub query: [String; 3],
    note: [String; 3],
    problem: [String; 3],
    /// What was typed to try the keyboard.
    typed: String,
    /// Whether apps may know where the computer is; none until someone says so.
    pub location: Option<bool>,
}

struct Kind {
    at: usize,
    about: About,
    key: &'static str,
    search: &'static str,
}

fn kind(page: Page) -> Kind {
    let (at, about, key, search) = match page {
        Page::Language => (0, About::Language, "language", "Search languages"),
        Page::Keyboard => (1, About::Keyboard, "keyboard", "Search keyboards"),
        _ => (2, About::Timezone, "timezone", "Search time zones"),
    };
    Kind {
        at,
        about,
        key,
        search,
    }
}

impl Regions {
    /// The session's own choices, where the lists have them.
    pub fn new(system: &system::Regions) -> Self {
        let pick = |at: usize| {
            let current = &system.current[at];
            let listed = system.lists[at].iter().any(|(value, _)| value == current);
            if listed {
                current.clone()
            } else {
                String::new()
            }
        };
        Self {
            picked: [pick(0), pick(1), pick(2)],
            query: Default::default(),
            note: Default::default(),
            problem: Default::default(),
            typed: String::new(),
            location: None,
        }
    }
}

pub fn enter(page: Page, app: &mut Installer, ev: &mut Event<'_>) {
    let Kind { at, key, .. } = kind(page);
    let row = format!("{key}-{}", app.regions.picked[at]);
    ev.tx.scroll_into_view(row);
    ev.tx.focus(format!("{key}-search"), true);
    check(page, app, ev);
}

/// The part of the recipe a page picks.
fn fragment(page: Page, app: &Installer) -> Value {
    let regions = &app.regions;
    let picked = &regions.picked[kind(page).at];
    match page {
        Page::Language => json!({ "locale": picked }),
        Page::Keyboard if picked.is_empty() => json!({}),
        Page::Keyboard => json!({ "keyboard": { "layout": picked } }),
        _ => {
            let mut fragment = json!({ "timezone": picked });
            // Only the daemon has this one.
            if let Some(on) = regions.location.filter(|_| app.system.daemon) {
                fragment["privacy"] = json!({ "locationServices": on });
            }
            fragment
        }
    }
}

fn check(page: Page, app: &mut Installer, ev: &mut Event<'_>) {
    let Kind { at, about, .. } = kind(page);
    let fragment = fragment(page, app);
    app.check(about, fragment, ev, move |app, problems| {
        let first = problems.first().map(Problem::render);
        app.regions.problem[at] = first.unwrap_or_default();
    });
}

/// Picks for the installed system, and for the session too when that is allowed.
pub fn pick(page: Page, value: String, app: &mut Installer, ev: &mut Event<'_>) {
    let at = kind(page).at;
    app.regions.picked[at].clone_from(&value);
    app.regions.note[at].clear();
    check(page, app, ev);
    if value.is_empty() || app.system.demo {
        return;
    }
    let picked = value.clone();
    let job = move || match page {
        Page::Language => succeeds(&["localectl", "set-locale", &format!("LANG={value}")]),
        Page::Keyboard => succeeds(&["setxkbmap", &value]),
        _ => succeeds(&["timedatectl", "set-timezone", &value]),
    };
    app.background(ev, job, move |app, applied, _| {
        if applied || app.regions.picked[at] != picked {
            return;
        }
        let value = [("value", picked.as_str())];
        app.regions.note[at] = match page {
            Page::Language => tr_with(
                "The live session could not switch to {value}; the installed system still uses \
                 it.",
                &value,
            ),
            // The field to try the keyboard says it.
            Page::Keyboard => String::new(),
            _ => tr_with(
                "The live session clock could not change; the installed system still uses \
                 {value}.",
                &value,
            ),
        };
    });
}

pub fn view(shown: Page, app: &Installer, b: &mut Build<'_, Installer>) -> El {
    let Kind {
        at, key, search, ..
    } = kind(shown);
    let regions = &app.regions;
    let system = &app.system.regions;
    let search = Entry::new(format!("{key}-search"), tr(search), &regions.query[at])
        .search()
        .placeholder(tr(search))
        .on_change(move |app: &mut Installer, text, _| app.regions.query[at] = text)
        .on_enter(Installer::next)
        .build(b);
    let current = &system.current[at];
    let listed = system.lists[at].iter().any(|(value, _)| value == current);
    let keep = (!listed).then(|| (String::new(), tr("Keep the image's setting")));
    let query = regions.query[at].trim().to_lowercase();
    let rows = keep.into_iter().chain(system.lists[at].iter().cloned());
    let rows = rows.filter(|(value, words)| {
        let row = format!("{value} {words}");
        query.is_empty() || row.to_lowercase().contains(&query)
    });
    let list = ListBox::new(key, shown.title(), rows)
        .current(&regions.picked[at])
        .on_select(move |app: &mut Installer, value, ev| pick(shown, value, app, ev))
        .build(b);
    let mut all = page(b, shown.title()).min_h(0.0).child(search).child(list);
    if !regions.note[at].is_empty() {
        all = all.child(warning(b, &regions.note[at]));
    }
    if !regions.problem[at].is_empty() {
        all = all.child(error(b, &regions.problem[at]));
    }
    match shown {
        Page::Keyboard => {
            let words = tr("Type here to test the layout");
            let test = Entry::new("keyboard-test", words.clone(), &regions.typed)
                .placeholder(words)
                .on_change(|app: &mut Installer, text, _| app.regions.typed = text)
                .on_enter(Installer::next);
            all.child(test.build(b))
        }
        Page::Timezone => {
            let hint = tr(
                "Pick the closest city. The installer never detects the location; the \
                           choice stays on this computer.",
            );
            let allow = tr("Allow apps to determine the location");
            let allow = CheckButton::new("location", allow, regions.location == Some(true))
                .on_toggle(|app: &mut Installer, on, ev| {
                    app.regions.location = Some(on);
                    check(Page::Timezone, app, ev);
                });
            all.child(dim(b, hint)).child(allow.build(b))
        }
        _ => all,
    }
}
