//! The messages of `po/`, which the GTK frontend shows too, in the language picked on the
//! language page.

use bootc_shared::i18n;
pub use bootc_shared::i18n::{tr, tr_with};

include!(concat!(env!("OUT_DIR"), "/catalogs.rs"));

/// The catalogs to try for a locale. Chinese is written in two scripts, and which one goes by
/// the country.
fn candidates(locale: &str) -> Vec<String> {
    let mut names = i18n::language_candidates(locale);
    let script = match names.first().map(String::as_str) {
        Some("zh_CN" | "zh_SG") => "zh_Hans",
        Some("zh_TW" | "zh_HK" | "zh_MO") => "zh_Hant",
        _ => return names,
    };
    names.insert(1, script.into());
    names
}

/// Shows messages in the language of `locale` from now on, or in English when there is no
/// catalog for it.
pub fn use_language(locale: &str) {
    let found = candidates(locale)
        .into_iter()
        .find_map(|name| CATALOGS.iter().find(|(lang, _)| *lang == name));
    let catalog = found.map(|(_, json)| serde_json::from_str(json).expect("built from po/"));
    i18n::install(catalog.unwrap_or_default());
}

/// Fills the `%s` and `%d` of a message, in order.
pub fn fill(message: &str, values: &[&str]) -> String {
    let mut out = String::new();
    let mut values = values.iter();
    let mut rest = message;
    while let Some(at) = rest.find('%') {
        out.push_str(&rest[..at]);
        let kind = rest[at + 1..].chars().next();
        match kind {
            Some('s' | 'd') => out.push_str(values.next().unwrap_or(&"")),
            Some('%') => out.push('%'),
            _ => {
                out.push('%');
                rest = &rest[at + 1..];
                continue;
            }
        }
        rest = &rest[at + 2..];
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_of_the_gtk_frontend_is_here() {
        let linguas = include_str!("../../po/LINGUAS");
        for lang in linguas
            .lines()
            .filter(|l| !l.starts_with('#'))
            .flat_map(str::split_whitespace)
        {
            assert!(CATALOGS.iter().any(|(name, _)| *name == lang), "{lang}");
        }
    }

    #[test]
    fn catalogs_hold_the_messages() {
        let (_, german) = CATALOGS.iter().find(|(lang, _)| *lang == "de").unwrap();
        let german: std::collections::HashMap<String, String> =
            serde_json::from_str(german).unwrap();
        assert_eq!(german["Cancel"], "Abbrechen");
        assert!(!german.contains_key(""));
    }

    #[test]
    fn chinese_goes_by_script() {
        assert_eq!(candidates("zh_TW.UTF-8"), ["zh_TW", "zh_Hant", "zh"]);
        assert_eq!(candidates("de_DE.UTF-8"), ["de_DE", "de"]);
        assert!(candidates("C.UTF-8").is_empty());
    }

    #[test]
    fn placeholders_are_filled_in_order() {
        assert_eq!(
            fill("(at %s, %s)", &["Berlin", "Germany"]),
            "(at Berlin, Germany)"
        );
        assert_eq!(fill("%d%% of %x", &["5"]), "5% of %x");
    }
}
