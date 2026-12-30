//! What the installer asks and shows over its window.

use std::time::Duration;

use bootc_shared::rules::ERASE_COUNTDOWN_SECONDS;
use bootc_shared::{branding, hardware};
use qrcodegen::{QrCode, QrCodeEcc};
use rune_pantheon::rune::{El, Pixels, SurfaceFit, col, el, row};
use rune_pantheon::{Build, Button, ButtonStyle, Dialog, Event, Label, LogView, MessageDialog};

use crate::app::Installer;
use crate::i18n::{tr, tr_with};
use crate::{install, system};

#[derive(Clone, Debug, PartialEq)]
pub enum Asking {
    /// Whether to stop the install.
    Cancel,
    /// Whether to leave during the install.
    Exit,
    /// Whether to erase a disk that holds data and has no room beside it. The button works when
    /// no seconds are left.
    Erase {
        left: u8,
    },
    PowerOff,
    Log {
        text: String,
        copied: bool,
    },
    QrCode,
}

/// Counts down before a disk with data on it can be erased.
pub fn ask_erase(app: &mut Installer, ev: &mut Event<'_>) {
    let left = ERASE_COUNTDOWN_SECONDS;
    app.asking = Some(Asking::Erase { left });
    if app.is_live() {
        count_down(app, left, ev);
    }
}

fn count_down(app: &mut Installer, left: u8, ev: &mut Event<'_>) {
    let job = || std::thread::sleep(Duration::from_secs(1));
    app.background(ev, job, move |app, (), ev| {
        // Another count can have started since.
        if app.asking == Some(Asking::Erase { left }) && left > 0 {
            app.asking = Some(Asking::Erase { left: left - 1 });
            count_down(app, left - 1, ev);
        }
    });
}

pub fn show_log(app: &mut Installer) {
    let text = std::fs::read(install::log_path()).unwrap_or_default();
    let text = match String::from_utf8_lossy(&text) {
        text if text.is_empty() => tr("Log not available."),
        text => text.into_owned(),
    };
    app.asking = Some(Asking::Log {
        text,
        copied: false,
    });
}

fn dismiss(app: &mut Installer, _: &mut Event<'_>) {
    app.asking = None;
}

pub fn show(app: &Installer, b: &mut Build<'_, Installer>) {
    let Some(asking) = &app.asking else { return };
    let warn = |title, text| MessageDialog::new("question", "dialog-warning", title, text);
    let keep = |label| Button::new("keep", label).first().on_press(dismiss);
    let act = |label| Button::new("act", label).style(ButtonStyle::Destructive);
    match asking {
        Asking::Cancel => {
            let text = match install::leaves_disk(app) {
                true => branding::text("progress_reuse_cancel"),
                false => tr(
                    "The installation stops and the disk is left incomplete. You can start \
                     again afterwards.",
                ),
            };
            let stop = act(tr("Cancel installation")).on_press(|app: &mut Installer, ev| {
                app.asking = None;
                install::cancel(app, ev);
            });
            warn(tr("Cancel the installation?"), text)
                .button(keep(tr("Continue installing")))
                .button(stop)
        }
        Asking::Exit => {
            let leave = act(tr("Exit")).on_press(|app: &mut Installer, ev| {
                install::cancel(app, ev);
                ev.close();
            });
            warn(tr("Exit Installer?"), tr("Any progress will be lost."))
                .button(keep(tr("Cancel")))
                .button(leave)
        }
        Asking::Erase { left } => {
            let disk = app.picked_disk().map_or("", |d| &d.path);
            let text = tr_with(
                "Everything on {disk} will be erased, and this cannot be undone.",
                &[("disk", disk)],
            );
            let label = match left {
                0 => tr("Erase everything"),
                left => tr_with("Erase everything ({left})", &[("left", &left.to_string())]),
            };
            let erase = act(label)
                .enabled(*left == 0)
                .on_press(|app: &mut Installer, ev| install::start(app, None, ev));
            warn(tr("Erase the whole disk?"), text)
                .button(keep(tr("Back")))
                .button(erase)
        }
        Asking::PowerOff => return power_off(b),
        Asking::Log { text, copied } => return log(text, *copied, b),
        Asking::QrCode => return qr_code(&app.recovery.key, b),
    }
    .on_close(dismiss)
    .show(b);
}

fn close() -> Button<Installer> {
    Button::new("keep", tr("Close")).first().on_press(dismiss)
}

fn power_off(b: &mut Build<'_, Installer>) {
    let mut choices = vec![
        Button::new("power-off", tr("Power off"))
            .on_press(|app: &mut Installer, ev| app.power_off(ev)),
        Button::new("restart", tr("Restart")).on_press(|app: &mut Installer, ev| app.restart(ev)),
    ];
    if system::is_uefi() {
        let setup = Button::new("firmware", tr("Firmware setup"));
        choices.push(setup.on_press(|app: &mut Installer, _| {
            if !app.is_demo() {
                bootc_wizard::system::spawn(&hardware::firmware_setup_command());
            }
        }));
    }
    let choices = choices
        .into_iter()
        .map(|choice| choice.build(b).w_full())
        .collect::<Vec<El>>();
    let choices = col().w_full().gap(6.0).children(choices);
    Dialog::new("power", tr("Power off"), choices)
        .width(360.0)
        .button(close())
        .on_close(dismiss)
        .show(b);
}

fn log(text: &str, copied: bool, b: &mut Build<'_, Installer>) {
    let copy = Button::new("copy", if copied { tr("Copied") } else { tr("Copy") });
    let copy = copy.on_press(|app: &mut Installer, ev| {
        if let Some(Asking::Log { text, copied }) = &mut app.asking {
            ev.tx.copy(text.clone());
            *copied = true;
        }
    });
    let view = LogView::new("log-view", tr("Installation log"), text).build(b);
    let content = col()
        .w_full()
        .h((b.height - 120.0).clamp(80.0, 260.0))
        .gap(6.0)
        .child(view.flex_basis(0.0))
        .child(row().w_full().justify_end().child(copy.build(b)));
    Dialog::new("log", tr("Installation log"), content)
        .width(560.0)
        .button(close())
        .on_close(dismiss)
        .show(b);
}

fn qr_code(key: &str, b: &mut Build<'_, Installer>) {
    let words = tr("Scan this code into a password manager, then write the key down too.");
    let mut content = col()
        .w_full()
        .gap(12.0)
        .items_center()
        .child(Label::new(words).build(b));
    if let Some(code) = qr_pixels(key) {
        let label = tr("Show QR Code for Recovery Key");
        content = content.child(
            el().size(240.0, 240.0)
                .role("img")
                .label(label)
                .pixels_fit(&code, SurfaceFit::Fit),
        );
    }
    let title = tr("Recovery key");
    Dialog::new("qr-code", title, content)
        .width(300.0)
        .button(close().style(ButtonStyle::Suggested))
        .on_close(dismiss)
        .show(b);
}

/// The key as a code. Black on white whatever the theme: a scanner needs it.
fn qr_pixels(key: &str) -> Option<Pixels> {
    const SCALE: i32 = 8;
    let code = QrCode::encode_text(key, QrCodeEcc::Medium).ok()?;
    let side = (code.size() + 2) * SCALE;
    let cells = (0..side).flat_map(|y| (0..side).map(move |x| (x / SCALE - 1, y / SCALE - 1)));
    let rgba = cells.flat_map(|(x, y)| match code.get_module(x, y) {
        true => [0, 0, 0, 255],
        false => [255; 4],
    });
    Some(Pixels::from_rgba(side as u32, side as u32, rgba.collect()))
}
