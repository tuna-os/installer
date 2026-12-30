//! The install, and what comes after it.

use std::time::Duration;

use bootc_shared::{offline, progress as said, source_check};
use rune_libcosmic::prelude::*;

use super::*;

/// How long the recovery key stays on the clipboard.
const KEY_ON_CLIPBOARD: Duration = Duration::from_secs(120);

pub fn cancel_body(app: &Installer) -> String {
    let copying = source_check::copy_cancel(app.progress.source_reuse.as_ref(), app.progress.step);
    let own = copying.then(|| line("progress_reuse_cancel"));
    let own = own.filter(|line| !line.is_empty());
    own.unwrap_or_else(|| tr(copy::CANCEL_BODY))
}

/// The log, and where its file is.
fn log_box(app: &Installer, b: &Bld<'_>) -> El {
    let s = Style::of(b.look);
    let log = s.text(&app.log, s.monotext());
    let log = card(b, scrollable(b, "log", log)).grow(1.0).min_h(0.0);
    let mut parts = vec![log];
    if let Some(file) = &app.log_file {
        let path = file.path().display().to_string();
        let line = tr(copy::LOG_PATH).replace("{path}", &path);
        parts.push(s.text(line, s.caption()));
    }
    stack(space::XXS, parts).grow(1.0).min_h(0.0)
}

fn details_button(app: &Installer, b: &Bld<'_>) -> El {
    let label = match app.show_details {
        true => copy::DETAILS_HIDE,
        false => copy::DETAILS_SHOW,
    };
    Button::text("details", tr(label))
        .on_press(|app: &mut Installer, _| app.show_details = !app.show_details)
        .build(b)
}

fn copy_log_button(b: &Bld<'_>) -> El {
    Button::standard("copy-log", tr(copy::DONE_COPY_LOG))
        .on_press(|app: &mut Installer, ev| app.copy_log(ev))
        .build(b)
}

pub fn installing(app: &Installer, b: &Bld<'_>) -> El {
    let s = Style::of(b.look);
    let said = &app.progress;
    let step = match said.started() {
        false => tr(copy::INSTALLING_STARTING),
        true => tr_with(
            copy::INSTALLING_STEP,
            &[
                ("n", &said.step.to_string()),
                ("total", &said.total_steps.to_string()),
                ("label", &said.step_label(branding::get())),
            ],
        ),
    };
    let percent = (said.fraction * 100.0).round().to_string();
    let percent = tr_with(copy::INSTALLING_PERCENT, &[("n", &percent)]);
    let bar = progress(
        b,
        "progress",
        &step,
        said.started().then_some(said.fraction),
    );
    let top = row().w_full().items_end();
    let top = top.child(body_text(b, step).grow(1.0));
    let top = top.child(s.text(percent, s.title1()).color(s.accent));
    let mut parts = vec![top, bar, colored(b, line("progress_note"), s.warning)];
    let reuse = source_check::source_reuse_lines(said.source_reuse.as_ref());
    let reuse = reuse
        .into_iter()
        .map(|(key, value)| line(&key).replace("{value}", &value));
    let reuse: Vec<_> = reuse.filter(|line| !line.is_empty()).collect();
    if !reuse.is_empty() {
        parts.push(s.text(reuse.join("\n"), s.caption()));
    }
    let mut tools = Vec::new();
    if app.show_details {
        parts.push(log_box(app, b));
        tools.push(copy_log_button(b));
    }
    tools.push(details_button(app, b));
    let label = match app.cancel_confirmed {
        true => copy::INSTALL_CANCELLING,
        false => copy::INSTALL_CANCEL,
    };
    let cancel = Button::standard("cancel", tr(label))
        .on_press(|app: &mut Installer, _| app.request_cancel())
        .live(!app.cancel_confirmed);
    page_frame(
        b,
        line("progress_title"),
        String::new(),
        tall_stack(space::S, parts),
        foot(vec![cancel.build(b)], tools),
    )
}

pub fn recovery_key(app: &Installer, b: &Bld<'_>) -> El {
    let s = Style::of(b.look);
    let title = tr(copy::RECOVERY_TITLE);
    let subtitle = tr(copy::RECOVERY_SUBTITLE);
    let key = &app.progress.recovery_key;
    let done = |app: &mut Installer, _: &mut Event<'_>| app.recovery_done();
    if key.is_empty() && app.recovery_error.is_some() {
        let again = Button::suggested("try-again", tr(copy::TRY_AGAIN)).on_press(done);
        let parts = vec![body_text(b, tr(copy::RECOVERY_NO_KEY)), again.build(b)];
        let body = stack(space::S, parts).items_start();
        // The empty foot is what the current frontend leaves below.
        return page_frame(b, title, subtitle, body, foot(vec![], vec![]));
    }
    let mut parts = Vec::new();
    if app.recovery_error.is_some() {
        parts.push(colored(b, tr(copy::RECOVERY_NOT_SAVED), s.destructive));
    }
    if key.is_empty() {
        parts.push(body_text(b, tr(copy::RECOVERY_LOADING)));
    } else {
        parts.push(s.text(key, s.monotext()));
        let to_clipboard = Button::standard("copy-key", line("recovery_key_copy")).on_press(
            |app: &mut Installer, ev| {
                let key = app.progress.recovery_key.clone();
                ev.tx.copy_secret(key, KEY_ON_CLIPBOARD);
            },
        );
        let code = Button::standard("show-qr", tr(copy::RECOVERY_QR_BUTTON))
            .on_press(|app: &mut Installer, _| app.question = Some(Question::Qr));
        parts.push(buttons(vec![to_clipboard.build(b), code.build(b)]));
        let ack = |app: &mut Installer, on, _: &mut Event<'_>| app.recovery_ack = on;
        let label = line("recovery_key_ack");
        parts.push(checkbox(b, "key-saved", &label, app.recovery_ack, ack));
    }
    let live = !key.is_empty() && app.recovery_ack && !app.recovery_enrolling;
    let done = Button::suggested("done", tr(copy::RECOVERY_DONE))
        .on_press(done)
        .live(live);
    let body = stack(space::S, parts);
    page_frame(b, title, subtitle, body, foot(vec![], vec![done.build(b)]))
}

pub fn qr_dialog(app: &Installer, b: &Bld<'_>) -> El {
    let s = Style::of(b.look);
    let key = &app.progress.recovery_key;
    let body = col().items_center().gap(space::S).children(qr_code(key));
    let body = body.child(s.text(key, s.monotext()));
    let back = |app: &mut Installer, _: &mut Event<'_>| app.answer();
    let close = Button::suggested("close", tr(copy::DONE_CLOSE)).on_press(back);
    let title = tr(copy::RECOVERY_QR_BUTTON);
    question(b, &title, body, vec![close.build(b)], back)
}

pub fn handoff(app: &Installer, b: &Bld<'_>) -> El {
    let title = tr(copy::HANDOFF_TITLE);
    let subtitle = tr(copy::HANDOFF_SUBTITLE);
    let leave = |app: &mut Installer, _: &mut Event<'_>| app.next();
    if let Some(error) = &app.handoff_error {
        let close = Button::standard("close", tr(copy::HANDOFF_CLOSE)).on_press(leave);
        let restart = Button::suggested("restart", line("done_restart"))
            .on_press(|app: &mut Installer, _| app.restart());
        let why = format!("{} {error}", tr(copy::HANDOFF_FAILED));
        let actions = buttons(vec![close.build(b), restart.build(b)]);
        let body = stack(space::S, vec![body_text(b, why), actions]);
        return page_frame(b, title, subtitle, body, foot(vec![], vec![]));
    }
    let mut parts = vec![body_text(b, tr(handoff_text(&app.handoff_mode)))];
    if app.firstboot_account() {
        parts.push(body_text(b, tr(copy::FIRSTBOOT_ACCOUNT)));
    }
    let later = Button::standard("not-now", tr(copy::HANDOFF_NOT_NOW)).on_press(leave);
    let now = Button::suggested("continue", tr(copy::HANDOFF_CONTINUE))
        .on_press(|app: &mut Installer, _| app.hand_off())
        .live(!app.handoff_calling);
    let foot = foot(vec![later.build(b)], vec![now.build(b)]);
    page_frame(b, title, subtitle, stack(space::S, parts), foot)
}

fn handoff_text(mode: &str) -> &'static str {
    match mode {
        "migrate" => copy::HANDOFF_MIGRATE,
        "soft_reboot" => copy::HANDOFF_SOFT_REBOOT,
        _ => copy::HANDOFF_REBOOT,
    }
}

/// The daemon's reason for a failure in words.
fn daemon_failure_text(reason: &str) -> String {
    match reason {
        "device_lost" => tr(copy::DONE_DEVICE_LOST),
        "repart_failed" => tr(copy::DONE_REPART_FAILED),
        "luks_failed" => tr(copy::DONE_LUKS_FAILED),
        "daemon_unreachable" => tr(copy::DONE_DAEMON_UNREACHABLE),
        other => tr_with(copy::DONE_FAILED_REASON, &[("reason", other)]),
    }
}

/// What fisherman said about the failure, as a sentence.
fn failure_message(app: &Installer) -> Option<String> {
    let message = app.progress.error.as_ref()?.message.trim();
    let mut rest = message.chars();
    let first = rest.next()?.to_uppercase();
    let end = if message.ends_with(['.', '!', '?', '\u{2026}']) {
        ""
    } else {
        "."
    };
    Some(format!("{first}{}{end}", rest.as_str()))
}

/// What the page says below its heading, after the first line: small text, and text.
fn done_lines(app: &Installer) -> (Vec<String>, Vec<String>) {
    let error = app.progress.error.as_ref();
    let mut small = Vec::new();
    let mut lines = Vec::new();
    if app.install_ok {
        if app.firstboot_account() {
            lines.push(tr(copy::FIRSTBOOT_ACCOUNT));
        }
        for (key, value) in source_check::receipt_lines(app.progress.receipt.as_ref()) {
            // The daemon sends no receipt.
            if !app.daemon || key == "done_verification" {
                small.push(branding::get().text_with(&key, &[("value", &value)]));
            }
        }
    } else if !app.install_cancelled {
        lines.extend(app.daemon_failure.as_deref().map(daemon_failure_text));
        lines.extend(failure_message(app));
        lines.extend(said::failure_lines(error).into_iter().map(line));
    }
    small.retain(|line| !line.is_empty());
    lines.retain(|line| !line.is_empty());
    (lines, small)
}

pub fn done(app: &Installer, b: &Bld<'_>) -> El {
    let s = Style::of(b.look);
    let (sign, color, title, detail) = if app.install_ok {
        let detail = line("done_subtitle");
        ("emblem-ok-symbolic", s.success, "done_title", detail)
    } else if app.install_cancelled {
        let detail = tr(copy::DONE_CANCELLED_DETAIL);
        (
            "process-stop-symbolic",
            s.warning,
            "done_cancelled_title",
            detail,
        )
    } else {
        let detail = tr(copy::DONE_FAIL_DETAIL);
        (
            "dialog-error-symbolic",
            s.destructive,
            "done_failed_title",
            detail,
        )
    };
    let own = artwork(b, "complete_image").filter(|_| app.install_ok);
    let title = s.text(line(title), s.title2()).color(color).role("heading");
    let mut parts = vec![
        own.unwrap_or_else(|| icon(b, sign, 64.0)),
        title,
        body_text(b, detail),
    ];
    let (lines, small) = done_lines(app);
    parts.extend(lines.into_iter().map(|line| body_text(b, line)));
    parts.extend(small.into_iter().map(|line| s.text(line, s.caption())));
    let store = &branding::get().store_url;
    if app.install_ok && !store.is_empty() {
        let open = |app: &mut Installer, _: &mut Event<'_>| {
            let store = branding::get().store_url.as_str();
            app.on_host(&offline::host_command(&["xdg-open", store]));
        };
        let link = Button::link("store", line("store_label")).on_press(open);
        parts.push(link.build(b));
    }
    let close = Button::standard("close", tr(copy::DONE_CLOSE))
        .on_press(|_: &mut Installer, ev| ev.close());
    let last = match app.install_ok {
        true => Button::suggested("restart", line("done_restart"))
            .on_press(|app: &mut Installer, _| app.restart())
            .live(!app.holds_restart()),
        false => Button::suggested("try-again", tr(copy::TRY_AGAIN))
            .on_press(|app: &mut Installer, _| app.try_again()),
    };
    let details = (!app.install_ok).then(|| details_button(app, b));
    let shown = details.is_some() && app.show_details;
    let actions = vec![copy_log_button(b), close.build(b), last.build(b)];
    let below = match shown {
        true => log_box(app, b),
        false => el().grow(1.0),
    };
    let foot = foot(details.into_iter().collect(), actions);
    tall_stack(space::M, vec![el().grow(1.0), hero(parts), below, foot])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_handoff_page_follows_the_shared_cases() {
        let cases = include_str!("../../../shared/probe/handoff-cases.json");
        let cases: serde_json::Value = serde_json::from_str(cases).unwrap();
        let words = |mode: &serde_json::Value| handoff_text(mode.as_str().unwrap_or_default());
        for case in cases["cases"].as_array().unwrap() {
            let wire = case["wire_mode"].as_str();
            let mode = bootc_shared::fishermand::handoff_mode_of(wire);
            assert_eq!(handoff_text(mode), words(&case["mode"]), "{}", case["name"]);
        }
        assert_ne!(handoff_text("migrate"), handoff_text("soft_reboot"));
        assert_ne!(handoff_text("reboot"), handoff_text("soft_reboot"));
    }
}
