//! The wizard from its first page to its last, as every frontend has it. The ones with the
//! daemon need a fishermand with `--mock`: `FISHERMAND_BIN` names it, and without one they are
//! left out. With `FISHERMAND_REQUIRED` set, as in CI, a walk that would be left out fails.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use bootc_shared::fishermand::test_seam;
use bootc_shared::hardware::GateKind;
use bootc_shared::probe::Facts;
use bootc_shared::rules::{InstallMode, Outcome};
use bootc_shared::validate::Problem;
use bootc_shared::{branding, image_catalog, probe};
use serde_json::{Map, Value, json};

use crate::access::ScreenReader;
use crate::preview;
use crate::recipe::Image;
use crate::region::Regions;
use crate::screen::{Block, Choices, Kind, Paragraph, Picture, Screen, Slide, Tone};
use crate::system::{self, System};
use crate::wizard::{Desktop, Effect, Job, Network, Page, Wizard};
use crate::words::{self, MOST_DETAIL, MOST_LINE, MOST_TITLE};

const NVME: &str = "/dev/nvme0n1";

fn brand() -> branding::Branding {
    let file = json!({ "name": "Example OS", "logo": "example", "default_image": "ghcr.io/example/os:stable" });
    branding::from_sources(file.as_object(), None, "")
}

/// What must be true of everything that is shown.
fn judge(screen: &Screen) {
    let Screen {
        id, title, line, ..
    } = screen;
    assert!(!title.is_empty() && !line.is_empty(), "{id} says nothing");
    assert!(title.chars().count() <= MOST_TITLE, "{id}: {title}");
    assert!(line.chars().count() <= MOST_LINE, "{id}: {line}");
    assert!(
        !title.contains('{') && !line.contains('{'),
        "{id}: {title} {line}"
    );
    if let Picture::Logo(logo, _) = &screen.picture {
        assert!(!logo.is_empty(), "{id}");
    }
    let mut ids = std::collections::HashSet::new();
    for button in screen.all_buttons() {
        assert!(
            !button.words.is_empty() && ids.insert(button.id),
            "{id}: {button:?}"
        );
    }
    let main = screen.buttons.iter().filter(|b| b.kind != Kind::Plain);
    assert!(main.count() <= 1, "{id} has two main buttons");
    for block in screen.all_blocks() {
        match block {
            Block::Choices(choices) | Block::List { choices, .. } => {
                assert!(!choices.name.is_empty(), "{id}");
                for row in &choices.rows {
                    assert!(!row.title.is_empty(), "{id}");
                    // The download's names the image, and a reference has no limit.
                    let reference = choices.id == "source" && row.id == "download";
                    assert!(
                        reference || row.detail.chars().count() <= MOST_DETAIL,
                        "{id}: {}",
                        row.detail
                    );
                    let list = matches!(block, Block::List { .. }) || choices.id == "filesystem";
                    assert!(
                        list || row.icon.is_some(),
                        "{id}: {} has no icon",
                        row.title
                    );
                }
            }
            Block::Switch(switch) => {
                assert!(
                    switch.detail.chars().count() <= MOST_DETAIL,
                    "{}",
                    switch.detail
                );
            }
            Block::Details { blocks, open, .. } => {
                assert!(
                    !blocks.is_empty() && !open,
                    "{id}: details are closed at first"
                );
            }
            Block::Fields(fields) => assert!(fields.iter().all(|f| !f.name.is_empty())),
            Block::Notice(_, words) => assert!(!words.is_empty(), "{id}"),
            _ => {}
        }
    }
}

fn choices<'a>(screen: &'a Screen, id: &str) -> Option<&'a Choices> {
    let mut blocks = screen.all_blocks().into_iter();
    blocks.find_map(|block| match block {
        Block::Choices(choices) | Block::List { choices, .. } if choices.id == id => Some(choices),
        _ => None,
    })
}

fn notices(screen: &Screen) -> String {
    let blocks = screen.all_blocks().into_iter();
    let words = blocks.filter_map(|block| match block {
        Block::Notice(_, words) => Some(words.as_str()),
        _ => None,
    });
    words.collect::<Vec<_>>().join("\n")
}

fn has(screen: &Screen, button: &str) -> bool {
    screen.all_buttons().iter().any(|b| b.id == button)
}

impl Wizard {
    fn go(&mut self, button: &str) {
        let screen = self.dialog().unwrap_or_else(|| self.screen());
        let found = screen.all_buttons().into_iter().find(|b| b.id == button);
        let found = found.unwrap_or_else(|| panic!("{} has no {button}", screen.id));
        assert!(
            found.enabled,
            "{button} doesn't work on {}: {}",
            screen.id,
            notices(&screen)
        );
        self.press(button);
        judge(&self.dialog().unwrap_or_else(|| self.screen()));
    }

    /// Goes on to a page, as someone who takes what is offered.
    fn go_to(&mut self, page: Page) -> Vec<Page> {
        let mut way = vec![self.page];
        while self.page < page {
            if self.page == Page::Disk && self.disk().is_none() {
                self.pick("disk", NVME);
            }
            if self.page == Page::Encryption {
                self.type_twice("passphrase", "correct horse");
            }
            if self.page == Page::Account {
                self.write("fullname", "Jo Fisher");
                self.type_twice("password", "correct horse");
            }
            let before = self.page;
            self.go("next");
            assert!(self.page > before, "stuck on {before:?}");
            way.push(self.page);
        }
        assert_eq!(self.page, page);
        way
    }

    /// Goes on until the question about the install is there.
    fn go_to_question(&mut self) -> Vec<Page> {
        let mut way = vec![self.page];
        while !self.begins_next() {
            let next = self.way().into_iter().find(|page| *page > self.page);
            way = [way, self.go_to(next.unwrap()).split_off(1)].concat();
        }
        if self.page == Page::Disk && self.disk().is_none() {
            self.pick("disk", NVME);
        }
        if self.page == Page::Account {
            self.write("fullname", "Jo Fisher");
            self.type_twice("password", "correct horse");
        }
        self.go("next");
        assert!(self.dialog().is_some(), "nothing is asked");
        way
    }

    /// Answers the question about the install with yes.
    fn say_yes(&mut self) {
        let dialog = self.dialog().expect("a question");
        let erases = has(&dialog, "erase");
        self.go(if erases { "erase" } else { "install" });
    }

    fn type_twice(&mut self, field: &str, text: &str) {
        self.write(field, text);
        self.write(&format!("{field}-again"), text);
    }

    fn try_all_ways_past(&mut self, page: Page) {
        for button in ["next", "install", "erase", "leave", "try-again"] {
            let there = has(&self.screen(), button);
            let works = self
                .screen()
                .all_buttons()
                .iter()
                .any(|b| b.id == button && b.enabled);
            if !works {
                self.press(button);
                assert_eq!(self.page, page, "{button}, there: {there}");
            }
        }
        self.enter();
        assert_eq!(self.page, page, "Enter");
    }
}

// Without the daemon.

fn laptop() -> Facts {
    let text = include_str!("../../probe/fixtures/laptop.json");
    let mut facts: Value = serde_json::from_str(text).unwrap();
    facts["live"] = json!({ "is_live": false, "live_image": "" });
    facts["offline"] = json!({ "stores": [], "images": ["ghcr.io/example/os:stable"] });
    facts["bootc_store"] = Value::Null;
    probe::parse(&facts.to_string()).unwrap()
}

fn regions() -> Regions {
    let list = |values: &[&str]| {
        values
            .iter()
            .map(|v| ((*v).into(), v.to_uppercase()))
            .collect()
    };
    Regions {
        lists: [
            list(&["en_US.UTF-8", "fr_FR.UTF-8"]),
            list(&["us", "fr", "de+neo"]),
            list(&["UTC", "Europe/Paris"]),
        ],
        current: ["en_US.UTF-8", "us", "UTC"].map(Into::into),
    }
}

/// The deprecated command on a system that isn't live.
fn legacy() -> Wizard {
    let catalog = include_str!("../../walkthrough/capture-catalog.json");
    let catalog = image_catalog::parse_manifest(catalog).unwrap();
    let mut system = System::new(Map::new(), brand(), laptop(), catalog);
    system.regions = regions();
    system.demo = true;
    Wizard::new(system, Desktop::default())
}

#[test]
fn a_secret_is_rated_by_its_length_and_its_kinds_of_character() {
    use crate::pages::strength;
    let levels = [
        ("", None),
        // Too short to be taken at all: the field says so, and nothing rates it.
        ("Ab1!", None),
        ("Abcde1!", None),
        ("abcdefghijklmnop", Some(words::STRENGTH_WEAK)),
        ("123456789012", Some(words::STRENGTH_WEAK)),
        ("correct horse", Some(words::STRENGTH_FAIR)),
        ("Abcdefg1234", Some(words::STRENGTH_FAIR)),
        ("Abcdefg12345", Some(words::STRENGTH_STRONG)),
        ("abcdefgh 123", Some(words::STRENGTH_STRONG)),
        // Characters are counted, not bytes.
        ("Äbcdefg123é", Some(words::STRENGTH_FAIR)),
    ];
    for (secret, level) in levels {
        assert_eq!(strength(secret), level, "{secret}");
    }
}

#[test]
fn the_strength_is_shown_and_never_holds_up_next() {
    let mut w = legacy();
    w.go_to(Page::Encryption);
    w.pick("encryption", "luks-passphrase");
    assert!(!notices(&w.screen()).contains(words::STRENGTH_WEAK));
    for (page, field) in [
        (Page::Encryption, "passphrase"),
        (Page::Account, "password"),
    ] {
        assert_eq!(w.page, page);
        if page == Page::Account {
            w.write("fullname", "Jo Fisher");
        }
        w.type_twice(field, "abcdefgh");
        let screen = w.screen();
        judge(&screen);
        // The line comes right after the fields of the secret.
        let mut blocks = screen.blocks.iter();
        let found = blocks.find(|b| {
            matches!(b, Block::Fields(fields) if fields.last().is_some_and(|f| f.id.ends_with("-again")))
        });
        assert!(found.is_some(), "{field}");
        assert!(matches!(blocks.next(),
            Some(Block::Notice(_, line)) if line == words::STRENGTH_WEAK));
        // The other fields are still written to.
        w.write("hostname", "box");
        w.go("next");
    }
    assert_eq!(w.field("hostname"), "box");
}

#[test]
fn the_passphrase_asked_after_the_install_has_a_strength_line() {
    let mut w = legacy();
    w.page = Page::Passphrase;
    w.type_twice("passphrase", "abcdefgh");
    let screen = w.screen();
    judge(&screen);
    assert!(matches!(screen.blocks.get(1),
        Some(Block::Notice(_, line)) if line == words::STRENGTH_WEAK));
    assert!(w.can_continue());
}

#[test]
fn typing_a_password_does_not_move_fields_to_another_block() {
    fn ids(w: &Wizard) -> Vec<Vec<&'static str>> {
        let blocks = w.screen().blocks;
        let fields = blocks.iter().filter_map(|block| match block {
            Block::Fields(fields) => Some(fields.iter().map(|f| f.id).collect()),
            _ => None,
        });
        fields.collect()
    }
    let mut w = legacy();
    w.go_to(Page::Account);
    let size = |w: &Wizard| w.screen().blocks_without_advice().count();
    let (empty, blocks) = (ids(&w), size(&w));
    for typed in ["a", "abcdefgh"] {
        w.write("password", typed);
        assert_eq!(ids(&w), empty, "{typed}");
        assert_eq!(size(&w), blocks, "{typed}");
    }
}

#[test]
fn only_a_desktop_that_has_the_phone_form_offers_it() {
    for phone in [false, true] {
        let desktop = Desktop {
            phone,
            ..Desktop::default()
        };
        let screen = preview::open("account", desktop).unwrap().screen();
        assert_eq!(has(&screen, "use-phone"), phone);
    }
}

#[test]
fn a_search_scrolls_to_what_it_found() {
    let mut w = legacy();
    w.go("next");
    w.effects();
    w.write("search-language", "fr");
    assert_eq!(w.effects(), [Effect::Scroll("language-fr_FR.UTF-8".into())]);
    w.write("search-language", "");
    assert_eq!(w.effects(), [Effect::Scroll("language-en_US.UTF-8".into())]);
    w.write("search-language", "no such language");
    assert_eq!(w.effects(), []);
}

#[test]
fn from_the_first_page_to_the_last() {
    let mut w = legacy();
    judge(&w.screen());
    assert_eq!(w.screen().title, "Welcome to Example OS");
    assert!(!has(&w.screen(), "back") && !has(&w.screen(), "close"));
    w.go("next");
    w.pick("language", "fr_FR.UTF-8");
    w.enter();
    assert_eq!(w.page, Page::Keyboard, "Enter goes on");
    w.pick("keyboard", "de+neo");
    w.go("next");
    w.write("search-timezone", "paris");
    assert_eq!(choices(&w.screen(), "timezone").unwrap().rows.len(), 1);
    w.pick("timezone", "UTC");
    assert_eq!(w.picked[2], "UTC", "it isn't listed, and was picked before");
    w.pick("timezone", "Europe/Paris");
    w.go("next");
    let picked = choices(&w.screen(), "image").unwrap().current.clone();
    assert_eq!(picked.as_deref(), Some("ghcr.io/example/os:stable"));
    w.go("next");
    // There are several, so that the user has to say which.
    assert_eq!(w.page, Page::Disk);
    w.try_all_ways_past(Page::Disk);
    w.pick("disk", "/dev/mmcblk0");
    assert_eq!(w.disk, None, "it is too small");
    w.pick("disk", NVME);
    w.go("next");
    w.pick("encryption", "luks-passphrase");
    w.try_all_ways_past(Page::Encryption);
    w.type_twice("passphrase", "short");
    w.try_all_ways_past(Page::Encryption);
    w.type_twice("passphrase", "correct horse");
    w.write("passphrase-again", "correct house");
    assert!(w.screen().all_blocks().iter().any(|b| matches!(b,
        Block::Fields(fields) if !fields[1].problem.is_empty())));
    w.try_all_ways_past(Page::Encryption);
    w.write("passphrase-again", "correct horse");
    w.go("next");
    w.try_all_ways_past(Page::Account);
    w.write("fullname", "Jo Fisher");
    assert_eq!(w.field("username"), "jo");
    w.write("username", "fisher");
    w.write("fullname", "Joan Fisher");
    assert_eq!(w.field("username"), "fisher", "a typed one stays");
    w.type_twice("password", "correct horse");
    w.write("hostname", "box");
    w.go("next");

    let recipe = w.system.build(&w.choices()).unwrap();
    assert_eq!(recipe["disk"], NVME);
    assert_eq!(recipe["image"], "ghcr.io/example/os:stable");
    assert_eq!(recipe["filesystem"], "btrfs");
    assert_eq!(recipe["encryption"]["passphrase"], "correct horse");
    assert_eq!(recipe["user"]["username"], "fisher");
    assert_eq!(recipe["hostname"], "box");
    assert_eq!(recipe["locale"], "fr_FR.UTF-8");
    assert_eq!(
        recipe["keyboard"],
        json!({ "layout": "de", "variant": "neo" })
    );
    assert_eq!(recipe["timezone"], "Europe/Paris");
    assert!(recipe.get("additionalImageStores").is_none());

    // Nobody knows what is on the disk, so it is asked.
    assert!(w.dialog().is_some(), "nothing is asked");
    w.enter();
    assert_eq!(w.page, Page::Account, "Enter erases nothing");
    assert!(w.dialog().unwrap().line.contains("WD_BLACK"));
    w.go("dialog-back");
    assert_eq!(w.page, Page::Account);
    w.go("next");
    w.escape();
    assert!(w.dialog().is_none() && w.page == Page::Account);
    w.go("next");
    w.effects();
    w.go("erase");
    // The demo is over at once here. A passphrase has no key from this backend.
    assert_eq!(w.page, Page::Done);
    let effects = w.effects();
    assert_eq!(effects[0], Effect::Blur);
    let title = "Example OS is installed";
    assert_eq!(effects.last(), Some(&Effect::Say(title.into())));
    assert_eq!(w.screen().title, title);
    assert!(has(&w.screen(), "restart") && !has(&w.screen(), "try-again"));
    assert_eq!(w.field("password"), "", "it is of no use any more");
    w.enter();
    w.go("close");
    assert_eq!(w.effects(), [Effect::Close]);
}

#[test]
fn back_goes_the_same_way() {
    let mut w = legacy();
    let mut way = w.go_to(Page::Disk);
    while w.page != Page::Welcome {
        assert_eq!(way.pop(), Some(w.page));
        w.go("back");
    }
}

#[test]
fn only_a_tpm_alone_has_a_key_from_the_command() {
    let mut w = legacy();
    w.system.facts.tpm_usable = true;
    w.go_to(Page::Encryption);
    w.pick("encryption", "tpm2-luks");
    w.go_to_question();
    w.go("erase");
    assert_eq!(w.page, Page::Recovery);
    w.try_all_ways_past(Page::Recovery);
    let shown = format!("{:?}", w.screen());
    assert!(shown.contains(crate::install::EXAMPLE_KEY));
    w.go("copy-key");
    let copied = w.effects();
    let secret = |e: &Effect| matches!(e, Effect::CopySecret(_, stays) if stays.as_secs() == 120);
    assert!(copied.iter().any(secret), "{copied:?}");
    assert!(!w.may_close(), "the key can't be shown again");
    w.go("dialog-back");
    w.toggle("key-saved", true);
    w.go("next");
    assert_eq!(w.page, Page::Done);
    assert!(w.may_close());
}

#[test]
fn another_encryption_forgets_the_passphrase() {
    let mut w = legacy();
    w.go_to(Page::Encryption);
    w.pick("encryption", "luks-passphrase");
    w.type_twice("passphrase", "correct horse");
    w.pick("encryption", "none");
    assert_eq!(w.choices().passphrase, "");
}

#[test]
fn an_image_that_is_not_listed_is_typed() {
    let mut w = legacy();
    w.go_to(Page::Image);
    w.pick("image", "other");
    w.try_all_ways_past(Page::Image);
    w.write("image-url", " example.org/own:1 ");
    w.go("next");
    assert_eq!(w.system.source(&w.choices()).install, "example.org/own:1");
}

#[test]
fn a_download_needs_the_network() {
    let mut w = legacy();
    w.system.demo = false;
    assert!(!w.way().contains(&Page::Network), "the image is here");
    w.system.facts.offline_images.clear();
    assert!(w.way().contains(&Page::Network));
}

#[test]
fn an_install_that_was_stopped_can_be_tried_again() {
    let mut w = preview::open("cancelled", Desktop::default()).unwrap();
    assert_eq!(w.screen().title, "Installation cancelled");
    w.go("try-again");
    assert_eq!(w.page, Page::Disk, "what is on it is another now");
}

#[test]
fn gates_open_in_their_order() {
    let mut w = legacy();
    w.system.facts.unmet = vec!["ram".into(), "uefi".into()];
    w.gate = Some(GateKind::Ram);
    judge(&w.screen());
    w.press("next");
    assert_eq!(w.page, Page::Welcome);
    w.go("continue-anyway");
    assert_eq!(w.gate, Some(GateKind::Unsupported));
    assert!(!has(&w.screen(), "continue-anyway") && has(&w.screen(), "power-off"));
}

#[test]
fn every_picture_is_a_page_by_the_rules() {
    for name in preview::NAMES {
        let mut w = preview::open(name, Desktop::default()).unwrap();
        w.system.brand = brand();
        for id in ["details", "advanced"] {
            w.toggle(id, false);
        }
        judge(&w.screen());
        if let Some(dialog) = w.dialog() {
            judge(&dialog);
        }
    }
    assert!(preview::open("nothing", Desktop::default()).is_none());
}

#[test]
fn terms_have_to_be_accepted() {
    let mut w = preview::open("eula", Desktop::default()).unwrap();
    w.toggle("accept", false);
    w.try_all_ways_past(Page::Terms);
    w.system.agreement = Some(Vec::new());
    w.toggle("accept", true);
    w.accepted = true;
    w.try_all_ways_past(Page::Terms);
}

#[test]
fn a_product_says_it_its_own_way() {
    let file = json!({ "name": "Hat", "copy": {
        "done_title": "Hat on!", "confirm_button": "Go", "welcome_button": "Start",
    } });
    let mut w = legacy();
    w.system.brand = branding::from_sources(file.as_object(), None, "");
    assert_eq!(w.screen().buttons.last().unwrap().words, "Start");
    while !w.begins_next() {
        let next = w.way().into_iter().find(|page| *page > w.page);
        w.go_to(next.unwrap());
    }
    w.write("fullname", "Jo Fisher");
    w.type_twice("password", "correct horse");
    assert_eq!(w.screen().buttons.last().unwrap().words, "Go");
    w.go("next");
    w.go("erase");
    assert_eq!(w.screen().title, "Hat on!");
}

// With the daemon.

/// The sockets are of the whole process, so one test at a time has them.
struct Daemon {
    folder: tempfile::TempDir,
    mock: Option<Child>,
    _alone: MutexGuard<'static, ()>,
}

impl Drop for Daemon {
    fn drop(&mut self) {
        self.stop_mock();
        *test_seam::SOCKET_DIR.lock().unwrap() = None;
    }
}

impl Daemon {
    /// Ends the mock and frees its socket, for another daemon to take over.
    fn stop_mock(&mut self) {
        if let Some(mut mock) = self.mock.take() {
            let _ = mock.kill();
            let _ = mock.wait();
            let _ = std::fs::remove_file(self.folder.path().join("io.tunaos.Fisherman"));
        }
    }

    fn new() -> Self {
        static ONE: Mutex<()> = Mutex::new(());
        let alone = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().display().to_string();
        *test_seam::SOCKET_DIR.lock().unwrap() = Some(path);
        Self {
            folder,
            mock: None,
            _alone: alone,
        }
    }

    fn mock(scenario: &str) -> Option<Self> {
        let left_out = |why: String| {
            let required = std::env::var_os("FISHERMAND_REQUIRED").is_some();
            assert!(!required, "FISHERMAND_REQUIRED is set, but {why}");
            eprintln!("left out: {why}");
        };
        let Some(binary) = std::env::var_os("FISHERMAND_BIN") else {
            left_out("FISHERMAND_BIN names no fishermand".into());
            return None;
        };
        let known = Command::new(&binary).arg("--list-scenarios").output();
        let known = known.expect("FISHERMAND_BIN can be run").stdout;
        let known = String::from_utf8_lossy(&known).into_owned();
        if !known
            .lines()
            .any(|l| l.split_whitespace().next() == Some(scenario))
        {
            left_out(format!("this fishermand has no {scenario}"));
            return None;
        }
        let mut daemon = Self::new();
        let mock = Command::new(binary)
            .args(["--mock", "--scenario", scenario, "--socket-dir"])
            .arg(daemon.folder.path())
            .stderr(Stdio::null())
            .spawn();
        daemon.mock = Some(mock.unwrap());
        let socket = daemon.folder.path().join("io.tunaos.Fisherman");
        until("the mock listens", || socket.exists());
        Some(daemon)
    }

    fn wizard(&self) -> Wizard {
        let facts = system::probe_daemon().unwrap();
        let mut system = System::new(Map::new(), brand(), facts, Default::default());
        system.daemon = true;
        system.regions = regions();
        Wizard::new(system, Desktop::default())
    }
}

fn until(what: &str, mut done: impl FnMut() -> bool) {
    let started = Instant::now();
    while !done() {
        assert!(started.elapsed() < Duration::from_secs(20), "{what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Goes from the first page through the install.
fn install(w: &mut Wizard) -> Vec<Page> {
    let way = w.go_to_question();
    w.say_yes();
    way
}

fn save_key(w: &mut Wizard) {
    assert_eq!(w.page, Page::Recovery, "{}", w.run.text);
    w.try_all_ways_past(Page::Recovery);
    assert!(!w.run.text.contains(&w.key.key), "the key is in the log");
    w.toggle("key-saved", true);
    w.go("next");
}

#[test]
fn the_daemon_installs() {
    let Some(daemon) = Daemon::mock("happy") else {
        return;
    };
    let mut w = daemon.wizard();
    let way = install(&mut w);
    let want = [
        Page::Welcome,
        Page::Language,
        Page::Keyboard,
        Page::Timezone,
        Page::Disk,
        Page::Account,
    ];
    assert_eq!(
        way, want,
        "a TPM leaves nothing to choose, and the disk is empty"
    );
    save_key(&mut w);
    assert_eq!(w.outcome(), Some(Outcome::Succeeded));
    assert_eq!(w.screen().title, "Example OS is installed");
    w.go("restart");
    assert_eq!(notices(&w.screen()), "");
}

#[test]
fn without_a_tpm_the_passphrase_comes_after_the_install() {
    let Some(daemon) = Daemon::mock("no-tpm") else {
        return;
    };
    let mut w = daemon.wizard();
    let way = install(&mut w);
    assert!(!way.contains(&Page::Encryption));
    assert_eq!(w.page, Page::Passphrase, "{}", w.run.text);
    w.try_all_ways_past(Page::Passphrase);
    w.type_twice("passphrase", "short");
    w.try_all_ways_past(Page::Passphrase);
    assert!(!w.may_close(), "nothing would open the disk");
    w.go("dialog-back");
    w.type_twice("passphrase", "correct horse");
    w.go("next");
    save_key(&mut w);
    assert_eq!(w.page, Page::Done);
}

#[test]
fn what_is_on_the_disk_stays_unless_someone_says_so() {
    let Some(daemon) = Daemon::mock("existing-data") else {
        return;
    };
    let mut w = daemon.wizard();
    w.go_to(Page::Existing);
    let screen = w.screen();
    let rows = choices(&screen, "existing").unwrap();
    assert_eq!(
        (rows.rows[0].id.as_str(), rows.current.as_deref()),
        ("keep", Some("keep"))
    );
    assert!(rows.rows[0].detail.contains("Windows"));
    w.go_to_question();
    assert_eq!(w.mode, InstallMode::FreeSpace);
    let asked = w.dialog().unwrap();
    assert!(!asked.line.contains("deleted"), "{}", asked.line);
    assert!(has(&asked, "install") && !has(&asked, "erase"));
    w.enter();
    assert!(w.dialog().is_some(), "Enter installs nothing");
    w.go("dialog-back");
    while w.page != Page::Existing {
        w.go("back");
    }
    w.pick("existing", "erase");
    w.go_to_question();
    assert!(w.dialog().unwrap().line.contains("deleted"));
    w.go("dialog-back");
    // Another disk, and back: the answer was about the one before.
    w.go("back");
    while w.page != Page::Disk {
        w.go("back");
    }
    w.pick("disk", "/dev/sdb");
    assert_eq!(w.disk.as_deref(), Some(NVME), "it is too small");
    w.pick("disk", "/dev/sdc");
    assert_eq!(
        w.mode,
        InstallMode::Erase,
        "its table has no room for another system"
    );
    w.pick("disk", NVME);
    assert_eq!(w.mode, InstallMode::FreeSpace);
    install(&mut w);
    save_key(&mut w);
    assert_eq!(w.page, Page::Done);
}

#[test]
fn a_full_disk_is_only_erased_on_purpose() {
    let Some(daemon) = Daemon::mock("tight-space") else {
        return;
    };
    let mut w = daemon.wizard();
    let way = w.go_to_question();
    assert!(!way.contains(&Page::Existing));
    assert!(w.dialog().unwrap().title.contains("Erase"));
}

#[test]
fn a_failed_install_says_what_became_of_the_disk() {
    for scenario in ["device-lost", "repart-error"] {
        let Some(daemon) = Daemon::mock(scenario) else {
            return;
        };
        let mut w = daemon.wizard();
        install(&mut w);
        assert_eq!(w.outcome(), Some(Outcome::Failed), "{scenario}");
        let screen = w.screen();
        assert!(screen.line.contains("unfinished"), "{}", screen.line);
        assert!(!notices(&screen).is_empty() && !has(&screen, "restart"));
        // The page says it in our words, and the log keeps the daemon's.
        let (said, log) = match scenario {
            "device-lost" => ("The disk went away", "disappeared"),
            _ => ("could not be partitioned", "repart"),
        };
        assert!(notices(&screen).contains(said), "{}", notices(&screen));
        assert!(w.run.text.contains(log), "{}", w.run.text);
        w.go("try-again");
        assert_eq!(w.page, Page::Disk);
    }
}

#[test]
fn a_move_that_broke_off_needs_the_medium_again() {
    // The pinned daemon moves the system, but has no scenario in which that fails.
    let Some(mut daemon) = Daemon::mock("handoff-migrate") else {
        return;
    };
    let mut w = daemon.wizard();
    daemon.stop_mock();
    fake_daemon(daemon.folder.path(), || {
        json!({
            "event": "failed", "stepId": "install_os",
            "reason": "migrate_failed", "nextAction": "restart_medium",
        })
    });
    install(&mut w);
    assert_eq!(w.outcome(), Some(Outcome::Failed));
    let screen = w.screen();
    assert!(
        screen.line.contains("USB stick or disc is unchanged"),
        "{}",
        screen.line
    );
    let buttons: Vec<_> = screen.all_buttons().iter().map(|b| b.id).collect();
    assert_eq!(buttons, ["restart", "copy-log"], "trying again can't work");
    w.enter();
    w.press("try-again");
    assert_eq!(w.page, Page::Done);
    w.go("restart");
    assert_eq!(w.page, Page::Done);
}

#[test]
fn what_a_daemon_says_that_is_not_known_here_is_safe() {
    let mut w = preview::open("install", Desktop::default()).unwrap();
    w.hear_daemon(&json!({ "event": "someday", "stepId": "new" }));
    assert_eq!(w.page, Page::Progress);
    w.hear_daemon(&json!({
        "event": "failed", "stepId": "partition", "reason": "someday", "nextAction": "dance",
    }));
    let screen = w.screen();
    judge(&screen);
    assert!(has(&screen, "try-again") && !has(&screen, "restart"));
    // Each of the two names is enough.
    for event in [
        json!({ "event": "failed", "reason": "migrate_failed" }),
        json!({ "event": "failed", "reason": "someday", "nextAction": "restart_medium" }),
    ] {
        let mut w = preview::open("install", Desktop::default()).unwrap();
        w.hear_daemon(&event);
        assert!(
            has(&w.screen(), "restart") && !has(&w.screen(), "try-again"),
            "{event}"
        );
    }
}

#[test]
fn the_key_of_the_install_is_shown_and_not_made_again() {
    const KEY: &str = "cbdefghi-jklnrtuv-cbdefghi-jklnrtuv-cbdefghi-jklnrtuv-cbdefghi-jklnrtuv";
    let mut w = preview::open("install", Desktop::default()).unwrap();
    w.system.daemon = true;
    w.system.demo = false;
    w.encryption = "tpm2-luks".into();
    w.hear_daemon(&json!({
        "event": "complete", "overallPct": 100,
        "recoveryKey": KEY, "luksNode": "/dev/nvme0n1p3",
    }));
    assert_eq!(w.page, Page::Recovery);
    // No daemon runs here: a call to one would leave the page busy or with a problem.
    assert_eq!(
        (w.key.key.as_str(), w.key.busy, w.key.problem),
        (KEY, "", "")
    );
    assert!(!w.run.text.contains(KEY), "the key is in the log");
    w.toggle("key-saved", true);
    w.press("next");
    assert_eq!((w.page, w.key.problem), (Page::Done, ""));
}

#[test]
fn the_key_page_stays_until_the_key_is_on_the_disk() {
    let Some(daemon) = Daemon::mock("enroll-error") else {
        return;
    };
    let mut w = daemon.wizard();
    install(&mut w);
    // As with a daemon that leaves the key to the page.
    w.run.progress.recovery_key.clear();
    w.make_key();
    save_key(&mut w);
    assert_eq!(w.page, Page::Recovery);
    assert!(notices(&w.screen()).contains("could not be saved"));
    assert!(!w.may_close());
    judge(&w.dialog().unwrap());
    w.go("leave");
    assert_eq!(w.page, Page::Done, "the system is installed all the same");
    drop(daemon);

    let Some(daemon) = Daemon::mock("recovery-key-error") else {
        return;
    };
    let mut w = daemon.wizard();
    install(&mut w);
    assert!(
        w.screen()
            .all_blocks()
            .iter()
            .all(|b| !matches!(b, Block::Key { .. }))
    );
    w.toggle("key-saved", true);
    w.try_all_ways_past(Page::Recovery);
    w.go("make-key");
    assert_eq!(w.page, Page::Recovery);
}

#[test]
fn a_session_that_moved_goes_on() {
    let Some(daemon) = Daemon::mock("handoff-migrate") else {
        return;
    };
    let mut w = daemon.wizard();
    install(&mut w);
    save_key(&mut w);
    let screen = w.screen();
    assert!(
        screen.line.contains("Take the USB stick or disc out"),
        "{}",
        screen.line
    );
    assert!(!has(&screen, "restart"));
    w.go("close");
    assert!(w.effects().contains(&Effect::Close));
}

#[test]
fn when_the_way_over_fails_a_restart_is_left() {
    for scenario in ["handoff-soft-reboot", "handoff-error"] {
        let Some(daemon) = Daemon::mock(scenario) else {
            return;
        };
        let mut w = daemon.wizard();
        install(&mut w);
        save_key(&mut w);
        assert!(has(&w.screen(), "restart"), "{scenario}");
        w.go("restart");
        assert_eq!(w.page, Page::Done);
        assert!(has(&w.screen(), "restart"), "{scenario}");
    }
}

#[test]
fn a_computer_without_disks_can_look_again() {
    let Some(daemon) = Daemon::mock("no-disks") else {
        return;
    };
    let mut w = daemon.wizard();
    w.show(Page::Disk);
    judge(&w.screen());
    w.try_all_ways_past(Page::Disk);
    w.go("rescan");
}

/// A wizard with a window, whose thread is this one.
fn with_window(daemon: &Daemon) -> (Wizard, Receiver<Job>) {
    // The log goes with the sockets. No other test reads the variable while this one runs.
    unsafe { std::env::set_var("XDG_STATE_HOME", daemon.folder.path()) };
    let mut w = daemon.wizard();
    // Nothing of this session is changed then.
    w.system.facts.is_live = false;
    let (send, jobs) = channel::<Job>();
    let send = Mutex::new(send);
    w.connect(Arc::new(move |job| {
        let _ = send.lock().unwrap().send(job);
    }));
    (w, jobs)
}

fn wait(w: &mut Wizard, jobs: &Receiver<Job>, what: &str, done: impl Fn(&Wizard) -> bool) {
    let started = Instant::now();
    while !done(w) {
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "{what}: {:?}",
            w.page
        );
        if let Ok(job) = jobs.recv_timeout(Duration::from_millis(100)) {
            job(w);
        }
    }
}

fn start_with_window(w: &mut Wizard, jobs: &Receiver<Job>) {
    w.go_to_question();
    wait(w, jobs, "it is checked and counts down", |w| {
        w.dialog().is_some_and(|d| d.buttons[1].enabled)
    });
    w.go("erase");
    assert_eq!(w.page, Page::Progress);
}

#[test]
fn an_install_can_be_stopped() {
    let Some(daemon) = Daemon::mock("cancel") else {
        return;
    };
    let (mut w, jobs) = with_window(&daemon);
    start_with_window(&mut w, &jobs);
    wait(&mut w, &jobs, "it holds", |w| {
        w.run.progress.step_id == "install_os"
    });
    assert!(!w.may_close());
    w.go("dialog-back");
    assert!(w.run.is_on());
    w.go("cancel");
    assert!(w.dialog().unwrap().line.contains("unfinished"));
    w.go("cancel-install");
    assert!(!has(&w.screen(), "cancel"), "once is enough");
    wait(&mut w, &jobs, "it stops", |w| w.page == Page::Done);
    assert_eq!(w.outcome(), Some(Outcome::Cancelled));
    judge(&w.screen());
    assert!(notices(&w.screen()).is_empty(), "nothing went wrong");
}

#[test]
fn the_erase_button_works_after_a_while() {
    let Some(daemon) = Daemon::mock("tight-space") else {
        return;
    };
    let (mut w, jobs) = with_window(&daemon);
    w.go_to_question();
    w.press("erase");
    assert_eq!(w.page, Page::Account, "it doesn't work yet");
    wait(&mut w, &jobs, "it counts down", |w| {
        w.dialog().is_some_and(|d| d.buttons[1].enabled)
    });
    w.go("erase");
    assert_eq!(w.page, Page::Progress);
}

/// A daemon that moves the running system: it can't be stopped, and an install ends with what
/// `end` says.
fn fake_daemon(folder: &Path, end: impl Fn() -> Value + Send + Sync + 'static) {
    let listener = UnixListener::bind(folder.join("io.tunaos.Fisherman")).unwrap();
    let end = Arc::new(end);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let (mut stream, end) = (stream.unwrap(), end.clone());
            std::thread::spawn(move || {
                let mut asked = BufReader::new(stream.try_clone().unwrap());
                let mut call = Vec::new();
                while asked.read_until(0, &mut call).is_ok_and(|n| n > 0) {
                    call.pop();
                    let asked: Value = serde_json::from_slice(&call).unwrap();
                    call.clear();
                    let mut say = |reply: Value| {
                        let _ = stream.write_all(format!("{reply}\0").as_bytes());
                    };
                    match asked["method"]
                        .as_str()
                        .unwrap()
                        .rsplit('.')
                        .next()
                        .unwrap()
                    {
                        "Install" => {
                            say(json!({ "continues": true, "parameters": {
                                "event": "step_started", "stepId": "install_os",
                                "stepIndex": 6, "totalSteps": 10, "overallPct": 40,
                            } }));
                            say(json!({ "parameters": end() }));
                        }
                        "Cancel" => say(json!({
                            "error": "io.tunaos.Fisherman.NotCancellable", "parameters": {},
                        })),
                        "Validate" => say(json!({ "parameters": { "valid": true, "errors": [] } })),
                        _ => say(json!({ "parameters": {} })),
                    }
                }
            });
        }
    });
}

#[test]
fn an_install_that_can_not_be_stopped_goes_on() {
    let daemon = Daemon::new();
    let (go, wait_for_go) = channel();
    let wait_for_go = Mutex::new(wait_for_go);
    fake_daemon(daemon.folder.path(), move || {
        let _ = wait_for_go.lock().unwrap().recv();
        json!({ "event": "complete" })
    });
    unsafe { std::env::set_var("XDG_STATE_HOME", daemon.folder.path()) };
    let mut w = preview::open("confirm", Desktop::default()).unwrap();
    w.system.demo = false;
    w.system.facts.is_live = false;
    let (send, jobs) = channel::<Job>();
    let send = Mutex::new(send);
    w.connect(Arc::new(move |job| {
        let _ = send.lock().unwrap().send(job);
    }));
    wait(&mut w, &jobs, "it is checked", |w| {
        w.dialog().is_some_and(|d| d.buttons[1].enabled)
    });
    w.say_yes();
    wait(&mut w, &jobs, "it moves", |w| {
        w.run.progress.step_id == "install_os"
    });
    w.go("cancel");
    w.go("cancel-install");
    wait(&mut w, &jobs, "the daemon says no", |w| w.run.unstoppable);
    assert_eq!((w.page, w.run.is_on()), (Page::Progress, true));
    let screen = w.screen();
    judge(&screen);
    assert!(!has(&screen, "cancel") && notices(&screen).contains("no longer be stopped"));
    assert!(!w.may_close());
    assert!(w.dialog().is_none(), "there is nothing to ask");
    go.send(()).unwrap();
    wait(&mut w, &jobs, "it ends", |w| w.page > Page::Progress);
    assert_eq!(w.outcome(), Some(Outcome::Succeeded));
}

#[test]
fn a_finished_recipe_is_installed_without_a_question() {
    let Some(daemon) = Daemon::mock("happy") else {
        return;
    };
    let file = daemon.folder.path().join("recipe.json");
    let recipe = json!({
        "disk": NVME, "filesystem": "btrfs", "distroID": "os", "hostname": "box",
        "encryption": { "type": "tpm2-luks" },
        "user": { "username": "jo", "password": "correct horse", "groups": ["wheel"] },
    });
    std::fs::write(&file, recipe.to_string()).unwrap();
    let mut w = daemon.wizard();
    w.autoinstall(file.to_str().unwrap());
    save_key(&mut w);
    assert_eq!(w.page, Page::Done);

    let mut wrong = recipe;
    wrong["hostname"] = json!("no good");
    std::fs::write(&file, wrong.to_string()).unwrap();
    let mut w = daemon.wizard();
    w.autoinstall(file.to_str().unwrap());
    assert_eq!(w.outcome(), Some(Outcome::Failed));
    assert!(w.screen().line.contains("not changed"));
}

#[test]
fn the_parts_of_the_install_are_the_ones_of_its_pages() {
    use std::cmp::Ordering::{Equal, Greater, Less};
    let phases = |page| preview::open(page, Desktop::default()).unwrap().phases();
    let at = |page| phases(page).iter().map(|p| p.at).collect::<Vec<_>>();
    assert_eq!(at("welcome"), [Equal, Greater, Greater, Greater, Greater]);
    assert_eq!(at("encryption"), [Less, Less, Equal, Greater, Greater]);
    assert_eq!(at("failed"), [Less, Less, Less, Less, Equal]);
    assert_eq!(phases("disk")[2].name, "Disk");
    assert!(phases("requirements-ram").is_empty());
}

// A daemon that says what a test wants. The mock's scenarios don't have these cases.

type Asked = Arc<Mutex<Vec<(String, Value)>>>;

fn disk(path: &str, table: bool) -> Value {
    json!({
        "path": path, "model": format!("Model {path}"), "vendor": "", "transport": "sata",
        "sizeBytes": 1u64 << 40, "sizeLabel": "1 TiB", "eligible": true,
        "freeBytes": 1u64 << 40, "minimalSizeBytes": 1u64 << 34,
        "existingData": {
            "hasPartitionTable": table, "partitionTableType": if table { "dos" } else { "" },
            "hasLuks": false, "partitions": [], "operatingSystems": [],
        },
    })
}

fn probe_of(disks: &[Value]) -> Value {
    json!({
        "protocolVersion": 1, "disks": disks, "tpm": { "usable": true },
        "live": { "isLive": true }, "handoff": { "mode": "reboot" },
    })
}

/// Answers as `answer` says, which gets the name of the method and a way to reply. What it
/// leaves is fine. Returns what was asked.
fn daemon_that(
    daemon: &Daemon,
    probe: Value,
    answer: impl Fn(&str, &mut dyn FnMut(Value)) -> bool + Send + Sync + 'static,
) -> Asked {
    let listener = UnixListener::bind(daemon.folder.path().join("io.tunaos.Fisherman")).unwrap();
    let asked = Asked::default();
    let (all, answer) = (asked.clone(), Arc::new(answer));
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let (all, answer, probe) = (all.clone(), answer.clone(), probe.clone());
            std::thread::spawn(move || {
                let mut calls = BufReader::new(stream.try_clone().unwrap());
                let mut call = Vec::new();
                while calls.read_until(0, &mut call).is_ok_and(|n| n > 0) {
                    call.pop();
                    let asked: Value = serde_json::from_slice(&call).unwrap();
                    call.clear();
                    let method = asked["method"].as_str().unwrap();
                    let method = method.rsplit('.').next().unwrap();
                    let mut say = |reply: Value| {
                        let _ = stream.write_all(format!("{reply}\0").as_bytes());
                    };
                    let known = (method.to_owned(), asked["parameters"].clone());
                    all.lock().unwrap().push(known);
                    if answer(method, &mut say) {
                        continue;
                    }
                    say(json!({ "parameters": match method {
                        "Probe" => probe.clone(),
                        "Validate" => json!({ "valid": true, "errors": [] }),
                        _ => json!({ "configured": true, "errors": [] }),
                    } }));
                }
            });
        }
    });
    asked
}

fn times(asked: &Asked, method: &str) -> usize {
    let asked = asked.lock().unwrap();
    asked.iter().filter(|(name, _)| name == method).count()
}

#[test]
fn a_disk_that_looks_empty_is_only_erased_on_purpose() {
    // What fishermand says about a filesystem on the whole disk, too.
    let daemon = Daemon::new();
    let asked = daemon_that(&daemon, probe_of(&[disk("/dev/sda", false)]), |_, _| false);
    let mut w = daemon.wizard();
    w.go_to_question();
    let screen = w.dialog().unwrap();
    assert!(screen.line.contains("deleted"), "{}", screen.line);
    assert_eq!(screen.buttons.last().unwrap().kind, Kind::Destructive);
    assert!(screen.title.contains("Erase"));
    assert_eq!(times(&asked, "Install"), 0);
}

/// Stops an install that the daemon still checks. `early` is when it answers the first Cancel:
/// before it says that it began, or after.
fn stop_before_it_begins(early: bool) {
    let daemon = Daemon::new();
    let (answered, first) = channel::<()>();
    let (begin, began) = channel::<()>();
    let (stop, stopped) = channel::<()>();
    let cancels = Mutex::new(0);
    let [answered, begin, stop] = [answered, begin, stop].map(Mutex::new);
    let [first, began, stopped] = [first, began, stopped].map(Mutex::new);
    let next = |of: &Mutex<Receiver<()>>| {
        let left = Duration::from_secs(20);
        of.lock().unwrap().recv_timeout(left).is_ok()
    };
    let asked = daemon_that(
        &daemon,
        probe_of(&[disk("/dev/sda", true)]),
        move |method, say| {
            match method {
                "Install" => {
                    next(&first);
                    say(json!({ "continues": true, "parameters": {
                        "event": "step_started", "stepId": "validate_device",
                        "stepIndex": 1, "totalSteps": 10,
                    } }));
                    let _ = begin.lock().unwrap().send(());
                    let end = if next(&stopped) {
                        "cancelled"
                    } else {
                        "complete"
                    };
                    say(json!({ "parameters": { "event": end } }));
                }
                "Cancel" => {
                    let mut cancels = cancels.lock().unwrap();
                    *cancels += 1;
                    let idle = *cancels == 1;
                    if idle && !early {
                        let _ = answered.lock().unwrap().send(());
                        next(&began);
                        // The window hears it first.
                        std::thread::sleep(Duration::from_millis(300));
                    }
                    say(json!({ "parameters": { "wasInstalling": !idle } }));
                    if idle && early {
                        std::thread::sleep(Duration::from_millis(300));
                        let _ = answered.lock().unwrap().send(());
                    }
                    if !idle {
                        let _ = stop.lock().unwrap().send(());
                    }
                }
                _ => return false,
            }
            true
        },
    );
    let (mut w, jobs) = with_window(&daemon);
    start_with_window(&mut w, &jobs);
    w.go("cancel");
    w.go("cancel-install");
    wait(&mut w, &jobs, "it ends", |w| w.page > Page::Progress);
    assert_eq!(w.outcome(), Some(Outcome::Cancelled), "early: {early}");
    assert_eq!(times(&asked, "Cancel"), 2);
}

#[test]
fn an_install_is_stopped_before_it_begins() {
    stop_before_it_begins(true);
    stop_before_it_begins(false);
}

#[test]
fn a_disk_is_only_chosen_from_the_new_list() {
    let daemon = Daemon::new();
    // The one that failed is gone when it looks again.
    let (gone, there) = (disk("/dev/sda", true), disk("/dev/sdb", true));
    let probes = Mutex::new(vec![
        probe_of(std::slice::from_ref(&there)),
        probe_of(&[gone, there]),
    ]);
    daemon_that(&daemon, Value::Null, move |method, say| {
        let probe = (method == "Probe").then(|| probes.lock().unwrap().pop());
        let Some(probe) = probe else { return false };
        say(json!({ "parameters": probe.expect("it looks once more, not twice") }));
        true
    });
    let (mut w, jobs) = with_window(&daemon);
    w.go_to(Page::Disk);
    w.pick("disk", "/dev/sda");
    assert!(w.can_continue());
    w.rescan();
    let answer = jobs.recv_timeout(Duration::from_secs(20)).unwrap();
    for _ in 0..2 {
        let screen = w.screen();
        judge(&screen);
        assert!(notices(&screen).contains("Looking for disks"));
        assert!(choices(&screen, "disk").is_none());
        w.pick("disk", "/dev/sda");
        w.press("next");
        w.enter();
        assert_eq!((w.page, w.disk.as_deref()), (Page::Disk, None));
        // Nor on another visit.
        w.rescan();
        w.go("back");
        w.go("next");
    }
    answer(&mut w);
    assert_eq!(w.disk.as_deref(), Some("/dev/sdb"));
    assert!(w.can_continue() && choices(&w.screen(), "disk").is_some());
}

#[test]
fn automatic_login_can_be_turned_off_again() {
    let daemon = Daemon::new();
    let asked = daemon_that(
        &daemon,
        probe_of(&[disk("/dev/sda", true)]),
        |method, say| {
            if method == "Install" {
                say(json!({ "parameters": {
                    "event": "failed", "stepId": "partition", "reason": "x", "message": "x",
                } }));
            }
            method == "Install"
        },
    );
    let mut w = daemon.wizard();
    for on in [true, false] {
        w.go_to(Page::Account);
        w.toggle("autologin", on);
        install(&mut w);
        assert_eq!(w.outcome(), Some(Outcome::Failed));
        w.go("try-again");
    }
    let asked = asked.lock().unwrap();
    let sent: Vec<_> = asked
        .iter()
        .filter(|(method, target)| method == "ConfigureTarget" && target["user"].is_object())
        .map(|(_, target)| target["autologin"].clone())
        .collect();
    assert_eq!(sent, [json!(true), json!(false)]);
}

#[test]
fn the_new_system_gets_the_screen_reader_and_the_size() {
    let daemon = Daemon::new();
    let asked = daemon_that(
        &daemon,
        probe_of(&[disk("/dev/sda", true)]),
        |method, say| {
            if method == "Install" {
                say(json!({ "parameters": {
                    "event": "failed", "stepId": "partition", "reason": "x", "message": "x",
                } }));
            }
            method == "Install"
        },
    );
    let mut w = daemon.wizard();
    // Nobody tried it on a desktop that doesn't say how.
    assert!(!has(&w.screen(), "accessibility"));
    w.desktop.screen_reader = ScreenReader::Setting;
    w.go("accessibility");
    assert!(choices(&w.dialog().unwrap(), "scale").is_none());
    w.go("dialog-back");
    install(&mut w);
    w.go("try-again");
    w.desktop.scales = true;
    w.page = Page::Welcome;
    w.go("accessibility");
    w.toggle("screen-reader", true);
    w.pick("scale", "150");
    let shown = w.dialog().unwrap();
    assert_eq!(switch(&shown, "screen-reader"), Some(true));
    let scale = choices(&shown, "scale").unwrap().current.clone();
    assert_eq!(scale.as_deref(), Some("150"));
    w.go("dialog-back");
    install(&mut w);
    w.go("try-again");
    // The daemon keeps what it heard, so it hears that the reader is off again.
    w.page = Page::Welcome;
    w.go("accessibility");
    w.toggle("screen-reader", false);
    w.go("dialog-back");
    install(&mut w);
    let asked = asked.lock().unwrap();
    let sent: Vec<_> = asked
        .iter()
        // The checks of single fields ask it too, and say nothing about the login.
        .filter(|(method, target)| method == "ConfigureTarget" && !target["autologin"].is_null())
        .map(|(_, target)| target["accessibility"].clone())
        .collect();
    let told = |on| json!({ "screenReader": on, "scalePercent": 150 });
    assert_eq!(sent, [Value::Null, told(true), told(false)]);
}

#[test]
fn accessibility_is_for_a_live_session_with_the_daemon() {
    let desktop = Desktop {
        screen_reader: ScreenReader::Status,
        ..Desktop::default()
    };
    let mut w = Wizard::new(preview::system(brand()), desktop);
    assert!(has(&w.screen(), "accessibility"));
    w.system.facts.is_live = false;
    assert!(!has(&w.screen(), "accessibility"));
    w.system.facts.is_live = true;
    w.system.daemon = false;
    assert!(!has(&w.screen(), "accessibility"));
}

#[test]
fn the_details_of_the_question_say_what_is_on_the_disk() {
    let w = preview::open("confirm", Desktop::default()).unwrap();
    let facts = summary(&w.dialog().unwrap());
    let now = facts.iter().find(|(name, _)| name == words::FACT_NOW);
    let now = now.map(|(_, value)| value.as_str());
    assert_eq!(
        now,
        Some("Boot 256 MiB · Windows 518 GiB · Free space 412 GiB")
    );
}

#[test]
fn what_only_looks_again_has_not_the_picture_of_a_restart() {
    let buttons = [
        ("network", "recheck"),
        ("no-disk", "rescan"),
        ("cancelled", "try-again"),
        ("failed", "try-again"),
    ];
    for (page, id) in buttons {
        let screen = preview::open(page, Desktop::default()).unwrap().screen();
        let button = screen.all_buttons().into_iter().find(|b| b.id == id);
        let icon = button.and_then(|b| b.icon).expect(id);
        assert_ne!(icon.names()[0], "system-reboot", "{id} on {page}");
    }
}

/// The disk page of a computer whose disks are these, as fishermand reports them.
fn disk_page(disks: Value) -> Screen {
    let probe = json!({ "protocolVersion": 1, "disks": disks });
    let mut system = preview::system(brand());
    system.facts = bootc_shared::fishermand::daemon_probe_to_facts(&probe, &Value::Null).unwrap();
    let mut wizard = Wizard::new(system, Desktop::default());
    wizard.show(Page::Disk);
    let screen = wizard.screen();
    judge(&screen);
    screen
}

#[test]
fn no_disk_found_names_the_smallest_size_that_the_daemon_has() {
    for reason in ["live_medium", "read_only", "too_small"] {
        let screen = disk_page(json!([{
            "path": "/dev/sda", "sizeBytes": 8_u64 << 30, "eligible": false,
            "excludedReason": reason, "minimalSizeBytes": 20_u64 << 30,
        }]));
        assert_eq!(screen.title, "No disk found", "{reason}");
        assert!(screen.line.contains("at least 20"), "{}", screen.line);
        assert!(!screen.line.contains("50"), "{}", screen.line);
    }
    assert!(disk_page(json!([])).line.contains("at least 50 GiB"));
}

#[test]
fn a_disk_without_a_size_of_its_own_needs_what_the_others_need() {
    let screen = disk_page(json!([
        { "path": "/dev/sda", "eligible": false, "excludedReason": "live_medium",
          "minimalSizeBytes": 20_u64 << 30 },
        { "path": "/dev/sdb", "eligible": false, "excludedReason": "too_small" },
    ]));
    assert!(screen.line.contains("at least 20"), "{}", screen.line);
    let rows = format!("{:?}", screen.blocks);
    assert!(rows.contains("needs at least 20"), "{rows}");
}

#[test]
fn a_picture_of_a_list_is_scrolled_to_what_is_chosen() {
    let cases = [
        ("language", "language-en_US.UTF-8"),
        ("keyboard", "keyboard-us"),
        ("timezone", "timezone-Europe/London"),
    ];
    for (name, row) in cases {
        let mut wizard = preview::open(name, Desktop::default()).unwrap();
        assert_eq!(wizard.effects()[0], Effect::Scroll(row.into()), "{name}");
    }
}

#[test]
fn another_install_leaves_the_disk_unknown() {
    let daemon = Daemon::new();
    daemon_that(
        &daemon,
        probe_of(&[disk("/dev/sda", true)]),
        |method, say| {
            if method == "Install" {
                say(json!({ "error": "io.tunaos.Fisherman.InstallInProgress", "parameters": {} }));
            }
            method == "Install"
        },
    );
    let mut w = daemon.wizard();
    install(&mut w);
    assert_eq!(w.outcome(), Some(Outcome::Failed));
    let screen = w.screen();
    judge(&screen);
    assert!(!screen.line.contains("not changed"), "{}", screen.line);
    assert!(notices(&screen).contains("Another installation"));
}

#[test]
fn refused_choices_stop_the_install() {
    let daemon = Daemon::new();
    // The last page takes them, and the daemon refuses them at the install.
    let refuse = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let now = refuse.clone();
    let asked = daemon_that(
        &daemon,
        probe_of(&[disk("/dev/sda", true)]),
        move |method, say| {
            let refused =
                method == "ConfigureTarget" && now.load(std::sync::atomic::Ordering::SeqCst);
            if refused {
                say(json!({ "parameters": { "configured": false, "errors": [
                    { "field": "keymap", "code": "", "message": "keymap must look like us" },
                ] } }));
            }
            refused
        },
    );
    let mut w = daemon.wizard();
    w.go_to_question();
    refuse.store(true, std::sync::atomic::Ordering::SeqCst);
    w.go("erase");
    assert_eq!(times(&asked, "Install"), 0);
    assert_eq!(w.outcome(), Some(Outcome::Failed));
    assert!(
        w.run.text.contains("keymap must look like us"),
        "{}",
        w.run.text
    );
    assert!(w.screen().line.contains("not changed"));
}

#[test]
fn a_recipe_with_another_image_is_not_installed() {
    let daemon = Daemon::new();
    let mut probe = probe_of(&[disk("/dev/sda", true)]);
    probe["live"]["liveImage"] = json!("example.org/os:1");
    let asked = daemon_that(&daemon, probe, |_, _| false);
    let file = daemon.folder.path().join("recipe.json");
    let recipe = json!({ "disk": "/dev/sda", "image": "example.org/other:1" });
    std::fs::write(&file, recipe.to_string()).unwrap();
    let mut w = daemon.wizard();
    w.autoinstall(file.to_str().unwrap());
    assert_eq!(w.outcome(), Some(Outcome::Failed));
    assert_eq!(times(&asked, "Install"), 0);
    assert!(notices(&w.screen()).contains("image") || w.run.text.contains("image"));
    let same = json!({ "image": "containers-storage:example.org/os:1" });
    assert!(crate::autoinstall::installs(&same, "example.org/os:1"));
}

#[test]
fn a_computer_restarts_after_the_daemon_died() {
    let daemon = Daemon::new();
    let mut w = preview::open("failed", Desktop::default()).unwrap();
    w.system.demo = false;
    w.system.daemon = true;
    w.run.needs_medium = true;
    let before = crate::install::RESTARTS.load(std::sync::atomic::Ordering::SeqCst);
    w.go("restart");
    let after = crate::install::RESTARTS.load(std::sync::atomic::Ordering::SeqCst);
    assert_eq!(after, before + 1);
    assert!(!notices(&w.screen()).contains("could not"));
    drop(daemon);
}

// A second disk for /var.

const DATA: &str = "/dev/sda";
/// The default image of the catalog is a composefs one; this one is not.
const PLAIN: &str = "registry.example/os/capture-minimal:stable";
const SEALED: &str = "ghcr.io/example/os:stable";

/// On the disk page of the deprecated command, with the system disk chosen.
fn var_page(found: fn(&str) -> Option<bool>) -> Wizard {
    let mut w = legacy();
    w.system.has_filesystem = found;
    w.go_to(Page::Image);
    w.pick("image", PLAIN);
    w.go("next");
    w.pick("disk", NVME);
    w
}

fn with_var_disk(found: fn(&str) -> Option<bool>) -> Wizard {
    let mut w = var_page(found);
    w.toggle("var-disk", true);
    w.pick("var-target", DATA);
    judge(&w.screen());
    w
}

fn switch(screen: &Screen, id: &str) -> Option<bool> {
    let mut blocks = screen.all_blocks().into_iter();
    blocks.find_map(|block| match block {
        Block::Switch(switch) if switch.id == id => Some(switch.on),
        _ => None,
    })
}

fn can_go_on(screen: &Screen) -> bool {
    screen.buttons.iter().any(|b| b.id == "next" && b.enabled)
}

fn var_of(w: &Wizard) -> Value {
    w.system.build(&w.choices()).unwrap()["varDisk"].clone()
}

#[test]
fn a_second_disk_is_offered_and_off() {
    let w = var_page(|_| Some(true));
    assert_eq!(switch(&w.screen(), "var-disk"), Some(false));
    assert!(choices(&w.screen(), "var-target").is_none());
    assert!(can_go_on(&w.screen()));
    assert_eq!(var_of(&w), Value::Null);
}

#[test]
fn the_system_disk_is_never_the_second_disk() {
    let mut w = var_page(|_| Some(true));
    w.toggle("var-disk", true);
    let screen = w.screen();
    let rows = &choices(&screen, "var-target").unwrap().rows;
    assert!(!rows.is_empty() && rows.iter().all(|row| row.id != NVME));
    assert!(!can_go_on(&screen), "no disk is picked");
    w.pick("var-target", NVME);
    assert!(!can_go_on(&w.screen()));
}

#[test]
fn no_second_disk_is_offered_where_it_can_not_be() {
    // Over the daemon.
    let mut w = var_page(|_| Some(true));
    w.system.daemon = true;
    assert_eq!(switch(&w.screen(), "var-disk"), None, "daemon");
    // On composefs.
    let mut w = var_page(|_| Some(true));
    w.system
        .recipe
        .insert("composeFsBackend".into(), json!(true));
    w.image = crate::recipe::Image::Medium;
    assert_eq!(switch(&w.screen(), "var-disk"), None, "composefs");
    // On ZFS.
    let mut w = var_page(|_| Some(true));
    w.image = crate::recipe::Image::Custom("example.org/os:1".into());
    w.filesystem = Some("zfs".into());
    assert_eq!(switch(&w.screen(), "var-disk"), None, "zfs");
    // With no other disk.
    let mut w = var_page(|_| Some(true));
    w.disks.retain(|disk| disk.info.path == NVME);
    assert_eq!(switch(&w.screen(), "var-disk"), None, "one disk");
    // Before the system disk is chosen.
    let mut w = var_page(|_| Some(true));
    w.disk = None;
    assert_eq!(switch(&w.screen(), "var-disk"), None, "no system disk");
}

#[test]
fn a_second_disk_that_stops_being_one_is_dropped() {
    // It becomes the system disk.
    let mut w = with_var_disk(|_| Some(true));
    w.pick("disk", DATA);
    assert!(!can_go_on(&w.screen()), "another has to be picked");
    assert_eq!(w.choices().var_disk, None);
    w.pick("disk", NVME);
    assert_eq!(w.choices().var_disk, None, "it does not come back");
    // The image is composefs.
    let mut w = with_var_disk(|_| Some(true));
    w.go("back");
    w.pick("image", SEALED);
    assert_eq!(w.choices().var_disk, None);
    w.pick("image", PLAIN);
    w.go("next");
    assert_eq!(switch(&w.screen(), "var-disk"), Some(false));
    // Looking for disks again.
    let mut w = with_var_disk(|_| Some(true));
    w.system.demo = false;
    w.system.facts.disks.clear();
    w.disks.clear();
    w.rescan();
    assert_eq!(w.choices().var_disk, None);
}

#[test]
fn what_is_on_the_second_disk_is_kept_unless_someone_says_so() {
    for found in [|_: &str| Some(true), |_: &str| None] {
        let mut w = with_var_disk(found);
        assert_eq!(switch(&w.screen(), "var-keep"), Some(true));
        assert_eq!(var_of(&w), json!({"disk": DATA, "keepExisting": true}));
        w.toggle("var-keep", false);
        assert_eq!(var_of(&w), json!({"disk": DATA, "keepExisting": false}));
        w.go("next");
        w.go("back");
        assert_eq!(switch(&w.screen(), "var-keep"), Some(false));
    }
    let w = with_var_disk(|_| Some(false));
    assert_eq!(switch(&w.screen(), "var-keep"), None, "it is blank");
    assert_eq!(var_of(&w), json!({"disk": DATA, "keepExisting": false}));
}

#[test]
fn the_way_on_waits_for_the_answer_about_the_second_disk() {
    let mut w = var_page(|disk| Some(disk == DATA));
    w.toggle("var-disk", true);
    let other = choices(&w.screen(), "var-target")
        .unwrap()
        .rows
        .iter()
        .find(|row| row.id != DATA)
        .expect("a third disk")
        .id
        .clone();
    let (send, jobs) = channel::<Job>();
    let send = Mutex::new(send);
    w.connect(Arc::new(move |job| {
        let _ = send.lock().unwrap().send(job);
    }));
    w.pick("var-target", DATA);
    assert!(!can_go_on(&w.screen()));
    let first = jobs.recv_timeout(Duration::from_secs(10)).unwrap();
    // Another disk is picked before the answer is taken: it is about the first one.
    w.pick("var-target", &other);
    let second = jobs.recv_timeout(Duration::from_secs(10)).unwrap();
    first(&mut w);
    assert!(!can_go_on(&w.screen()), "a stale answer");
    second(&mut w);
    assert!(can_go_on(&w.screen()));
    assert_eq!(switch(&w.screen(), "var-keep"), None, "that one is blank");
}

#[test]
fn a_second_disk_takes_no_encryption() {
    let mut w = var_page(|_| Some(true));
    w.go("next");
    w.pick("encryption", "luks-passphrase");
    w.type_twice("passphrase", "correct horse");
    w.go("back");
    w.toggle("var-disk", true);
    w.pick("var-target", DATA);
    w.go("next");
    assert_eq!(w.encryption, "none");
    assert_eq!(w.field("passphrase"), "");
    assert_eq!(w.field("passphrase-again"), "");
    assert!(choices(&w.screen(), "encryption").is_none());
    assert!(notices(&w.screen()).contains("/var"));
    w.pick("encryption", "luks-passphrase");
    assert_eq!(w.encryption, "none");
}

#[test]
fn the_second_disk_is_named_before_it_is_written() {
    for keep in [true, false] {
        let mut w = with_var_disk(|_| Some(true));
        w.toggle("var-keep", keep);
        w.go_to_question();
        let screen = w.dialog().unwrap();
        judge(&screen);
        let fact = screen.all_blocks().into_iter().find_map(|b| match b {
            Block::Summary(facts) => facts.iter().find(|f| f.name == "Disk for /var"),
            _ => None,
        });
        let said = if keep { "kept" } else { "erased" };
        let value = &fact.expect("it is in the list").value;
        assert!(value.contains(DATA) && value.contains(said), "{value}");
        let warned = screen
            .all_blocks()
            .into_iter()
            .any(|b| matches!(b, Block::Notice(Tone::Warning, words) if words.contains(DATA)));
        assert_eq!(warned, !keep, "warned");
        let words = notices(&screen);
        assert!(words.contains(DATA) && words.contains(said), "{words}");
    }
}

#[test]
fn a_disk_that_is_too_small_is_never_the_second_disk() {
    let mut w = var_page(|_| Some(false));
    w.toggle("var-disk", true);
    let screen = w.screen();
    let rows = &choices(&screen, "var-target").unwrap().rows;
    // The laptop has an SD card that is too small and a card reader with no card.
    for small in ["/dev/mmcblk0", "/dev/sde"] {
        assert!(rows.iter().all(|row| row.id != small), "{small}");
        w.pick("var-target", small);
        assert!(!can_go_on(&w.screen()), "{small}");
        assert_eq!(w.choices().var_disk, None, "{small}");
    }
    // With nothing else beside the system disk there is no switch.
    w.disks
        .retain(|disk| disk.info.path == NVME || disk.needs.is_some());
    assert_eq!(switch(&w.screen(), "var-disk"), None);
}

#[test]
fn a_removable_second_disk_is_warned_about_before_it_is_erased() {
    for keep in [true, false] {
        let mut w = var_page(|_| Some(true));
        w.toggle("var-disk", true);
        w.pick("var-target", "/dev/sdc");
        w.toggle("var-keep", keep);
        w.go_to_question();
        let dialog = w.dialog().unwrap();
        judge(&dialog);
        let words = notices(&dialog);
        let removable = words.contains("/dev/sdc") && words.contains("is a removable drive");
        assert_eq!(removable, !keep, "{words}");
    }
}

// The copy of this computer's system instead of a download (#267).

fn shared_cases(file: &str) -> Vec<Value> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(file);
    let text = std::fs::read_to_string(path).unwrap();
    let cases = serde_json::from_str::<Value>(&text).unwrap()["cases"].take();
    let Value::Array(cases) = cases else {
        panic!("{file} has no cases");
    };
    assert!(!cases.is_empty(), "{file} has no cases");
    cases
}

/// The plain probe that a case of `shared/probe/source-reuse-cases.json` describes.
fn store_probe(case: &Value) -> String {
    if case["probe_failed"] == true {
        return String::new();
    }
    let mut probe = json!({ "protocol_version": 1 });
    if let Some(fixture) = case["fixture"].as_str() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../probe/fixtures/bootc-store");
        let text = std::fs::read_to_string(folder.join(fixture)).unwrap();
        probe["bootc_store"] = serde_json::from_str(&text).unwrap();
        if !case["live"].is_null() {
            probe["live"] = json!({ "is_live": case["live"] });
        }
    }
    probe.to_string()
}

const BOOTED: &str = "ghcr.io/example/os:stable";

/// A wizard with the command on a computer that can copy its own system.
fn can_copy() -> Wizard {
    let cases = shared_cases("probe/source-reuse-cases.json");
    let case = cases
        .iter()
        .find(|c| c["name"] == "booted-on-an-installed-host")
        .unwrap();
    let mut w = legacy();
    w.system.facts.raw = store_probe(case);
    w.image = Image::Custom(BOOTED.into());
    w.pick_disk(NVME.into());
    ask(&mut w);
    w
}

/// Asks the question about the install, again where it was open.
fn ask(w: &mut Wizard) {
    w.show(Page::Account);
    w.ask_to_begin();
}

/// The question, when it is open.
fn front(w: &Wizard) -> Screen {
    w.dialog().unwrap_or_else(|| w.screen())
}

fn source(w: &Wizard) -> Option<String> {
    choices(&front(w), "source").and_then(|c| c.current.clone())
}

fn summary(screen: &Screen) -> Vec<(String, String)> {
    let blocks = screen.all_blocks().into_iter();
    let facts = blocks.filter_map(|block| match block {
        Block::Summary(facts) => Some(facts),
        _ => None,
    });
    facts
        .flatten()
        .map(|fact| (fact.name.clone(), fact.value.clone()))
        .collect()
}

#[test]
fn the_shared_source_reuse_cases_on_the_confirm_page() {
    for case in shared_cases("probe/source-reuse-cases.json") {
        let name = case["name"].as_str().unwrap().to_owned();
        let update_ref = case["update_ref"].as_str().unwrap();
        let mut w = legacy();
        w.system.facts.raw = store_probe(&case);
        w.image = Image::Custom(update_ref.into());
        w.pick_disk(NVME.into());
        ask(&mut w);
        judge(&front(&w));
        let offered = choices(&front(&w), "source").cloned();
        assert_eq!(offered.is_some(), !case["expected"].is_null(), "{name}");
        let Some(offered) = offered else { continue };
        let rows: Vec<_> = offered.rows.iter().map(|row| row.id.as_str()).collect();
        assert_eq!(rows, ["download", "local"], "{name}");
        assert_eq!(offered.current.as_deref(), Some("download"), "{name}");
        // A registry reference, without its transport.
        let reference = update_ref.trim_start_matches("docker://");
        let downloads = format!("The installer downloads {reference}.");
        assert_eq!(offered.rows[0].detail, downloads, "{name}");
        assert!(w.recipe().unwrap().get("sourceReuse").is_none(), "{name}");

        w.pick("source", "local");
        judge(&front(&w));
        assert_eq!(source(&w).as_deref(), Some("local"), "{name}");
        let recipe = w.recipe().unwrap();
        for key in ["sourceReuse", "image", "targetImgref", "experimental"] {
            assert_eq!(recipe[key], case["recipe"][key], "{name}: {key}");
        }
        let facts = summary(&front(&w));
        let from = (
            "Install from this computer's bootc storage".to_owned(),
            case["expected"]["ref"].as_str().unwrap().to_owned(),
        );
        assert!(facts.contains(&from), "{name}: {facts:?}");
        let updates = ("Updates from".to_owned(), update_ref.to_owned());
        assert!(facts.contains(&updates), "{name}: {facts:?}");

        w.pick("source", "download");
        assert!(w.recipe().unwrap().get("sourceReuse").is_none(), "{name}");
    }
}

#[test]
fn a_long_reference_is_named_in_full_under_the_download() {
    let long = "registry.example.com/organisation/example-os-desktop-nvidia:stable-daily";
    let mut w = can_copy();
    w.system.facts.raw = w.system.facts.raw.replace(BOOTED, long);
    w.image = Image::Custom(long.into());
    let screen = front(&w);
    judge(&screen);
    let download = &choices(&screen, "source").unwrap().rows[0];
    let downloads = format!("The installer downloads {long}.");
    assert_eq!(download.detail, downloads);
}

#[test]
fn the_shared_source_reuse_progress_cases_on_the_progress_page() {
    let brand = brand();
    for case in shared_cases("progress/source-reuse-cases.json") {
        let name = case["name"].as_str().unwrap().to_owned();
        let mut w = legacy();
        w.page = Page::Progress;
        w.run = crate::install::Run::new("Example OS");
        w.run.preview_on();
        for event in case["events"].as_array().unwrap() {
            w.run.hear(&event.to_string());
        }
        let lines = case["lines"].as_array().unwrap().iter().map(|line| {
            let value = line["value"].as_str().unwrap();
            let text = brand.text(line["key"].as_str().unwrap());
            text.replace("{value}", value)
        });
        let lines = lines.collect::<Vec<_>>().join("\n");
        assert_eq!(notices(&w.screen()), lines, "{name}");

        w.go("cancel");
        let asks = notices(&w.dialog().unwrap());
        let cancel = brand.text("progress_reuse_cancel");
        assert_eq!(
            asks == cancel,
            case["copy_cancel"].as_bool().unwrap(),
            "{name}: {asks}"
        );
    }
}

#[test]
fn the_daemon_and_live_media_offer_no_copy() {
    let mut w = can_copy();
    assert!(source(&w).is_some());
    w.pick("source", "local");
    w.system.daemon = true;
    ask(&mut w);
    assert_eq!(source(&w), None);
    w.system.daemon = false;
    let mut probe: Value = serde_json::from_str(&w.system.facts.raw).unwrap();
    probe["live"]["is_live"] = json!(true);
    w.system.facts.raw = probe.to_string();
    ask(&mut w);
    assert_eq!(source(&w), None);
    assert!(w.recipe().unwrap().get("sourceReuse").is_none());
}

#[test]
fn a_pick_that_no_longer_qualifies_goes_back_to_the_download() {
    let mut w = can_copy();
    w.pick("source", "local");
    w.image = Image::Custom("example.org/other:1".into());
    ask(&mut w);
    assert_eq!(source(&w), None);
    assert!(w.recipe().unwrap().get("sourceReuse").is_none());
    w.image = Image::Custom(BOOTED.into());
    ask(&mut w);
    assert_eq!(source(&w).as_deref(), Some("download"));

    // Another item under the same name.
    w.pick("source", "local");
    w.system.facts.raw = w.system.facts.raw.replace("sha256:1111", "sha256:2222");
    ask(&mut w);
    assert_eq!(source(&w).as_deref(), Some("download"));
}

#[test]
fn a_copy_that_is_refused_holds_install() {
    let mut w = can_copy();
    let install = |w: &Wizard| {
        let screen = front(w);
        screen.buttons.iter().any(|b| b.id == "erase" && b.enabled)
    };
    assert!(install(&w));
    w.pick("source", "local");
    w.refuse_reuse(&[Problem {
        field: "sourceReuse".into(),
        code: "source_reuse_source_moved".into(),
        message: "moved".into(),
    }]);
    let why = brand().text("validate_source_reuse_source_moved");
    assert!(
        notices(&front(&w)).contains(&why),
        "{}",
        notices(&front(&w))
    );
    assert!(!install(&w));
    w.pick("source", "download");
    assert!(install(&w), "the download is fine");
}

#[test]
fn a_refusal_whose_line_a_product_hides_is_still_said() {
    let mut w = can_copy();
    let file =
        json!({ "name": "Example OS", "copy": { "validate_source_reuse_source_moved": "" } });
    w.system.brand = branding::from_sources(file.as_object(), None, "");
    w.pick("source", "local");
    w.refuse_reuse(&[Problem {
        field: "sourceReuse".into(),
        code: "source_reuse_source_moved".into(),
        message: "the system moved".into(),
    }]);
    let said = notices(&front(&w));
    assert!(said.contains("the system moved"), "{said}");
}

#[test]
fn a_computer_that_can_copy_itself_goes_on_without_a_network() {
    let mut w = can_copy();
    w.escape();
    w.page = Page::Network;
    w.network = Network::Offline;
    assert!(has(&w.screen(), "next") && w.can_continue());
    // Another image than the one that runs can only be downloaded.
    w.image = Image::Custom("example.org/other:1".into());
    assert!(!w.can_continue());
    w.image = Image::Custom(BOOTED.into());
    w.system.daemon = true;
    assert!(!w.can_continue());
    w.system.daemon = false;
    w.system.facts.raw.clear();
    assert!(!w.can_continue());
}

#[test]
fn a_pick_does_not_stop_the_count_of_the_erase_button() {
    let mut w = can_copy();
    let (send, jobs) = channel::<Job>();
    let send = Mutex::new(send);
    w.connect(Arc::new(move |job| {
        let _ = send.lock().unwrap().send(job);
    }));
    ask(&mut w);
    w.pick("source", "local");
    wait(&mut w, &jobs, "it counts down", |w| {
        front(w)
            .buttons
            .iter()
            .any(|b| b.id == "erase" && b.enabled)
    });
}

#[test]
fn a_picture_shows_the_choice_of_the_source() {
    let w = preview::open("confirm-source", Desktop::default()).unwrap();
    assert_eq!(source(&w).as_deref(), Some("download"));
}

/// The progress page with these slides in the branding file and these in the catalog.
fn installing(slides: Value, carousel: Value) -> Wizard {
    let file = json!({ "name": "Example OS", "slides": slides });
    let brand = branding::from_sources(file.as_object(), None, "");
    let mut w = Wizard::new(preview::system(brand), Desktop::default());
    let mut leaf = w.system.catalog.leaves[0].clone();
    leaf.carousel = carousel.as_array().unwrap().clone();
    w.image = Image::Listed(Box::new(leaf));
    w.page = Page::Progress;
    w
}

/// The slide on the page, which is right below the progress bar.
fn slide(w: &Wizard) -> Option<Slide> {
    let screen = w.screen();
    let at = screen
        .blocks
        .iter()
        .position(|b| matches!(b, Block::Slide(_)))?;
    assert!(matches!(screen.blocks[at - 1], Block::Progress(_)));
    match &screen.blocks[at] {
        Block::Slide(slide) => Some(slide.clone()),
        _ => None,
    }
}

fn texts(title: &str) -> Value {
    json!({ "title": title, "description": "In {name}" })
}

#[test]
fn the_slides_of_the_product_go_before_those_of_the_image() {
    let folder = tempfile::tempdir().unwrap();
    let picture = folder.path().join("slide.png");
    std::fs::write(&picture, b"png").unwrap();
    let mut first = texts("Product");
    first["image"] = json!(picture);
    let w = installing(json!([first]), json!([texts("Image")]));
    let slide = slide(&w).unwrap();
    assert_eq!(slide.title, "Product");
    assert_eq!(slide.description, "In Example OS");
    assert_eq!(slide.image.as_deref(), picture.to_str());
}

#[test]
fn the_image_has_slides_when_the_product_has_none() {
    let w = installing(json!([]), json!([texts("{name} image")]));
    assert_eq!(slide(&w).unwrap().title, "Example OS image");
}

/// Two images in the catalog, each with a slide of its own; the first one is picked.
fn two_images() -> (Wizard, [String; 2]) {
    let mut w = installing(json!([]), json!([]));
    w.system.recipe.remove("imgref");
    w.system.recipe.remove("images");
    w.system.recipe_leaves.clear();
    let names = ["example.org/first:1", "example.org/second:1"].map(str::to_owned);
    let one = w.system.catalog.leaves[0].clone();
    let leaves = names
        .iter()
        .zip(["First", "Second"])
        .map(|(imgref, title)| {
            let mut leaf = one.clone();
            leaf.imgref = imgref.clone();
            leaf.nvidia_imgref = format!("{imgref}-nvidia");
            leaf.carousel = vec![texts(title)];
            leaf
        });
    w.system.catalog.leaves = leaves.collect();
    w.image = Image::Listed(Box::new(w.system.catalog.leaves[0].clone()));
    (w, names)
}

#[test]
fn the_image_of_the_medium_has_slides() {
    let (mut w, [_, second]) = two_images();
    w.system.recipe.insert("imgref".into(), json!(second));
    w.image = Image::Medium;
    assert_eq!(slide(&w).unwrap().title, "Second");
}

#[test]
fn a_typed_image_that_is_listed_has_slides() {
    let (mut w, [_, second]) = two_images();
    w.image = Image::Custom(second);
    assert_eq!(slide(&w).unwrap().title, "Second");
    w.image = Image::Custom("example.org/unlisted:1".into());
    assert_eq!(slide(&w), None);
}

#[test]
fn a_finished_recipe_has_the_slides_of_its_own_image() {
    let (mut w, [first, second]) = two_images();
    w.system.recipe.insert("imgref".into(), json!(first));
    for (recipe, title) in [
        (json!({ "image": second }), Some("Second")),
        (
            json!({ "image": format!("containers-storage:{second}-nvidia") }),
            Some("Second"),
        ),
        (
            json!({ "image": "oci:/run/media/os", "targetImgref": second }),
            Some("Second"),
        ),
        // It installs the system that runs.
        (json!({ "image": "" }), Some("First")),
        (json!({ "image": "example.org/unlisted:1" }), None),
    ] {
        w.finished = Some(recipe.clone());
        assert_eq!(slide(&w).map(|s| s.title).as_deref(), title, "{recipe}");
    }
}

#[test]
fn without_slides_there_is_nothing() {
    assert_eq!(slide(&installing(json!([]), json!([]))), None);
}

#[test]
fn a_slide_with_a_picture_that_is_not_there_has_only_text() {
    for image in [
        "/nowhere/slide.png",
        "/",
        "theme-name",
        "relative/slide.png",
    ] {
        let mut one = texts("Product");
        one["image"] = json!(image);
        let w = installing(json!([one]), json!([]));
        assert_eq!(slide(&w).unwrap().image, None, "{image}");
    }
}

#[test]
fn the_slides_turn_and_start_over() {
    let mut w = installing(json!([texts("One"), texts("Two")]), json!([]));
    let title = |w: &Wizard| slide(w).unwrap().title;
    // As while an install runs, so that none is started.
    w.run.on = true;
    w.show(Page::Progress);
    assert_eq!(title(&w), "One", "without a window nothing turns");

    let (send, jobs) = channel::<Job>();
    let send = Mutex::new(send);
    w.connect(Arc::new(move |job| {
        let _ = send.lock().unwrap().send(job);
    }));
    w.show(Page::Progress);
    // Entered once more, it still has one timer.
    w.show(Page::Progress);
    for next in ["Two", "One", "Two"] {
        wait(&mut w, &jobs, next, |w| title(w) == next);
    }
    w.page = Page::Done;
    let quiet = Instant::now();
    while quiet.elapsed() < Duration::from_secs(1) {
        if let Ok(job) = jobs.recv_timeout(Duration::from_millis(100)) {
            job(&mut w);
        }
    }
    assert!(
        jobs.recv_timeout(Duration::from_millis(500)).is_err(),
        "it stops with the page"
    );
}

/// A wizard of a product whose branding names a credits file with this in it.
fn with_credits(name: &str, content: Option<&str>) -> Wizard {
    let file = std::env::temp_dir().join(format!("credits-{}-{name}.json", std::process::id()));
    match content {
        Some(content) => std::fs::write(&file, content).unwrap(),
        None => drop(std::fs::remove_file(&file)),
    }
    let branding = json!({ "name": "Example OS", "extensions": { "gnome": { "credits": file } } });
    let brand = branding::from_sources(branding.as_object(), None, "");
    let wizard = Wizard::new(preview::system(brand), Desktop::default());
    let _ = std::fs::remove_file(file);
    wizard
}

const CREDITS: &str = r#"{ "header": { "quote": "Not shown" }, "sections": [
    { "title": "Maintainers", "members": [
        { "handle": "jo", "title": "Lead", "nickname": "Not shown either" },
        { "handle": "sam" },
        { "title": "Nobody" }
    ] },
    { "title": "Empty", "members": [] }
] }"#;

#[test]
fn credits_show_names_and_roles() {
    let mut w = with_credits("names", Some(CREDITS));
    w.go("credits");
    let dialog = w.dialog().unwrap();
    let text = vec![
        Paragraph::Heading("Maintainers".into()),
        Paragraph::Text("jo · Lead".into()),
        Paragraph::Text("sam".into()),
    ];
    assert_eq!(dialog.blocks, [Block::Text(text)]);
    w.enter();
    assert!(w.dialog().is_some(), "Enter answers nothing");
    w.go("dialog-back");
    assert!(w.dialog().is_none());
    w.go("credits");
    w.escape();
    assert!(w.dialog().is_none());
    w.enter();
    assert!(w.page > Page::Welcome, "Enter goes on");
}

#[test]
fn without_credits_there_is_no_button() {
    let none = Wizard::new(preview::system(brand()), Desktop::default());
    assert!(!has(&none.screen(), "credits"));
    let bad = [
        None,
        Some("{"),
        Some("[]"),
        Some(r#"{ "sections": [] }"#),
        Some(r#"{ "sections": [{ "title": "A", "members": [{ "title": "B" }] }] }"#),
    ];
    for (at, content) in bad.into_iter().enumerate() {
        let w = with_credits(&format!("bad-{at}"), content);
        assert!(!has(&w.screen(), "credits"), "{content:?}");
    }
}

/// The catalog is one for the whole process, and the other tests read English. So this runs
/// itself again, alone, and that process speaks German.
#[test]
fn what_the_pages_show_is_in_german() {
    const ALONE: &str = "WIZARD_TEST_IN_GERMAN";
    if std::env::var_os(ALONE).is_some() {
        return in_german();
    }
    let name = "tests::what_the_pages_show_is_in_german";
    let child = Command::new(std::env::current_exe().unwrap())
        .args([name, "--exact", "--nocapture"])
        .env(ALONE, "1")
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&child.stdout);
    let err = String::from_utf8_lossy(&child.stderr);
    assert!(
        child.status.success() && out.contains("1 passed"),
        "{out}{err}"
    );
}

fn in_german() {
    const NO_NAME: &str = "Geben Sie einen Namen für diesen Computer ein.";

    // A disk without a name, read before the language is picked.
    words::use_language("en_US.UTF-8");
    let daemon = Daemon::new();
    let mut unnamed = disk("/dev/sda", true);
    unnamed["model"] = json!("");
    unnamed["transport"] = json!("virtio");
    daemon_that(&daemon, probe_of(&[unnamed]), |method, say| {
        let refused = method == "Validate";
        if refused {
            say(json!({ "parameters": { "valid": false, "errors": [
                { "field": "hostname", "code": "hostname_required", "message": "say why" },
            ] } }));
        }
        refused
    });
    let mut w = daemon.wizard();
    words::use_language("de_DE.UTF-8");
    w.page = Page::Disk;
    let screen = w.screen();
    assert_eq!(
        choices(&screen, "disk").unwrap().rows[0].title,
        "VirtIO-Datenträger"
    );
    w.pick("disk", "/dev/sda");
    w.check_all();
    w.dialog = Some(crate::wizard::Dialog::Begin { left: 0 });
    let shown = format!("{:?}", w.dialog().unwrap());
    assert!(
        shown.contains("VirtIO-Datenträger") && !shown.contains("VirtIO disk"),
        "{shown}"
    );

    // What the daemon refuses, in the last question.
    let screen = w.dialog().unwrap();
    assert!(notices(&screen).contains(NO_NAME), "{}", notices(&screen));

    // The same for a finished recipe.
    let file = daemon.folder.path().join("recipe.json");
    std::fs::write(&file, json!({ "disk": "/dev/sda" }).to_string()).unwrap();
    let mut w = daemon.wizard();
    w.autoinstall(file.to_str().unwrap());
    let screen = w.screen();
    assert_eq!(w.outcome(), Some(Outcome::Failed));
    assert!(notices(&screen).contains(NO_NAME), "{}", notices(&screen));

    // Why an install failed.
    let mut w = preview::open("failed", Desktop::default()).unwrap();
    w.run.progress.error.as_mut().unwrap().code = "hostname_required".into();
    let screen = w.screen();
    assert!(notices(&screen).contains(NO_NAME), "{}", notices(&screen));

    // What the command says it will do.
    let mut w = legacy();
    w.plan = Some(json!({
        "target": { "disk": NVME, "identity": { "serial": "S1" } },
        "destroys": [{ "device": NVME, "effect": "wipe_disk" }],
    }));
    let rows = w.plan_rows();
    let titles: Vec<_> = rows.iter().map(|(title, _)| title.as_str()).collect();
    let wiped = format!("Alles auf {NVME} wird gelöscht.");
    assert!(titles.contains(&wiped.as_str()), "{titles:?}");

    // A filesystem with a line of its own.
    let mut leaf = w.system.catalog.leaves[0].clone();
    leaf.filesystems = vec!["xfs".into(), "zfs".into()];
    w.image = Image::Listed(Box::new(leaf));
    w.page = Page::Disk;
    let screen = w.screen();
    let rows = &choices(&screen, "filesystem").unwrap().rows;
    let titles: Vec<_> = rows.iter().map(|row| row.title.as_str()).collect();
    assert_eq!(titles, ["xfs", "ZFS (experimentell)"]);
}

#[test]
fn with_secure_boot_off_the_disk_is_not_sealed_to_the_tpm() {
    let Some(daemon) = Daemon::mock("happy") else {
        return;
    };
    let mut w = daemon.wizard();
    w.system.facts.secure_boot_off = true;
    w.choose_encryption();
    install(&mut w);
    assert_eq!(w.page, Page::Passphrase, "{}", w.run.text);
}

#[test]
fn only_a_source_that_lacks_an_asked_feature_holds_the_install() {
    use crate::install::check_source;
    use bootc_shared::source_check::{Request, blocks_install};
    let cases = include_str!("../../probe/capabilities-cases.json");
    let cases: serde_json::Value = serde_json::from_str(cases).unwrap();
    let fixtures = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../probe/fixtures/capabilities"
    );
    let mut held = 0;
    for case in cases["cases"].as_array().unwrap() {
        let selection = &case["request"];
        let text = |key: &str| selection[key].as_str().unwrap_or("").to_owned();
        let features = selection["features"].as_array().into_iter().flatten();
        let request = Request {
            source: text("source"),
            live_root: selection["live_root"] == true,
            target: text("target"),
            features: features
                .filter_map(|f| f.as_str().map(str::to_owned))
                .collect(),
        };
        let blocked = case["blocks_install"] == true;
        // A case without a fixture is a probe that fails, or one without capabilities.
        let answer = match case["fixture"].as_str() {
            _ if case["probe_failed"] == true => Err("failed".to_owned()),
            None => Ok(r#"{"protocol_version": 1}"#.to_owned()),
            Some(name) => {
                let path = format!("{fixtures}/{name}");
                let caps = std::fs::read_to_string(path).unwrap();
                Ok(format!(
                    r#"{{"protocol_version": 1, "capabilities": {caps}}}"#
                ))
            }
        };
        let got = blocks_install(&check_source(&request, |_| answer));
        assert_eq!(got, blocked, "{}", case["name"]);
        held += usize::from(blocked);
    }
    assert!(held > 0);
}

// What the shipped frontends have, so that no desktop loses it when it moves to Rune.

/// Everything a screen says, its picture and its closed details too.
fn said(w: &Wizard) -> String {
    let dialog = w.dialog();
    format!("{:?} {dialog:?}", w.screen())
}

/// The state of a page in which each line of the product shows. Not here: the lines of
/// `step_*`, `validate_*`, `progress_reuse_*` and `confirm_plan_*`, which have tests of their
/// own, and [`NOT_SHOWN`].
fn page_with(key: &str, brand: branding::Branding) -> Wizard {
    let open = |name: &str| {
        let mut w = preview::open(name, Desktop::default()).unwrap();
        w.system.brand = brand.clone();
        w
    };
    let check = |state: &str, reason: &str, defaults: serde_json::Value| {
        let mut w = open("confirm-source");
        w.source = Some(json!({
            "state": state, "reason_key": reason, "live_host_image": "example.org/os:1",
            "defaults": defaults,
        }));
        w
    };
    let receipt = |state: &str, reason: &str| {
        let mut w = open("done");
        w.run.progress.receipt =
            Some(json!({ "state": state, "install_id": "0a1b", "reason": reason }));
        w
    };
    let failed = |changed: bool, status: &str| {
        let mut w = open("failed");
        let error = w.run.progress.error.as_mut().unwrap();
        error.disk_changed = Some(changed);
        error.cleanup = (!status.is_empty()).then(|| bootc_shared::progress::Cleanup {
            status: status.into(),
            ..Default::default()
        });
        w
    };
    let part = |start: &str| key.strip_prefix(start).unwrap_or("").to_owned();
    match key {
        "welcome_title" | "welcome_subtitle" | "welcome_button" => open("welcome"),
        "requirements_title" | "requirements_ram" => open("requirements-ram"),
        "requirements_cpu" => open("requirements-cpu"),
        "requirements_uefi" => open("requirements-uefi"),
        "confirm_warning_removable" => {
            let mut w = open("confirm");
            w.dialog = None;
            w.pick_disk("/dev/sdb".into());
            w.ask_to_begin();
            w
        }
        "confirm_button" => {
            let mut w = open("confirm");
            w.mode = bootc_shared::rules::InstallMode::FreeSpace;
            w
        }
        "filesystem_zfs_label" => {
            let mut w = open("image");
            let mut leaf = w.system.catalog.leaves[0].clone();
            leaf.filesystems = vec!["xfs".into(), "zfs".into()];
            w.image = Image::Listed(Box::new(leaf));
            w.show(Page::Disk);
            w
        }
        "done_cancelled_title" => open("cancelled"),
        "done_failed_title" => open("failed"),
        "done_failed_disk_unchanged" => failed(false, ""),
        "done_failed_disk_changed" => failed(true, ""),
        "done_failed_cleanup_failed" => failed(true, "failed"),
        "done_failed_cleanup_timed_out" => failed(true, "timed_out"),
        "source_reuse_install_from" => {
            let mut w = open("confirm-source");
            w.pick("source", "local");
            w
        }
        "source_check_blocked" => check("blocked", "", json!([])),
        "done_receipt_none" => {
            let mut w = open("done");
            w.system.daemon = false;
            w
        }
        _ if key.starts_with("done_receipt_reason_") => {
            receipt("not_written", &part("done_receipt_reason_"))
        }
        _ if key.starts_with("done_receipt_") => receipt(&part("done_receipt_"), ""),
        _ if key.starts_with("source_check_default_") => {
            check("ready", "", json!([{ "key": key, "value": "x" }]))
        }
        _ if key.starts_with("source_check_reason_") => check("unavailable", key, json!([])),
        _ if key.starts_with("source_check_") => check(&part("source_check_"), "", json!([])),
        "source_live_host" => check("ready", "", json!([])),
        _ if key.starts_with("bootc_store_kind_") => {
            let mut w = open("confirm-source");
            let kind = part("bootc_store_kind_");
            let mut item = json!({
                "ref": "example.org/os:1", "owner": "bootc", "context": "live-host",
                "availability": kind,
            });
            if kind == "booted" {
                item["roles"] = json!(["booted"]);
            }
            let store = json!({ "version": 1, "available": true, "items": [item] });
            w.system.facts.raw = json!({ "protocol_version": 1, "bootc_store": store }).to_string();
            w
        }
        _ if key.starts_with("encryption_") => open("encryption"),
        _ if key.starts_with("source_") || key.starts_with("bootc_store_") => {
            open("confirm-source")
        }
        _ if key.starts_with("confirm_") => open("confirm-erase"),
        _ if key.starts_with("progress_") => open("install"),
        _ if key.starts_with("recovery_key_") => open("recovery-key"),
        _ if key.starts_with("done_") || key.starts_with("store_") => open("done"),
        _ => panic!("no page is known to show {key}"),
    }
}

/// The lines of the branding contract that no page shows, and why.
const NOT_SHOWN: [(&str, &str); 5] = [
    (
        "welcome_install",
        "the first page has one button and no row",
    ),
    ("welcome_install_subtitle", "the same"),
    (
        "source_install_from",
        "the details have the fact `Installs`",
    ),
    (
        "source_update_ref",
        "the details have the fact `Updates from`",
    ),
    (
        "source_check_checking",
        "the details have the answer once it is there",
    ),
];

#[test]
fn a_product_can_say_every_line_its_own_way() {
    let contract = include_str!("../../branding/copy-defaults.json");
    let contract: serde_json::Value = serde_json::from_str(contract).unwrap();
    let elsewhere = [
        "_",
        "step_",
        "validate_",
        "progress_reuse_",
        "confirm_plan_",
    ];
    let mut lost = Vec::new();
    for key in contract.as_object().unwrap().keys() {
        if elsewhere.iter().any(|start| key.starts_with(start)) {
            continue;
        }
        let file = json!({
            "name": "Hat", "store_url": "https://example.org/hats",
            "copy": { key: "These are our own words" },
        });
        let brand = branding::from_sources(file.as_object(), None, "");
        if let Some((_, why)) = NOT_SHOWN.iter().find(|(own, _)| own == key) {
            assert!(!why.is_empty());
            continue;
        }
        if !said(&page_with(key, brand)).contains("These are our own words") {
            lost.push(key.clone());
        }
    }
    assert!(lost.is_empty(), "nothing shows {lost:#?}");
}

fn done_with(store: &str) -> Wizard {
    let file = json!({ "name": "Hat", "store_url": store });
    let mut w = preview::open("done", Desktop::default()).unwrap();
    w.system.brand = branding::from_sources(file.as_object(), None, "");
    w
}

#[test]
fn the_store_is_on_the_last_page_when_there_is_one() {
    let mut w = done_with("https://example.org/hats");
    w.go("store");
    w.no_browser = true;
    judge(&w.screen());
    assert!(notices(&w.screen()).contains("https://example.org/hats"));
    for none in ["", "file:///etc/passwd", "--help"] {
        assert!(!has(&done_with(none).screen(), "store"), "{none}");
    }
}

#[test]
fn the_last_page_says_that_nothing_checked_the_new_system() {
    const YET: &str = "has not started yet";
    const NONE: &str = "has no installation receipt";
    let mut w = done_with("");
    let screen = said(&w);
    // fishermand writes no receipt, so a missing one says nothing.
    assert!(screen.contains(YET) && !screen.contains(NONE), "{screen}");
    w.system.daemon = false;
    assert!(said(&w).contains(NONE));
    // A session that moved runs the new system already.
    w.handoff.mode = "migrate".into();
    assert!(!said(&w).contains(YET));
}

#[test]
fn artwork_goes_before_the_logo_and_a_missing_file_does_not() {
    let file = tempfile::NamedTempFile::new().unwrap();
    let path = file.path().to_str().unwrap();
    for (page, key) in [("welcome", "welcome_image"), ("done", "complete_image")] {
        let picture = |image: &str| {
            let branding = json!({ "name": "Hat", "logo": "hat", "assets": { key: image } });
            let mut w = preview::open(page, Desktop::default()).unwrap();
            w.system.brand = branding::from_sources(branding.as_object(), None, "");
            w.screen().picture
        };
        let is =
            |picture: &Picture, name: &str| matches!(picture, Picture::Logo(own, _) if own == name);
        assert!(is(&picture(path), path), "{page}");
        assert!(!is(&picture("/not/there.png"), "/not/there.png"), "{page}");
    }
}

/// The check that can't hold the install is not waited for.
#[test]
fn a_check_for_the_details_alone_does_not_hold_install() {
    let mut w = can_copy();
    w.dialog = None;
    w.system.demo = false;
    let (send, jobs) = std::sync::mpsc::channel::<Job>();
    w.connect(std::sync::Arc::new(move |job| drop(send.send(job))));
    w.ask_to_begin();
    assert!(w.checking);
    let mut before = None;
    while w.source.is_none() {
        before = Some(w.checking);
        jobs.recv_timeout(Duration::from_secs(30)).unwrap()(&mut w);
    }
    assert_eq!(before, Some(false), "Install waited for it");
    assert!(w.refused.is_empty());
    judge(&front(&w));
}

#[test]
fn the_log_of_a_failed_install_can_be_copied() {
    let mut w = preview::open("failed", Desktop::default()).unwrap();
    w.effects();
    w.go("copy-log");
    assert_eq!(w.effects(), [Effect::Copy(w.run.text.clone())]);
    assert!(!w.run.text.is_empty());
}

#[test]
fn live_media_can_be_tried() {
    let mut w = preview::open("welcome", Desktop::default()).unwrap();
    w.go("close");
    assert_eq!(w.effects()[0], Effect::Close);
    w.system.facts.is_live = false;
    assert!(!has(&w.screen(), "close"));
}

#[test]
fn the_disk_page_says_why_there_are_no_disks() {
    let mut w = preview::open("no-disk", Desktop::default()).unwrap();
    w.system.probe_error = Some("the daemon is gone".into());
    assert!(notices(&w.screen()).contains("the daemon is gone"));
}

#[test]
fn the_disk_page_warns_about_intel_rst() {
    let warns = |name| {
        let w = preview::open(name, Desktop::default()).unwrap();
        notices(&w.screen()).contains("Intel RST")
    };
    assert!(warns("rst") && !warns("disk"));
}
