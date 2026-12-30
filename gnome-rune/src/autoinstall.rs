//! `--autoinstall RECIPE`: an install without the wizard, from a finished recipe.

use std::path::{Component, Path, PathBuf};

use adw::Event;
use bootc_shared::offline::{self, Use};
use bootc_shared::validate::{self, Problem};
use serde_json::Value;

use crate::app::Installer;
use crate::i18n::{tr, tr_with};
use crate::pages::{Page, done, progress};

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
fn read(path: &str, in_flatpak: bool) -> Result<Value, String> {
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

/// What fisherman finds wrong with the recipe. When it can't be asked the install starts: that
/// goes by the same rules, before it touches the disk.
fn problems(recipe: &Value) -> Vec<Problem> {
    let asked = offline::fisherman(Use::Validate, false).and_then(|mut argv| {
        argv.retain(|arg| arg != "--partial");
        validate::check_with(&argv, recipe)
    });
    asked.unwrap_or_else(|error| {
        eprintln!("the recipe is not checked: {error}");
        Vec::new()
    })
}

/// Starts it, or says on the last page why not. It is also what trying again does.
pub fn start(app: &mut Installer, path: String, ev: &mut Event<'_>) {
    if app.progress.running {
        return;
    }
    let recipe = match read(&path, offline::in_flatpak()) {
        Ok(recipe) => recipe,
        Err(why) => return refuse(app, &why, ev),
    };
    app.go(Page::Progress, ev);
    let demo = app.is_demo();
    let job = move || match demo {
        true => (Vec::new(), recipe),
        false => (problems(&recipe), recipe),
    };
    app.background(ev, job, |app, (problems, recipe), ev| {
        let lines = problems.iter().take(3).map(Problem::render);
        let lines: Vec<String> = lines.filter(|line| !line.is_empty()).collect();
        match (problems.is_empty(), lines.is_empty()) {
            (true, _) => progress::start(app, recipe, ev),
            (false, true) => refuse(app, &tr("The installation settings are not valid."), ev),
            (false, false) => refuse(app, &lines.join(" "), ev),
        }
    });
}

fn refuse(app: &mut Installer, why: &str, ev: &mut Event<'_>) {
    eprintln!("no install: {why}");
    done::refuse(app, why);
    app.go(Page::Done, ev);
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
        let file = std::env::temp_dir().join(format!("gnome-rune-auto-{}", std::process::id()));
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
