//! The window: its header, the step rail, and the page or question below them.

mod after;
mod review;
mod setup;

use bootc_shared::{branding, offline};
use branding::LogoSource;
use qrcodegen::{QrCode, QrCodeEcc};
use rune_libcosmic::prelude::*;
use rune_libcosmic::rune_desktop::icon as desktop_icon;
use rune_libcosmic::rune_desktop::rune::{Color, Pixels, SurfaceFit};

use crate::app::{Installer, Question};
use crate::copy;
use crate::i18n::{tr, tr_with};
use crate::page::{Group, Page};

type Bld<'a> = Build<'a, Installer>;

pub fn view(app: &Installer, b: &mut Bld<'_>) -> El {
    let header = header(app, b);
    let content = match app.question {
        Some(Question::Exit) => {
            let body = match app.installing {
                true => copy::EXIT_BODY_INSTALLING,
                false => copy::EXIT_BODY,
            };
            ask(b, copy::EXIT_TITLE, tr(body), copy::EXIT_CANCEL, {
                Button::destructive("confirm-exit", tr(copy::EXIT_CONFIRM))
                    .on_press(|app: &mut Installer, ev| app.exit(ev))
            })
        }
        Some(Question::Cancel) => ask(
            b,
            copy::CANCEL_TITLE,
            after::cancel_body(app),
            copy::CANCEL_KEEP,
            {
                Button::destructive("confirm-cancel", tr(copy::CANCEL_CONFIRM))
                    .on_press(|app: &mut Installer, _| app.cancel_install())
            },
        ),
        Some(Question::Qr) => after::qr_dialog(app, b),
        None => {
            // libcosmic keeps the width of a scroll bar free at the end.
            let e = col().w_full().h_full().gap(space::S).pl(space::L).pr(39.0);
            let e = e.pt(space::S).pb(space::M).child(rail(app, b));
            // The key keeps one page from starting where another was scrolled to.
            let page = col().key(app.page.slug()).w_full().grow(1.0);
            e.child(page.min_h(0.0).child(page_of(app, b)))
        }
    };
    window(b, header, content)
}

fn page_of(app: &Installer, b: &Bld<'_>) -> El {
    match app.page {
        Page::Requirements => setup::requirements(app, b),
        Page::TryOrInstall => setup::welcome(app, b),
        Page::Image => setup::image(app, b),
        Page::Language => setup::language(app, b),
        Page::Keyboard => setup::keyboard(app, b),
        Page::Timezone => setup::timezone(app, b),
        Page::Network => setup::network(app, b),
        Page::Prerelease => setup::prerelease(app, b),
        Page::Eula => setup::eula(app, b),
        Page::Rst => setup::rst(app, b),
        Page::Disk => setup::disk(app, b),
        Page::WipeOrFree => setup::wipe_or_free(app, b),
        Page::Encryption => setup::encryption(app, b),
        Page::Options => setup::options(app, b),
        Page::Account => setup::account(app, b),
        Page::Tour => review::tour(app, b),
        Page::Confirm => review::confirm(app, b),
        Page::Installing => after::installing(app, b),
        Page::RecoveryKey => after::recovery_key(app, b),
        Page::Handoff => after::handoff(app, b),
        Page::Done => after::done(app, b),
    }
}

/// A question with an answer that goes back to the page.
fn ask(b: &Bld<'_>, title: &str, body: String, keep: &str, act: Button<Installer>) -> El {
    let s = Style::of(b.look);
    let back = |app: &mut Installer, _: &mut Event<'_>| app.answer();
    let keep = Button::standard("keep", tr(keep)).on_press(back);
    let answers = vec![keep.build(b), act.build(b)];
    question(b, &tr(title), s.text(body, s.body()), answers, back)
}

fn header(app: &Installer, b: &Bld<'_>) -> El {
    let s = Style::of(b.look);
    let (n, total) = app.step();
    let values = [
        ("n", &*n.to_string()),
        ("total", &total.to_string()),
        ("title", &tr(app.page.title())),
    ];
    let step = tr_with(copy::HEADER_STEP, &values);
    let title = row()
        .px(space::XS)
        .pb(1.0)
        .child(s.header_text(step.clone()));
    let bar = progress(b, "steps", &step, Some(n as f32 / total as f32));
    let exit = Button::standard("exit", tr(copy::EXIT_BUTTON))
        .on_press(|app: &mut Installer, ev| app.request_exit(ev))
        .build_in_header(b);
    header_bar(b, vec![title], vec![el().w(120.0).child(bar), exit])
}

/// The groups of this install, and where it is.
fn rail(app: &Installer, b: &Bld<'_>) -> El {
    let s = Style::of(b.look);
    let pages = app.shown_pages();
    let here = app.page.group();
    let line = s.fg.alpha(0.25);
    let shown = |g: &Group| pages.iter().any(|p| p.group() == *g);
    let mut rail = row().w_full().items_center().gap(space::XS);
    for (i, group) in Group::ORDER.into_iter().filter(shown).enumerate() {
        if i > 0 {
            rail = rail.child(el().size(20.0, 1.0).fill(line));
        }
        let color = match group.cmp(&here) {
            std::cmp::Ordering::Less => s.accent.alpha(0.5),
            std::cmp::Ordering::Equal => s.accent,
            std::cmp::Ordering::Greater => line,
        };
        let name = tr(group.title());
        rail = rail.child(el().size(8.0, 8.0).radius(4.0).fill(color));
        rail = rail.child(match group == here {
            true => s.text(name, s.caption_heading()).color(s.accent),
            false => s.text(name, s.caption()),
        });
    }
    rail
}

/// A page: its title, a line below unless that is empty, `body` over the rest, and `foot`.
fn page_frame(b: &Bld<'_>, title: String, subtitle: String, body: El, foot: El) -> El {
    let s = Style::of(b.look);
    let e = col().w_full().h_full().gap(space::S);
    let e = e.child(s.text(title, s.title2()).role("heading"));
    let e = match subtitle.as_str() {
        "" => e,
        _ => e.child(s.text(subtitle, s.body())),
    };
    e.child(col().w_full().grow(1.0).min_h(0.0).child(body))
        .child(foot)
}

/// Widgets below each other.
fn stack(gap: f32, parts: Vec<El>) -> El {
    col().w_full().gap(gap).children(parts)
}

/// The same, as tall as the page lets it be.
fn tall_stack(gap: f32, parts: Vec<El>) -> El {
    stack(gap, parts).h_full()
}

fn buttons(buttons: Vec<El>) -> El {
    row().items_center().gap(space::S).children(buttons)
}

/// Buttons at the start and at the end of a line.
fn foot(start: Vec<El>, end: Vec<El>) -> El {
    let e = row().w_full().items_center().gap(space::S).children(start);
    e.child(el().grow(1.0)).children(end)
}

fn back_button(b: &Bld<'_>) -> El {
    Button::standard("back", tr(copy::BACK))
        .on_press(|app: &mut Installer, _| app.back())
        .build(b)
}

fn next_button(b: &Bld<'_>, live: bool) -> El {
    Button::suggested("continue", tr(copy::CONTINUE))
        .on_press(|app: &mut Installer, _| app.next())
        .live(live)
        .build(b)
}

/// Back and Continue. A Continue that isn't live shows what the page waits for.
fn nav(b: &Bld<'_>, live: bool) -> El {
    foot(vec![back_button(b)], vec![next_button(b, live)])
}

fn body_text(b: &Bld<'_>, words: impl Into<String>) -> El {
    let s = Style::of(b.look);
    s.text(words, s.body())
}

fn colored(b: &Bld<'_>, words: impl Into<String>, color: Color) -> El {
    body_text(b, words).color(color)
}

/// A card with a warning in it.
fn warning_card(b: &Bld<'_>, words: String) -> El {
    let s = Style::of(b.look);
    let e = row().w_full().items_center().gap(space::XS);
    let e = e.child(icon(b, "dialog-warning-symbolic", 16.0));
    let words = colored(b, words, s.warning).grow(1.0).shrink().min_w(0.0);
    card(b, e.child(words))
}

/// Things in the middle of a line, below each other.
fn hero(parts: Vec<El>) -> El {
    // iced rounds the middle down, and Rune up.
    let e = col().w_full().items_center().gap(space::S).pb(1.0);
    e.children(parts)
}

/// A line that a product may word its own way.
fn line(key: &str) -> String {
    branding::text(key)
}

fn with_product(message: &str) -> String {
    tr(message).replace("{product}", branding::name())
}

/// What a filesystem is called.
fn filesystem_label(name: &str) -> String {
    match name {
        "zfs" => Some(line("filesystem_zfs_label")).filter(|l| !l.is_empty()),
        _ => None,
    }
    .unwrap_or_else(|| name.into())
}

/// What an encryption type is called, or how it is described.
fn encryption_text(enc_type: &str, what: &str) -> String {
    let id = if enc_type.is_empty() {
        "none"
    } else {
        enc_type
    };
    line(&format!("encryption_{}_{what}", id.replace('-', "_")))
}

/// The product's picture for `asset`, or else its logo.
fn artwork(b: &Bld<'_>, asset: &str) -> Option<El> {
    let brand = branding::get();
    let find = |spec: &str| match branding::logo_source(spec, offline::in_flatpak()) {
        LogoSource::File(path) => std::fs::File::open(&path).ok().map(|_| path),
        LogoSource::Theme(name) => desktop_icon::lookup(&name).map(|_| name),
        LogoSource::None => None,
    };
    let own = brand.assets.get(asset).and_then(|spec| find(spec));
    let name = own.or_else(|| find(&brand.logo))?;
    let fg = Style::of(b.look).fg;
    Some(desktop_icon::picture(&name, 96.0, fg))
}

/// `text` as a code for a phone, with the white edge that scanners need.
fn qr_code(text: &str) -> Option<El> {
    const EDGE: i32 = 4;
    let code = QrCode::encode_text(text, QrCodeEcc::Medium).ok()?;
    let modules = code.size() + 2 * EDGE;
    let scale = (320 / modules).max(2);
    let side = modules * scale;
    let mut rgba = Vec::with_capacity((side * side * 4) as usize);
    for y in 0..side {
        for x in 0..side {
            let dark = code.get_module(x / scale - EDGE, y / scale - EDGE);
            let v = if dark { 0 } else { 255 };
            rgba.extend([v, v, v, 255]);
        }
    }
    let pixels = Pixels::from_rgba(side as u32, side as u32, rgba);
    let e = el().size(side as f32, side as f32);
    Some(e.pixels_fit(&pixels, SurfaceFit::Fit))
}
