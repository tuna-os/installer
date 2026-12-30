//! The messages of `frontends/kde/i18n`, in the language of the session.

use std::collections::HashMap;

use bootc_shared::i18n;
pub use bootc_shared::i18n::tr;

const CATALOGS: &[(&str, &str)] = &[(
    "fr",
    include_str!("../../frontends/kde/i18n/tuna-installer-kde_fr.ts"),
)];

/// The translated messages of a Qt `.ts` file.
fn messages(ts: &str) -> HashMap<String, String> {
    let options = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..Default::default()
    };
    let Ok(doc) = roxmltree::Document::parse_with_options(ts, options) else {
        return HashMap::new();
    };
    let messages = doc.descendants().filter(|n| n.has_tag_name("message"));
    messages
        .filter_map(|m| {
            let text = |tag: &str| {
                let node = m.children().find(|n| n.has_tag_name(tag))?;
                node.text().filter(|t| !t.is_empty())
            };
            Some((text("source")?.to_owned(), text("translation")?.to_owned()))
        })
        .collect()
}

/// Shows messages in the language of `locale`, or in English without a catalog for it.
pub fn use_language(locale: &str) {
    let names = i18n::language_candidates(locale);
    let found = names
        .iter()
        .find_map(|name| CATALOGS.iter().find(|(lang, _)| lang == name));
    i18n::install(found.map(|(_, ts)| messages(ts)).unwrap_or_default());
}

/// The message `id` with its `%1`, `%2` … filled in.
pub fn trf(id: &str, values: &[&str]) -> String {
    fill(&tr(id), values)
}

fn fill(message: &str, values: &[&str]) -> String {
    let mut parts = message.split('%');
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let digit = part.chars().next().and_then(|c| c.to_digit(10));
        let value = digit.and_then(|n| values.get((n as usize).checked_sub(1)?));
        match value {
            Some(value) => out.extend([value, &part[1..]]),
            None => out.extend(["%", part]),
        }
    }
    out
}

/// `label` with an `&` before the first `letter`, which then presses the button with Alt. A
/// translation without that letter gets its first one.
pub fn key(label: &str, letter: char) -> String {
    let hit = |(_, c): &(usize, char)| c.to_lowercase().eq(letter.to_lowercase());
    let mut chars = label.char_indices();
    let hit = chars.clone().find(hit);
    match hit.or_else(|| chars.find(|(_, c)| c.is_alphabetic())) {
        Some((at, _)) => format!("{}&{}", &label[..at], &label[at..]),
        None => label.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FOLDER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../frontends/kde/i18n");
    const SOURCE: &str = include_str!("../../frontends/kde/i18n/tuna-installer-kde.ts");

    #[test]
    fn values_go_where_they_are_named() {
        assert_eq!(fill("%2 of %1, %3", &["a%2", "b"]), "b of a%2, %3");
        assert_eq!(fill("100%", &["a"]), "100%");
        assert_eq!(key("Close", 'l'), "C&lose");
        assert_eq!(key("Weiter", 'n'), "&Weiter");
    }

    #[test]
    fn every_catalog_of_the_qt_frontend_is_here() {
        for file in std::fs::read_dir(FOLDER).unwrap() {
            let name = file.unwrap().file_name().into_string().unwrap();
            if let Some(lang) = name.strip_prefix("tuna-installer-kde_") {
                let lang = lang.trim_end_matches(".ts");
                assert!(CATALOGS.iter().any(|(l, _)| *l == lang), "{lang}");
            }
        }
        assert!(messages(CATALOGS[0].1).len() > 20);
    }

    /// A message that isn't in the catalogs can't be translated.
    #[test]
    fn every_message_is_one_of_the_qt_frontend() {
        let doc = roxmltree::Document::parse_with_options(
            SOURCE,
            roxmltree::ParsingOptions {
                allow_dtd: true,
                ..Default::default()
            },
        )
        .unwrap();
        let known: Vec<&str> = doc
            .descendants()
            .filter(|n| n.has_tag_name("source"))
            .filter_map(|n| n.text())
            .collect();
        let sources = concat!(env!("CARGO_MANIFEST_DIR"), "/src");
        let mut files = vec![std::path::PathBuf::from(sources)];
        let mut seen = 0;
        while let Some(path) = files.pop() {
            if path.is_dir() {
                files.extend(std::fs::read_dir(path).unwrap().map(|f| f.unwrap().path()));
                continue;
            }
            // Not this file: it names the functions.
            if path.ends_with("i18n.rs") {
                continue;
            }
            let code = std::fs::read_to_string(&path).unwrap();
            for start in ["tr(", "trf("] {
                for (at, _) in code.match_indices(start) {
                    let rest = code[at + start.len()..].trim_start();
                    let Some(rest) = rest.strip_prefix('"') else {
                        continue;
                    };
                    let id = rest.split('"').next().unwrap();
                    // A long one goes on in the next line of the code.
                    let id: String = id.split("\\\n").map(str::trim_start).collect();
                    assert!(known.contains(&id.as_str()), "{}: {id}", path.display());
                    seen += 1;
                }
            }
        }
        assert!(seen > 80, "{seen}");
    }
}
