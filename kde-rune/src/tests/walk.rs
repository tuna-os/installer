//! From the first page to the last with the fisherman command, by mouse and keyboard.

use bootc_shared::validate::Problem;
use bootc_wizard::run::{Batch, half_way};
use rune_plasma::App;
use rune_plasma::rune::edit::{Key, KeyEvent};
use rune_plasma::testing::Tester;

use super::{catalog, fill, next, system, wizard};
use crate::installer::{Installer, Network};
use crate::preview::PAGES;
use crate::steps::{Slide, Step};
use crate::{app, preview};

const KEY: &str = "mkta-rdcw-nnhu-fnbx-kwnv-oixz-ahhh-uahf";

/// What fisherman says, and how it ends.
fn hear(t: &mut Tester<Installer>, lines: Vec<String>, over: Option<Option<i32>>) {
    let run = t.app().install.run;
    let batch = Batch {
        lines,
        elapsed: Default::default(),
        over,
    };
    t.act(|app, ev| app.take(run, batch, ev));
}

/// A wizard on the confirm page, with everything chosen.
fn confirmed() -> Tester<Installer> {
    let mut t = wizard(system());
    t.act(|app, ev| {
        app.recipe.disk = "/dev/vda".into();
        app.account.username = "alex".into();
        app.go(Step::Confirm, Slide::None, ev);
        app.held = false;
    });
    t
}

#[test]
fn from_the_first_page_to_the_last() {
    let mut system = system();
    system.catalog = catalog();
    system.prerelease = Some("An experiment.".into());
    let mut t = wizard(system);
    assert_eq!(t.app().step, Step::TryOrInstall);
    assert!(!t.has("back"));
    t.click("install-now");
    assert_eq!(t.app().step, Step::Language);
    fill(&mut t, "search", "deutsch");
    t.click("row-de");
    assert_eq!(t.app().recipe.locale, "de_DE.UTF-8");
    next(&mut t, Step::Keyboard);
    fill(&mut t, "search", "german");
    t.click("row-de");
    next(&mut t, Step::Timezone);
    fill(&mut t, "search", "berlin");
    t.click("row-Europe/Berlin");
    next(&mut t, Step::Network);
    t.act(|app, _| app.network = Network::Offline);
    t.click("next");
    assert_eq!(t.app().step, Step::Network);
    t.act(|app, _| {
        app.network = Network::Online;
        app.checking_network = false;
    });
    next(&mut t, Step::Prerelease);
    assert!(t.reads("An experiment."));
    next(&mut t, Step::Disk);

    // It needs an image and a disk.
    t.click("next");
    assert_eq!(t.app().step, Step::Disk);
    fill(&mut t, "image-search", "atlas");
    t.click("image-registry.example/os/atlas:stable");
    t.click("disk-/dev/vda");
    next(&mut t, Step::Encryption);
    t.click("encryption-luks-passphrase");
    fill(&mut t, "passphrase", "correct horse");
    assert!(!t.app().may_leave());
    fill(&mut t, "passphrase-again", "correct horse");
    next(&mut t, Step::Account);
    assert!(!t.app().may_leave());
    fill(&mut t, "fullname", "Alex Example");
    fill(&mut t, "username", "alex");
    fill(&mut t, "password", "a password");
    fill(&mut t, "password-again", "a passwor");
    assert!(t.reads("Passwords do not match."));
    fill(&mut t, "password-again", "d");
    next(&mut t, Step::Confirm);

    // A second click that comes too soon installs nothing.
    t.click("next");
    assert_eq!(t.app().step, Step::Confirm);
    t.act(|app, _| {
        app.jobs.clear();
        app.checking_network = false;
        app.held = false;
    });
    assert!(t.reads("alex (Alex Example)"));
    assert!(!t.reads("correct horse"));
    let recipe = t.app().confirmed_recipe();
    assert_eq!(recipe["disk"], "/dev/vda");
    assert_eq!(recipe["encryption"]["passphrase"], "correct horse");
    assert_eq!(recipe["user"]["username"], "alex");
    assert_eq!(recipe["timezone"], "Europe/Berlin");
    next(&mut t, Step::Install);
    assert!(t.app().install.running);
    assert!(!t.has("back") && !t.has("next"));

    let said = half_way().map(str::to_owned).collect();
    hear(&mut t, said, None);
    assert!(t.reads("Partitioning disk"));
    assert_eq!(t.app().step, Step::Install);
    let key = format!(r#"{{"type":"recovery_key","key":"{KEY}"}}"#);
    let end = r#"{"type":"complete","message":"Done"}"#;
    hear(&mut t, vec![key, end.into()], Some(Some(0)));

    assert_eq!(t.app().step, Step::RecoveryKey);
    assert!(!t.has("back"));
    t.click("recovery-done");
    assert_eq!(t.app().step, Step::RecoveryKey);
    t.click("recovery-qr");
    assert!(t.app().install.qr_open);
    t.click("qr-done");
    t.click("recovery-kept");
    t.click("recovery-done");
    assert_eq!(t.app().step, Step::Done);
    assert!(t.app().install.succeeded());
    assert!(t.has("restart") && !t.has("back"));
    assert!(!t.app().install.shared_log().contains(KEY));
}

#[test]
fn an_exit_without_success_is_a_failure() {
    let mut t = confirmed();
    next(&mut t, Step::Install);
    let end = r#"{"type":"complete","message":"Done"}"#;
    hear(&mut t, vec![end.into()], Some(Some(3)));
    assert_eq!(t.app().step, Step::Done);
    assert!(!t.app().install.succeeded());
    assert!(t.reads("exit code 3"));
    t.click("retry");
    assert_eq!(t.app().step, Step::Disk);
    assert_eq!(t.app().install.outcome, None);
}

#[test]
fn stopping_asks_first() {
    let mut t = confirmed();
    next(&mut t, Step::Install);
    t.click("cancel");
    assert!(t.app().install.asking);
    t.click("keep");
    assert!(!t.app().install.cancelling && !t.app().install.asking);
    t.click("cancel");
    t.click("stop");
    assert!(t.app().install.cancelling);
    hear(&mut t, Vec::new(), Some(Some(130)));
    assert!(t.app().install.cancelled());
    assert!(t.reads("You stopped the installation."));
}

#[test]
fn the_window_stays_open_during_an_install() {
    let mut t = confirmed();
    t.act(|app, ev| assert!(app.may_close(ev)));
    next(&mut t, Step::Install);
    t.act(|app, ev| assert!(!app.may_close(ev)));
    assert!(t.app().install.asking);
}

#[test]
fn a_late_line_of_an_earlier_run_is_not_heard() {
    let mut t = confirmed();
    next(&mut t, Step::Install);
    let old = t.app().install.run - 1;
    let batch = Batch {
        lines: vec!["late".into()],
        elapsed: Default::default(),
        over: Some(Some(0)),
    };
    t.act(|app, ev| app.take(old, batch, ev));
    assert!(t.app().install.running);
    assert!(!t.reads("late"));
}

#[test]
fn the_keyboard_walks_but_never_installs() {
    let mut t = wizard(system());
    let press = |t: &mut Tester<Installer>, key: Key| {
        let mut key = KeyEvent {
            key,
            mods: Default::default(),
        };
        key.mods.alt = true;
        t.act(|app, ev| {
            app.key(&key, ev);
        });
    };
    press(&mut t, Key::Text("g".into()));
    assert_eq!(t.app().step, Step::Language);
    press(&mut t, Key::Right);
    assert_eq!(t.app().step, Step::Keyboard);
    press(&mut t, Key::Left);
    assert_eq!(t.app().step, Step::Language);
    press(&mut t, Key::Text("n".into()));
    assert_eq!(t.app().step, Step::Keyboard);

    let mut t = confirmed();
    assert!(t.app().may_leave());
    press(&mut t, Key::Right);
    assert_eq!(t.app().step, Step::Confirm);
    assert!(!t.app().install.running);
}

#[test]
fn what_fisherman_refuses_holds_the_page() {
    let mut t = confirmed();
    let problem = |field: &str| Problem {
        field: field.into(),
        code: "a_new_code".into(),
        message: format!("{field} is wrong"),
    };
    for field in ["hostname", "keyboard.layout", "user.username"] {
        t.act(|app, _| app.problems = vec![problem(field)]);
        assert!(!t.app().may_leave(), "{field}");
    }
    t.act(|app, _| app.problems = vec![problem("hostname")]);
    assert!(t.reads("hostname is wrong"));
    t.act(|app, _| app.problems.clear());
    assert!(t.app().may_leave());
}

#[test]
fn every_page_has_something_to_look_at() {
    for (name, step) in PAGES {
        let mut t = Tester::new(Installer::new(system(), None), app::LEAST);
        t.act(|app, ev| preview::show(app, name, step, ev));
        assert_eq!(t.app().step, step, "{name}");
        assert!(t.app().jobs.is_empty() || !t.app().pictured, "{name}");
        // A dialog is all there is to read while it is open.
        let words = match name {
            "cancel-confirm" => "Stop the Installation?".into(),
            "recovery-qr" => "QR code of the recovery key".into(),
            _ => step.name(),
        };
        assert!(t.reads(&words), "{name}");
    }
}
