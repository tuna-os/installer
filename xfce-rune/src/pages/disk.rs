//! Which disk, and whether what is on it stays.

use bootc_shared::fishermand;
use bootc_shared::model::DiskInfo;
use bootc_shared::plan::format_size;
use bootc_shared::probe::{self, DiskData, Facts};
use bootc_shared::rules::InstallMode;
use rune_xfce::rune::{El, col};
use rune_xfce::{
    Build, Button, Event, Radio, RadioGroup, Style, actions, label, unmarked, warning,
};
use serde_json::Value;

use super::page;
use crate::app::Installer;
use crate::gate;
use crate::i18n::{tr, tr_with};
use crate::system::probe_daemon;

/// A disk that can be picked.
#[derive(Clone, Debug)]
pub struct Candidate {
    pub disk: DiskInfo,
    /// What is on it. Only the daemon says.
    pub data: Option<DiskData>,
    systems: Vec<String>,
}

fn candidates(facts: &Facts) -> Vec<Candidate> {
    let raw: Value = serde_json::from_str(&facts.raw).unwrap_or_default();
    let systems = |path: &str| {
        let mut disks = raw["disks"].as_array().into_iter().flatten();
        let disk = disks.find(|d| d["path"] == path);
        let found = disk.and_then(|d| d["existingData"]["operatingSystems"].as_array());
        let found = found.into_iter().flatten().filter_map(Value::as_str);
        found.map(Into::into).collect()
    };
    let disks = facts.disks.iter().enumerate();
    disks
        .map(|(at, disk)| Candidate {
            disk: disk.clone(),
            data: facts.disk_data.get(at).cloned(),
            systems: systems(&disk.path),
        })
        .collect()
}

/// The disks the daemon found too small, in words.
fn too_small(facts: &Facts) -> Vec<String> {
    let raw: Value = serde_json::from_str(&facts.raw).unwrap_or_default();
    let disks = raw["disks"].as_array().into_iter().flatten();
    let small = disks.filter(|d| d["eligible"] == false && d["excludedReason"] == "too_small");
    small
        .map(|disk| {
            let text = |key: &str| disk[key].as_str().unwrap_or("").trim();
            let name = format!("{} {}", text("vendor"), text("model"));
            let path = text("path");
            let title = Some(name.trim()).filter(|n| !n.is_empty()).unwrap_or(path);
            let minimum = disk["minimalSizeBytes"].as_u64().unwrap_or(0);
            tr_with(
                "{title} ({path}) — needs at least {minimum}",
                &[
                    ("title", title),
                    ("path", path),
                    ("minimum", &format_size(minimum)),
                ],
            )
        })
        .collect()
}

pub fn enter(app: &mut Installer, _: &mut Event<'_>) {
    app.candidates = candidates(&app.system.facts);
    app.disk_error = app.system.probe_error.clone().unwrap_or_default();
    if app.disk().is_none() {
        // The daemon's user names the disk to erase when there are several.
        let one = !app.system.daemon || app.candidates.len() == 1;
        let first = app.candidates.first().filter(|_| one);
        app.disk = first.map(|c| c.disk.path.clone());
    }
}

/// Looks for disks again, for one that was plugged in.
fn rescan(app: &mut Installer, ev: &mut Event<'_>) {
    let daemon = app.system.daemon;
    let job = move || if daemon { probe_daemon() } else { probe::run() };
    app.background(ev, job, |app, facts, ev| {
        match facts {
            Ok(facts) => {
                app.system.facts = facts;
                app.system.probe_error = None;
            }
            Err(error) => app.system.probe_error = Some(error),
        }
        enter(app, ev);
    });
}

pub fn power_off(app: &mut Installer, ev: &mut Event<'_>) {
    if !app.system.daemon || app.system.demo {
        return gate::power_off();
    }
    let off = || fishermand::power_off(&mut fishermand::connect("io.systemd.Shutdown")?, false);
    app.ask_daemon(ev, off, |_, done, _| {
        if done.is_none() {
            gate::power_off();
        }
    });
}

fn row_of(disk: &DiskInfo) -> String {
    let parts = [
        &disk.title,
        &disk.path,
        &disk.size_label,
        &disk.transport_label,
    ];
    let parts = parts.into_iter().filter(|part| !part.is_empty());
    parts.cloned().collect::<Vec<_>>().join("    ")
}

pub fn view(app: &Installer, b: &mut Build<'_, Installer>) -> El {
    let title = tr_with(
        "Where should {product} be installed?",
        &[("product", app.system.product())],
    );
    let mut list = col().w_full().py(4.0).gap(8.0);
    if app.candidates.is_empty() {
        let words = match app.disk_error.as_str() {
            "" => tr("No disk of at least 50 GiB was found. Connect one to install to."),
            error => tr_with("Could not detect disks: {error}", &[("error", error)]),
        };
        list = list.child(warning(b, words));
    } else {
        let radio = |c: &Candidate| Radio::new(&c.disk.path, row_of(&c.disk));
        let group = RadioGroup::new("disk", title.clone(), app.candidates.iter().map(radio))
            .current(app.disk.as_ref())
            .gaps(8.0, 0.0)
            .on_select(|app: &mut Installer, path, _| {
                app.disk = Some(path);
                app.mode = InstallMode::Erase;
            });
        list = list.child(group.build(b));
    }
    if app.system.daemon {
        let ink = Style::of(b).insensitive_fg;
        for words in too_small(&app.system.facts) {
            list = list.child(label(b, words).color(ink));
        }
    }
    if app.candidates.is_empty() {
        let again = Button::new("rescan", unmarked(&tr("_Rescan"))).on_press(rescan);
        let off = Button::new("power-off", unmarked(&tr("_Power off"))).on_press(power_off);
        list = list.child(actions([again.build(b), off.build(b)]));
    }
    let all = page(b, title).child(list);
    let Some(disk) = app.disk() else {
        return all;
    };
    let words = tr_with(
        "Everything on {title} ({path}) will be erased.",
        &[("title", &disk.title), ("path", &disk.path)],
    );
    // At the bottom of the page.
    all.child(col().grow(1.0).mb(-12.0))
        .child(warning(b, words))
}

fn data(app: &Installer) -> Option<(&Candidate, &DiskData)> {
    let path = app.disk.as_ref()?;
    let found = app.candidates.iter().find(|c| c.disk.path == *path)?;
    Some((found, found.data.as_ref()?))
}

/// Whether the disk has data and room for another system beside it.
pub fn offers_free_space(app: &Installer) -> bool {
    let data = data(app).map(|(_, data)| data);
    app.system.daemon && data.is_some_and(|d| d.data_detected() && d.minimal_bytes > 0)
}

impl Installer {
    /// Whether the disk has data and no room, so that it can only be erased.
    pub fn must_erase(&self) -> bool {
        let data = data(self).map(|(_, data)| data);
        self.system.daemon && data.is_some_and(|d| d.has_data && !d.data_detected())
    }
}

pub fn wipe(app: &Installer, b: &mut Build<'_, Installer>) -> El {
    let found = data(app).map(|(c, _)| c.systems.join(", "));
    let found = found.filter(|systems| !systems.is_empty());
    let words = tr_with(
        "{title} holds {found}. Keep it and install into the free space, or erase the whole disk.",
        &[
            ("title", app.disk().map_or("", |disk| &disk.title)),
            ("found", &found.unwrap_or_else(|| tr("a partitioned disk"))),
        ],
    );
    let choices = [
        Radio::new("free_space", tr("Install to Free Space")),
        Radio::new("erase", tr("Use Entire Disk")),
    ];
    let title = tr("Existing data found");
    let group = RadioGroup::new("wipe", title.clone(), choices)
        .current(Some(app.mode.daemon_name()))
        .on_select(|app: &mut Installer, id, _| {
            app.mode = match id.as_str() {
                "free_space" => InstallMode::FreeSpace,
                _ => InstallMode::Erase,
            };
        });
    page(b, title).child(label(b, words)).child(group.build(b))
}
