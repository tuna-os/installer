//! `shared/recipe/fixtures/compliance.json`: the same choices make the same recipe in every
//! frontend.

use bootc_shared::{branding, image_catalog};
use serde_json::{Map, Value};

use super::{read, system};
use crate::installer::{Installer, Region};
use crate::region;

fn str_of<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or_default()
}

/// The object that holds the last key of `path`, and that key.
fn place<'a>(
    recipe: &'a mut Value,
    path: &'a Value,
) -> Option<(&'a mut Map<String, Value>, &'a str)> {
    let (last, before) = path.as_array()?.split_last()?;
    let node = before
        .iter()
        .try_fold(recipe, |node, key| node.get_mut(key.as_str()?))?;
    Some((node.as_object_mut()?, last.as_str()?))
}

/// Leaves out the keys that mean nothing, by the rules of the fixture.
fn normalise(rules: &Value, mut recipe: Value) -> Value {
    for rule in rules["absent_equals"].as_array().unwrap() {
        if let Some((object, key)) = place(&mut recipe, &rule["key"])
            && object.get(key) == Some(&rule["value"])
        {
            object.remove(key);
        }
    }
    for rule in rules["absent_without"].as_array().unwrap() {
        if let Some((object, key)) = place(&mut recipe, &rule["key"])
            && object
                .get(key)
                .is_some_and(|o| o.get(str_of(rule, "needs")).is_none())
        {
            object.remove(key);
        }
    }
    recipe
}

/// The recipe that this wizard sends for the choices.
fn recipe_of(fixture: &Value, choices: &Value) -> Value {
    let mut system = system();
    let path = str_of(fixture, "catalog").trim_start_matches("shared/");
    system.catalog = image_catalog::parse_manifest(&read(path)).unwrap();
    system.brand = branding::from_sources(fixture["branding"].as_object(), None, "");
    let machine = &choices["machine"];
    system.nvidia = machine["has_nvidia"] == true;
    system.machine.facts.is_live = machine["is_live"] == true;
    let offline = machine["offline_images"].as_array().unwrap().iter();
    let offline = offline.map(|v| v.as_str().unwrap().to_owned());
    system.machine.facts.offline_images = offline.collect();

    let mut app = Installer::new(system, None);
    let leaf = app.system.catalog.find(str_of(choices, "image"));
    app.choose_leaf(leaf.expect("the catalog has the image"));
    app.recipe.disk = str_of(choices, "disk").into();
    let filesystem = str_of(choices, "filesystem");
    assert!(app.filesystems.iter().any(|f| f == filesystem));
    app.recipe.choose_filesystem(filesystem);
    app.recipe.hostname = str_of(choices, "hostname").into();
    let encryption = &choices["encryption"];
    app.choose_encryption(str_of(encryption, "type"));
    app.recipe.encryption.passphrase = str_of(encryption, "passphrase").into();
    if app.needs_account() {
        let account = &choices["account"];
        app.account.username = str_of(account, "username").into();
        app.account.fullname = str_of(account, "fullname").into();
        app.account.password = str_of(account, "password").into();
    }
    app.sync_user();
    let locale = str_of(choices, "locale");
    if !locale.is_empty() {
        let (id, _) = region::row_of(locale).expect("a row for the locale");
        app.pick(Region::Language, id);
    }
    if choices["keyboard"].is_object() {
        app.pick(
            Region::Keyboard,
            str_of(&choices["keyboard"], "layout").into(),
        );
    }
    app.pick(Region::Timezone, str_of(choices, "timezone").into());
    app.confirmed_recipe()
}

#[test]
fn the_recipe_is_the_one_of_every_frontend() {
    let fixture: Value = serde_json::from_str(&read("recipe/fixtures/compliance.json")).unwrap();
    let cases = fixture["cases"].as_array().unwrap();
    assert!(cases.len() >= 2);
    for case in cases {
        let ours = recipe_of(&fixture, &case["choices"]);
        let ours = normalise(&fixture["normalise"], ours);
        let want = normalise(&fixture["normalise"], case["recipe"].clone());
        assert_eq!(ours, want, "{}", case["name"]);
    }
}
