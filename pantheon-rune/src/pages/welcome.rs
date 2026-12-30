use bootc_shared::branding::{self, LogoSource};
use bootc_shared::image_catalog::Catalog;
use bootc_shared::offline;
use rune_pantheon::rune::{El, col, el, row};
use rune_pantheon::{Build, Button, HeaderLabel, Label, Placeholder, Style, icon, rune_desktop};

use crate::app::Installer;
use crate::i18n::{tr, tr_with};

pub fn view(app: &Installer, b: &mut Build<'_, Installer>) -> El {
    let product = [("product", branding::name())];
    let about = tr_with(
        "This assistant installs {product} on this computer.\n\nYou'll choose what to install \
         and where; nothing is written to any disk until you confirm on the final step.",
        &product,
    );
    let own = branding::text("welcome_subtitle");
    let about = match own.is_empty() {
        true => about,
        false => format!("{own}\n\n{about}"),
    };
    let what = Placeholder::new(branding::text("welcome_title")).description(about);
    let leave = Button::new("try", tr_with("Try {product}", &product))
        .on_press(|app: &mut Installer, ev| app.close(ev));
    let mut page = col();
    if let Some(logo) = logo(b) {
        page = page.child(logo);
    }
    page = page
        .child(col().w_full().grow(1.0).center().child(what.build(b)))
        .child(row().w_full().justify_center().child(leave.build(b)));
    match tour(app, b) {
        Some(tour) => page.child(tour),
        None => page,
    }
}

/// The product's logo. Nothing when the product has none, or it can't be found.
pub fn logo(b: &Build<'_, Installer>) -> Option<El> {
    const SIZE: f32 = 96.0;
    let name = match branding::logo_source(&branding::get().logo, offline::in_flatpak()) {
        LogoSource::File(path) => path,
        LogoSource::Theme(name) => name,
        LogoSource::None => return None,
    };
    rune_desktop::icon::lookup(&name)?;
    let logo = icon::status(&name, SIZE, &Style::new(b.look));
    Some(row().w_full().child(logo.a11y_hidden()))
}

/// The families of images in the catalog that say what they are.
pub fn slides(catalog: &Catalog) -> Vec<(String, String)> {
    let mut slides: Vec<(String, String)> = Vec::new();
    for leaf in &catalog.leaves {
        let (name, about) = match leaf.groups.first() {
            Some(family) if family.description.is_empty() => (&family.name, &family.subtitle),
            Some(family) => (&family.name, &family.description),
            None => (&leaf.name, &leaf.description),
        };
        let slide = (name.trim().to_owned(), about.trim().to_owned());
        if !slide.0.is_empty() && !slide.1.is_empty() && !slides.contains(&slide) {
            slides.push(slide);
        }
    }
    slides
}

fn tour(app: &Installer, b: &Build<'_, Installer>) -> Option<El> {
    let slides = slides(&app.system.catalog);
    let (title, about) = slides.get(app.tour)?;
    let (at, last) = (app.tour, slides.len() - 1);
    let position = tr_with(
        "{current} of {total}",
        &[
            ("current", &(at + 1).to_string()),
            ("total", &slides.len().to_string()),
        ],
    );
    let previous = Button::icon("tour-previous", "go-previous-symbolic", tr("Previous"))
        .enabled(at > 0)
        .on_press(|app: &mut Installer, _| app.tour = app.tour.saturating_sub(1));
    let next = Button::icon("tour-next", "go-next-symbolic", tr("Next"))
        .enabled(at < last)
        .on_press(move |app: &mut Installer, _| app.tour = (app.tour + 1).min(last));
    let pager = row()
        .w_full()
        .center()
        .gap(6.0)
        .child(previous.build(b))
        .child(el().pb(1.0).child(Label::new(position).build(b)))
        .child(next.build(b));
    let slide = col()
        .w_full()
        .gap(2.0)
        .child(HeaderLabel::new(title.clone()).build(b))
        .child(Label::new(about.clone()).build(b));
    let tour = col().w_full().gap(6.0).pt(12.0);
    Some(tour.child(slide).child(pager))
}
