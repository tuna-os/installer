//! What to install: the live image or one of the catalog's.

use rune_xfce::rune::{El, col};
use rune_xfce::{Build, Entry, Radio, RadioGroup, Style, dim, scrolled, small, warning};

use super::page;
use crate::app::Installer;
use crate::i18n::tr;
use crate::system::System;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Image {
    /// The one that runs.
    Live,
    /// A place in the catalog.
    Listed(usize),
}

impl Image {
    /// The live image, else the default of the product or of the catalog. Without either the
    /// user has to pick: the first in the list is nobody's choice.
    pub fn at_start(system: &System) -> Option<Self> {
        if system.facts.is_live {
            return Some(Self::Live);
        }
        let default = &system.brand.default_image;
        system.catalog.default_index(default).map(Self::Listed)
    }

    fn id(self) -> String {
        match self {
            Self::Live => "live".into(),
            Self::Listed(at) => at.to_string(),
        }
    }

    fn of_id(id: &str) -> Self {
        id.parse().map_or(Self::Live, Self::Listed)
    }
}

/// An image to pick, its name, what is said below it, and whether it needs no download.
type Row = (Image, String, String, bool);

/// The images in the order they are shown: the live one, those that need no download, the rest.
fn rows(system: &System) -> Vec<Row> {
    let leaves = system.catalog.leaves.iter().enumerate();
    let mut rows: Vec<Row> = leaves
        .map(|(at, leaf)| {
            let offline = system.is_offline(&leaf.imgref);
            let name = leaf.breadcrumb.clone();
            (Image::Listed(at), name, leaf.imgref.clone(), offline)
        })
        .collect();
    rows.sort_by_key(|(_, name, _, offline)| (!offline, name.to_lowercase()));
    if system.facts.is_live {
        let text = |key| system.brand.text(key);
        let name = format!("{} {}", text("welcome_install"), tr("(this system)"));
        let below = text("welcome_install_subtitle");
        rows.insert(0, (Image::Live, name, below, true));
    }
    rows
}

pub fn view(app: &Installer, b: &mut Build<'_, Installer>) -> El {
    let title = tr("What do you want to install?");
    let rows = rows(&app.system);
    let all = page(b, title.clone()).min_h(0.0);
    if rows.is_empty() {
        let words = tr(
            "No image catalog found and this is not a live system. Check that \
                        images.json is installed.",
        );
        return all.child(col().grow(1.0)).child(warning(b, words));
    }
    let search = Entry::new("image-search", tr("Search images"), &app.query)
        .search()
        .placeholder(tr("Search images"))
        .on_change(|app: &mut Installer, text, _| app.query = text)
        .on_enter(Installer::next)
        .build(b);
    let query = app.query.trim().to_lowercase();
    let mono = Style::of(b).small_mono();
    let mut choices = Vec::new();
    for (image, name, below, offline) in rows {
        if !format!("{name} {below}").to_lowercase().contains(&query) {
            continue;
        }
        let below = match offline {
            true => format!("{below}   {}", tr("[available offline]")),
            false => below,
        };
        let below = small(b, below.trim()).font(mono).ml(26.0);
        choices.push(Radio::new(image.id(), name).below(below));
    }
    let list = RadioGroup::new("image", title, choices)
        .current(app.image.map(Image::id))
        .gaps(8.0, 0.0)
        .on_select(|app: &mut Installer, id, _| app.image = Some(Image::of_id(&id)))
        .build(b);
    let list = scrolled(b, "images", false, col().w_full().py(4.0).child(list));
    let all = all.child(search).child(list);
    match app.image {
        Some(_) => all,
        None => all.child(dim(b, tr("Choose an image to continue."))),
    }
}
