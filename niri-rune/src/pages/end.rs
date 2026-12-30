//! The install, and what comes after it.

use bootc_shared::progress::failure_lines;
use bootc_shared::rules::Outcome;
use bootc_shared::source_check;
use rune_dux::rune::{Align, El, Link, Span, TextStyle, col, row, text};
use rune_dux::*;

use super::{Ui, emblem, go_on, line, middle, muted, small, tall, title};
use crate::app::{Installer, Page};
use crate::host::Order;
use crate::i18n::{tr, trf};
use crate::install::{Handoff, log_path};

/// The lines of the copy for keys with a value, without the empty ones.
fn said(app: &Installer, lines: Vec<(String, String)>) -> Vec<String> {
    let lines = lines
        .iter()
        .map(|(key, value)| app.brand.text_with(key, &[("value", value)]));
    lines.filter(|line| !line.is_empty()).collect()
}

fn restart(key: &str, label: String) -> Button<Installer> {
    Button::new(key, label).on_press(|app: &mut Installer, ev| app.order(Order::Restart, ev))
}

pub fn progress(app: &Installer, b: Ui<'_, '_>) -> El {
    let t = Theme::new(b.look);
    let install = &app.install;
    let said_so_far = &install.progress;
    let (step, steps) = (
        said_so_far.step.to_string(),
        said_so_far.total_steps.to_string(),
    );
    let label = said_so_far.step_label(app.brand);
    let step = match (said_so_far.started(), label.is_empty()) {
        (false, _) => tr("Starting…"),
        (_, true) => trf("Step %1 of %2", &[&step, &steps]),
        _ => trf("Step %1 of %2 — %3", &[&step, &steps, &label]),
    };
    let heading = app.brand.text("progress_title");
    let mut page = tall()
        .child(title(b, heading.clone()))
        .child(muted(b, step).role("status"));
    let copy = said(
        app,
        source_check::source_reuse_lines(said_so_far.source_reuse.as_ref()),
    );
    if !copy.is_empty() {
        page = page.child(small(b, copy.join("\n"), t.text_variant).wrap_anywhere());
    }

    let log = match install.log.is_empty() {
        true => tr("Starting…"),
        false => install.log.trim_end().to_owned(),
    };
    let log = line(log, t.text).font(t.mono(t.small())).wrap_anywhere();
    let log = col().w_full().px(10.0).py(6.0).child(log.selectable(true));
    let log = card(b, "", [scroll_end("log", log)]).padding(SPACE_S);

    let mut buttons = row().w_full().items_center().gap(SPACE_M);
    let path = trf("Log: %1", &[&log_path()]);
    let path = line(path, t.text_variant)
        .font(t.mono(t.small()))
        .wrap_anywhere();
    buttons = buttons.child(path.grow(1.0).shrink().min_w(0.0));
    let copy = Button::new("copy-log", tr("Copy log")).tonal();
    let copy = copy.on_press(|app: &mut Installer, ev| ev.tx.copy(app.install.public_log()));
    buttons = buttons.child(copy.build(b));
    if install.is_running() {
        let cancel = Button::new("cancel", tr("Cancel"))
            .tonal()
            .enabled(!install.cancelled)
            .on_press(|app: &mut Installer, _| app.overlays.cancel = true);
        buttons = buttons.child(cancel.build(b));
    }
    page.child(progress_bar(b, &heading, said_so_far.fraction))
        .child(log.grow(1.0).shrink().min_h(0.0))
        .child(small(b, app.brand.text("progress_note"), t.warning))
        .child(buttons)
}

pub fn done(app: &Installer, b: Ui<'_, '_>) -> El {
    let t = Theme::new(b.look);
    let install = &app.install;
    let outcome = install.outcome.unwrap_or(Outcome::Failed);
    let installed = outcome == Outcome::Succeeded;
    let (color, glyph, key) = match outcome {
        Outcome::Succeeded => (t.success, "✓", "done_title"),
        Outcome::Cancelled => (t.warning, "–", "done_cancelled_title"),
        Outcome::Failed => (t.error, "✗", "done_failed_title"),
    };
    let what = match outcome {
        Outcome::Succeeded => app.brand.text("done_subtitle"),
        Outcome::Cancelled => tr(
            "You stopped the installer. The disk can be in an incomplete state: start the installer again before you use it.",
        ),
        Outcome::Failed => tr("Check the installation log for details."),
    };
    let glyph = text(glyph)
        .font(TextStyle::new(t.sp(48.0), 400.0))
        .color(color);
    let heading = line(app.brand.text(key), t.text).font(t.headline());
    let mut content = vec![
        emblem(app, installed, color.alpha(0.2), glyph),
        heading.align(Align::Center).role("heading"),
        muted(b, what).align(Align::Center),
    ];
    if outcome == Outcome::Failed {
        let lines = failure_lines(install.progress.error.as_ref());
        let lines = lines.into_iter().map(|key| app.brand.text(key));
        let lines: Vec<String> = lines.filter(|line| !line.is_empty()).collect();
        if !lines.is_empty() {
            content.push(muted(b, lines.join("\n\n")).align(Align::Center));
        }
    }
    let receipt = install.progress.receipt.as_ref();
    // The daemon says nothing of a receipt.
    if installed && (receipt.is_some() || !app.daemon()) {
        let lines = said(app, source_check::receipt_lines(receipt)).join("\n\n");
        if !lines.is_empty() {
            content.push(small(b, lines, t.text_variant).align(Align::Center));
        }
    }
    if installed && !app.brand.store_url.is_empty() {
        let label = app.brand.text("store_label");
        let link = Link::new(0..label.len(), "store");
        let line = Span::new(0, label.len()).underline(t.primary);
        let url = app.brand.store_url.clone();
        let store = text(label)
            .font(t.body())
            .color(t.primary)
            .spans([line])
            .link(link);
        let press = b.press(move |_, ev| {
            // The page is of use without a browser too.
            let _ = ev.tx.open_url(&url);
        });
        let store = store.on_link(move |shell, _, tx| press(shell, tx));
        content.push(row().w_full().center().child(store));
    }
    if installed && !app.slides().is_empty() {
        let tour = Button::new("tour", tr("Take a tour")).tonal();
        let tour = tour.on_press(|app: &mut Installer, ev| app.open_tour(ev));
        content.push(row().w_full().center().child(tour.build(b)));
    }
    let close = Button::new("close", tr("Close")).tonal();
    let close = close.on_press(|_: &mut Installer, ev| ev.close());
    let mut buttons = row().w_full().center().gap(SPACE_M).child(close.build(b));
    if installed {
        let power = Button::new("power", tr("Power off")).tonal();
        let power = power.on_press(|app: &mut Installer, _| app.overlays.power = true);
        let restart = restart("restart", app.brand.text("done_restart"));
        let restart = restart.enabled(!install.holds_restart());
        buttons = buttons.child(power.build(b)).child(restart.build(b));
    }
    content.push(buttons);
    middle(SPACE_L, content)
}

pub fn recovery_key(app: &Installer, b: Ui<'_, '_>) -> El {
    let t = Theme::new(b.look);
    let install = &app.install;
    let mut content = vec![title(b, tr("Back Up Recovery Key")).align(Align::Center)];
    if install.key_error {
        let why = tr("The recovery key could not be made. Do not continue without one.");
        let why = line(why, t.error).font(t.body());
        content.push(why.align(Align::Center).role("alert"));
    }
    if install.key().is_empty() {
        let retry = Button::new("retry", tr("Retry"))
            .enabled(!install.key_loading)
            .on_press(|app: &mut Installer, ev| app.make_key(ev));
        content.push(row().w_full().center().child(retry.build(b)));
    } else {
        let heading = line(app.brand.text("recovery_key_title"), t.text);
        let key = line(install.key(), t.text).font(t.mono(t.body()));
        let copy = Button::new("copy-key", app.brand.text("recovery_key_copy")).tonal();
        let copy =
            copy.on_press(|app: &mut Installer, ev| ev.tx.copy(app.install.key().to_owned()));
        let saved = Button::new("key-saved", app.brand.text("recovery_key_ack"))
            .toggle(install.key_acknowledged)
            .on_press(|app: &mut Installer, _| {
                app.install.key_acknowledged = !app.install.key_acknowledged;
            });
        let buttons = row().w_full().center().gap(SPACE_M);
        let panel = col()
            .w_full()
            .mt(SPACE_M)
            .gap(SPACE_S)
            .child(
                heading
                    .font(TextStyle {
                        weight: 500.0,
                        ..t.large()
                    })
                    .align(Align::Center),
            )
            .child(muted(b, app.brand.text("recovery_key_body")).align(Align::Center))
            .child(key.key("key").align(Align::Center).selectable(true))
            .child(buttons.child(copy.build(b)).child(saved.build(b)));
        content.push(panel);
    }
    if app.has_qr() {
        let qr = Button::new("show-qr", tr("Show QR Code for Recovery Key")).tonal();
        let qr = qr.on_press(|app: &mut Installer, _| app.overlays.qr = true);
        content.push(row().w_full().center().child(qr.build(b)));
    }
    content.push(row().w_full().justify_end().child(go_on(app, b)));
    middle(SPACE_M, content)
}

pub fn handoff(app: &Installer, b: Ui<'_, '_>) -> El {
    let t = Theme::new(b.look);
    let state = &app.install.handoff;
    let failed = *state == Handoff::Failed;
    let heading = match state {
        Handoff::Failed => tr("Handoff failed"),
        Handoff::Done(true) => tr("Welcome to your new system"),
        _ => tr("Install finished"),
    };
    let color = if failed { t.error } else { t.text_variant };
    let what = line(app.handoff_text(), color).font(t.body());
    let mut buttons = Vec::new();
    if failed {
        let retry = Button::new("retry", tr("Retry")).tonal();
        buttons.push(retry.on_press(|app: &mut Installer, ev| app.hand_over(ev)));
    }
    if failed || *state == Handoff::Done(false) {
        buttons.push(restart("restart", tr("Restart")));
        let later = Button::new("not-now", tr("Not now")).tonal();
        buttons.push(later.on_press(|app: &mut Installer, ev| app.go(Page::Done, ev)));
    }
    if app.install.goes_on() {
        let next = Button::new("next", tr("Continue"));
        buttons.push(next.on_press(|app: &mut Installer, ev| app.advance(ev)));
    }
    let buttons = buttons.into_iter().map(|button| button.build(b));
    let buttons: Vec<El> = buttons.collect();
    let content = [
        title(b, heading).align(Align::Center),
        what.align(Align::Center).role("status"),
        row().w_full().center().gap(SPACE_M).children(buttons),
    ];
    middle(SPACE_L, content)
}
