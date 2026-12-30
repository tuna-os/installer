use bootc_shared::tour::{clamp_index, slides_from_carousel};
use qrcodegen::{QrCode, QrCodeEcc};
use rune_plasma::rune::tok::TextStyle;
use rune_plasma::rune::{Align, Color, El, TextDecoration, col, el, row, text};
use rune_plasma::{
    Button, Dialog, FormCard, InlineMessage, MessageKind, Style, check_row, label, separator, units,
};

use super::start::waiting;
use super::{B, artwork, bold_title, card_width, centered, faint, middle, picture, title};
use crate::i18n::{key, tr, trf};
use crate::installer::Installer;
use crate::run::{Handover, readable};
use crate::steps::Step;

pub fn recovery_key(app: &Installer, b: &mut B<'_>) -> El {
    let install = &app.install;
    let secret = &install.progress.recovery_key;
    let mut parts = vec![
        picture(b, "dialog-password", units::ICON_HUGE),
        title(b, app.text("recovery_key_title")),
        middle(b, app.text("recovery_key_body")),
    ];
    if let Some(error) = &install.key_error {
        parts.push(key_error(app, b, readable(error)));
    }
    if !secret.is_empty() {
        parts.push(key_card(app, b, secret));
        if !install.key_kept {
            let hint = tr("To continue, tick the box when you have saved the key.");
            parts.push(middle(b, hint));
        }
    }
    let ready = !secret.is_empty() && install.key_kept && !install.key_busy;
    let done = Button::new("recovery-done", key(&tr("Done"), 'd'))
        .icon("dialog-ok-apply")
        .enabled(ready)
        .on_press(|app: &mut Installer, ev| app.keep_recovery_key(ev));
    parts.push(done.build(b));
    if install.key_busy {
        let text = match secret.is_empty() {
            true => tr("Making the recovery key…"),
            false => tr("Saving the recovery key to the disk…"),
        };
        parts.push(waiting(b, text));
    }
    if install.qr_open {
        Dialog::new("qr", tr("Recovery key"))
            .content(qr_code(secret))
            .button(
                Button::new("qr-done", key(&tr("Close"), 'c'))
                    .on_press(|app: &mut Installer, _| app.install.qr_open = false),
            )
            .close_button(tr("Close"))
            .on_close(|app: &mut Installer, _| app.install.qr_open = false)
            .build(b);
    }
    centered(b, parts)
}

fn key_error(app: &Installer, b: &B<'_>, reason: &str) -> El {
    let has_key = !app.install.progress.recovery_key.is_empty();
    let text = match (has_key, reason.is_empty()) {
        (true, false) => trf(
            "The recovery key could not be saved to the disk: %1",
            &[reason],
        ),
        (true, true) => {
            tr("The recovery key could not be saved to the disk. Press Done to try again.")
        }
        (false, false) => trf(
            "No recovery key could be made: %1 Do not continue without one.",
            &[reason],
        ),
        (false, true) => tr("No recovery key could be made. Do not continue without one."),
    };
    let message = InlineMessage::new(MessageKind::Error, text);
    if has_key || app.install.key_busy {
        return message.build(b);
    }
    let again = Button::new("recovery-again", tr("Try again"))
        .icon("view-refresh-symbolic")
        .flat()
        .on_press(|app: &mut Installer, _| app.make_recovery_key());
    message.action(again).build(b)
}

fn scaled(font: TextStyle, by: f32) -> TextStyle {
    TextStyle {
        size: font.size * by,
        ..font
    }
}

fn key_card(app: &Installer, b: &B<'_>, secret: &str) -> El {
    let s = Style::of(&b.look);
    let bigger = scaled(s.mono(), 1.15);
    let shown = text(secret.to_owned())
        .font(bigger)
        .color(s.text)
        .wrap()
        .w_full()
        .align(Align::Center)
        .selectable(true);
    let copy = Button::new("recovery-copy", key(&app.text("recovery_key_copy"), 'c'))
        .icon("edit-copy-symbolic")
        .on_press(|app: &mut Installer, ev| {
            ev.tx.copy(app.install.progress.recovery_key.clone());
        });
    let qr = Button::new(
        "recovery-qr",
        key(&tr("Show QR Code for Recovery Key"), 's'),
    )
    .icon("view-barcode-qr")
    .on_press(|app: &mut Installer, _| app.install.qr_open = true);
    // The wider button gets more of the room.
    let half = |button: El, part: f32| row().grow(part).justify_center().child(button);
    let buttons = row().w_full().gap(units::SMALL_SPACING);
    let buttons = buttons.children([half(copy.build(b), 2.0), half(qr.build(b), 3.0)]);
    let top = col()
        .w_full()
        .padding(13.0)
        .gap(units::SMALL_SPACING)
        .children([shown, buttons]);
    let keep = app.text("recovery_key_ack");
    let kept = check_row(
        b,
        "recovery-kept",
        (&keep, ""),
        app.install.key_kept,
        |app: &mut Installer, on, _| app.install.key_kept = on,
    );
    FormCard::new(card_width(b))
        .no_lines()
        .row(top)
        .row(separator(b))
        .row(kept)
        .build(b)
}

/// The key as a square to photograph, with the empty edge that scanners need.
fn qr_code(secret: &str) -> El {
    let Ok(code) = QrCode::encode_text(secret, QrCodeEcc::Medium) else {
        return el();
    };
    let modules = code.size();
    let cell = (14.0 * units::GRID_UNIT / (modules + 8) as f32)
        .floor()
        .max(2.0);
    let across = cell * (modules + 8) as f32;
    let plate = el().size(across, across).fill(Color::WHITE);
    let dark = (0..modules * modules).filter_map(|i| {
        let (x, y) = (i % modules, i / modules);
        code.get_module(x, y).then(|| {
            el().absolute((x + 4) as f32 * cell, (y + 4) as f32 * cell)
                .size(cell, cell)
                .fill(Color::BLACK)
        })
    });
    let plate = plate
        .role("img")
        .label(tr("QR code of the recovery key"))
        .children(dark);
    el().padding(units::LARGE_SPACING).child(plate)
}

fn shutdown_error(app: &Installer, b: &B<'_>) -> Option<El> {
    let error = app.install.shutdown_error.as_ref()?;
    let text = match readable(error) {
        "" => tr("The computer cannot restart now. Try again, or close other programs first."),
        reason => trf("The computer cannot restart now: %1", &[reason]),
    };
    Some(InlineMessage::new(MessageKind::Error, text).build(b))
}

pub fn handoff(app: &Installer, b: &mut B<'_>) -> El {
    let mode = app.system.machine.facts.handoff_mode.as_str();
    let (name, heading, body) = match mode {
        "migrate" => (
            "system-switch-user",
            tr("Switch to the installed system"),
            tr(
                "This session becomes the installed system. Nothing restarts. The files and settings of this session stay.",
            ),
        ),
        "soft_reboot" => (
            "system-reboot",
            tr("Restart into the installed system"),
            tr(
                "The desktop restarts into the installed system. The computer does not go through its firmware. The files and settings of this session do not carry over.",
            ),
        ),
        _ => (
            "system-reboot",
            tr("Restart the computer"),
            tr(
                "The computer restarts into the installed system. The files and settings of this session do not carry over. Remove the install medium when the screen goes dark.",
            ),
        ),
    };
    let install = &app.install;
    let mut parts = vec![
        picture(b, name, units::ICON_HUGE),
        title(b, heading),
        middle(b, body),
    ];
    if app.system.first_boot {
        let text = tr(
            "The installed system asks for your user account when it starts for the first time.",
        );
        parts.push(faint(b, text, 0.75));
    }
    let failed = install.handover == Handover::Failed;
    if failed {
        let text = tr(
            "The installation is complete, but the handoff failed. Restart the computer to start the installed system, or close the installer.",
        );
        let restart = Button::new("handoff-restart", app.text("done_restart"))
            .icon("system-reboot-symbolic")
            .flat()
            .on_press(|app: &mut Installer, _| app.restart());
        let close = Button::new("handoff-close", tr("Close"))
            .icon("window-close-symbolic")
            .flat()
            .on_press(|app: &mut Installer, ev| app.next(ev));
        let message = InlineMessage::new(MessageKind::Error, text);
        parts.push(message.action(restart).action(close).build(b));
    }
    parts.extend(shutdown_error(app, b));
    match install.handover {
        Handover::Starting => {
            parts.push(waiting(b, tr("Waiting for the installer daemon…")));
        }
        Handover::Started if !install.taken_over => parts.push(waiting(b, tr("Restarting…"))),
        _ if install.shutdown_busy => parts.push(waiting(b, tr("Restarting…"))),
        _ => {}
    }
    if matches!(install.handover, Handover::Waiting | Handover::Failed) {
        let later = Button::new("not-now", key(&tr("Not now"), 'n'))
            .on_press(|app: &mut Installer, ev| app.next(ev));
        let on = Button::new("continue", key(&tr("Continue"), 'c'))
            .icon("arrow-right-symbolic")
            .enabled(!failed)
            .on_press(|app: &mut Installer, _| app.hand_over());
        let buttons = row().gap(units::LARGE_SPACING);
        parts.push(buttons.children([later.build(b), on.build(b)]));
    }
    centered(b, parts)
}

/// Why the install failed.
fn failure(app: &Installer) -> String {
    let install = &app.install;
    match install.reason.as_str() {
        "device_lost" => tr(
            "The disk went away during the installation. Check that it is connected, or choose another disk.",
        ),
        "repart_failed" => tr("The disk could not be partitioned."),
        "luks_failed" => tr("The disk could not be encrypted."),
        "validation_failed" => {
            tr("The installer daemon refused these settings. The log names the field.")
        }
        "daemon_unreachable" => tr("The installer daemon does not answer."),
        _ if !install.message.is_empty() => install.message.clone(),
        _ => trf(
            "The installation did not finish. The log has the details — exit code %1.",
            &[&install.code.to_string()],
        ),
    }
}

pub fn done(app: &Installer, b: &mut B<'_>) -> El {
    debug_assert_eq!(app.step, Step::Done);
    let install = &app.install;
    let brand = &app.system.brand;
    let (worked, stopped) = (install.succeeded(), install.cancelled());
    let taken_over = worked && install.taken_over;
    let logo = match (worked, stopped) {
        (true, _) => {
            let image = brand
                .assets
                .get("complete_image")
                .map_or("", String::as_str);
            artwork(b, &[image, &brand.logo], "checkmark")
        }
        (_, true) => picture(b, "dialog-cancel", units::ICON_ENORMOUS),
        _ => picture(b, "dialog-error", units::ICON_ENORMOUS),
    };
    let (heading, body) = match (worked, stopped) {
        (true, _) => (
            app.text("done_title"),
            match taken_over {
                true => tr("This session is now the installed system. You can close this window."),
                false => app.text("done_subtitle"),
            },
        ),
        (_, true) => (
            app.text("done_cancelled_title"),
            match install.disk_unchanged() {
                true => tr("You stopped the installation. The selected disk was not changed."),
                false => tr(
                    "You stopped the installation. The selected disk is erased and has no complete system. Start the installer again to install.",
                ),
            },
        ),
        _ => (app.text("done_failed_title"), failure(app)),
    };
    let mut parts = vec![
        logo.mb(units::LARGE_SPACING),
        bold_title(b, heading),
        middle(b, body),
    ];
    let lines = match (worked, stopped) {
        (true, _) => app.receipt_lines(),
        (_, true) => Vec::new(),
        _ => app.failure_lines(),
    };
    if !lines.is_empty() {
        let opacity = if worked { 0.75 } else { 1.0 };
        parts.push(faint(b, lines.join("\n\n"), opacity));
    }
    if worked {
        if !brand.store_url.is_empty() {
            let color = Style::of(&b.look).highlight;
            let words = app.text("store_label");
            let line = TextDecoration::underline(0..words.len());
            let link = label(b, words).color(color).text_decoration(line);
            parts.push(link.href(brand.store_url.clone()));
        }
        parts.extend(tour(app, b));
        if !taken_over {
            let restart = Button::new("restart", key(&app.text("done_restart"), 'r'))
                .icon("system-reboot-symbolic")
                .enabled(!install.key_pending() && !install.shutdown_busy)
                .on_press(|app: &mut Installer, _| app.restart());
            parts.push(restart.build(b).mt(units::LARGE_SPACING));
        }
    }
    parts.extend(shutdown_error(app, b));
    if !worked {
        let again = Button::new("retry", key(&tr("Try again"), 't'))
            .icon("view-refresh-symbolic")
            .on_press(|app: &mut Installer, ev| app.retry(ev));
        parts.push(again.build(b).mt(units::LARGE_SPACING));
    }
    if !install.log_path.is_empty() {
        let path = trf("Log saved to %1", &[&install.log_path]);
        let small = scaled(Style::of(&b.look).body(), 0.8);
        parts.push(faint(b, path, 0.8).font(small));
        let copy = Button::new("copy-log", key(&tr("Copy install log"), 'o'))
            .icon("edit-copy-symbolic")
            .on_press(|app: &mut Installer, ev| ev.tx.copy(app.install.shared_log()));
        parts.push(copy.build(b));
    }
    centered(b, parts)
}

/// The slides that the image brings about itself.
fn tour(app: &Installer, b: &B<'_>) -> Option<El> {
    let leaf = &app.system.catalog.leaves[app.leaf?];
    let slides = slides_from_carousel(&leaf.carousel);
    let at = clamp_index(app.install.tour, slides.len());
    let slide = slides.get(at)?;
    let mut parts = vec![middle(b, tr("Take a tour")).font(Style::of(&b.look).bold())];
    if !slide.title.is_empty() {
        parts.push(middle(b, slide.title.as_str()));
    }
    if !slide.description.is_empty() {
        parts.push(faint(b, slide.description.as_str(), 0.8));
    }
    let previous = Button::new("tour-previous", tr("Previous"))
        .icon("arrow-left-symbolic")
        .enabled(at > 0)
        .on_press(move |app: &mut Installer, _| app.install.tour = at - 1);
    let next = Button::new("tour-next", tr("Next"))
        .icon("arrow-right-symbolic")
        .enabled(at + 1 < slides.len())
        .on_press(move |app: &mut Installer, _| app.install.tour = at + 1);
    let count = trf(
        "%1 of %2",
        &[&(at + 1).to_string(), &slides.len().to_string()],
    );
    let count = label(b, count).color(Style::of(&b.look).disabled_text);
    let buttons = row().items_center().gap(units::SMALL_SPACING);
    parts.push(buttons.children([
        previous.build(b),
        count.px(units::SMALL_SPACING),
        next.build(b),
    ]));
    let tour = col().w_full().items_center().gap(units::SMALL_SPACING);
    Some(tour.pt(units::LARGE_SPACING).children(parts))
}
