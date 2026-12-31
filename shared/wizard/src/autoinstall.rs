//! `--autoinstall RECIPE`: a finished recipe instead of the wizard.

use std::path::{Component, Path, PathBuf};

use bootc_shared::i18n::{tr, tr_with};
use bootc_shared::offline::{self, Use};
use bootc_shared::validate::{self, Problem};
use serde_json::Value;

/// Where to look for the recipe. In a Flatpak `/etc` is the sandbox's own; a unit that names a
/// file there means the one of the host.
fn places(path: &str, in_flatpak: bool) -> Vec<PathBuf> {
    let own = PathBuf::from(path);
    let mut parts = own.components();
    let up = own.components().any(|c| c == Component::ParentDir);
    let etc = parts.next() == Some(Component::RootDir)
        && parts.next() == Some(Component::Normal("etc".as_ref()));
    match in_flatpak && etc && !up {
        true => vec![
            Path::new("/run/host").join(path.trim_start_matches('/')),
            own,
        ],
        false => vec![own],
    }
}

/// The recipe, or why it can't be used.
pub fn read(path: &str, in_flatpak: bool) -> Result<Value, String> {
    let mut why = None;
    for place in places(path, in_flatpak) {
        let text = match std::fs::read_to_string(&place) {
            Ok(text) => text,
            Err(error) => {
                eprintln!("{}: {error}", place.display());
                why = why.or(Some(error.to_string()));
                continue;
            }
        };
        let recipe: Value = serde_json::from_str(&text).map_err(|error| {
            tr_with(
                "The recipe file {path} is not valid JSON: {error}",
                &[("path", path), ("error", &error.to_string())],
            )
        })?;
        if !recipe.is_object() {
            return Err(tr_with(
                "The recipe file {path} does not hold a JSON object.",
                &[("path", path)],
            ));
        }
        let disk = recipe["disk"].as_str().unwrap_or("");
        return match disk.trim() {
            "" => Err(tr("The recipe names no installation disk.")),
            _ => Ok(recipe),
        };
    }
    Err(tr_with(
        "The recipe file {path} cannot be read: {error}",
        &[("path", path), ("error", &why.unwrap_or_default())],
    ))
}

/// The image reference without its transport.
pub(crate) fn bare(image: &str) -> &str {
    let image = image.trim();
    let image = image.strip_prefix("containers-storage:").unwrap_or(image);
    image.strip_prefix("docker://").unwrap_or(image)
}

/// Whether fishermand can install what the recipe names. It fetches no image: it installs the
/// one that runs, `running`.
pub fn installs(recipe: &Value, running: &str) -> bool {
    let named = bare(recipe["image"].as_str().unwrap_or(""));
    named.is_empty() || named == bare(running)
}

/// What fisherman finds wrong with the recipe. When it can't be asked the install starts: that
/// goes by the same rules, before it touches the disk.
pub fn problems(recipe: &Value) -> Vec<Problem> {
    let asked = offline::fisherman(Use::Validate, false).and_then(|mut argv| {
        argv.retain(|arg| arg != "--partial");
        validate::check_with(&argv, recipe)
    });
    asked.unwrap_or_else(|error| {
        eprintln!("the recipe is not checked: {error}");
        Vec::new()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flatpak_reads_the_etc_of_the_host() {
        let paths = |path, flatpak| {
            let found = places(path, flatpak).into_iter();
            found.map(|p| p.display().to_string()).collect::<Vec<_>>()
        };
        assert_eq!(
            paths("/etc/a.json", true),
            ["/run/host/etc/a.json", "/etc/a.json"]
        );
        assert_eq!(paths("/etc/a.json", false), ["/etc/a.json"]);
        assert_eq!(paths("/etcetera/a.json", true), ["/etcetera/a.json"]);
        assert_eq!(paths("a.json", true), ["a.json"]);
    }

    #[test]
    fn a_recipe_that_is_none_says_why() {
        let file = std::env::temp_dir().join(format!("bootc-wizard-auto-{}", std::process::id()));
        let path = file.to_str().unwrap();
        let why = |text: &str| {
            std::fs::write(&file, text).unwrap();
            read(path, false).err().unwrap_or_default()
        };
        assert!(why("{").contains("is not valid JSON"));
        assert!(why("[]").contains("does not hold a JSON object"));
        assert_eq!(
            why(r#"{"disk": " "}"#),
            "The recipe names no installation disk."
        );
        assert_eq!(why(r#"{"disk": "/dev/sda"}"#), "");
        std::fs::remove_file(&file).unwrap();
        assert!(read(path, false).unwrap_err().contains("cannot be read"));
    }
}
