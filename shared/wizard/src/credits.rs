//! The people a product names, from the credits file of its branding.

use bootc_shared::branding::{Branding, LogoSource, logo_source};
use serde_json::Value;

use crate::screen::Paragraph;

/// The credits of this product; empty when it names no file, or one that can't be used.
pub fn load(brand: &Branding, in_flatpak: bool) -> Vec<Paragraph> {
    // The key is GNOME's by its history; every desktop reads it.
    let spec = brand.extensions["gnome"]["credits"].as_str().unwrap_or("");
    // A path of the host, which a Flatpak sees where it sees the host's logo.
    let LogoSource::File(path) = logo_source(spec, in_flatpak) else {
        return Vec::new();
    };
    std::fs::read_to_string(path).map_or_else(|_| Vec::new(), |text| parse(&text))
}

/// Each section as a heading, with a line for each member that has a handle.
fn parse(json: &str) -> Vec<Paragraph> {
    let file: Value = serde_json::from_str(json).unwrap_or_default();
    let text = |of: &Value, key: &str| of[key].as_str().unwrap_or("").trim().to_owned();
    let mut all = Vec::new();
    for section in file["sections"].as_array().into_iter().flatten() {
        let members = section["members"].as_array().into_iter().flatten();
        let names = members.filter_map(|member| {
            let (name, role) = (text(member, "handle"), text(member, "title"));
            let line = match role.is_empty() {
                true => name.clone(),
                false => format!("{name} · {role}"),
            };
            (!name.is_empty()).then_some(Paragraph::Text(line))
        });
        let names: Vec<_> = names.collect();
        let title = text(section, "title");
        if !names.is_empty() && !title.is_empty() {
            all.push(Paragraph::Heading(title));
        }
        all.extend(names);
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flatpak_reads_the_file_of_the_host() {
        let example = include_str!("../../branding/examples/bluefin/assets/credits.json");
        assert!(parse(example).len() > 10);
        let file = serde_json::json!({ "extensions": { "gnome": { "credits": "credits.json" } } });
        let brand = bootc_shared::branding::from_sources(file.as_object(), None, "");
        assert!(load(&brand, true).is_empty(), "only a path is a file");
    }
}
