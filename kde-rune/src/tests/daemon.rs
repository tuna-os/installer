//! The wizard with the mock of fishermand. FISHERMAND_BIN names the program; without it these
//! tests say so and do nothing.

use std::path::PathBuf;
use std::process::{Child, Command};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use bootc_shared::fishermand::test_seam::{ResetDaemon, SOCKET_DIR};
use rune_plasma::testing::Tester;

use super::{fill, next, system, wizard, work};
use crate::installer::Installer;
use crate::steps::Step;
use crate::system::Machine;

/// The folder of the sockets is the same for the whole process.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

struct Mock {
    child: Child,
    folder: PathBuf,
    _reset: ResetDaemon,
    _lock: MutexGuard<'static, ()>,
}

impl Mock {
    fn start(scenario: &str) -> Option<Self> {
        let Some(program) = std::env::var_os("FISHERMAND_BIN") else {
            eprintln!("SKIPPED: FISHERMAND_BIN is not set");
            return None;
        };
        let lock = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let folder = std::env::temp_dir().join(format!("kde-rune-mock-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let mut mock = Command::new(program);
        mock.args(["--mock", "--scenario", scenario, "--socket-dir"]);
        let child = mock.arg(&folder).spawn().expect("the mock starts");
        *SOCKET_DIR.lock().unwrap() = Some(folder.display().to_string());
        let mock = Self {
            child,
            folder,
            _reset: ResetDaemon,
            _lock: lock,
        };
        let end = Instant::now() + Duration::from_secs(10);
        while bootc_shared::fishermand::connect("io.tunaos.Fisherman").is_err() {
            assert!(Instant::now() < end, "the mock opened no socket");
            std::thread::sleep(Duration::from_millis(50));
        }
        Some(mock)
    }
}

impl Drop for Mock {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.folder);
        *SOCKET_DIR.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

fn with_daemon() -> Tester<Installer> {
    let mut system = system();
    system.daemon = true;
    system.machine = Machine::read(true);
    assert_eq!(system.machine.error, "");
    wizard(system)
}

/// Goes on to `to`, with all the choices a page needs.
fn walk(t: &mut Tester<Installer>, to: Step) {
    while t.app().step != to {
        let from = t.app().step;
        match from {
            Step::Requirements => t.click("continue-anyway"),
            Step::Disk => {
                let disk = t.app().system.machine.facts.disks[0].path.clone();
                t.click(&format!("disk-{disk}"));
            }
            Step::Encryption => {
                fill(t, "passphrase", "correct horse battery");
                fill(t, "passphrase-again", "correct horse battery");
            }
            Step::Account => {
                fill(t, "username", "alex");
                fill(t, "password", "tr0ub4dor and 3");
                fill(t, "password-again", "tr0ub4dor and 3");
            }
            _ => {}
        }
        work(t);
        match from {
            Step::TryOrInstall => t.click("install-now"),
            Step::WipeOrFree if t.app().must_erase() => t.click("erase"),
            Step::WipeOrFree => t.click("free-space"),
            _ => t.click("next"),
        }
        assert_ne!(t.app().step, from, "{:?}", t.app().problems);
        work(t);
    }
}

#[test]
fn an_install_beside_another_system() {
    let Some(_mock) = Mock::start("existing-data,no-tpm") else {
        return;
    };
    let mut t = with_daemon();
    walk(&mut t, Step::WipeOrFree);
    assert!(t.reads("Windows"));
    walk(&mut t, Step::Confirm);
    assert!(t.app().keeps_data());
    let before = t.app().counted();
    next(&mut t, Step::Install);
    work(&mut t);
    assert_eq!(t.app().step, Step::RecoveryKey, "{}", t.app().install.log);
    assert_eq!(t.app().counted().1, before.1);
    assert!(!t.app().install.progress.recovery_key.is_empty());
    t.click("recovery-kept");
    t.click("recovery-done");
    work(&mut t);
    assert_eq!(t.app().step, Step::Handoff);
    t.click("not-now");
    assert_eq!(t.app().step, Step::Done);
    assert!(t.app().install.succeeded());
}

#[test]
fn an_erase_that_must_be_waits_first() {
    let Some(_mock) = Mock::start("tight-space") else {
        return;
    };
    let mut t = with_daemon();
    walk(&mut t, Step::Disk);
    let disks = t.app().system.machine.facts.disks.clone();
    let full = disks.into_iter().find(|disk| {
        t.act(|app, _| app.recipe.disk = disk.path.clone());
        t.app().must_erase()
    });
    full.expect("a full disk");
    next(&mut t, Step::WipeOrFree);
    assert!(t.app().countdown > 0);
    t.click("erase");
    assert_eq!(t.app().step, Step::WipeOrFree);
    work(&mut t);
    assert_eq!(t.app().countdown, 0);
    t.click("erase");
    // This computer has a TPM, which opens the disk: there is nothing to ask about it.
    assert_eq!(t.app().step, Step::Account);
    assert!(!t.app().keeps_data());
}

#[test]
fn a_disk_that_goes_away_ends_on_the_last_page() {
    let Some(_mock) = Mock::start("device-lost") else {
        return;
    };
    let mut t = with_daemon();
    walk(&mut t, Step::Confirm);
    next(&mut t, Step::Install);
    work(&mut t);
    assert_eq!(t.app().step, Step::Done);
    assert_eq!(t.app().install.reason, "device_lost");
    assert!(t.reads("The disk went away during the installation."));
}

#[test]
fn a_session_can_become_the_installed_system() {
    let Some(_mock) = Mock::start("handoff-migrate") else {
        return;
    };
    let mut t = with_daemon();
    walk(&mut t, Step::Confirm);
    next(&mut t, Step::Install);
    work(&mut t);
    t.click("recovery-kept");
    t.click("recovery-done");
    work(&mut t);
    assert_eq!(t.app().step, Step::Handoff);
    t.click("continue");
    work(&mut t);
    assert_eq!(t.app().step, Step::Done);
    assert!(t.app().install.taken_over);
    assert!(!t.has("restart"));
}

#[test]
fn a_daemon_that_is_gone_stops_the_wizard() {
    let _lock = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let _reset = ResetDaemon;
    *SOCKET_DIR.lock().unwrap() = Some("/nowhere".into());
    let mut system = system();
    system.daemon = true;
    system.machine = Machine::read(true);
    *SOCKET_DIR.lock().unwrap() = None;
    let mut t = wizard(system);
    assert_eq!(t.app().step, Step::Requirements);
    assert!(t.app().is_fatal());
    assert!(!t.app().may_leave());
    assert!(t.reads("The installer daemon does not answer"));
}
