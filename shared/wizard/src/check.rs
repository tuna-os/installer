//! Asks the backend whether it would take what is typed or picked. The rules are its own.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use bootc_shared::fishermand;
use bootc_shared::validate::{self, Problem};
use serde_json::{Map, Value, json};

use crate::legacy;
use crate::region::Region;
use crate::wizard::Wizard;
use crate::words;

/// How long the user stops typing before it is asked.
const PAUSE: Duration = Duration::from_millis(300);

/// How many questions there were about each region, the encryption and the account. A new one
/// makes the answer to the one before it stale.
#[derive(Default)]
pub struct Asked([Arc<AtomicU64>; 5]);

const ENCRYPTION: usize = 3;
const ACCOUNT: usize = 4;

/// What a part of the recipe is about, and the field that shows what is wrong with it.
fn field_of(problem: &Problem) -> &'static str {
    match problem.field.split('.').next().unwrap_or("") {
        "user" => "username",
        "hostname" => "hostname",
        "locale" => "language",
        "keyboard" | "keymap" => "keyboard",
        "timezone" | "timeZone" => "timezone",
        _ => "passphrase",
    }
}

impl Wizard {
    /// Checks a part of the recipe once the user stops for a moment, and shows what is wrong
    /// at `fields`. No answer is no problem: the whole is checked before anything is written.
    fn check(&mut self, about: usize, fields: &'static [&'static str], partial: Value) {
        for field in fields {
            self.problems.remove(field);
        }
        if self.system.demo {
            return;
        }
        let asked = self.asked.0[about].clone();
        let question = asked.fetch_add(1, Ordering::SeqCst) + 1;
        let (daemon, waits) = (self.system.daemon, self.is_real());
        let newest = asked.clone();
        let job = move || {
            if waits {
                std::thread::sleep(PAUSE);
            }
            let current = newest.load(Ordering::SeqCst) == question;
            let asked = current.then(|| match daemon {
                true => ask_daemon(&partial, true).map_err(|e| e.to_string()),
                false => legacy::check(&partial),
            });
            asked.and_then(|answer| {
                let answer = answer.inspect_err(|error| eprintln!("this is not checked: {error}"));
                answer.ok()
            })
        };
        self.background(job, move |wizard, found| {
            if asked.load(Ordering::SeqCst) != question {
                return;
            }
            for problem in found.unwrap_or_default() {
                let field = field_of(&problem);
                if fields.contains(&field) {
                    let shown = wizard.problems.entry(field);
                    shown.or_insert_with(|| words::problem(&wizard.system.brand, &problem));
                }
            }
        });
    }

    pub(crate) fn check_region(&mut self, region: Region) {
        let picked = self.picked[region as usize].clone();
        let config = self.config();
        let mut partial = json!({});
        let fields: &[&str] = match region {
            Region::Language => &["language"],
            Region::Keyboard => &["keyboard"],
            Region::Timezone => &["timezone"],
        };
        if !picked.is_empty() {
            match region {
                Region::Language => partial["locale"] = json!(picked),
                Region::Keyboard => partial["keyboard"] = json!(config.keyboard),
                Region::Timezone => partial["timezone"] = json!(picked),
            }
        }
        if partial == json!({}) {
            return;
        }
        self.check(region as usize, fields, partial);
    }

    pub(crate) fn check_encryption(&mut self) {
        let mut encryption = json!({ "type": self.encryption });
        let mut fine = true;
        if validate::needs_passphrase(&self.encryption) {
            encryption["passphrase"] = json!(self.field("passphrase"));
            // The page says itself that one is missing.
            fine = !self.field("passphrase").is_empty();
        }
        let filesystem = self.system.filesystem(&self.choices());
        let mut partial = json!({ "encryption": encryption });
        if !self.system.daemon {
            partial["filesystem"] = json!(filesystem.unwrap_or_default());
        }
        self.problems.remove("passphrase");
        if fine {
            self.check(ENCRYPTION, &["passphrase"], partial);
        }
    }

    pub(crate) fn check_account(&mut self) {
        let mut partial = json!({ "hostname": self.field("hostname").trim() });
        let username = self.field("username").trim();
        if self.needs_account() && !username.is_empty() {
            partial["user"] = json!({ "username": username });
        }
        self.check(ACCOUNT, &["username", "hostname"], partial);
    }
}

/// What the daemon says about a recipe: what `Validate` takes, and the rest through
/// `ConfigureTarget`, which only stores it.
pub fn ask_daemon(recipe: &Value, partial: bool) -> Result<Vec<Problem>, fishermand::Error> {
    let mut config = fishermand::daemon_config_from_partial(recipe);
    if let Some(config) = config.as_object_mut()
        && recipe.get("encryption").is_none()
    {
        config.remove("encryption");
    }
    if let Some(mode) = recipe.get("installMode") {
        config["installMode"] = mode.clone();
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
    let text = |value: &Value| value.as_str().unwrap_or("").to_owned();
    let keymap = match &recipe["keyboard"] {
        Value::Object(keys) => {
            let [layout, variant] =
                ["layout", "variant"].map(|key| text(keys.get(key).unwrap_or(&Value::Null)));
            format!("{layout}-{variant}")
                .trim_end_matches('-')
                .to_owned()
        }
        _ => String::new(),
    };
    let picks = [
        ("locale", text(&recipe["locale"])),
        ("keymap", keymap),
        ("timeZone", text(&recipe["timezone"])),
    ];
    let picks = picks.into_iter().filter(|(_, value)| !value.is_empty());
    picks
        .map(|(name, value)| (name.into(), value.into()))
        .collect()
}
