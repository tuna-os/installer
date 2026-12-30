//! Whether and how to encrypt the disk, and its filesystem.

use bootc_shared::model;
use bootc_shared::rules;
use rune_pantheon::rune::{El, col, row, text};
use rune_pantheon::{
    Build, CheckButton, DropDown, Entry, Event, Expander, Label, RadioButton, Style,
};
use serde_json::json;

use super::{Field, Page, encryption_text, filesystem_label, form, needs_passphrase, problem};
use crate::app::Installer;
use crate::checks::Topic;
use crate::i18n::tr;

pub struct State {
    pub encryption: String,
    pub passphrase: String,
    pub again: String,
    shown: [bool; 2],
    /// What the user picked. The image decides until then.
    pub filesystem: Option<String>,
    pub subvolumes: bool,
}

impl State {
    pub fn new(has_tpm: bool, daemon: bool) -> Self {
        let choices = rules::encryption_choices_for(has_tpm, daemon);
        // With the daemon, sealed to the TPM: nothing to type.
        let sealed = "tpm2-luks";
        let encryption = match daemon && choices.contains(&sealed) {
            true => sealed,
            false => choices.first().copied().unwrap_or("none"),
        };
        Self {
            encryption: encryption.into(),
            passphrase: String::new(),
            again: String::new(),
            shown: [false; 2],
            filesystem: None,
            subvolumes: false,
        }
    }
}

const FIELDS: [&str; 3] = ["encryption", "filesystem", "experimental"];

pub fn complete(app: &Installer) -> bool {
    let (setup, again) = (&app.setup, &app.setup.again);
    app.checks.problem(Topic::Setup, &FIELDS).is_none()
        && rules::passphrase_present(&setup.encryption, &setup.passphrase)
        && rules::passphrase_confirmed(&setup.encryption, &setup.passphrase, again)
}

/// Asks about the choices of this page, without the ones of others.
pub fn enter(app: &mut Installer, ev: &mut Event<'_>) {
    let filesystem = app.filesystem();
    let mut encryption = json!({"type": app.setup.encryption});
    if needs_passphrase(app) {
        encryption["passphrase"] = app.setup.passphrase.clone().into();
    }
    let experimental = model::experimental_for(&filesystem);
    let mut partial = json!({"filesystem": filesystem, "encryption": encryption});
    if !experimental.is_empty() {
        partial["experimental"] = experimental.into();
    }
    if app.layout().is_some_and(|leaf| leaf.composefs) {
        partial["composeFsBackend"] = true.into();
    }
    app.check(Topic::Setup, partial, json!({}), ev);
}

pub fn view(app: &Installer, content: El, b: &mut Build<'_, Installer>) -> El {
    let setup = &app.setup;
    let choices = rules::encryption_choices_for(app.system.facts.tpm_usable, app.daemon);
    let mut list = RadioButton::<Installer>::group("encryption", Page::Setup.title()).gap(12.0);
    for choice in choices {
        let radio = RadioButton::new(
            format!("encryption-{choice}"),
            encryption_text(choice, "label"),
            setup.encryption == choice,
        )
        .on_select(move |app: &mut Installer, ev| {
            app.setup.encryption = choice.into();
            enter(app, ev);
        });
        let about = Label::new(encryption_text(choice, "description"));
        list = list
            .child(radio.build(b))
            .child(row().w_full().pl(26.0).child(about.dim().build(b)));
    }
    let typed = needs_passphrase(app);
    let secret = |i: usize, key: &'static str, label: String, value: &str| {
        let shown = setup.shown[i];
        let (icon, what) = super::reveal(shown);
        Entry::new(key, label, value)
            .secret(!shown)
            .enabled(typed)
            .end_icon(
                format!("{key}-reveal"),
                icon,
                what,
                move |app: &mut Installer, _| {
                    app.setup.shown[i] = !shown;
                },
            )
            .on_submit(|app: &mut Installer, ev| app.next(ev))
    };
    let first = secret(0, "passphrase", tr("Passphrase"), &setup.passphrase).on_change(
        |app: &mut Installer, text, ev| {
            app.setup.passphrase = text;
            enter(app, ev);
        },
    );
    let second = secret(
        1,
        "passphrase-again",
        tr("Confirm passphrase"),
        &setup.again,
    )
    .on_change(|app: &mut Installer, text, _| app.setup.again = text);
    let fields = vec![
        Field::new(tr("Passphrase"), first.build(b)),
        Field::new(tr("Confirm"), second.build(b)),
    ];
    let mut content = content
        .child(list)
        .child(row().w_full().pt(6.0).child(form(fields, typed, b)));
    if let Some(words) = app.checks.problem(Topic::Setup, &FIELDS) {
        content = content.child(problem(words, b));
    }
    if app.daemon {
        // The daemon takes no filesystem; the image has its own.
        return content;
    }
    let filesystem = app.filesystem();
    let names = app.filesystems().into_iter().map(|f| {
        let name = filesystem_label(&f);
        (f, name)
    });
    let pick = DropDown::new("filesystem", tr("Filesystem"), names.collect::<Vec<_>>())
        .current(filesystem.clone())
        .on_select(|app: &mut Installer, filesystem, ev| {
            app.setup.filesystem = Some(filesystem);
            enter(app, ev);
        });
    let s = Style::new(b.look);
    let label = text(tr("Filesystem"))
        .font(s.body())
        .color(s.fg)
        .a11y_hidden();
    let line = row()
        .gap(6.0)
        .items_center()
        .child(label)
        .child(pick.build(b));
    let subvolumes = tr("Create btrfs subvolumes (@, @home, @snapshots)");
    let subvolumes = CheckButton::new("subvolumes", subvolumes, setup.subvolumes)
        .enabled(filesystem == "btrfs")
        .on_toggle(|app: &mut Installer, on, _| app.setup.subvolumes = on);
    let more = col()
        .w_full()
        .py(6.0)
        .px(6.0)
        .gap(6.0)
        .child(line)
        .child(subvolumes.build(b));
    content.child(Expander::new("advanced", tr("Advanced"), more).build(b))
}
