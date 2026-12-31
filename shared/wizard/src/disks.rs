//! The disks to choose from, and what is on them.

use std::borrow::Cow;

use bootc_shared::fishermand::disk_title;
use bootc_shared::model::DiskInfo;
use bootc_shared::plan::format_size;
use bootc_shared::probe::{DiskData, Facts};
use serde_json::Value;

use crate::words;

/// What is needed when nothing says so, as the page of the deprecated command has it.
const LEAST: &str = "50 GiB";

/// A disk of the computer.
#[derive(Clone, Debug, PartialEq)]
pub struct Disk {
    pub info: DiskInfo,
    /// What is on it. Only the daemon says.
    pub data: Option<DiskData>,
    /// The systems that were found on it.
    pub systems: Vec<String>,
    pub serial: String,
    /// The partitions by their name and size, and the room between them. Only the daemon says.
    pub parts: Vec<(String, u64)>,
    /// Who made it, when the daemon lists it: its name is then made each time it is shown.
    vendor: Option<String>,
    /// It is too small, and this is how large it would have to be.
    pub needs: Option<String>,
}

impl Disk {
    /// What a person calls it.
    pub fn name(&self) -> Cow<'_, str> {
        let info = &self.info;
        match &self.vendor {
            Some(vendor) => Cow::Owned(disk_title(
                vendor,
                &info.model,
                &info.transport_label,
                &info.path,
            )),
            None => Cow::Borrowed(&info.title),
        }
    }

    /// Whether another system fits beside what is there.
    pub fn has_room(&self) -> bool {
        self.data.as_ref().is_some_and(DiskData::data_detected)
    }
}

/// What a disk has to have: what is said of any disk, whether it is listed or not.
pub(crate) fn least(facts: &Facts) -> String {
    let raw: Value = serde_json::from_str(&facts.raw).unwrap_or_default();
    let mut disks = raw["disks"].as_array().into_iter().flatten();
    let said = disks.find_map(|disk| disk["minimalSizeBytes"].as_u64().filter(|&n| n > 0));
    said.map_or_else(|| LEAST.into(), format_size)
}

/// What is on a disk; nothing for one without partitions.
fn parts(disk: &Value) -> Vec<(String, u64)> {
    let all = disk["existingData"]["partitions"].as_array();
    let all = all.map_or(&[][..], Vec::as_slice);
    if all.is_empty() {
        return Vec::new();
    }
    let part = |part: &Value| {
        let text = |key: &str| part[key].as_str().unwrap_or("").trim();
        // The label that a person gave it, or else what it is.
        let name = match (text("label"), text("fstype")) {
            ("", "") => text("path").to_owned(),
            ("", "vfat") => words::say(words::PART_BOOT),
            ("", "ntfs" | "BitLocker") => "Windows".into(),
            ("", "crypto_LUKS") => words::say(words::PART_ENCRYPTED),
            ("", kind) => kind.to_owned(),
            (label, _) => label.to_owned(),
        };
        (name, part["sizeBytes"].as_u64().unwrap_or(0))
    };
    let mut parts: Vec<_> = all.iter().map(part).collect();
    let free = disk["freeBytes"].as_u64().unwrap_or(0);
    // The gaps that every table of partitions leaves are no room.
    if free > disk["sizeBytes"].as_u64().unwrap_or(0) / 1000 {
        parts.push((words::say(words::PART_FREE), free));
    }
    parts
}

/// The disks a system can go on, and after them the ones that are too small for it.
pub fn list(facts: &Facts) -> Vec<Disk> {
    let raw: Value = serde_json::from_str(&facts.raw).unwrap_or_default();
    let disks = raw["disks"].as_array().map_or(&[][..], Vec::as_slice);
    let daemon = raw.get("protocolVersion").is_some();
    let about = |path: &str| disks.iter().find(|d| d["path"] == path);
    let text = |disk: &Value, key: &str| disk[key].as_str().unwrap_or("").trim().to_owned();
    let mut found = Vec::new();
    for (at, info) in facts.disks.iter().enumerate() {
        let own = about(&info.path).unwrap_or(&Value::Null);
        let systems = own["existingData"]["operatingSystems"].as_array();
        let systems = systems.into_iter().flatten().filter_map(Value::as_str);
        let least = own["minimalSizeBytes"].as_u64().unwrap_or(0);
        let small = own["sizeBytes"].as_u64().is_some_and(|size| size < least);
        found.push(Disk {
            info: info.clone(),
            data: facts.disk_data.get(at).cloned(),
            systems: systems.map(Into::into).collect(),
            serial: text(own, "serial"),
            parts: parts(own),
            vendor: daemon.then(|| text(own, "vendor")),
            needs: small.then(|| format_size(least)),
        });
    }
    // The daemon's names, and those of the command.
    let reason = |disk: &Value| {
        let reasons = [&disk["excludedReason"], &disk["excluded_reason"]];
        disk["eligible"] == false && reasons.iter().any(|r| *r == "too_small")
    };
    for disk in disks.iter().filter(|disk| reason(disk)) {
        let first = |keys: [&str; 2]| {
            let mut found = keys.iter().map(|key| text(disk, key));
            found.find(|text| !text.is_empty()).unwrap_or_default()
        };
        let path = text(disk, "path");
        let model = text(disk, "model");
        let own = disk["minimalSizeBytes"].as_u64().filter(|&n| n > 0);
        found.push(Disk {
            info: DiskInfo {
                title: match model.as_str() {
                    "" => path.clone(),
                    model => format!("{} {model}", text(disk, "vendor")).trim().into(),
                },
                path,
                model,
                size_label: first(["sizeLabel", "size_label"]),
                transport_label: first(["transport_label", "transport"]).to_uppercase(),
                removable: disk["removable"] == true,
            },
            data: None,
            systems: Vec::new(),
            serial: String::new(),
            parts: Vec::new(),
            vendor: None,
            needs: Some(own.map_or_else(|| least(facts), format_size)),
        });
    }
    found.sort_by_key(|disk| disk.needs.is_some());
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_disk_says_what_is_on_it() {
        let gib = 1_u64 << 30;
        let mut disk = serde_json::json!({
            "sizeBytes": 500 * gib, "freeBytes": 100 * gib,
            "existingData": { "partitions": [
                { "path": "/dev/sda1", "fstype": "vfat", "label": "SYSTEM", "sizeBytes": gib },
                { "path": "/dev/sda2", "fstype": "crypto_LUKS", "sizeBytes": 398 * gib },
                { "path": "/dev/sda3", "sizeBytes": gib },
            ] },
        });
        let named = |disk: &Value| {
            let parts = parts(disk).into_iter();
            parts
                .map(|(name, size)| (name, size / gib))
                .collect::<Vec<_>>()
        };
        let want = [
            ("SYSTEM", 1),
            ("Encrypted", 398),
            ("/dev/sda3", 1),
            ("Free space", 100),
        ];
        assert_eq!(
            named(&disk),
            want.map(|(name, size)| (name.to_owned(), size))
        );
        disk["freeBytes"] = serde_json::json!(1 << 20);
        assert_eq!(named(&disk).len(), 3);
        disk["existingData"]["partitions"] = serde_json::json!([]);
        assert!(named(&disk).is_empty());
    }

    #[test]
    fn small_disks_are_listed_last() {
        let probe = include_str!("../../probe/fixtures/laptop.json");
        let disks = list(&bootc_shared::probe::parse(probe).unwrap());
        let small: Vec<_> = disks
            .iter()
            .skip_while(|disk| disk.needs.is_none())
            .collect();
        assert!(
            small
                .iter()
                .all(|disk| disk.needs.as_deref() == Some(LEAST))
        );
        let small = small[0];
        assert_eq!(small.name(), "/dev/mmcblk0");
    }
}
