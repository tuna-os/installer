//! Runs the install: fisherman with the recipe on its standard input, the daemon, or a
//! transcript that installs nothing.

use bootc_shared::fishermand::{self, Terminal};
use bootc_shared::model::Recipe;
use bootc_shared::offline::{self, InstallLog, Use};
use bootc_shared::progress::InstallError;
use bootc_shared::rules::Outcome;
use bootc_shared::{hardware, progress, redact, rules};
use bootc_wizard::run;
use rune_xfce::Event;
use serde_json::{Value, json};

use crate::app::Installer;
use crate::i18n::tr;
use crate::pages::Page;
use crate::pages::end::Ended;

/// The lines that a failed install shows.
const TAIL: usize = 15;

/// An install, from its start to its end.
pub struct Run {
    on: bool,
    /// Fisherman's process, the leader of its group. The daemon has none.
    pid: Option<u32>,
    /// The user stopped it.
    cancelled: bool,
    pub progress: progress::Progress,
    /// What the page shows of it.
    pub text: String,
    tail: Vec<String>,
    log: Option<InstallLog>,
}

impl Default for Run {
    fn default() -> Self {
        Self {
            on: false,
            pid: None,
            cancelled: false,
            progress: progress::Progress::new(""),
            text: String::new(),
            tail: Vec::new(),
            log: None,
        }
    }
}

impl Run {
    pub fn new(product: &str) -> Self {
        Self {
            progress: progress::Progress::new(product),
            ..Self::default()
        }
    }

    pub fn is_on(&self) -> bool {
        self.on
    }

    /// Whether so far only this computer's system was copied, which the disk doesn't notice.
    pub fn only_copies(&self) -> bool {
        let state = &self.progress;
        bootc_shared::source_check::copy_cancel(state.source_reuse.as_ref(), state.step)
    }

    /// Shows a line and keeps it. The recovery key is only for its own page.
    fn say(&mut self, line: &str) {
        let line = redact::recovery_key(line, &self.progress.recovery_key);
        self.text.push_str(&line);
        self.text.push('\n');
        self.tail.push(line);
        let old = self.tail.len().saturating_sub(TAIL);
        self.tail.drain(..old);
    }

    /// Takes a line of fisherman's output.
    pub fn hear(&mut self, line: &str) {
        let shown = self.progress.consume(line);
        self.note(line);
        if let Some(shown) = shown {
            self.say(&shown);
        }
    }

    /// Writes a line to the log file, without the recovery key.
    fn note(&mut self, line: &str) {
        if let Some(log) = &mut self.log {
            log.append(&format!("{line}\n"), &self.progress.recovery_key);
        }
    }

    fn open_log(&mut self, header: &str) {
        self.log = InstallLog::start(&offline::log_dir(), header);
    }
}

/// Starts the install of what was chosen, or of `finished`, a recipe that was given.
pub fn start(app: &mut Installer, finished: Option<Value>, ev: &mut Event<'_>) {
    if app.run.on {
        return;
    }
    app.run = Run {
        on: true,
        ..Run::new(app.system.product())
    };
    app.fill = 0.0;
    if app.system.demo {
        return demo(app, ev);
    }
    let recipe = match finished.map_or_else(|| app.install_recipe(), Ok) {
        Ok(recipe) => recipe,
        Err(why) => return fail(app, &why, ev),
    };
    let started = match app.system.daemon {
        true => start_daemon(app, recipe, ev),
        false => start_fisherman(app, &recipe),
    };
    if let Err(why) = started {
        fail(app, &why, ev);
    }
}

fn demo(app: &mut Installer, ev: &mut Event<'_>) {
    match app.handle() {
        Some(handle) => run::start_demo(move |batch| {
            handle.update(move |app: &mut Installer, ev| hear(app, batch, ev));
        }),
        // A test has no time to wait.
        None => {
            for line in run::half_way() {
                app.run.hear(line);
            }
            end(app, Outcome::Succeeded, ev);
        }
    }
}

fn start_fisherman(app: &mut Installer, recipe: &Value) -> Result<(), String> {
    let handle = app.handle().ok_or("there is no window")?;
    let argv = offline::fisherman(Use::Install, app.system.facts.is_live)?;
    let command = argv.join(" ");
    app.run.open_log(&format!(
        "=== install started: {command} (recipe on stdin) ==="
    ));
    let batch = move |batch| {
        handle.update(move |app: &mut Installer, ev| hear(app, batch, ev));
    };
    let recipe = recipe.to_string().into_bytes();
    let pid = run::start(&argv, recipe, batch).map_err(|e| format!("{}: {e}", argv[0]))?;
    app.run.pid = Some(pid);
    Ok(())
}

fn hear(app: &mut Installer, batch: run::Batch, ev: &mut Event<'_>) {
    for line in &batch.lines {
        app.run.hear(line);
    }
    moved(app);
    if let Some(code) = batch.over {
        let status = code.map_or("a signal".to_owned(), |code| format!("status {code}"));
        app.run.note(&format!("=== fisherman exited: {status} ==="));
        end(app, rules::install_outcome(code, app.run.cancelled), ev);
    }
}

/// Moves the line at the top as far as the bar.
fn moved(app: &mut Installer) {
    app.fill = app.run.progress.fraction;
}

fn start_daemon(app: &mut Installer, recipe: Value, ev: &mut Event<'_>) -> Result<(), String> {
    let recipe: Recipe = serde_json::from_value(recipe).map_err(|e| e.to_string())?;
    let mut target = fishermand::configure_params(&recipe, app.regions.location);
    if app.account.autologin {
        target["autologin"] = json!(true);
    }
    let config = fishermand::daemon_config(&recipe, Some(app.mode));
    let Some(handle) = app.handle() else {
        let mut events = Vec::new();
        let lost = ask_to_install(target, config, |event| events.push(event));
        for event in &events {
            hear_daemon(app, event, ev);
        }
        if let Some(why) = lost {
            lose_daemon(app, &why, ev);
        }
        return Ok(());
    };
    app.run.open_log("=== install started: fishermand ===");
    std::thread::spawn(move || {
        let lost = ask_to_install(target, config, |event| {
            handle.update(move |app: &mut Installer, ev| hear_daemon(app, &event, ev));
        });
        if let Some(why) = lost {
            handle.update(move |app: &mut Installer, ev| lose_daemon(app, &why, ev));
        }
    });
    Ok(())
}

/// Has the daemon install and tells what it says until it is over. Returns why it stopped
/// before that.
fn ask_to_install(target: Value, config: Value, mut hear: impl FnMut(Value)) -> Option<String> {
    let mut over = false;
    let install = || {
        let mut conn = fishermand::connect("io.tunaos.Fisherman")?;
        fishermand::configure_target(&mut conn, target)?;
        fishermand::install(&mut conn, config, true, |event| {
            let kind = event["event"].as_str().unwrap_or("");
            over |= ["complete", "cancelled", "failed"].contains(&kind);
            hear(event);
            !over
        })
    };
    let result = install();
    let why = result.err().map(|error| error.to_string());
    (!over).then(|| why.unwrap_or_else(|| "lost the daemon".into()))
}

/// The daemon went away. It may go on writing or not.
fn lose_daemon(app: &mut Installer, why: &str, ev: &mut Event<'_>) {
    let step = app.run.progress.step_id.clone();
    app.run.progress.error = Some(InstallError {
        message: fishermand::stream_failure_reason(why).to_owned(),
        code: "daemon_unreachable".into(),
        field: String::new(),
        disk_changed: fishermand::disk_changed_at(&step),
        step_id: step,
        cleanup: None,
    });
    end(app, Outcome::Failed, ev);
}

fn hear_daemon(app: &mut Installer, event: &Value, ev: &mut Event<'_>) {
    let mut said = String::new();
    let state = fishermand::apply_install_event(&mut app.run.progress, &mut said, event);
    for line in said.lines() {
        app.run.note(line);
        app.run.say(line);
    }
    moved(app);
    let outcome = match state {
        Terminal::Continue => return,
        Terminal::Complete => Outcome::Succeeded,
        Terminal::Cancelled => Outcome::Cancelled,
        Terminal::Failed => Outcome::Failed,
    };
    app.run
        .note(&format!("=== fishermand install: {state:?} ==="));
    end(app, outcome, ev);
}

/// Stops the install. How it ended is said when it did.
pub fn cancel(app: &mut Installer, ev: &mut Event<'_>) {
    if !app.run.on {
        return;
    }
    app.run.cancelled = true;
    if app.system.demo {
        return end(app, Outcome::Cancelled, ev);
    }
    if app.system.daemon {
        let stop = || fishermand::cancel(&mut fishermand::connect("io.tunaos.Fisherman")?);
        return app.ask_daemon(ev, stop, |_, _, _| {});
    }
    if let Some(pid) = app.run.pid
        && let Err(error) = hardware::terminate_process_group(pid)
    {
        eprintln!("fisherman can't be stopped: {error}");
    }
}

fn fail(app: &mut Installer, why: &str, ev: &mut Event<'_>) {
    app.run.say(why);
    end(app, Outcome::Failed, ev);
}

/// Goes to the page that says how it ended.
fn end(app: &mut Installer, outcome: Outcome, ev: &mut Event<'_>) {
    if !app.run.on {
        return;
    }
    app.run.on = false;
    app.run.log = None;
    app.dialog = None;
    app.ended = Some(Ended {
        outcome,
        tail: app.run.tail.join("\n"),
        problem: String::new(),
    });
    if outcome == Outcome::Succeeded {
        app.fill = 1.0;
        app.advance(ev);
    } else {
        app.show(Page::Done, ev);
    }
}

/// Ends with a failure before anything was started.
pub fn refuse(app: &mut Installer, why: &str, ev: &mut Event<'_>) {
    app.run = Run {
        on: true,
        ..Run::default()
    };
    let why = match why {
        "" => tr("The installer did not accept these settings."),
        why => why.to_owned(),
    };
    for line in why.lines() {
        app.run.say(line);
    }
    end(app, Outcome::Failed, ev);
}
