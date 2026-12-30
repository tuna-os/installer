//! What the language, keyboard and time zone pages offer.

use bootc_shared::offline;

/// Rows of an id and a name.
pub type Rows = Vec<(String, String)>;

/// Each language with the territory Qt pairs it with and its own name: `id`, `locale`, `name`.
/// Written from `QLocale` of Qt 6.12, in the order the Qt frontend shows them.
const LANGUAGES: &str = include_str!("../data/languages.txt");

/// The keyboards to offer when there is no table of them.
const FEW_KEYBOARDS: [(&str, &str); 29] = [
    ("us", "English (US)"),
    ("gb", "English (UK)"),
    ("de", "German"),
    ("fr", "French"),
    ("es", "Spanish"),
    ("it", "Italian"),
    ("pt", "Portuguese"),
    ("ru", "Russian"),
    ("ua", "Ukrainian"),
    ("pl", "Polish"),
    ("cz", "Czech"),
    ("se", "Swedish"),
    ("no", "Norwegian"),
    ("dk", "Danish"),
    ("fi", "Finnish"),
    ("nl", "Dutch"),
    ("be", "Belgian"),
    ("ch", "Swiss"),
    ("at", "Austrian"),
    ("ca", "Canadian"),
    ("br", "Brazilian"),
    ("jp", "Japanese"),
    ("cn", "Chinese"),
    ("kr", "Korean"),
    ("in", "Indian"),
    ("tr", "Turkish"),
    ("gr", "Greek"),
    ("hu", "Hungarian"),
    ("ro", "Romanian"),
];

fn languages_table() -> impl Iterator<Item = (&'static str, &'static str, &'static str)> {
    LANGUAGES.lines().filter_map(|line| {
        let mut parts = line.split('\t');
        Some((parts.next()?, parts.next()?, parts.next()?))
    })
}

pub fn languages() -> Rows {
    let rows = languages_table();
    rows.map(|(id, _, name)| (id.to_owned(), name.to_owned()))
        .collect()
}

/// Whether `locale` names a whole locale by fisherman's rule, and not just a language.
fn is_whole(locale: &str) -> bool {
    let end = locale.find(['_', '.', '@']).unwrap_or(locale.len());
    let (language, rest) = locale.split_at(end);
    (2..=3).contains(&language.len())
        && language.bytes().all(|b| b.is_ascii_lowercase())
        && rest.starts_with(['_', '.'])
}

/// The locale that a row of the language page installs; empty when there is none.
pub fn locale_of(id: &str) -> String {
    if is_whole(id) {
        return id.to_owned();
    }
    match languages_table().find(|(row, ..)| *row == id) {
        Some((_, territory, _)) if !territory.is_empty() => format!("{territory}.UTF-8"),
        _ => String::new(),
    }
}

/// The row for the locale of a session, and its name when it needs a row of its own.
pub fn row_of(locale: &str) -> Option<(String, Option<String>)> {
    if !is_whole(locale) {
        return None;
    }
    let language = locale.split(['_', '.', '@']).next()?;
    if locale_of(language) == locale {
        return Some((language.to_owned(), None));
    }
    let name = languages_table()
        .find(|(id, ..)| *id == language)
        .map(|r| r.2);
    let territory = locale
        .split_once('_')
        .and_then(|(_, r)| r.split(['.', '@']).next());
    let name = match (name, territory) {
        (Some(name), Some(territory)) => format!("{name} ({territory})"),
        _ => locale.to_owned(),
    };
    Some((locale.to_owned(), Some(name)))
}

fn read_keyboards(table: &str) -> Rows {
    let mut inside = false;
    let mut rows = Rows::new();
    for line in table.lines().map(str::trim) {
        if let Some(section) = line.strip_prefix('!') {
            inside = section.contains("layout");
        } else if let (true, Some((id, name))) = (inside, line.split_once("  "))
            && !id.contains(' ')
        {
            rows.push((id.to_owned(), name.trim().to_owned()));
        }
    }
    rows
}

/// The layouts of the X keyboard table of this computer.
pub fn keyboards() -> Rows {
    let host = "/run/host/usr/share/X11/xkb/rules/evdev.lst";
    let paths = [
        host,
        "/usr/share/X11/xkb/rules/evdev.lst",
        "/etc/X11/xkb/rules/evdev.lst",
    ];
    let paths = &paths[usize::from(!offline::in_flatpak())..];
    let mut tables = paths.iter().filter_map(|p| std::fs::read_to_string(p).ok());
    let found = tables.find_map(|t| Some(read_keyboards(&t)).filter(|rows| !rows.is_empty()));
    let few = || FEW_KEYBOARDS.map(|(id, name)| (id.to_owned(), name.to_owned()));
    found.unwrap_or_else(|| few().to_vec())
}

pub fn timezones() -> Rows {
    let mut ids: Vec<String> = jiff::tz::db()
        .available()
        .map(|name| name.to_string())
        .filter(|name| !name.starts_with("posix/") && !name.starts_with("right/"))
        .collect();
    ids.sort();
    ids.into_iter()
        .map(|id| {
            let name = zone_name(&id);
            (id, name)
        })
        .collect()
}

/// `Berlin (Europe)`.
pub fn zone_name(id: &str) -> String {
    let words = id.replace('_', " ");
    match words.rsplit_once('/') {
        Some((region, city)) => format!("{city} ({region})"),
        None => words,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_language_has_a_locale() {
        assert_eq!(locale_of("de"), "de_DE.UTF-8");
        assert_eq!(locale_of("en_GB.UTF-8"), "en_GB.UTF-8");
        assert_eq!(locale_of("C"), "");
        assert_eq!(locale_of(""), "");
        assert_eq!(row_of("de_DE.UTF-8"), Some(("de".into(), None)));
        let british = row_of("en_GB.UTF-8").unwrap();
        assert_eq!(british.0, "en_GB.UTF-8");
        assert_eq!(british.1.as_deref(), Some("American English (GB)"));
        assert_eq!(row_of("C.UTF-8"), None);
        assert_eq!(row_of(""), None);
    }

    #[test]
    fn languages_are_the_ones_of_the_qt_pictures() {
        let texts = include_str!("../../frontends/kde/docs/screenshots/texts.json");
        let texts: serde_json::Value = serde_json::from_str(texts).unwrap();
        let shown = texts["language"].as_str().unwrap();
        for (_, name) in languages().iter().take(20) {
            assert!(shown.contains(name.as_str()), "{name}");
        }
    }

    #[test]
    fn the_keyboard_table_is_read() {
        let table = "! model\n  pc105  Generic\n\n! layout\n  us              English (US)\n  \
                     de              German\n! variant\n  nodeadkeys  de: German\n";
        let rows = [("us", "English (US)"), ("de", "German")];
        assert_eq!(
            read_keyboards(table),
            rows.map(|(a, b)| (a.into(), b.into()))
        );
    }

    #[test]
    fn a_zone_reads_city_first() {
        assert_eq!(zone_name("Europe/Isle_of_Man"), "Isle of Man (Europe)");
        assert_eq!(
            zone_name("America/Argentina/Salta"),
            "Salta (America/Argentina)"
        );
        assert_eq!(zone_name("UTC"), "UTC");
    }
}
