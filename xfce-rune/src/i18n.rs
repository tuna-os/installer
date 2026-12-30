//! The messages of `frontends/xfce/po`, which the GTK frontend shows too.

use bootc_shared::i18n;
pub use bootc_shared::i18n::{tr, tr_with};

include!(concat!(env!("OUT_DIR"), "/catalogs.rs"));

/// Shows messages in the language of `locale`, or in English when there is no catalog for it.
pub fn use_language(locale: &str) {
    let found = i18n::language_candidates(locale)
        .into_iter()
        .find_map(|name| CATALOGS.iter().find(|(lang, _)| *lang == name));
    let catalog = found.map(|(_, json)| serde_json::from_str(json).expect("built from po/"));
    i18n::install(catalog.unwrap_or_default());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogs_hold_the_messages() {
        let (_, french) = CATALOGS.iter().find(|(lang, _)| *lang == "fr").unwrap();
        let french: std::collections::HashMap<String, String> =
            serde_json::from_str(french).unwrap();
        assert_eq!(french["Back"], "Retour");
        assert!(!french.contains_key(""));
    }

    /// Each message in the code is one of the GTK frontend's, so that its translations fit.
    #[test]
    fn no_message_is_new() {
        let template = include_str!("../../frontends/xfce/po/tuna-installer-xfce.pot");
        let known: String = template.replace("\"\n\"", "");
        let (mut new, mut found) = (Vec::new(), 0);
        for folder in ["src", "src/pages"] {
            let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(folder);
            for file in std::fs::read_dir(folder).unwrap() {
                let path = file.unwrap().path();
                let code = std::fs::read_to_string(&path).unwrap_or_default();
                // A string goes on in the next line after a backslash.
                let code: Vec<_> = code.split("\\\n").collect();
                let code = code.join("\u{1}");
                for start in ["tr(\"", "tr_with(\n", "tr_with(\""] {
                    for call in code.split(start).skip(1) {
                        let call = call.trim_start().trim_start_matches('"');
                        let id = call.split("\",").next().unwrap();
                        let id = id.split("\")").next().unwrap();
                        let mut parts = id.split('\u{1}');
                        let first = parts.next().unwrap().to_owned();
                        let id = parts.fold(first, |all, part| all + part.trim_start());
                        found += 1;
                        if !known.contains(&format!("msgid \"{id}\"")) {
                            new.push(id);
                        }
                    }
                }
            }
        }
        assert!(found > 100, "{found}");
        assert_eq!(new, Vec::<String>::new());
    }
}
