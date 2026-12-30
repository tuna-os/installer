//! Embeds the phone's form of the GTK frontend.

use std::path::PathBuf;

fn main() {
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let companion = root.join("../../bootc_installer/utils/phone_companion.py");
    println!("cargo::rerun-if-changed={}", companion.display());
    let form = form(&std::fs::read_to_string(companion).unwrap());
    std::fs::write(out.join("companion.html"), form).unwrap();
}

/// The page that the phone gets, which is a text in the GTK frontend's code.
fn form(python: &str) -> String {
    let html = python.split_once("\nCOMPANION_HTML = \"\"\"").unwrap().1;
    let html = html.split_once("\"\"\"").unwrap().0;
    assert!(!html.contains('\\'), "Python would read this as an escape");
    html.into()
}
