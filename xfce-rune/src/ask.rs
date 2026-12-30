//! Asks fisherman whether it would take what is typed or picked.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use bootc_shared::fishermand::{self, Error};
use bootc_shared::validate::{self, Problem};
use rune_xfce::Event;
use serde_json::{Map, Value, json};

use crate::app::Installer;

/// What is checked by itself. A new question makes the answer to the one before it stale.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum About {
    Language,
    Keyboard,
    Timezone,
    Encryption,
    Account,
    Reuse,
}

/// How many questions there were about each.
#[derive(Default)]
pub struct Asked([Arc<AtomicU64>; 6]);

impl Installer {
    /// Checks a part of the recipe once the user stops for a moment. No answer is no problem:
    /// the whole recipe is checked again before anything is written.
    pub fn check(
        &mut self,
        about: About,
        partial: Value,
        ev: &mut Event<'_>,
        then: impl FnOnce(&mut Self, Vec<Problem>) + Send + 'static,
    ) {
        if self.system.demo {
            return;
        }
        let asked = self.asked.0[about as usize].clone();
        let run = asked.fetch_add(1, Ordering::SeqCst) + 1;
        let (daemon, waits) = (self.system.daemon, self.is_running());
        let current = asked.clone();
        let job = move || {
            if waits {
                std::thread::sleep(Duration::from_millis(300));
            }
            let newest = current.load(Ordering::SeqCst) == run;
            newest.then(|| problems(daemon, &partial).unwrap_or_default())
        };
        self.background(ev, job, move |app, found, _| {
            if let Some(found) = found
                && asked.load(Ordering::SeqCst) == run
            {
                then(app, found);
            }
        });
    }
}

fn problems(daemon: bool, partial: &Value) -> Result<Vec<Problem>, String> {
    if !daemon {
        return validate::check(partial);
    }
    ask_daemon(partial, true).map_err(|e| e.to_string())
}

/// What the daemon says about a recipe: what `Validate` takes, and the rest through
/// `ConfigureTarget`, which only stores it.
pub fn ask_daemon(recipe: &Value, partial: bool) -> Result<Vec<Problem>, Error> {
    let mut config = fishermand::daemon_config_from_partial(recipe);
    if recipe.get("encryption").is_none()
        && let Some(config) = config.as_object_mut()
    {
        config.remove("encryption");
    }
    let mut conn = fishermand::connect("io.tunaos.Fisherman")?;
    let reply = fishermand::validate(&mut conn, config, partial)?;
    let mut found = fishermand::daemon_problems(&reply);
    let target = target(recipe);
    if !target.is_empty() {
        let reply = fishermand::configure_target(&mut conn, target.into())?;
        found.extend(fishermand::daemon_problems(&reply));
    }
    Ok(found)
}

/// The choices of a recipe that only `ConfigureTarget` knows.
fn target(recipe: &Value) -> Map<String, Value> {
    let mut target = Map::new();
    let picks = [
        ("locale", &recipe["locale"]),
        ("keymap", &recipe["keyboard"]["layout"]),
        ("timeZone", &recipe["timezone"]),
    ];
    for (name, value) in picks {
        if value.as_str().is_some_and(|v| !v.is_empty()) {
            target.insert(name.into(), value.clone());
        }
    }
    for name in ["privacy", "autologin"] {
        if let Some(value) = recipe.get(name) {
            target.insert(name.into(), json!(value));
        }
    }
    target
}
