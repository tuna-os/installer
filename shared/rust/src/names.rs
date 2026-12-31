//! Names for people: languages, keyboard layouts and time zones.
//!
//! The recipe takes "de_DE.UTF-8", "de" and "Europe/Berlin". The pages show
//! these names and keep the ids. A language is shown in its own words, so a
//! person finds it whatever language the session has. An id that the tables
//! do not have is shown as it is.

use std::collections::HashMap;
use std::sync::OnceLock;

/// ISO 639 code and the name of the language in that language.
const LANGUAGES: &[(&str, &str)] = &[
    ("af", "Afrikaans"), ("ar", "العربية"), ("be", "Беларуская"), ("bg", "Български"),
    ("bn", "বাংলা"), ("bs", "Bosanski"), ("ca", "Català"), ("cs", "Čeština"),
    ("cy", "Cymraeg"), ("da", "Dansk"), ("de", "Deutsch"), ("el", "Ελληνικά"),
    ("en", "English"), ("eo", "Esperanto"), ("es", "Español"), ("et", "Eesti"),
    ("eu", "Euskara"), ("fa", "فارسی"), ("fi", "Suomi"), ("fr", "Français"),
    ("ga", "Gaeilge"), ("gl", "Galego"), ("gu", "ગુજરાતી"), ("he", "עברית"),
    ("hi", "हिन्दी"), ("hr", "Hrvatski"), ("hu", "Magyar"), ("hy", "Հայերեն"),
    ("id", "Bahasa Indonesia"), ("is", "Íslenska"), ("it", "Italiano"), ("ja", "日本語"),
    ("ka", "ქართული"), ("kk", "Қазақша"), ("km", "ខ្មែរ"), ("kn", "ಕನ್ನಡ"),
    ("ko", "한국어"), ("lt", "Lietuvių"), ("lv", "Latviešu"), ("mk", "Македонски"),
    ("ml", "മലയാളം"), ("mr", "मराठी"), ("ms", "Bahasa Melayu"), ("nb", "Norsk bokmål"),
    ("ne", "नेपाली"), ("nl", "Nederlands"), ("nn", "Norsk nynorsk"), ("pa", "ਪੰਜਾਬੀ"),
    ("pl", "Polski"), ("pt", "Português"), ("ro", "Română"), ("ru", "Русский"),
    ("sk", "Slovenčina"), ("sl", "Slovenščina"), ("sq", "Shqip"), ("sr", "Српски"),
    ("sv", "Svenska"), ("ta", "தமிழ்"), ("te", "తెలుగు"), ("th", "ไทย"),
    ("tr", "Türkçe"), ("uk", "Українська"), ("ur", "اردو"), ("uz", "Oʻzbekcha"),
    ("vi", "Tiếng Việt"), ("zh", "中文"),
];

/// Whether the table has a name for the language of `locale`. A locale it
/// has no name for would show as its raw id, which the pages do not do.
pub fn has_language_name(locale: &str) -> bool {
    let base = locale.split(['.', '@']).next().unwrap_or(locale);
    let code = base.split_once('_').map_or(base, |(code, _)| code);
    LANGUAGES.iter().any(|(id, _)| *id == code)
}

/// "Deutsch (DE)" for "de_DE.UTF-8". The territory tells "English (GB)" from
/// "English (US)"; the codeset is for the recipe.
pub fn language(locale: &str) -> String {
    let base = locale.split(['.', '@']).next().unwrap_or(locale);
    let (code, territory) = base.split_once('_').unwrap_or((base, ""));
    match LANGUAGES.iter().find(|(id, _)| *id == code) {
        Some((_, name)) if territory.is_empty() => (*name).to_string(),
        Some((_, name)) => format!("{name} ({territory})"),
        None => locale.to_string(),
    }
}

/// Where iso-codes keeps its lists: here, or on the host of a sandbox.
const ISO_CODES: [&str; 2] = ["/usr/share/iso-codes/json", "/run/host/usr/share/iso-codes/json"];

/// The names of iso-codes, in English, by their code in lower case.
#[derive(Debug, Default)]
struct IsoNames {
    countries: HashMap<String, String>,
    languages: HashMap<String, String>,
}

impl IsoNames {
    fn read(folders: &[&str]) -> Self {
        let rows = |standard: &str| {
            let read = |folder: &&str| {
                let path = format!("{folder}/iso_{standard}.json");
                let text = std::fs::read_to_string(path).ok()?;
                let list: serde_json::Value = serde_json::from_str(&text).ok()?;
                list[standard].as_array().cloned()
            };
            folders.iter().find_map(read).unwrap_or_default()
        };
        let list = |standard: &str, codes: &[&str]| {
            let mut names = HashMap::new();
            for row in rows(standard) {
                let text = |key: &str| row[key].as_str().filter(|text| !text.is_empty());
                let Some(name) = text("common_name").or(text("name")) else { continue };
                for code in codes.iter().filter_map(|key| text(key)) {
                    names.insert(code.to_lowercase(), name.to_string());
                }
            }
            names
        };
        Self {
            countries: list("3166-1", &["alpha_2"]),
            languages: list("639-3", &["alpha_2", "alpha_3"]),
        }
    }
}

/// "Deutsch (Germany)" for "de_DE.UTF-8": the country by its name and not by
/// its code, and a language that the table lacks by its name in English.
/// Without iso-codes it is what [`language`] says.
pub fn language_and_country(locale: &str) -> String {
    static NAMES: OnceLock<IsoNames> = OnceLock::new();
    named(locale, NAMES.get_or_init(|| IsoNames::read(&ISO_CODES)))
}

fn named(locale: &str, iso: &IsoNames) -> String {
    let base = locale.split(['.', '@']).next().unwrap_or(locale);
    let (code, territory) = base.split_once('_').unwrap_or((base, ""));
    let own = LANGUAGES.iter().find(|(id, _)| *id == code).map(|(_, name)| *name);
    let Some(name) = own.or_else(|| iso.languages.get(code).map(String::as_str)) else {
        return locale.to_string();
    };
    let country = iso.countries.get(&territory.to_lowercase());
    match country.map_or(territory, String::as_str) {
        "" => name.to_string(),
        country => format!("{name} ({country})"),
    }
}

/// The city first, as a person looks for it: "Buenos Aires
/// (America/Argentina)".
pub fn timezone(zone: &str) -> String {
    match zone.rsplit_once('/') {
        Some((area, city)) => format!("{} ({})", city.replace('_', " "), area.replace('_', " ")),
        None => zone.to_string(),
    }
}

/// "German (de)"; the bare layout when XKB has no name for it.
pub fn keymap(layout: &str) -> String {
    static NAMES: OnceLock<HashMap<String, String>> = OnceLock::new();
    let names = NAMES.get_or_init(|| {
        // The sandbox has its own list; the host's is the second choice.
        [
            "/usr/share/X11/xkb/rules/evdev.lst",
            "/run/host/usr/share/X11/xkb/rules/evdev.lst",
        ]
        .iter()
        .find_map(|path| std::fs::read_to_string(path).ok())
        .map(|text| xkb_layouts(&text))
        .unwrap_or_default()
    });
    names
        .get(layout)
        .map_or_else(|| layout.to_string(), |name| format!("{name} ({layout})"))
}

/// The `! layout` section of an XKB rules list.
fn xkb_layouts(text: &str) -> HashMap<String, String> {
    let mut inside = false;
    let mut names = HashMap::new();
    for line in text.lines() {
        if let Some(section) = line.strip_prefix('!') {
            inside = section.trim() == "layout";
        } else if inside {
            if let Some((code, name)) = line.trim().split_once(char::is_whitespace) {
                names.insert(code.to_string(), name.trim().to_string());
            }
        }
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_language_is_named_in_its_own_words() {
        assert_eq!(language("de_DE.UTF-8"), "Deutsch (DE)");
        assert_eq!(language("en_US.UTF-8"), "English (US)");
        assert_eq!(language("eo"), "Esperanto");
        assert_eq!(language("C.UTF-8"), "C.UTF-8");
        assert!(has_language_name("de_DE.UTF-8") && has_language_name("eo"));
        assert!(!has_language_name("aa_DJ.UTF-8") && !has_language_name("C.UTF-8"));
    }

    #[test]
    fn a_language_names_its_country() {
        let folder = std::env::temp_dir().join(format!("iso-codes-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let write = |name: &str, text: &str| std::fs::write(folder.join(name), text).unwrap();
        write(
            "iso_3166-1.json",
            r#"{"3166-1": [{"alpha_2": "DE", "name": "Germany"},
                {"alpha_2": "TW", "name": "Taiwan, Province of China", "common_name": "Taiwan"}]}"#,
        );
        write(
            "iso_639-3.json",
            r#"{"639-3": [{"alpha_3": "yor", "alpha_2": "yo", "name": "Yoruba"},
                {"alpha_3": "fil", "name": "Filipino"}]}"#,
        );
        let iso = IsoNames::read(&["/nonexistent", folder.to_str().unwrap()]);
        std::fs::remove_dir_all(&folder).ok();
        for (locale, name) in [
            ("de_DE.UTF-8", "Deutsch (Germany)"),
            ("zh_TW.UTF-8", "中文 (Taiwan)"),
            ("yo_NG.UTF-8", "Yoruba (NG)"),
            ("fil_PH.UTF-8", "Filipino (PH)"),
            ("de.UTF-8", "Deutsch"),
            ("xx_YY.UTF-8", "xx_YY.UTF-8"),
        ] {
            assert_eq!(named(locale, &iso), name);
        }
        let none = IsoNames::read(&["/nonexistent"]);
        assert_eq!(named("de_DE.UTF-8", &none), "Deutsch (DE)");
    }

    #[test]
    fn a_time_zone_starts_with_its_city() {
        assert_eq!(timezone("America/Argentina/Buenos_Aires"), "Buenos Aires (America/Argentina)");
        assert_eq!(timezone("UTC"), "UTC");
    }

    #[test]
    fn layouts_come_from_the_layout_section_only() {
        let names = xkb_layouts("! model\n  pc104  Generic\n! layout\n  de   German\n! variant\n  x  de: X\n");
        assert_eq!(names.len(), 1);
        assert_eq!(names["de"], "German");
    }
}
