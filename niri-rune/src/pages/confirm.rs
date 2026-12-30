//! Everything the install does, before it does it.

use std::time::Duration;

use bootc_shared::branding;
use rune_dux::rune::{Align, El, col, text};
use rune_dux::*;

use super::setup::{disk_warning, encryption_text, filesystem_name, form, offline_notice};
use super::{Ui, alert, back, ends, line, muted, small, tall, title};
use crate::app::Installer;
use crate::choices::Pick;
use crate::i18n::{tr, trf};
use crate::summary::Row;

/// The disk with its name and size.
fn disk_name(app: &Installer) -> String {
    let Some(disk) = &app.choices.disk else {
        return "—".into();
    };
    let info = &disk.info;
    let mut place = info.path.clone();
    if !info.size_label.is_empty() {
        place = format!("{place}, {}", info.size_label);
    }
    match info.title.is_empty() || info.title == info.path {
        true => place,
        false => format!("{} ({place})", info.title),
    }
}

fn image_name(app: &Installer) -> String {
    let image = app.image();
    match app.choices.pick {
        _ if app.choices.reuse => {
            let own = app.reuse_source().unwrap_or_default();
            let own = own["ref"].as_str().unwrap_or_default();
            app.brand
                .text_with("source_reuse_install_from", &[("value", own)])
        }
        Pick::Live => {
            let live = app.probe.facts.live_image.clone();
            let live = if live.is_empty() {
                tr("this system")
            } else {
                live
            };
            trf("%1  (this system, no download)", &[&live])
        }
        Pick::Leaf(at) => format!("{}  ({image})", app.leaves()[at].label),
        _ => image,
    }
}

fn filesystem(app: &Installer) -> String {
    let own = &app.choices.filesystem;
    match app.daemon() {
        true => app.probe.medium.clone(),
        false if own == "btrfs" && app.choices.subvolumes => trf("%1  (subvolumes)", &[own]),
        false => filesystem_name(app, own),
    }
}

fn summary(app: &Installer, b: Ui<'_, '_>) -> El {
    let t = Theme::new(b.look);
    let code = |words: String| line(words, t.text).font(t.mono(t.body()));
    let small_code = |words: String| {
        let font = t.mono(t.small());
        line(words, t.text).font(font).wrap_anywhere()
    };
    let mut rows = vec![
        (tr("Target disk"), code(disk_name(app))),
        (tr("Image"), small_code(image_name(app))),
    ];
    let (image, update) = (app.image(), app.update_image());
    let other = app.choices.reuse || (update != image && !image.is_empty());
    if !update.is_empty() && other {
        rows.push((tr("Updates from"), small_code(update)));
    }
    let filesystem = filesystem(app);
    if !filesystem.is_empty() {
        rows.push((tr("Filesystem"), code(filesystem)));
    }
    let encryption = encryption_text(app, &app.choices.encryption, "label");
    rows.push((tr("Encryption"), code(encryption)));
    if app.needs_account() {
        rows.push((tr("Username"), code(app.choices.username.clone())));
    }
    // What the install sends: the daemon has it since the page of the session.
    let region = &app.region;
    let sent = match app.daemon() {
        true => &region.target,
        false => &region.install,
    };
    for (name, setting, value) in [
        (tr("Language"), &region.language, &sent.locale),
        (tr("Keyboard"), &region.keyboard, &sent.keyboard),
        (tr("Timezone"), &region.timezone, &sent.timezone),
    ] {
        if !value.is_empty() {
            rows.push((name, code(setting.name_of(value))));
        }
    }
    let problem = app.region_problem();
    if !problem.is_empty() {
        let problem = line(problem, t.error).font(t.body());
        rows.push((tr("Region"), problem.role("alert")));
    }
    let problem = app.problem(&["hostname"]);
    let hostname = TextField::new("hostname", tr("Hostname"), &app.choices.hostname)
        .mono()
        .error(!problem.is_empty(), "hostname-problem")
        .on_change(|app: &mut Installer, typed, ev| {
            app.choices.hostname = typed;
            app.choices.hostname_typed = true;
            app.check_fields(ev);
            app.make_plan(Duration::from_millis(400), ev);
        });
    let hostname = col().w_full().max_w(260.0).child(hostname.build(b));
    let hostname = col()
        .w_full()
        .gap(SPACE_XXS)
        .child(hostname)
        .children(alert(b, "hostname-problem", &problem, t.error));
    rows.push((tr("Hostname"), hostname));
    let form = form(b, 0.0, rows);
    card(b, &tr("Summary"), [form])
}

/// Titles, each with a small line under it.
fn facts(b: Ui<'_, '_>, name: &str, rows: Vec<Row>) -> El {
    let t = Theme::new(b.look);
    let rows = rows.into_iter().map(|(title, detail)| {
        let row = line(title, t.text).font(t.body()).wrap_anywhere();
        let row = col().w_full().child(row);
        match detail.is_empty() {
            true => row,
            false => row.child(small(b, detail, t.text_variant).wrap_anywhere()),
        }
    });
    let rows = col()
        .w_full()
        .gap(SPACE_XS)
        .children(rows.collect::<Vec<_>>());
    card(b, name, [rows])
}

/// Whether to download the image, or to copy the system this computer runs.
fn install_source(app: &Installer, b: Ui<'_, '_>) -> Option<El> {
    let own = app.reuse_source()?;
    let own = own["ref"].as_str().unwrap_or_default();
    let t = Theme::new(b.look);
    let text = |key: &str| branding::get().text_with(key, &[("value", own)]);
    let reuse = app.choices.reuse;
    let item = |key: &str, at, copies: bool, words: &str| {
        ListItem::new(key, text(words))
            .detail(text(&format!("{words}_detail")))
            .place(Place::of(at, 2))
            .selected(reuse == copies)
            .on_press(move |app: &mut Installer, ev| {
                app.choices.reuse = copies;
                app.check_fields(ev);
                app.check_install(ev);
            })
            .build(b)
    };
    let items = [
        item("source-download", 0, false, "source_reuse_download"),
        item("source-local", 1, true, "source_reuse_local"),
    ];
    let name = text("source_reuse_title");
    let content = col()
        .w_full()
        .gap(SPACE_XXS)
        .child(group(name.clone(), items))
        .children(alert(b, "reuse-problem", &app.reuse_problem(), t.error));
    Some(card(b, &name, [content]))
}

pub fn confirm(app: &Installer, b: Ui<'_, '_>) -> El {
    let t = Theme::new(b.look);
    let warning = line(format!("⚠  {}", disk_warning(app)), t.warning).font(t.body());
    let mut body = col()
        .w_full()
        .gap(SPACE_M)
        .child(notice(t.warning, warning))
        .child(summary(app, b));
    let plan = app.plan_rows();
    if !plan.is_empty() {
        body = body.child(facts(b, &app.brand.text("confirm_plan_title"), plan));
    }
    body = body.children(install_source(app, b));
    if app.shows_source() {
        body = body.child(facts(b, &tr("Selected image"), app.source_rows()));
    }
    let own = app.brand.text("confirm_body");
    if !own.is_empty() {
        body = body.child(muted(b, own).align(Align::Center));
    }
    body = body.children(offline_notice(app, b));

    let install = Button::new("next", app.brand.text("confirm_button"))
        .kind(ButtonKind::Destructive)
        .enabled(app.can_install())
        .on_press(|app: &mut Installer, ev| app.advance(ev))
        .build(b);
    let mut page = tall().child(title(b, app.brand.text("confirm_title")));
    let subtitle = app.brand.text("confirm_subtitle");
    if !subtitle.is_empty() {
        let font = t.body().italic();
        page = page.child(text(subtitle).font(font).color(t.text_variant).wrap());
    }
    page.child(scroll("confirm", body))
        .child(ends(back(b), install))
}
