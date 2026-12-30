//! Fills a page as if the user had come to it, for a picture of it. The picks are the ones of
//! `tests/gui/capture-screens.py`, so that the two can be compared.

use adw::Event;
use bootc_shared::progress::Progress;
use bootc_shared::rules::Outcome;

use crate::app::Installer;
use crate::pages::{self, Page};
use crate::run;

const LANGUAGE: &str = "de_DE.UTF-8";
const KEYBOARD: &str = "de";
const TIMEZONE: &str = "Europe/Berlin";
/// The key of `shared/walkthrough/capture_fixtures.py`. It opens nothing.
const RECOVERY_KEY: &str = "mkta-rdcw-nnhu-fnbx-kwnv-oixz-ahhh-uahf";

pub fn fill(app: &mut Installer, page: Page, ev: &mut Event<'_>) {
    match page {
        Page::Confirm => {
            app.choices.locale = Some(LANGUAGE.into());
            app.choices.keyboard = Some(pages::keyboard::Layout::of_id(KEYBOARD));
            pages::timezone::pick_name(app, TIMEZONE, ev);
            pages::disk::pick(app, 0);
        }
        // An address that no network has (RFC 5737).
        Page::Companion => {
            let link = "https://192.0.2.10:8443/?token=0000000000000000000000000000000000000000";
            pages::companion::show_link(&mut app.ui, link, "192.0.2.10:8443");
        }
        Page::Timezone => pages::timezone::enter(app, ev),
        Page::Progress => {
            app.progress.running = true;
            app.progress.said = Progress::new(app.system.brand.name.as_str());
            for line in run::half_way() {
                pages::progress::line(app, line);
            }
        }
        Page::RecoveryKey => pages::recovery_key::set(app, RECOVERY_KEY),
        Page::Done => pages::done::set_result(app, &Outcome::Succeeded, Some(0)),
        _ => {}
    }
}
