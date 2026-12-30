//! The wizard by mouse and by keyboard, without fisherman.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::sync::{Arc, Mutex};

use bootc_shared::branding::{self, Branding};
use bootc_shared::fishermand::test_seam;
use bootc_shared::image_catalog;
use bootc_shared::probe::{self, Facts};
use bootc_shared::rules::Outcome;
use rune_xfce::rune::edit::Key;
use rune_xfce::testing::Tester;
use serde_json::{Map, Value, json};

use crate::app::Installer;
use crate::dialogs::Dialog;
use crate::install;
use crate::pages::Page;
use crate::pages::image::Image;
use crate::system::{Regions, System, tour_of};

const CATALOG: &str = include_str!("../../shared/walkthrough/capture-catalog.json");
const LAPTOP: &str = include_str!("../../shared/probe/fixtures/laptop.json");
const COMPLIANCE: &str = include_str!("../../shared/recipe/fixtures/compliance.json");

fn brand(file: Option<&Map<String, Value>>) -> &'static Branding {
    Box::leak(Box::new(branding::from_sources(file, None, "Hat")))
}

/// A laptop without an image of its own.
fn facts() -> Facts {
    let mut probe: Value = serde_json::from_str(LAPTOP).unwrap();
    probe["live"] = json!({ "is_live": false, "live_image": "" });
    probe["offline"] = json!({ "stores": [], "images": [] });
    probe["bootc_store"] = Value::Null;
    probe::parse(&probe.to_string()).unwrap()
}

fn system() -> System {
    let list = |values: &[&str]| -> Vec<_> {
        let pairs = values.iter().map(|v| ((*v).to_owned(), v.to_uppercase()));
        pairs.collect()
    };
    let default = json!({ "default_image": "ghcr.io/example/os:stable" });
    System {
        daemon: false,
        demo: true,
        brand: brand(default.as_object()),
        facts: facts(),
        probe_error: None,
        catalog: image_catalog::parse_manifest(CATALOG).unwrap(),
        tour: tour_of(CATALOG),
        operator: None,
        has_nvidia: false,
        intel_rst: false,
        regions: Regions {
            lists: [
                list(&["en_US.UTF-8", "fr_FR.UTF-8"]),
                list(&["us", "fr"]),
                list(&["UTC", "Europe/Paris"]),
            ],
            current: ["en_US.UTF-8", "us", "UTC"].map(Into::into),
        },
        disclaimer: None,
        agreement: None,
    }
}

fn open(system: System) -> Tester<Installer> {
    Tester::new(Installer::new(system, None), (800.0, 600.0))
}

fn type_into(t: &mut Tester<Installer>, key: &str, text: &str) {
    t.click(key);
    t.type_text(text);
}

fn go_to(t: &mut Tester<Installer>, page: Page) {
    for _ in 0..20 {
        if t.app().page == page {
            return;
        }
        let before = t.app().page;
        t.click("next");
        assert_ne!(t.app().page, before, "stuck");
    }
}

fn fill_account(t: &mut Tester<Installer>) {
    type_into(t, "username", "jo");
    type_into(t, "fullname", "Jo Fisher");
    type_into(t, "password", "correct horse");
    type_into(t, "password-again", "correct horse");
}

#[test]
fn from_the_first_page_to_the_last() {
    let mut t = open(system());
    assert!(t.reads("Step 1 of 13 · Welcome"));
    t.click("next");
    assert_eq!(t.app().page, Page::Language);
    t.click("language-fr_FR.UTF-8");
    t.click("language-search");
    // Enter in the search goes on, as the button does.
    t.press(Key::Enter);
    assert_eq!(t.app().page, Page::Keyboard);
    t.click("keyboard-fr");
    t.click("next");
    type_into(&mut t, "timezone-search", "paris");
    assert!(!t.has("timezone-UTC"));
    t.click("timezone-Europe/Paris");
    go_to(&mut t, Page::Image);
    assert_eq!(
        t.app().leaf().unwrap().imgref,
        "ghcr.io/example/os:stable",
        "the default of the product"
    );
    t.click("next");
    t.click("disk-/dev/nvme0n1");
    t.click("next");
    assert_eq!(t.app().page, Page::Encryption);
    t.click("encryption-luks-passphrase");
    t.click("next");
    assert_eq!(t.app().page, Page::Encryption, "there is no passphrase");
    type_into(&mut t, "passphrase", "swordfish");
    type_into(&mut t, "passphrase-again", "swordfis");
    t.click("next");
    assert_eq!(t.app().page, Page::Encryption, "they differ");
    t.click("passphrase-again");
    t.press(Key::End);
    t.type_text("h");
    t.click("next");
    assert_eq!(t.app().page, Page::Account);
    t.click("next");
    assert_eq!(t.app().page, Page::Account, "nobody uses it yet");
    fill_account(&mut t);
    t.click("next");
    assert_eq!(t.app().page, Page::Confirm);

    let recipe = t.app().install_recipe().unwrap();
    assert_eq!(recipe["disk"], "/dev/nvme0n1");
    assert_eq!(recipe["image"], "ghcr.io/example/os:stable");
    assert_eq!(recipe["filesystem"], "btrfs");
    assert_eq!(recipe["encryption"]["type"], "luks-passphrase");
    assert_eq!(recipe["encryption"]["passphrase"], "swordfish");
    assert_eq!(recipe["user"]["username"], "jo");
    assert_eq!(recipe["locale"], "fr_FR.UTF-8");
    assert_eq!(recipe["keyboard"]["layout"], "fr");
    assert_eq!(recipe["timezone"], "Europe/Paris");
    assert!(recipe.get("additionalImageStores").is_none());

    t.press(Key::Enter);
    assert_eq!(t.app().page, Page::Confirm, "Enter erases nothing");
    t.click("next");
    // The demo is over at once here.
    assert_eq!(t.app().page, Page::Handoff);
    t.click("not-now");
    assert_eq!(t.app().page, Page::Done);
    assert!(t.reads("Hat is installed"));
    assert!(t.has("restart") && !t.has("try-again"));
}

#[test]
fn back_goes_the_same_way() {
    let mut t = open(system());
    go_to(&mut t, Page::Disk);
    let mut way = Vec::new();
    while t.app().page != Page::Welcome {
        t.click("back");
        way.push(t.app().page);
    }
    let want = [
        Page::Image,
        Page::Network,
        Page::Timezone,
        Page::Keyboard,
        Page::Language,
        Page::Welcome,
    ];
    assert_eq!(way, want);
    assert!(!t.has("back"));
}

#[test]
fn what_is_searched_for_is_listed() {
    let mut t = open(system());
    go_to(&mut t, Page::Image);
    type_into(&mut t, "image-search", "edge");
    assert!(t.reads("ghcr.io/example/os:edge") && !t.reads("ghcr.io/example/os:beta"));
    let edge = t.app().system.catalog.find("ghcr.io/example/os:edge");
    t.click(&format!("image-{}", edge.unwrap()));
    assert_eq!(t.app().image, edge.map(Image::Listed));
}

#[test]
fn passwords_must_match() {
    let mut t = open(system());
    go_to(&mut t, Page::Account);
    type_into(&mut t, "username", "jo");
    type_into(&mut t, "password", "correct horse");
    type_into(&mut t, "password-again", "correct");
    assert!(t.reads("The passwords do not match."));
    t.click("next");
    assert_eq!(t.app().page, Page::Account);
}

#[test]
fn a_live_image_no_catalog_has_is_refused() {
    let mut own = system();
    own.facts.is_live = true;
    own.facts.live_image = "example.org/unknown:1".into();
    let mut t = open(own);
    go_to(&mut t, Page::Account);
    fill_account(&mut t);
    t.click("next");
    assert_eq!(t.app().page, Page::Confirm);
    assert!(t.reads("example.org/unknown:1"));
    t.click("next");
    assert_eq!(t.app().page, Page::Confirm);
}

/// Fisherman's command gives a key only when nobody chose a passphrase, and the page waits for one.
#[test]
fn the_recovery_key_is_shown_where_there_is_one() {
    let mut t = open(system());
    go_to(&mut t, Page::Encryption);
    t.act(|app, _| app.encryption.kind = "tpm2-luks-passphrase".into());
    assert!(!Page::RecoveryKey.is_shown(t.app()));
    t.act(|app, _| app.system.daemon = true);
    assert!(Page::RecoveryKey.is_shown(t.app()));
    t.act(|app, _| {
        app.system.daemon = false;
        app.encryption.kind = "tpm2-luks".into();
    });
    go_to(&mut t, Page::Account);
    fill_account(&mut t);
    t.click("next");
    t.click("next");
    assert_eq!(t.app().page, Page::RecoveryKey);
    t.click("next");
    assert_eq!(t.app().page, Page::RecoveryKey, "the key isn't noted");
    t.click("show-code");
    assert!(matches!(t.app().dialog, Some(Dialog::Code)));
    t.click("dialog-close");
    t.click("key-noted");
    t.click("next");
    assert_eq!(t.app().page, Page::Handoff);
}

#[test]
fn an_agreement_must_be_accepted() {
    let mut own = system();
    own.agreement = Some(vec![crate::pages::eula::Block::Text("Be nice.".into())]);
    let mut t = open(own);
    go_to(&mut t, Page::Agreement);
    assert!(t.reads("Be nice."));
    t.click("next");
    assert_eq!(t.app().page, Page::Agreement);
    t.click("accept");
    t.click("next");
    assert_eq!(t.app().page, Page::Image);
}

#[test]
fn a_failed_install_says_why_and_can_be_tried_again() {
    let mut t = open(system());
    go_to(&mut t, Page::Account);
    fill_account(&mut t);
    t.click("next");
    t.act(|app, ev| install::refuse(app, "disk: it is gone", ev));
    assert_eq!(t.app().page, Page::Done);
    assert_eq!(t.app().ended.as_ref().unwrap().outcome, Outcome::Failed);
    assert!(t.reads("disk: it is gone"));
    assert!(t.has("view-log") && !t.has("restart"));
    t.click("try-again");
    assert_eq!(t.app().page, Page::Confirm);
}

#[test]
fn the_recovery_key_is_not_in_the_log() {
    let key = "mkta-rdcw-nnhu-fnbx-kwnv-oixz-ahhh-uahf";
    let mut run = install::Run::new("Hat");
    run.hear(&json!({ "type": "recovery_key", "key": key }).to_string());
    run.hear(&format!("it said {key}"));
    assert_eq!(run.progress.recovery_key, key);
    assert!(!run.text.contains(key), "{}", run.text);
}

/// Takes out what `normalise` of the fixture says means the same as nothing.
fn normalised(rules: &Value, mut recipe: Value) -> Value {
    for (list, needs) in [("absent_equals", false), ("absent_without", true)] {
        for rule in rules[list].as_array().unwrap() {
            let path: Vec<_> = rule["key"].as_array().unwrap().iter().collect();
            let (name, above) = path.split_last().unwrap();
            let name = name.as_str().unwrap();
            let mut at = Some(&mut recipe);
            for key in above {
                at = at.and_then(|value| value.get_mut(key.as_str().unwrap()));
            }
            let Some(object) = at.and_then(Value::as_object_mut) else {
                continue;
            };
            let empty = object.get(name).is_some_and(|value| match needs {
                true => {
                    let needed = rule["needs"].as_str().unwrap();
                    value.is_object() && value.get(needed).is_none()
                }
                false => *value == rule["value"],
            });
            if empty {
                object.remove(name);
            }
        }
    }
    recipe
}

#[test]
fn the_recipe_is_the_one_every_frontend_writes() {
    let fixture: Value = serde_json::from_str(COMPLIANCE).unwrap();
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../");
    let text = |value: &Value, key: &str| value[key].as_str().unwrap_or("").to_owned();
    let catalog = std::fs::read_to_string(format!("{root}{}", text(&fixture, "catalog")));
    let catalog = image_catalog::parse_manifest(&catalog.unwrap()).unwrap();
    for case in fixture["cases"].as_array().unwrap() {
        let choices = &case["choices"];
        let machine = &choices["machine"];
        let offline = machine["offline_images"].as_array().unwrap();
        let mut own = system();
        own.brand = brand(fixture["branding"].as_object());
        own.catalog = catalog.clone();
        own.has_nvidia = machine["has_nvidia"] == true;
        own.facts.is_live = machine["is_live"] == true;
        own.facts.offline_images = offline.iter().map(|i| i.as_str().unwrap().into()).collect();
        own.facts.disks[0].path = text(choices, "disk");
        let mut t = open(own);
        t.act(|app, ev| {
            app.image = catalog.find(&text(choices, "image")).map(Image::Listed);
            Page::Disk.enter(app, ev);
            app.disk = Some(text(choices, "disk"));
            app.encryption.filesystem = Some(text(choices, "filesystem"));
            app.encryption.kind = text(&choices["encryption"], "type");
            app.encryption.passphrase = text(&choices["encryption"], "passphrase");
            app.account.hostname = text(choices, "hostname");
            app.account.username = text(&choices["account"], "username");
            app.account.fullname = text(&choices["account"], "fullname");
            app.account.password = text(&choices["account"], "password");
            app.regions.picked = [
                text(choices, "locale"),
                text(&choices["keyboard"], "layout"),
                text(choices, "timezone"),
            ];
        });
        let got = normalised(&fixture["normalise"], t.app().recipe().unwrap());
        let want = normalised(&fixture["normalise"], case["recipe"].clone());
        assert_eq!(got, want, "{}", case["name"]);
    }
}

/// The calls the daemon got, each a method and what came with it.
type Calls = Arc<Mutex<Vec<(String, Value)>>>;

/// Answers as the daemon does, over a socket for each interface in `folder`.
fn daemon(folder: &std::path::Path) -> Calls {
    let calls = Calls::default();
    for interface in ["io.tunaos.Fisherman", "io.systemd.CryptEnroll"] {
        let listener = UnixListener::bind(folder.join(interface)).unwrap();
        let calls = calls.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut asked = BufReader::new(stream.try_clone().unwrap());
                let mut call = Vec::new();
                while asked.read_until(0, &mut call).is_ok_and(|n| n > 0) {
                    call.pop();
                    let asked: Value = serde_json::from_slice(&call).unwrap();
                    call.clear();
                    let method = asked["method"].as_str().unwrap().to_owned();
                    let replies = match method.rsplit('.').next().unwrap() {
                        "Install" => vec![
                            json!({ "event": "step_started", "stepId": "partition",
                                "stepIndex": 1, "totalSteps": 2, "overallPct": 10 }),
                            json!({ "event": "complete" }),
                        ],
                        "MakeRecoveryKey" => vec![json!({ "recoveryKey": "abcdef-ghijkl" })],
                        "Validate" => vec![json!({ "valid": true, "errors": [] })],
                        _ => vec![json!({})],
                    };
                    calls
                        .lock()
                        .unwrap()
                        .push((method, asked["parameters"].clone()));
                    let count = replies.len();
                    for (at, reply) in replies.into_iter().enumerate() {
                        let more = at + 1 < count;
                        let reply = json!({ "parameters": reply, "continues": more });
                        stream.write_all(format!("{reply}\0").as_bytes()).unwrap();
                    }
                }
            }
        });
    }
    calls
}

#[test]
fn the_daemon_installs_too() {
    let folder = tempfile::tempdir().unwrap();
    let calls = daemon(folder.path());
    *test_seam::SOCKET_DIR.lock().unwrap() = Some(folder.path().display().to_string());
    let mut own = system();
    own.daemon = true;
    own.demo = false;
    own.facts.is_live = true;
    own.facts.live_image = "ghcr.io/example/os:stable".into();
    own.facts.tpm_usable = true;
    own.facts.disks.truncate(1);
    // The disk holds a system, and there is room for one more.
    own.facts.disk_data = vec![probe::DiskData {
        has_data: true,
        free_bytes: 100,
        minimal_bytes: 50,
        conflicting_label: false,
    }];
    let mut t = open(own);
    t.act(|app, ev| app.show(Page::Disk, ev));
    t.click("next");
    assert_eq!(t.app().page, Page::Wipe);
    t.click("wipe-free_space");
    t.click("next");
    // The TPM unlocks the disk, so there is nothing to choose.
    assert_eq!(t.app().page, Page::Account);
    fill_account(&mut t);
    t.click("autologin");
    t.click("next");
    assert_eq!(t.app().page, Page::Confirm);
    t.click("next");
    assert_eq!(t.app().page, Page::RecoveryKey);
    assert_eq!(t.app().key.key, "abcdef-ghijkl");
    t.click("key-noted");
    t.click("next");
    assert_eq!(t.app().page, Page::Handoff);

    let calls = calls.lock().unwrap();
    let last = |method: &str| {
        let mut found = calls.iter().rev();
        let found = found.find(|(name, _)| name.ends_with(method));
        found.unwrap_or_else(|| panic!("no {method}")).1.clone()
    };
    assert_eq!(last(".Install")["config"]["installMode"], "free_space");
    assert_eq!(last(".Install")["config"]["disk"], "/dev/sda");
    assert_eq!(last(".ConfigureTarget")["autologin"], true);
    assert_eq!(last(".ConfigureTarget")["user"]["username"], "jo");
    last(".Enroll");
}
