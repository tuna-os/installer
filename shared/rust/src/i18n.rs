//! Translation by the English text, for the lines that this crate and the
//! frontends show. A frontend gives its catalog at the start ([`install`]),
//! and again when the user picks a language; with none, a message is its own
//! text.

use std::collections::HashMap;
use std::sync::{PoisonError, RwLock};

static CATALOG: RwLock<Option<HashMap<String, String>>> = RwLock::new(None);

/// The catalog that [`tr`] uses from now on.
pub fn install(catalog: HashMap<String, String>) {
    *CATALOG.write().unwrap_or_else(PoisonError::into_inner) = Some(catalog);
}

/// The locale of the messages: the first of the three variables with a value.
pub fn message_locale() -> String {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|name| std::env::var(name).ok())
        .find(|value| !value.is_empty())
        .unwrap_or_default()
}

/// The language names to try for a locale value: "de_DE.UTF-8" gives
/// "de_DE" and then "de". "C", "POSIX" and an empty value give none.
pub fn language_candidates(locale: &str) -> Vec<String> {
    let base = locale
        .split(['.', '@'])
        .next()
        .unwrap_or("")
        .trim();
    if base.is_empty() || base == "C" || base == "POSIX" {
        return Vec::new();
    }
    let mut out = vec![base.to_string()];
    if let Some((lang, _)) = base.split_once('_') {
        out.push(lang.to_string());
    }
    out
}

/// The catalog for `locale` below the first of `dirs` that has one.
pub fn load_catalog(dirs: &[&str], locale: &str) -> HashMap<String, String> {
    for lang in language_candidates(locale) {
        for dir in dirs {
            let Ok(text) = std::fs::read_to_string(format!("{dir}/{lang}.json")) else {
                continue;
            };
            if let Ok(map) = serde_json::from_str::<HashMap<String, String>>(&text) {
                return map;
            }
        }
    }
    HashMap::new()
}

/// `msgid` in `catalog`, or `msgid` itself. An empty translation is no
/// translation.
pub fn translate(catalog: &HashMap<String, String>, msgid: &str) -> String {
    match catalog.get(msgid) {
        Some(text) if !text.is_empty() => text.clone(),
        _ => msgid.to_string(),
    }
}

/// The text to show for a message id.
pub fn tr(msgid: &str) -> String {
    let catalog = CATALOG.read().unwrap_or_else(PoisonError::into_inner);
    catalog
        .as_ref()
        .map_or_else(|| msgid.to_string(), |catalog| translate(catalog, msgid))
}

/// [`tr`], then each `{name}` replaced by its value.
pub fn tr_with(msgid: &str, values: &[(&str, &str)]) -> String {
    let mut text = tr(msgid);
    for (name, value) in values {
        text = text.replace(&format!("{{{name}}}"), value);
    }
    text
}
