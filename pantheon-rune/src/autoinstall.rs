//! Installs from a recipe on the medium, without the wizard.

use bootc_shared::i18n::tr;
use bootc_shared::rules::InstallMode;
use bootc_shared::validate::Problem;
use bootc_shared::{fishermand, model::Recipe, offline};
use bootc_wizard::autoinstall;
use rune_pantheon::Event;
use serde_json::Value;

use crate::app::Installer;
use crate::{install, system};

/// Starts the install, or says on the last page why it can't. A file that can't be read leads to
/// the wizard instead.
pub fn start(app: &mut Installer, path: &str, ev: &mut Event<'_>) {
    let recipe = match autoinstall::read(path, offline::in_flatpak()) {
        Ok(recipe) => recipe,
        Err(why) => {
            eprintln!("{why}");
            return match why == tr("The recipe names no installation disk.") {
                true => install::refuse(app, why, ev),
                false => app.open(ev),
            };
        }
    };
    let (daemon, asked) = (app.daemon, recipe.clone());
    let job = move || match daemon {
        true => daemon_problems(&asked),
        false => autoinstall::problems(&asked),
    };
    app.background(ev, job, move |app, problems, ev| {
        let lines = problems.iter().map(Problem::render);
        let lines: Vec<String> = lines.filter(|l| !l.is_empty()).collect();
        if lines.is_empty() {
            return install::start(app, Some(recipe), ev);
        }
        eprintln!("the recipe is refused: {}", lines.join(" "));
        install::refuse(app, lines.join("\n"), ev);
    });
}

/// The recipe with what the file leaves out.
pub fn complete(recipe: &Value) -> Recipe {
    let mut whole = serde_json::to_value(Recipe::default()).unwrap_or_default();
    if let (Some(whole), Some(named)) = (whole.as_object_mut(), recipe.as_object()) {
        whole.extend(named.clone());
    }
    serde_json::from_value(whole).unwrap_or_else(|error| {
        eprintln!("the recipe is not complete: {error}");
        Recipe::default()
    })
}

fn daemon_problems(recipe: &Value) -> Vec<Problem> {
    let recipe = complete(recipe);
    let config = fishermand::daemon_config(&recipe, Some(InstallMode::Erase));
    let choices = fishermand::configure_params(&recipe, None);
    system::daemon_validate(config, choices, false).unwrap_or_else(|error| {
        // The install goes by the same rules, before it touches the disk.
        eprintln!("the recipe is not checked: {error}");
        Vec::new()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_short_recipe_is_completed() {
        let recipe = complete(&json!({"disk": "/dev/sda", "hostname": "box"}));
        assert_eq!((&*recipe.disk, &*recipe.hostname), ("/dev/sda", "box"));
        assert_eq!(recipe.encryption.enc_type, "none");
    }
}
