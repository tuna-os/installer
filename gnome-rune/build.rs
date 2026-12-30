//! Embeds the icons of `data/icons`, the pictures and the phone's form of the GTK frontend, and
//! the catalogs of `po/`.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::{Path, PathBuf};

fn main() {
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let repo = root.parent().unwrap().to_owned();
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());

    let mut icons = String::from("pub const ICONS: &[(&str, &str)] = &[\n");
    for folder in ["scalable/apps", "symbolic/actions", "symbolic/apps"] {
        for file in files(&repo.join("data/icons/hicolor").join(folder), "svg") {
            writeln!(icons, "({:?}, include_str!({file:?})),", stem(&file)).unwrap();
        }
    }
    for file in files(&repo.join("bootc_installer/assets"), "svg") {
        writeln!(icons, "({:?}, include_str!({file:?})),", stem(&file)).unwrap();
    }
    icons.push_str("];\n");
    std::fs::write(out.join("icons.rs"), icons).unwrap();

    let companion = repo.join("bootc_installer/utils/phone_companion.py");
    println!("cargo::rerun-if-changed={}", companion.display());
    let form = form(&std::fs::read_to_string(companion).unwrap());
    std::fs::write(out.join("companion.html"), form).unwrap();

    let mut catalogs = String::from("pub const CATALOGS: &[(&str, &str)] = &[\n");
    for file in files(&repo.join("po"), "po") {
        let messages = messages(&std::fs::read_to_string(&file).unwrap());
        let json = out.join(format!("{}.json", stem(&file)));
        std::fs::write(&json, serde_json::to_string(&messages).unwrap()).unwrap();
        writeln!(catalogs, "({:?}, include_str!({json:?})),", stem(&file)).unwrap();
    }
    catalogs.push_str("];\n");
    std::fs::write(out.join("catalogs.rs"), catalogs).unwrap();
}

fn files(folder: &Path, extension: &str) -> Vec<PathBuf> {
    println!("cargo::rerun-if-changed={}", folder.display());
    let entries = std::fs::read_dir(folder).unwrap_or_else(|e| panic!("{}: {e}", folder.display()));
    let mut files: Vec<_> = entries
        .map(|f| f.unwrap().path())
        .filter(|f| f.extension().is_some_and(|e| e == extension))
        .collect();
    files.sort();
    files
}

/// The page that the phone gets, which is a text in the GTK frontend's code.
fn form(python: &str) -> String {
    let html = python.split_once("\nCOMPANION_HTML = \"\"\"").unwrap().1;
    let html = html.split_once("\"\"\"").unwrap().0;
    assert!(!html.contains('\\'), "Python would read this as an escape");
    html.into()
}

fn stem(file: &Path) -> &str {
    file.file_stem().unwrap().to_str().unwrap()
}

/// The translated messages of a PO file. One that is fuzzy, obsolete or empty is not used, as
/// `msgfmt` does. No message of the installer has a plural or a context.
fn messages(po: &str) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    for entry in po.split("\n\n") {
        if entry
            .lines()
            .any(|l| l.starts_with("#,") && l.contains("fuzzy"))
        {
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
            if let Some(quoted) = rest
                .trim()
                .strip_prefix('"')
                .and_then(|r| r.strip_suffix('"'))
            {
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
