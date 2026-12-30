//! The last pages before the install: the tour and the summary.

use bootc_shared::{names, plan, source_check, tour as slides};
use rune_libcosmic::prelude::*;

use super::*;

pub fn tour(app: &Installer, b: &Bld<'_>) -> El {
    let s = Style::of(b.look);
    let all = app.slides();
    let mut parts = Vec::new();
    if let Some(slide) = all.get(slides::clamp_index(app.tour_index, all.len())) {
        let picture = &slide.image;
        if slides::is_local_asset(picture) && std::path::Path::new(picture).is_file() {
            parts.push(desktop_icon::picture(picture, 256.0, s.fg));
        }
        if !slide.title.is_empty() {
            parts.push(s.text(&slide.title, s.title2()).role("heading"));
        }
        if !slide.description.is_empty() {
            parts.push(body_text(b, &slide.description));
        }
        let at = format!("{} / {}", app.tour_index + 1, all.len());
        parts.push(s.text(at, s.caption()));
    }
    let back = Button::standard("back", tr(copy::TOUR_BACK))
        .on_press(|app: &mut Installer, _| app.tour_back());
    let next = Button::suggested("continue", tr(copy::CONTINUE))
        .on_press(|app: &mut Installer, _| app.tour_next());
    let foot = foot(vec![back.build(b)], vec![next.build(b)]);
    let hero = hero(parts).h_full().justify_center();
    page_frame(b, tr(copy::TOUR_TITLE), String::new(), hero, foot)
}

/// What is installed: an image, the system of the live medium, or this computer's own.
fn image_text(app: &Installer) -> String {
    if let Some(source) = app.reuse_source.as_ref().filter(|_| app.reuse_picked) {
        let reference = source["ref"].as_str().unwrap_or_default();
        let values = [("value", reference)];
        return branding::get().text_with("source_reuse_install_from", &values);
    }
    match app
        .live_image
        .as_deref()
        .filter(|_| app.recipe.image.is_empty())
    {
        Some("") => tr_with(
            copy::CONFIRM_LIVE,
            &[("image", &tr(copy::CONFIRM_THIS_SYSTEM))],
        ),
        Some(live) => tr_with(copy::CONFIRM_LIVE, &[("image", live)]),
        None => app.recipe.image.clone(),
    }
}

/// The image that updates come from, when it is not the one installed.
fn updates_text(app: &Installer) -> Option<String> {
    let installed = match app.recipe.image.as_str() {
        "" => app.live_image.as_deref().unwrap_or_default(),
        image => image,
    };
    let target = Some(&app.recipe.target_imgref).filter(|t| !t.is_empty());
    let target = target.filter(|t| app.reuse_selected() || *t != installed);
    target.cloned()
}

fn user_text(app: &Installer) -> String {
    match (app.needs_account(), app.firstboot_account()) {
        (true, _) => app.account.username.clone(),
        (_, true) => tr(copy::CONFIRM_FIRSTBOOT_ACCOUNT),
        _ => tr(copy::CONFIRM_NO_ACCOUNT),
    }
}

/// Each choice, and what it is.
pub fn summary(app: &Installer) -> Vec<(&'static str, String)> {
    let recipe = &app.recipe;
    let mut rows = vec![(
        copy::CONFIRM_TARGET_DISK,
        app.disk_path().unwrap_or("?".into()),
    )];
    rows.push(match (app.daemon, app.keeps_data()) {
        (true, true) => (copy::CONFIRM_EXISTING_DATA, tr(copy::CONFIRM_DATA_KEPT)),
        (true, false) => (copy::CONFIRM_EXISTING_DATA, tr(copy::CONFIRM_DATA_ERASED)),
        _ => (
            copy::OPTIONS_FILESYSTEM,
            filesystem_label(&recipe.filesystem),
        ),
    });
    let encryption = encryption_text(&recipe.encryption.enc_type, "label");
    rows.push((copy::OPTIONS_ENCRYPTION, encryption));
    rows.push((copy::OPTIONS_HOSTNAME, recipe.hostname.clone()));
    rows.push((copy::ACCOUNT_USERNAME, user_text(app)));
    if let Some(leaf) = app.active_leaf().filter(|leaf| !leaf.label.is_empty()) {
        rows.push((copy::CONFIRM_SYSTEM, leaf.label.clone()));
    }
    rows.push((copy::CONFIRM_IMAGE, image_text(app)));
    if let Some(target) = updates_text(app) {
        rows.push((copy::CONFIRM_UPDATES, target));
    }
    let named = |value: &str, name: fn(&str) -> String| match value {
        "" => tr(copy::REGION_IMAGE),
        value => name(value),
    };
    let layout = recipe.keyboard.as_ref().map_or("", |k| &k.layout);
    rows.push((copy::LANGUAGE_TITLE, named(&recipe.locale, names::language)));
    rows.push((copy::KEYBOARD_TITLE, named(layout, names::keymap)));
    rows.push((
        copy::TIMEZONE_TITLE,
        named(&recipe.timezone, names::timezone),
    ));
    rows
}

fn warning(app: &Installer) -> String {
    let path = app.disk_path().unwrap_or("?".into());
    let disk = [("disk", &*path)];
    if app.keeps_data() {
        return tr_with(copy::CONFIRM_FREE_SPACE_WARNING, &disk);
    }
    let removable = app.selected_disk().is_some_and(|d| d.removable);
    let key = match removable {
        true => "confirm_warning_removable",
        false => "confirm_warning",
    };
    branding::get().text_with(key, &disk)
}

/// Where the system comes from: a download, or this computer's own.
fn source_choice(app: &Installer, b: &Bld<'_>) -> Option<El> {
    let s = Style::of(b.look);
    let reference = app.reuse_source.as_ref()?["ref"]
        .as_str()
        .unwrap_or_default();
    let download =
        branding::get().text_with("source_reuse_download_detail", &[("value", reference)]);
    let rows = [
        (
            "source-download",
            line("source_reuse_download"),
            download,
            false,
        ),
        (
            "source-local",
            line("source_reuse_local"),
            line("source_reuse_local_detail"),
            true,
        ),
    ];
    let rows = rows.map(|(key, title, detail, local)| {
        let press = move |app: &mut Installer, _: &mut Event<'_>| app.pick_reuse(local);
        let mark = radio(b, key, &title, app.reuse_selected() == local, press);
        let words = col().grow(1.0).shrink().min_w(0.0);
        let words = words.child(body_text(b, title));
        let words = words.child(s.text(detail, s.caption()));
        row_item(mark).child(words)
    });
    Some(section(b, &line("source_reuse_title"), rows.into()))
}

fn described(b: &Bld<'_>, title: String, rows: Vec<(String, String)>) -> Option<El> {
    let shown = !rows.is_empty();
    let rows = rows
        .into_iter()
        .map(|(title, detail)| described_row(b, title, detail));
    shown.then(|| section(b, &title, rows.collect()))
}

pub fn confirm(app: &Installer, b: &Bld<'_>) -> El {
    let s = Style::of(b.look);
    let mut parts = vec![warning_card(b, warning(app))];
    if let Some(live) = app.unlisted_live_image() {
        let line = tr_with(copy::CONFIRM_UNLISTED_LIVE, &[("imgref", live)]);
        parts.push(colored(b, line, s.destructive));
    }
    let problems = app.confirm_problems.iter();
    parts.extend(problems.map(|p| colored(b, p.render(), s.destructive)));
    let rows = summary(app)
        .into_iter()
        .map(|(label, value)| settings_item(b, &tr(label), None, body_text(b, value)));
    parts.push(section(b, &tr(copy::CONFIRM_SUMMARY), rows.collect()));
    if let Some(problem) = app.region_problem() {
        parts.push(colored(b, problem.render(), s.warning));
    }
    if app.forced_erase() {
        parts.push(colored(
            b,
            with_product(copy::CONFIRM_FORCED_ERASE),
            s.warning,
        ));
    }
    let word = |key: &str, values: &[(&str, &str)]| branding::get().text_with(key, values);
    let plan = plan::rows(app.plan.as_ref(), &word);
    parts.extend(described(b, line("confirm_plan_title"), plan));
    parts.extend(source_choice(app, b));
    if let Some(problem) = app.reuse_problem() {
        parts.push(colored(b, problem.render(), s.warning));
    }
    if app.source_visible {
        let (view, store) = (app.source_view.as_ref(), app.store_view.as_ref());
        let rows = source_check::rows(view, store, app.reuse_selected());
        parts.extend(described(b, tr(copy::CONFIRM_SELECTED_IMAGE), rows));
    }
    let tagline = line("confirm_body");
    if !tagline.is_empty() {
        parts.push(body_text(b, tagline));
    }
    let mut label = line("confirm_button");
    if app.erase_countdown > 0 {
        let seconds = app.erase_countdown.to_string();
        let values = [("button", &*label), ("seconds", &seconds)];
        label = tr_with(copy::CONFIRM_COUNTDOWN, &values);
    }
    let install = Button::destructive("install", label)
        .on_press(|app: &mut Installer, _| app.start_install())
        .live(app.may_install());
    let subtitle = match line("confirm_subtitle") {
        none if none.is_empty() => tr(copy::CONFIRM_SUBTITLE),
        own => own,
    };
    page_frame(
        b,
        line("confirm_title"),
        subtitle,
        scrollable(b, "summary", stack(space::M, parts)),
        foot(vec![back_button(b)], vec![install.build(b)]),
    )
}
