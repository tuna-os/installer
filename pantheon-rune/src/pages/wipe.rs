//! Whether to keep what is on the disk.

use bootc_shared::rules::InstallMode;
use rune_pantheon::rune::El;
use rune_pantheon::{Build, Label, RadioButton};

use super::{Page, destination};
use crate::app::Installer;
use crate::i18n::{tr, tr_with};

pub fn view(app: &Installer, content: El, b: &mut Build<'_, Installer>) -> El {
    let systems = destination::systems(app);
    let found = match systems.is_empty() {
        true => tr("a partitioned disk"),
        false => systems.join(", "),
    };
    let title = app.picked_disk().map_or("", |disk| &disk.title);
    let words = tr_with(
        "{title} holds {found}. Keep it and install into the free space, or erase the whole disk.",
        &[("title", title), ("found", &found)],
    );
    let radio = |key, label, mode| {
        RadioButton::new(key, label, app.wipe == mode)
            .on_select(move |app: &mut Installer, _| app.wipe = mode)
            .build(b)
    };
    let choices = RadioButton::<Installer>::group("wipe", Page::Wipe.title())
        .gap(12.0)
        .child(radio(
            "wipe-free",
            tr("Install to Free Space"),
            InstallMode::FreeSpace,
        ))
        .child(radio(
            "wipe-erase",
            tr("Use Entire Disk"),
            InstallMode::Erase,
        ));
    content.child(Label::new(words).build(b)).child(choices)
}
