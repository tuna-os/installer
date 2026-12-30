//! The time zone: countries with their cities, and a guess from the network.

use std::collections::BTreeMap;
use std::sync::OnceLock;
use std::time::Duration;

use adw::Event;
use jiff::Zoned;
use jiff::tz::TimeZone;
use serde_json::{Value, json};

use super::search::normalize;
use crate::app::Installer;
use crate::checks::Field;
use crate::i18n::{fill, tr};
use crate::pages::Page;

const GEOIP: &str = "https://geoip.fedoraproject.org/city";

#[derive(Default)]
pub struct State {
    /// The guess is made or given up, and Next may go on without a zone.
    guessed: bool,
    /// The city and country of the picked zone.
    place: Option<(String, String)>,
}

#[derive(Clone, Debug, PartialEq)]
struct Zone {
    name: String,
    country: String,
    latitude: f64,
    longitude: f64,
}

impl Zone {
    fn region(&self) -> &str {
        self.name.split('/').next().unwrap_or("")
    }

    fn city(&self) -> String {
        let city = self.name.rsplit('/').next().unwrap_or("");
        city.replace('_', " ")
    }
}

/// The zones, by country and in the order of tzdata within one.
fn all() -> &'static [Zone] {
    static ALL: OnceLock<Vec<Zone>> = OnceLock::new();
    ALL.get_or_init(|| {
        let read = |file: &str| std::fs::read_to_string(format!("/usr/share/zoneinfo/{file}"));
        match (read("iso3166.tab"), read("zone1970.tab")) {
            (Ok(countries), Ok(zones)) => parse(&countries, &zones),
            _ => Vec::new(),
        }
    })
}

fn parse(countries: &str, zones: &str) -> Vec<Zone> {
    fn rows(text: &str) -> impl Iterator<Item = &str> {
        text.lines()
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
    }
    let names: BTreeMap<_, _> = rows(countries).filter_map(|l| l.split_once('\t')).collect();
    let zone = |line: &str| {
        let mut columns = line.split('\t');
        let (codes, place, name) = (columns.next()?, columns.next()?, columns.next()?);
        let code = codes.split(',').next()?;
        let split = place.rfind(['+', '-'])?;
        Some(Zone {
            name: name.into(),
            country: names.get(code).unwrap_or(&code).to_string(),
            latitude: degrees(&place[..split], 2)?,
            longitude: degrees(&place[split..], 3)?,
        })
    };
    let mut found: Vec<Zone> = rows(zones).filter_map(zone).collect();
    found.sort_by(|a, b| a.country.cmp(&b.country));
    found
}

/// ISO 6709: `+DDMM[SS]`, or `+DDDMM[SS]` for a longitude.
fn degrees(text: &str, digits: usize) -> Option<f64> {
    let (sign, rest) = text.split_at_checked(1)?;
    let (whole, rest) = rest.split_at_checked(digits)?;
    let (minutes, seconds) = rest.split_at_checked(2)?;
    let part = |text: &str| match text {
        "" => Some(0.0),
        text => text.parse::<f64>().ok(),
    };
    let size = part(whole)? + part(minutes)? / 60.0 + part(seconds)? / 3600.0;
    Some(if sign == "-" { -size } else { size })
}

/// The zone whose city is nearest.
fn nearest(zones: &[Zone], latitude: f64, longitude: f64) -> Option<usize> {
    let closeness = |z: &Zone| {
        let (a, b) = (latitude.to_radians(), z.latitude.to_radians());
        let turn = (z.longitude - longitude).to_radians();
        // The cosine of the angle between them.
        a.sin() * b.sin() + a.cos() * b.cos() * turn.cos()
    };
    let by_closeness =
        |a: &usize, b: &usize| closeness(&zones[*a]).total_cmp(&closeness(&zones[*b]));
    (0..zones.len()).max_by(by_closeness)
}

/// Where a GeoIP answer says this computer is.
fn coordinates(answer: &Value) -> Option<(f64, f64)> {
    let number = |key| match answer.get(key)? {
        Value::String(text) => text.parse().ok(),
        value => value.as_f64(),
    };
    let (latitude, longitude) = (number("latitude")?, number("longitude")?);
    let sane = (-90.0..=90.0).contains(&latitude) && (-180.0..=180.0).contains(&longitude);
    sane.then_some((latitude, longitude))
}

/// The zone of the place the network says this is, or else of the session.
fn guess() -> Option<usize> {
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(3)))
        .build();
    let answer = ureq::Agent::new_with_config(config).get(GEOIP).call().ok();
    let answer = answer.and_then(|mut a| a.body_mut().read_json::<Value>().ok());
    let place = answer.as_ref().and_then(coordinates);
    let found = place.and_then(|(latitude, longitude)| nearest(all(), latitude, longitude));
    found.or_else(|| {
        let zone = TimeZone::system();
        let name = zone.iana_name()?;
        all().iter().position(|z| z.name == name)
    })
}

/// The countries, each with its zones.
fn countries() -> impl Iterator<Item = (usize, std::ops::Range<usize>)> {
    let mut at = 0;
    let groups = all().chunk_by(|a, b| a.country == b.country).enumerate();
    groups.map(move |(i, zones)| {
        at += zones.len();
        (i, at - zones.len()..at)
    })
}

fn country_row(i: usize) -> String {
    format!("country-{i}")
}

fn row(i: usize) -> String {
    format!("zone-{i}")
}

pub fn build(app: &mut Installer) {
    app.ui.connect(
        "timezone/entry_search_timezone",
        "search-changed",
        "timezone.search",
    );
    for (i, zones) in countries() {
        let country = country_row(i);
        app.ui
            .append("timezone/all_timezones_group", "AdwExpanderRow", &country);
        app.ui
            .set(&country, "title", all()[zones.start].country.as_str());
        // A country can be in more than one: the United States are in America and the Pacific.
        let mut regions: Vec<&str> = all()[zones.clone()].iter().map(Zone::region).collect();
        regions.sort();
        regions.dedup();
        app.ui.set(&country, "subtitle", regions.join(", "));
        let expanded = format!("timezone.expand:{i}");
        app.ui.connect(&country, "notify::expanded", &expanded);
        for i in zones {
            let (row, zone) = (row(i), &all()[i]);
            app.ui.append(&country, "TimezoneRow", &row);
            app.ui.set(&row, "title", zone.city());
            app.ui
                .set(&format!("{row}/country_label"), "label", zone.name.as_str());
            let button = format!("{row}/select_button");
            if i > 0 {
                app.ui.set_object(&button, "group", "zone-0/select_button");
            }
            app.ui
                .connect(&button, "toggled", &format!("timezone.pick:{i}"));
        }
    }
}

/// Next waits for the guess, not for a pick: without one the new system asks nothing more of
/// the clock than UTC.
pub fn complete(app: &Installer) -> bool {
    app.timezone.guessed && app.checks.ok(Field::Timezone)
}

pub fn relabel(app: &mut Installer) {
    if let Some((city, country)) = &app.timezone.place {
        let place = fill(&tr("(at %s, %s)"), &[city, country]);
        app.ui
            .set("timezone/current_location_label", "label", place);
    }
}

pub fn enter(app: &mut Installer, ev: &mut Event<'_>) {
    let known = app.timezone.guessed || !app.is_live();
    if known {
        app.timezone.guessed = true;
        return;
    }
    app.background(ev, guess, |app, found, ev| {
        app.timezone.guessed = true;
        let open = app.page() == Page::Timezone && app.choices.timezone.is_none();
        if let Some(found) = found.filter(|_| open) {
            pick(app, found, ev);
        }
    });
}

pub fn signal(app: &mut Installer, what: &str, which: &str, ev: &mut Event<'_>) {
    let index = which.parse::<usize>().unwrap_or(0);
    match what {
        "pick"
            if app
                .ui
                .bool(&format!("{}/select_button", row(index)), "active") =>
        {
            picked(app, index, ev);
        }
        "expand" => show_times(app, index),
        "search" => search(app),
        _ => {}
    }
}

/// Picks the zone of this name.
pub fn pick_name(app: &mut Installer, name: &str, ev: &mut Event<'_>) {
    if let Some(i) = all().iter().position(|z| z.name == name) {
        pick(app, i, ev);
    }
}

fn pick(app: &mut Installer, i: usize, ev: &mut Event<'_>) {
    app.ui
        .set(&format!("{}/select_button", row(i)), "active", true);
    picked(app, i, ev);
}

fn picked(app: &mut Installer, i: usize, ev: &mut Event<'_>) {
    let zone = &all()[i];
    app.choices.timezone = Some(zone.name.clone());
    app.timezone.place = Some((zone.city(), zone.country.clone()));
    app.ui
        .set("timezone/current_tz_label", "label", zone.name.as_str());
    relabel(app);
    let dinosaur = dinosaur(&zone.country);
    app.ui
        .set("timezone/dinosaur_label", "visible", dinosaur.is_some());
    app.ui.set(
        "timezone/dinosaur_label",
        "label",
        dinosaur.unwrap_or_default(),
    );
    app.check(Field::Timezone, json!({ "timezone": zone.name }), ev);
}

/// A dinosaur that was found in the country.
fn dinosaur(country: &str) -> Option<String> {
    static ALL: OnceLock<Value> = OnceLock::new();
    let file = include_str!("../../../bootc_installer/data/dinosaurs.json");
    let all = ALL.get_or_init(|| serde_json::from_str(file).expect("part of the app"));
    let found = all.get(country)?;
    let (name, place) = (found["name"].as_str()?, found["location"].as_str()?);
    Some(format!("🦴 <i>{name}</i> — discovered in {place}"))
}

/// Writes the time it is in the cities of a country that was opened.
fn show_times(app: &mut Installer, country: usize) {
    let Some((_, zones)) = countries().nth(country) else {
        return;
    };
    for i in zones {
        if let Ok(zone) = TimeZone::get(&all()[i].name) {
            let now = Zoned::now().with_time_zone(zone);
            let now = now.strftime("%H:%M • %A, %d %B %Y").to_string();
            app.ui.set(&row(i), "subtitle", now);
        }
    }
}

/// Opens the countries with a city that matches, with those cities. The name of a country
/// matches all of it.
fn search(app: &mut Installer) {
    let query = normalize(&app.ui.string("timezone/entry_search_timezone", "text"));
    let mut shown = Vec::new();
    for (i, zones) in countries() {
        let whole = normalize(&all()[zones.start].country).contains(&query);
        let fits = |z: &usize| whole || normalize(&all()[*z].city()).contains(&query);
        let found: Vec<_> = zones.filter(fits).map(row).collect();
        let country = country_row(i);
        if !found.is_empty() {
            app.ui.arrange(&country, found);
            app.ui.set(&country, "expanded", !query.is_empty());
            if !query.is_empty() {
                show_times(app, i);
            }
            shown.push(country);
        }
    }
    app.ui.arrange("timezone/all_timezones_group", shown);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zones() -> Vec<Zone> {
        parse(
            "# codes\nDE\tGermany\nUS\tUnited States\nNO\tNorway\n",
            "# zones\nUS\t+404251-0740023\tAmerica/New_York\tEastern\n\
             DE,NO\t+5230+01322\tEurope/Berlin\nUS\t+211825-1575130\tPacific/Honolulu\n",
        )
    }

    #[test]
    fn a_country_keeps_the_zones_of_all_its_regions() {
        let zones = zones();
        let names: Vec<_> = zones.iter().map(|z| z.name.as_str()).collect();
        assert_eq!(
            names,
            ["Europe/Berlin", "America/New_York", "Pacific/Honolulu"]
        );
        assert_eq!(zones[1].city(), "New York");
        assert_eq!(
            (zones[0].latitude, zones[0].longitude),
            (52.5, 13.0 + 22.0 / 60.0)
        );
        assert!(zones[1].longitude < -74.0);
    }

    #[test]
    fn the_nearest_city_gives_the_zone() {
        let zones = zones();
        assert_eq!(nearest(&zones, 50.1, 8.7), Some(0));
        assert_eq!(nearest(&zones, 21.0, -158.0), Some(2));
        assert_eq!(nearest(&[], 0.0, 0.0), None);
    }

    #[test]
    fn only_a_place_on_earth_is_used() {
        let at = |latitude, longitude| json!({"latitude": latitude, "longitude": longitude});
        assert_eq!(coordinates(&at(52.5, 13.4)), Some((52.5, 13.4)));
        assert_eq!(coordinates(&at(152.5, 13.4)), None);
        assert_eq!(coordinates(&json!({})), None);
    }
}
