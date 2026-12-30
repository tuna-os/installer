//! Goes through the wizard by itself, from the welcome to the last page, for the end-to-end
//! test. It is only in a build with the feature `e2e`, which nobody ships.
//!
//! It fills in what a person would and presses the same buttons, so everything after that is
//! what the installer always does. `tests/e2e/run_gnome_rune.py` starts it and judges it.

use std::time::Duration;

use adw::{Event, Handle};

use crate::app::Installer;
use crate::pages::{Page, disk, encryption, keyboard, language, timezone};

const FULLNAME: &str = "E2E User";
const USERNAME: &str = "e2euser";
/// It opens nothing: `shared/e2e/test-credentials.json` has it too.
const PASSWORD: &str = "e2e-password";

/// Not what an image has without being asked, so that the booted system shows that they were.
const LOCALE: &str = "de_DE.UTF-8";
const KEYBOARD: &str = "de";
const TIMEZONE: &str = "Europe/Berlin";

/// How long a page is there before the next step on it.
const STEP: Duration = Duration::from_millis(400);

/// Starts, when `BOOTC_TEST` is set.
pub fn start(handle: Handle<Installer>) {
    if std::env::var_os("BOOTC_TEST").is_none() {
        return;
    }
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(STEP);
            handle.update(step);
        }
    });
}

fn step(app: &mut Installer, ev: &mut Event<'_>) {
    let page = app.page();
    println!("[e2e] {}", page.id());
    let signal = |app: &mut Installer, what: &str, ev: &mut Event<'_>| {
        page.signal(app, what, "", ev);
        app.refresh();
    };
    match page {
        // These two go on when they are done.
        Page::Connection | Page::Progress => {}
        Page::Welcome => app.advance(ev),
        Page::Language if app.choices.locale.as_deref() != Some(LOCALE) => {
            let german = language::all().iter().position(|(id, _)| id == LOCALE);
            language::pick(app, german.expect("a language of the list"), ev);
        }
        Page::Keyboard if app.choices.keyboard != Some(keyboard::Layout::of_id(KEYBOARD)) => {
            app.choices.keyboard = Some(keyboard::Layout::of_id(KEYBOARD));
            app.refresh();
        }
        Page::Timezone if app.choices.timezone.as_deref() != Some(TIMEZONE) => {
            timezone::pick_name(app, TIMEZONE, ev);
        }
        Page::Disk if app.choices.disk.is_empty() => {
            disk::pick(app, 0);
            app.next(ev);
        }
        Page::Disk => signal(app, "apply", ev),
        Page::Encryption if app.choices.encryption != "none" => {
            encryption::pick(app, "none");
            app.refresh();
        }
        Page::User if app.ui.string("user/password_entry", "text").is_empty() => {
            for (entry, text) in [
                ("fullname_entry", FULLNAME),
                ("username_entry", USERNAME),
                ("password_entry", PASSWORD),
                ("password_confirmation", PASSWORD),
            ] {
                app.ui.set(&page.inner(entry), "text", text);
            }
            signal(app, "username", ev);
        }
        Page::Confirm if page.complete(app) => signal(app, "install", ev),
        Page::Confirm => {}
        Page::RecoveryKey => app.advance(ev),
        Page::Done => {
            let said = |name| app.ui.string(&page.inner("page_header"), name);
            println!("[e2e] title: {}", said("title"));
            let succeeded = app.ui.bool(&page.inner("btn_reboot"), "visible");
            println!("[e2e] succeeded: {succeeded}");
            ev.close();
        }
        _ => app.next(ev),
    }
}
