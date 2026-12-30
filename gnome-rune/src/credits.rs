//! Who made the product. It brings its own list; without one the button only says so.

use serde_json::Value;

use crate::app::Installer;
use crate::files::set_note;
use crate::i18n::tr;

const WINDOW: &str = "BootcCreditsWindow";

fn load(app: &Installer) -> Option<Value> {
    let file = app.system.extension("credits", "credits_data");
    if file.is_empty() {
        return None;
    }
    let read = std::fs::read_to_string(&file).map_err(|e| e.to_string());
    match read.and_then(|text| serde_json::from_str(&text).map_err(|e| e.to_string())) {
        Ok(credits) => Some(credits),
        Err(error) => {
            eprintln!("credits {file}: {error}");
            None
        }
    }
}

fn text(of: &Value, key: &str) -> String {
    of.get(key).and_then(Value::as_str).unwrap_or("").into()
}

fn list<'a>(of: &'a Value, key: &str) -> &'a [Value] {
    of.get(key)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// A quote, with who said it on the next line.
fn quote(of: &Value) -> String {
    match text(of, "quote_author") {
        author if author.is_empty() => text(of, "quote"),
        author => format!("{}\n— {author}", text(of, "quote")),
    }
}

pub fn show(app: &mut Installer) {
    let filled = app.ui.has("credits-0");
    match load(app).filter(|_| !filled) {
        Some(credits) => fill(app, &credits),
        None if filled => {}
        None => {
            let title = format!("{WINDOW}/header_title");
            app.ui.set(&title, "label", tr("Credits"));
            let subtitle = format!("{WINDOW}/header_subtitle");
            set_note(&mut app.ui, &subtitle, &tr("Data not available"));
        }
    }
    app.ui.present(WINDOW);
}

fn fill(app: &mut Installer, credits: &Value) {
    let none = Value::Null;
    let header = credits.get("header").unwrap_or(&none);
    let footer = credits.get("footer").unwrap_or(&none);
    let title = match text(header, "title") {
        title if title.is_empty() => tr("Credits"),
        title => title,
    };
    for (label, value) in [
        ("header_title", title),
        ("header_subtitle", text(header, "subtitle")),
        ("header_quote", quote(header)),
        ("footer_quote", quote(footer)),
        ("footer_closing", text(footer, "closing")),
    ] {
        set_note(&mut app.ui, &format!("{WINDOW}/{label}"), &value);
    }
    for (i, section) in list(credits, "sections").iter().enumerate() {
        let id = format!("credits-{i}");
        let group = format!("{WINDOW}/sections_box");
        app.ui.append(&group, "CreditsSection", &id);
        let title = format!("{id}/title_label");
        app.ui.set(&title, "label", text(section, "title"));
        let subtitle = format!("{id}/subtitle_label");
        set_note(&mut app.ui, &subtitle, &text(section, "subtitle"));
        for (j, person) in list(section, "members").iter().enumerate() {
            let row = format!("{id}-{j}");
            app.ui
                .append(&format!("{id}/people"), "CreditsPerson", &row);
            let handle = text(person, "handle");
            let nickname = match text(person, "nickname") {
                name if name.is_empty() => name,
                name => format!("\"{name}\""),
            };
            let facts = [text(person, "title"), nickname];
            let facts: Vec<String> = facts.into_iter().filter(|f| !f.is_empty()).collect();
            app.ui
                .set(&format!("{row}/avatar"), "text", handle.as_str());
            app.ui.set(&row, "title", handle);
            app.ui.set(&row, "subtitle", facts.join(" · "));
        }
    }
}
