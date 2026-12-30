//! The language of the new system, which the installer speaks too from then on.

use std::sync::OnceLock;

use adw::Event;
use serde_json::json;

use super::search::{Rank, compact, has_words, normalize, ranked};
use crate::app::Installer;
use crate::checks::Field;
use crate::{files, i18n};

const DEFAULT: &str = "en_US.UTF-8";

/// Locales with their names, in the order of the list. `tools/languages.py` writes the file.
pub fn all() -> &'static [(String, String)] {
    static ALL: OnceLock<Vec<(String, String)>> = OnceLock::new();
    ALL.get_or_init(|| {
        serde_json::from_str(include_str!("../../data/languages.json")).expect("part of the app")
    })
}

/// The locale of the session, by the rules of gettext.
pub fn session_locale() -> String {
    let set = |name| std::env::var(name).ok().filter(|v| !v.is_empty());
    let locale = ["LC_ALL", "LC_MESSAGES", "LANG"].into_iter().find_map(set);
    locale.unwrap_or_default()
}

/// A locale without its encoding: `ca_ES@valencia` for `ca_ES.UTF-8@valencia`.
fn base(locale: &str) -> String {
    let (head, modifier) = match locale.split_once('@') {
        Some((head, modifier)) => (head, format!("@{modifier}")),
        None => (locale, String::new()),
    };
    format!("{}{modifier}", head.split('.').next().unwrap_or(""))
}

/// The row that is picked at first.
fn default_row(session: &str) -> usize {
    let exact = |wanted: &str| all().iter().position(|(code, _)| code == wanted);
    let close = |wanted: &str| {
        all()
            .iter()
            .position(|(code, _)| base(code) == base(wanted))
    };
    let session = Some(session).filter(|s| !s.is_empty());
    let found = session.and_then(|s| exact(s).or_else(|| close(s)));
    found.or_else(|| exact(DEFAULT)).unwrap_or(0)
}

fn row(i: usize) -> String {
    format!("language-{i}")
}

pub fn build(app: &mut Installer) {
    app.ui.connect(
        "language/entry_search_language",
        "search-changed",
        "language.search",
    );
    let picked = default_row(&session_locale());
    for (i, (code, name)) in all().iter().enumerate() {
        let row = row(i);
        app.ui
            .append("language/all_languages_group", "LanguageRow", &row);
        app.ui.set(&row, "title", name.as_str());
        app.ui
            .set(&format!("{row}/suffix_bin"), "label", code.as_str());
        let button = format!("{row}/select_button");
        if i > 0 {
            app.ui
                .set_object(&button, "group", "language-0/select_button");
        }
        app.ui.set(&button, "active", i == picked);
        app.ui
            .connect(&button, "toggled", &format!("language.pick:{i}"));
    }
    app.choices.locale = Some(all()[picked].0.clone());
}

pub fn signal(app: &mut Installer, what: &str, which: &str, ev: &mut Event<'_>) {
    match what {
        "pick" => {
            let Ok(i) = which.parse::<usize>() else {
                return;
            };
            if app.ui.bool(&format!("{}/select_button", row(i)), "active") {
                pick(app, i, ev);
            }
        }
        "search" => {
            let query = app.ui.string("language/entry_search_language", "text");
            let found = ranked(all().len(), |i| rank(&query, &all()[i].1, &all()[i].0));
            app.ui
                .arrange("language/all_languages_group", found.into_iter().map(row));
        }
        _ => {}
    }
}

pub fn pick(app: &mut Installer, i: usize, ev: &mut Event<'_>) {
    let code = &all()[i].0;
    app.choices.locale = Some(code.clone());
    // Tests share one language.
    if app.is_live() {
        i18n::use_language(code);
    }
    files::fill_page_headers(&mut app.ui);
    app.relabel();
    app.check(Field::Locale, json!({ "locale": code }), ev);
}

/// How well a language matches: by its code, its own name and its English one.
fn rank(query: &str, title: &str, code: &str) -> Option<Rank> {
    let query = query.trim();
    if query.is_empty() {
        return Some((0, 0));
    }
    let like_code = !query.contains(char::is_whitespace)
        && query.contains(['_', '.', '@'])
        && query.contains(char::is_alphanumeric);
    if like_code {
        return rank_code(&query.to_lowercase(), &code.to_lowercase());
    }
    let query = normalize(query);
    if query.is_empty() {
        return Some((0, 0));
    }
    let short = base(code);
    let (all, whole, short_words) = (normalize(title), normalize(code), normalize(&short));
    if !has_words(&format!("{all} {whole}"), &query) {
        return None;
    }
    let (native, english) = title.split_once(" — ").unwrap_or((title, title));
    let language = |name: &str| normalize(name.split('(').next().unwrap_or(""));
    let names = [normalize(native), normalize(english)];
    let (lang, country) = short.split_once('_').unwrap_or((&short, ""));
    let lang = normalize(lang);
    let country = normalize(country.split('@').next().unwrap_or(""));
    let starts = |text: &String| text.starts_with(&query);
    let has_word = |text: &str| text.split(' ').any(|w| w == query);
    Some(
        if [&whole, &short_words, &all, &names[0], &names[1]].contains(&&query) {
            (0, 0)
        } else if query == lang {
            (0, if country == query { 1 } else { 2 })
        } else if query == language(native) || query == language(english) {
            (0, 3)
        } else if query == country {
            (1, 0)
        } else if has_word(&all) || has_word(&short_words) {
            (1, 1)
        } else if names.iter().any(starts) || starts(&all) || starts(&short_words) {
            (2, 0)
        } else if all.split(' ').any(|w| w.starts_with(&query)) {
            (2, 1)
        } else {
            (3, 0)
        },
    )
}

/// A query such as `pt_BR` or `de_DE.utf8` is about the code alone.
fn rank_code(query: &str, code: &str) -> Option<Rank> {
    let short = base(code);
    let letters = compact(query);
    if query == code || query == short || letters == compact(&short) || letters == compact(code) {
        Some((0, 0))
    } else if code.starts_with(query) || short.starts_with(query) {
        Some((0, 1))
    } else if code.contains(query) || short.contains(query) {
        Some((1, 0))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn first(query: &str) -> &'static str {
        let found = ranked(all().len(), |i| rank(query, &all()[i].1, &all()[i].0));
        &all()[found[0]].0
    }

    #[test]
    fn the_best_match_is_first() {
        assert_eq!(first("de"), "de_DE.UTF-8");
        assert_eq!(first("pt_BR"), "pt_BR.UTF-8");
        assert_eq!(first("de_DE.utf8"), "de_DE.UTF-8");
        assert_eq!(first("français (france)"), "fr_FR.UTF-8");
        assert_eq!(first("Francais (France)"), "fr_FR.UTF-8");
        assert_eq!(rank("klingon", &all()[0].1, &all()[0].0), None);
    }

    #[test]
    fn the_session_decides_what_is_picked_at_first() {
        let picked = |session| all()[default_row(session)].0.as_str();
        assert_eq!(picked("de_DE.UTF-8"), "de_DE.UTF-8");
        assert_eq!(picked("de_DE.utf8"), "de_DE.UTF-8");
        assert_eq!(picked("C.UTF-8"), DEFAULT);
        assert_eq!(picked(""), DEFAULT);
    }
}
