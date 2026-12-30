//! Walks the wizard as a user does. Nothing is installed: an app without a window's handle runs
//! no program.

use bootc_shared::image_catalog::{self, Catalog};
use bootc_shared::probe::{self, DiskData, Facts};
use bootc_shared::rules::{InstallMode, Outcome};
use bootc_shared::validate::Problem;
use rune_pantheon::rune::Key;
use rune_pantheon::testing::Tester;
use serde_json::Value;

use crate::app::Installer;
use crate::dialogs::Asking;
use crate::install;
use crate::pages::Page;
use crate::pages::source::{self, Pick};
use crate::system::System;

const FIXTURE: &str = include_str!("../../shared/recipe/fixtures/compliance.json");
const LAPTOP: &str = include_str!("../../shared/probe/fixtures/laptop.json");
const KEY: &str = "mkta-rdcw-nnhu-fnbx-kwnv-oixz-ahhh-uahf";

fn text(value: &Value, key: &str) -> String {
    value[key].as_str().unwrap_or_default().into()
}

/// The laptop of the shared fixture, started from its disk, with the shared catalog.
fn laptop() -> System {
    let catalog = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../shared/catalog/fixtures/catalog.json"
    );
    let mut facts = probe::parse(LAPTOP).unwrap();
    facts.is_live = false;
    facts.live_image.clear();
    facts.offline_images.clear();
    facts.unmet.clear();
    System {
        facts,
        catalog: image_catalog::parse_manifest(&std::fs::read_to_string(catalog).unwrap()).unwrap(),
        languages: vec!["en_US.UTF-8".into(), "de_DE.UTF-8".into()],
        keyboards: vec![
            ("us".into(), "English (US)".into()),
            ("de".into(), "German".into()),
        ],
        timezones: vec!["Etc/UTC".into(), "Europe/Berlin".into()],
        ..System::default()
    }
}

fn app(system: System, daemon: bool) -> Installer {
    let mut app = Installer::new(system, daemon, None);
    app.checks.ask = |_, _, _| Ok(Vec::new());
    if app.source.picked.is_none() {
        app.source.picked = Some(Pick::Leaf(0));
    }
    app
}

fn tester(app: Installer) -> Tester<Installer> {
    let mut t = Tester::new(app, (800.0, 600.0));
    t.act(|app, ev| app.open(ev));
    t.settle();
    t
}

/// Presses Next until `page` shows.
fn walk_to(t: &mut Tester<Installer>, page: Page) {
    for _ in Page::ORDER {
        if t.app().page() == page {
            return;
        }
        let was = t.app().page();
        t.click("next");
        t.settle();
        assert_ne!(t.app().page(), was, "{was:?} doesn't go on");
    }
    panic!("no way to {page:?}");
}

fn fill(t: &mut Tester<Installer>, field: &str, words: &str) {
    t.click(field);
    t.type_text(words);
    t.settle();
}

/// Tells the app what fisherman says.
fn hear(t: &mut Tester<Installer>, lines: &[&str]) {
    t.act(|app, _| lines.iter().for_each(|line| app.install.line(line)));
    t.settle();
}

fn end(t: &mut Tester<Installer>, outcome: Outcome) {
    t.act(|app, ev| install::over(app, outcome, ev));
    t.settle();
}

/// A disk with data on it.
fn used(free_bytes: u64) -> DiskData {
    DiskData {
        has_data: true,
        free_bytes,
        minimal_bytes: 50,
        ..DiskData::default()
    }
}

/// The laptop with one disk, as the daemon tells of it.
fn one_disk(free_bytes: u64) -> System {
    let mut system = laptop();
    system.facts.disks.truncate(1);
    system.facts.disk_data = vec![used(free_bytes)];
    system
}

#[test]
fn the_recipe_is_the_one_every_frontend_writes() {
    let fixture: Value = serde_json::from_str(FIXTURE).unwrap();
    for case in fixture["cases"].as_array().unwrap() {
        let choices = &case["choices"];
        let mut system = laptop();
        system.facts.disks[0].path = text(choices, "disk");
        system.has_nvidia = choices["machine"]["has_nvidia"] == true;
        system.languages = vec![text(choices, "locale")];
        system.keyboards = vec![(text(&choices["keyboard"], "layout"), "Theirs".into())];
        system.timezones = vec![text(choices, "timezone")];
        let mut app = app(system, false);
        let image = app.system.catalog.find(&text(choices, "image")).unwrap();
        app.source.picked = Some(Pick::Leaf(image));
        app.setup.filesystem = Some(text(choices, "filesystem"));
        app.setup.encryption = text(&choices["encryption"], "type");
        app.setup.passphrase = text(&choices["encryption"], "passphrase");
        app.identity.hostname = Some(text(choices, "hostname"));
        let account = &choices["account"];
        app.identity.fill(
            &text(account, "username"),
            &text(account, "fullname"),
            &text(account, "password"),
        );
        app.region.pick_last();
        let mut got = app.recipe();
        // The one thing that comes from this computer's product.
        got.distro_id = text(&fixture["branding"], "id");
        let rules = &fixture["normalise"];
        let got = normalised(rules, got.for_fisherman());
        let want = normalised(rules, case["recipe"].clone());
        assert_eq!(got, want, "{}", case["name"]);
    }
}

/// Takes out what `normalise` of the fixture says means the same as nothing.
fn normalised(rules: &Value, mut recipe: Value) -> Value {
    let place = |rule: &Value| {
        let keys = rule["key"].as_array().unwrap().iter();
        let keys: Vec<_> = keys.map(|k| k.as_str().unwrap().to_owned()).collect();
        let (last, above) = keys.split_last().unwrap();
        let above: String = above.iter().map(|key| format!("/{key}")).collect();
        (above, last.clone())
    };
    for rule in rules["absent_equals"].as_array().unwrap() {
        let (above, key) = place(rule);
        if let Some(Value::Object(object)) = recipe.pointer_mut(&above)
            && object.get(&key) == Some(&rule["value"])
        {
            object.remove(&key);
        }
    }
    for rule in rules["absent_without"].as_array().unwrap() {
        let (above, key) = place(rule);
        let needs = rule["needs"].as_str().unwrap();
        if let Some(Value::Object(object)) = recipe.pointer_mut(&above)
            && object.get(&key).is_some_and(|o| o.get(needs).is_none())
        {
            object.remove(&key);
        }
    }
    recipe
}

#[test]
fn from_the_first_page_to_the_last() {
    let mut system = laptop();
    system.disclaimer = Some("It may break.".into());
    system.eula = Some(Ok("Be nice.".into()));
    let mut t = tester(app(system, false));
    assert!(t.reads("Step 1 of 15"));

    // The search has the focus.
    walk_to(&mut t, Page::Keyboard);
    t.type_text("german");
    t.settle();
    t.click("keyboard-0");
    t.settle();
    walk_to(&mut t, Page::Prerelease);
    assert!(t.reads("It may break."));
    walk_to(&mut t, Page::Eula);
    assert!(t.reads("Be nice."));
    t.click("next");
    assert_eq!(t.app().page(), Page::Eula);
    t.click("accept");
    t.settle();

    walk_to(&mut t, Page::Destination);
    t.click("disk-1");
    walk_to(&mut t, Page::Setup);
    t.act(|app, _| app.setup.encryption = "tpm2-luks-passphrase".into());
    t.settle();
    fill(&mut t, "passphrase", "correct horse");
    t.click("next");
    assert_eq!(t.app().page(), Page::Setup, "it was typed once");
    fill(&mut t, "passphrase-again", "correct horse");

    walk_to(&mut t, Page::Identity);
    fill(&mut t, "username", "jo");
    fill(&mut t, "password", "battery staple");
    fill(&mut t, "password-again", "battery stapel");
    assert!(t.reads("The passwords do not match."));
    t.click("next");
    assert_eq!(t.app().page(), Page::Identity);
    t.act(|app, _| app.identity.again = "battery staple".into());
    t.settle();

    walk_to(&mut t, Page::Confirm);
    let disk = t.app().system.facts.disks[1].path.clone();
    assert!(t.reads(&disk));
    let recipe = t.app().install_recipe();
    assert_eq!(recipe["disk"], disk);
    assert_eq!(recipe["keyboard"]["layout"], "de");
    assert_eq!(recipe["encryption"]["passphrase"], "correct horse");
    assert_eq!(recipe["user"]["username"], "jo");
    // Enter does not start it.
    t.press(Key::Enter);
    assert_eq!(t.app().page(), Page::Confirm);
    t.click("next");
    t.settle();
    assert_eq!(t.app().page(), Page::Progress);
    assert!(t.app().install.is_running() && !t.has("next") && !t.has("back"));

    let key = format!(r#"{{"type":"recovery_key","key":"{KEY}"}}"#);
    hear(&mut t, &["Partitioning disk", &key]);
    assert!(t.reads("Partitioning disk") && !t.reads(KEY));
    end(&mut t, Outcome::Succeeded);
    assert_eq!(t.app().page(), Page::Recovery);
    assert!(t.reads(KEY));
    t.click("next");
    assert_eq!(t.app().page(), Page::Recovery, "nobody saved the key yet");
    t.click("saved");
    t.settle();
    t.click("next");
    t.settle();
    assert_eq!(t.app().page(), Page::Handoff);
    t.click("continue");
    t.settle();
    assert_eq!(t.app().page(), Page::Done);
    assert!(t.has("restart-now") && !t.has("try-again"));
}

#[test]
fn back_leads_through_the_same_pages() {
    let mut t = tester(app(laptop(), false));
    let mut there = Vec::new();
    while t.app().page() != Page::Identity {
        there.push(t.app().page());
        t.click("next");
        t.settle();
    }
    let mut back = Vec::new();
    while t.app().page() != Page::Welcome {
        t.click("back");
        t.settle();
        back.push(t.app().page());
    }
    back.reverse();
    assert_eq!(there, back);
    assert!(!there.contains(&Page::Eula) && !there.contains(&Page::Prerelease));
}

#[test]
fn a_cancelled_install_ends_on_the_last_page() {
    let mut t = tester(app(laptop(), false));
    t.act(|app, ev| install::start(app, None, ev));
    t.settle();
    // The window asks first, and so does the button.
    t.click("window-close");
    assert_eq!(t.app().asking, Some(Asking::Exit));
    t.settle();
    t.click("keep");
    t.settle();
    t.click("cancel");
    assert_eq!(t.app().asking, Some(Asking::Cancel));
    t.settle();
    assert!(t.app().install.is_running());
    t.click("act");
    t.settle();
    let app = t.app();
    assert_eq!(app.page(), Page::Done);
    assert_eq!(app.install.outcome, Some(Outcome::Cancelled));
    assert!(t.has("try-again") && !t.has("restart-now"));
}

#[test]
fn a_failed_install_says_why() {
    let mut t = tester(app(laptop(), false));
    t.act(|app, ev| install::start(app, None, ev));
    hear(
        &mut t,
        &[r#"{"type":"error","message":"no space left on device"}"#],
    );
    end(&mut t, Outcome::Failed);
    assert_eq!(t.app().page(), Page::Done);
    assert!(t.reads("o space left on device"));
    t.click("try-again");
    t.settle();
    assert_ne!(t.app().page(), Page::Done);
}

#[test]
fn a_passphrase_alone_has_no_recovery_page() {
    let mut a = app(laptop(), false);
    a.setup.encryption = "luks-passphrase".into();
    let mut t = tester(a);
    t.act(|app, ev| install::start(app, None, ev));
    end(&mut t, Outcome::Succeeded);
    assert_eq!(t.app().page(), Page::Handoff);
}

#[test]
fn what_fisherman_refuses_holds_next() {
    let mut a = app(laptop(), false);
    a.checks.ask = |_, partial, _| {
        let short = partial["hostname"].as_str().is_some_and(|h| h.len() < 3);
        let problem = Problem {
            field: "hostname".into(),
            code: "none_of_ours".into(),
            message: "That name is too short.".into(),
        };
        Ok(if short { vec![problem] } else { Vec::new() })
    };
    a.identity.fill("jo", "", "secret");
    a.identity.hostname = Some("b".into());
    let mut t = tester(a);
    t.act(|app, ev| app.go(Page::Identity, ev));
    t.settle();
    assert!(t.reads("That name is too short."));
    t.click("next");
    assert_eq!(t.app().page(), Page::Identity);
    fill(&mut t, "hostname", "ox");
    t.click("next");
    assert_eq!(t.app().page(), Page::Confirm);
}

#[test]
fn another_image_brings_its_own_filesystem() {
    let mut a = app(laptop(), false);
    a.setup.filesystem = Some("ext4".into());
    let mut t = tester(a);
    t.act(|app, ev| source::pick(app, Pick::Leaf(0), ev));
    assert_eq!(t.app().filesystem(), "ext4");
    t.act(|app, ev| source::pick(app, Pick::Leaf(1), ev));
    assert_eq!(t.app().setup.filesystem, None);
}

#[test]
fn the_running_system_is_installed_without_an_image() {
    let mut system = laptop();
    system.facts = Facts {
        is_live: true,
        live_image: "registry.example/os/atlas:stable".into(),
        ..system.facts
    };
    let app = app(system, false);
    assert_eq!(app.source.picked, Some(Pick::Live));
    let recipe = app.install_recipe();
    assert_eq!(recipe["image"].as_str().unwrap_or_default(), "");
    assert_eq!(recipe["bootloader"], "grub2");
    assert!(!app.needs_network());
}

#[test]
fn a_catalog_of_the_operators_can_refuse_the_running_system() {
    let mut system = laptop();
    system.catalog = Catalog {
        operator: true,
        ..Catalog::default()
    };
    (system.facts.is_live, system.facts.live_image) = (true, "example.org/other:1".into());
    let mut a = app(system, false);
    a.identity.fill("jo", "", "secret");
    let mut t = tester(a);
    t.act(|app, ev| app.go(Page::Confirm, ev));
    t.settle();
    assert!(t.reads("example.org/other:1"));
    t.click("next");
    assert_eq!(t.app().page(), Page::Confirm);
}

#[test]
fn data_with_room_beside_it_can_stay() {
    let mut a = app(one_disk(100), true);
    a.system.rst = true;
    let pages = a.shown_pages();
    assert!(pages.contains(&Page::Rst) && pages.contains(&Page::Wipe));
    assert_eq!(a.install_mode(), InstallMode::FreeSpace);
    assert!(!a.erase_is_forced());
    let mut t = tester(a);
    t.act(|app, ev| app.go(Page::Wipe, ev));
    t.settle();
    t.click("wipe-erase");
    assert_eq!(t.app().install_mode(), InstallMode::Erase);
}

#[test]
fn data_without_room_goes_after_a_countdown() {
    let mut a = app(one_disk(0), true);
    assert!(!a.shown_pages().contains(&Page::Wipe));
    assert_eq!(a.install_mode(), InstallMode::Erase);
    a.identity.fill("jo", "", "secret");
    let mut t = tester(a);
    t.act(|app, ev| app.go(Page::Confirm, ev));
    t.settle();
    t.click("next");
    t.settle();
    assert!(matches!(t.app().asking, Some(Asking::Erase { left }) if left > 0));
    t.click("act");
    assert_eq!(t.app().page(), Page::Confirm);
    t.act(|app, _| app.asking = Some(Asking::Erase { left: 0 }));
    t.settle();
    t.click("act");
    t.settle();
    assert_eq!(t.app().page(), Page::Progress);
}

#[test]
fn an_empty_disk_is_erased_without_a_question() {
    let mut system = one_disk(100);
    system.facts.disk_data = vec![DiskData::default()];
    let a = app(system, true);
    assert_eq!(a.install_mode(), InstallMode::Erase);
    assert!(!a.erase_is_forced());
}

#[test]
fn only_the_daemon_signs_in_automatically() {
    for daemon in [false, true] {
        let mut t = tester(app(laptop(), daemon));
        t.act(|app, ev| app.go(Page::Identity, ev));
        t.settle();
        assert_eq!(t.has("autologin"), daemon);
    }
}

#[test]
fn an_unattended_install_needs_a_disk() {
    let file = std::env::temp_dir().join(format!("pantheon-rune-{}.json", std::process::id()));
    std::fs::write(&file, r#"{"hostname": "box"}"#).unwrap();
    let run = |path: String| {
        let mut a = app(laptop(), false);
        a.autoinstall = Some(path);
        let mut t = Tester::new(a, (800.0, 600.0));
        t.act(|app, ev| app.start(ev));
        t.settle();
        (t.app().page(), t.app().install.outcome)
    };
    let refused = run(file.display().to_string());
    std::fs::remove_file(&file).unwrap();
    assert_eq!(refused, (Page::Done, Some(Outcome::Failed)));
    // Without a file there is the wizard.
    assert_eq!(run("/nowhere/recipe.json".into()), (Page::Welcome, None));
}

#[test]
fn a_computer_that_lacks_something_shows_that_first() {
    let mut a = app(laptop(), false);
    a.system.facts.unmet = vec!["ram".into()];
    let mut t = tester(a);
    assert!(t.app().gate.is_some() && !t.has("next"));
    t.act(|app, _| app.system.facts.unmet.clear());
    t.act(|app, ev| app.open(ev));
    t.settle();
    assert!(t.has("next"));
}

#[test]
fn every_page_and_dialog_has_a_picture() {
    for name in crate::preview::names().split(", ") {
        let mut t = Tester::new(app(laptop(), false), (760.0, 560.0));
        t.act(|app, ev| crate::preview::show(app, name, ev));
        t.settle();
        assert!(!t.app().is_live());
    }
}
