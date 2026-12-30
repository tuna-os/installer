//! The key that opens the disk when the computer no longer does. It is shown once, before the
//! last page.

use adw::Event;

use super::progress;
use crate::app::Installer;
use crate::files::set_note;
use crate::i18n::tr;
use crate::pages::Page;

pub fn build(app: &mut Installer) {
    for (object, signal, what) in [
        ("copy_button", "clicked", "copy"),
        ("ack_check", "toggled", "saved"),
        ("btn_continue", "clicked", "continue"),
    ] {
        let object = format!("recovery-key/{object}");
        app.ui
            .connect(&object, signal, &format!("recovery-key.{what}"));
    }
    set(app, "");
}

pub fn relabel(app: &mut Installer) {
    let brand = &app.system.brand;
    let text = |key: &str, else_: &str| match brand.text(key) {
        text if text.is_empty() => tr(else_),
        text => text,
    };
    let title = brand.text("recovery_key_title");
    let body = brand.text("recovery_key_body");
    let copy = text("recovery_key_copy", "Copy to clipboard");
    let saved = text("recovery_key_ack", "I have saved my recovery key");
    set_note(&mut app.ui, "recovery-key/title_label", &title);
    set_note(&mut app.ui, "recovery-key/body_label", &body);
    app.ui.set("recovery-key/copy_button", "tooltip-text", copy);
    app.ui.set("recovery-key/ack_check", "label", saved);
    app.ui
        .set("recovery-key/btn_continue", "label", tr("Continue"));
}

pub fn set(app: &mut Installer, key: &str) {
    let key = key.trim();
    let text = match key {
        "" => tr("Recovery key will be displayed here once the installer reports it."),
        key => key.into(),
    };
    app.ui.set("recovery-key/key_label", "label", text);
    app.ui
        .set("recovery-key/copy_button", "sensitive", !key.is_empty());
    app.ui.set("recovery-key/ack_check", "active", false);
    app.ui.set("recovery-key/btn_continue", "sensitive", false);
}

pub fn signal(app: &mut Installer, what: &str, ev: &mut Event<'_>) {
    let saved = app.ui.bool("recovery-key/ack_check", "active");
    match what {
        "copy" => {
            let key = app.ui.string("recovery-key/key_label", "label");
            progress::copy(app, "recovery-key/copy_button", key, ev);
        }
        "saved" => app.ui.set("recovery-key/btn_continue", "sensitive", saved),
        "continue" if saved => app.go(Page::Done, ev),
        _ => {}
    }
}
