//! Fills a page as if somebody had come to it, for a picture of it. The choices are the ones of
//! `frontends/cosmic/src/capture.rs`, so that the two can be compared.

use bootc_shared::{fishermand, image_catalog, probe, rules};
use bootc_wizard::run;
use rune_libcosmic::prelude::*;

use crate::app::{Installer, Question};
use crate::page::Page;

const LOCALES: [&str; 10] = [
    "en_US", "en_GB", "fr_FR", "de_DE", "es_ES", "it_IT", "pt_BR", "nl_NL", "ja_JP", "zh_CN",
];
const KEYMAPS: [&str; 10] = ["us", "gb", "fr", "de", "es", "it", "br", "jp", "ru", "cn"];
const TIMEZONES: [&str; 5] = [
    "Europe/Berlin",
    "Europe/Paris",
    "Europe/Rome",
    "America/New_York",
    "Asia/Tokyo",
];
/// These open nothing.
const PASSPHRASE: &str = "correct horse battery staple";
const PASSWORD: &str = "tr0ub4dor and 3";
const RECOVERY_KEY: &str = "mkta-rdcw-nnhu-fnbx-kwnv-oixz-ahhh-uahf";

/// The pictures that show a page in another state, and that page.
const STATES: [(&str, Page); 8] = [
    ("cancel", Page::Installing),
    ("installing-details", Page::Installing),
    ("cancelled", Page::Done),
    ("offline", Page::Network),
    ("failed", Page::Done),
    ("recovery-key-failed", Page::RecoveryKey),
    ("recovery-key-qr", Page::RecoveryKey),
    ("handoff-failed", Page::Handoff),
];

/// The page for `--page name`.
pub fn find(name: &str) -> Option<Page> {
    let mut pages = Page::ORDER.into_iter();
    let page = pages.find(|p| p.slug() == name);
    page.or_else(|| STATES.iter().find(|s| s.0 == name).map(|s| s.1))
}

/// Every name that `--page` takes.
pub fn names() -> impl Iterator<Item = &'static str> {
    let pages = Page::ORDER.into_iter().map(Page::slug);
    pages.chain(STATES.iter().map(|s| s.0))
}

/// Shows `name`, with everything filled that comes before it.
pub fn fill(app: &mut Installer, name: &str) {
    let Some(page) = find(name) else { return };
    app.preview = true;
    app.apply_probe(probe::run());
    for page in Page::ORDER.into_iter().take(page.index() + 1) {
        fill_page(app, page);
    }
    app.page = page;
    match name {
        "cancel" => app.request_cancel(),
        "installing-details" => app.show_details = true,
        "cancelled" => end(app, rules::install_outcome(Some(130), false)),
        "offline" => app.net_online = Some(false),
        // An event as the daemon sends it when the disk goes away.
        "failed" => {
            end(app, rules::Outcome::Failed);
            app.progress.reset();
            let event = serde_json::json!({
                "event": "failed", "stepId": "install_os", "stepIndex": 5, "totalSteps": 10,
                "overallPct": 40, "message": "the target disk disappeared",
                "reason": "device_lost", "nextAction": "choose_another_disk",
            });
            fishermand::apply_install_event(&mut app.progress, &mut app.log, &event);
            app.daemon_failure = app.progress.error.as_ref().map(|e| e.code.clone());
        }
        "recovery-key-failed" => {
            app.progress.reset();
            app.recovery_error = Some("io.systemd.CryptEnroll.VolumeUnderForeignManagement".into());
        }
        "recovery-key-qr" => app.question = Some(Question::Qr),
        "handoff-failed" => app.handoff_error = Some("io.tunaos.Fisherman.NotInstalled".into()),
        _ => {}
    }
}

/// The widget that has the focus in the picture of the current frontend.
pub fn focus(page: Page, ev: &mut Event<'_>) {
    if page == Page::Encryption {
        ev.focus("passphrase");
    }
}

fn end(app: &mut Installer, outcome: rules::Outcome) {
    app.installing = false;
    app.install_ok = outcome == rules::Outcome::Succeeded;
    app.install_cancelled = outcome == rules::Outcome::Cancelled;
}

fn fill_page(app: &mut Installer, page: Page) {
    match page {
        Page::Image => app.use_catalog(image_catalog::load_catalog().unwrap_or_default()),
        Page::Language => {
            app.locales.all = LOCALES.map(|l| format!("{l}.UTF-8")).into();
            app.pick_locale(Some(3));
        }
        Page::Keyboard => {
            app.keymaps.all = KEYMAPS.map(String::from).into();
            app.pick_keymap(Some(3));
        }
        Page::Timezone => {
            app.timezones.all = TIMEZONES.map(String::from).into();
            app.pick_timezone(Some(0));
        }
        Page::Network => app.net_online = Some(true),
        Page::Encryption => {
            app.choose_encryption("luks-passphrase");
            app.recipe.encryption.passphrase = PASSPHRASE.into();
            app.passphrase_confirm = PASSPHRASE.into();
        }
        Page::Account => app.edit_account(|a| {
            a.username = "alex".into();
            a.fullname = "Alex Example".into();
            a.password = PASSWORD.into();
            a.confirm = PASSWORD.into();
        }),
        Page::Installing => {
            app.installing = true;
            app.progress.reset();
            for line in run::half_way() {
                if let Some(shown) = app.progress.consume(line) {
                    app.log.push_str(&shown);
                    app.log.push('\n');
                }
            }
        }
        // Through what reads fisherman's own.
        Page::RecoveryKey => {
            end(app, rules::Outcome::Succeeded);
            let event = serde_json::json!({
                "type": "recovery_key", "key": RECOVERY_KEY,
                "timestamp": "2026-01-01T00:00:00Z", "elapsed_ms": 1000,
            });
            app.progress.consume(&event.to_string());
        }
        _ => {}
    }
}
