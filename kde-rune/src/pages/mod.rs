//! What is on each page.

mod after;
mod confirm;
mod disk;
mod install;
mod region;
mod start;
mod user;

use bootc_shared::branding::{LogoSource, logo_source};
use bootc_shared::offline;
use rune_plasma::rune::{Align, El, Pixels, SurfaceFit, col, el};
use rune_plasma::{App, Build, Style, centered_page, heading, icon, label, scroll_view, units};

use crate::installer::Installer;
use crate::steps::Step;

type B<'a> = Build<'a, Installer>;

pub fn build(app: &Installer, b: &mut B<'_>) -> El {
    match app.step {
        Step::Requirements => start::requirements(app, b),
        Step::TryOrInstall => start::welcome(app, b),
        Step::Language | Step::Keyboard | Step::Timezone => region::build(app, b),
        Step::Network => start::network(app, b),
        Step::Prerelease => start::prerelease(app, b),
        Step::Eula => start::eula(app, b),
        Step::Rst => start::rst(app, b),
        Step::Disk => disk::build(app, b),
        Step::WipeOrFree => disk::existing_data(app, b),
        Step::Encryption => user::encryption(app, b),
        Step::Account => user::account(app, b),
        Step::Confirm => confirm::build(app, b),
        Step::Install => install::build(app, b),
        Step::RecoveryKey => after::recovery_key(app, b),
        Step::Handoff => after::handoff(app, b),
        Step::Done => after::done(app, b),
    }
}

/// How wide the cards are.
pub fn card_width<A: App>(b: &Build<'_, A>) -> f32 {
    (b.width - 4.0 * units::GRID_UNIT).min(30.0 * units::GRID_UNIT)
}

/// A page whose content is in the middle.
fn centered(b: &B<'_>, parts: Vec<El>) -> El {
    let width = card_width(b);
    let content = col().items_center().gap(units::LARGE_SPACING);
    let content = content.py(units::LARGE_SPACING).children(parts);
    centered_page(b, "page", width, content)
}

/// A page that starts at the top. Each part comes with the space under it.
fn stacked(b: &B<'_>, parts: Vec<(El, f32)>) -> El {
    let mut content = col().w_full().items_center();
    let last = parts.len() - 1;
    for (i, (part, below)) in parts.into_iter().enumerate() {
        let below = if i == last { 0.0 } else { below };
        let part = el().w_full().max_w(card_width(b)).child(part);
        content = content.child(part.pb(below));
    }
    scroll_view(b, "page", content)
}

/// The space between the parts of a page, and more of it after a part that belongs less to
/// the next one.
const NEAR: f32 = units::SMALL_SPACING;
const FAR: f32 = units::SMALL_SPACING + units::LARGE_SPACING;

fn middle(b: &B<'_>, words: impl Into<String>) -> El {
    label(b, words).w_full().align(Align::Center)
}

/// Less important text.
fn faint(b: &B<'_>, words: impl Into<String>, opacity: f32) -> El {
    middle(b, words).opacity(opacity)
}

fn title(b: &B<'_>, words: impl Into<String>) -> El {
    heading(b, 1, words).w_full().align(Align::Center)
}

fn bold_title(b: &B<'_>, words: impl Into<String>) -> El {
    let s = Style::of(&b.look);
    title(b, words).font(s.primary(1))
}

fn bold(b: &B<'_>, words: impl Into<String>) -> El {
    label(b, words).font(Style::of(&b.look).bold())
}

/// In the middle of the width it has.
fn alone(part: El) -> El {
    col().w_full().items_center().child(part)
}

fn picture(b: &B<'_>, name: &str, size: f32) -> El {
    icon::icon(name, size, Style::of(&b.look).text)
}

/// The first of these pictures of the branding that there is, else the icon.
fn artwork(b: &B<'_>, sources: &[&str], otherwise: &str) -> El {
    let size = units::ICON_ENORMOUS;
    for source in sources {
        match logo_source(source, offline::in_flatpak()) {
            LogoSource::File(path) => {
                if let Some(picture) = file(&path, size) {
                    return picture;
                }
            }
            LogoSource::Theme(name) if has_icon(&name) => return picture(b, &name, size),
            _ => {}
        }
    }
    picture(b, otherwise, size)
}

fn has_icon(name: &str) -> bool {
    icon::exists(name) || icon::lookup(name).is_some()
}

fn file(path: &str, size: f32) -> Option<El> {
    use rune_plasma::rune::image::raster_rgba_contain;
    use std::cell::RefCell;
    use std::collections::HashMap;
    thread_local! {
        static SEEN: RefCell<HashMap<String, Option<Pixels>>> = RefCell::default();
    }
    let load = || {
        let bytes = std::fs::read(path).ok()?;
        let most = (size * 2.0) as u32;
        let (w, h, rgba) = raster_rgba_contain(&bytes, most, most, Default::default()).ok()?;
        Some(Pixels::from_rgba(w, h, rgba))
    };
    let pixels = SEEN.with_borrow_mut(|seen| {
        let entry = seen.entry(path.to_owned());
        entry.or_insert_with(load).clone()
    })?;
    let picture = el().size(size, size).pixels_fit(&pixels, SurfaceFit::Fit);
    Some(picture.a11y_hidden())
}
