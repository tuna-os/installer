//! Which disk to install to.

use bootc_shared::model::DiskInfo;
use bootc_shared::plan;
use bootc_shared::probe::DiskData;
use bootc_shared::rules::InstallMode;
use rune_pantheon::rune::{El, col};
use rune_pantheon::{Build, Button, Event, RadioButton, Style, rune};
use serde_json::Value;

use super::{Page, button_bar, warning};
use crate::app::Installer;
use crate::i18n::{tr, tr_with};
use crate::system;

impl Installer {
    pub fn picked_disk(&self) -> Option<&DiskInfo> {
        self.system.facts.disks.get(self.disk?)
    }

    /// The first disk is as good as any, unless the daemon erases it without the plan that the
    /// confirm page else shows.
    pub fn pick_first_disk(&mut self) {
        let disks = self.system.facts.disks.len();
        let take = if self.daemon { disks == 1 } else { disks > 0 };
        self.disk = take.then_some(0);
    }

    /// What is on the picked disk. Only the daemon knows.
    fn disk_data(&self) -> Option<&DiskData> {
        let data = self.system.facts.disk_data.get(self.disk?);
        data.filter(|_| self.daemon)
    }

    /// Whether the user can choose to keep what is on the disk.
    pub fn has_room_beside_data(&self) -> bool {
        let room = |data: &DiskData| data.minimal_bytes > 0 && data.data_detected();
        self.disk_data().is_some_and(room)
    }

    pub fn install_mode(&self) -> InstallMode {
        match self.has_room_beside_data() {
            true => self.wipe,
            false => InstallMode::Erase,
        }
    }

    /// Whether the disk holds something that has to go, with no choice.
    pub fn erase_is_forced(&self) -> bool {
        self.disk_data().is_some_and(|data| data.has_data) && !self.has_room_beside_data()
    }
}

/// Looks for disks again.
fn rescan(app: &mut Installer, ev: &mut Event<'_>) {
    let daemon = app.daemon;
    app.background(
        ev,
        move || system::probe(daemon),
        |app, facts, _| {
            match facts {
                Ok(facts) => {
                    app.system.probe_error = None;
                    app.system.facts = facts;
                }
                Err(error) => app.system.probe_error = Some(error),
            }
            app.pick_first_disk();
        },
    );
}

/// The disks that are too small, which the daemon reports.
fn too_small(raw: &str) -> Vec<String> {
    let probe: Value = serde_json::from_str(raw).unwrap_or_default();
    let disks = probe.get("disks").and_then(Value::as_array);
    let disks = disks.map(Vec::as_slice).unwrap_or_default();
    let text = |disk: &Value, key: &str| {
        let text = disk.get(key).and_then(Value::as_str);
        text.unwrap_or_default().trim().to_owned()
    };
    let unfit = disks.iter().filter(|disk| {
        // The medium itself or a DVD drive isn't a disk that could be made to fit.
        disk.get("eligible") == Some(&Value::Bool(false))
            && ["", "too_small"].contains(&&*text(disk, "excludedReason"))
    });
    unfit
        .map(|disk| {
            let (path, model) = (text(disk, "path"), text(disk, "model"));
            let least = disk.get("minimalSizeBytes").and_then(Value::as_u64);
            let least = plan::format_size(least.unwrap_or(0));
            let title = if model.is_empty() { &path } else { &model };
            tr_with(
                "{title} ({path}) — needs at least {minimum}",
                &[("title", title), ("path", &path), ("minimum", &least)],
            )
        })
        .collect()
}

pub fn view(app: &Installer, content: El, b: &mut Build<'_, Installer>) -> El {
    let mut list = RadioButton::<Installer>::group("disks", Page::Destination.title()).gap(6.0);
    for (i, disk) in app.system.facts.disks.iter().enumerate() {
        let parts = [
            &disk.title,
            &disk.path,
            &disk.size_label,
            &disk.transport_label,
        ];
        let parts: Vec<&str> = parts
            .map(String::as_str)
            .into_iter()
            .filter(|p| !p.is_empty())
            .collect();
        let radio = RadioButton::new(format!("disk-{i}"), parts.join("    "), app.disk == Some(i))
            .on_select(move |app: &mut Installer, _| app.disk = Some(i));
        list = list.child(radio.build(b));
    }
    if app.daemon {
        let s = Style::new(b.look);
        for words in too_small(&app.system.facts.raw) {
            let words = rune::text(words).font(s.body()).color(s.insensitive());
            list = list.child(words.wrap().w_full());
        }
    }
    if app.system.facts.disks.is_empty() {
        let words = match &app.system.probe_error {
            Some(error) => tr_with("Could not detect disks: {error}", &[("error", error)]),
            None => tr("No disk of at least 50 GiB was found. Connect one to install to."),
        };
        let again = Button::new("rescan", tr("Rescan")).on_press(rescan);
        let off = Button::new("power-off", tr("Power off"))
            .on_press(|app: &mut Installer, ev| app.power_off(ev));
        list = list
            .child(warning(words, b))
            .child(button_bar().child(again.build(b)).child(off.build(b)));
    }
    let content = content.child(col().w_full().grow(1.0).child(list));
    let Some(disk) = app.picked_disk() else {
        return content;
    };
    let words = tr_with(
        "Everything on {title} ({path}) will be erased.",
        &[("title", &disk.title), ("path", &disk.path)],
    );
    content.child(warning(words, b))
}

/// The names of the systems on the picked disk.
pub fn systems(app: &Installer) -> Vec<String> {
    let probe: Value = serde_json::from_str(&app.system.facts.raw).unwrap_or_default();
    let path = app.picked_disk().map_or("", |disk| &disk.path);
    let disks = probe.get("disks").and_then(Value::as_array);
    let disk = disks
        .into_iter()
        .flatten()
        .find(|disk| disk.get("path").and_then(Value::as_str) == Some(path));
    let systems = disk.and_then(|d| d.pointer("/existingData/operatingSystems"));
    let systems = systems.and_then(Value::as_array).into_iter().flatten();
    systems
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}
