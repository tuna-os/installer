//! The keyboard layout of the new system. The session uses it too, from Next on.

use std::sync::OnceLock;

use adw::Event;
use serde_json::{Value, json};

use super::search::{Rank, has_words, normalize, ranked};
use crate::app::Installer;
use crate::checks::Field;
use crate::system;

/// An XKB layout, with a variant or without one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Layout {
    pub layout: String,
    pub variant: String,
}

impl Layout {
    /// The name in GNOME's settings: `de` or `de+neo`.
    pub fn id(&self) -> String {
        match self.variant.as_str() {
            "" => self.layout.clone(),
            variant => format!("{}+{variant}", self.layout),
        }
    }

    pub fn of_id(id: &str) -> Self {
        let (layout, variant) = id.split_once('+').unwrap_or((id, ""));
        Self {
            layout: layout.into(),
            variant: variant.into(),
        }
    }

    /// The recipe's `keyboard`.
    pub fn to_json(&self) -> Value {
        let mut keyboard = json!({ "layout": self.layout });
        if !self.variant.is_empty() {
            keyboard["variant"] = json!(self.variant);
        }
        keyboard
    }
}

struct Entry {
    title: String,
    /// The first word of the title: a country or a language.
    group: String,
    layout: Layout,
}

/// The layouts XKB knows, by name.
fn all() -> &'static [Entry] {
    static ALL: OnceLock<Vec<Entry>> = OnceLock::new();
    ALL.get_or_init(|| {
        let base = std::env::var("XKB_CONFIG_ROOT").unwrap_or("/usr/share/X11/xkb".into());
        let rules = std::fs::read_to_string(format!("{base}/rules/evdev.xml"));
        rules.map(|xml| parse(&xml)).unwrap_or_default()
    })
}

fn parse(rules: &str) -> Vec<Entry> {
    let options = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..Default::default()
    };
    let Ok(xml) = roxmltree::Document::parse_with_options(rules, options) else {
        return Vec::new();
    };
    let mut found: Vec<Entry> = Vec::new();
    let mut add = |item: roxmltree::Node<'_, '_>, layout: &str| -> Option<String> {
        let item = item.children().find(|n| n.has_tag_name("configItem"))?;
        let said = |tag| item.children().find(|n| n.has_tag_name(tag))?.text();
        let (name, title) = (said("name")?, said("description")?);
        let (layout, variant) = if layout.is_empty() {
            (name, "")
        } else {
            (layout, name)
        };
        let mut words = title.split_whitespace();
        let mut group = words.next()?;
        // "A user-defined custom Layout" is not in a group called A.
        if group == "A" {
            group = words.next().unwrap_or(group);
        }
        let shown = match title {
            r"Czech (with <\|> key)" => "Czech (bksl)",
            title => title,
        };
        let entry = Entry {
            title: shown.into(),
            group: group.into(),
            layout: Layout {
                layout: layout.into(),
                variant: variant.into(),
            },
        };
        // Two layouts of one name would be one row in the list.
        match found.iter_mut().find(|e| e.title == entry.title) {
            Some(known) => *known = entry,
            None => found.push(entry),
        }
        Some(name.into())
    };
    for layout in xml.descendants().filter(|n| n.has_tag_name("layout")) {
        let Some(name) = add(layout, "") else {
            continue;
        };
        for variant in layout.descendants().filter(|n| n.has_tag_name("variant")) {
            add(variant, &name);
        }
    }
    found.sort_by(|a, b| a.group.cmp(&b.group));
    found
}

fn row(i: usize) -> String {
    format!("layout-{i}")
}

pub fn build(app: &mut Installer) {
    app.ui.connect(
        "keyboard/entry_search_keyboard",
        "search-changed",
        "keyboard.search",
    );
    for (i, entry) in all().iter().enumerate() {
        let row = row(i);
        app.ui
            .append("keyboard/all_keyboards_group", "KeyboardRow", &row);
        app.ui.set(&row, "title", entry.title.as_str());
        app.ui.set(&row, "subtitle", entry.group.as_str());
        app.ui
            .set(&format!("{row}/suffix_bin"), "label", entry.layout.id());
        let button = format!("{row}/select_button");
        if i > 0 {
            app.ui
                .set_object(&button, "group", "layout-0/select_button");
        }
        app.ui
            .connect(&button, "toggled", &format!("keyboard.pick:{i}"));
    }
}

pub fn signal(app: &mut Installer, what: &str, which: &str, ev: &mut Event<'_>) {
    match what {
        "pick" => {
            let picked = which.parse().ok().and_then(|i: usize| all().get(i));
            let button = format!("layout-{which}/select_button");
            let Some(entry) = picked.filter(|_| app.ui.bool(&button, "active")) else {
                return;
            };
            app.choices.keyboard = Some(entry.layout.clone());
            // At once, so that the field below tries the layout.
            apply(app);
            let partial = json!({ "keyboard": entry.layout.to_json() });
            app.check(Field::Keyboard, partial, ev);
        }
        "search" => {
            let query = normalize(&app.ui.string("keyboard/entry_search_keyboard", "text"));
            let found = ranked(all().len(), |i| rank(&query, &all()[i]));
            app.ui
                .arrange("keyboard/all_keyboards_group", found.into_iter().map(row));
        }
        _ => {}
    }
}

/// Has the session type with the layout.
pub fn apply(app: &Installer) {
    let Some(layout) = app.choices.keyboard.as_ref().filter(|_| app.is_live()) else {
        return;
    };
    if std::env::var_os("VANILLA_NO_APPLY_XKB").is_none() {
        let sources = format!("[('xkb', '{}')]", layout.id());
        let schema = "org.gnome.desktop.input-sources";
        system::spawn_on_host(&["gsettings", "set", schema, "sources", &sources]);
    }
}

/// The layout the session types with, as GNOME's settings name it.
pub fn active() -> Option<Layout> {
    let read =
        |key| system::ask_host(&["gsettings", "get", "org.gnome.desktop.input-sources", key]);
    ["mru-sources", "sources"]
        .into_iter()
        .find_map(|key| first_xkb(&read(key)?))
}

/// The first XKB layout of a list such as `[('xkb', 'de'), ('ibus', 'mozc')]`.
fn first_xkb(sources: &str) -> Option<Layout> {
    let (_, rest) = sources.split_once("('xkb', '")?;
    let (id, _) = rest.split_once('\'')?;
    Some(Layout::of_id(id)).filter(|l| !l.layout.is_empty())
}

fn rank(query: &str, entry: &Entry) -> Option<Rank> {
    if query.is_empty() {
        return Some((0, 0));
    }
    let (title, group) = (normalize(&entry.title), normalize(&entry.group));
    let id = normalize(&entry.layout.id());
    if !has_words(&format!("{title} {group} {id}"), query) {
        return None;
    }
    let layout = normalize(&entry.layout.layout);
    let has_word = |text: &str| text.split(' ').any(|w| w == query);
    Some(
        if query == id || query == layout && entry.layout.variant.is_empty() {
            (0, 0)
        } else if query == title {
            (0, 1)
        } else if query == layout {
            (1, 0)
        } else if query == group {
            (1, 1)
        } else if title.starts_with(query) || id.starts_with(query) {
            (2, 0)
        } else if group.starts_with(query) || has_word(&title) || has_word(&group) {
            (2, 1)
        } else {
            (3, 0)
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const RULES: &str = r#"<?xml version="1.0"?><!DOCTYPE xkbConfigRegistry SYSTEM "xkb.dtd">
        <xkbConfigRegistry><layoutList>
        <layout><configItem><name>us</name><description>English (US)</description></configItem>
          <variantList><variant><configItem><name>dvorak</name>
          <description>English (Dvorak)</description></configItem></variant></variantList></layout>
        <layout><configItem><name>custom</name>
          <description>A user-defined custom Layout</description></configItem></layout>
        <layout><configItem><name>cz</name><description>Czech</description></configItem>
          <variantList><variant><configItem><name>bksl</name>
          <description>Czech (with &lt;\|> key)</description></configItem></variant></variantList>
        </layout></layoutList></xkbConfigRegistry>"#;

    #[test]
    fn layouts_come_from_the_rules_of_xkb() {
        let found = parse(RULES);
        let ids: Vec<_> = found.iter().map(|e| e.layout.id()).collect();
        assert_eq!(ids, ["cz", "cz+bksl", "us", "us+dvorak", "custom"]);
        assert_eq!(found[1].title, "Czech (bksl)");
        assert_eq!(found[4].group, "user-defined");
        let variant = json!({"layout": "us", "variant": "dvorak"});
        assert_eq!(found[3].layout.to_json(), variant);
    }

    #[test]
    fn a_layout_is_found_by_its_code_first() {
        let found = parse(RULES);
        let first = |query: &str| ranked(found.len(), |i| rank(query, &found[i]))[0];
        assert_eq!(first("us"), 2);
        assert_eq!(first("dvorak"), 3);
    }

    #[test]
    fn the_session_says_its_layout() {
        let both = "[('ibus', 'mozc'), ('xkb', 'de+neo'), ('xkb', 'us')]\n";
        assert_eq!(first_xkb(both), Some(Layout::of_id("de+neo")));
        assert_eq!(first_xkb("@a(ss) []"), None);
    }
}
