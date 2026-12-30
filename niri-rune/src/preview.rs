//! Fills a page as if the user had come to it, for a picture of it. The picks are the ones of
//! `frontends/niri/tests/gui/capture-screens.py`, so that the two can be compared.

use bootc_shared::preflight::SessionRegion;
use bootc_shared::rules::Outcome;
use bootc_shared::{image_catalog, probe, source_check};
use bootc_wizard::run;
use rune_dux::rune_desktop::Event;
use serde_json::json;

use crate::app::{Installer, Page};
use crate::choices::Pick;
use crate::host::{Disk, Probed, Session, Source};
use crate::install::Handoff;

/// The key of `shared/walkthrough/capture_fixtures.py`. It opens nothing.
const RECOVERY_KEY: &str = "mkta-rdcw-nnhu-fnbx-kwnv-oixz-ahhh-uahf";

/// The pictures, by the names that `frontends/niri/docs/screenshots` has for them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Screen(&'static str, Page);

pub const SCREENS: [Screen; 22] = [
    Screen("welcome", Page::Welcome),
    Screen("session", Page::Session),
    Screen("source", Page::Source),
    Screen("disk", Page::Disk),
    Screen("encryption", Page::Encryption),
    Screen("account", Page::Account),
    Screen("confirm", Page::Confirm),
    Screen("progress", Page::Progress),
    Screen("done", Page::Done),
    Screen("recovery", Page::RecoveryKey),
    Screen("tour", Page::Done),
    Screen("cancel-confirm", Page::Progress),
    Screen("cancelled", Page::Done),
    Screen("offline", Page::Source),
    Screen("rst", Page::IntelRst),
    Screen("wipe", Page::ExistingData),
    Screen("prerelease", Page::Prerelease),
    Screen("eula", Page::Terms),
    Screen("recovery-qr", Page::RecoveryKey),
    Screen("handoff", Page::Handoff),
    Screen("qr", Page::RecoveryKey),
    Screen("failed", Page::Done),
];

impl Screen {
    pub fn find(name: &str) -> Option<Self> {
        SCREENS.into_iter().find(|s| s.0 == name)
    }

    /// Whether the page is one of an install by the daemon.
    pub fn has_daemon(self) -> bool {
        ["recovery-qr", "handoff", "qr"].contains(&self.0)
    }

    pub fn fill(self, app: &mut Installer, ev: &mut Event<'_>) {
        let Self(name, page) = self;
        app.pictured = true;
        app.probed(probe::run().map(|facts| Probed {
            disks: facts.disks.iter().map(disk).collect(),
            facts,
            ..Default::default()
        }));
        app.choices.disk = app.probe.disks.first().cloned();
        let facts = &mut app.probe.facts;
        facts.is_live = true;
        facts.unmet = Vec::new();
        app.choices.encryption = "none".into();
        app.region.load(session());
        app.region.install.timezone = "Europe/Berlin".into();
        app.network.online = Some(true);
        app.set_catalog(image_catalog::load_catalog().unwrap_or_default(), None, ev);
        pick(app, "Stable", ev);
        let choices = &mut app.choices;
        choices.username = "alex".into();
        choices.full_name = "Alex Example".into();
        choices.password = "capture".into();
        choices.password_again = "capture".into();
        app.page = page;
        self.keep(app);
        match name {
            "welcome" => app.probe.facts.unmet = vec!["ram".into(), "cpu".into()],
            "confirm" => summary(app),
            "offline" => {
                pick(app, "Edge", ev);
                app.network.online = Some(false);
            }
            "wipe" => app.choices.enter_existing_data(),
            "rst" | "prerelease" | "eula" => {}
            "progress" | "cancel-confirm" => {
                run::half_way().for_each(|line| app.install.line(line));
                app.install.running = name == "cancel-confirm";
                app.overlays.cancel = name == "cancel-confirm";
            }
            "cancelled" => app.install.outcome = Some(Outcome::Cancelled),
            "failed" => app.install.outcome = Some(Outcome::Failed),
            _ => app.install.outcome = Some(Outcome::Succeeded),
        }
        match name {
            "tour" => app.overlays.tour = true,
            "qr" => app.overlays.qr = true,
            "handoff" => {
                app.probe.facts.handoff_mode = "migrate".into();
                app.install.handoff = Handoff::Done(true);
            }
            _ => {}
        }
        app.network.checking = false;
    }

    /// What the script leaves from the pictures before this one, which says how many steps there
    /// are.
    fn keep(self, app: &mut Installer) {
        let at = SCREENS.iter().position(|s| *s == self).unwrap_or(0) + 1;
        if (10..=12).contains(&at) || (19..=21).contains(&at) {
            app.choices.encryption = "tpm2-luks".into();
            app.install.progress.recovery_key = RECOVERY_KEY.into();
        }
        app.probe.facts.intel_rst = at >= 15;
        if at >= 16
            && let Some(disk) = &mut app.choices.disk
        {
            disk.data.has_data = true;
            disk.data.free_bytes = 992_137_445_376;
            disk.data.minimal_bytes = 21_474_836_480;
        }
        if at >= 17 {
            app.release.0 = "pre-release".into();
        }
        if at >= 18 {
            let text = "Example Terms of Use.\n\nThese terms govern the trial of this image.";
            app.terms = Some(Ok(text.into()));
        }
    }
}

fn disk(info: &bootc_shared::model::DiskInfo) -> Disk {
    Disk {
        info: info.clone(),
        ..Default::default()
    }
}

fn pick(app: &mut Installer, name: &str, ev: &mut Event<'_>) {
    if let Some(at) = app.leaves().iter().position(|leaf| leaf.name == name) {
        app.pick_image(Pick::Leaf(at), ev);
    }
}

fn session() -> Session {
    let list = |items: &[&str]| items.iter().map(|i| (*i).to_owned()).collect();
    Session {
        now: SessionRegion {
            locale: "en_US.UTF-8".into(),
            keyboard: "us".into(),
            timezone: "Europe/Berlin".into(),
        },
        locales: list(&["en_US.UTF-8", "de_DE.UTF-8"]),
        keymaps: list(&["us", "de"]),
        timezones: list(&["UTC", "Europe/Berlin"]),
    }
}

/// What fisherman says of the install, as the stubs of the QML frontend do.
fn summary(app: &mut Installer) {
    app.summary.plan = Some(json!({
        "target": { "disk": "/dev/sda", "identity": {
            "model": "Samsung SSD 870 EVO 500GB",
            "serial": "FIXTURE-SDA-SERIAL",
            "size_bytes": 500_107_862_016_u64,
        } },
        "destroys": [{ "device": "/dev/sda", "effect": "wipe_disk" }],
    }));
    let request = source_check::Request::from_recipe(&app.recipe(), true);
    let output = probe::run_output(&[]).ok();
    app.summary.source = Some(Source {
        check: source_check::check(output.as_deref(), &request),
        store: source_check::bootc_store(output.as_deref()),
    });
}
