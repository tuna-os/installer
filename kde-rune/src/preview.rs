//! Pages filled as if the user had come to them, for a picture. The choices are the ones of
//! `frontends/kde/tests/capture.cpp`, so that the two can be compared.

use bootc_shared::rules::Outcome;
use bootc_wizard::run::half_way;
use rune_plasma::Event;

use crate::installer::{Installer, Region};
use crate::steps::{Slide, Step};

/// The name of each picture, as in `frontends/kde/docs/screenshots/texts.json`.
pub const PAGES: [(&str, Step); 22] = [
    ("requirements", Step::Requirements),
    ("tryorinstall", Step::TryOrInstall),
    ("language", Step::Language),
    ("keyboard", Step::Keyboard),
    ("timezone", Step::Timezone),
    ("network", Step::Network),
    ("prerelease", Step::Prerelease),
    ("eula", Step::Eula),
    ("rst", Step::Rst),
    ("disk", Step::Disk),
    ("wipefree", Step::WipeOrFree),
    ("encryption", Step::Encryption),
    ("account", Step::Account),
    ("confirm", Step::Confirm),
    ("install", Step::Install),
    ("recovery", Step::RecoveryKey),
    ("handoff", Step::Handoff),
    ("done", Step::Done),
    ("cancel-confirm", Step::Install),
    ("cancelled", Step::Done),
    ("failed", Step::Done),
    ("recovery-qr", Step::RecoveryKey),
];

/// The key of `shared/walkthrough/capture_fixtures.py`. It opens nothing.
const KEY: &str = r#"{"type":"recovery_key","key":"mkta-rdcw-nnhu-fnbx-kwnv-oixz-ahhh-uahf"}"#;

pub fn find(name: &str) -> Option<Step> {
    PAGES
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, step)| *step)
}

/// Shows the page called `name`, with the example's choices.
pub fn show(app: &mut Installer, name: &str, step: Step, ev: &mut Event<'_>) {
    app.pictured = true;
    app.recipe.disk = "/dev/nvme0n1".into();
    app.recipe.image = "ghcr.io/tuna-os/albacore:kde".into();
    app.recipe.choose_encryption("luks-passphrase");
    app.account.fullname = "Alex Example".into();
    app.account.username = "alex".into();
    app.account.password = "account password 42".into();
    app.account.again = app.account.password.clone();
    app.sync_user();
    app.pick(Region::Language, "en".into());
    app.pick(Region::Keyboard, "us".into());
    app.pick(Region::Timezone, "Europe/Berlin".into());

    let install = &mut app.install;
    for line in half_way() {
        install.hear(line);
    }
    install.asking = name == "cancel-confirm";
    install.qr_open = name == "recovery-qr";
    let (outcome, code) = match name {
        "cancelled" => (Outcome::Cancelled, 130),
        "failed" => (Outcome::Failed, 1),
        _ => (Outcome::Succeeded, 0),
    };
    // The pages before the install count their steps as if there had been none.
    if matches!(step, Step::RecoveryKey | Step::Handoff | Step::Done) {
        install.outcome = Some(outcome);
        install.code = code;
    }
    if step == Step::RecoveryKey {
        install.hear(KEY);
    }
    app.go(step, Slide::None, ev);
    app.held = false;
}
