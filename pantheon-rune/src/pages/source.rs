//! Which image to install.

use bootc_shared::branding;
use bootc_shared::image_catalog::ImageLeaf;
use rune_pantheon::rune::{El, ScrollSpec, col, row};
use rune_pantheon::{Build, Entry, Event, Label, RadioButton};

use super::warning;
use crate::app::Installer;
use crate::i18n::tr;
use crate::system::System;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    /// The system that runs from the medium.
    Live,
    /// An image, by its place in the catalog.
    Leaf(usize),
}

pub struct State {
    pub picked: Option<Pick>,
    query: String,
}

impl State {
    pub fn new(system: &System) -> Self {
        let default = system.catalog.default_index(&branding::get().default_image);
        let picked = match system.facts.is_live {
            true => Some(Pick::Live),
            false => default.map(Pick::Leaf),
        };
        Self {
            picked,
            query: String::new(),
        }
    }
}

pub fn pick(app: &mut Installer, pick: Pick, _: &mut Event<'_>) {
    if app.source.picked != Some(pick) {
        app.source.picked = Some(pick);
        // The choice of a filesystem was made for the other image, and so was the source.
        app.setup.filesystem = None;
        app.confirm.reuse = false;
    }
}

/// The images as the list has them: those on the medium first, then by name.
fn sorted(system: &System) -> Vec<(usize, &ImageLeaf, bool)> {
    let here = |leaf: &ImageLeaf| system.facts.offline_images.contains(&leaf.imgref);
    let leaves = system.catalog.leaves.iter().enumerate();
    let mut leaves: Vec<_> = leaves.map(|(i, leaf)| (i, leaf, here(leaf))).collect();
    leaves.sort_by_key(|(_, leaf, here)| (!here, leaf.breadcrumb.to_lowercase()));
    leaves
}

pub fn view(app: &Installer, content: El, b: &mut Build<'_, Installer>) -> El {
    let mut rows = Vec::new();
    if app.system.facts.is_live {
        let name = branding::text("welcome_install");
        let name = format!("{name} {}", tr("(this system)"));
        let about = branding::text("welcome_install_subtitle");
        rows.push(("source-live".to_owned(), Pick::Live, name, about, true));
    }
    for (i, leaf, here) in sorted(&app.system) {
        let (name, image) = (leaf.breadcrumb.clone(), leaf.imgref.clone());
        rows.push((format!("source-{i}"), Pick::Leaf(i), name, image, here));
    }
    if rows.is_empty() {
        return content.child(warning(
            tr(
                "No image catalog found and this is not a live system. Check that images.json \
                 is installed.",
            ),
            b,
        ));
    }
    let hint = tr("Search images");
    let search = Entry::new("source-search", hint.clone(), &app.source.query)
        .placeholder(hint)
        .search()
        .on_change(|app: &mut Installer, text, _| app.source.query = text)
        .on_submit(|app: &mut Installer, ev| app.next(ev));
    let query = app.source.query.trim().to_lowercase();
    let mut list = RadioButton::<Installer>::group("source", super::Page::Source.title());
    for (key, choice, name, about, here) in rows {
        if !format!("{name} {about}").to_lowercase().contains(&query) {
            continue;
        }
        let about = match here {
            true => format!("{about}   {}", tr("[available offline]")),
            false => about,
        };
        let radio = RadioButton::new(key, name, app.source.picked == Some(choice))
            .on_select(move |app: &mut Installer, ev| pick(app, choice, ev));
        let about = Label::new(about.trim()).dim().small().mono().build(b);
        list = list.child(
            col()
                .w_full()
                .py(4.0)
                .child(radio.build(b))
                .child(row().w_full().pl(28.0).child(about)),
        );
    }
    let list = col()
        .key("source-list")
        .w_full()
        .grow(1.0)
        .shrink()
        .flex_basis(0.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(list.w_full());
    let content = content.child(search.build(b)).child(list);
    match app.source.picked {
        Some(_) => content,
        None => {
            let choose = tr("Choose an image to continue.");
            content.child(Label::new(choose).dim().build(b))
        }
    }
}
