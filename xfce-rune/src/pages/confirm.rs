//! What will happen, before it does.

use bootc_shared::validate::Problem;
use bootc_shared::{names, plan, preflight, probe, source_check};
use rune_xfce::rune::{El, col};
use rune_xfce::{
    Build, Button, Event, Radio, RadioGroup, actions, dim, error, grid, label, scrolled, unmarked,
    warning,
};
use serde_json::Value;

use super::encryption::{filesystem_words, words};
use super::image::Image;
use super::page;
use super::start::open_network_settings;
use crate::app::Installer;
use crate::ask::{self, About};
use crate::i18n::tr;

#[derive(Default)]
pub struct Confirm {
    /// Counts the visits, so that an answer for an earlier one is dropped.
    visit: u64,
    network: Connection,
    /// Why this image can't be installed at all.
    refusal: String,
    /// What the daemon finds wrong with the whole recipe.
    refused: Vec<String>,
    /// What fisherman says it will do. The install is bound to it.
    pub plan: Option<Value>,
    /// This computer's own copy of the image, which can be installed without a download.
    pub reuse: Option<Value>,
    copies: bool,
    reuse_problems: Vec<String>,
    /// Where the image comes from, and whether that works.
    source: Vec<(String, String)>,
    blocked: bool,
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Connection {
    #[default]
    Fine,
    Checking,
    Missing,
    /// Missing, and there is nothing to open to change that.
    MissingAndNoTool,
}

impl Confirm {
    /// Whether the install copies this computer's own system.
    pub fn reuses(&self) -> bool {
        self.copies && self.reuse.is_some()
    }
}

pub fn enter(app: &mut Installer, ev: &mut Event<'_>) {
    let old = std::mem::take(&mut app.confirm);
    let visit = old.visit + 1;
    app.confirm.visit = visit;
    let recipe = match app.wizard_recipe() {
        Ok(recipe) => recipe,
        Err(refusal) => {
            app.confirm.refusal = refusal;
            return;
        }
    };
    let target = recipe["targetImgref"].as_str().unwrap_or("");
    let target = match target {
        "" => recipe["image"].as_str().unwrap_or(""),
        target => target,
    };
    let reuse = source_check::reuse_source(Some(&app.system.facts.raw), target);
    // Another copy than the one that was picked is another question.
    app.confirm.copies = old.copies
        && reuse.is_some()
        && old.reuse.map(|r| r["digest"].clone()) == reuse.as_ref().map(|r| r["digest"].clone());
    app.confirm.reuse = reuse;
    let recipe = match &app.confirm.reuse {
        Some(source) if app.confirm.copies => source_check::apply_reuse(&recipe, source),
        _ => recipe,
    };
    check_source(&recipe, app, ev);
    check_network(app, ev);
    if app.system.demo {
        return;
    }
    if app.confirm.reuses() {
        let fragment = source_check::reuse_fragment(&recipe);
        app.check(About::Reuse, fragment, ev, |app, problems| {
            app.confirm.reuse_problems = problems.iter().map(Problem::render).collect();
        });
    }
    if app.system.daemon {
        let whole = recipe.clone();
        let job = move || ask::ask_daemon(&whole, false);
        app.ask_daemon(ev, job, move |app, problems, _| {
            if app.confirm.visit == visit {
                let problems = problems.unwrap_or_default();
                app.confirm.refused = problems.iter().map(Problem::render).collect();
            }
        });
    }
    if app.system.daemon {
        // The daemon plans by itself; its command line is not asked.
        return;
    }
    // Without a plan the page says less, and the install does its own checks.
    let job = move || plan::request(&recipe);
    app.background(ev, job, move |app, answer, _| {
        if let Ok(answer) = answer
            && app.confirm.visit == visit
        {
            app.confirm.plan = answer.plan.filter(|_| answer.valid);
        }
    });
}

/// Asks fisherman about the image, by its references alone.
fn check_source(recipe: &Value, app: &mut Installer, ev: &mut Event<'_>) {
    if app.system.daemon {
        // It installs the image of the medium.
        return;
    }
    let request = source_check::Request::from_recipe(recipe, app.system.facts.is_live);
    let args = request.probe_args();
    if args.is_empty() {
        return;
    }
    let visit = app.confirm.visit;
    let demo = app.system.demo;
    app.confirm.source = source_check::rows(None, None, false);
    let job = move || match demo {
        // Only a file with the answer is read then, never fisherman.
        true if std::env::var_os("BOOTC_INSTALLER_FAKE_PROBE").is_none() => None,
        _ => probe::run_output(&args).ok(),
    };
    let then = move |app: &mut Installer, output: Option<String>, _: &mut Event<'_>| {
        let output = output.as_deref();
        let view = source_check::check(output, &request);
        if app.confirm.visit != visit || view["state"] == "stale" {
            return;
        }
        let store = source_check::bootc_store(output);
        let copies = app.confirm.reuses();
        app.confirm.blocked = source_check::blocks_install(&view);
        app.confirm.source = source_check::rows(Some(&view), Some(&store), copies);
    };
    if demo {
        let output = job();
        return then(app, output, ev);
    }
    app.background(ev, job, then);
}

fn check_network(app: &mut Installer, ev: &mut Event<'_>) {
    app.confirm.network = Connection::Fine;
    if app.system.demo || !app.needs_network() {
        return;
    }
    app.confirm.network = Connection::Checking;
    let visit = app.confirm.visit;
    let image = app.source_and_target().0;
    let job = move || preflight::check_connectivity(&image);
    app.background(ev, job, move |app, online, _| {
        if app.confirm.visit == visit {
            app.confirm.network = match online {
                true => Connection::Fine,
                false => Connection::Missing,
            };
        }
    });
}

pub fn is_complete(app: &Installer) -> bool {
    let page = &app.confirm;
    matches!(page.network, Connection::Fine | Connection::Checking)
        && page.refusal.is_empty()
        && page.refused.is_empty()
        && page.reuse_problems.is_empty()
        && !page.blocked
}

/// What is installed, as (name, value).
fn summary(app: &Installer) -> Vec<(String, String)> {
    let system = &app.system;
    let brand = system.brand;
    let recipe = app.choices();
    let disk = match app.disk() {
        Some(disk) if system.daemon && disk.title != disk.path => {
            format!("{} ({}, {})", disk.title, disk.path, disk.size_label)
        }
        _ => recipe.disk.clone(),
    };
    let kind = &app.encryption.kind;
    let mut encryption = words(brand, kind, "label");
    if system.daemon {
        // With a TPM there is no page that says how the disk is unlocked.
        encryption = format!("{encryption}: {}", words(brand, kind, "description"));
    }
    let live = &system.facts.live_image;
    let image = match (&app.confirm.reuse, app.image) {
        (Some(source), _) if app.confirm.reuses() => {
            let value = source["ref"].as_str().unwrap_or("");
            brand.text_with("source_reuse_install_from", &[("value", value)])
        }
        (_, Some(Image::Live)) if system.daemon => system.product().to_owned(),
        (_, Some(Image::Live)) if live.is_empty() => tr("this live system"),
        (_, Some(Image::Live)) => live.clone(),
        _ => recipe.image.clone(),
    };
    let own = |value: &str, name: fn(&str) -> String| match value {
        "" => tr("The image's setting"),
        value => name(value),
    };
    let [language, keyboard, timezone] = &app.regions.picked;
    let mut rows = vec![(tr("Target disk"), disk)];
    if !system.daemon {
        rows.push((
            tr("Filesystem"),
            filesystem_words(brand, &recipe.filesystem),
        ));
    }
    rows.push((tr("Encryption"), encryption));
    rows.push((tr("Hostname"), recipe.hostname));
    rows.push((tr("Image"), image));
    if !recipe.target_imgref.is_empty() && recipe.target_imgref != recipe.image {
        rows.push((tr("Updates from"), recipe.target_imgref));
    }
    if app.needs_account() && !app.account.username.is_empty() {
        rows.push((tr("User"), app.account.username.clone()));
    }
    let keymap = |layout: &str| {
        let name = names::keymap(layout);
        name.trim_end_matches(&format!(" ({layout})")).to_owned()
    };
    let keyboard = match keyboard.as_str() {
        "" => own("", names::language),
        layout => keymap(layout),
    };
    rows.push((tr("Language"), own(language, names::language)));
    rows.push((tr("Keyboard"), keyboard));
    rows.push((tr("Time zone"), own(timezone, names::timezone)));
    rows
}

/// Titles, each with what belongs to it below.
fn lines(rows: Vec<(String, String)>) -> String {
    let lines = rows.into_iter().map(|(title, below)| match below.as_str() {
        "" => title,
        below => format!("{title}\n    {below}"),
    });
    lines.collect::<Vec<_>>().join("\n")
}

fn reuse_choice(app: &Installer, b: &mut Build<'_, Installer>) -> El {
    let brand = app.system.brand;
    let title = brand.text("source_reuse_title");
    let copies = app.confirm.copies;
    let detail = match copies {
        true => brand.text("source_reuse_local_detail"),
        false => {
            let value = app.source_and_target().1;
            brand.text_with("source_reuse_download_detail", &[("value", &value)])
        }
    };
    let choices = [
        Radio::new("download", brand.text("source_reuse_download")),
        Radio::new("local", brand.text("source_reuse_local")),
    ];
    let group = RadioGroup::new("reuse", title.clone(), choices)
        .current(Some(if copies { "local" } else { "download" }))
        .gaps(2.0, 0.0)
        .on_select(|app: &mut Installer, id, ev| {
            app.confirm.copies = id == "local";
            enter(app, ev);
        });
    let mut all = col()
        .w_full()
        .gap(2.0)
        .child(label(b, title))
        .child(group.build(b))
        .child(dim(b, detail));
    if !app.confirm.reuse_problems.is_empty() {
        all = all.child(error(b, app.confirm.reuse_problems.join("\n")));
    }
    all
}

fn network(app: &Installer, b: &mut Build<'_, Installer>) -> Vec<El> {
    let state = app.confirm.network;
    let mut words = match state {
        Connection::Fine => return Vec::new(),
        Connection::Checking => {
            return vec![warning(b, tr("Checking network connection…"))];
        }
        _ => tr(
            "No network connection. The selected image must be downloaded. Open Network \
                 settings to connect, then press Recheck; or go back and choose an image marked \
                 [available offline].",
        ),
    };
    if state == Connection::MissingAndNoTool {
        words = format!(
            "{words}\n\n{}",
            tr(
                "No network settings tool was found on this system. Connect with the network \
                icon of the panel, then press Recheck."
            )
        );
    }
    let settings = Button::new("network-settings", tr("Network settings"));
    let settings = settings.on_press(|app: &mut Installer, ev| {
        app.background(ev, open_network_settings, |app, opened, _| {
            if !opened {
                app.confirm.network = Connection::MissingAndNoTool;
            }
        });
    });
    let recheck = Button::new("recheck", unmarked(&tr("_Recheck"))).on_press(check_network);
    vec![
        warning(b, words),
        actions([settings.build(b), recheck.build(b)]),
    ]
}

pub fn view(app: &Installer, b: &mut Build<'_, Installer>) -> El {
    let brand = app.system.brand;
    let state = &app.confirm;
    let mut all = page(b, brand.text("confirm_title"));
    let disk = app.disk();
    let key = match disk {
        Some(disk) if disk.removable => "confirm_warning_removable",
        _ => "confirm_warning",
    };
    let path = disk.map(|d| d.path.clone());
    let path = path.unwrap_or_else(|| tr("the selected disk"));
    all = all.child(warning(b, brand.text_with(key, &[("disk", &path)])));
    let subtitle = brand.text("confirm_subtitle");
    if !subtitle.is_empty() {
        all = all.child(label(b, subtitle));
    }
    if !state.refusal.is_empty() {
        return all.child(error(b, &state.refusal));
    }
    let rows = summary(app).into_iter();
    let rows = rows.map(|(name, value)| (dim(b, name + ":"), label(b, value)));
    all = all.child(grid(18.0, 6.0, rows.collect()));
    if !state.refused.is_empty() {
        all = all.child(error(b, state.refused.join("\n")));
    }
    let text = |key: &str, values: &[(&str, &str)]| brand.text_with(key, values);
    let planned = plan::rows(state.plan.as_ref(), &text);
    if !planned.is_empty() {
        let words = lines(planned);
        let words = format!("{}\n{words}", brand.text("confirm_plan_title"));
        all = all.child(label(b, words).selectable(true));
    }
    if state.reuse.is_some() {
        all = all.child(reuse_choice(app, b));
    }
    if !state.source.is_empty() {
        let words = lines(state.source.clone());
        // Many images must not push the buttons out of the window.
        let long = words.lines().count() > 8;
        let words = label(b, words).selectable(true);
        let place = col().w_full().min_h(46.0).justify_center();
        all = all.child(match long {
            true => col()
                .w_full()
                .h(160.0)
                .child(scrolled(b, "source", false, words)),
            false => place.child(words),
        });
    }
    let body = brand.text("confirm_body");
    if !body.is_empty() {
        all = all.child(label(b, body));
    }
    let parts = network(app, b);
    all.children(parts)
}
