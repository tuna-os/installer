use rune_plasma::rune::El;
use rune_plasma::rune::tok::TextStyle;
use rune_plasma::{FormCard, InlineMessage, MessageKind, Style, radio_group, text_row};

use super::user::encryption_label;
use super::{B, FAR, NEAR, bold, card_width, faint, middle, stacked, start};
use crate::i18n::{tr, trf};
use crate::installer::Installer;

/// What will be installed, as titles with their value.
pub fn choices(app: &Installer) -> Vec<(String, String)> {
    let recipe = &app.recipe;
    let mut rows = vec![(tr("Target disk"), app.disk_label())];
    if !app.system.daemon {
        let value = match recipe.btrfs_subvolumes {
            true => trf("%1 (with subvolumes)", &[&recipe.filesystem]),
            false => recipe.filesystem.clone(),
        };
        rows.push((tr("Filesystem"), value));
    }
    rows.push((
        tr("Encryption"),
        encryption_label(app, &recipe.encryption.enc_type),
    ));
    rows.push((tr("Hostname"), recipe.hostname.clone()));
    if app.needs_account() {
        let account = &app.account;
        let value = match account.fullname.is_empty() {
            true => account.username.clone(),
            false => trf("%1 (%2)", &[&account.username, &account.fullname]),
        };
        rows.push((tr("Username"), value));
    }
    if app.system.first_boot {
        let value = tr("The installed system asks for it when it starts for the first time.");
        rows.push((tr("User account"), value));
    }
    if app.disk_has_data() {
        let value = match app.keeps_data() {
            true => tr("Kept: the install uses the free space"),
            false => tr("Erased: the install uses the whole disk"),
        };
        rows.push((tr("Existing data"), value));
    }
    let image = &recipe.image;
    let value = match (app.reuse_on(), image.is_empty(), app.image_label()) {
        (true, ..) => {
            let from = app.reuse_ref();
            app.text_with("source_reuse_install_from", &[("value", &from)])
        }
        (_, true, _) => tr("the running live system"),
        (_, _, label) if label.is_empty() => image.clone(),
        (_, _, label) => format!("{label}\n{image}"),
    };
    rows.push((tr("Image"), value));
    let updates = &recipe.target_imgref;
    if !updates.is_empty() && (app.reuse_on() || updates != image) {
        rows.push((tr("Updates come from"), updates.clone()));
    }
    let kept = || tr("The image's setting");
    let language = match (app.language.chosen(), recipe.locale.is_empty()) {
        (Some(name), false) => trf("%1 (%2)", &[&name, &recipe.locale]),
        _ => kept(),
    };
    rows.push((tr("Language"), language));
    let keyboard = app.keyboard.chosen();
    rows.push((tr("Keyboard"), keyboard.unwrap_or_else(kept)));
    let timezone = app.timezone.chosen();
    rows.push((tr("Time zone"), timezone.unwrap_or_else(kept)));
    rows
}

fn header(b: &B<'_>, title: String) -> El {
    bold(b, title).w_full().pt(12.0).px(12.0)
}

fn card(b: &B<'_>, rows: &[(String, String)], lines: bool) -> El {
    let card = FormCard::new(card_width(b));
    let card = if lines { card } else { card.no_lines() };
    let rows = rows.iter().map(|(title, value)| text_row(b, title, value));
    rows.fold(card, FormCard::row).build(b)
}

pub fn build(app: &Installer, b: &mut B<'_>) -> El {
    let disk = app.recipe.disk.as_str();
    let banner = match app.keeps_data() {
        true => InlineMessage::new(
            MessageKind::Information,
            trf(
                "The installation uses the free space of %1. The data on the disk stays.",
                &[disk],
            ),
        ),
        false => {
            let removable = app.disk().is_some_and(|d| d.removable);
            let key = if removable {
                "confirm_warning_removable"
            } else {
                "confirm_warning"
            };
            let text = app.text_with(key, &[("disk", disk)]);
            InlineMessage::new(MessageKind::Warning, text)
        }
    };
    let mut parts = vec![(banner.header().build(b), FAR)];
    if let Some(gate) = start::network_gate(app, b) {
        parts.push((gate, NEAR));
    }
    let error = |b: &B<'_>, text: Option<String>| {
        let message = text.map(|t| InlineMessage::new(MessageKind::Error, t).build(b));
        message.map(|m| (m, NEAR))
    };
    parts.extend(error(b, app.problem("hostname")));
    let subtitle = app.text("confirm_subtitle");
    if !subtitle.is_empty() {
        let slanted = TextStyle {
            italic: true,
            ..Style::of(&b.look).body()
        };
        parts.push((middle(b, subtitle).font(slanted), NEAR));
    }
    parts.push((card(b, &choices(app), true), NEAR));
    let plan = app.plan_rows();
    if !plan.is_empty() {
        parts.push((header(b, app.text("confirm_plan_title")), NEAR));
        parts.push((card(b, &plan, false), NEAR));
    }
    if app.checks.reuse.is_some() {
        let title = app.text("source_reuse_title");
        let from = app.reuse_ref();
        let choices = [
            (
                "download".to_owned(),
                app.text("source_reuse_download"),
                app.text_with("source_reuse_download_detail", &[("value", &from)]),
            ),
            (
                "local".to_owned(),
                app.text("source_reuse_local"),
                app.text("source_reuse_local_detail"),
            ),
        ];
        let current = if app.reuse_on() { "local" } else { "download" };
        let group = radio_group(
            b,
            "reuse",
            &title,
            &choices,
            current,
            |app: &mut Installer, id, _| app.use_reuse(id == "local"),
        );
        parts.push((header(b, title), NEAR));
        parts.push((FormCard::new(card_width(b)).row(group).build(b), NEAR));
    }
    parts.extend(error(b, app.reuse_problem()));
    parts.extend(error(b, app.catalog_problem()));
    if app.checks.source_shown {
        parts.push((header(b, tr("Selected image")), NEAR));
        parts.push((card(b, &app.source_rows(), false), NEAR));
    }
    let body = app.text("confirm_body");
    if !body.is_empty() {
        parts.push((faint(b, body, 0.75).pt(8.0), NEAR));
    }
    stacked(b, parts)
}
