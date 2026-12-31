//! Makes the catalogs of `words.rs` from the translations of every frontend and of `po/`, and
//! embeds the phone's form of the GTK frontend.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::path::{Path, PathBuf};

/// Where translations are, the first with a message wins.
const FOLDERS: [&str; 4] = [
    "shared/wizard/po",
    "frontends/xfce/po",
    "frontends/pantheon/po",
    "po",
];

fn main() {
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let repo = root.parent().unwrap().parent().unwrap().to_owned();
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());

    let companion = repo.join("bootc_installer/utils/phone_companion.py");
    println!("cargo::rerun-if-changed={}", companion.display());
    let form = form(&std::fs::read_to_string(companion).unwrap());
    std::fs::write(out.join("companion.html"), form).unwrap();

    // Only what the wizard shows, in any file: some modules have messages of their own, and
    // some come from `bootc-shared` and from the lines of the branding contract.
    let contract = repo.join("shared/branding/copy-defaults.json");
    println!("cargo::rerun-if-changed={}", contract.display());
    let mut sources = std::fs::read_to_string(contract).unwrap();
    let shared = files(&repo.join("shared/rust/src"), "rs");
    for file in files(&root.join("src"), "rs").into_iter().chain(shared) {
        let source = std::fs::read_to_string(file).unwrap();
        // A literal that goes on in the next line is one message.
        let mut parts = source.split("\\\n");
        sources += parts.next().unwrap_or_default();
        for part in parts {
            sources += part.trim_start();
        }
    }
    // `Full Name` of one frontend is our `Full name`.
    let words = std::fs::read_to_string(root.join("src/words.rs")).unwrap();
    let words = words
        .split('"')
        .map(|word| (word.to_lowercase(), word.to_owned()));
    let words: BTreeMap<String, String> = words.collect();
    let mut found: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    for folder in FOLDERS {
        for file in files(&repo.join(folder), "po") {
            let language = file.file_stem().unwrap().to_str().unwrap().to_owned();
            let catalog = found.entry(language).or_default();
            let po = std::fs::read_to_string(&file).unwrap();
            // The GTK frontends mark the letter to press with Alt.
            let all: Vec<_> = messages(&po)
                .into_iter()
                .map(|(id, text)| match id.contains('_') {
                    true => (unmarked(&id), unmarked(&text)),
                    false => (id, text),
                })
                .collect();
            // A message that is said as it is written here goes before one that differs in case.
            for (id, text) in &all {
                if sources.contains(&format!("\"{}\"", id.replace('"', "\\\""))) {
                    catalog.entry(id.clone()).or_insert_with(|| text.clone());
                }
            }
            for (id, text) in all {
                if let Some(own) = words.get(&id.to_lowercase()) {
                    catalog.entry(own.clone()).or_insert(text);
                }
            }
        }
    }
    let mut catalogs = String::from("const CATALOGS: &[(&str, &str)] = &[\n");
    for (language, catalog) in &found {
        let json = out.join(format!("{language}.json"));
        std::fs::write(&json, serde_json::to_string(catalog).unwrap()).unwrap();
        writeln!(catalogs, "({language:?}, include_str!({json:?})),").unwrap();
    }
    catalogs.push_str("];\n");
    std::fs::write(out.join("catalogs.rs"), catalogs).unwrap();
}

/// A message without the mark, which some languages have behind the word: `Zurück(_Z)`.
fn unmarked(text: &str) -> String {
    match (text.rfind("(_"), text.ends_with(')')) {
        (Some(at), true) => text[..at].trim_end().to_owned(),
        _ => text.replacen('_', "", 1),
    }
}

fn files(folder: &Path, extension: &str) -> BTreeSet<PathBuf> {
    println!("cargo::rerun-if-changed={}", folder.display());
    let entries = std::fs::read_dir(folder).unwrap_or_else(|e| panic!("{}: {e}", folder.display()));
    let files = entries.map(|f| f.unwrap().path());
    files
        .filter(|f| f.extension().is_some_and(|e| e == extension))
        .collect()
}

/// The translated messages of a PO file. One that is fuzzy, obsolete or empty is not used, as
/// `msgfmt` does. No message of the installer has a plural or a context.
fn messages(po: &str) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    for entry in po.split("\n\n") {
        let mut lines = entry.lines();
        if lines.any(|l| l.starts_with("#,") && l.contains("fuzzy")) {
            continue;
        }
        let (mut id, mut text, mut in_text) = (String::new(), String::new(), false);
        for line in entry.lines() {
            let (rest, starts_text) = if let Some(rest) = line.strip_prefix("msgid ") {
                (rest, Some(false))
            } else if let Some(rest) = line.strip_prefix("msgstr ") {
                (rest, Some(true))
            } else {
                (line, None)
            };
            in_text = starts_text.unwrap_or(in_text);
            let rest = rest.trim().strip_prefix('"');
            if let Some(quoted) = rest.and_then(|r| r.strip_suffix('"')) {
                if in_text { &mut text } else { &mut id }.push_str(&unescape(quoted));
            }
        }
        if !id.is_empty() && !text.is_empty() {
            found.insert(id, text);
        }
    }
    found
}

fn unescape(quoted: &str) -> String {
    let mut out = String::new();
    let mut chars = quoted.chars();
    while let Some(c) = chars.next() {
        out.push(match c {
            '\\' => match chars.next() {
                Some('n') => '\n',
                Some('t') => '\t',
                Some(other) => other,
                None => break,
            },
            c => c,
        });
    }
    out
}

/// The page that the phone gets, which is a text in the GTK frontend's code.
fn form(python: &str) -> String {
    let html = python.split_once("\nCOMPANION_HTML = \"\"\"").unwrap().1;
    let html = html.split_once("\"\"\"").unwrap().0;
    assert!(!html.contains('\\'), "Python would read this as an escape");
    html.into()
}
