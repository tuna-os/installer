//! `--autoinstall RECIPE`: an install without the wizard, from a finished recipe.

use adw::Event;
use bootc_shared::offline;
use bootc_shared::validate::Problem;
use bootc_wizard::autoinstall::{problems, read};

use crate::app::Installer;
use crate::i18n::tr;
use crate::pages::{Page, done, progress};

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
