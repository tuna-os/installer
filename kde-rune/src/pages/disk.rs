use bootc_shared::rules::InstallMode;
use rune_plasma::rune::El;
use rune_plasma::{
    Button, ComboBox, FormCard, InlineMessage, MessageKind, Style, button_row, combo_row,
    radio_group, search_field, text_row,
};

use super::{B, FAR, NEAR, alone, bold, bold_title, card_width, faint, middle, stacked};
use crate::i18n::{key, tr, trf};
use crate::installer::Installer;

pub fn build(app: &Installer, b: &mut B<'_>) -> El {
    let width = card_width(b);
    let name = &app.system.brand.name;
    let intro = trf("Choose the disk where %1 will be installed.", &[name]);
    let mut parts = vec![(middle(b, intro), 2.0 * NEAR)];
    if !app.disk_has_data() || app.must_erase() {
        let text = tr("Everything on the selected disk will be erased.");
        let warning = InlineMessage::new(MessageKind::Warning, text).header();
        parts.push((warning.build(b), FAR));
    }
    if !app.system.catalog.leaves.is_empty() && !app.is_live() {
        parts.push((middle(b, tr("Choose what to install.")), 2.0 * NEAR));
        let search = search_field("image-search", tr("Search images"), app.leaf_search.clone())
            .on_change(|app: &mut Installer, words, _| app.leaf_search = words);
        parts.push((search.build(b), NEAR));
        parts.push((FormCard::new(width).row(images(app, b)).build(b), FAR));
    }
    let problem = app.filesystem_problem();
    if !app.system.daemon && (app.filesystems.len() > 1 || problem.is_some()) {
        let choices = app.filesystems.iter().map(|f| (f.clone(), f.clone()));
        let choices: Vec<_> = choices.collect();
        let title = tr("Filesystem");
        let current = app.recipe.filesystem.clone();
        let combo = ComboBox::new("filesystem", title.clone(), choices, current).on_choose(
            |app: &mut Installer, id, _| {
                app.recipe.choose_filesystem(&id);
                app.check_fields();
            },
        );
        let mut card = FormCard::new(width).row(combo_row(b, &title, combo, width));
        if let Some(problem) = problem {
            let color = Style::of(&b.look).negative;
            card = card.no_lines().row(text_row(b, &problem, "").color(color));
        }
        parts.push((card.build(b), FAR));
    }
    parts.push((disks(app, b), FAR));
    if !app.system.machine.too_small.is_empty() {
        let title = tr("Disks that are too small");
        parts.push((bold(b, title), NEAR));
        let least = trf("The install needs at least %1.", &[&app.minimal_size()]);
        let rows = app.system.machine.too_small.iter();
        let rows = rows.map(|disk| text_row(b, disk, &least).opacity(0.5));
        let card = rows.fold(FormCard::new(width).no_lines(), FormCard::row);
        parts.push((card.build(b), NEAR));
    }
    stacked(b, parts)
}

fn images(app: &Installer, b: &B<'_>) -> El {
    let leaves = &app.system.catalog.leaves;
    let words = app.leaf_search.trim();
    let shown = leaves
        .iter()
        .filter(|l| words.is_empty() || l.matches(words));
    let choices: Vec<_> = shown
        .map(|leaf| {
            let about = match leaf.description.is_empty() {
                true => leaf.imgref.clone(),
                false => format!("{}\n{}", leaf.description, leaf.imgref),
            };
            (leaf.imgref.clone(), leaf.breadcrumb.clone(), about)
        })
        .collect();
    let current = app.leaf.map(|i| leaves[i].imgref.clone());
    radio_group(
        b,
        "image",
        &tr("Choose what to install."),
        &choices,
        &current.unwrap_or_default(),
        |app: &mut Installer, id, _| {
            let leaves = &app.system.catalog.leaves;
            if let Some(i) = leaves.iter().position(|l| l.imgref == id) {
                app.choose_leaf(i);
            }
        },
    )
}

fn disks(app: &Installer, b: &B<'_>) -> El {
    let machine = &app.system.machine;
    let card = FormCard::new(card_width(b));
    if !machine.facts.disks.is_empty() {
        let choices = machine.facts.disks.iter().map(|d| {
            let about = [&d.path, &d.size_label, &d.transport_label];
            let about: Vec<_> = about
                .into_iter()
                .filter(|p| !p.is_empty())
                .cloned()
                .collect();
            (d.path.clone(), d.title.clone(), about.join(" • "))
        });
        let choices: Vec<_> = choices.collect();
        let title = app.step.name();
        let group = radio_group(
            b,
            "disk",
            &title,
            &choices,
            &app.recipe.disk,
            |app: &mut Installer, id, _| app.recipe.disk = id,
        );
        return card.row(group).build(b);
    }
    let least = match app.minimal_size() {
        none if none.is_empty() => tr("Connect a disk of at least 50 GiB to install to."),
        size => trf("Connect a disk of at least %1 to install to.", &[&size]),
    };
    let (title, about) = match machine.error.is_empty() {
        true => (tr("No disks found"), least),
        false => (tr("Could not detect disks"), machine.error.clone()),
    };
    let again = tr("Look for Disks Again");
    card.row(text_row(b, &title, &about))
        .row(button_row(
            b,
            "disks-again",
            "view-refresh-symbolic",
            (&again, ""),
            |app: &mut Installer, _| app.read_machine(),
        ))
        .row(button_row(
            b,
            "power-off",
            "system-shutdown-symbolic",
            (&tr("Power off"), ""),
            |app: &mut Installer, _| app.power_off(),
        ))
        .build(b)
}

pub fn existing_data(app: &Installer, b: &mut B<'_>) -> El {
    let disk = app.recipe.disk.as_str();
    let what = match app.disk_systems() {
        none if none.is_empty() => trf("%1 already holds data.", &[disk]),
        systems => trf("%1 is already on %2.", &[&systems, disk]),
    };
    let mut parts = vec![
        (bold_title(b, tr("Existing data found")), FAR),
        (middle(b, what), NEAR),
    ];
    let free = app.free_space();
    if !free.is_empty() {
        parts.push((faint(b, trf("%1 free.", &[&free]), 0.75), FAR));
    }
    let erase = |b: &B<'_>, label: String, enabled: bool| {
        let button = Button::new("erase", key(&label, 'e'))
            .icon("edit-delete-symbolic")
            .enabled(enabled)
            .on_press(|app: &mut Installer, ev| {
                app.install_mode = InstallMode::Erase;
                app.next(ev);
            });
        alone(button.build(b))
    };
    if app.must_erase() {
        let text = tr(
            "This disk cannot keep its data: the free space is too small, or its partition table cannot stay. Installing erases the whole disk.",
        );
        let warning = InlineMessage::new(MessageKind::Warning, text);
        parts.push((warning.build(b), FAR));
        let label = match app.countdown {
            0 => tr("Erase and Install"),
            left => trf("Erase and Install (%1)", &[&left.to_string()]),
        };
        parts.push((erase(b, label, app.countdown == 0), NEAR));
        return stacked(b, parts);
    }
    let keep = Button::new("free-space", key(&tr("Install to Free Space"), 'i'))
        .icon("arrow-right-symbolic")
        .on_press(|app: &mut Installer, ev| {
            app.install_mode = InstallMode::FreeSpace;
            app.next(ev);
        });
    parts.push((alone(keep.build(b)), 2.0 * NEAR));
    parts.push((erase(b, tr("Erase and Install"), true), NEAR));
    stacked(b, parts)
}
