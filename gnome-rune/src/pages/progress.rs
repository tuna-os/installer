//! The install, step by step.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use adw::Event;
use bootc_shared::offline::{self, InstallLog, Use};
use bootc_shared::progress::{Progress, layer_progress};
use bootc_shared::rules::{self, Outcome};
use bootc_shared::{hardware, redact, source_check};
use serde_json::Value;

use super::{done, recovery_key};
use crate::app::Installer;
use crate::files::set_note;
use crate::i18n::{fill, tr};
use crate::pages::Page;
use crate::run;

pub struct State {
    /// Counts the runs, so that an old one no longer changes the page.
    run: u64,
    pub running: bool,
    /// The user asked to stop, and was asked whether they are sure.
    stopping: bool,
    /// The leader of the process group that a cancel ends.
    process: Option<u32>,
    pub said: Progress,
    /// What the log pane shows.
    pub log: String,
    file: Option<InstallLog>,
    pub elapsed: Duration,
    eta: Eta,
    console: bool,
    /// Whether there is anything to show in place of the log.
    media: bool,
    /// A copy button that says "copied" goes back once this is true.
    copied: Arc<AtomicBool>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            run: 0,
            running: false,
            stopping: false,
            process: None,
            said: Progress::new(""),
            log: String::new(),
            file: None,
            elapsed: Duration::ZERO,
            eta: Eta::default(),
            console: false,
            media: false,
            copied: Arc::default(),
        }
    }
}

pub fn build(app: &mut Installer) {
    for (button, what) in [
        ("console_button", "console"),
        ("media_button", "media"),
        ("copy_log_button", "copy"),
        ("btn_cancel", "cancel"),
    ] {
        let button = format!("progress/{button}");
        app.ui
            .connect(&button, "clicked", &format!("progress.{what}"));
    }
    // There is no video player, so this is the panel the GTK frontend falls back to.
    let assets = &app.system.brand.assets;
    let asset = |key: &str| assets.get(key).cloned().unwrap_or_default();
    let there = |file: &String| std::path::Path::new(file).exists();
    let art = Some(asset("welcome_image"))
        .filter(there)
        .unwrap_or_default();
    let store = !app.system.brand.store_url.is_empty();
    let qr = Some(asset("store_qr"))
        .filter(|f| store && there(f))
        .unwrap_or_default();
    app.progress.media = !art.is_empty() || !qr.is_empty();
    app.ui.set("progress/install_video", "visible", false);
    app.ui.set("progress/video_fallback_box", "visible", true);
    app.ui
        .set("progress/fallback_dino", "visible", !art.is_empty());
    app.ui.set("progress/fallback_dino", "file", art);
    app.ui
        .set("progress/fallback_store_qr", "visible", !qr.is_empty());
    app.ui.set("progress/lbl_store", "visible", !qr.is_empty());
    app.ui.set("progress/fallback_store_qr", "file", qr);
}

pub fn relabel(app: &mut Installer) {
    let brand = &app.system.brand;
    let (note, store) = (brand.text("progress_note"), brand.text("store_label"));
    set_note(&mut app.ui, "progress/progress_note", &note);
    if !store.is_empty() {
        app.ui.set("progress/lbl_store", "label", store);
    }
    show(app);
}

/// Forgets the last run.
fn reset(app: &mut Installer) {
    let state = &mut app.progress;
    state.run += 1;
    state.running = true;
    state.stopping = false;
    state.process = None;
    state.said = Progress::new(app.system.brand.name.as_str());
    state.log.clear();
    state.file = None;
    state.elapsed = Duration::ZERO;
    state.eta = Eta::default();
    app.ui.set("progress/progress_substep", "label", "");
    app.ui.set("progress/log_view", "text", "");
    app.ui.set("progress/btn_cancel", "sensitive", true);
}

/// Hands the recipe to fisherman. It holds the passphrase, so that it is written nowhere.
pub fn start(app: &mut Installer, recipe: Value, ev: &mut Event<'_>) {
    reset(app);
    show_pane(app, false);
    show(app);
    let Some(handle) = app.handle() else {
        return;
    };
    let run = app.progress.run;
    if app.is_demo() {
        return run::start_demo(run, handle);
    }
    let now = std::process::Command::new("date").arg("+%F %T").output();
    let now = now.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned());
    let header = format!("=== install started {} ===", now.unwrap_or_default());
    app.progress.file = InstallLog::start(&offline::log_dir(), &header);
    let live = app.system.machine.is_live;
    let input = recipe.to_string().into_bytes();
    // In a Flatpak this first copies fisherman to the host, which takes a moment.
    let job = move || offline::fisherman(Use::Install, live);
    app.background(ev, job, move |app, argv, ev| {
        if !is_run(app, run) {
            return;
        }
        let started = match argv {
            Ok(argv) => run::start(&argv, input, run, handle).map_err(|e| e.to_string()),
            Err(error) => Err(error),
        };
        match started {
            Ok(process) => app.progress.process = Some(process),
            Err(error) => {
                line(app, &format!("error: {error}"));
                over(app, Some(127), ev);
            }
        }
    });
}

/// Whether `run` is the install that goes on now.
pub fn is_run(app: &Installer, run: u64) -> bool {
    app.progress.running && app.progress.run == run
}

/// What a message of fisherman means to somebody who installs a system.
fn friendly(message: &str) -> String {
    let lower = message.to_lowercase();
    if let Some((done, total)) = layer_progress(message) {
        let parts = [&*done.to_string(), &*total.to_string()];
        fill(&tr("Downloading… (%s of %s parts)"), &parts)
    } else if message.starts_with("Pulling container image") || message.starts_with("Pulling image")
    {
        tr("Downloading system image…")
    } else if lower.contains("squash") || lower.contains("compress") {
        tr("Compressing…")
    } else if lower.contains("fstrim") || lower.contains("fsfreeze") {
        tr("Optimizing drive…")
    } else {
        message.into()
    }
}

/// Takes in one line of fisherman.
pub fn line(app: &mut Installer, line: &str) {
    let shown = app.progress.said.consume(line);
    let state = &mut app.progress;
    if let Some(file) = &mut state.file {
        file.append(&format!("{line}\n"), &state.said.recovery_key);
    }
    // The key has a page of its own; the log can end up in a bug report.
    if let Some(shown) = shown {
        let shown = redact::recovery_key(&shown, &state.said.recovery_key);
        state.log.push_str(&shown);
        state.log.push('\n');
    }
    if app.progress.console {
        let log = app.progress.log.clone();
        app.ui.set("progress/log_view", "text", log);
    }
    let event: Value = serde_json::from_str(line).unwrap_or_default();
    let text = |key: &str| event.get(key).and_then(Value::as_str).unwrap_or("");
    match text("type") {
        _ if app.progress.stopping => {}
        "step" | "complete" => app.ui.set("progress/progress_substep", "label", ""),
        "substep" => {
            let message = friendly(text("message"));
            app.ui.set("progress/progress_substep", "label", message);
        }
        _ => {}
    }
    show(app);
}

/// Moves the clock.
pub fn tick(app: &mut Installer, elapsed: Duration) {
    app.progress.elapsed = elapsed;
    show(app);
}

/// `4:05`.
pub fn clock(time: Duration) -> String {
    format!("{}:{:02}", time.as_secs() / 60, time.as_secs() % 60)
}

fn show(app: &mut Installer) {
    let brand = &app.system.brand;
    let state = &mut app.progress;
    let said = &state.said;
    let title = match said.started() {
        true => said.step_label(brand),
        false => brand.text("progress_title"),
    };
    let title = if title.is_empty() {
        tr("Installing")
    } else {
        title
    };
    let step = match said.started() && said.total_steps > 0 {
        true => {
            let numbers = [&*said.step.to_string(), &*said.total_steps.to_string()];
            fill(&tr("Step %d of %d"), &numbers)
        }
        false => String::new(),
    };
    let copy = source_check::source_reuse_lines(said.source_reuse.as_ref());
    let copy: Vec<String> = copy
        .iter()
        .map(|(key, value)| brand.text_with(key, &[("value", value)]))
        .filter(|line| !line.is_empty())
        .collect();
    let fraction = f64::from(said.fraction).clamp(0.0, 1.0);
    let left = match state.eta.update(fraction, state.elapsed.as_secs_f64()) {
        Some(left) if left < 60 => fill(&tr("~%d sec remaining"), &[&left.to_string()]),
        Some(left) => fill(&tr("~%d min remaining"), &[&(left / 60).to_string()]),
        None => String::new(),
    };
    let elapsed = fill(&tr("%s elapsed"), &[&clock(state.elapsed)]);
    let running = state.running;
    app.ui
        .set("progress/progressbar", "accessible-label", title.as_str());
    app.ui.set("progress/progressbar_text", "label", title);
    set_note(&mut app.ui, "progress/progress_step", &step);
    set_note(&mut app.ui, "progress/progress_reuse", &copy.join("\n"));
    app.ui.set("progress/progressbar", "fraction", fraction);
    // A little more than the fraction, for one that is just under a whole percent.
    let percent = format!("{}%", (fraction * 100.0 + 1e-4) as u32);
    app.ui.set("progress/progress_percentage", "label", percent);
    app.ui.set("progress/progress_elapsed", "label", elapsed);
    app.ui.set("progress/progress_eta", "label", left);
    app.ui.set("progress/btn_cancel", "visible", running);
}

fn show_pane(app: &mut Installer, console: bool) {
    app.progress.console = console;
    let media = app.progress.media && !console;
    app.ui.set("progress/console_box", "visible", console);
    app.ui.set("progress/media_box", "visible", media);
    app.ui.set("progress/media_button", "visible", console);
    app.ui.set("progress/console_button", "visible", !console);
    app.ui
        .set("progress/status_clamp", "vexpand", !console && !media);
    if console {
        let log = app.progress.log.clone();
        app.ui.set("progress/log_view", "text", log);
    }
}

/// Copies `text`, and shows so on the button for a moment.
pub fn copy(app: &mut Installer, button: &'static str, text: String, ev: &mut Event<'_>) {
    ev.tx.copy(text);
    app.ui.set(button, "icon-name", "object-select-symbolic");
    // A second press within that moment starts it again.
    app.progress.copied.store(true, Ordering::SeqCst);
    app.progress.copied = Arc::default();
    let again = app.progress.copied.clone();
    let live = app.is_live();
    let job = move || {
        if live {
            std::thread::sleep(Duration::from_millis(1500));
        }
        !again.load(Ordering::SeqCst)
    };
    app.background(ev, job, move |app, last, _| {
        if last {
            app.ui.set(button, "icon-name", "edit-copy-symbolic");
        }
    });
}

/// What a stop does to the disk.
fn ask_cancel(app: &mut Installer) {
    let said = &app.progress.said;
    let body = match source_check::copy_cancel(said.source_reuse.as_ref(), said.step) {
        true => app.system.brand.text("progress_reuse_cancel"),
        false => tr(
            "The installer stops the work on the disk. The disk can be left without a system that \
             starts.",
        ),
    };
    app.ui.set("cancel_dialog", "body", body);
    app.ui.present("cancel_dialog");
}

/// Stops the install that goes on. Fisherman runs as root and stops with its parent.
pub fn cancel(app: &mut Installer, ev: &mut Event<'_>) {
    if !app.progress.running {
        return;
    }
    app.progress.stopping = true;
    app.ui.set("progress/btn_cancel", "sensitive", false);
    let stopping = tr("Stopping the installation…");
    app.ui.set("progress/progress_substep", "label", stopping);
    match app.progress.process {
        Some(process) => {
            if let Err(error) = hardware::terminate_process_group(process) {
                eprintln!("stopping the install: {error}");
            }
        }
        // Nothing runs yet, or only the demo.
        None => over(app, None, ev),
    }
}

/// Goes on to how it ended.
pub fn over(app: &mut Installer, code: Option<i32>, ev: &mut Event<'_>) {
    let outcome = rules::install_outcome(code, app.progress.stopping);
    app.progress.running = false;
    app.progress.process = None;
    if !matches!(outcome, Outcome::Succeeded) {
        eprintln!("fisherman ended with {code:?}");
    }
    done::set_result(app, &outcome, code);
    if matches!(outcome, Outcome::Succeeded) && !app.is_demo() {
        done::warm_up(&app.choices.image);
    }
    let key = app.progress.said.recovery_key.clone();
    if matches!(outcome, Outcome::Succeeded) && !key.trim().is_empty() {
        recovery_key::set(app, &key);
        app.go(Page::RecoveryKey, ev);
    } else {
        app.go(Page::Done, ev);
    }
}

pub fn signal(app: &mut Installer, what: &str, ev: &mut Event<'_>) {
    match what {
        "console" => show_pane(app, true),
        "media" => show_pane(app, false),
        "copy" if !app.progress.log.is_empty() => {
            let log = app.progress.log.clone();
            copy(app, "progress/copy_log_button", log, ev);
        }
        "cancel" => ask_cancel(app),
        _ => {}
    }
}

/// Guesses how long the rest takes from how long it took until now. The guess counts down
/// while the bar stands still, and moves over to a new one little by little.
#[derive(Default)]
struct Eta {
    /// The fraction, the seconds left and the seconds passed at the last guess.
    last: Option<(f64, f64, f64)>,
}

impl Eta {
    const LEAST_FRACTION: f64 = 0.05;
    const LEAST_ELAPSED: f64 = 5.0;
    /// The part of the bar over which an old guess loses its weight.
    const BLEND: f64 = 0.1;

    fn update(&mut self, fraction: f64, elapsed: f64) -> Option<u64> {
        if fraction < Self::LEAST_FRACTION || elapsed < Self::LEAST_ELAPSED || fraction >= 1.0 {
            return None;
        }
        let fresh = elapsed / fraction * (1.0 - fraction);
        let left = match self.last {
            Some((at, left, then)) => {
                let left = (left - (elapsed - then).max(0.0)).max(0.0);
                if fraction <= at {
                    return Some(left as u64).filter(|left| *left > 0);
                }
                let weight = ((fraction - at) / Self::BLEND).min(1.0);
                weight * fresh + (1.0 - weight) * left
            }
            None => fresh,
        };
        let left = left.floor();
        if left <= 0.0 {
            return None;
        }
        self.last = Some((fraction, left, elapsed));
        Some(left as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_guess_waits_for_something_to_go_by() {
        let mut eta = Eta::default();
        assert_eq!(eta.update(0.01, 60.0), None);
        assert_eq!(eta.update(0.5, 2.0), None);
        assert_eq!(eta.update(0.5, 60.0), Some(60));
        assert_eq!(eta.update(0.5, 70.0), Some(50));
        assert_eq!(eta.update(0.5, 121.0), None);
        assert_eq!(eta.update(1.0, 130.0), None);
    }

    #[test]
    fn messages_are_put_for_people() {
        let shown = friendly("Pulling image: layer 47/71");
        assert!(shown.starts_with("Downloading…"), "{shown}");
        assert_eq!(friendly("Running fstrim"), "Optimizing drive…");
        assert_eq!(friendly("Writing fstab"), "Writing fstab");
    }

    #[test]
    fn the_clock_counts_minutes() {
        assert_eq!(clock(Duration::from_secs(245)), "4:05");
    }
}
