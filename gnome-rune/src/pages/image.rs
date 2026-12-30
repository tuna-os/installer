//! Which image to install: the catalog as a tree, or any other reference.

use adw::Event;
use bootc_shared::image_catalog::ImageLeaf;

use super::welcome::icon_name;
use crate::app::Installer;
use crate::files;
use crate::i18n::tr;
use crate::recipe::Image;
use crate::system::System;

#[derive(Default)]
pub struct State {
    /// The names of the groups on the way to each row of a group.
    groups: Vec<Vec<String>>,
    /// The image that is picked at first; its groups are open.
    default: Option<usize>,
}

/// The images to choose from: the catalog's, then the ones of the medium's recipe.
fn leaves(system: &System) -> impl Iterator<Item = &ImageLeaf> {
    system.catalog.leaves.iter().chain(&system.recipe_leaves)
}

fn row(i: usize) -> String {
    format!("image-{i}")
}

fn group_row(i: usize) -> String {
    format!("image-group-{i}")
}

fn button(i: usize) -> String {
    format!("image-{i}/select_button")
}

pub fn build(app: &mut Installer) {
    app.ui
        .connect("image/search_entry", "search-changed", "image.search");
    app.ui
        .connect("image/row_custom", "notify::expanded", "image.custom");
    app.ui
        .connect("image/image_url_entry", "changed", "image.typed");
    let all: Vec<ImageLeaf> = leaves(&app.system).cloned().collect();
    let own = app.system.catalog.leaves.len();
    for (i, leaf) in all.iter().enumerate() {
        let mut parent = "image/list_images".to_owned();
        let mut path = Vec::new();
        for around in &leaf.groups {
            path.push(around.name.clone());
            parent = group(app, &parent, &path, &around.subtitle, &around.icon);
        }
        if i >= own {
            path.insert(0, String::new());
            parent = group(app, "image/list_images", &path[..1], "", "");
        }
        let row = row(i);
        app.ui.append(&parent, "ImageRow", &row);
        let name = if leaf.name.is_empty() {
            &leaf.imgref
        } else {
            &leaf.name
        };
        app.ui.set(&row, "title", name.as_str());
        app.ui.set(&row, "subtitle", leaf.imgref.as_str());
        app.ui.set(&row, "tooltip-text", leaf.description.as_str());
        files::set_icon(&mut app.ui, &format!("{row}/icon"), &icon_name(&leaf.icon));
        if i > 0 {
            app.ui.set_object(&button(i), "group", &button(0));
        }
        app.ui
            .connect(&button(i), "toggled", &format!("image.pick:{i}"));
    }
    let branding = app.system.brand.default_image.clone();
    app.image.default = app.system.catalog.default_index(&branding);
    if let Some(i) = app.image.default {
        app.ui.set(&button(i), "active", true);
        pick(app, i);
    }
    search(app);
}

/// The row of a group, made when it is not there yet.
fn group(app: &mut Installer, parent: &str, path: &[String], subtitle: &str, icon: &str) -> String {
    let known = app.image.groups.iter().position(|g| g == path);
    if let Some(i) = known {
        return group_row(i);
    }
    let id = group_row(app.image.groups.len());
    app.image.groups.push(path.to_vec());
    app.ui.append(parent, "ImageGroup", &id);
    let name = path.last().map_or("", String::as_str);
    app.ui.set(&id, "title", name);
    app.ui.set(&id, "subtitle", subtitle);
    files::set_icon(&mut app.ui, &format!("{id}/icon"), &icon_name(icon));
    id
}

pub fn relabel(app: &mut Installer) {
    // The one group without a name of its own is the medium's.
    let own = [String::new()];
    if let Some(i) = app.image.groups.iter().position(|g| g[..] == own) {
        app.ui.set(&group_row(i), "title", tr("Recipe Images"));
    }
}

/// `registry/name:tag`.
fn is_reference(text: &str) -> bool {
    let Some((place, tag)) = text.rsplit_once(':') else {
        return false;
    };
    let named = place
        .split_once('/')
        .is_some_and(|(host, name)| !host.is_empty() && !name.is_empty());
    named && !tag.is_empty() && !text.contains(char::is_whitespace)
}

pub fn complete(app: &Installer) -> bool {
    app.choices.image != Image::Medium
}

fn pick(app: &mut Installer, i: usize) {
    let leaf = leaves(&app.system).nth(i).cloned();
    if let Some(leaf) = leaf {
        app.choices.image = Image::Listed(Box::new(leaf));
        app.ui.set("image/row_custom", "expanded", false);
    }
}

fn typed(app: &mut Installer) {
    let text = app.ui.string("image/image_url_entry", "text");
    let text = text.trim();
    let good = is_reference(text);
    files::set_error(
        &mut app.ui,
        "image/image_url_entry",
        !good && !text.is_empty(),
    );
    app.choices.image = match good {
        true => Image::Custom(text.into()),
        false => Image::Medium,
    };
}

pub fn signal(app: &mut Installer, what: &str, which: &str, _: &mut Event<'_>) {
    let index = which.parse().unwrap_or(0);
    match what {
        "pick" if app.ui.bool(&button(index), "active") => pick(app, index),
        "custom" if app.ui.bool("image/row_custom", "expanded") => {
            for i in 0..leaves(&app.system).count() {
                app.ui.set(&button(i), "active", false);
            }
            typed(app);
        }
        // Closing it again leaves no image, until one of the list is picked.
        "custom" if matches!(app.choices.image, Image::Custom(_)) => {
            app.choices.image = Image::Medium;
        }
        "typed" if app.ui.bool("image/row_custom", "expanded") => typed(app),
        "search" => search(app),
        _ => {}
    }
}

/// What the search looks through for an image: its groups, its names and its reference.
fn haystack(leaf: &ImageLeaf) -> String {
    let groups = leaf
        .groups
        .iter()
        .flat_map(|g| [&*g.name, &*g.search_extra]);
    let own = [
        &*leaf.name,
        &*leaf.description,
        &*leaf.imgref,
        &*leaf.search_extra,
    ];
    let words: Vec<&str> = groups.chain(own).collect();
    words.join(" ").to_lowercase()
}

/// Shows the images that match, in open groups; without a search only the groups of the
/// default image are open.
fn search(app: &mut Installer) {
    let query = app.ui.string("image/search_entry", "text").to_lowercase();
    let query = query.trim();
    let own = app.system.catalog.leaves.len();
    let mut open = vec![false; app.image.groups.len()];
    let mut shown = vec![false; app.image.groups.len()];
    let mut rows = Vec::new();
    for (i, leaf) in leaves(&app.system).enumerate() {
        let found = haystack(leaf).contains(query);
        rows.push(found);
        let mut path: Vec<String> = leaf.groups.iter().map(|g| g.name.clone()).collect();
        if i >= own {
            path = vec![String::new()];
        }
        for (at, group) in app.image.groups.iter().enumerate() {
            if path.starts_with(group) {
                shown[at] |= found;
                open[at] |= match query {
                    "" => app.image.default == Some(i),
                    _ => found,
                };
            }
        }
    }
    for (i, found) in rows.into_iter().enumerate() {
        app.ui.set(&row(i), "visible", found);
    }
    for (i, (shown, open)) in shown.into_iter().zip(open).enumerate() {
        app.ui.set(&group_row(i), "visible", shown);
        app.ui.set(&group_row(i), "expanded", open);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reference_has_a_registry_a_name_and_a_tag() {
        assert!(is_reference("ghcr.io/example/os:latest"));
        assert!(is_reference("localhost:5000/os:1"));
        for wrong in [
            "",
            "os",
            "os:1",
            "ghcr.io/example/os",
            "ghcr.io/os:",
            "/os:1",
            "a b/os:1",
        ] {
            assert!(!is_reference(wrong), "{wrong}");
        }
    }
}
