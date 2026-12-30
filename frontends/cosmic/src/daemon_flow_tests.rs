//! The wizard on the daemon backend, driven through `update()`.
//!
//! `fishermand_mock_tests` calls the client functions. These tests build
//! the application and send it the messages that the pages send, in page
//! order, against the mock daemon. Each task that `update()` returns runs
//! to its end, and its messages go back into `update()`, as the runtime
//! does. They found what the client tests cannot: a page that never
//! releases Continue, an Install that a skipped page still holds, and an
//! install page that nothing leaves.
//!
//! They need `FISHERMAND_BIN`, like `fishermand_mock_tests`. Without it
//! each test prints `SKIPPED` once and returns.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use cosmic::app::Core;
use cosmic::iced::futures::StreamExt;
use serde_json::{json, Value};

use crate::fishermand::test_seam;
use crate::fishermand_mock_tests::Mock;
use crate::{Flags, Message, Page, TunaInstaller};

/// One test at a time: the backend and the socket directory are set for
/// the whole process (`test_seam`).
pub(crate) static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// The name of each worker thread of a wizard's runtime.
const WORKER: &str = "wizard-worker";

pub(crate) struct Wizard {
    pub(crate) app: TunaInstaller,
    /// The application asked to quit. `Quit` ends the process, so it does
    /// not go into `update()` here.
    quit: bool,
    runtime: tokio::runtime::Runtime,
    /// Holds install.log, so that no test writes to the real one.
    state: tempfile::TempDir,
    /// None for a socket directory with no socket.
    _mock: Option<Mock>,
    _sockets: Option<tempfile::TempDir>,
    _lock: MutexGuard<'static, ()>,
}

impl Drop for Wizard {
    fn drop(&mut self) {
        *test_seam::DAEMON.lock().unwrap() = None;
        *test_seam::SOCKET_DIR.lock().unwrap() = None;
    }
}

impl Wizard {
    /// The application on the mock for `scenario`, after its start-up
    /// tasks (the probe) ran. `None` when there is no mock binary.
    fn start(scenario: &str) -> Option<Self> {
        let lock = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let mock = Mock::start(scenario)?;
        let dir = mock.dir.clone();
        Some(Self::build(lock, true, &dir, Some(mock), None))
    }

    /// The application with a socket directory that has no socket, after
    /// its start-up tasks ran: on the daemon backend, or on the legacy one.
    pub(crate) fn start_without_daemon(daemon: bool) -> Self {
        let lock = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let sockets = tempfile::tempdir().unwrap();
        let dir = sockets.path().to_path_buf();
        Self::build(lock, daemon, &dir, None, Some(sockets))
    }

    fn build(
        lock: MutexGuard<'static, ()>,
        daemon: bool,
        dir: &std::path::Path,
        mock: Option<Mock>,
        sockets: Option<tempfile::TempDir>,
    ) -> Self {
        *test_seam::DAEMON.lock().unwrap() = Some(daemon);
        *test_seam::SOCKET_DIR.lock().unwrap() = Some(dir.to_string_lossy().into_owned());
        test_seam::CLI_CALLS.lock().unwrap().clear();
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .thread_name(WORKER)
            .enable_all()
            .build()
            .unwrap();
        let (mut app, task) = {
            let _guard = runtime.enter();
            <TunaInstaller as cosmic::Application>::init(Core::default(), Flags { capture: None })
        };
        // The tests say who makes the user; the environment does not.
        app.firstboot_owns_user = false;
        let state = tempfile::tempdir().unwrap();
        app.log_dir = state.path().join("tuna-installer");
        let mut wizard = Self { app, quit: false, runtime, state, _mock: mock, _sockets: sockets, _lock: lock };
        wizard.run(task);
        wizard
    }

    /// What this wizard asked of the fisherman CLI: on its worker threads,
    /// or on the thread of the test.
    pub(crate) fn cli_calls(&self) -> Vec<crate::offline::Use> {
        let here = std::thread::current().name().unwrap_or_default().to_string();
        test_seam::CLI_CALLS
            .lock()
            .unwrap()
            .iter()
            .filter(|(thread, _)| thread == WORKER || *thread == here)
            .map(|(_, what)| *what)
            .collect()
    }

    /// Opens `page` as the walk does, with everything that follows from it.
    pub(crate) fn enter(&mut self, page: Page) {
        let task = {
            let _guard = self.runtime.enter();
            self.app.page = page;
            self.app.on_enter_page(page)
        };
        self.run(task);
    }

    /// Sends one message and everything that follows from it.
    pub(crate) fn send(&mut self, message: Message) {
        let task = {
            let _guard = self.runtime.enter();
            cosmic::Application::update(&mut self.app, message)
        };
        self.run(task);
    }

    /// Runs a task to its end. Each application message that it yields
    /// goes into `update()`, and that task runs too.
    fn run(&mut self, task: cosmic::app::Task<Message>) {
        let mut tasks = VecDeque::from([task]);
        while let Some(task) = tasks.pop_front() {
            let Some(mut stream) = cosmic::iced::runtime::task::into_stream(task) else {
                continue;
            };
            let mut messages = Vec::new();
            self.runtime.block_on(async {
                let end = tokio::time::sleep(std::time::Duration::from_secs(60));
                tokio::pin!(end);
                loop {
                    tokio::select! {
                        action = stream.next() => match action {
                            Some(cosmic::iced::runtime::Action::Output(cosmic::Action::App(m))) => messages.push(m),
                            Some(_) => {}
                            None => break,
                        },
                        () = &mut end => panic!("a task did not end in 60 s"),
                    }
                }
            });
            for message in messages {
                if matches!(message, Message::Quit) {
                    self.quit = true;
                    continue;
                }
                let next = {
                    let _guard = self.runtime.enter();
                    cosmic::Application::update(&mut self.app, message)
                };
                tasks.push_back(next);
            }
        }
    }

    /// Presses Install, sends `stop` (a confirmed cancel or exit) when
    /// `moment` comes, and runs both tasks beside each other to their end.
    fn stop_install_after(&mut self, moment: impl std::future::Future<Output = ()>, stop: Message) {
        let _guard = self.runtime.enter();
        let install = cosmic::Application::update(&mut self.app, Message::StartInstall);
        assert_eq!(self.app.page(), Page::Installing);
        let mut install = cosmic::iced::runtime::task::into_stream(install).unwrap();
        self.runtime.block_on(async {
            tokio::select! {
                () = moment => {}
                _ = install.next() => panic!("the install sent a message before the cancel"),
            }
        });
        let cancel = cosmic::Application::update(&mut self.app, stop);
        let install = install.filter_map(|action| async move {
            match action {
                cosmic::iced::runtime::Action::Output(action) => Some(action),
                _ => None,
            }
        });
        let both = cosmic::Task::batch([cosmic::Task::stream(install), cancel]);
        drop(_guard);
        self.run(both);
    }

    /// Presses Continue until the wizard is on `page`. Fails when a page
    /// on the way is not the one before `page` in the walk.
    fn continue_to(&mut self, page: Page) -> Vec<Page> {
        let mut seen = vec![self.app.page()];
        while self.app.page() != page {
            let before = self.app.page();
            self.send(Message::NextPage);
            assert_ne!(self.app.page(), before, "Continue did not leave {before:?}; walked {seen:?}");
            seen.push(self.app.page());
            assert!(seen.len() < 30, "never reached {page:?}: {seen:?}");
        }
        seen
    }

    /// install.log as it is now.
    pub(crate) fn install_log(&self) -> String {
        std::fs::read_to_string(self.state.path().join("tuna-installer/install.log")).unwrap()
    }

    fn fill_account(&mut self) {
        for message in [
            Message::UsernameChanged("alex".into()),
            Message::PasswordChanged("tr0ub4dor and 3".into()),
            Message::PasswordConfirmChanged("tr0ub4dor and 3".into()),
        ] {
            self.send(message);
        }
    }

    /// What the confirm page's Install button needs.
    fn install_is_live(&self) -> bool {
        !self.app.source_blocked() && self.app.confirm_problems().is_empty()
    }
}

macro_rules! wizard_or_skip {
    ($scenario:expr) => {
        match Wizard::start($scenario) {
            Some(wizard) => wizard,
            None => return,
        }
    };
}

#[test]
fn flow_no_tpm_walks_every_page_to_done() {
    let mut w = wizard_or_skip!("existing-data,no-tpm");
    // Live media: no image page and no network page. No RST, no EULA.
    assert_eq!(w.app.page(), Page::TryOrInstall);
    let seen = w.continue_to(Page::Encryption);
    assert_eq!(
        seen,
        [
            Page::TryOrInstall,
            Page::Language,
            Page::Keyboard,
            Page::Timezone,
            Page::DiskSelect,
            Page::WipeOrFree,
            Page::Encryption,
        ]
    );
    // The location switch: untouched is no choice, moved is a choice.
    assert_eq!(w.app.location_choice(), None);
    w.send(Message::LocationServicesToggled(true));
    assert_eq!(w.app.location_choice(), Some(true));

    // The daemon installs encrypted only: the page offers no unencrypted
    // type, and its one row is the passphrase type.
    assert_eq!(crate::encryption_choices_for(w.app.has_tpm(), true), ["luks-passphrase"]);
    w.send(Message::EncryptionChanged(0));
    assert_eq!(w.app.recipe().encryption.enc_type, "luks-passphrase");
    w.send(Message::EncryptionChanged(1));
    assert_eq!(w.app.recipe().encryption.enc_type, "luks-passphrase");

    // No TPM: the page asks for a passphrase, and holds Continue until
    // the daemon accepts one that was typed the same twice.
    assert_eq!(w.app.recipe().encryption.enc_type, "luks-passphrase");
    assert!(!w.app.encryption_page_ok(), "an empty passphrase passed");
    w.send(Message::PassphraseChanged("correct horse battery".into()));
    assert!(!w.app.encryption_page_ok(), "an unconfirmed passphrase passed");
    w.send(Message::PassphraseConfirmChanged("correct horse battery".into()));
    assert!(
        w.app.encryption_page_ok(),
        "Continue stays off after a valid passphrase: {:?}",
        w.app.problem("encryption").map(|p| p.render())
    );

    w.continue_to(Page::Account);
    assert!(!w.app.account_ok());
    w.fill_account();
    assert!(w.app.account_ok());

    w.continue_to(Page::Confirm);
    assert!(w.app.keeps_data(), "free space is the default of the existing-data page");
    assert!(w.install_is_live(), "{:?}", w.app.confirm_problems().iter().map(|p| p.render()).collect::<Vec<_>>());

    // Install: the page leaves on the terminal event, and the page after
    // it asks the daemon for the key.
    w.send(Message::StartInstall);
    assert_eq!(w.app.page(), Page::RecoveryKey);
    assert!(w.app.install_ok());
    assert!(
        crate::fishermand::is_recovery_key_shape(&w.app.progress.recovery_key),
        "the recovery-key page has no key: {:?}",
        w.app.recovery_error()
    );
    assert!(!w.install_log().contains(&w.app.progress.recovery_key));
    // Done is off until the box is ticked; then it enrols and leaves.
    w.send(Message::RecoveryAckToggled(true));
    w.send(Message::RecoveryDone);
    assert_eq!(w.app.page(), Page::Handoff, "{:?}", w.app.recovery_error());
    assert_eq!(w.app.handoff_mode(), "reboot");
    w.send(Message::HandoffContinue);
    assert_eq!(w.app.page(), Page::Done, "{:?}", w.app.handoff_error());
    assert!(w.app.install_ok());
}

#[test]
fn flow_first_boot_tool_skips_the_account_and_install_is_still_live() {
    let mut w = wizard_or_skip!("happy");
    w.app.firstboot_owns_user = true;
    let seen = w.continue_to(Page::Confirm);
    // A TPM: no encryption page. The tool: no account page.
    assert!(!seen.contains(&Page::Encryption), "{seen:?}");
    assert!(!seen.contains(&Page::Account), "{seen:?}");
    assert_eq!(w.app.recipe().encryption.enc_type, "tpm2-luks");
    assert!(w.app.username().is_empty());
    // No account does not hold Install.
    assert!(w.install_is_live(), "{:?}", w.app.confirm_problems().iter().map(|p| p.render()).collect::<Vec<_>>());
    w.send(Message::StartInstall);
    assert_eq!(w.app.page(), Page::RecoveryKey);
    assert!(w.app.install_ok());
}

/// The live session of the region tests.
fn live_session() -> crate::preflight::SessionRegion {
    crate::preflight::SessionRegion {
        locale: "en_US.UTF-8".into(),
        keyboard: "us".into(),
        timezone: "Europe/Berlin".into(),
    }
}

#[test]
fn flow_an_untouched_region_installs_the_live_sessions() {
    // #651: Continue on each page, nothing picked.
    let mut w = wizard_or_skip!("happy");
    w.app.firstboot_owns_user = true;
    w.send(Message::LocalesLoaded(vec!["C.UTF-8".into(), "de_DE.UTF-8".into(), "en_US.UTF-8".into()]));
    w.send(Message::KeymapsLoaded(vec!["de".into(), "us".into()]));
    w.send(Message::SessionRegionLoaded(live_session()));
    // The lists and the session arrive in any order.
    w.send(Message::TimezonesLoaded(vec!["Africa/Cairo".into(), "Europe/Berlin".into()]));
    w.continue_to(Page::Confirm);

    // The row with the check mark is the value that is sent.
    assert_eq!(w.app.locales()[w.app.selected_locale().unwrap()], "en_US.UTF-8");
    assert_eq!(w.app.keymaps()[w.app.selected_keymap().unwrap()], "us");
    assert_eq!(w.app.timezones()[w.app.selected_timezone().unwrap()], "Europe/Berlin");
    let sent = crate::fishermand::configure_params(w.app.recipe(), w.app.location_choice());
    assert_eq!(sent["locale"], "en_US.UTF-8");
    assert_eq!(sent["keymap"], "us");
    assert_eq!(sent["timeZone"], "Europe/Berlin");

    // The daemon takes them: a refused ConfigureTarget ends the install.
    w.send(Message::StartInstall);
    assert!(w.app.install_ok(), "{:?}", w.app.daemon_failure());
}

#[test]
fn flow_a_region_pick_wins_over_the_live_session() {
    let mut w = wizard_or_skip!("happy");
    // No test may change the settings of the machine it runs on: these
    // picks are the "keep the image's setting" rows, which apply nothing.
    w.send(Message::SessionRegionLoaded(live_session()));
    assert_eq!(w.app.recipe().locale, "en_US.UTF-8");
    w.send(Message::SelectLocale(usize::MAX));
    w.send(Message::SelectKeymap(usize::MAX));
    w.send(Message::SelectTimezone(usize::MAX));
    // A new probe and a late answer do not undo them.
    w.send(Message::SessionRegionLoaded(live_session()));
    let sent = crate::fishermand::configure_params(w.app.recipe(), None);
    for key in ["locale", "keymap", "timeZone"] {
        assert!(sent.get(key).is_none(), "{sent}");
    }
}

#[test]
fn flow_off_live_media_this_computers_region_is_not_sent() {
    let mut w = wizard_or_skip!("happy");
    // The mock is live media; from here on this wizard is not.
    w.app.live_image = None;
    w.app.recipe = crate::Recipe::default();
    w.send(Message::SessionRegionLoaded(live_session()));
    let sent = crate::fishermand::configure_params(w.app.recipe(), None);
    for key in ["locale", "keymap", "timeZone"] {
        assert!(sent.get(key).is_none(), "{sent}");
    }
}

#[test]
fn flow_without_the_first_boot_tool_the_account_page_shows() {
    let mut w = wizard_or_skip!("happy");
    let seen = w.continue_to(Page::Account);
    assert!(seen.contains(&Page::Account));
    // The page holds Continue until the account is there.
    assert!(!w.app.account_ok());
}

#[test]
fn flow_an_install_that_fails_in_its_first_steps_leaves_the_install_page() {
    let mut w = wizard_or_skip!("repart-error");
    w.app.firstboot_owns_user = true;
    w.continue_to(Page::Confirm);
    w.send(Message::StartInstall);
    assert_eq!(w.app.page(), Page::Done);
    assert!(!w.app.install_ok());
    assert!(!w.app.install_cancelled());
    assert_eq!(w.app.daemon_failure(), Some("repart_failed"));
    // install.log has the header of the run and what the log card has.
    let header = "=== install started: fishermand Install ===\n";
    let first = w.install_log();
    assert!(!w.app.install_log().is_empty());
    assert_eq!(first, format!("{header}{}", w.app.install_log()));
    // Try again goes back to Confirm.
    w.send(Message::TryAgain);
    assert_eq!(w.app.page(), Page::Confirm);
    // The second attempt keeps the log of the first one.
    w.send(Message::StartInstall);
    let both = w.install_log();
    assert!(both.starts_with(&format!("{first}{header}")), "{both}");
    assert_eq!(both.matches("=== install started").count(), 2);
}

#[test]
fn flow_a_device_lost_install_leaves_the_install_page() {
    let mut w = wizard_or_skip!("device-lost");
    w.app.firstboot_owns_user = true;
    w.continue_to(Page::Confirm);
    w.send(Message::StartInstall);
    assert_eq!(w.app.page(), Page::Done);
    assert!(!w.app.install_ok());
    assert!(!w.app.install_cancelled());
    assert_eq!(w.app.daemon_failure(), Some("device_lost"));
    w.send(Message::TryAgain);
    assert_eq!(w.app.page(), Page::Confirm);
}

#[test]
fn flow_intel_rst_shows_the_rst_page_before_the_disk() {
    let mut w = wizard_or_skip!("rst");
    w.app.firstboot_owns_user = true;
    let seen = w.continue_to(Page::DiskSelect);
    let at = |p: Page| seen.iter().position(|s| *s == p);
    assert!(at(Page::Rst).is_some(), "no rst page: {seen:?}");
    assert!(at(Page::Rst) < at(Page::DiskSelect), "{seen:?}");
}

#[test]
fn flow_a_refused_choice_leaves_the_install_page() {
    // ConfigureTarget refuses the locale before any disk step.
    let mut w = wizard_or_skip!("happy");
    w.app.firstboot_owns_user = true;
    w.continue_to(Page::Confirm);
    w.app.recipe.locale = "not a locale!".into();
    w.send(Message::StartInstall);
    assert_eq!(w.app.page(), Page::Done);
    assert!(!w.app.install_ok());
    assert_eq!(w.app.daemon_failure(), Some("locale_invalid"));
}

#[test]
fn flow_a_daemon_that_went_away_leaves_the_install_page() {
    let mut w = wizard_or_skip!("happy");
    w.app.firstboot_owns_user = true;
    w.continue_to(Page::Confirm);
    assert!(w.install_is_live());
    // The daemon goes away between Confirm and the Install click.
    *test_seam::SOCKET_DIR.lock().unwrap() = Some("/nonexistent/fishermand".into());
    w.send(Message::StartInstall);
    assert_eq!(w.app.page(), Page::Done);
    assert!(!w.app.install_ok());
    assert_eq!(w.app.daemon_failure(), Some("daemon_unreachable"));
    // Back on Confirm, the daemon still does not answer: Install is held.
    w.send(Message::TryAgain);
    assert_eq!(w.app.page(), Page::Confirm);
    assert!(!w.install_is_live());
}

#[test]
fn flow_cancel_ends_on_the_cancelled_page() {
    let mut w = wizard_or_skip!("cancel");
    w.app.firstboot_owns_user = true;
    w.continue_to(Page::Confirm);
    // The mock waits in install_os until Cancel comes. The install task
    // runs on its own thread here, so that the cancel can go beside it.
    let task = {
        let _guard = w.runtime.enter();
        cosmic::Application::update(&mut w.app, Message::StartInstall)
    };
    assert_eq!(w.app.page(), Page::Installing);
    let dir = w._mock.as_ref().unwrap().dir.clone();
    let canceller = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(2));
        let mut conn = crate::fishermand::Connection::connect(dir.join("io.tunaos.Fisherman")).unwrap();
        crate::fishermand::cancel(&mut conn).unwrap()
    });
    // What ConfirmCancelInstall sets before it sends Cancel.
    w.app.cancel_confirmed = true;
    w.run(task);
    assert_eq!(canceller.join().unwrap()["wasInstalling"], serde_json::Value::Bool(true));
    assert_eq!(w.app.page(), Page::Done);
    assert!(w.app.install_cancelled());
    assert!(!w.app.install_ok());
}

/// A daemon that is still checking when the first Cancel comes, as
/// fishermand is while it probes the disks for `Install`: it answers
/// `wasInstalling: false`, and then goes on. The mock has no such wait.
struct CheckingDaemon {
    /// The method that waits for the first Cancel.
    held: &'static str,
    /// The methods that came, in order, without the repeats of Cancel.
    calls: Mutex<Vec<String>>,
    /// The first Cancel had its `wasInstalling: false`.
    refused: AtomicBool,
    installing: AtomicBool,
    cancelled: AtomicBool,
    /// The install went on to the disk.
    erased: AtomicBool,
}

impl CheckingDaemon {
    fn serve(dir: &std::path::Path, held: &'static str) -> Arc<Self> {
        let daemon = Arc::new(Self {
            held,
            calls: Mutex::default(),
            refused: AtomicBool::new(false),
            installing: AtomicBool::new(false),
            cancelled: AtomicBool::new(false),
            erased: AtomicBool::new(false),
        });
        let listener = UnixListener::bind(dir.join("io.tunaos.Fisherman")).unwrap();
        let served = daemon.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let (daemon, stream) = (served.clone(), stream.unwrap());
                std::thread::spawn(move || daemon.answer(stream));
            }
        });
        daemon
    }

    fn saw(&self, method: &str) -> bool {
        self.calls.lock().unwrap().iter().any(|m| m == method)
    }

    /// Waits for `flag`; false when it did not come in time.
    fn wait(flag: &AtomicBool, seconds: u64) -> bool {
        let end = Instant::now() + Duration::from_secs(seconds);
        while !flag.load(Ordering::SeqCst) {
            if Instant::now() > end {
                return false;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        true
    }

    fn answer(&self, mut stream: UnixStream) {
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut raw = Vec::new();
        while reader.read_until(0, &mut raw).unwrap_or(0) > 0 {
            raw.pop();
            let request: Value = serde_json::from_slice(&raw).unwrap();
            raw.clear();
            let method = request["method"].as_str().unwrap().rsplit('.').next().unwrap().to_string();
            if !self.saw(&method) {
                self.calls.lock().unwrap().push(method.clone());
            }
            if method == self.held {
                Self::wait(&self.refused, 10);
            }
            let mut reply = |parameters: Value, continues: bool| {
                let mut wire =
                    serde_json::to_vec(&json!({ "parameters": parameters, "continues": continues })).unwrap();
                wire.push(0);
                let _ = stream.write_all(&wire);
            };
            match method.as_str() {
                "Cancel" => {
                    let was = self.installing.load(Ordering::SeqCst);
                    self.cancelled.store(was, Ordering::SeqCst);
                    reply(json!({ "wasInstalling": was }), false);
                    self.refused.store(true, Ordering::SeqCst);
                }
                "Install" => {
                    self.installing.store(true, Ordering::SeqCst);
                    reply(json!({ "event": "step_started", "stepId": "validate_device" }), true);
                    let stopped = Self::wait(&self.cancelled, 2);
                    self.installing.store(false, Ordering::SeqCst);
                    self.erased.store(!stopped, Ordering::SeqCst);
                    reply(json!({ "event": if stopped { "cancelled" } else { "complete" } }), false);
                }
                _ => reply(json!({ "configured": true, "errors": [] }), false),
            }
        }
    }
}

/// Starts an install and sends `stop` once the daemon has `held`.
fn stop_while_checking(held: &'static str, stop: Message) -> (Wizard, Arc<CheckingDaemon>) {
    let mut w = Wizard::start_without_daemon(true);
    let daemon = CheckingDaemon::serve(w._sockets.as_ref().unwrap().path(), held);
    w.app.page = Page::Confirm;
    w.app.confirm_problems.clear();
    w.app.recipe.hostname = "tuna".into();
    let checking = daemon.clone();
    w.stop_install_after(async move {
        while !checking.saw(held) {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }, stop);
    (w, daemon)
}

#[test]
fn flow_a_cancel_while_the_daemon_still_checks_stops_the_install() {
    let (w, daemon) = stop_while_checking("Install", Message::ConfirmCancelInstall);
    assert!(!daemon.erased.load(Ordering::SeqCst), "the install went on after the cancel");
    assert_eq!(w.app.page(), Page::Done);
    assert!(w.app.install_cancelled());
    assert!(!w.app.install_ok());
}

#[test]
fn flow_a_cancel_before_install_is_sent_never_sends_it() {
    let (w, daemon) = stop_while_checking("ConfigureTarget", Message::ConfirmCancelInstall);
    assert!(!daemon.saw("Install"), "{:?}", daemon.calls.lock().unwrap());
    assert_eq!(w.app.page(), Page::Done);
    assert!(w.app.install_cancelled());
    assert!(!w.app.install_ok());
    assert!(!w.quit, "Cancel keeps the window");
}

#[test]
fn flow_exit_stops_the_daemon_install_and_then_quits() {
    let (w, daemon) = stop_while_checking("Install", Message::ConfirmQuit);
    assert!(daemon.saw("Cancel"));
    assert!(!daemon.erased.load(Ordering::SeqCst), "the install went on after Exit");
    assert!(w.app.install_cancelled());
    assert!(w.quit);
}

#[test]
fn flow_exit_stays_when_the_install_completed_first() {
    // The recovery key is on the next page: Exit must not lose it.
    let mut w = Wizard::start_without_daemon(true);
    w.app.page = Page::Installing;
    w.app.installing = true;
    w.app.cancel_confirmed = true;
    w.send(Message::ConfirmQuit);
    assert!(w.app.installing, "Exit waits for the daemon");
    w.send(Message::DaemonEvent(json!({ "event": "complete" })));
    assert!(w.app.install_ok());
    assert!(!w.quit);
}

#[test]
fn flow_exit_keeps_the_window_when_the_cancel_fails() {
    // No socket: the daemon does not answer the Cancel.
    let mut w = Wizard::start_without_daemon(true);
    w.app.page = Page::Installing;
    w.app.installing = true;
    w.send(Message::ConfirmQuit);
    assert!(!w.quit);
    assert!(w.app.installing);
    assert!(!w.app.cancel_confirmed(), "Cancel and Exit can be pressed again");
    assert!(w.app.install_log().contains("Cancel failed"));
}

#[test]
fn flow_a_forced_erase_holds_install_for_three_seconds() {
    // tight-space: data and no free space. No choice was offered, so the
    // confirm page counts down before Install is live.
    let mut w = wizard_or_skip!("tight-space");
    w.app.firstboot_owns_user = true;
    let seen = w.continue_to(Page::DiskSelect);
    assert!(!seen.contains(&Page::WipeOrFree));
    assert!(w.app.forced_erase());
    // Open the confirm page, and hold its tasks: the countdown is one.
    let started = std::time::Instant::now();
    let task = {
        let _guard = w.runtime.enter();
        cosmic::Application::update(&mut w.app, Message::NextPage)
    };
    assert_eq!(w.app.page(), Page::Confirm);
    assert_eq!(w.app.erase_countdown(), crate::ERASE_COUNTDOWN_SECONDS);
    assert_eq!(crate::ERASE_COUNTDOWN_SECONDS, 3);
    // Install does nothing while the countdown runs.
    w.send(Message::StartInstall);
    assert_eq!(w.app.page(), Page::Confirm);
    assert!(!w.app.installing);
    // A tick of an older visit counts nothing.
    w.send(Message::EraseCountdownTick(w.app.countdown_seq - 1));
    assert_eq!(w.app.erase_countdown(), 3);
    // The countdown runs out in three seconds, not before.
    w.run(task);
    assert_eq!(w.app.erase_countdown(), 0);
    assert!(started.elapsed() >= std::time::Duration::from_secs(3), "{:?}", started.elapsed());
    assert!(w.install_is_live());
    assert_eq!(w.app.install_mode(), crate::InstallMode::Erase);
    w.send(Message::StartInstall);
    assert!(w.app.install_ok());
}

#[test]
fn flow_a_disk_that_keeps_its_data_has_no_countdown() {
    let mut w = wizard_or_skip!("existing-data");
    w.app.firstboot_owns_user = true;
    w.continue_to(Page::Confirm);
    assert!(w.app.keeps_data());
    assert_eq!(w.app.erase_countdown(), 0);
    let mut w = wizard_or_skip_second(w, "happy");
    w.app.firstboot_owns_user = true;
    w.continue_to(Page::Confirm);
    assert!(!w.app.forced_erase(), "an empty disk is not a forced erase");
    assert_eq!(w.app.erase_countdown(), 0);
}

/// Ends `first` (its lock, its mock) and starts a wizard on `scenario`.
fn wizard_or_skip_second(first: Wizard, scenario: &str) -> Wizard {
    drop(first);
    Wizard::start(scenario).expect("the mock binary was there for the first wizard")
}

/// A live medium on the confirm page: `live` is the booted reference,
/// `operator` says that the catalog is not the packaged one.
fn live_confirm(daemon: bool, live: &str, operator: bool, recipe: Option<serde_json::Value>) -> Wizard {
    let mut w = Wizard::start_without_daemon(daemon);
    w.app.catalog = crate::image_catalog::parse_manifest(
        r#"{"images": [{"name": "A", "imgref": "registry.example/os/a:1",
            "nvidia_imgref": "registry.example/os/a-nvidia:1"}]}"#,
    )
    .unwrap();
    w.app.catalog.operator = operator;
    w.app.operator_recipe = recipe;
    w.app.live_image = Some(live.into());
    w.app.sync_image();
    w.app.confirm_problems.clear();
    w.app.erase_countdown = 0;
    w.app.page = Page::Confirm;
    w
}

/// Presses Install and drops the task, so that nothing runs.
fn press_install(w: &mut Wizard) -> bool {
    let _guard = w.runtime.enter();
    drop(cosmic::Application::update(&mut w.app, Message::StartInstall));
    w.app.installing
}

fn layout() -> serde_json::Value {
    serde_json::json!({"imgref": "registry.example/os/own:1", "composeFsBackend": false,
        "bootloader": "grub2", "filesystem": "xfs"})
}

#[test]
fn an_unmatched_live_reference_starts_no_install() {
    for daemon in [false, true] {
        for live in ["", "registry.example/os/other:1"] {
            let mut partial = vec![None];
            for key in ["imgref", "composeFsBackend", "bootloader", "filesystem"] {
                let mut recipe = layout();
                recipe.as_object_mut().unwrap().remove(key);
                partial.push(Some(recipe));
            }
            for recipe in partial {
                let case = format!("daemon {daemon}, live {live:?}, recipe {recipe:?}");
                let mut w = live_confirm(daemon, live, true, recipe);
                assert!(!press_install(&mut w), "{case}");
                assert_eq!(w.app.page(), Page::Confirm, "{case}");
                let text = crate::ui::page_text(&w.app).join("\n");
                assert!(text.contains("image catalog"), "{case}: {text}");
                assert!(text.contains(live), "{case}: {text}");
                assert!(!text.lines().any(|l| l == "Install"), "{case}: {text}");
            }
        }
    }
}

#[test]
fn a_known_live_system_still_installs() {
    let other = "registry.example/os/other:1";
    for daemon in [false, true] {
        for (live, operator, recipe) in [
            ("registry.example/os/a:1", true, None),
            ("registry.example/os/a-nvidia:1", true, None),
            (other, false, None),
            ("", false, None),
            (other, true, Some(layout())),
            ("", true, Some(layout())),
        ] {
            let case = format!("daemon {daemon}, live {live:?}, operator {operator}");
            let mut w = live_confirm(daemon, live, operator, recipe);
            assert!(press_install(&mut w), "{case}");
        }
    }
    // Off live media a typed image that the catalog does not have installs.
    let mut w = live_confirm(false, other, true, None);
    w.app.live_image = None;
    w.app.custom_image = other.into();
    w.app.sync_image();
    assert!(press_install(&mut w));
}

/// An operator layout on a medium that does not name its image: updates
/// follow the recipe's `imgref`.
#[test]
fn an_operator_layout_gives_an_unnamed_medium_its_update_target() {
    let w = live_confirm(false, "", true, Some(layout()));
    assert_eq!(w.app.recipe().target_imgref, "registry.example/os/own:1");
}
