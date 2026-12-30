//! What is about to happen, and the last press before it.

use adw::Event;
use bootc_shared::{plan, source_check};
use serde_json::{Value, json};

use super::{disk, encryption, progress, user};
use crate::app::Installer;
use crate::checks::Field;
use crate::files::{self, set_header, set_note};
use crate::i18n::tr;
use crate::pages::Page;
use crate::recipe::{Image, Refusal};
use crate::system;

const CHANGES: &str = "confirm/group_changes";

#[derive(Default)]
pub struct State {
    /// Counts the checks, so that the answer to an old question is not shown.
    asked: u64,
    /// The rows that are there now.
    rows: Vec<String>,
    source_rows: Vec<String>,
    reuse_rows: Vec<String>,
    plan_rows: Vec<String>,
    /// The image can't be installed.
    blocked: bool,
    /// The system of this computer, when it can be copied instead of downloaded.
    reuse: Option<Value>,
    reuse_on: bool,
    reuse_problems: Vec<String>,
    plan: Option<Value>,
    /// Fisherman refused the recipe when it was asked for a plan.
    plan_refused: bool,
    /// Install was pressed; it counts once.
    pressed: bool,
}

pub fn build(app: &mut Installer) {
    app.ui
        .connect("confirm/btn_confirm", "clicked", "confirm.install");
}

pub fn relabel(app: &mut Installer) {
    let label = match app.system.brand.text("confirm_button") {
        label if label.is_empty() => tr("Install"),
        label => label,
    };
    app.ui.set("confirm/btn_confirm", "label", label);
}

/// The recipe of what is picked, with where the image comes from.
fn recipe(app: &Installer) -> Result<Value, Refusal> {
    let mut choices = app.choices.clone();
    choices.account = user::account(app);
    let recipe = app.system.build(&choices)?;
    Ok(match (&app.confirm.reuse, app.confirm.reuse_on) {
        (Some(source), true) => source_check::apply_reuse(&recipe, source),
        _ => recipe,
    })
}

pub fn enter(app: &mut Installer, ev: &mut Event<'_>) {
    app.confirm.pressed = false;
    show_choices(app);
    show_warning(app);
    show_texts(app);
    check_source(app, ev);
}

fn show_texts(app: &mut Installer) {
    let brand = &app.system.brand;
    let language = app.choices.locale.as_deref().unwrap_or("");
    let language = language.split(['.', '@']).next().unwrap_or("");
    let short = language.split('_').next().unwrap_or("");
    let quotes = [language, short]
        .into_iter()
        .filter_map(|l| brand.confirm_quotes.get(l));
    let quote = quotes.into_iter().find(|q| !q.is_empty()).map(|quotes| {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        let any = now.map_or(0, |n| n.subsec_nanos() as usize / 1000);
        quotes[any % quotes.len()].clone()
    });
    let title = brand.text("confirm_title");
    let subtitle = quote.unwrap_or_else(|| brand.text("confirm_subtitle"));
    let body = brand.text("confirm_body");
    let values = [("title", &*title), ("subtitle", &*subtitle)];
    set_header(&mut app.ui, "confirm", &values);
    set_note(&mut app.ui, "confirm/lbl_body", &body);
}

fn filesystem_label(app: &Installer, filesystem: &str) -> String {
    match filesystem {
        "xfs" => "XFS".into(),
        "btrfs" => "Btrfs".into(),
        "zfs" => match app.system.brand.text("filesystem_zfs_label") {
            text if text.is_empty() => "ZFS".into(),
            text => text,
        },
        other => other.into(),
    }
}

/// The summary, as title, value and icon.
fn summary(app: &Installer) -> (Vec<[String; 3]>, Vec<[String; 3]>) {
    let choices = &app.choices;
    let mut before = Vec::new();
    let mut after = Vec::new();
    let row = |title: &str, value: &str, icon: &str| [tr(title), value.into(), icon.into()];
    let disk = disk::summary(app);
    before.push(row("Target disk", &disk, "drive-harddisk-system-symbolic"));
    if let Some(var) = &choices.var_disk {
        let state = match var.keep {
            true => tr("kept, its data is not erased"),
            false => tr("will be erased"),
        };
        let value = format!("{}: {state}", var.path);
        before.push(row("/var disk", &value, "drive-harddisk-symbolic"));
    }
    if let Ok(filesystem) = app.system.filesystem(choices) {
        let label = filesystem_label(app, &filesystem);
        before.push(row("Filesystem", &label, "drive-multidisk-symbolic"));
    }
    let kind = match encryption::text(app, &choices.encryption, "label") {
        label if label.is_empty() => choices.encryption.clone(),
        label => label,
    };
    before.push(row("Encryption", &kind, "channel-secure-symbolic"));

    let source = app.system.source(choices);
    let (name, icon) = match &choices.image {
        Image::Custom(imgref) => (imgref.clone(), "image-missing-symbolic"),
        image => {
            let name = image.name().unwrap_or_else(|| source.selected.clone());
            (name, "application-x-appliance-symbolic")
        }
    };
    if !source.install.is_empty() && source.install != source.selected {
        let icon = "application-x-appliance-symbolic";
        after.push(row("Image", &source.install, icon));
        if source.track != source.install {
            let icon = "software-update-available-symbolic";
            after.push(row("Updates follow", &source.track, icon));
        }
    } else if !name.is_empty() {
        after.push(row("Image", &name, icon));
    }
    if let Some(locale) = &choices.locale {
        let icon = "preferences-desktop-locale-symbolic";
        after.push(row("Language", locale, icon));
    }
    if let Some(layout) = &choices.keyboard {
        after.push(row("Keyboard", &layout.id(), "input-keyboard-symbolic"));
    }
    if let Some(timezone) = &choices.timezone {
        let icon = "preferences-system-time-symbolic";
        after.push(row("Time zone", timezone, icon));
    }
    if let Some(account) = user::account(app) {
        let value = match account.fullname.as_str() {
            "" => account.username,
            fullname => format!("{} ({fullname})", account.username),
        };
        after.push(row("Users", &value, "system-users-symbolic"));
    }
    let gpus = system::graphics();
    if let Some((_, icon)) = gpus.first() {
        let names: Vec<&str> = gpus.iter().map(|(name, _)| *name).collect();
        after.push(row("Graphics", &names.join(" + "), icon));
    }
    (before, after)
}

fn show_choices(app: &mut Installer) {
    for row in std::mem::take(&mut app.confirm.rows) {
        app.ui.remove(&row);
    }
    let (before, after) = summary(app);
    let split = before.len();
    for (i, [title, value, icon]) in before.iter().chain(&after).enumerate() {
        if i == split {
            app.ui.append(CHANGES, "HostnameRow", "confirm_hostname");
            let hostname = app.choices.hostname.clone();
            app.ui.set("confirm_hostname", "text", hostname);
            app.ui
                .connect("confirm_hostname", "changed", "confirm.hostname");
            let row = "confirm_hostname_row";
            files::add_fact(&mut app.ui, CHANGES, row, "", "", "");
            app.ui.set(row, "visible", false);
            app.ui.add_css_class(row, "error");
            app.confirm.rows.push("confirm_hostname".into());
            app.confirm.rows.push(row.into());
        }
        let row = format!("confirm-{i}");
        files::add_fact(&mut app.ui, CHANGES, &row, title, value, icon);
        app.confirm.rows.push(row);
    }
    app.show_problem(Field::ConfirmHostname);
}

/// What the disks lose, or nothing when they lose nothing.
fn warning(app: &Installer) -> String {
    let brand = &app.system.brand;
    let line = |key: &str, disk: &str| match brand.text_with(key, &[("disk", disk)]) {
        line if line.is_empty() => {
            tr("All data on this disk will be erased. This cannot be undone.")
        }
        line => line,
    };
    let system = app.choices.disk.as_str();
    let var = app.choices.var_disk.as_ref().filter(|v| !v.keep);
    let var = var.map(|v| v.path.as_str());
    let found = app.system.facts.disks.iter().find(|d| d.path == system);
    if system.is_empty() && var.is_none() {
        String::new()
    } else if found.is_some_and(|d| d.removable) {
        let mut lines = vec![line("confirm_warning_removable", system)];
        lines.extend(var.map(|var| line("confirm_warning", var)));
        lines.join(" ")
    } else {
        let disks: Vec<&str> = [system]
            .into_iter()
            .chain(var)
            .filter(|d| !d.is_empty())
            .collect();
        line("confirm_warning", &disk::list(&disks))
    }
}

fn show_warning(app: &mut Installer) {
    let warning = warning(app);
    app.ui
        .set("confirm/group_warning", "visible", !warning.is_empty());
    app.ui.set("confirm/row_warning", "title", warning);
}

/// Puts rows of a title and a detail in the place of the ones `known` lists.
fn show_rows(
    app: &mut Installer,
    group: &str,
    known: Vec<String>,
    rows: &[(String, String)],
) -> Vec<String> {
    for row in known {
        app.ui.remove(&row);
    }
    let group = format!("confirm/{group}");
    app.ui.set(&group, "visible", !rows.is_empty());
    let mut ids = Vec::new();
    for (i, (title, detail)) in rows.iter().enumerate() {
        let id = format!("{group}-{i}").replace('/', "-");
        files::add_fact(&mut app.ui, &group, &id, title, detail, "");
        ids.push(id);
    }
    ids
}

fn show_source(app: &mut Installer, rows: &[(String, String)]) {
    let known = std::mem::take(&mut app.confirm.source_rows);
    app.confirm.source_rows = show_rows(app, "group_source", known, rows);
}

fn show_plan(app: &mut Installer) {
    let title = app.system.brand.text("confirm_plan_title");
    let brand = app.system.brand.clone();
    let text = move |key: &str, values: &[(&str, &str)]| brand.text_with(key, values);
    let rows = match &app.confirm.plan {
        Some(found) => plan::rows(Some(found), &text),
        None => Vec::new(),
    };
    let known = std::mem::take(&mut app.confirm.plan_rows);
    app.confirm.plan_rows = show_rows(app, "group_plan", known, &rows);
    app.ui.set("confirm/group_plan", "title", title);
}

/// Says why there is no recipe; there is nothing to install then.
fn refuse(app: &mut Installer, refusal: &Refusal) {
    app.confirm.blocked = true;
    app.confirm.reuse = None;
    app.confirm.reuse_on = false;
    show_reuse(app);
    let title = match refusal {
        Refusal::NotInCatalog(_) => tr("Image not in catalog"),
        Refusal::NoImage => tr("No image selected"),
        Refusal::Medium(why) => {
            eprintln!("the medium's recipe: {why}");
            String::new()
        }
    };
    let row = match title.is_empty() {
        true => (refusal.message(), String::new()),
        false => (title, refusal.message()),
    };
    show_source(app, &[row]);
    for row in app.confirm.source_rows.clone() {
        app.ui.add_css_class(&row, "error");
    }
}

/// Asks fisherman what it finds about the image, and what it would do to the disks.
fn check_source(app: &mut Installer, ev: &mut Event<'_>) {
    app.confirm.asked += 1;
    app.confirm.blocked = false;
    app.confirm.plan = None;
    app.confirm.plan_refused = false;
    show_plan(app);
    let built = match recipe(app) {
        Ok(built) => built,
        Err(refusal) => return refuse(app, &refusal),
    };
    let text = |key: &str| {
        built
            .get(key)
            .and_then(Value::as_str)
            .filter(|t| !t.is_empty())
    };
    let target = text("targetImgref").or(text("image")).unwrap_or("");
    let probe = Some(app.system.facts.raw.as_str());
    let reuse = source_check::reuse_source(probe, target);
    let digest = |source: &Option<Value>| source.as_ref().map(|s| s["digest"].clone());
    if reuse.is_none() || digest(&reuse) != digest(&app.confirm.reuse) {
        app.confirm.reuse_on = false;
        app.confirm.reuse_problems.clear();
    }
    app.confirm.reuse = reuse;
    show_reuse(app);
    if app.is_demo() {
        return show_source(app, &[]);
    }
    if app.confirm.reuse_on {
        check_reuse(app, &built, ev);
    }
    ask_plan(app, built.clone(), ev);

    let request = source_check::Request::from_recipe(&built, app.system.machine.is_live);
    let args = request.probe_args();
    if args.is_empty() {
        return show_source(app, &[]);
    }
    show_source(app, &source_check::rows(None, None, false));
    let asked = app.confirm.asked;
    let job = move || bootc_shared::probe::run_output(&args).ok();
    app.background(ev, job, move |app, output, _| {
        if asked != app.confirm.asked {
            return;
        }
        let output = output.as_deref();
        let view = source_check::check(output, &request);
        if view["state"] == "stale" {
            return;
        }
        app.confirm.blocked = source_check::blocks_install(&view);
        let store = source_check::bootc_store(output);
        let reuse = app.confirm.reuse_on;
        show_source(app, &source_check::rows(Some(&view), Some(&store), reuse));
    });
}

/// Asks for the plan, which ties the install to the disk that is there now.
fn ask_plan(app: &mut Installer, recipe: Value, ev: &mut Event<'_>) {
    let asked = app.confirm.asked;
    let job = move || plan::request(&recipe);
    app.background(ev, job, move |app, answer, _| {
        if asked != app.confirm.asked {
            return;
        }
        match answer {
            Ok(answer) => {
                app.confirm.plan_refused = !answer.valid;
                app.confirm.plan = answer.plan;
                show_plan(app);
            }
            Err(error) => eprintln!("no install plan: {error}"),
        }
    });
}

fn show_reuse(app: &mut Installer) {
    for row in std::mem::take(&mut app.confirm.reuse_rows) {
        app.ui.remove(&row);
    }
    let group = "confirm/group_reuse";
    let Some(source) = app.confirm.reuse.clone() else {
        app.ui.set(group, "visible", false);
        return;
    };
    let brand = &app.system.brand;
    let value = source["ref"].as_str().unwrap_or("");
    let rows = [
        (
            "download",
            brand.text("source_reuse_download"),
            brand.text_with("source_reuse_download_detail", &[("value", value)]),
        ),
        (
            "local",
            brand.text("source_reuse_local"),
            brand.text("source_reuse_local_detail"),
        ),
    ];
    let title = brand.text("source_reuse_title");
    app.ui.set(group, "title", title);
    app.ui.set(group, "visible", true);
    for (key, title, detail) in rows {
        let row = format!("reuse-{key}");
        app.ui.append(group, "PickRow", &row);
        app.ui.set(&row, "title", title);
        app.ui.set(&row, "subtitle", detail);
        let button = format!("{row}/select_button");
        if key == "local" {
            app.ui
                .set_object(&button, "group", "reuse-download/select_button");
        }
        let picked = (key == "local") == app.confirm.reuse_on;
        app.ui.set(&button, "active", picked);
        app.ui
            .connect(&button, "toggled", &format!("confirm.reuse:{key}"));
        app.confirm.reuse_rows.push(row);
    }
    for (i, problem) in app.confirm.reuse_problems.clone().iter().enumerate() {
        let row = format!("reuse-problem-{i}");
        files::add_fact(&mut app.ui, group, &row, problem, "", "");
        app.ui.add_css_class(&row, "error");
        app.confirm.reuse_rows.push(row);
    }
}

fn check_reuse(app: &mut Installer, recipe: &Value, ev: &mut Event<'_>) {
    let fragment = source_check::reuse_fragment(recipe);
    let asked = app.confirm.asked;
    let job = move || bootc_shared::validate::check(&fragment).unwrap_or_default();
    app.background(ev, job, move |app, problems, _| {
        if asked == app.confirm.asked && app.confirm.reuse_on {
            app.confirm.reuse_problems = problems.iter().map(|p| p.render()).collect();
            show_reuse(app);
        }
    });
}

pub fn complete(app: &Installer) -> bool {
    let state = &app.confirm;
    app.checks.ok(Field::ConfirmHostname)
        && !state.blocked
        && !(state.reuse_on && !state.reuse_problems.is_empty())
}

pub fn signal(app: &mut Installer, what: &str, which: &str, ev: &mut Event<'_>) {
    match what {
        "install" if complete(app) && !app.confirm.pressed => install(app, ev),
        "hostname" => {
            let name = app.ui.string("confirm_hostname", "text").trim().to_owned();
            app.check(Field::ConfirmHostname, json!({ "hostname": name }), ev);
            if !name.is_empty() {
                app.ui.set("disk/hostname_entry", "text", name.as_str());
                app.choices.hostname = name;
            }
        }
        "reuse" => {
            let on = which == "local";
            let pressed = app
                .ui
                .bool(&format!("reuse-{which}/select_button"), "active");
            if pressed && on != app.confirm.reuse_on {
                app.confirm.reuse_on = on;
                app.confirm.reuse_problems.clear();
                check_source(app, ev);
            }
        }
        _ => {}
    }
}

/// Asks again for a plan that was refused for the hostname, now that it is right.
pub fn hostname_checked(app: &mut Installer, ev: &mut Event<'_>) {
    if app.confirm.plan_refused && app.checks.ok(Field::ConfirmHostname) {
        app.confirm.plan_refused = false;
        if let Ok(recipe) = recipe(app) {
            ask_plan(app, recipe, ev);
        }
    }
}

fn install(app: &mut Installer, ev: &mut Event<'_>) {
    if app.choices.disk.is_empty() {
        let why = "No installation disk is selected. Go back and choose a disk.";
        return ev.toast(tr(why));
    }
    let recipe = match recipe(app) {
        Ok(recipe) => recipe,
        Err(refusal) => return ev.toast(refusal.message()),
    };
    app.confirm.pressed = true;
    let recipe = plan::bind(&recipe, app.confirm.plan.as_ref());
    app.go(Page::Progress, ev);
    progress::start(app, recipe, ev);
}
