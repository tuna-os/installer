//! What the install will do, and whether it can.

use bootc_shared::fishermand;
use bootc_shared::validate::Problem;
use bootc_shared::{branding, plan, probe, source_check};
use rune_pantheon::rune::{El, LiveRegion, ScrollSpec, col, row, text};
use rune_pantheon::{Build, Event, HeaderLabel, Label, RadioButton, Style};
use serde_json::{Value, json};

use super::network::{self, Network};
use super::source::Pick;
use super::{encryption_text, filesystem_label, problem, warning, widest};
use crate::app::Installer;
use crate::checks::Topic;
use crate::i18n::{tr, tr_with};
use crate::system;

#[derive(Default)]
pub struct State {
    /// Counts the visits, so that a late answer to an old one is ignored.
    visit: u64,
    /// Why the image can't be installed.
    refusal: Option<String>,
    /// What the daemon finds wrong with the whole.
    refused: Vec<String>,
    /// The system that this computer runs, when it can be copied in place of a download.
    offered: Option<Value>,
    /// The user wants that.
    pub reuse: bool,
    /// What fisherman will do.
    plan: Option<Value>,
    /// What there is to say about the image, a title and a detail each.
    image: Vec<(String, String)>,
    blocked: bool,
}

impl State {
    /// `recipe` with what this page adds: where the image comes from, and which disk the plan was
    /// for, so that fisherman refuses another one at the same place.
    pub fn with_source(&self, recipe: &Value) -> Value {
        plan::bind(&self.with_reuse(recipe), self.plan.as_ref())
    }

    fn with_reuse(&self, recipe: &Value) -> Value {
        match &self.offered {
            Some(source) if self.reuse => source_check::apply_reuse(recipe, source),
            _ => recipe.clone(),
        }
    }
}

pub fn complete(app: &Installer) -> bool {
    let confirm = &app.confirm;
    app.network.is_fine()
        && confirm.refusal.is_none()
        && confirm.refused.is_empty()
        && !confirm.blocked
        && !(confirm.reuse && !app.checks.problems(Topic::Reuse).is_empty())
}

pub fn enter(app: &mut Installer, ev: &mut Event<'_>) {
    let last = std::mem::take(&mut app.confirm);
    let visit = last.visit + 1;
    app.confirm.visit = visit;
    app.confirm.refusal = refusal(app);
    network::check(app, ev);
    if app.confirm.refusal.is_some() {
        return;
    }
    let recipe = app.recipe().for_fisherman();
    let updates = ["targetImgref", "image"].map(|key| recipe[key].as_str().unwrap_or_default());
    let updates = updates
        .into_iter()
        .find(|r| !r.is_empty())
        .unwrap_or_default();
    let offered = source_check::reuse_source(Some(&app.system.facts.raw), updates);
    let digest = |source: &Option<Value>| source.as_ref().map(|s| s["digest"].clone());
    app.confirm.reuse =
        last.reuse && offered.is_some() && digest(&offered) == digest(&last.offered);
    app.confirm.offered = offered;
    let recipe = app.confirm.with_reuse(&recipe);
    app.checks.forget(Topic::Reuse);
    if app.confirm.reuse {
        let part = source_check::reuse_fragment(&recipe);
        app.check(Topic::Reuse, part, json!({}), ev);
    }
    check_image(app, &recipe, visit, ev);
    if app.is_demo() {
        return;
    }
    ask_plan(app, recipe, visit, ev);
    if app.daemon {
        ask_daemon(app, visit, ev);
    }
}

/// A medium whose own catalog lacks the running system gives no way to lay it out.
fn refusal(app: &Installer) -> Option<String> {
    if app.source.picked != Some(Pick::Live) || !app.system.live_is_unlisted() {
        return None;
    }
    Some(match &*app.system.facts.live_image {
        "" => tr("The live media names no image, so no entry in the image catalog matches."),
        image => tr_with(
            "The image reference '{imgref}' matches no entry in the image catalog.",
            &[("imgref", image)],
        ),
    })
}

/// Asks fisherman about the image. It gets references, and no secrets.
fn check_image(app: &mut Installer, recipe: &Value, visit: u64, ev: &mut Event<'_>) {
    let request = source_check::Request::from_recipe(recipe, app.system.facts.is_live);
    let args = request.probe_args();
    // The daemon installs the image of the medium: there is nothing to find out.
    if args.is_empty() || app.daemon {
        return;
    }
    app.confirm.image = source_check::rows(None, None, app.confirm.reuse);
    if !app.is_live() {
        return;
    }
    let job = move || probe::run_output(&args).ok();
    app.background(ev, job, move |app, output, _| {
        let check = source_check::check(output.as_deref(), &request);
        if app.confirm.visit != visit || check["state"] == "stale" {
            return;
        }
        let store = source_check::bootc_store(output.as_deref());
        app.confirm.blocked = source_check::blocks_install(&check);
        app.confirm.image = source_check::rows(Some(&check), Some(&store), app.confirm.reuse);
    });
}

/// Asks what the install will do. Without an answer the page goes on without it: fisherman
/// checks the same before it starts.
fn ask_plan(app: &mut Installer, recipe: Value, visit: u64, ev: &mut Event<'_>) {
    let job = move || plan::request(&recipe);
    app.background(ev, job, move |app, answer, _| match answer {
        Ok(answer) if answer.valid && app.confirm.visit == visit => app.confirm.plan = answer.plan,
        Ok(_) => {}
        Err(error) => eprintln!("there is no plan: {error}"),
    });
}

fn ask_daemon(app: &mut Installer, visit: u64, ev: &mut Event<'_>) {
    let recipe = app.recipe();
    let config = fishermand::daemon_config(&recipe, Some(app.install_mode()));
    let choices = fishermand::configure_params(&recipe, app.region.location);
    let job = move || system::daemon_validate(config, choices, false);
    app.background(ev, job, move |app, problems, _| {
        if app.confirm.visit != visit {
            return;
        }
        match problems {
            Ok(problems) => app.confirm.refused = problems.iter().map(Problem::render).collect(),
            Err(error) => eprintln!("the choices are not checked: {error}"),
        }
    });
}

/// The choices, a name and a value each.
pub fn summary(app: &Installer) -> Vec<(String, String)> {
    let recipe = app.recipe();
    let disk = app.picked_disk().map_or_else(String::new, |disk| {
        if app.daemon && disk.title != disk.path {
            let parts = [&*disk.path, &*disk.size_label].into_iter();
            let parts: Vec<&str> = parts.filter(|p| !p.is_empty()).collect();
            return format!("{} ({})", disk.title, parts.join(", "));
        }
        disk.path.clone()
    });
    let mut rows = vec![(tr("Target disk"), disk)];
    if !app.daemon {
        rows.push((tr("Filesystem"), filesystem_label(&recipe.filesystem)));
    }
    let live = &app.system.facts.live_image;
    let image = match (&app.confirm.offered, app.confirm.reuse) {
        (Some(source), true) => {
            let from = source["ref"].as_str().unwrap_or_default();
            branding::get().text_with("source_reuse_install_from", &[("value", from)])
        }
        _ if !recipe.image.is_empty() => recipe.image.clone(),
        _ if !live.is_empty() => live.clone(),
        _ => tr("this live system"),
    };
    rows.extend([
        (
            tr("Encryption"),
            encryption_text(&recipe.encryption.enc_type, "label"),
        ),
        (tr("Hostname"), recipe.hostname.clone()),
        (tr("Image"), image),
    ]);
    let copied = app.confirm.reuse && app.confirm.offered.is_some();
    let updates = &recipe.target_imgref;
    if !updates.is_empty() && (copied || *updates != recipe.image) {
        rows.push((tr("Updates from"), updates.clone()));
    }
    if let Some(user) = &recipe.user {
        rows.push((tr("User"), user.username.clone()));
    }
    let region = &app.region;
    for (name, choice) in [
        (tr("Language"), &region.language),
        (tr("Keyboard"), &region.keyboard),
        (tr("Time zone"), &region.timezone),
    ] {
        let value = match choice.value() {
            "" => tr("The image's setting"),
            _ => choice.name().into(),
        };
        rows.push((name, value));
    }
    rows
}

fn table(rows: Vec<(String, String)>, b: &Build<'_, Installer>) -> El {
    let s = Style::new(b.look);
    let names: Vec<String> = rows.iter().map(|(name, _)| format!("{name}:")).collect();
    let mut table = col()
        .key("summary")
        .role("group")
        .label(tr("Summary"))
        .w_full()
        .gap(6.0);
    for (i, (_, value)) in rows.into_iter().enumerate() {
        let name = text(names[i].clone()).font(s.body()).color(s.dim());
        let value = text(value).font(s.body()).color(s.fg).wrap_anywhere();
        table = table.child(
            row()
                .w_full()
                .gap(12.0)
                .child(col().child(name).child(widest(&names, &s)))
                .child(value.grow(1.0).shrink().min_w(0.0)),
        );
    }
    table
}

/// Titles, with their details set in under them.
fn lines(rows: &[(String, String)]) -> String {
    let line = |(title, detail): &(String, String)| match detail.is_empty() {
        true => title.clone(),
        false => format!("{title}\n    {detail}"),
    };
    rows.iter().map(line).collect::<Vec<_>>().join("\n")
}

pub fn view(app: &Installer, content: El, b: &mut Build<'_, Installer>) -> El {
    let confirm = &app.confirm;
    let brand = branding::get();
    let disk = app.picked_disk();
    let warn = match disk.is_some_and(|d| d.removable) {
        true => "confirm_warning_removable",
        false => "confirm_warning",
    };
    let named = disk.map_or_else(|| tr("the selected disk"), |d| d.path.clone());
    let warn = brand.text_with(warn, &[("disk", &named)]);
    let mut content = content.child(warning(warn, b));
    let own = brand.text("confirm_subtitle");
    if !own.is_empty() {
        content = content.child(Label::new(own).build(b));
    }
    if let Some(why) = &confirm.refusal {
        return content.child(problem(why, b));
    }
    content = content.child(table(summary(app), b));
    if !confirm.refused.is_empty() {
        content = content.child(problem(confirm.refused.join("\n"), b));
    }
    let said = |key: &str, values: &[(&str, &str)]| brand.text_with(key, values);
    let plan = plan::rows(confirm.plan.as_ref(), &said);
    if !plan.is_empty() {
        let words = format!("{}\n{}", brand.text("confirm_plan_title"), lines(&plan));
        content = content.child(Label::new(words).selectable().build(b));
    }
    if confirm.offered.is_some() {
        content = content.child(reuse(app, b));
    }
    if !confirm.image.is_empty() {
        let words = Label::new(lines(&confirm.image)).selectable().build(b);
        let words = col()
            .key("image")
            .w_full()
            .min_h(25.0)
            .max_h(160.0)
            .justify_center()
            .scroll(ScrollSpec::default())
            .child(words);
        content = content.child(words.live_region(LiveRegion::Polite));
    }
    let own = brand.text("confirm_body");
    if !own.is_empty() {
        content = content.child(Label::new(own).build(b));
    }
    network_view(app, content, b)
}

fn network_view(app: &Installer, content: El, b: &mut Build<'_, Installer>) -> El {
    let missing = tr(
        "No network connection. The selected image must be downloaded. Open Network settings to \
         connect, then press Recheck; or go back and choose an image marked [available offline].",
    );
    let words = match app.network.network {
        Network::Fine => return content,
        Network::Checking => {
            return content.child(warning(tr("Checking network connection…"), b));
        }
        Network::Missing => missing,
        Network::NoSettings => {
            let none = tr(
                "No network settings tool was found on this system. Connect with the network \
                 icon of the panel, then press Recheck.",
            );
            format!("{missing}\n\n{none}")
        }
    };
    content
        .child(warning(words, b).live_region(LiveRegion::Polite))
        .child(network::buttons(b))
}

/// Whether to download the image, or to copy the system that runs now.
fn reuse(app: &Installer, b: &mut Build<'_, Installer>) -> El {
    let brand = branding::get();
    let on = app.confirm.reuse;
    let radio = |key, label: &str, value: bool| {
        RadioButton::new(key, brand.text(label), on == value)
            .on_select(move |app: &mut Installer, ev| {
                if app.confirm.reuse != value {
                    app.confirm.reuse = value;
                    enter(app, ev);
                }
            })
            .build(b)
    };
    let recipe = app.recipe();
    let from = match recipe.target_imgref.is_empty() {
        true => &recipe.image,
        false => &recipe.target_imgref,
    };
    let detail = match on {
        true => brand.text("source_reuse_local_detail"),
        false => brand.text_with(
            "source_reuse_download_detail",
            &[("value", &source_check::plain_ref(from))],
        ),
    };
    let title = brand.text("source_reuse_title");
    let choices = RadioButton::<Installer>::group("reuse", title.clone())
        .gap(2.0)
        .child(radio("reuse-download", "source_reuse_download", false))
        .child(radio("reuse-local", "source_reuse_local", true));
    let mut all = col()
        .w_full()
        .gap(2.0)
        .child(HeaderLabel::new(title).build(b))
        .child(choices)
        .child(Label::new(detail).build(b));
    let wrong = app.checks.problems(Topic::Reuse).iter();
    let wrong: Vec<String> = wrong.map(Problem::render).collect();
    if on && !wrong.is_empty() {
        all = all.child(problem(wrong.join("\n"), b));
    }
    all
}
