//! The Xfce frontend of bootc-installer, made with rune-xfce.
//!
//! `bootc-installer-xfce [--autoinstall RECIPE] [--backend daemon|legacy] [--page NAME]`. It
//! leaves what every frontend has in common to `bootc-shared` and `bootc-wizard`.

mod app;
mod ask;
mod dialogs;
mod gate;
mod i18n;
mod install;
mod pages;
mod preview;
mod recipe;
mod system;
#[cfg(test)]
mod tests;
mod trawl;

use bootc_shared::fishermand;
use bootc_shared::model::Recipe;
use bootc_shared::validate::Problem;
use bootc_shared::{i18n as messages, offline};
use bootc_wizard::autoinstall;
use rune_xfce::{Application, Event};
use serde_json::Value;

use app::{APP_ID, Installer};
use pages::Page;
use preview::Preview;
use system::System;

const ICON: &str = include_str!(
    "../../frontends/xfce/data/icons/hicolor/scalable/apps/org.tunaos.InstallerXfce.svg"
);

/// The value of an option, also when it is written `--long=value`.
fn option(args: &[String], names: &[&str]) -> Option<Option<String>> {
    args.iter().enumerate().find_map(|(at, arg)| {
        if names.contains(&arg.as_str()) {
            return Some(args.get(at + 1).cloned());
        }
        let (name, value) = arg.split_once('=')?;
        names.contains(&name).then(|| Some(value.to_owned()))
    })
}

fn fail(why: &str) -> ! {
    eprintln!("{why}");
    std::process::exit(2);
}

/// What a finished recipe is refused for. Asks fisherman or the daemon.
fn problems(recipe: &Value, daemon: bool) -> Vec<Problem> {
    if !daemon {
        return autoinstall::problems(recipe);
    }
    // One that can't be asked can't install either, and that says so.
    let whole = serde_json::from_value::<Recipe>(recipe.clone());
    let recipe = whole.map_or_else(|_| recipe.clone(), |whole| whole.for_fisherman());
    ask::ask_daemon(&recipe, false).unwrap_or_default()
}

impl Installer {
    /// Installs a finished recipe without the wizard. One that can't be read leaves the wizard.
    fn autoinstall(&mut self, path: &str, ev: &mut Event<'_>) {
        let recipe = match autoinstall::read(path, offline::in_flatpak()) {
            Ok(recipe) => recipe,
            Err(why) => {
                eprintln!("{why}");
                return;
            }
        };
        self.gate = None;
        self.encryption.kind = recipe["encryption"]["type"]
            .as_str()
            .unwrap_or("none")
            .to_owned();
        if let Some(passphrase) = recipe["encryption"]["passphrase"].as_str() {
            self.encryption.passphrase = passphrase.to_owned();
        }
        self.disk = recipe["disk"].as_str().map(str::to_owned);
        let daemon = self.system.daemon;
        let asked = recipe.clone();
        let job = move || problems(&asked, daemon);
        self.background(ev, job, |app, problems, ev| {
            if problems.is_empty() {
                app.finished = Some(recipe);
                return app.show(Page::Progress, ev);
            }
            let lines: Vec<_> = problems.iter().map(Problem::render).collect();
            install::refuse(app, &lines.join("\n"), ev);
        });
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let Some(backend) = option(&args, &["--backend"]) {
        let backend = backend.unwrap_or_default();
        if !["daemon", "legacy"].contains(&backend.as_str()) {
            fail("--backend is daemon or legacy");
        }
        // SAFETY: nothing else runs yet.
        unsafe { std::env::set_var("TUNA_INSTALLER_BACKEND", backend) };
    }
    let recipe = match option(&args, &["--autoinstall", "-a"]) {
        Some(None) => fail("--autoinstall needs the path of a recipe"),
        recipe => recipe.flatten(),
    };
    let page = option(&args, &["--page"]).flatten();
    let gate_page = page.as_deref().and_then(gate::find);
    let preview = page.as_deref().and_then(Preview::find);
    if let Some(page) = page.filter(|_| gate_page.is_none() && preview.is_none()) {
        fail(&format!("there is no page {page}"));
    }
    i18n::use_language(&messages::message_locale());
    if fishermand::use_daemon() {
        eprintln!("the backend is the daemon");
    }
    let system = System::load();
    let shut = gate::shut(&system.facts.unmet, &gate::overrides());
    let shut = match &preview {
        Some(_) => None,
        None => gate_page.or(shut),
    };
    // The wizard needs no more room than its smallest screen has.
    let (width, height) = match shut {
        Some(_) => (440.0, 200.0),
        None => (800.0, 600.0),
    };
    Application::new(APP_ID, gate::window_title())
        .size(width, height)
        .run(move |handle| {
            rune_xfce::icon::add([(APP_ID, ICON)]);
            let mut app = Installer::new(system, Some(handle.clone()));
            app.gate = shut;
            handle.update(move |app: &mut Installer, ev| {
                if let Some(preview) = preview {
                    app.preview(&preview, ev);
                }
                if let Some(path) = recipe {
                    app.autoinstall(&path, ev);
                }
                app.stamp();
            });
            app
        });
}
