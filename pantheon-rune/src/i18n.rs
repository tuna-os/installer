//! The messages of `frontends/pantheon/po/`, which the GTK frontend shows too.

use bootc_shared::i18n;
pub use bootc_shared::i18n::{tr, tr_with};

include!(concat!(env!("OUT_DIR"), "/catalogs.rs"));

/// Shows messages in the language of `locale` from now on, or in English when there is no
/// catalog for it.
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

    /// A message that isn't in the template can't be translated.
    #[test]
    fn every_message_is_in_the_template_of_the_gtk_frontend() {
        let template = include_str!("../../frontends/pantheon/po/tuna-installer-pantheon.pot");
        let joined = template.replace("\"\n\"", "");
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let files = [src.join("pages"), src].map(|d| std::fs::read_dir(d).unwrap());
        let mut found = 0;
        for file in files.into_iter().flatten().map(|f| f.unwrap().path()) {
            if file.extension().is_none_or(|e| e != "rs") || file.ends_with("i18n.rs") {
                continue;
            }
            let source = std::fs::read_to_string(&file).unwrap();
            for call in ["tr(", "tr_with("] {
                for (at, _) in source.match_indices(call) {
                    let before = source[..at].chars().next_back();
                    let rest = source[at + call.len()..].trim_start();
                    if before.is_some_and(|c| c.is_alphanumeric() || c == '_')
                        || !rest.starts_with('"')
                    {
                        continue;
                    }
                    let message = rust_string(rest);
                    let quoted = message.replace('"', "\\\"").replace('\n', "\\n");
                    assert!(
                        joined.contains(&format!("msgid \"{quoted}\"\n")),
                        "{}: {message:?}",
                        file.display()
                    );
                    found += 1;
                }
            }
        }
        assert!(found > 90, "only {found} messages found");
    }

    /// The value of the string literal that `source` starts with.
    fn rust_string(source: &str) -> String {
        let mut out = String::new();
        let mut chars = source[1..].chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '"' => break,
                '\\' => match chars.next() {
                    Some('n') => out.push('\n'),
                    Some('\n') => while chars.next_if(|c| c.is_whitespace()).is_some() {},
                    Some(other) => out.push(other),
                    None => break,
                },
                c => out.push(c),
            }
        }
        out
    }
}
