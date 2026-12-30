//! What each page shows.

mod confirm;
mod end;
mod setup;

use rune_dux::rune::{Align, Color, El, TextStyle, col, row, text};
use rune_dux::rune_desktop::{Build, Event};
use rune_dux::*;

use crate::app::{Installer, Page};
use crate::host::Order;
use crate::i18n::{tr, trf};

pub type Ui<'a, 'b> = &'a mut Build<'b, Installer>;

pub fn view(app: &Installer, b: Ui<'_, '_>) -> El {
    match app.page {
        Page::Welcome => welcome(app, b),
        Page::Session => setup::session(app, b),
        Page::Source => setup::source(app, b),
        Page::Disk => setup::disk(app, b),
        Page::Encryption => setup::encryption(app, b),
        Page::Account => setup::account(app, b),
        Page::Confirm => confirm::confirm(app, b),
        Page::Progress => end::progress(app, b),
        Page::Done => end::done(app, b),
        Page::RecoveryKey => end::recovery_key(app, b),
        Page::Handoff => end::handoff(app, b),
        Page::IntelRst => intel_rst(b),
        Page::ExistingData => existing_data(app, b),
        Page::Prerelease => prerelease(app, b),
        Page::Terms => terms(app, b),
    }
}

pub fn title(b: Ui<'_, '_>, words: impl Into<String>) -> El {
    let t = Theme::new(b.look);
    text(words.into())
        .font(t.title())
        .color(t.text)
        .wrap()
        .w_full()
        .role("heading")
}

pub fn line(words: impl Into<String>, color: Color) -> El {
    text(words.into()).color(color).wrap().w_full()
}

/// A line in the usual size and a dim colour.
pub fn muted(b: Ui<'_, '_>, words: impl Into<String>) -> El {
    let t = Theme::new(b.look);
    line(words, t.text_variant).font(t.body())
}

pub fn small(b: Ui<'_, '_>, words: impl Into<String>, color: Color) -> El {
    line(words, color).font(Theme::new(b.look).small())
}

/// A small line that is read out when it appears, or nothing when there is nothing to say.
pub fn alert(b: Ui<'_, '_>, key: &str, words: &str, color: Color) -> Option<El> {
    let line = (!words.is_empty()).then(|| small(b, words, color));
    line.map(|l| l.key(key.to_owned()).role("alert"))
}

pub fn back(b: Ui<'_, '_>) -> El {
    let back = Button::new("back", tr("Back")).tonal();
    back.on_press(|app: &mut Installer, ev| app.back(ev))
        .build(b)
}

/// The button that goes on, which waits until the page has what it needs.
pub fn go_on(app: &Installer, b: Ui<'_, '_>) -> El {
    let next = Button::new("next", tr("Continue")).enabled(app.can_advance());
    next.on_press(|app: &mut Installer, ev| app.advance(ev))
        .build(b)
}

/// The buttons at the bottom: one at each end.
pub fn ends(left: El, right: El) -> El {
    row().w_full().justify_between().child(left).child(right)
}

/// A page with its text at the top and its buttons at the bottom.
pub fn tall() -> El {
    col().w_full().h_full().gap(SPACE_M)
}

/// A page that stands in the middle, or scrolls when it is too long.
pub fn middle(gap: f32, content: impl IntoIterator<Item = El>) -> El {
    let column = col().w_full().max_w(520.0).gap(gap).children(content);
    let page = col().w_full().min_h_frac(1.0).center().pb(1.0);
    scroll("page", page.child(column))
}

fn power_off(b: Ui<'_, '_>) -> Button<Installer> {
    let _ = b;
    let button = Button::new("power-off", tr("Power off")).tonal();
    button.on_press(|app: &mut Installer, ev| app.order(Order::PowerOff, ev))
}

/// The round thing over the first and last title: the logo, or a glyph.
pub fn emblem(app: &Installer, logo: bool, fill: Color, glyph: El) -> El {
    let content = match app.logo.as_ref().filter(|_| logo) {
        Some(logo) => crate::picture::fitted(logo).size(56.0, 56.0),
        None => glyph.a11y_hidden(),
    };
    let disc = row().size(96.0, 96.0).radius(48.0).fill(fill);
    disc.center().self_center().child(content)
}

fn welcome(app: &Installer, b: Ui<'_, '_>) -> El {
    let t = Theme::new(b.look);
    let hexagon = text("⬢")
        .font(TextStyle::new(t.sp(40.0), 400.0))
        .color(t.on_primary_container);
    let product = app.brand.name.as_str();
    let what = match app.is_live() {
        true => tr("Install this system — no download required."),
        false => trf(
            "This wizard will guide you through installing %1 onto your computer.",
            &[product],
        ),
    };
    let subtitle = app.brand.text("welcome_subtitle");
    let mut content = vec![
        emblem(app, true, t.primary_container, hexagon),
        line(app.brand.text("welcome_title"), t.text)
            .font(t.headline())
            .align(Align::Center)
            .role("heading"),
    ];
    if !subtitle.is_empty() {
        let line = line(subtitle, t.text).font(t.large());
        content.push(line.align(Align::Center));
    }
    content.push(muted(b, what).align(Align::Center));
    let on = |app: &mut Installer, ev: &mut Event<'_>| app.advance(ev);
    let buttons = match app.is_live() {
        true => vec![
            Button::new("try", trf("Try %1", &[product]))
                .tonal()
                .on_press(|_: &mut Installer, ev| ev.close()),
            Button::new("next", tr("Install now")).tall().on_press(on),
        ],
        false => vec![
            Button::new("next", app.brand.text("welcome_button"))
                .tall()
                .on_press(on),
        ],
    };
    let buttons = buttons.into_iter().map(|button| button.build(b));
    let row = row().w_full().center().gap(SPACE_M).mt(SPACE_S);
    content.push(row.children(buttons.collect::<Vec<_>>()));
    middle(SPACE_L, content)
}

fn intel_rst(b: Ui<'_, '_>) -> El {
    let why = muted(
        b,
        tr(
            "This computer uses Intel RST (RAID or VMD mode), which hides NVMe disks from the installer. Switch the storage mode to AHCI in the firmware settings to see every disk. You can also continue with the disks listed.",
        ),
    );
    let firmware = Button::new("firmware", tr("Firmware setup")).tonal();
    let firmware = firmware.on_press(|app: &mut Installer, ev| app.order(Order::FirmwareSetup, ev));
    let next = Button::new("next", tr("Continue"));
    let next = next.on_press(|app: &mut Installer, ev| app.advance(ev));
    let left = row()
        .gap(SPACE_M)
        .child(power_off(b).build(b))
        .child(firmware.build(b));
    let content = [
        title(b, tr("Intel RST is on")).align(Align::Center),
        card(b, &tr("Some disks may be missing"), [why]),
        ends(left, next.build(b)),
    ];
    middle(SPACE_L, content)
}

fn existing_data(app: &Installer, b: Ui<'_, '_>) -> El {
    let choices = &app.choices;
    let path = choices.disk.as_ref().map_or("", |d| &d.info.path);
    let must_erase = choices.needs_erase();
    let what = match must_erase {
        true => trf(
            "%1 holds data and its free space is below what the install needs. Using the entire disk erases everything on it.",
            &[path],
        ),
        false => trf(
            "%1 holds data with room to spare. Install into the free space, or use the entire disk and erase everything on it.",
            &[path],
        ),
    };
    let free = ListItem::new("free-space", tr("Install to Free Space"))
        .detail(tr("Keeps the data on the disk."))
        .place(Place::of(0, 2))
        .enabled(!must_erase)
        .selected(!choices.erase)
        .on_press(|app: &mut Installer, _| app.choices.erase = false);
    let erase = ListItem::new("erase", tr("Use Entire Disk"))
        .detail(tr("Erases everything on the disk."))
        .place(Place::of(1, 2))
        .selected(choices.erase)
        .on_press(|app: &mut Installer, _| app.choices.erase = true);
    let next = match choices.countdown {
        0 => tr("Continue"),
        left => trf("Erase and Install (%1)", &[&left.to_string()]),
    };
    let next = Button::new("next", next).enabled(app.can_advance());
    let next = next.on_press(|app: &mut Installer, ev| app.advance(ev));
    let heading = tr("Existing data found");
    let content = [
        title(b, heading.clone()),
        muted(b, what),
        group(heading, [free.build(b), erase.build(b)]),
        ends(back(b), next.build(b)),
    ];
    middle(SPACE_M, content)
}

fn prerelease(app: &Installer, b: Ui<'_, '_>) -> El {
    let (kind, experiment) = &app.release;
    let what = match kind == "experiment" && !experiment.is_empty() {
        true => trf(
            "This image is an experiment: %1. It can break, and it can lose data.",
            &[experiment],
        ),
        false => tr("This image is a pre-release. It can break, and it can lose data."),
    };
    let what = muted(b, what);
    let content = [
        title(b, tr("Disclaimer")).align(Align::Center),
        card(b, &tr("Before you install"), [what]),
        ends(back(b), go_on(app, b)),
    ];
    middle(SPACE_L, content)
}

fn terms(app: &Installer, b: Ui<'_, '_>) -> El {
    let t = Theme::new(b.look);
    let terms = app.terms.as_ref().and_then(|terms| terms.as_ref().ok());
    let words = match terms {
        Some(terms) => terms.clone(),
        None => tr("The terms of use could not be loaded."),
    };
    let words = line(words, t.text).font(t.body()).selectable(true);
    let words = col().key("terms").w_full().max_h(320.0).child(words);
    let words = words.scroll(Default::default());
    let mut content = vec![
        title(b, tr("Terms of use")),
        card(b, &tr("License agreement"), [words]),
    ];
    if terms.is_some() {
        let accept = Button::new("accept", tr("I have read and accept the Terms of Use"))
            .toggle(app.terms_accepted)
            .on_press(|app: &mut Installer, _| app.terms_accepted = !app.terms_accepted);
        content.push(row().w_full().child(accept.build(b)));
        content.push(ends(back(b), go_on(app, b)));
    } else {
        content.push(row().w_full().child(power_off(b).build(b)));
    }
    middle(SPACE_M, content)
}
