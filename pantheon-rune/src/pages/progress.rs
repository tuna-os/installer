//! The install while it goes on.

use bootc_shared::{branding, source_check};
use rune_pantheon::rune::{El, LiveRegion};
use rune_pantheon::{Build, Button, Label, LogView, ProgressBar};

use super::{Page, button_bar};
use crate::app::Installer;
use crate::dialogs::Asking;
use crate::i18n::tr;

/// The step that goes on. Empty when the title of the page says the same.
fn step(app: &Installer) -> String {
    let said = &app.install.said;
    if !said.started() {
        return tr("Starting the installation…");
    }
    let step = said.step_label(branding::get());
    let bare = |text: &str| text.trim_end_matches(['…', '.', ' ']).to_owned();
    match bare(&step) == bare(&Page::Progress.title()) {
        true => String::new(),
        false => step,
    }
}

pub fn view(app: &Installer, content: El, b: &mut Build<'_, Installer>) -> El {
    let brand = branding::get();
    let said = &app.install.said;
    let bar = ProgressBar::new("progress", tr("Installation progress"), said.fraction)
        // A hair space, as GTK has it.
        .text(format!("{:.0}\u{200a}%", said.fraction * 100.0));
    let step = Label::new(step(app))
        .build(b)
        .live_region(LiveRegion::Polite);
    let mut content = content.child(step).child(bar.build(b));
    let note = brand.text("progress_note");
    if !note.is_empty() {
        content = content.child(Label::new(note).dim().build(b));
    }
    let copy = source_check::source_reuse_lines(said.source_reuse.as_ref());
    let copy = copy
        .iter()
        .map(|(key, value)| brand.text_with(key, &[("value", value)]));
    let copy: Vec<String> = copy.filter(|line| !line.is_empty()).collect();
    if !copy.is_empty() {
        let copy = Label::new(copy.join("\n")).dim().selectable();
        content = content.child(copy.build(b));
    }
    let log = LogView::new(
        "install-log",
        tr("Installation log"),
        app.install.log.trim_end(),
    );
    let cancel = Button::new("cancel", tr("Cancel"))
        .enabled(!app.install.stopping)
        .on_press(|app: &mut Installer, _| app.asking = Some(Asking::Cancel));
    content
        .child(log.build(b).flex_basis(0.0))
        .child(button_bar().child(cancel.build(b)))
}
