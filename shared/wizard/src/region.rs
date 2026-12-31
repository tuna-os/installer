//! The languages, keyboards and time zones to choose from, and the ones this session has.

use std::collections::BTreeSet;
use std::path::Path;

use bootc_shared::{names, preflight};

use crate::keyboard::Layout;

/// Values for the recipe, each with what a person reads.
pub type List = Vec<(String, String)>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Region {
    Language,
    Keyboard,
    Timezone,
}

/// The lists, and what the session has now; empty where it says nothing. Each is in the order
/// of [`Region`].
#[derive(Clone, Debug, Default)]
pub struct Regions {
    pub lists: [List; 3],
    pub current: [String; 3],
}

impl Regions {
    pub fn list(&self, region: Region) -> &List {
        &self.lists[region as usize]
    }

    /// What a value is called.
    pub fn name(&self, region: Region, value: &str) -> String {
        let found = self.list(region).iter().find(|(own, _)| own == value);
        found.map_or_else(|| value.to_owned(), |(_, name)| name.clone())
    }

    /// The lists of `localectl` and `timedatectl`, or what the files of the system say where
    /// those are missing.
    pub fn load() -> Self {
        let session = preflight::load_session_region();
        let mut languages = preflight::load_locales();
        if languages.is_empty() {
            languages.push("en_US.UTF-8".into());
        }
        let mut layouts = xkb_layouts();
        if layouts.is_empty() {
            // The list has the names alone; the layout's own is for the recipe.
            let name = |id: &str| {
                let name = names::keymap(id);
                name.trim_end_matches(&format!(" ({id})")).to_owned()
            };
            let ids = preflight::load_keymaps();
            layouts = ids.into_iter().map(|id| (id.clone(), name(&id))).collect();
        }
        if layouts.is_empty() {
            layouts = USUAL.map(|id| (id.into(), names::keymap(id))).into();
        }
        let mut zones = preflight::load_timezones();
        if zones.is_empty() {
            zones = zoneinfo();
        }
        let zone = first([session.timezone, localtime(), "UTC".into()]);
        let zones = one_name_each(zones, &zone, &TABLES.map(read));
        let sorted = |mut list: List| {
            list.sort_by_key(|(_, name)| name.to_lowercase());
            list
        };
        let named = |values: Vec<String>, name: fn(&str) -> String| {
            sorted(values.into_iter().map(|v| (v.clone(), name(&v))).collect())
        };
        Self {
            lists: [
                named(languages, names::language_and_country),
                sorted(layouts),
                named(zones, names::timezone),
            ],
            current: [
                first([session.locale, variable("LC_ALL"), variable("LANG")]),
                first([session.keyboard, String::new(), "us".into()]),
                zone,
            ],
        }
    }
}

fn first(values: [String; 3]) -> String {
    let mut values = values.into_iter().filter(|value| !value.is_empty());
    values.next().unwrap_or_default()
}

fn variable(name: &str) -> String {
    std::env::var(name).unwrap_or_default()
}

fn localtime() -> String {
    let target = std::fs::read_link("/etc/localtime").unwrap_or_default();
    let target = target.to_string_lossy();
    let zone = target.split_once("/zoneinfo/").map(|(_, zone)| zone);
    zone.unwrap_or("").into()
}

const USUAL: [&str; 23] = [
    "us", "gb", "de", "fr", "es", "it", "pt", "br", "ru", "pl", "cz", "se", "no", "dk", "fi", "hu",
    "gr", "tr", "ua", "il", "ara", "jp", "cn",
];

/// The layouts and their variants that XKB knows, by name.
fn xkb_layouts() -> List {
    let base = std::env::var("XKB_CONFIG_ROOT").unwrap_or("/usr/share/X11/xkb".into());
    let rules = std::fs::read_to_string(format!("{base}/rules/evdev.xml"));
    rules.map(|xml| layouts_of(&xml)).unwrap_or_default()
}

fn layouts_of(rules: &str) -> List {
    let options = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..Default::default()
    };
    let Ok(xml) = roxmltree::Document::parse_with_options(rules, options) else {
        return List::new();
    };
    let about = |item: roxmltree::Node<'_, '_>| {
        let item = item.children().find(|n| n.has_tag_name("configItem"))?;
        let said = |tag| item.children().find(|n| n.has_tag_name(tag))?.text();
        Some((said("name")?.to_owned(), said("description")?.to_owned()))
    };
    let mut found = List::new();
    for item in xml.descendants().filter(|n| n.has_tag_name("layout")) {
        let Some((layout, title)) = about(item).filter(|(name, _)| name != "custom") else {
            continue;
        };
        found.push((layout.clone(), title));
        for item in item.descendants().filter(|n| n.has_tag_name("variant")) {
            let Some((variant, title)) = about(item) else {
                continue;
            };
            let layout = layout.clone();
            found.push((Layout { layout, variant }.id(), title));
        }
    }
    found
}

/// The tables of tzdata that name each zone once, here and on the host of a sandbox. The first
/// has a row for each set of clocks and the second one for each country, so "Europe/Oslo" is
/// only in the second.
const TABLES: [&str; 4] = [
    "/usr/share/zoneinfo/zone1970.tab",
    "/usr/share/zoneinfo/zone.tab",
    "/run/host/usr/share/zoneinfo/zone1970.tab",
    "/run/host/usr/share/zoneinfo/zone.tab",
];

fn read(path: &str) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

/// The zones without the old names that tzdata keeps for them, such as "Asia/Ulan_Bator" and
/// "Etc/Universal". The one of the session stays, because it is what is picked. Without a
/// table all of them stay.
fn one_name_each(zones: Vec<String>, current: &str, tables: &[String]) -> Vec<String> {
    let rows = tables.iter().flat_map(|table| table.lines());
    let rows = rows.filter(|row| !row.starts_with('#'));
    let known: BTreeSet<&str> = rows.filter_map(|row| row.split('\t').nth(2)).collect();
    if !zones.iter().any(|zone| known.contains(zone.as_str())) {
        return zones;
    }
    let stays = |zone: &String| known.contains(zone.as_str()) || zone == "UTC" || zone == current;
    zones.into_iter().filter(stays).collect()
}

fn zoneinfo() -> Vec<String> {
    fn walk(base: &Path, below: &str, found: &mut BTreeSet<String>) {
        let entries = std::fs::read_dir(base.join(below));
        for entry in entries.into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = match below {
                "" => name,
                below => format!("{below}/{name}"),
            };
            if entry.path().is_dir() {
                if !path.starts_with("posix") && !path.starts_with("right") {
                    walk(base, &path, found);
                }
            } else if path.contains('/') {
                found.insert(path);
            }
        }
    }
    let mut found = BTreeSet::from(["UTC".to_owned()]);
    walk(Path::new("/usr/share/zoneinfo"), "", &mut found);
    found.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_zone_has_one_name() {
        let list = |zones: &[&str]| zones.iter().map(|z| (*z).to_owned()).collect::<Vec<_>>();
        let zones = list(&[
            "Asia/Ulaanbaatar",
            "Asia/Ulan_Bator",
            "Etc/Universal",
            "Europe/Berlin",
            "Europe/Oslo",
            "UTC",
        ]);
        let tables = list(&[
            "# tzdata\nMN\t+4755+10653\tAsia/Ulaanbaatar\tmost of Mongolia\nDE,NO\t+5230+01322\tEurope/Berlin\n",
            "NO\t+5955+01045\tEurope/Oslo\n",
        ]);
        let named = ["Asia/Ulaanbaatar", "Europe/Berlin", "Europe/Oslo", "UTC"];
        assert_eq!(one_name_each(zones.clone(), "UTC", &tables), named);
        // What the session has is what is picked, so it is in the list.
        let kept = one_name_each(zones.clone(), "Asia/Ulan_Bator", &tables);
        assert!(kept.contains(&"Asia/Ulan_Bator".to_owned()) && kept.len() == 5);
        assert_eq!(one_name_each(zones.clone(), "UTC", &[]), zones);
    }

    #[test]
    fn a_layout_comes_with_its_variants() {
        let rules = "<!DOCTYPE xkbConfigRegistry SYSTEM \"xkb.dtd\"><xkbConfigRegistry>\
            <layoutList><layout><configItem><name>de</name><description>German</description>\
            </configItem><variantList><variant><configItem><name>neo</name><description>German \
            (Neo 2)</description></configItem></variant></variantList></layout></layoutList>\
            </xkbConfigRegistry>";
        let want = [("de", "German"), ("de+neo", "German (Neo 2)")];
        assert_eq!(layouts_of(rules), want.map(|(a, b)| (a.into(), b.into())));
        assert!(layouts_of("no").is_empty());
    }
}
