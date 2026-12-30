//! Embeds the catalogs of `frontends/niri/i18n`, which the QML frontend shows too.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::PathBuf;

fn main() {
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let folder = root.join("../frontends/niri/i18n");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    println!("cargo::rerun-if-changed={}", folder.display());

    let mut catalogs = String::from("pub const CATALOGS: &[(&str, &str)] = &[\n");
    let files = std::fs::read_dir(&folder).unwrap_or_else(|e| panic!("{}: {e}", folder.display()));
    let mut files: Vec<PathBuf> = files.map(|f| f.unwrap().path()).collect();
    files.sort();
    for file in files
        .iter()
        .filter(|f| f.extension().is_some_and(|e| e == "ts"))
    {
        let text = std::fs::read_to_string(file).unwrap();
        // Without a language it is the template.
        let Some((language, messages)) = messages(&text) else {
            continue;
        };
        let json = out.join(format!("{language}.json"));
        std::fs::write(&json, serde_json::to_string(&messages).unwrap()).unwrap();
        writeln!(catalogs, "({language:?}, include_str!({json:?})),").unwrap();
    }
    catalogs.push_str("];\n");
    std::fs::write(out.join("catalogs.rs"), catalogs).unwrap();
}

/// The language of a Qt translation file and its finished messages.
fn messages(ts: &str) -> Option<(String, BTreeMap<String, String>)> {
    let options = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..Default::default()
    };
    let doc = roxmltree::Document::parse_with_options(ts, options).expect("a .ts file is XML");
    let language = doc.root_element().attribute("language")?.to_owned();
    let mut found = BTreeMap::new();
    for message in doc.descendants().filter(|n| n.has_tag_name("message")) {
        let child = |name| message.children().find(|n| n.has_tag_name(name));
        let text = |name| child(name).and_then(|n| n.text()).unwrap_or_default();
        let done = child("translation").is_some_and(|n| n.attribute("type").is_none());
        if done && !text("translation").is_empty() {
            found.insert(text("source").to_owned(), text("translation").to_owned());
        }
    }
    Some((language, found))
}
