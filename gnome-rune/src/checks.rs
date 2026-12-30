//! Asks `fisherman validate` about one field while the user types or picks.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use adw::Event;
use bootc_shared::validate::{self, Problem};
use serde_json::Value;

use crate::app::Installer;
use crate::files;
use crate::pages::confirm;

/// A field of the recipe with a check of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Field {
    Locale,
    Keyboard,
    Timezone,
    Hostname,
    ConfirmHostname,
    Username,
}

impl Field {
    /// Its name in fisherman's answer.
    fn name(self) -> &'static str {
        match self {
            Self::Locale => "locale",
            Self::Keyboard => "keyboard",
            Self::Timezone => "timezone",
            Self::Hostname | Self::ConfirmHostname => "hostname",
            Self::Username => "user.username",
        }
    }

    /// The label that shows what is wrong, and the entry it is about.
    fn widgets(self) -> (&'static str, Option<&'static str>) {
        match self {
            Self::Locale => ("language/problem_label", None),
            Self::Keyboard => ("keyboard/problem_label", None),
            Self::Timezone => ("timezone/problem_label", None),
            Self::Hostname => ("hostname_message", Some("disk/hostname_entry")),
            Self::ConfirmHostname => ("confirm_hostname_row", Some("confirm_hostname")),
            Self::Username => ("username_message", Some("user/username_entry")),
        }
    }

    fn owns(self, problem: &Problem) -> bool {
        let rest = problem.field.strip_prefix(self.name());
        rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
    }
}

#[derive(Default)]
pub struct Checks {
    asked: HashMap<Field, Arc<AtomicU64>>,
    problems: HashMap<Field, Problem>,
}

impl Checks {
    /// Whether fisherman found nothing wrong with the field. It is so too while there is no
    /// answer: the full recipe is checked before anything is written.
    pub fn ok(&self, field: Field) -> bool {
        !self.problems.contains_key(&field)
    }
}

impl Installer {
    /// Checks the part of the recipe that `field` is in, once the user stops for a moment.
    pub fn check(&mut self, field: Field, partial: Value, ev: &mut Event<'_>) {
        let asked = self.checks.asked.entry(field).or_default().clone();
        let run = asked.fetch_add(1, Ordering::SeqCst) + 1;
        let live = self.is_live();
        let current = asked.clone();
        let job = move || {
            if live {
                std::thread::sleep(Duration::from_millis(300));
            }
            let newest = current.load(Ordering::SeqCst) == run;
            newest.then(|| validate::check(&partial).unwrap_or_default())
        };
        self.background(ev, job, move |app, problems, ev| {
            let newest = asked.load(Ordering::SeqCst) == run;
            let Some(problems) = problems.filter(|_| newest) else {
                return;
            };
            app.set_problem(field, problems.into_iter().find(|p| field.owns(p)));
            if field == Field::ConfirmHostname {
                confirm::hostname_checked(app, ev);
            }
        });
    }

    fn set_problem(&mut self, field: Field, problem: Option<Problem>) {
        self.checks.problems.remove(&field);
        if let Some(problem) = problem {
            self.checks.problems.insert(field, problem);
        }
        self.show_problem(field);
    }

    pub fn show_problem(&mut self, field: Field) {
        let (label, entry) = field.widgets();
        let problem = self.checks.problems.get(&field).map(Problem::render);
        let message = problem.as_deref().unwrap_or("");
        if field == Field::ConfirmHostname {
            // A row of its list, and not a label under it.
            self.ui.set(label, "title", message);
            self.ui.set(label, "visible", problem.is_some());
        } else {
            files::set_note(&mut self.ui, label, message);
        }
        if let Some(entry) = entry {
            files::set_error(&mut self.ui, entry, problem.is_some());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_field_owns_the_problems_inside_it() {
        let about = |field: &str| Problem {
            field: field.into(),
            code: String::new(),
            message: String::new(),
        };
        assert!(Field::Keyboard.owns(&about("keyboard.variant")));
        assert!(Field::Keyboard.owns(&about("keyboard")));
        assert!(!Field::Keyboard.owns(&about("keyboards")));
        assert!(!Field::Hostname.owns(&about("locale")));
    }
}
