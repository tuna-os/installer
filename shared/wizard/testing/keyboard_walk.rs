//! From Welcome to Done with the keyboard alone, against `fishermand --mock`. Every
//! `<name>-rune/src/tests.rs` has this as a module of its own, so `Tester`, `Key` and
//! `add_icons` are the ones of its toolkit.
//!
//! The walk runs in a process of its own: the socket of the mock is in the environment, and
//! the other tests share that. Its `PATH` has only the stand-ins of `STAND_INS`, so that
//! nothing the wizard does on live media reaches this computer, and the lists are the same on
//! every computer.

use std::os::unix::fs::PermissionsExt;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use bootc_wizard::screen::{Block, Choices, Screen};
use bootc_wizard::start::Start;
use bootc_wizard::wizard::{Page, Wizard};
use rune_runtime::edit::{KeyEvent, Mods};

use super::{Key, Tester, add_icons};
use crate::draw::{Installer, ask};

/// Set in the process that walks.
const WALK: &str = "KEYBOARD_WALK";
const SCENARIO: &str = "no-tpm";
/// More than there are stops or rows on any page.
const STOPS: usize = 60;

/// The commands that list the languages, layouts and zones. They change nothing.
const STAND_INS: [(&str, &str); 2] = [
    (
        "localectl",
        "case $1 in
list-locales) echo de_DE.UTF-8; echo en_US.UTF-8;;
list-x11-keymap-layouts) echo de; echo us;;
esac",
    ),
    (
        "timedatectl",
        "case $1 in list-timezones) echo Europe/London; echo UTC;; esac",
    ),
];

type Job = Box<dyn FnOnce(&mut Wizard) + Send>;

struct Mock(Child, std::path::PathBuf);

impl Drop for Mock {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
        let _ = std::fs::remove_dir_all(&self.1);
    }
}

/// What a toolkit does with the keyboard. A gap is asserted, so that a fix of it is noticed.
pub struct Toolkit {
    /// What has the focus when the question before the install opens: its Back button.
    pub question: &'static str,
    /// Whether the arrow keys move between the rows of a list.
    pub arrows: bool,
}

/// Starts the mock and walks, for the test with this name.
pub fn run(test: &str, toolkit: Toolkit) {
    if std::env::var_os(WALK).is_some() {
        walk(toolkit);
        let home = std::env::var_os("HOME").unwrap();
        return std::fs::write(std::path::Path::new(&home).join(WALK), "").unwrap();
    }
    // The rule of `Daemon::mock` in `shared/wizard`.
    let left_out = |why: &str| {
        let required = std::env::var_os("FISHERMAND_REQUIRED").is_some();
        assert!(!required, "FISHERMAND_REQUIRED is set, but {why}");
        eprintln!("left out: {why}");
    };
    let Some(binary) = std::env::var_os("FISHERMAND_BIN") else {
        return left_out("FISHERMAND_BIN names no fishermand");
    };
    let known = Command::new(&binary).arg("--list-scenarios").output();
    let known = known.expect("FISHERMAND_BIN can be run").stdout;
    let mut names = String::from_utf8_lossy(&known).into_owned();
    names = names
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .collect::<Vec<_>>()
        .join(" ");
    if !names.split(' ').any(|name| name == SCENARIO) {
        return left_out("this fishermand has no no-tpm");
    }
    let folder = std::env::temp_dir().join(format!("keyboard-walk-{}", std::process::id()));
    let commands = folder.join("bin");
    std::fs::create_dir_all(&commands).unwrap();
    for (name, script) in STAND_INS {
        let path = commands.join(name);
        std::fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
        std::fs::set_permissions(&path, PermissionsExt::from_mode(0o755)).unwrap();
    }
    let mock = Command::new(binary)
        .args(["--mock", "--scenario", SCENARIO, "--socket-dir"])
        .arg(&folder)
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let _mock = Mock(mock, folder.clone());
    let socket = folder.join("io.tunaos.Fisherman");
    let started = Instant::now();
    while !socket.exists() {
        assert!(started.elapsed() < Duration::from_secs(20), "no mock");
        std::thread::sleep(Duration::from_millis(10));
    }
    let status = Command::new(std::env::current_exe().unwrap())
        .args([test, "--exact", "--nocapture"])
        .env_clear()
        .env(WALK, "1")
        .env("HOME", &folder)
        .env("PATH", &commands)
        .env("LANG", "en_US.UTF-8")
        .env("TUNA_INSTALLER_BACKEND", "daemon")
        .env("FISHERMAND_SOCKET_DIR", &folder)
        .status()
        .unwrap();
    assert!(status.success(), "the walk failed, see above");
    // A name that no test has would succeed too.
    assert!(folder.join(WALK).exists(), "no test is called {test}");
}

struct Walk {
    t: Tester<Installer>,
    jobs: Receiver<Job>,
}

impl Walk {
    fn open() -> Self {
        add_icons();
        let start = Start::from_args(crate::DESKTOP);
        let (send, jobs) = channel::<Job>();
        let wizard = start.open(Arc::new(move |job| {
            let _ = send.send(job);
        }));
        assert!(wizard.system.daemon && !wizard.system.demo);
        let t = Tester::new(Installer(wizard), (860.0, 660.0));
        let mut walk = Self { t, jobs };
        walk.deliver();
        walk
    }

    /// What `main` does with what comes from other threads.
    fn deliver(&mut self) {
        while let Ok(job) = self.jobs.try_recv() {
            self.t.act(|app, ev| ask(app, ev, job));
        }
    }

    fn wait(&mut self, what: &str, done: impl Fn(&Wizard) -> bool) {
        let started = Instant::now();
        loop {
            self.deliver();
            if done(&self.t.app().0) {
                return;
            }
            let page = self.page();
            assert!(
                started.elapsed() < Duration::from_secs(30),
                "{what}: {page:?}"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn page(&self) -> Page {
        self.t.app().0.page
    }

    fn screen(&self) -> Screen {
        let wizard = &self.t.app().0;
        wizard.dialog().unwrap_or_else(|| wizard.screen())
    }

    fn focused(&mut self) -> String {
        self.t.runtime().focused_key().unwrap_or_default()
    }

    fn press(&mut self, key: Key) {
        self.t.press(key);
        self.deliver();
    }

    /// `Tester::press` has no modifiers. This is what it does, with Shift held.
    fn shift_tab(&mut self) {
        let mods = Mods {
            shift: true,
            ..Default::default()
        };
        self.t.runtime().key(KeyEvent {
            key: Key::Tab,
            mods,
        });
        self.t.settle();
        self.deliver();
    }

    fn type_text(&mut self, text: &str) {
        self.t.type_text(text);
        self.deliver();
    }

    /// Presses Tab until what `is` says has the focus.
    fn tab_until(&mut self, what: &str, is: impl Fn(&str) -> bool) {
        let mut seen = Vec::new();
        for _ in 0..STOPS {
            let focused = self.focused();
            if is(&focused) {
                return;
            }
            seen.push(focused);
            self.press(Key::Tab);
        }
        let page = self.page();
        panic!("{page:?}: Tab does not reach {what}, only {seen:?}");
    }

    /// Tabs to a control. A field may have `-entry` after its key.
    fn tab_to(&mut self, key: &str) {
        let entry = format!("{key}-entry");
        self.tab_until(key, |at| at == key || at == entry);
    }

    fn at(&mut self, key: &str) {
        let focused = self.focused();
        let entry = format!("{key}-entry");
        let page = self.page();
        assert!(
            focused == key || focused == entry,
            "{page:?}: {focused:?}, not {key}"
        );
    }

    fn choices(&self, list: &str) -> Choices {
        let screen = self.screen();
        let found = screen
            .all_blocks()
            .into_iter()
            .find_map(|block| match block {
                Block::Choices(choices) | Block::List { choices, .. } if choices.id == list => {
                    Some(choices.clone())
                }
                _ => None,
            });
        found.unwrap_or_else(|| panic!("no list {list}"))
    }

    /// Whether Up or Down changes which row has the focus or is chosen.
    fn arrows_move_in(&mut self, list: &str) -> bool {
        let rows = format!("{list}-");
        self.tab_until(list, |at| at == list || at.starts_with(&rows));
        let before = (self.focused(), self.choices(list).current);
        [Key::Up, Key::Down].into_iter().any(|key| {
            self.press(key);
            (self.focused(), self.choices(list).current) != before
        })
    }

    /// Picks a row: with a Tab stop for each row, or with one for the list and the arrows.
    fn choose(&mut self, list: &str, id: &str) {
        let page = self.page();
        let row = format!("{list}-{id}");
        let rows = format!("{list}-");
        self.tab_until(list, |at| at == list || at.starts_with(&rows));
        let many = self.choices(list).rows.len();
        for key in [Key::Down, Key::Up] {
            for _ in 0..=many {
                let focused = self.focused();
                // Where the list is one stop, what is picked shows only after Space.
                if focused == row || focused == list {
                    self.press(Key::Text(" ".into()));
                    // A tap on a disk may go on.
                    if self.page() != page || self.choices(list).current.as_deref() == Some(id) {
                        return;
                    }
                }
                self.press(key.clone());
            }
        }
        // Each row may be a stop of its own, which the arrows do not move between.
        self.tab_until(&row, |at| at == row);
        self.press(Key::Text(" ".into()));
        let picked = self.page() != page || self.choices(list).current.as_deref() == Some(id);
        assert!(picked, "{page:?}: {row} cannot be picked");
    }

    /// Goes on with the button for it.
    fn next(&mut self) {
        let page = self.page();
        self.tab_to("next");
        self.press(Key::Enter);
        assert!(
            self.page() != page || self.t.app().0.dialog().is_some(),
            "{page:?}"
        );
    }
}

fn walk(toolkit: Toolkit) {
    let mut w = Walk::open();
    assert_eq!(w.page(), Page::Welcome);
    w.next();

    assert_eq!(w.page(), Page::Language);
    w.at("search-language");
    // Shift+Tab goes the other way.
    w.press(Key::Tab);
    w.shift_tab();
    w.at("search-language");
    assert_eq!(
        w.arrows_move_in("language"),
        toolkit.arrows,
        "arrows in a list"
    );
    // Not the one that is chosen on arrival, so that the list has to be moved in.
    w.choose("language", "de_DE.UTF-8");
    w.next();

    assert_eq!(w.page(), Page::Keyboard);
    w.at("search-keyboard");
    w.type_text("neo");
    w.choose("keyboard", "de+neo");
    w.next();

    assert_eq!(w.page(), Page::Timezone);
    w.at("search-timezone");
    w.type_text("London");
    w.choose("timezone", "Europe/London");
    w.next();

    assert_eq!(w.page(), Page::Disk);
    let usable = |screen: &Screen| {
        let blocks = screen.all_blocks();
        let rows = blocks.into_iter().find_map(|block| match block {
            Block::Choices(choices) if choices.id == "disk" => Some(&choices.rows),
            _ => None,
        });
        let row = rows.and_then(|rows| rows.iter().find(|row| row.enabled));
        row.map(|row| row.id.clone())
    };
    w.wait("a disk", |wizard| usable(&wizard.screen()).is_some());
    let disk = usable(&w.screen()).unwrap();
    w.choose("disk", &disk);
    if w.page() == Page::Disk {
        w.next();
    }

    assert_eq!(w.page(), Page::Account);
    w.at("fullname");
    w.type_text("Jo Fisher");
    for field in ["password", "password-again"] {
        w.tab_to(field);
        w.type_text("correct horse");
    }
    w.tab_to("hostname");
    w.next();

    // The question before the install.
    assert!(w.t.app().0.dialog().is_some());
    assert_eq!(
        w.focused().trim_start_matches("response-"),
        toolkit.question
    );
    w.press(Key::Escape);
    assert!(w.t.app().0.dialog().is_none(), "Escape closes it");
    assert_eq!(w.page(), Page::Account);
    w.next();
    let goes = |screen: &Screen| {
        let buttons = screen.all_buttons();
        let goes = buttons
            .into_iter()
            .find(|b| ["erase", "install"].contains(&b.id));
        goes.map(|b| (b.id, b.enabled))
            .expect("a button that installs")
    };
    w.wait("the countdown", |wizard| {
        wizard.dialog().is_some_and(|dialog| goes(&dialog).1)
    });
    let (erase, _) = goes(&w.screen());
    let response = format!("response-{erase}");
    w.tab_until(erase, |at| at == erase || at == response);
    w.press(Key::Enter);

    w.wait("the passphrase page", |wizard| {
        wizard.page == Page::Passphrase
    });
    w.at("passphrase");
    w.type_text("correct horse");
    w.tab_to("passphrase-again");
    w.type_text("correct horse");
    w.next();

    w.wait("the recovery key", |wizard| {
        let screen = wizard.screen();
        let blocks = screen.all_blocks();
        wizard.page == Page::Recovery && blocks.iter().any(|b| matches!(b, Block::Key { .. }))
    });
    w.tab_to("key-saved");
    w.press(Key::Text(" ".into()));
    w.wait("the key is saved", |wizard| {
        let screen = wizard.screen();
        screen
            .all_buttons()
            .iter()
            .any(|b| b.id == "next" && b.enabled)
    });
    w.next();
    w.wait("the last page", |wizard| wizard.page == Page::Done);
}
