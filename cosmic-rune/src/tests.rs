use std::time::Duration;

use bootc_shared::validate::{self, Problem};
use bootc_shared::{branding, image_catalog, model, probe};
use bootc_wizard::run::{self, Batch};
use rune_libcosmic::rune_desktop::testing::Tester;
use serde_json::{Value, json};

use crate::app::{Installer, Question};
use crate::page::Page;
use crate::preview;

const LAPTOP: &str = include_str!("../../shared/probe/fixtures/laptop.json");
const CATALOG: &str = include_str!("../../shared/walkthrough/capture-catalog.json");
const TRANSCRIPT: &str = include_str!("../../shared/progress/dry-run-transcript.ndjson");
const SECRET: &str = "a passphrase of mine";

/// A wizard on the laptop of the fixture, which doesn't run from a live medium.
fn laptop() -> Installer {
    let mut app = Installer::new();
    app.use_catalog(image_catalog::parse_manifest(CATALOG).unwrap());
    let mut facts = probe::parse(LAPTOP).unwrap();
    facts.is_live = false;
    app.apply_probe(Ok(facts));
    app.locales.all = vec!["en_US.UTF-8".into(), "de_DE.UTF-8".into()];
    app.keymaps.all = vec!["us".into(), "de".into()];
    app.timezones.all = vec!["Europe/Berlin".into(), "Europe/Paris".into()];
    app
}

fn window(app: Installer) -> Tester<Installer> {
    rune_libcosmic::init();
    Tester::new(app, (1000.0, 700.0))
}

fn said(lines: &str, over: Option<Option<i32>>) -> Batch {
    Batch {
        lines: lines.lines().map(str::to_owned).collect(),
        elapsed: Duration::ZERO,
        over,
    }
}

fn type_into(window: &mut Tester<Installer>, field: &str, text: &str) {
    window.click(field);
    window.type_text(text);
}

#[test]
fn from_the_first_page_to_the_last() {
    let mut w = window(laptop());
    let mut seen = vec![w.app().page];
    let mut next = |w: &mut Tester<Installer>, button: &str| {
        w.click(button);
        seen.push(w.app().page);
    };
    next(&mut w, "continue");
    w.click("image-0");
    next(&mut w, "continue");
    w.click("row-1");
    next(&mut w, "continue");
    type_into(&mut w, "search", "german");
    assert!(!w.has("row-0"), "the search hides what it doesn't match");
    w.click("row-1");
    next(&mut w, "continue");
    w.click("row-1");
    next(&mut w, "continue");
    assert_eq!(w.app().page, Page::Network);
    w.click("continue");
    assert_eq!(w.app().page, Page::Network, "not without a network");
    w.act(|app, _| {
        app.net_checking = false;
        app.net_online = Some(true);
    });
    next(&mut w, "continue");
    w.click("disk-1");
    next(&mut w, "continue");
    w.click("luks-passphrase");
    type_into(&mut w, "passphrase", SECRET);
    type_into(&mut w, "passphrase-confirm", "another");
    w.click("continue");
    assert_eq!(w.app().page, Page::Encryption, "not with two passphrases");
    w.act(|app, _| app.passphrase_confirm = SECRET.into());
    next(&mut w, "continue");
    w.click("fs-ext4");
    next(&mut w, "continue");
    type_into(&mut w, "username", "alex");
    type_into(&mut w, "password", "hunter2");
    type_into(&mut w, "password-confirm", "hunter2");
    next(&mut w, "continue");
    next(&mut w, "continue");
    for shown in ["Deutsch (DE)", "Paris (Europe)", "alex", "ext4"] {
        assert!(w.reads(shown), "{shown} is not in the summary");
    }
    assert!(!w.reads(SECRET));

    let disk = w.app().disks[1].path.clone();
    let recipe = w.app().install_recipe();
    assert_eq!(recipe["disk"], json!(disk));
    assert_eq!(recipe["filesystem"], "ext4");
    assert_eq!(recipe["locale"], "de_DE.UTF-8");
    assert_eq!(recipe["keyboard"]["layout"], "de");
    assert_eq!(recipe["timezone"], "Europe/Paris");
    assert_eq!(recipe["user"]["username"], "alex");
    assert_eq!(recipe["encryption"]["passphrase"], SECRET);

    next(&mut w, "install");
    w.act(|app, _| app.hear(said(TRANSCRIPT, None)));
    let key = json!({"type": "recovery_key", "key": "aaaa-bbbb"}).to_string();
    w.act(move |app, _| app.hear(said(&key, Some(Some(0)))));
    assert_eq!(w.app().page, Page::RecoveryKey);
    assert!(w.reads("aaaa-bbbb"));
    w.click("done");
    assert_eq!(w.app().page, Page::RecoveryKey, "not before it is saved");
    w.click("show-qr");
    w.click("close");
    w.click("key-saved");
    next(&mut w, "done");
    next(&mut w, "not-now");
    let wanted = [
        Page::TryOrInstall,
        Page::Image,
        Page::Language,
        Page::Keyboard,
        Page::Timezone,
        Page::Network,
        Page::Disk,
        Page::Encryption,
        Page::Options,
        Page::Account,
        Page::Tour,
        Page::Confirm,
        Page::Installing,
        Page::Handoff,
        Page::Done,
    ];
    assert_eq!(seen, wanted);
    assert!(w.app().install_ok);
    assert!(!w.app().log.contains(SECRET));
}

#[test]
fn back_goes_the_way_that_next_came() {
    let mut app = laptop();
    app.select_image(0);
    app.next();
    app.open(Page::Tour);
    let mut way = Vec::new();
    while app.page != Page::TryOrInstall {
        way.push(app.page);
        app.back();
    }
    assert_eq!(way.first(), Some(&Page::Tour));
    assert_eq!(way.last(), Some(&Page::Image));
    assert!(!way.contains(&Page::WipeOrFree));
}

#[test]
fn a_live_medium_installs_itself() {
    let mut app = laptop();
    let mut facts = probe::parse(LAPTOP).unwrap();
    facts.is_live = true;
    facts.live_image = app.catalog.leaves[0].imgref.clone();
    app.session.locale = "de_DE.UTF-8".into();
    app.apply_probe(Ok(facts));
    assert!(!app.is_shown(Page::Image));
    assert!(!app.is_shown(Page::Network));
    assert!(app.recipe.image.is_empty() && app.install_recipe().get("image").is_none());
    assert_eq!(
        app.active_leaf().unwrap().imgref,
        app.catalog.leaves[0].imgref
    );
}

#[test]
fn a_gate_comes_first_and_can_be_overridden() {
    let mut app = laptop();
    let mut facts = probe::parse(LAPTOP).unwrap();
    facts.unmet = vec!["ram".into()];
    app.apply_probe(Ok(facts));
    let mut w = window(app);
    assert_eq!(w.app().page, Page::Requirements);
    assert!(!w.has("continue"));
    w.click("override");
    assert_eq!(w.app().page, Page::TryOrInstall);
}

#[test]
fn a_problem_holds_the_page_it_belongs_to() {
    let mut app = laptop();
    app.edit_account(|a| {
        a.username = "root".into();
        a.password = "x".into();
        a.confirm = "x".into();
    });
    assert!(app.account_ok());
    let problem = |field: &str| Problem {
        field: field.into(),
        code: String::new(),
        message: "It is taken.".into(),
    };
    app.problems = vec![problem("user.username")];
    assert!(!app.account_ok());
    assert!(app.encryption_ok());
    app.problems = vec![problem("encryption.passphrase")];
    assert!(app.account_ok());
    assert!(!app.encryption_ok());
}

#[test]
fn a_cancel_asks_first() {
    let mut app = laptop();
    app.page = Page::Installing;
    app.installing = true;
    let mut w = window(app);
    w.click("cancel");
    assert_eq!(w.app().question, Some(Question::Cancel));
    w.click("keep");
    assert!(w.app().installing && w.app().question.is_none());
    w.click("cancel");
    w.act(|app, _| app.hear(said("", Some(Some(130)))));
    assert_eq!(w.app().page, Page::Done);
    assert!(w.app().install_cancelled && w.app().question.is_none());
    w.click("try-again");
    assert_eq!(w.app().page, Page::Confirm);
}

/// What `argv` does is told to the app as in a run.
fn run_to_its_end(app: &mut Installer, argv: &[&str], recipe: &str) {
    let argv: Vec<String> = argv.iter().map(|a| a.to_string()).collect();
    let (tell, told) = std::sync::mpsc::channel();
    let batch = move |batch: Batch| {
        let _ = tell.send(batch);
    };
    app.pid = Some(run::start(&argv, recipe.into(), batch).unwrap());
    while app.installing {
        app.hear(told.recv_timeout(Duration::from_secs(20)).unwrap());
    }
}

#[test]
fn the_recipe_comes_in_on_standard_input() {
    let mut app = laptop();
    app.page = Page::Installing;
    app.installing = true;
    // Says how long its input was, and fails.
    run_to_its_end(&mut app, &["sh", "-c", "wc -c; exit 3"], "12345");
    assert_eq!(app.page, Page::Done);
    assert!(!app.install_ok && !app.install_cancelled && app.pid.is_none());
    assert!(app.log.contains("5\n"), "{}", app.log);
    assert!(app.log.contains("exited with code 3"));
}

#[test]
fn a_cancel_stops_the_whole_process_group() {
    let mut app = laptop();
    app.page = Page::Installing;
    app.installing = true;
    let (tell, told) = std::sync::mpsc::channel();
    let argv = ["sh", "-c", "sleep 60 & wait"].map(String::from);
    let pid = run::start(&argv, Vec::new(), move |b| drop(tell.send(b))).unwrap();
    app.pid = Some(pid);
    app.cancel_install();
    assert!(app.cancel_confirmed);
    while app.installing {
        app.hear(told.recv_timeout(Duration::from_secs(20)).unwrap());
    }
    assert!(app.install_cancelled);
}

/// The laptop with the daemon, and a disk with data on it.
fn on_the_daemon(free_bytes: u64) -> Installer {
    let mut app = laptop();
    app.daemon = true;
    let mut facts = probe::parse(LAPTOP).unwrap();
    facts.is_live = false;
    facts.tpm_usable = false;
    let data = probe::DiskData {
        has_data: true,
        free_bytes,
        minimal_bytes: 50,
        conflicting_label: false,
    };
    facts.disk_data = vec![data];
    app.apply_probe(Ok(facts));
    app.select_disk(0);
    app
}

#[test]
fn the_daemon_installs_next_to_the_data() {
    let app = on_the_daemon(100);
    assert!(app.is_shown(Page::WipeOrFree) && !app.is_shown(Page::Options));
    assert!(app.keeps_data() && !app.forced_erase());
    assert_eq!(app.recipe.encryption.enc_type, "luks-passphrase");
}

#[test]
fn a_disk_that_must_be_erased_counts_down_first() {
    let mut app = on_the_daemon(0);
    assert!(app.forced_erase() && !app.is_shown(Page::WipeOrFree));
    app.open(Page::Confirm);
    assert!(app.erase_countdown > 0 && !app.may_install());
    let mut w = window(app);
    w.click("install");
    assert!(!w.app().installing);
    w.act(|app, _| app.erase_countdown = 0);
    w.click("install");
    assert!(w.app().installing);
}

#[test]
fn an_install_of_the_daemon_that_loses_its_disk_says_so() {
    let mut app = on_the_daemon(0);
    app.page = Page::Installing;
    app.installing = true;
    app.hear_daemon(&json!({
        "event": "failed", "stepId": "install_os", "stepIndex": 5, "totalSteps": 10,
        "overallPct": 40, "message": "the disk is gone", "reason": "device_lost",
    }));
    assert_eq!(app.page, Page::Done);
    let mut w = window(app);
    assert!(w.reads("The disk went away"));
    assert!(w.reads("The disk is gone."));
}

#[test]
fn an_exit_asks_first() {
    let mut w = window(laptop());
    w.click("exit");
    assert_eq!(w.app().question, Some(Question::Exit));
    w.press(rune_libcosmic::rune_desktop::rune::edit::Key::Escape);
    assert_eq!(w.app().question, None);
}

#[test]
fn every_picture_shows_its_page() {
    for name in preview::names() {
        let mut app = Installer::new();
        preview::fill(&mut app, name);
        assert_eq!(Some(app.page), preview::find(name));
        let title = crate::i18n::tr(app.page.title());
        assert!(window(app).reads(&title), "{name}");
    }
}

/// The recipe with what the fixture calls the same as absent left out.
fn normalised(table: &Value, mut recipe: Value) -> Value {
    let mut drop_if = |path: &Value, gone: &dyn Fn(&Value) -> bool| {
        let path: Vec<&str> = path
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .collect();
        let (last, parents) = path.split_last().unwrap();
        let mut parent = &mut recipe;
        for key in parents {
            match parent.get_mut(*key) {
                Some(inner) => parent = inner,
                None => return,
            }
        }
        if let Some(object) = parent.as_object_mut()
            && object.get(*last).is_some_and(gone)
        {
            object.remove(*last);
        }
    };
    for rule in table["absent_equals"].as_array().unwrap() {
        drop_if(&rule["key"], &|value| *value == rule["value"]);
    }
    for rule in table["absent_without"].as_array().unwrap() {
        let needs = rule["needs"].as_str().unwrap();
        drop_if(&rule["key"], &|value| {
            value.as_object().is_some_and(|o| !o.contains_key(needs))
        });
    }
    recipe
}

/// The recipe that the wizard makes of the choices of a case in the fixture.
fn chosen(fixture: &Value, choices: &Value) -> Value {
    let text = |of: &Value, key: &str| of[key].as_str().unwrap_or_default().to_owned();
    let repo = concat!(env!("CARGO_MANIFEST_DIR"), "/../");
    let catalog = std::fs::read_to_string(format!("{repo}{}", text(fixture, "catalog"))).unwrap();
    let machine = &choices["machine"];
    let brand = branding::from_sources(fixture["branding"].as_object(), None, "");
    let mut app = Installer::new();
    app.recipe.distro_id = brand.id;
    app.has_nvidia = machine["has_nvidia"].as_bool().unwrap();
    let images = machine["offline_images"].as_array().unwrap();
    let images = images.iter().filter_map(Value::as_str);
    app.offline_images = images.map(str::to_owned).collect();
    app.catalog = image_catalog::parse_manifest(&catalog).unwrap();
    app.disks = vec![model::DiskInfo {
        path: text(choices, "disk"),
        ..probe::parse(LAPTOP).unwrap().disks.remove(0)
    }];
    let leaf = app.catalog.find(&text(choices, "image")).unwrap();
    app.select_image(leaf);
    app.select_disk(0);
    let filesystem = text(choices, "filesystem");
    assert!(app.filesystems().contains(&filesystem));
    app.choose_filesystem(&filesystem);
    app.type_hostname(text(choices, "hostname"));
    let encryption = &choices["encryption"];
    app.choose_encryption(&text(encryption, "type"));
    if validate::needs_passphrase(&text(encryption, "type")) {
        app.recipe.encryption.passphrase = text(encryption, "passphrase");
    }
    let account = &choices["account"];
    if app.needs_account() && account.is_object() {
        app.edit_account(|a| {
            a.username = text(account, "username");
            a.fullname = text(account, "fullname");
            a.password = text(account, "password");
        });
    }
    let one = |name: String| if name.is_empty() { vec![] } else { vec![name] };
    app.locales.all = one(text(choices, "locale"));
    app.keymaps.all = one(text(&choices["keyboard"], "layout"));
    app.timezones.all = one(text(choices, "timezone"));
    app.pick_locale(Some(0));
    app.pick_keymap(Some(0));
    app.pick_timezone(Some(0));
    app.install_recipe()
}

#[test]
fn the_recipe_is_the_one_every_frontend_writes() {
    let fixture = include_str!("../../shared/recipe/fixtures/compliance.json");
    let fixture: Value = serde_json::from_str(fixture).unwrap();
    let cases = fixture["cases"].as_array().unwrap();
    assert!(cases.len() >= 2);
    for case in cases {
        let ours = chosen(&fixture, &case["choices"]);
        let table = &fixture["normalise"];
        assert_eq!(
            normalised(table, ours),
            normalised(table, case["recipe"].clone()),
            "{}",
            case["name"]
        );
    }
}
