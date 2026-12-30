//! One install: fisherman gets the recipe, and what it says goes to the progress page.

use std::path::PathBuf;

use bootc_shared::branding;
use bootc_shared::fishermand::{self, Terminal};
use bootc_shared::hardware;
use bootc_shared::model::Recipe;
use bootc_shared::offline::{self, InstallLog, Use};
use bootc_shared::progress::{InstallError, Progress};
use bootc_shared::redact;
use bootc_shared::rules::{self, InstallMode, Outcome};
use bootc_shared::source_check;
use bootc_wizard::run::{self, Batch};
use rune_pantheon::Event;
use serde_json::Value;

use crate::app::Installer;
use crate::autoinstall;
use crate::pages::Page;
use crate::system::{self, FISHERMAN};

/// How many of the last lines a failed install shows.
const TAIL: usize = 15;

pub struct State {
    /// Counts the installs, so that a late word of an old one is ignored.
    run: u64,
    running: bool,
    /// The user stopped it.
    pub stopping: bool,
    process: Option<u32>,
    pub said: Progress,
    /// What fisherman said, for people.
    pub log: String,
    pub tail: Vec<String>,
    file: Option<InstallLog>,
    /// How the last one ended.
    pub outcome: Option<Outcome>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            run: 0,
            running: false,
            stopping: false,
            process: None,
            said: Progress::new(branding::name()),
            log: String::new(),
            tail: Vec::new(),
            file: None,
            outcome: None,
        }
    }
}

impl State {
    pub fn is_running(&self) -> bool {
        self.running
    }

    pub fn succeeded(&self) -> bool {
        self.outcome == Some(Outcome::Succeeded)
    }

    fn is_run(&self, run: u64) -> bool {
        self.running && self.run == run
    }

    fn note(&mut self, line: &str) {
        if let Some(file) = &mut self.file {
            file.append(&format!("{line}\n"), &self.said.recovery_key);
        }
    }

    fn show(&mut self, line: &str) {
        // The key has a page of its own; the log can end up in a bug report.
        let line = redact::recovery_key(line, &self.said.recovery_key);
        self.log.push_str(&line);
        self.log.push('\n');
        self.tail.push(line);
        if self.tail.len() > TAIL {
            self.tail.remove(0);
        }
    }

    /// Takes in one line of fisherman's.
    pub fn line(&mut self, line: &str) {
        let shown = self.said.consume(line);
        self.note(line);
        if let Some(shown) = shown {
            self.show(&shown);
        }
    }
}

pub fn log_path() -> PathBuf {
    offline::log_dir().join("install.log")
}

/// Installs `recipe`, or what the user chose. The recipe holds the passphrase, so it is written
/// nowhere.
pub fn start(app: &mut Installer, recipe: Option<Value>, ev: &mut Event<'_>) {
    if app.install.running {
        return;
    }
    let run = app.install.run + 1;
    app.install = State {
        run,
        running: true,
        ..State::default()
    };
    app.asking = None;
    let daemon = app.daemon.then(|| for_daemon(app, recipe.as_ref()));
    let recipe = recipe.unwrap_or_else(|| app.install_recipe());
    app.go(Page::Progress, ev);
    let Some(handle) = app.handle() else { return };
    if app.is_demo() {
        return run::start_demo(move |batch| {
            handle.update(move |app, ev| tell(app, batch, run, ev));
        });
    }
    let now = std::process::Command::new("date").arg("+%F %T").output();
    let now = now.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned());
    let header = format!("=== install started {} ===", now.unwrap_or_default());
    app.install.file = InstallLog::start(&offline::log_dir(), &header);
    if let Some((config, choices)) = daemon {
        std::thread::spawn(move || {
            let events = handle.clone();
            let result = ask_daemon(config, choices, move |event| {
                events.update(move |app, ev| hear(app, &event, run, ev));
            });
            handle.update(move |app, ev| disconnected(app, result, run, ev));
        });
        return;
    }
    let live = app.system.facts.is_live;
    // In a Flatpak this first copies fisherman to the host, which takes a moment.
    let job = move || offline::fisherman(Use::Install, live);
    app.background(ev, job, move |app, argv, ev| {
        if !app.install.is_run(run) {
            return;
        }
        let input = recipe.to_string().into_bytes();
        let tell = move |batch| handle.update(move |app, ev| tell(app, batch, run, ev));
        let started =
            argv.and_then(|argv| run::start(&argv, input, tell).map_err(|e| e.to_string()));
        match started {
            Ok(process) => app.install.process = Some(process),
            Err(error) => {
                app.install.line(&error);
                over(app, Outcome::Failed, ev);
            }
        }
    });
}

/// The install as the daemon takes it: the disk, and the choices for the installed system.
fn for_daemon(app: &Installer, given: Option<&Value>) -> (Value, Value) {
    let (recipe, mode): (Recipe, _) = match given {
        Some(recipe) => (autoinstall::complete(recipe), InstallMode::Erase),
        None => (app.recipe(), app.install_mode()),
    };
    let config = fishermand::daemon_config(&recipe, Some(mode));
    let mut choices = fishermand::configure_params(&recipe, app.region.location);
    if given.is_none() && app.identity.autologin && recipe.user.is_some() {
        choices["autologin"] = true.into();
    }
    (config, choices)
}

fn ask_daemon(config: Value, choices: Value, hear: impl Fn(Value)) -> Result<(), String> {
    let mut conn = system::daemon(FISHERMAN)?;
    if choices.as_object().is_some_and(|c| !c.is_empty()) {
        let reply = fishermand::configure_target(&mut conn, choices)
            .map_err(|e| format!("ConfigureTarget failed: {e}"))?;
        if let Some(problem) = fishermand::daemon_problems(&reply).first() {
            return Err(format!("ConfigureTarget: {}", problem.code));
        }
    }
    let each = |event| {
        hear(event);
        true
    };
    fishermand::install(&mut conn, config, true, each).map_err(|e| e.to_string())
}

fn tell(app: &mut Installer, batch: Batch, run: u64, ev: &mut Event<'_>) {
    if !app.install.is_run(run) {
        return;
    }
    for line in &batch.lines {
        app.install.line(line);
    }
    if let Some(code) = batch.over {
        app.install
            .note(&format!("=== fisherman ended with {code:?} ==="));
        over(app, rules::install_outcome(code, app.install.stopping), ev);
    }
}

fn hear(app: &mut Installer, event: &Value, run: u64, ev: &mut Event<'_>) {
    if !app.install.is_run(run) {
        return;
    }
    let mut lines = String::new();
    let state = &mut app.install;
    let what = fishermand::apply_install_event(&mut state.said, &mut lines, event);
    for line in lines.lines() {
        state.note(line);
        state.show(line);
    }
    match what {
        Terminal::Continue => {}
        Terminal::Complete => over(app, Outcome::Succeeded, ev),
        Terminal::Cancelled => over(app, Outcome::Cancelled, ev),
        Terminal::Failed => over(app, Outcome::Failed, ev),
    }
}

/// The daemon said its last. If that wasn't how the install ended, it went wrong.
fn disconnected(app: &mut Installer, result: Result<(), String>, run: u64, ev: &mut Event<'_>) {
    if !app.install.is_run(run) {
        return;
    }
    if app.install.stopping {
        return over(app, Outcome::Cancelled, ev);
    }
    let error = result.err().unwrap_or_default();
    let step_id = app.install.said.step_id.clone();
    app.install.note(&format!("the daemon is gone: {error}"));
    app.install.said.error = Some(InstallError {
        code: fishermand::stream_failure_reason(&error).into(),
        message: error,
        field: String::new(),
        disk_changed: fishermand::disk_changed_at(&step_id),
        step_id,
        cleanup: None,
    });
    over(app, Outcome::Failed, ev);
}

/// Goes on to how it ended.
pub fn over(app: &mut Installer, outcome: Outcome, ev: &mut Event<'_>) {
    let state = &mut app.install;
    (state.running, state.process, state.file) = (false, None, None);
    state.outcome = Some(outcome);
    // A question about it has no answer now.
    app.asking = None;
    match outcome {
        Outcome::Succeeded => app.advance(ev),
        _ => app.go(Page::Done, ev),
    }
}

/// Ends on the last page before anything started.
pub fn refuse(app: &mut Installer, why: String, ev: &mut Event<'_>) {
    app.install = State::default();
    app.install.tail = why.lines().map(str::to_owned).collect();
    over(app, Outcome::Failed, ev);
}

/// Whether a stop now leaves the disk as it was.
pub fn leaves_disk(app: &Installer) -> bool {
    let said = &app.install.said;
    source_check::copy_cancel(said.source_reuse.as_ref(), said.step)
}

/// Stops the install that goes on. Fisherman runs as root, and stops with its parent.
pub fn cancel(app: &mut Installer, ev: &mut Event<'_>) {
    if !app.install.running || app.install.stopping {
        return;
    }
    app.install.stopping = true;
    if app.daemon && !app.is_demo() {
        let job = || {
            let mut conn = system::daemon(FISHERMAN)?;
            fishermand::cancel(&mut conn).map_err(|e| e.to_string())
        };
        return app.background(ev, job, |_, result, _| {
            if let Err(error) = result {
                eprintln!("the daemon didn't stop: {error}");
            }
        });
    }
    match app.install.process {
        Some(process) => {
            if let Err(error) = hardware::terminate_process_group(process) {
                eprintln!("stopping the install: {error}");
            }
        }
        // Nothing runs yet, or only the demo.
        None => over(app, Outcome::Cancelled, ev),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_log_and_the_tail_do_not_hold_the_key() {
        let key = "mkta-rdcw-nnhu-fnbx-kwnv-oixz-ahhh-uahf";
        let mut state = State::default();
        state.line(&format!(r#"{{"type":"recovery_key","key":"{key}"}}"#));
        state.line(&format!("the key is {key}"));
        assert_eq!(state.said.recovery_key, key);
        assert!(!state.log.contains(key) && !state.tail.concat().contains(key));
        assert!(state.log.contains("the key is"));
    }

    #[test]
    fn the_tail_is_short() {
        let mut state = State::default();
        (0..40).for_each(|i| state.line(&format!("line {i}")));
        assert_eq!(state.tail.len(), TAIL);
        assert_eq!(state.tail.last().unwrap(), "line 39");
    }
}
