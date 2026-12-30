//! The language, the keyboard and the time zone: three lists to search.

use bootc_shared::names;
use rune_pantheon::rune::El;
use rune_pantheon::{Build, CheckButton, Entry, Event, Label, ListBox};
use serde_json::{Value, json};

use super::{Page, problem, warning};
use crate::app::Installer;
use crate::checks::Topic;
use crate::i18n::{tr, tr_with};
use crate::system::{self, System};

/// A list to pick a value from.
#[derive(Default)]
pub struct Choice {
    /// Each value with its name. An empty one leaves the image's own.
    values: Vec<(String, String)>,
    picked: usize,
    query: String,
    /// Why the session didn't follow.
    note: Option<String>,
}

impl Choice {
    /// Starts with what the session has, or else with what the image has.
    fn new(mut values: Vec<(String, String)>, current: &str) -> Self {
        if !values.iter().any(|(value, _)| value == current) {
            values.insert(0, (String::new(), tr("Keep the image's setting")));
        }
        let at = values.iter().position(|(value, _)| value == current);
        Self {
            values,
            picked: at.unwrap_or(0),
            ..Self::default()
        }
    }

    pub fn value(&self) -> &str {
        self.values.get(self.picked).map_or("", |(value, _)| value)
    }

    pub fn name(&self) -> &str {
        self.values.get(self.picked).map_or("", |(_, name)| name)
    }

    /// The values that match what is searched for.
    fn found(&self) -> Vec<usize> {
        let query = self.query.trim().to_lowercase();
        let matches = |i: &usize| {
            let (value, name) = &self.values[*i];
            format!("{value} {name}").to_lowercase().contains(&query)
        };
        (0..self.values.len()).filter(matches).collect()
    }
}

pub struct State {
    pub language: Choice,
    pub keyboard: Choice,
    pub timezone: Choice,
    /// What is typed to try the keyboard.
    trial: String,
    /// Whether apps may find out where the computer is. None until the user says so.
    pub location: Option<bool>,
}

impl State {
    pub fn new(system: &System) -> Self {
        let named = |values: &[String], name: fn(&str) -> String| {
            values.iter().map(|v| (v.clone(), name(v))).collect()
        };
        let session = &system.session;
        let languages = named(&system.languages, names::language);
        let zones = named(&system.timezones, names::timezone);
        Self {
            language: Choice::new(languages, &session.locale),
            keyboard: Choice::new(system.keyboards.clone(), &session.keyboard),
            timezone: Choice::new(zones, &session.timezone),
            trial: String::new(),
            location: None,
        }
    }

    pub fn of(&self, page: Page) -> &Choice {
        match page {
            Page::Language => &self.language,
            Page::Keyboard => &self.keyboard,
            _ => &self.timezone,
        }
    }

    fn of_mut(&mut self, page: Page) -> &mut Choice {
        match page {
            Page::Language => &mut self.language,
            Page::Keyboard => &mut self.keyboard,
            _ => &mut self.timezone,
        }
    }

    /// For pictures.
    pub fn deny_clock(&mut self) {
        self.timezone.note = note(Page::Timezone, self.timezone.value());
    }

    /// For pictures.
    pub fn pick_last(&mut self) {
        for choice in [&mut self.language, &mut self.keyboard, &mut self.timezone] {
            choice.picked = choice.values.len().saturating_sub(1);
        }
    }
}

fn topic(page: Page) -> Topic {
    match page {
        Page::Language => Topic::Language,
        Page::Keyboard => Topic::Keyboard,
        _ => Topic::Timezone,
    }
}

fn search_key(page: Page) -> String {
    format!("{}-search", page.name())
}

pub fn enter(app: &mut Installer, page: Page, ev: &mut Event<'_>) {
    ev.focus(&search_key(page));
    let choice = app.region.of(page);
    if let Some(row) = choice.found().iter().position(|i| *i == choice.picked) {
        ListBox::<Installer>::reveal(ev, page.name(), row);
    }
}

/// Takes the value at `index` for the installed system, and for the session if that can be.
pub fn pick(app: &mut Installer, page: Page, index: usize, ev: &mut Event<'_>) {
    let choice = app.region.of_mut(page);
    choice.picked = index;
    choice.note = None;
    let value = choice.values[index].0.clone();
    check(app, page, ev);
    if value.is_empty() || app.is_demo() {
        return;
    }
    let asked = value.clone();
    let job = move || {
        let argv = match page {
            Page::Language => vec![
                "localectl".into(),
                "set-locale".into(),
                format!("LANG={value}"),
            ],
            Page::Keyboard => vec!["setxkbmap".into(), value],
            _ => vec!["timedatectl".into(), "set-timezone".into(), value],
        };
        system::run_on_host(&argv.iter().map(String::as_str).collect::<Vec<_>>())
    };
    app.background(ev, job, move |app, code, _| {
        let choice = app.region.of_mut(page);
        if code != Some(0) && choice.picked == index {
            choice.note = note(page, &asked);
        }
    });
}

/// Says that the session didn't take `value`.
fn note(page: Page, value: &str) -> Option<String> {
    let value = [("value", value)];
    match page {
        Page::Language => Some(tr_with(
            "The live session could not switch to {value}; the installed system still uses it.",
            &value,
        )),
        // Most sessions can't, and nobody would miss it.
        Page::Keyboard => None,
        _ => Some(tr_with(
            "The live session clock could not change; the installed system still uses {value}.",
            &value,
        )),
    }
}

fn check(app: &mut Installer, page: Page, ev: &mut Event<'_>) {
    let value = app.region.of(page).value().to_owned();
    let (partial, mut choices) = match page {
        _ if value.is_empty() => (json!({}), json!({})),
        Page::Language => (json!({"locale": value}), json!({"locale": value})),
        Page::Keyboard => (
            json!({"keyboard": {"layout": value}}),
            json!({"keymap": value}),
        ),
        _ => (json!({"timezone": value}), json!({"timeZone": value})),
    };
    let location = app.region.location.filter(|_| page == Page::Timezone);
    if let Some(on) = location {
        choices["privacy"] = json!({"locationServices": on});
    }
    let nothing = |value: &Value| value.as_object().is_some_and(serde_json::Map::is_empty);
    if nothing(&partial) && nothing(&choices) {
        return app.checks.forget(topic(page));
    }
    app.check(topic(page), partial, choices, ev);
}

pub fn view(app: &Installer, page: Page, content: El, b: &mut Build<'_, Installer>) -> El {
    let choice = app.region.of(page);
    let hint = match page {
        Page::Language => tr("Search languages"),
        Page::Keyboard => tr("Search keyboards"),
        _ => tr("Search time zones"),
    };
    let search = Entry::new(
        format!("{}-search", page.name()),
        hint.clone(),
        &choice.query,
    )
    .placeholder(hint)
    .search()
    .on_change(move |app: &mut Installer, text, _| app.region.of_mut(page).query = text)
    .on_submit(|app: &mut Installer, ev| app.next(ev));
    let found = choice.found();
    let rows: Vec<String> = found.iter().map(|i| choice.values[*i].1.clone()).collect();
    let selected = found.iter().position(|i| *i == choice.picked);
    let list = ListBox::new(page.name(), page.title(), rows)
        .selected(selected)
        .on_select(move |app: &mut Installer, row, ev| pick(app, page, found[row], ev));
    let mut content = content.child(search.build(b)).child(list.build(b));
    if let Some(note) = &choice.note {
        content = content.child(warning(note, b));
    }
    if let Some(wrong) = app.checks.problems(topic(page)).first() {
        content = content.child(problem(wrong.render(), b));
    }
    match page {
        Page::Keyboard => {
            let hint = tr("Type here to test the layout");
            let trial = Entry::new("keyboard-trial", hint.clone(), &app.region.trial)
                .placeholder(hint)
                .on_change(|app: &mut Installer, text, _| app.region.trial = text);
            content.child(trial.build(b))
        }
        Page::Timezone => {
            let hint = tr(
                "Pick the closest city. The installer never detects the location; the choice \
                 stays on this computer.",
            );
            let on = app.region.location == Some(true);
            let allow = tr("Allow apps to determine the location");
            let location =
                CheckButton::new("location", allow, on).on_toggle(|app: &mut Installer, on, ev| {
                    app.region.location = Some(on);
                    check(app, Page::Timezone, ev);
                });
            content
                .child(Label::new(hint).dim().build(b))
                .child(location.build(b))
        }
        _ => content,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list() -> Vec<(String, String)> {
        [("de", "German"), ("fr", "French"), ("us", "English (US)")]
            .map(|(value, name)| (value.into(), name.into()))
            .into()
    }

    #[test]
    fn it_starts_with_what_the_session_has() {
        assert_eq!(Choice::new(list(), "fr").value(), "fr");
        let unknown = Choice::new(list(), "xx");
        assert_eq!(unknown.value(), "");
        assert_eq!(unknown.values.len(), 4);
    }

    #[test]
    fn values_and_names_are_searched() {
        let mut choice = Choice::new(list(), "fr");
        for (query, found) in [(" germ", vec![0]), ("US", vec![2]), ("", vec![0, 1, 2])] {
            choice.query = query.into();
            assert_eq!(choice.found(), found, "{query}");
        }
    }
}
