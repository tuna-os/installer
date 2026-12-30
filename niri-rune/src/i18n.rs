//! The messages of `frontends/niri/i18n`.

use bootc_shared::i18n;
pub use bootc_shared::i18n::tr;

include!(concat!(env!("OUT_DIR"), "/catalogs.rs"));

/// Shows messages in the language of `locale` from now on, or in English when there is no
/// catalog for it.
pub fn use_language(locale: &str) {
    let found = i18n::language_candidates(locale)
        .into_iter()
        .find_map(|name| CATALOGS.iter().find(|(language, _)| *language == name));
    let catalog = found.map(|(_, json)| serde_json::from_str(json).expect("made by build.rs"));
    i18n::install(catalog.unwrap_or_default());
}

/// The message `id` with `values` in place of its `%1`, `%2` and so on.
pub fn trf(id: &str, values: &[&str]) -> String {
    fill(&tr(id), values)
}

fn fill(message: &str, values: &[&str]) -> String {
    let mut parts = message.split('%');
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let digit = part.chars().next().and_then(|c| c.to_digit(10));
        match digit.and_then(|n| values.get((n as usize).wrapping_sub(1))) {
            Some(value) => out.extend([value, &part[1..]]),
            None => out.extend(["%", part]),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_each_place_once() {
        assert_eq!(fill("Step %1 of %2", &["%2", "9"]), "Step %2 of 9");
        assert_eq!(fill("100% of %1", &["it"]), "100% of it");
    }

    #[test]
    fn the_french_messages_are_here() {
        let (_, french) = CATALOGS.iter().find(|(name, _)| *name == "fr").unwrap();
        let french: std::collections::HashMap<String, String> =
            serde_json::from_str(french).unwrap();
        assert_eq!(french["Network settings"], "Paramètres réseau");
        assert!(french.values().all(|text| !text.is_empty()));
    }

    /// A message the catalogs don't have would never be translated.
    #[test]
    fn every_message_is_in_the_template() {
        let template = include_str!("../../frontends/niri/i18n/tuna-installer-niri.ts");
        let template = template.replace("&apos;", "'").replace("&quot;", "\"");
        let mut seen = 0;
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let files = [root.join("pages"), root].map(|f| std::fs::read_dir(f).unwrap());
        for file in files.into_iter().flatten() {
            let file = file.unwrap().path();
            if file.is_dir() || file.ends_with("i18n.rs") {
                continue;
            }
            let code = std::fs::read_to_string(file).unwrap();
            let code = code.lines().map(str::trim).collect::<String>();
            for call in ["tr(\"", "trf(\""] {
                for id in code.split(call).skip(1) {
                    let id = id.split('"').next().unwrap();
                    let source = format!("<source>{id}</source>");
                    assert!(template.contains(&source), "{id:?}");
                    seen += 1;
                }
            }
        }
        assert!(seen > 100, "{seen}");
    }
}
