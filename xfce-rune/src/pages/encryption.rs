//! How the disk is locked, and which filesystem is on it.

use bootc_shared::branding::Branding;
use bootc_shared::rules;
use bootc_shared::validate::{self, Problem};
use rune_xfce::rune::{El, col, row};
use rune_xfce::{
    Build, CheckButton, ComboBox, Entry, Event, Expander, Radio, RadioGroup, error, grid, label,
    small, unmarked,
};

use super::page;
use crate::app::Installer;
use crate::ask::About;
use crate::i18n::tr;
use crate::recipe;
use crate::system::System;

pub struct Encryption {
    pub kind: String,
    pub passphrase: String,
    pub again: String,
    pub shown: [bool; 2],
    /// Only when someone picked it; the image says it otherwise.
    pub filesystem: Option<String>,
    pub subvolumes: bool,
    /// The image the filesystem was picked for.
    image: Option<String>,
    problem: String,
}

impl Encryption {
    pub fn new(system: &System) -> Self {
        let kinds = rules::encryption_choices_for(system.facts.tpm_usable, system.daemon);
        // With a TPM the daemon seals the disk to it.
        let sealed = system.daemon && kinds.contains(&"tpm2-luks");
        let kind = if sealed {
            "tpm2-luks"
        } else {
            kinds.first().unwrap_or(&"none")
        };
        Self {
            kind: (*kind).into(),
            passphrase: String::new(),
            again: String::new(),
            shown: [false; 2],
            filesystem: None,
            subvolumes: false,
            image: None,
            problem: String::new(),
        }
    }
}

pub fn enter(app: &mut Installer, ev: &mut Event<'_>) {
    let image = app.layout().map(|layout| layout.imgref);
    if app.encryption.image != image {
        app.encryption.image = image;
        app.encryption.filesystem = None;
    }
    check(app, ev);
}

pub fn check(app: &mut Installer, ev: &mut Event<'_>) {
    let partial = app.encryption_recipe();
    app.check(About::Encryption, partial, ev, |app, problems| {
        let ours =
            |p: &&Problem| p.field.starts_with("encryption") || p.field.starts_with("filesystem");
        let found = problems.iter().find(ours).map(Problem::render);
        app.encryption.problem = found.unwrap_or_default();
    });
}

pub fn is_complete(app: &Installer) -> bool {
    let picked = &app.encryption;
    picked.problem.is_empty()
        && rules::passphrase_present(&picked.kind, &picked.passphrase)
        && rules::passphrase_confirmed(&picked.kind, &picked.passphrase, &picked.again)
}

/// The product's words for a way to encrypt.
pub fn words(brand: &Branding, kind: &str, which: &str) -> String {
    brand.text(&format!("encryption_{}_{which}", kind.replace('-', "_")))
}

/// What a filesystem is called. The one that isn't finished has words of its own.
pub fn filesystem_words(brand: &Branding, filesystem: &str) -> String {
    let own = match filesystem {
        "zfs" => brand.text("filesystem_zfs_label"),
        _ => String::new(),
    };
    if own.is_empty() {
        filesystem.into()
    } else {
        own
    }
}

/// The words in front of a field, in the middle of its height.
pub fn field_label(b: &Build<'_, Installer>, words: String) -> El {
    let height = rune_xfce::Style::of(b).sp(34.0);
    row()
        .h(height)
        .pb(1.0)
        .items_center()
        .child(label(b, words))
}

/// The tooltip of the button that shows what is typed.
pub fn show_words(shown: bool) -> String {
    tr(if shown { "Hide" } else { "Show" })
}

fn passphrase(at: usize, app: &Installer, b: &mut Build<'_, Installer>) -> El {
    let picked = &app.encryption;
    let (key, name, value) = match at {
        0 => ("passphrase", "Passphrase", &picked.passphrase),
        _ => ("passphrase-again", "Confirm passphrase", &picked.again),
    };
    let shown = picked.shown[at];
    let toggle = move |app: &mut Installer, _: &mut Event<'_>| {
        app.encryption.shown[at] ^= true;
    };
    Entry::new(key, tr(name), value)
        .password(shown, show_words(shown), toggle)
        .enabled(validate::needs_passphrase(&picked.kind))
        .on_change(move |app: &mut Installer, text, ev| {
            match at {
                0 => app.encryption.passphrase = text,
                _ => app.encryption.again = text,
            }
            check(app, ev);
        })
        .on_enter(Installer::next)
        .build(b)
}

pub fn view(app: &Installer, b: &mut Build<'_, Installer>) -> El {
    let brand = app.system.brand;
    let picked = &app.encryption;
    let kinds = rules::encryption_choices_for(app.system.facts.tpm_usable, app.system.daemon);
    let choices = kinds.into_iter().map(|kind| {
        let below = small(b, words(brand, kind, "description")).ml(26.0);
        Radio::new(kind, words(brand, kind, "label")).below(below)
    });
    let title = tr("Disk encryption");
    let group = RadioGroup::new("encryption", title.clone(), choices.collect::<Vec<_>>())
        .current(Some(&picked.kind))
        .on_select(|app: &mut Installer, id, ev| {
            app.encryption.kind = id;
            check(app, ev);
        })
        .build(b);
    let was = b.enabled;
    b.enabled = validate::needs_passphrase(&picked.kind);
    let fields = vec![
        (field_label(b, tr("Passphrase")), passphrase(0, app, b)),
        (field_label(b, tr("Confirm")), passphrase(1, app, b)),
    ];
    b.enabled = was;
    let mut all = page(b, title)
        .child(group)
        .child(grid(12.0, 6.0, fields).mt(6.0));
    if !picked.problem.is_empty() {
        all = all.child(error(b, &picked.problem));
    }
    if app.system.daemon {
        // The image decides the filesystem.
        return all;
    }
    all.child(Expander::new("advanced", unmarked(&tr("_Advanced"))).build(b, |b| advanced(app, b)))
}

fn advanced(app: &Installer, b: &mut Build<'_, Installer>) -> El {
    let brand = app.system.brand;
    let filesystems = recipe::filesystems(app.layout().as_ref()).into_iter();
    let filesystems = filesystems.map(|f| (f.clone(), filesystem_words(brand, &f)));
    let combo = ComboBox::new("filesystem", tr("Filesystem"), filesystems)
        .current(app.filesystem())
        .on_select(|app: &mut Installer, id, ev| {
            app.encryption.filesystem = Some(id);
            check(app, ev);
        })
        .build(b);
    let words = tr("Create btrfs subvolumes (@, @home, @snapshots)");
    let subvolumes = CheckButton::new("subvolumes", words, app.encryption.subvolumes)
        .on_toggle(|app: &mut Installer, on, _| app.encryption.subvolumes = on)
        .build(b);
    let filesystem = row()
        .items_center()
        .gap(8.0)
        .child(label(b, tr("Filesystem")))
        .child(combo);
    col()
        .w_full()
        .px(6.0)
        .py(6.0)
        .gap(6.0)
        .child(filesystem)
        .child(subvolumes)
}
