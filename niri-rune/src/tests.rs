//! The wizard, driven through its window, on a computer that isn't there.

use std::process::{Child, Command};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bootc_shared::fishermand::test_seam;
use bootc_shared::image_catalog::{self, Catalog};
use bootc_shared::model::DiskInfo;
use bootc_shared::preflight::SessionRegion;
use bootc_shared::rules::Outcome;
use bootc_shared::validate::Problem;
use bootc_shared::{branding, fishermand};
use rune_dux::rune::edit::{Key, KeyEvent, Mods};
use rune_dux::rune_desktop::App;
use rune_dux::rune_desktop::testing::Tester;
use serde_json::{Map, Value, json};

use crate::app::{Installer, Page};
use crate::choices::Pick;
use crate::host::{Computer, Disk, Host, Order, Probed, Session, Source};
use crate::install::{self, Handoff};
use crate::preview::SCREENS;

const KEY: &str = "mkta-rdcw-nnhu-fnbx-kwnv-oixz-ahhh-uahf";

/// A computer that says what it is told to, and notes what is asked of it.
#[derive(Default)]
struct Fake {
    daemon: bool,
    offline: bool,
    no_key: bool,
    live: bool,
    apply_fails: bool,
    probed: Mutex<Probed>,
    catalog: String,
    asked: Mutex<Vec<String>>,
}

impl Fake {
    fn note(&self, what: String) {
        self.asked.lock().unwrap().push(what);
    }

    fn was_asked(&self, what: &str) -> bool {
        self.asked.lock().unwrap().iter().any(|a| a.contains(what))
    }
}

impl Host for Fake {
    fn daemon(&self) -> bool {
        self.daemon
    }
    fn probe(&self) -> Result<Probed, String> {
        let mut probed = self.probed.lock().unwrap().clone();
        probed.facts.is_live = self.live;
        Ok(probed)
    }
    fn catalog(&self) -> (Catalog, Option<Value>) {
        let catalog = image_catalog::parse_manifest(&self.catalog);
        (catalog.unwrap_or_default(), None)
    }
    fn session(&self) -> Session {
        let list = |items: &[&str]| items.iter().map(|i| (*i).to_owned()).collect();
        Session {
            now: SessionRegion {
                keyboard: "us".into(),
                locale: "en_US.UTF-8".into(),
                timezone: "UTC".into(),
            },
            locales: list(&["en_US.UTF-8", "de_DE.UTF-8"]),
            keymaps: list(&["us", "de"]),
            timezones: list(&["UTC", "Europe/Berlin"]),
        }
    }
    fn apply_session(&self, region: &SessionRegion) -> Result<(), String> {
        self.note(format!("apply {}", region.keyboard));
        match self.apply_fails {
            true => Err("keyboard".into()),
            false => Ok(()),
        }
    }
    fn configure(&self, params: Value) -> Result<(), String> {
        self.note(format!("configure {params}"));
        Ok(())
    }
    fn online(&self, _: &str) -> bool {
        !self.offline
    }
    fn validate(&self, partial: &Value) -> Result<Vec<Problem>, String> {
        let bad = |field: &str, value: &Value| {
            let is_bad = value.as_str().is_some_and(|v| v.contains(' '));
            is_bad.then(|| Problem {
                field: field.into(),
                message: format!("{field} is wrong"),
                code: String::new(),
            })
        };
        let found = [
            bad("user.username", &partial["user"]["username"]),
            bad("hostname", &partial["hostname"]),
        ];
        Ok(found.into_iter().flatten().collect())
    }
    fn plan(&self, _: &Value) -> Option<Value> {
        self.note("plan".into());
        None
    }
    fn source(&self, _: &Value, _: bool) -> Source {
        Source::default()
    }
    fn recovery_key(&self, disk: &str, _: &str) -> Result<String, String> {
        self.note(format!("key for {disk}"));
        match self.no_key {
            true => Err("no".into()),
            false => Ok(KEY.into()),
        }
    }
    fn handoff(&self) -> Result<bool, String> {
        self.note("handoff".into());
        Ok(false)
    }
    fn order(&self, order: Order) -> Result<(), String> {
        self.note(format!("{order:?}"));
        Ok(())
    }
}

fn read(path: &str) -> String {
    let path = format!("{}/../shared/{path}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn disk(path: &str) -> Disk {
    Disk {
        info: DiskInfo {
            path: path.into(),
            title: "A disk".into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

fn fake() -> Fake {
    Fake {
        catalog: read("catalog/fixtures/catalog.json"),
        probed: Mutex::new(Probed {
            disks: vec![disk("/dev/vda"), disk("/dev/vdb")],
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// The wizard on `fake`, which has started.
fn wizard(fake: Fake) -> (Tester<Installer>, Arc<Fake>) {
    let fake = Arc::new(fake);
    let mut t = Tester::new(Installer::new(fake.clone(), None), (800.0, 600.0));
    // As the window does it: the app hears the keys that no widget used.
    t.runtime().on_key = Some(|shell, key, tx| {
        let mut used = false;
        shell.act(tx, |app, ev| used = app.key(key, ev));
        used
    });
    t.act(|app, ev| app.start(ev));
    (t, fake)
}

fn go_on(t: &mut Tester<Installer>, to: Page) {
    t.settle();
    t.click("next");
    t.settle();
    assert_eq!(t.app().page, to);
}

fn pick(t: &mut Tester<Installer>, image: &str) {
    t.act(|app, ev| {
        let at = app.leaves().iter().position(|l| l.imgref == image);
        app.pick_image(Pick::Leaf(at.expect("the image")), ev);
    });
}

fn type_in(t: &mut Tester<Installer>, field: &str, text: &str) {
    t.click(field);
    t.type_text(text);
}

#[test]
fn a_person_can_walk_from_the_first_page_to_the_last() {
    let (mut t, fake) = wizard(fake());
    assert_eq!(t.app().page, Page::Welcome);
    go_on(&mut t, Page::Session);
    go_on(&mut t, Page::Source);
    pick(&mut t, "registry.example/os/atlas:stable");
    go_on(&mut t, Page::Disk);
    t.click("next");
    assert_eq!(t.app().page, Page::Disk, "no disk is picked by itself");
    t.click("disk-1");
    go_on(&mut t, Page::Encryption);
    go_on(&mut t, Page::Account);
    type_in(&mut t, "username", "jo");
    type_in(&mut t, "password", "secret");
    t.click("next");
    assert_eq!(t.app().page, Page::Account, "the password is typed once");
    type_in(&mut t, "password-again", "secret");
    go_on(&mut t, Page::Confirm);
    assert!(fake.was_asked("plan"));
    let recipe = t.app().recipe();
    assert_eq!(recipe["disk"], "/dev/vdb");
    assert_eq!(recipe["user"]["username"], "jo");
    t.settle();
    t.click("next");
    assert_eq!(t.app().page, Page::Progress);
    assert!(t.app().install.is_running());
    t.act(|app, _| {
        app.install.line(
            r#"{"type":"step","step":2,"total_steps":8,"step_name":"Formatting EFI partition"}"#,
        );
    });
    assert!(t.app().install.log.contains("Formatting EFI partition"));
    t.act(|app, ev| app.over(Some(0), ev));
    assert_eq!(t.app().page, Page::Done);
    t.settle();
    t.click("restart");
    assert!(fake.was_asked("Restart"));
}

#[test]
fn enter_goes_on_and_shift_enter_goes_back() {
    let (mut t, _) = wizard(fake());
    t.settle();
    t.press(Key::Enter);
    assert_eq!(t.app().page, Page::Session);
    let mods = Mods {
        shift: true,
        ..Default::default()
    };
    t.runtime().key(KeyEvent {
        key: Key::Enter,
        mods,
    });
    t.settle();
    assert_eq!(t.app().page, Page::Welcome);
}

#[test]
fn enter_installs_but_not_from_a_field() {
    for (in_field, page) in [(false, Page::Progress), (true, Page::Confirm)] {
        let (mut t, _) = wizard(fake());
        t.act(|app, ev| {
            app.choices.disk = Some(disk("/dev/vda"));
            app.choices.username = "jo".into();
            app.choices.password = "x".into();
            app.choices.password_again = "x".into();
            app.load_catalog(ev);
            app.pick_image(Pick::Leaf(0), ev);
            app.go(Page::Confirm, ev);
        });
        t.settle();
        if in_field {
            t.click("hostname");
        }
        t.press(Key::Enter);
        assert_eq!(t.app().page, page);
    }
}

#[test]
fn the_installs_end_says_which_page_is_next() {
    for (code, cancelled, outcome) in [
        (Some(0), false, Outcome::Succeeded),
        (Some(1), false, Outcome::Failed),
        (Some(130), true, Outcome::Cancelled),
        (None, true, Outcome::Cancelled),
        (None, false, Outcome::Failed),
    ] {
        let (mut t, _) = wizard(fake());
        t.act(|app, ev| {
            app.go(Page::Progress, ev);
            app.install.running = true;
            app.install.cancelled = cancelled;
            app.over(code, ev);
        });
        assert_eq!(t.app().install.outcome, Some(outcome), "{code:?}");
        assert_eq!(t.app().page, Page::Done);
        t.settle();
        assert_eq!(t.has("restart"), outcome == Outcome::Succeeded);
    }
}

#[test]
fn cancel_asks_first_and_so_does_closing_the_window() {
    let (mut t, _) = wizard(fake());
    t.act(|app, ev| {
        app.go(Page::Progress, ev);
        app.install.running = true;
    });
    t.settle();
    t.click("cancel");
    t.settle();
    assert!(!t.app().install.cancelled);
    t.click("cancel-keep");
    assert!(!t.app().overlays.cancel);
    t.act(|app, ev| {
        assert!(!app.may_close(ev));
    });
    t.settle();
    t.click("cancel-stop");
    assert!(t.app().install.cancelled);
    assert!(!t.app().overlays.cancel);
}

#[test]
fn a_recovery_key_holds_the_way_on_and_stays_out_of_the_log() {
    let (mut t, _) = wizard(fake());
    t.act(|app, ev| {
        app.choices.encryption = "tpm2-luks".into();
        app.go(Page::Progress, ev);
        app.install.running = true;
        app.install
            .line(&json!({ "type": "recovery_key", "key": KEY }).to_string());
        app.over(Some(0), ev);
    });
    assert_eq!(t.app().page, Page::RecoveryKey);
    assert!(!t.app().install.public_log().contains(KEY));
    t.settle();
    t.click("next");
    assert_eq!(t.app().page, Page::RecoveryKey);
    t.click("key-saved");
    go_on(&mut t, Page::Done);
}

#[test]
fn the_daemon_makes_a_key_and_hands_over() {
    let (mut t, fake) = wizard(Fake {
        daemon: true,
        ..fake()
    });
    // It encrypts always, here with a passphrase for want of a TPM.
    assert_eq!(t.app().choices.encryption, "luks-passphrase");
    t.act(|app, ev| {
        app.choices.disk = Some(disk("/dev/vda"));
        app.go(Page::Progress, ev);
        app.install.running = true;
        app.heard_daemon(&json!({ "event": "complete" }), ev);
    });
    assert_eq!(t.app().page, Page::RecoveryKey);
    assert!(fake.was_asked("key for /dev/vda"));
    assert!(t.reads(KEY));
    t.settle();
    t.click("show-qr");
    t.settle();
    t.click("qr-done");
    t.settle();
    t.click("key-saved");
    go_on(&mut t, Page::Handoff);
    assert_eq!(t.app().install.handoff, Handoff::Done(false));
    t.click("not-now");
    assert_eq!(t.app().page, Page::Done);
}

#[test]
fn a_key_that_failed_can_be_made_again() {
    let (mut t, _) = wizard(Fake {
        daemon: true,
        no_key: true,
        ..fake()
    });
    t.act(|app, ev| {
        app.go(Page::Progress, ev);
        app.over(Some(0), ev);
    });
    assert_eq!(t.app().page, Page::RecoveryKey);
    assert!(t.app().install.key_error);
    t.settle();
    assert!(t.has("retry"));
    t.click("next");
    assert_eq!(t.app().page, Page::RecoveryKey);
}

#[test]
fn the_region_reaches_the_live_session_only_where_it_changed() {
    let (mut t, fake) = wizard(Fake {
        live: true,
        ..fake()
    });
    go_on(&mut t, Page::Session);
    t.act(|app, _| app.region.keyboard.shown = "de".into());
    go_on(&mut t, Page::Source);
    assert!(fake.was_asked("apply de"));
    let recipe = t.app().recipe();
    assert_eq!(recipe["keyboard"]["layout"], "de");
    assert_eq!(recipe["timezone"], "UTC", "the installed system is like it");
}

#[test]
fn an_installed_system_keeps_its_own_region() {
    let (mut t, fake) = wizard(fake());
    go_on(&mut t, Page::Session);
    t.act(|app, _| app.region.timezone.shown = "Europe/Berlin".into());
    go_on(&mut t, Page::Source);
    assert!(!fake.was_asked("apply"));
    let recipe = t.app().recipe();
    assert_eq!(recipe["timezone"], "Europe/Berlin");
    assert_eq!(recipe.get("keyboard"), None);
}

#[test]
fn a_session_that_refuses_a_setting_is_said_on_the_next_page() {
    let (mut t, _) = wizard(Fake {
        live: true,
        apply_fails: true,
        ..fake()
    });
    go_on(&mut t, Page::Session);
    t.act(|app, _| app.region.keyboard.shown = "de".into());
    go_on(&mut t, Page::Source);
    assert!(t.has("session-warning"));
}

#[test]
fn location_is_told_to_the_daemon_only_once_touched() {
    let (mut t, fake) = wizard(Fake {
        daemon: true,
        ..fake()
    });
    go_on(&mut t, Page::Session);
    go_on(&mut t, Page::Source);
    assert!(fake.was_asked("configure"));
    assert!(!fake.was_asked("locationServices"));
    t.click("back");
    t.settle();
    t.click("location");
    go_on(&mut t, Page::Source);
    assert!(fake.was_asked("locationServices"));
}

#[test]
fn an_image_to_download_waits_for_the_network() {
    let (mut t, _) = wizard(Fake {
        offline: true,
        ..fake()
    });
    go_on(&mut t, Page::Session);
    go_on(&mut t, Page::Source);
    pick(&mut t, "registry.example/os/atlas:stable");
    t.settle();
    assert!(t.has("offline"));
    t.click("next");
    assert_eq!(t.app().page, Page::Source);
    let image = t.app().image();
    t.act(|app, _| app.probe.facts.offline_images = vec![image]);
    go_on(&mut t, Page::Disk);
}

#[test]
fn a_disk_without_room_is_erased_after_a_countdown() {
    let mut full = disk("/dev/vda");
    full.data.has_data = true;
    full.data.minimal_bytes = 10;
    let mut roomy = full.clone();
    roomy.data.free_bytes = 100;
    for (disk, erase) in [(full, true), (roomy, false)] {
        let (mut t, _) = wizard(fake());
        t.act(|app, _| {
            app.choices.disk = Some(disk);
            app.choices.enter_existing_data();
            app.page = Page::ExistingData;
        });
        assert_eq!(t.app().choices.erase, erase);
        assert_eq!(t.app().can_advance(), !erase);
        t.act(|app, ev| app.count_down(ev));
        assert!(t.app().can_advance());
        t.settle();
        t.click("free-space");
        assert_eq!(t.app().choices.erase, erase);
    }
}

#[test]
fn passphrases_must_match() {
    let (mut t, _) = wizard(fake());
    t.act(|app, ev| app.go(Page::Encryption, ev));
    t.settle();
    t.click("encryption-luks-passphrase");
    t.settle();
    t.click("next");
    assert_eq!(t.app().page, Page::Encryption);
    type_in(&mut t, "passphrase", "one");
    type_in(&mut t, "passphrase-again", "two");
    t.click("next");
    assert_eq!(t.app().page, Page::Encryption);
    assert!(t.app().choices.passphrases_differ);
    t.act(|app, _| app.choices.passphrase_again = "one".into());
    go_on(&mut t, Page::Account);
}

#[test]
fn what_fisherman_refuses_is_held() {
    let (mut t, _) = wizard(fake());
    t.act(|app, ev| app.go(Page::Account, ev));
    t.settle();
    type_in(&mut t, "username", "j o");
    type_in(&mut t, "password", "x");
    type_in(&mut t, "password-again", "x");
    t.settle();
    assert!(t.has("username-problem"));
    t.click("next");
    assert_eq!(t.app().page, Page::Account);
}

#[test]
fn a_computer_that_is_too_small_can_pass_but_not_one_without_uefi() {
    let small = fake();
    small.probed.lock().unwrap().facts.unmet = vec!["ram".into()];
    let (mut t, _) = wizard(small);
    t.settle();
    t.press(Key::Escape);
    assert!(t.app().gate_open());
    t.click("gate-continue");
    assert!(!t.app().gate_open());

    let old = fake();
    old.probed.lock().unwrap().facts.unmet = vec!["ram".into(), "uefi".into()];
    let (mut t, fake) = wizard(old);
    t.settle();
    assert!(!t.has("gate-continue"));
    t.click("gate-firmware");
    assert!(fake.was_asked("FirmwareSetup"));
}

#[test]
fn each_screen_can_be_shown() {
    for screen in SCREENS {
        let host = Arc::new(Fake {
            daemon: screen.has_daemon(),
            ..fake()
        });
        let mut t = Tester::new(Installer::new(host, None), (800.0, 600.0));
        t.act(|app, ev| screen.fill(app, ev));
        t.settle();
    }
}

/// The two rules of the fixture: a key with its usual value is absent, and so is an object
/// without the key it needs.
fn normalise(table: &Value, mut recipe: Value) -> Value {
    fn parent<'a>(recipe: &'a mut Value, path: &[Value]) -> Option<&'a mut Map<String, Value>> {
        let mut node = recipe;
        for key in &path[..path.len() - 1] {
            node = node.get_mut(key.as_str()?)?;
        }
        node.as_object_mut()
    }
    let rules = |name: &str| table[name].as_array().expect("rules").clone();
    for rule in rules("absent_equals") {
        let path = rule["key"].as_array().expect("key");
        let last = path[path.len() - 1].as_str().expect("key");
        if let Some(object) = parent(&mut recipe, path)
            && object.get(last) == Some(&rule["value"])
        {
            object.remove(last);
        }
    }
    for rule in rules("absent_without") {
        let path = rule["key"].as_array().expect("key");
        let last = path[path.len() - 1].as_str().expect("key");
        let needs = rule["needs"].as_str().expect("needs");
        if let Some(object) = parent(&mut recipe, path)
            && object.get(last).is_some_and(|o| o.get(needs).is_none())
        {
            object.remove(last);
        }
    }
    recipe
}

#[test]
fn the_recipe_is_the_one_every_frontend_writes() {
    let fixture: Value = serde_json::from_str(&read("recipe/fixtures/compliance.json")).unwrap();
    let cases = fixture["cases"].as_array().unwrap();
    assert!(cases.len() >= 2);
    for case in cases {
        let choices = &case["choices"];
        let text = |of: &Value, key: &str| of[key].as_str().unwrap_or_default().to_owned();
        let (mut t, _) = wizard(fake());
        let brand = branding::from_sources(fixture["branding"].as_object(), None, "");
        t.act(|app, _| app.brand = Box::leak(Box::new(brand)));
        go_on(&mut t, Page::Session);
        t.act(|app, _| {
            let layout = text(&choices["keyboard"], "layout");
            for (setting, value) in [
                (&mut app.region.keyboard, layout),
                (&mut app.region.language, text(choices, "locale")),
                (&mut app.region.timezone, text(choices, "timezone")),
            ] {
                if !value.is_empty() {
                    setting.shown = setting.name_of(&value);
                }
            }
        });
        go_on(&mut t, Page::Source);
        pick(&mut t, &text(choices, "image"));
        t.act(|app, _| {
            app.choices.disk = Some(disk(&text(choices, "disk")));
            app.choices.passphrase = text(&choices["encryption"], "passphrase");
            app.choices.encryption = text(&choices["encryption"], "type");
            app.choices.hostname = text(choices, "hostname");
            let filesystem = text(choices, "filesystem");
            assert!(app.filesystems().contains(&filesystem));
            app.choices.filesystem = filesystem;
            let account = &choices["account"];
            app.choices.username = text(account, "username");
            app.choices.full_name = text(account, "fullname");
            app.choices.password = text(account, "password");
        });
        let ours = normalise(&fixture["normalise"], t.app().recipe());
        let expected = normalise(&fixture["normalise"], case["recipe"].clone());
        assert_eq!(ours, expected, "{}", case["name"]);
    }
}

/// The mock of fisherman's daemon.
struct Mock {
    process: Child,
    folder: std::path::PathBuf,
}

impl Mock {
    /// Starts the one that `FISHERMAND_BIN` names, or says that there is none.
    fn start(scenario: &str) -> Option<Self> {
        let Ok(binary) = std::env::var("FISHERMAND_BIN") else {
            eprintln!("SKIPPED: FISHERMAND_BIN names no build of fisherman's cmd/fishermand");
            return None;
        };
        let folder = std::env::temp_dir().join(format!("niri-rune-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let process = Command::new(binary)
            .args(["--mock", "--scenario", scenario, "--socket-dir"])
            .arg(&folder)
            .spawn()
            .expect("the mock starts");
        for _ in 0..100 {
            std::thread::sleep(Duration::from_millis(100));
            if folder.join("io.tunaos.Fisherman").exists() {
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(200));
        *test_seam::SOCKET_DIR.lock().unwrap() = Some(folder.display().to_string());
        Some(Self { process, folder })
    }
}

impl Drop for Mock {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

#[test]
fn the_mock_daemon_installs() {
    let Some(_mock) = Mock::start("happy") else {
        return;
    };
    let host = Arc::new(Computer {
        daemon: true,
        demo: false,
    });
    let mut t = Tester::new(Installer::new(host, None), (800.0, 600.0));
    t.act(|app, ev| app.start(ev));
    assert_eq!(t.app().probe_error, "");
    let first = t.app().probe.disks.iter().find(|d| d.needs.is_none());
    let first = first.expect("a disk").clone();
    t.act(|app, ev| {
        app.choices.disk = Some(first);
        app.check_fields(ev);
        app.go(Page::Progress, ev);
        app.install.running = true;
    });
    assert_eq!(t.app().choices.encryption, "tpm2-luks");
    let config = fishermand::daemon_config(&t.app().daemon_recipe(), Some(t.app().install_mode()));
    let events = Mutex::new(Vec::new());
    install::with_daemon(config, |event| events.lock().unwrap().push(event)).unwrap();
    for event in events.into_inner().unwrap() {
        t.act(|app, ev| app.heard_daemon(&event, ev));
    }
    assert!(t.app().install.succeeded());
    assert_eq!(t.app().page, Page::RecoveryKey);
    assert!(fishermand::is_recovery_key_shape(t.app().install.key()));
    t.act(|app, _| app.install.key_acknowledged = true);
    go_on(&mut t, Page::Handoff);
    assert!(matches!(t.app().install.handoff, Handoff::Done(_)));
}
