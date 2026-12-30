//! The cards over the page. The later ones are over the earlier ones.

use rune_dux::rune::{Align, El, col, row, text};
use rune_dux::*;

use crate::app::Installer;
use crate::host::Order;
use crate::i18n::{tr, trf};
use crate::pages::{Ui, line, muted};
use crate::picture;

pub fn build(app: &Installer, b: Ui<'_, '_>) {
    let over = app.overlays;
    let open = [
        (app.gate_open(), gate as fn(&Installer, Ui<'_, '_>)),
        (over.power, power),
        (over.tour, tour),
        (over.cancel, cancel),
        (over.qr, qr),
    ];
    let last = open.iter().rposition(|(open, _)| *open);
    for (at, (open, card)) in open.into_iter().enumerate() {
        if open {
            b.enabled = Some(at) == last;
            card(app, b);
        }
    }
    b.enabled = last.is_none();
}

fn close(b: Ui<'_, '_>, close: fn(&mut Installer)) -> El {
    let button = Button::new("overlay-close", tr("Close")).tonal();
    let button = button.on_press(move |app: &mut Installer, _| close(app));
    let button = button.build(b).autofocus();
    row().w_full().center().child(button)
}

/// The buttons at the end of a card.
fn buttons(buttons: impl IntoIterator<Item = El>) -> El {
    row().w_full().justify_end().gap(SPACE_M).children(buttons)
}

/// What the computer lacks. Too little memory or too few cores can be passed over; a start
/// without UEFI can't.
fn gate(app: &Installer, b: Ui<'_, '_>) {
    let t = Theme::new(b.look);
    let lacks = app.unmet();
    let why = lacks
        .iter()
        .map(|what| app.brand.text(&format!("requirements_{what}")));
    let why: Vec<String> = why.filter(|line| !line.is_empty()).collect();
    let on = match lacks.contains(&"uefi") {
        true => Button::new("gate-firmware", tr("Firmware setup"))
            .on_press(|app: &mut Installer, ev| app.order(Order::FirmwareSetup, ev)),
        false => Button::new("gate-continue", tr("Continue anyway"))
            .on_press(|app: &mut Installer, _| app.gates_accepted = true),
    };
    let off = Button::new("gate-power", tr("Power off")).tonal();
    let off = off.on_press(|app: &mut Installer, _| app.overlays.power = true);
    let content = col()
        .w_full()
        .gap(SPACE_M)
        .child(line(why.join("\n"), t.warning).font(t.body()))
        .child(buttons([on.build(b).autofocus(), off.build(b)]));
    let title = app.brand.text("requirements_title");
    Overlay::new("gate", title).alert().build(b, [content]);
}

fn power(app: &Installer, b: Ui<'_, '_>) {
    let mut orders = vec![
        (
            tr("Power off"),
            tr("Shut down this computer"),
            Order::PowerOff,
        ),
        (tr("Restart"), tr("Restart this computer"), Order::Restart),
    ];
    // The gate offers it by itself.
    if !app.unmet().contains(&"uefi") {
        orders.push((
            tr("Firmware setup"),
            tr("Reboot into the firmware settings"),
            Order::FirmwareSetup,
        ));
    }
    let count = orders.len();
    let items = orders
        .into_iter()
        .enumerate()
        .map(|(at, (what, detail, order))| {
            ListItem::new(format!("power-{at}"), what)
                .detail(detail)
                .action()
                .place(Place::of(at, count))
                .on_press(move |app: &mut Installer, ev| app.order(order, ev))
                .build(b)
        });
    let items = col()
        .w_full()
        .gap(LIST_GAP)
        .children(items.collect::<Vec<_>>());
    let shut = |app: &mut Installer| app.overlays.power = false;
    let close = close(b, shut).mt(SPACE_S);
    Overlay::new("power-card", tr("Power"))
        .width(420.0)
        .on_close(move |app: &mut Installer, _| shut(app))
        .build(b, [items, close]);
}

fn cancel(app: &Installer, b: Ui<'_, '_>) {
    let t = Theme::new(b.look);
    let said = &app.install.progress;
    let copies = bootc_shared::source_check::copy_cancel(said.source_reuse.as_ref(), said.step);
    let own = app.brand.text("progress_reuse_cancel");
    let what = match copies && !own.is_empty() {
        true => own,
        false => tr(
            "The disk is already changed. If you stop now, this computer cannot start from it until you run the installer again.",
        ),
    };
    let keep = Button::new("cancel-keep", tr("Keep installing"))
        .on_press(|app: &mut Installer, _| app.overlays.cancel = false);
    let stop = Button::new("cancel-stop", tr("Stop and discard"))
        .kind(ButtonKind::Destructive)
        .on_press(|app: &mut Installer, ev| app.cancel(ev));
    let content = col()
        .w_full()
        .gap(SPACE_M)
        .child(line(what, t.warning).font(t.body()))
        .child(buttons([keep.build(b).autofocus(), stop.build(b)]));
    Overlay::new("cancel-card", tr("Stop the installer?"))
        .alert()
        .on_close(|app: &mut Installer, _| app.overlays.cancel = false)
        .build(b, [content]);
}

fn tour(app: &Installer, b: Ui<'_, '_>) {
    let slides = app.slides();
    let at = bootc_shared::tour::clamp_index(app.slide, slides.len());
    let Some(slide) = slides.get(at) else {
        return;
    };
    let t = Theme::new(b.look);
    let (number, count) = ((at + 1).to_string(), slides.len().to_string());
    let title = match slide.title.is_empty() {
        true => trf("Slide %1 of %2", &[&number, &count]),
        false => slide.title.clone(),
    };
    let mut content = col().w_full().gap(SPACE_M);
    if let Some(Some(picture)) = app.slide_pictures.get(at) {
        content = content.child(picture::fitted(picture).w_full().h(240.0));
    }
    if !slide.description.is_empty() {
        content = content.child(muted(b, &slide.description));
    }
    let turn = |key: &str, arrow: &str, name: String, to: Option<usize>| {
        Button::new(key, arrow)
            .tonal()
            .enabled(to.is_some())
            .on_press(move |app: &mut Installer, _| app.slide = to.unwrap_or_default())
            .build(b)
            .label(name)
    };
    let next = Some(at + 1).filter(|at| *at < slides.len());
    let back = turn("tour-back", "‹", tr("Back"), at.checked_sub(1));
    let next = turn("tour-next", "›", tr("Continue"), next);
    let place = text(trf("%1 / %2", &[&number, &count]));
    let place = place
        .font(t.small())
        .color(t.text_variant)
        .align(Align::Center);
    let turns = row().w_full().items_center().justify_between();
    let turns = turns.child(back).child(place).child(next);
    let shut = |app: &mut Installer| app.overlays.tour = false;
    let close = close(b, shut);
    Overlay::new("tour-card", title)
        .width(560.0)
        .scrim(0.85)
        .on_close(move |app: &mut Installer, _| shut(app))
        .build(b, [content.child(turns).child(close)]);
}

fn qr(app: &Installer, b: Ui<'_, '_>) {
    let Some(code) = app.install.qr() else {
        return;
    };
    let title = tr("Recovery Key QR Code");
    // Readers need four modules of white around it.
    let dark = |x: usize, y: usize| code.get_module(x as i32 - 4, y as i32 - 4);
    let picture = qr_code(&title, 320.0, code.size() as usize + 8, dark);
    let done = Button::new("qr-done", tr("Done"));
    let done = done.on_press(|app: &mut Installer, _| app.overlays.qr = false);
    let content = col()
        .w_full()
        .items_center()
        .gap(SPACE_M)
        .child(picture)
        .child(done.build(b).autofocus());
    Overlay::new("qr-card", title)
        .width(420.0)
        .scrim(0.85)
        .on_close(|app: &mut Installer, _| app.overlays.qr = false)
        .build(b, [content]);
}
