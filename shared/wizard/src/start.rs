//! How a frontend starts: `[--autoinstall RECIPE] [--backend daemon|legacy] [--page NAME]`.

use bootc_shared::i18n;

use crate::preview;
use crate::system::System;
use crate::wizard::{Desktop, Remote, Wizard};
use crate::{gate, words};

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

/// What was asked for on the command line.
pub struct Start {
    wizard: Wizard,
    recipe: Option<String>,
    preview: bool,
}

impl Start {
    /// Reads the command line, this computer and its medium. Call it before anything else runs:
    /// it may set a variable.
    pub fn from_args(desktop: Desktop) -> Self {
        let args: Vec<String> = std::env::args().collect();
        if args.iter().any(|arg| arg == "--list-pages") {
            println!("{}", preview::NAMES.join("\n"));
            std::process::exit(0);
        }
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
        words::use_language(&i18n::message_locale());
        if let Some(page) = option(&args, &["--page"]).flatten() {
            let Some(wizard) = preview::open(&page, desktop) else {
                fail(&format!("there is no page {page}; --list-pages has them"));
            };
            return Self {
                wizard,
                recipe: None,
                preview: true,
            };
        }
        let system = System::load();
        let gate = gate::shut(&system.facts.unmet, &gate::overrides());
        let mut wizard = Wizard::new(system, desktop);
        wizard.gate = gate;
        Self {
            wizard,
            recipe,
            preview: false,
        }
    }

    pub fn title(&self) -> String {
        self.wizard.window_title()
    }

    /// The wizard for a window. `remote` has its thread do something; the wizard may use it at
    /// once.
    pub fn open(self, remote: Remote) -> Wizard {
        let mut wizard = self.wizard;
        if self.preview {
            // Nothing to do, but the renderer then does what the page asked for.
            remote(Box::new(|_| {}));
            return wizard;
        }
        wizard.connect(remote.clone());
        let recipe = self.recipe;
        remote(Box::new(move |wizard| {
            if let Some(path) = recipe {
                wizard.autoinstall(&path);
            }
            wizard.stamp();
        }));
        #[cfg(feature = "e2e")]
        crate::drive::start(remote);
        wizard
    }
}
