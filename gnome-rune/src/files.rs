//! The interface files, shared with the GTK frontend.

use adw::rune::el;
use adw::ui::Ui;

use crate::i18n::{self, tr};

/// The window comes first: a name such as `btn_next` finds the one of the first file.
const FILES: [&str; 29] = [
    include_str!("../../bootc_installer/gtk/window.blp"),
    include_str!("../data/dialogs.blp"),
    include_str!("../data/rows.blp"),
    include_str!("../data/companion.blp"),
    include_str!("../../bootc_installer/gtk/dialog-credits.blp"),
    include_str!("../../bootc_installer/gtk/dialog-output.blp"),
    include_str!("../../bootc_installer/gtk/widget-page-header.blp"),
    include_str!("../../bootc_installer/gtk/widget-language.blp"),
    include_str!("../../bootc_installer/gtk/widget-keyboard.blp"),
    include_str!("../../bootc_installer/gtk/widget-timezone.blp"),
    include_str!("../../bootc_installer/gtk/widget-disk.blp"),
    include_str!("../../bootc_installer/gtk/default-welcome.blp"),
    include_str!("../../bootc_installer/gtk/default-language.blp"),
    include_str!("../../bootc_installer/gtk/default-keyboard.blp"),
    include_str!("../../bootc_installer/gtk/default-timezone.blp"),
    include_str!("../../bootc_installer/gtk/default-conn-check.blp"),
    include_str!("../../bootc_installer/gtk/default-image.blp"),
    include_str!("../../bootc_installer/gtk/default-disk.blp"),
    include_str!("../../bootc_installer/gtk/default-encryption.blp"),
    include_str!("../../bootc_installer/gtk/default-users.blp"),
    include_str!("../../bootc_installer/gtk/confirm.blp"),
    include_str!("../../bootc_installer/gtk/progress.blp"),
    include_str!("../../bootc_installer/gtk/recovery-key.blp"),
    include_str!("../../bootc_installer/gtk/done.blp"),
    include_str!("../../bootc_installer/gtk/dialog-poweroff.blp"),
    include_str!("../../bootc_installer/gtk/dialog-disk-confirm.blp"),
    include_str!("../../bootc_installer/gtk/window-ram.blp"),
    include_str!("../../bootc_installer/gtk/window-cpu.blp"),
    include_str!("../../bootc_installer/gtk/window-unsupported.blp"),
];

pub fn load() -> Ui {
    let ui = Ui::parse(FILES).expect("the interface files are part of the app");
    // There is no video player: the progress page shows its fallback in its place.
    let mut ui = crate::pages::companion::painters(ui.painter("GtkVideo", |_| el()));
    ui.translate(|text| Some(i18n::tr(text)).filter(|found| found != text));
    fill_page_headers(&mut ui);
    ui
}

/// Copies the properties of each page header to its icon and labels, as the header's Python
/// class does.
pub fn fill_page_headers(ui: &mut Ui) {
    for header in ui.instances("BootcPageHeader") {
        fill_page_header(ui, &header);
    }
}

fn fill_page_header(ui: &mut Ui, header: &str) {
    let title = tr(&ui.string(header, "title"));
    let subtitle = tr(&ui.string(header, "subtitle"));
    let icon = ui.string(header, "icon-name");
    let inner = |id: &str| format!("{header}/{id}");
    ui.set(&inner("_title_label"), "label", title);
    ui.set(&inner("_subtitle_label"), "visible", !subtitle.is_empty());
    ui.set(&inner("_subtitle_label"), "label", subtitle);
    ui.set(&inner("_icon"), "file", "");
    set_icon(ui, &inner("_icon"), &icon);
}

/// Sets what the header of a page shows.
pub fn set_header(ui: &mut Ui, page: &str, values: &[(&str, &str)]) {
    let header = format!("{page}/page_header");
    for (property, value) in values {
        ui.set(&header, property, *value);
    }
    fill_page_header(ui, &header);
}

/// Shows `text` in a label that is hidden while there is none.
pub fn set_note(ui: &mut Ui, label: &str, text: &str) {
    ui.set(label, "label", text);
    ui.set(label, "visible", !text.is_empty());
}

/// Shows an icon, or nothing when there is none. It can be a file.
pub fn set_icon(ui: &mut Ui, image: &str, icon: &str) {
    let property = if icon.starts_with('/') {
        "file"
    } else {
        "icon-name"
    };
    ui.set(image, property, icon);
    ui.set(image, "visible", !icon.is_empty());
}

/// Adds a row that says something, with an icon or without one.
pub fn add_fact(ui: &mut Ui, group: &str, id: &str, title: &str, subtitle: &str, icon: &str) {
    ui.append(group, "FactRow", id);
    ui.set(id, "title", title);
    ui.set(id, "subtitle", subtitle);
    set_icon(ui, &format!("{id}/icon"), icon);
}

/// Marks a field as wrong, or not.
pub fn set_error(ui: &mut Ui, object: &str, wrong: bool) {
    if wrong {
        ui.add_css_class(object, "error");
    } else {
        ui.remove_css_class(object, "error");
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_class_is_drawn() {
        let ui = super::load();
        assert!(ui.unsupported().is_empty(), "{:?}", ui.unsupported());
    }

    #[test]
    fn page_headers_show_their_titles() {
        let ui = super::load();
        let header = "BootcDefaultLanguage/page_header/_title_label";
        assert_eq!(ui.string(header, "label"), "Language");
    }
}
