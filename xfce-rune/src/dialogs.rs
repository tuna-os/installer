//! What is asked or shown over a page.

use std::time::Duration;

use rune_xfce::rune::{Color, El, Shape, canvas, col};
use rune_xfce::{Build, Button, LogView, actions, label, unmarked};

use crate::app::Installer;
use crate::gate;
use crate::i18n::{tr, tr_with};
use crate::pages::{end, progress};
use crate::system::succeeds;

pub enum Dialog {
    /// The install must erase the disk. The button counts down before it can be pressed.
    Erase {
        left: u8,
    },
    /// The window is to be closed while the install runs.
    Exit,
    Cancel,
    PowerOff,
    Log {
        text: String,
        copied: bool,
    },
    Code,
}

/// Lets a second pass for [`Dialog::Erase`], until its button is free.
pub fn count_down(app: &mut Installer) {
    let Some(handle) = app.handle() else {
        return;
    };
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(1));
        handle.update(|app: &mut Installer, _| {
            if let Some(Dialog::Erase { left }) = &mut app.dialog
                && *left > 0
            {
                *left -= 1;
                if *left > 0 {
                    count_down(app);
                }
            }
        });
    });
}

fn close(app: &mut Installer, _: &mut rune_xfce::Event<'_>) {
    app.dialog = None;
}

/// Words, and two buttons of which the first keeps things as they are.
fn question(b: &Build<'_, Installer>, words: String, keep: &str, go: Button<Installer>) -> El {
    let keep = Button::new("dialog-keep", unmarked(&tr(keep)))
        .autofocus()
        .on_press(close)
        .build(b);
    let buttons = actions([keep, go.destructive().build(b)]);
    col()
        .w_full()
        .gap(8.0)
        .child(label(b, words))
        .child(buttons)
}

pub fn view(app: &Installer, b: &mut Build<'_, Installer>) {
    let Some(dialog) = &app.dialog else {
        return;
    };
    let brand = app.system.brand;
    let shut = |b: &Build<'_, Installer>| {
        let close = Button::new("dialog-close", tr("Close")).on_press(close);
        close.build(b)
    };
    let (title, width, content) = match dialog {
        Dialog::Erase { left } => {
            let disk = app.disk.clone().unwrap_or(tr("the selected disk"));
            let words = match left {
                0 => tr("Erase everything"),
                left => tr_with("Erase everything ({left})", &[("left", &left.to_string())]),
            };
            let erase = Button::new("dialog-go", words).enabled(*left == 0);
            let erase = erase.on_press(|app: &mut Installer, ev| {
                app.dialog = None;
                app.advance(ev);
            });
            let words = tr_with(
                "Everything on {disk} will be erased, and this cannot be undone.",
                &[("disk", &disk)],
            );
            let content = question(b, words, "Back", erase);
            (tr("Erase the whole disk?"), 420.0, content)
        }
        Dialog::Exit => {
            let exit = Button::new("dialog-go", unmarked(&tr("E_xit")));
            let exit = exit.on_press(|app: &mut Installer, ev| {
                progress::stop(app, ev);
                ev.close();
            });
            let content = question(b, tr("Any progress will be lost."), "Cancel", exit);
            (tr("Exit Installer?"), 380.0, content)
        }
        Dialog::Cancel => {
            let stop = Button::new("dialog-go", unmarked(&tr("Cancel _installation")));
            let stop = stop.on_press(|app: &mut Installer, ev| {
                app.dialog = None;
                progress::cancel(app, ev);
            });
            // While this computer's system is copied the disk is as it was.
            let words = if app.run.only_copies() {
                brand.text("progress_reuse_cancel")
            } else {
                tr(
                    "The installation stops and the disk is left incomplete. You can start again \
                    afterwards.",
                )
            };
            let content = question(b, words, "_Continue installing", stop);
            (tr("Cancel the installation?"), 400.0, content)
        }
        Dialog::PowerOff => {
            let row = |key: &str, words: &str, command: &'static [&'static str]| {
                Button::new(key, unmarked(&tr(words)))
                    .wide()
                    .on_press(move |_, _| {
                        succeeds(command);
                    })
            };
            let mut content = col()
                .w_full()
                .gap(6.0)
                .child(
                    Button::new("power-off", unmarked(&tr("_Power off")))
                        .wide()
                        .on_press(|_, _| gate::power_off())
                        .build(b),
                )
                .child(row("restart", "Restart", &["systemctl", "reboot"]).build(b));
            if std::path::Path::new("/sys/firmware/efi").exists() {
                let command = &["systemctl", "reboot", "--firmware-setup"];
                content = content.child(row("firmware", "_Firmware setup", command).build(b));
            }
            let content = content.child(actions([shut(b)]));
            (tr("Power off"), 360.0, content)
        }
        Dialog::Log { text, copied } => {
            let log = LogView::new("log", tr("Install log"), text.clone());
            let log = log.mono().follow().build(b);
            let copy = match copied {
                true => tr("Copied"),
                false => unmarked(&tr("Co_py")),
            };
            let copy = Button::new("copy", copy).on_press(|app: &mut Installer, ev| {
                if let Some(Dialog::Log { text, copied }) = &mut app.dialog {
                    ev.tx.copy(text.clone());
                    *copied = true;
                }
            });
            let content = col()
                .w_full()
                .gap(8.0)
                .child(col().w_full().h(280.0).child(log))
                .child(actions([copy.build(b), shut(b)]));
            (tr("Install log"), 560.0, content)
        }
        Dialog::Code => {
            let words = tr("Scan this code into a password manager, then write the key down too.");
            let content = col()
                .w_full()
                .gap(8.0)
                .child(label(b, words))
                .child(code(&app.key.key))
                .child(actions([shut(b)]));
            (tr("Recovery key QR code"), 300.0, content)
        }
    };
    rune_xfce::Dialog::new(title, width)
        .urgent()
        .on_close(close)
        .build(b, content);
}

/// `text` as a QR code. The one of a recovery key must not be read aloud or logged.
fn code(text: &str) -> El {
    const SIZE: f32 = 240.0;
    let Ok(code) = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Medium) else {
        return col();
    };
    let count = code.size();
    let cell = SIZE / (count + 2) as f32;
    let mut shape = Shape::new().rect([0.0, 0.0, SIZE, SIZE], Color::WHITE);
    for y in 0..count {
        for x in 0..count {
            if code.get_module(x, y) {
                let at = |n: i32| (n + 1) as f32 * cell;
                // A little larger than the cell, or light shows between two.
                let square = [at(x), at(y), cell + 0.25, cell + 0.25];
                shape = shape.rect(square, Color::BLACK);
            }
        }
    }
    let picture = canvas(shape).size(SIZE, SIZE).a11y_hidden();
    col().w_full().items_center().child(picture)
}

/// Shows the log of the installs.
pub fn show_log(app: &mut Installer) {
    let text = std::fs::read(end::log_path())
        .map(|text| String::from_utf8_lossy(&text).into_owned())
        .unwrap_or_default();
    let text = if text.is_empty() {
        tr("Log not available.")
    } else {
        text
    };
    app.dialog = Some(Dialog::Log {
        text,
        copied: false,
    });
}
