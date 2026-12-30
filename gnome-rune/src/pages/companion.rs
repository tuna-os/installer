//! The code that a phone scans to fill in the first account, instead of typing it here.

use std::cell::RefCell;

use adw::Event;
use adw::rune::image::SurfaceFit;
use adw::rune::{Color, El, Pixels, el, text};
use adw::ui::{Painted, Ui};
use qrcodegen::{QrCode, QrCodeEcc};

use crate::app::Installer;
use crate::companion::{Server, Submission, Unavailable, form};
use crate::i18n::tr;
use crate::pages::Page;

/// The most the code takes, with the white around it that a camera needs, in modules.
const SIZE: usize = 240;
const QUIET: usize = 4;

#[derive(Default)]
pub struct State {
    /// Counts the times the page was opened, so that a late server isn't used.
    run: u64,
    server: Option<Server>,
    unavailable: Option<Unavailable>,
    /// What the phone sent, until the account page takes it.
    pub received: Option<Submission>,
}

/// Draws what the GTK frontend's stylesheet and its QR library do.
pub fn painters(ui: Ui) -> Ui {
    ui.painter("QrCode", |code: &Painted<'_>| draw(&code.string("link")))
        .css_class("qr-step-number", |style, label| {
            let badge = el().size(28.0, 28.0).min_w(28.0).radius(14.0).center();
            badge
                .fill(style.accent_bg.alpha(0.15))
                .child(label.color(style.accent))
        })
}

/// The modules of the code, row by row, with the white around them.
fn modules(link: &str) -> Option<(usize, Vec<bool>)> {
    let code = QrCode::encode_text(link, QrCodeEcc::Medium).ok()?;
    let across = code.size() as usize + 2 * QUIET;
    let at = |i: usize| (i as i32) - QUIET as i32;
    let dark = (0..across * across).map(|i| code.get_module(at(i % across), at(i / across)));
    Some((across, dark.collect()))
}

/// Every module is as many pixels wide as the next, so the code stays sharp.
fn pixels(link: &str) -> Option<(Pixels, f32)> {
    thread_local! {
        static LAST: RefCell<Option<(String, Pixels, f32)>> = const { RefCell::new(None) };
    }
    let last = LAST.with_borrow(|last| last.clone().filter(|(l, ..)| l == link));
    if let Some((_, pixels, edge)) = last {
        return Some((pixels, edge));
    }
    let (across, dark) = modules(link)?;
    let points = (SIZE / across).max(1);
    // Twice as fine, for a screen with twice the pixels.
    let (scale, side) = (points * 2, across * points * 2);
    let rgba = (0..side * side).flat_map(|i| {
        let module = (i / side / scale) * across + (i % side) / scale;
        let shade = if dark[module] { 0 } else { 255 };
        [shade, shade, shade, 255]
    });
    let pixels = Pixels::from_rgba(side as u32, side as u32, rgba.collect());
    let edge = (across * points) as f32;
    LAST.set(Some((link.into(), pixels.clone(), edge)));
    Some((pixels, edge))
}

/// On a white card in dark colours too: that is what cameras read.
fn draw(link: &str) -> El {
    let card = el()
        .px(12.0)
        .py(12.0)
        .radius(18.0)
        .fill(Color::WHITE)
        .center();
    match pixels(link).filter(|_| !link.is_empty()) {
        Some((pixels, edge)) => {
            let code = el()
                .size(edge, edge)
                .pixels_fit(&pixels, SurfaceFit::Fit)
                .role("img")
                .label(tr("QR code for the phone setup page"));
            card.child(code)
        }
        None => card.child(text("").w(SIZE as f32).h(SIZE as f32)),
    }
}

pub fn build(app: &mut Installer) {
    for i in 1..=3 {
        let step = format!("companion-step-{i}");
        app.ui
            .append(&Page::Companion.inner("steps"), "CompanionStep", &step);
        app.ui
            .set(&format!("{step}/number"), "label", i.to_string());
    }
    for (button, handler) in [
        ("copy_button", "qr-companion.copy"),
        ("btn_here", "qr-companion.here"),
    ] {
        app.ui
            .connect(&Page::Companion.inner(button), "clicked", handler);
    }
}

pub fn relabel(app: &mut Installer) {
    let steps = [
        tr("Open the camera on your phone"),
        tr("Point it at the code and open the link"),
        tr("Fill in the form and send it. This screen moves on by itself."),
    ];
    for (i, step) in (1..).zip(steps) {
        app.ui
            .set(&format!("companion-step-{i}/text"), "label", step);
    }
    show(app);
}

fn show(app: &mut Installer) {
    let inner = |id| Page::Companion.inner(id);
    let about = match app.companion.unavailable {
        Some(Unavailable::NoNetwork) => tr(
            "This computer is not connected to a network your phone can reach. Continue to enter \
             your details here instead.",
        ),
        _ => tr(
            "This computer can't open a secure connection for your phone. Continue to enter your \
             details here instead.",
        ),
    };
    let shown = match app.companion.unavailable {
        Some(_) => "unavailable",
        None => "companion",
    };
    app.ui.set(&inner("unavailable_page"), "description", about);
    app.ui
        .set(&inner("state_stack"), "visible-child-name", shown);
    let server = app.companion.server.as_ref();
    let (link, host) = server.map_or(("", ""), |s| (&s.link, &s.host));
    show_link(&mut app.ui, link, host);
}

/// Shows the code for a link, and of the link itself only where it goes.
pub fn show_link(ui: &mut Ui, link: &str, host: &str) {
    let inner = |id| Page::Companion.inner(id);
    ui.set(&inner("qr_code"), "link", link);
    ui.set(&inner("address_label"), "label", host);
    ui.set(&inner("copy_button"), "sensitive", !link.is_empty());
}

/// Starts to serve the form. A test has no network, and a picture shows a made-up address.
pub fn enter(app: &mut Installer, ev: &mut Event<'_>) {
    let Some(handle) = app.handle().filter(|_| !app.is_pictured()) else {
        return;
    };
    stop(app);
    app.companion.unavailable = None;
    show(app);
    let run = app.companion.run;
    let form = form(&app.system.brand);
    let start = move || {
        Server::start(form, move |sent| {
            handle.update(move |app: &mut Installer, ev| {
                if app.companion.run == run {
                    receive(app, sent, ev);
                }
            });
        })
    };
    app.background(ev, start, move |app, started, _| {
        // One that comes too late stops as it is dropped here.
        if app.companion.run != run || app.page() != Page::Companion {
            return;
        }
        match started {
            Ok(server) => app.companion.server = Some(server),
            Err(why) => app.companion.unavailable = Some(why),
        }
        show(app);
    });
}

/// Stops to serve it, for good: a code that was scanned before opens nothing any more.
pub fn stop(app: &mut Installer) {
    app.companion.run += 1;
    app.companion.server = None;
}

/// Goes on with what the phone sent.
pub fn receive(app: &mut Installer, sent: Submission, ev: &mut Event<'_>) {
    super::disk::set_hostname(app, &sent.hostname, ev);
    app.companion.received = Some(sent);
    if app.page() == Page::Companion {
        app.advance(ev);
    }
    app.refresh();
}

fn copy(app: &mut Installer, ev: &mut Event<'_>) {
    let Some(server) = &app.companion.server else {
        return;
    };
    ev.tx.copy(server.link.clone());
    let button = Page::Companion.inner("copy_button");
    app.ui.set(&button, "label", tr("Copied"));
    let wait = || std::thread::sleep(std::time::Duration::from_secs(2));
    app.background(ev, wait, move |app, (), _| {
        app.ui.set(&button, "label", tr("Copy link"));
    });
}

pub fn signal(app: &mut Installer, what: &str, ev: &mut Event<'_>) {
    match what {
        "copy" => copy(app, ev),
        "here" => app.next(ev),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_code_has_white_around_it() {
        let (across, dark) = modules("https://192.0.2.10:8443/?token=0123456789abcdef").unwrap();
        assert!(dark[..across * QUIET].iter().all(|d| !d));
        // The corner of the pattern at the top left.
        assert!(dark[across * QUIET + QUIET]);
        let (_, edge) = pixels("https://192.0.2.10:8443/?token=0123456789abcdef").unwrap();
        assert!(edge <= SIZE as f32 && edge > SIZE as f32 / 2.0, "{edge}");
    }
}
