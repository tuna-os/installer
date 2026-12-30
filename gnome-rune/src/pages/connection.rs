//! Waits for a network, when the image has to be downloaded.

use adw::Event;
use bootc_shared::preflight;

use super::Page;
use crate::app::Installer;
use crate::files::set_header;
use crate::i18n::tr;
use crate::system;

/// GNOME's settings first; `bootc-shared` has the order for the other desktops.
const SETTINGS: &str = "if command -v gnome-control-center >/dev/null 2>&1; then \
    exec gnome-control-center wifi; else exec nm-connection-editor; fi";

#[derive(Default)]
pub struct State {
    /// The user came here by Back, and a network takes them further back.
    pub going_back: bool,
    failed: bool,
    /// Counts the checks, so that a late answer to an earlier one is not used.
    run: u64,
}

pub fn build(app: &mut Installer) {
    app.ui
        .connect("conn-check/btn_recheck", "clicked", "conn-check.again");
    app.ui.connect(
        "conn-check/btn_network_settings",
        "clicked",
        "conn-check.settings",
    );
}

pub fn relabel(app: &mut Installer) {
    let failed = app.connection.failed;
    let (icon, title, subtitle) = if failed {
        (
            "network-wired-disconnected-symbolic",
            tr("No Internet Connection!"),
            tr("Installer requires an active internet connection"),
        )
    } else {
        (
            "content-loading-symbolic",
            tr("Checking Connection"),
            tr("Please wait until the connection check is done"),
        )
    };
    let values = [
        ("icon-name", icon),
        ("title", &title),
        ("subtitle", &subtitle),
    ];
    set_header(&mut app.ui, "conn-check", &values);
    app.ui.set("conn-check/btn_recheck", "visible", failed);
    app.ui
        .set("conn-check/btn_network_settings", "visible", failed);
}

pub fn enter(app: &mut Installer, ev: &mut Event<'_>) {
    app.connection.failed = false;
    app.connection.run += 1;
    let run = app.connection.run;
    relabel(app);
    let imgref = app.image_to_download();
    let job = move || preflight::check_connectivity(&imgref);
    app.background(ev, job, move |app, connected, ev| {
        if app.page() != Page::Connection || app.connection.run != run {
            return;
        }
        if !connected {
            app.connection.failed = true;
            relabel(app);
        } else if app.connection.going_back {
            app.back(ev);
        } else {
            app.advance(ev);
        }
    });
}

pub fn signal(app: &mut Installer, what: &str, ev: &mut Event<'_>) {
    match what {
        "again" => {
            app.connection.going_back = false;
            enter(app, ev);
        }
        "settings" => _ = system::spawn_on_host(&["sh", "-c", SETTINGS]),
        _ => {}
    }
}
