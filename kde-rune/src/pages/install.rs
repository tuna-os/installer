use rune_plasma::rune::{El, LiveRegion, col, row, text};
use rune_plasma::{
    Button, Dialog, Style, busy_indicator, growing_view, label, progress_bar, units,
};

use super::B;
use crate::i18n::{key, tr, trf};
use crate::installer::Installer;

/// What stops with the installation, asked before it does.
fn question(app: &Installer) -> String {
    let install = &app.install;
    let copying = bootc_shared::source_check::copy_cancel(
        install.progress.source_reuse.as_ref(),
        install.progress.step,
    );
    let words = app.text("progress_reuse_cancel");
    match copying && !words.is_empty() {
        true => words,
        false => trf(
            "The disk %1 is erased already. If you stop now, no system can start from it until you install again.",
            &[&app.recipe.disk],
        ),
    }
}

pub fn build(app: &Installer, b: &mut B<'_>) -> El {
    let s = Style::of(&b.look);
    let install = &app.install;
    let progress = &install.progress;
    let title = app.text("progress_title");
    let title = title.trim_end().trim_end_matches(['…', '.']).trim_end();
    let note = app.text("progress_note");
    let what = trf("%1 on %2. %3", &[title, &app.disk_label(), &note]);

    let mut head = row().w_full().items_center().gap(units::LARGE_SPACING);
    if install.running && progress.step == 0 {
        head = head.child(busy_indicator(b, title, 32.0));
    }
    head = head.child(label(b, what).grow(1.0).shrink().min_w(0.0));
    if install.running {
        let cancel = Button::new("cancel", key(&tr("Cancel"), 'c'))
            .icon("dialog-cancel-symbolic")
            .enabled(!install.cancelling)
            .on_press(|app: &mut Installer, _| app.install.asking = true);
        head = head.child(cancel.build(b));
    }

    let step = match (progress.step, progress.step_label(&app.system.brand)) {
        (0, _) => String::new(),
        (at, name) => {
            let (at, all) = (at.to_string(), progress.total_steps.to_string());
            match name.is_empty() {
                true => trf("Step %1 of %2", &[&at, &all]),
                false => trf("Step %1 of %2 — %3", &[&at, &all, &name]),
            }
        }
    };
    let mut bar = col().w_full().gap(units::SMALL_SPACING);
    bar = bar.child(progress_bar(b, title, progress.fraction));
    let quiet = |b: &B<'_>, words: String| label(b, words).color(s.disabled_text);
    if !step.is_empty() {
        bar = bar.child(quiet(b, step).live_region(LiveRegion::Polite));
    }
    let mut page = col()
        .w_full()
        .h_full()
        .gap(units::LARGE_SPACING)
        .children([head, bar]);
    let copied = app.reuse_lines().join("\n");
    if !copied.is_empty() {
        page = page.child(quiet(b, copied));
    }

    let log = text(install.log.clone()).font(s.mono()).color(s.text);
    let log = log.wrap().selectable(true).w_full().px(5.0).py(4.0);
    let log = growing_view(b, "log", col().w_full().child(log));
    let card = col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(9.0)
        .py(4.0)
        .radius(units::CORNER_RADIUS)
        .fill(s.view)
        .border(1.0, s.popup_border())
        .child(log);
    if install.asking {
        let stop = Button::new("stop", key(&tr("Stop the Installation"), 's'))
            .icon("dialog-cancel-symbolic")
            .on_press(|app: &mut Installer, _| {
                app.install.asking = false;
                app.cancel_install();
            });
        let keep = Button::new("keep", key(&tr("Keep Installing"), 'k'))
            .on_press(|app: &mut Installer, _| app.install.asking = false);
        Dialog::new("cancel-question", tr("Stop the Installation?"))
            .text(question(app))
            .button(stop)
            .button(keep)
            .on_close(|app: &mut Installer, _| app.install.asking = false)
            .build(b);
    }
    page.child(card)
}
