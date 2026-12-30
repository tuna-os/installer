//! The install while it runs.

use bootc_shared::source_check;
use rune_xfce::rune::El;
use rune_xfce::{Build, Button, Event, LogView, ProgressBar, actions, dim, label};

use super::page;
use crate::app::Installer;
use crate::dialogs::Dialog;
use crate::i18n::tr;
use crate::install;
pub use crate::install::{Run, cancel};

pub fn enter(app: &mut Installer, ev: &mut Event<'_>) {
    let recipe = app.finished.take();
    install::start(app, recipe, ev);
}

/// Stops the install because the window goes away.
pub fn stop(app: &mut Installer, ev: &mut Event<'_>) {
    app.dialog = None;
    cancel(app, ev);
}

pub fn view(app: &Installer, b: &mut Build<'_, Installer>) -> El {
    let brand = app.system.brand;
    let state = &app.run.progress;
    let title = brand.text("progress_title");
    let bare = |words: &str| words.trim_end_matches(['…', '.', ' ']).to_owned();
    let mut step = match state.started() || !state.step_id.is_empty() {
        true => state.step_label(brand),
        false => tr("Starting the installation…"),
    };
    // The longest step has the page's own title.
    if bare(&step) == bare(&title) {
        step.clear();
    }
    let bar = ProgressBar::new(tr("Installation progress"), state.fraction);
    let mut all = page(b, title)
        .min_h(0.0)
        .child(label(b, step))
        .child(bar.build(b));
    let note = brand.text("progress_note");
    if !note.is_empty() {
        all = all.child(dim(b, note));
    }
    let copied = source_check::source_reuse_lines(state.source_reuse.as_ref());
    if !copied.is_empty() {
        let lines = copied.iter();
        let lines = lines.map(|(key, value)| brand.text_with(key, &[("value", value)]));
        all = all.child(dim(b, lines.collect::<Vec<_>>().join("\n")));
    }
    let log = LogView::new("log", tr("Install log"), app.run.text.as_str());
    let cancel = Button::new("cancel", tr("Cancel"));
    let cancel = cancel.on_press(|app: &mut Installer, _| app.dialog = Some(Dialog::Cancel));
    all.child(log.mono().follow().build(b))
        .child(actions([cancel.build(b)]))
}
