//! Asks fisherman about part of the recipe while the user types or picks.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use bootc_shared::fishermand;
use bootc_shared::validate::{self, Problem};
use rune_pantheon::Event;
use serde_json::Value;

use crate::app::Installer;
use crate::system;

/// What is asked about at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Topic {
    Language,
    Keyboard,
    Timezone,
    Setup,
    Account,
    /// Installing from this computer's own storage.
    Reuse,
}

/// Part of a recipe, and part of the choices that only the daemon takes.
pub type Ask = fn(bool, &Value, Value) -> Result<Vec<Problem>, String>;

pub struct Checks {
    asked: HashMap<Topic, Arc<AtomicU64>>,
    problems: HashMap<Topic, Vec<Problem>>,
    /// Tests put their own answers here.
    pub ask: Ask,
}

impl Default for Checks {
    fn default() -> Self {
        Self {
            asked: HashMap::new(),
            problems: HashMap::new(),
            ask,
        }
    }
}

fn ask(daemon: bool, partial: &Value, choices: Value) -> Result<Vec<Problem>, String> {
    match daemon {
        true => {
            let config = fishermand::daemon_config_from_partial(partial);
            system::daemon_validate(config, choices, true)
        }
        false => validate::check(partial),
    }
}

impl Checks {
    /// What is wrong with a field, or with one inside it. Nothing is while there is no answer:
    /// the whole recipe is checked before anything is written.
    pub fn problem(&self, topic: Topic, fields: &[&str]) -> Option<String> {
        let within = |problem: &&Problem| {
            fields.iter().any(|field| {
                let rest = problem.field.strip_prefix(field);
                rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
            })
        };
        let problem = self.problems.get(&topic)?.iter().find(within)?;
        Some(problem.render())
    }

    /// Everything that is wrong.
    pub fn problems(&self, topic: Topic) -> &[Problem] {
        self.problems.get(&topic).map_or(&[], Vec::as_slice)
    }

    pub fn forget(&mut self, topic: Topic) {
        self.problems.remove(&topic);
        if let Some(asked) = self.asked.get(&topic) {
            asked.fetch_add(1, Ordering::SeqCst);
        }
    }
}

impl Installer {
    /// Checks part of the recipe, once the user stops for a moment. `choices` is what of it the
    /// daemon takes with its choices for the installed system.
    pub fn check(&mut self, topic: Topic, partial: Value, choices: Value, ev: &mut Event<'_>) {
        let asked = self.checks.asked.entry(topic).or_default().clone();
        let turn = asked.fetch_add(1, Ordering::SeqCst) + 1;
        let (live, daemon, ask) = (self.is_live(), self.daemon, self.checks.ask);
        let current = asked.clone();
        let job = move || {
            if live {
                std::thread::sleep(Duration::from_millis(300));
            }
            let newest = current.load(Ordering::SeqCst) == turn;
            newest.then(|| ask(daemon, &partial, choices))
        };
        self.background(ev, job, move |app, answer, _| {
            let newest = asked.load(Ordering::SeqCst) == turn;
            if let Some(answer) = answer.filter(|_| newest) {
                let problems = answer.unwrap_or_else(|error| {
                    eprintln!("{topic:?} is not checked: {error}");
                    Vec::new()
                });
                app.checks.problems.insert(topic, problems);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_field_has_the_problems_inside_it() {
        let mut checks = Checks::default();
        let about = |field: &str| Problem {
            field: field.into(),
            code: String::new(),
            message: format!("{field} is wrong"),
        };
        let problems = vec![about("keyboards"), about("keyboard.variant")];
        checks.problems.insert(Topic::Keyboard, problems);
        let problem = |field| checks.problem(Topic::Keyboard, &[field]);
        assert_eq!(problem("keyboard").unwrap(), "keyboard.variant is wrong");
        assert_eq!(problem("locale"), None);
    }
}
