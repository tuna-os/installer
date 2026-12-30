//! The catalogs of `frontends/cosmic`.

use bootc_shared::i18n::{install, language_candidates, load_catalog, message_locale};
pub use bootc_shared::i18n::{tr, tr_with};

/// Where an operator can put a catalog that goes before the ones in here.
const FOLDERS: [&str; 2] = [
    "/run/host/etc/bootc-installer/locale",
    "/etc/bootc-installer/locale",
];

const CATALOGS: [(&str, &str); 1] = [("fr", include_str!("../../frontends/cosmic/i18n/fr.json"))];

/// Shows messages in the person's language from now on, or in English without a catalog.
pub fn init() {
    let locale = message_locale();
    let mut catalog = load_catalog(&FOLDERS, &locale);
    if catalog.is_empty() {
        let names = language_candidates(&locale);
        let own = CATALOGS
            .iter()
            .find(|(lang, _)| names.iter().any(|n| n == lang));
        catalog = own.map_or_else(Default::default, |(_, json)| {
            serde_json::from_str(json).expect("the catalog is an object of strings")
        });
    }
    install(catalog);
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    #[test]
    fn every_message_is_in_the_catalogs_of_the_cosmic_frontend() {
        let template = include_str!("../../frontends/cosmic/i18n/template.json");
        let template: HashMap<String, String> = serde_json::from_str(template).unwrap();
        let _: HashMap<String, String> = serde_json::from_str(super::CATALOGS[0].1).unwrap();
        for (name, message) in crate::copy::ALL {
            assert!(template.contains_key(*message), "{name}: {message}");
        }
    }
}
