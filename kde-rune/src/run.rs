//! The install, with either backend, and what comes after it.

use bootc_shared::offline::InstallLog;
use bootc_shared::progress::{InstallError, Progress};
use bootc_shared::rules::{self, InstallMode, Outcome};
use bootc_shared::{fishermand, hardware, offline, redact, source_check};
use bootc_wizard::run::{self, Batch};
use rune_plasma::Event;
use serde_json::{Value, json};

use crate::i18n::{tr, trf};
use crate::installer::Installer;
use crate::steps::{Slide, Step};

const DAEMON: &str = "io.tunaos.Fisherman";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handover {
    Waiting,
    Starting,
    Started,
    Failed,
}

/// One install, and the state of the pages after it.
pub struct Install {
    /// Counts the runs, for what still comes from an earlier one.
    pub run: u64,
    pub running: bool,
    pub cancelling: bool,
    pub outcome: Option<Outcome>,
    pub code: i32,
    pub progress: Progress,
    /// What the progress page shows. The recovery key is in it, as on its own page.
    pub log: String,
    file: Option<InstallLog>,
    pub log_path: String,
    process: Option<u32>,
    /// The step of the daemon that was last heard of.
    last_step: String,
    /// The code of the failure, and fisherman's own words for it.
    pub reason: String,
    pub message: String,

    /// The question whether to stop is open.
    pub asking: bool,
    pub key_kept: bool,
    pub key_busy: bool,
    pub key_error: Option<String>,
    key_enrolled: bool,
    pub qr_open: bool,
    pub handover: Handover,
    /// The session became the installed system, and nothing restarts.
    pub taken_over: bool,
    pub shutdown_busy: bool,
    pub shutdown_error: Option<String>,
    /// The slide of the tour.
    pub tour: usize,
}

impl Install {
    pub fn new(product: &str) -> Self {
        Self {
            run: 0,
            running: false,
            cancelling: false,
            outcome: None,
            code: 0,
            progress: Progress::new(product),
            log: String::new(),
            file: None,
            log_path: String::new(),
            process: None,
            last_step: String::new(),
            reason: String::new(),
            message: String::new(),
            asking: false,
            key_kept: false,
            key_busy: false,
            key_error: None,
            key_enrolled: false,
            qr_open: false,
            handover: Handover::Waiting,
            taken_over: false,
            shutdown_busy: false,
            shutdown_error: None,
            tour: 0,
        }
    }

    pub fn succeeded(&self) -> bool {
        self.outcome == Some(Outcome::Succeeded)
    }

    pub fn cancelled(&self) -> bool {
        self.outcome == Some(Outcome::Cancelled)
    }

    /// Whether the user must still say that the recovery key is saved.
    pub fn key_pending(&self) -> bool {
        self.succeeded() && !self.progress.recovery_key.is_empty() && !self.key_kept
    }

    /// Adds a line to the page and to the file.
    fn note(&mut self, line: &str) {
        self.show(line);
        self.write(line);
    }

    fn show(&mut self, line: &str) {
        self.log.push_str(line);
        self.log.push('\n');
    }

    fn write(&mut self, line: &str) {
        if let Some(file) = &mut self.file {
            file.append(&format!("{line}\n"), &self.progress.recovery_key);
        }
    }

    /// Takes a line of fisherman.
    pub fn hear(&mut self, line: &str) {
        if let Some(shown) = self.progress.consume(line) {
            self.show(&shown);
        }
        self.write(line);
    }

    /// The log without the recovery key, for a bug report.
    pub fn shared_log(&self) -> String {
        redact::recovery_key(&self.log, &self.progress.recovery_key)
    }

    /// The disk is as it was.
    fn nothing_changed(&mut self) {
        self.progress.error = Some(InstallError {
            disk_changed: Some(false),
            ..InstallError::default()
        });
    }

    pub fn disk_unchanged(&self) -> bool {
        let error = self.progress.error.as_ref();
        error.and_then(|e| e.disk_changed) == Some(false)
    }
}

/// `reason` when it says something. The bare name of a Varlink error says nothing.
pub fn readable(reason: &str) -> &str {
    let name = reason.strip_suffix('.').unwrap_or(reason);
    let mut parts = name.split('.');
    let first = parts.next().unwrap_or_default();
    let is_name = name.contains('.')
        && !first.is_empty()
        && first.bytes().all(|b| b.is_ascii_lowercase())
        && parts.all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_alphanumeric()));
    if is_name { "" } else { reason }
}

/// `text` as a sentence.
fn sentence(text: &str) -> String {
    let mut chars = text.trim().chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    let mut out: String = first.to_uppercase().chain(chars).collect();
    if !out.ends_with(['.', '!', '?', '…']) {
        out.push('.');
    }
    out
}

fn daemon_error(error: fishermand::Error) -> String {
    match error {
        fishermand::Error::Transport(_) => tr("The installer daemon does not answer."),
        error => error.to_string(),
    }
}

/// One call to the daemon, on a connection of its own.
fn call<T>(
    interface: &str,
    ask: impl FnOnce(&mut fishermand::Connection) -> Result<T, fishermand::Error>,
) -> Result<T, String> {
    fishermand::connect(interface)
        .and_then(|mut c| ask(&mut c))
        .map_err(daemon_error)
}

impl Installer {
    /// Installs. Only the button of the confirm page does this.
    pub fn start_install(&mut self, ev: &mut Event<'_>) {
        if self.install.running {
            return;
        }
        let run = self.install.run + 1;
        let tour = self.install.tour;
        self.install = Install {
            run,
            tour,
            ..Install::new(&self.system.brand.name)
        };
        if let Some(folder) = self.log_dir() {
            let header = match self.system.daemon {
                true => "=== install started: fishermand Install ===",
                false => "=== install started, recipe on stdin ===",
            };
            self.install.file = InstallLog::start(&folder, header);
            let path = self.install.file.as_ref().map(|f| f.path());
            self.install.log_path = path.map(|p| p.display().to_string()).unwrap_or_default();
        }
        self.next(ev);
        if let Some(refusal) = self.catalog_problem() {
            self.install.nothing_changed();
            self.install.message.clone_from(&refusal);
            return self.fail(&refusal, ev);
        }
        self.install.note(&tr("Starting installation..."));
        self.install.running = true;
        if self.demo {
            if let Some(handle) = self.handle() {
                run::start_demo(move |batch| {
                    handle.update(move |app, ev| app.take(run, batch, ev));
                });
            }
        } else if self.system.daemon {
            self.install_by_daemon();
        } else if let Err(error) = self.install_by_command() {
            self.fail(&error, ev);
        }
    }

    fn install_by_command(&mut self) -> Result<(), String> {
        let argv = offline::fisherman(offline::Use::Install, self.is_live()).map_err(|e| {
            trf(
                "The installer could not start its install program: %1",
                &[&e],
            )
        })?;
        let recipe = serde_json::to_vec(&self.confirmed_recipe()).map_err(|e| e.to_string())?;
        // A test looks at the recipe and starts nothing.
        let Some(handle) = self.handle() else {
            return Ok(());
        };
        let words = argv[1..].join(" ");
        self.install
            .note(&trf("Running: %1 %2", &[&argv[0], &words]));
        let run = self.install.run;
        let process = run::start(&argv, recipe, move |batch| {
            handle.update(move |app, ev| app.take(run, batch, ev));
        });
        self.install.process = Some(process.map_err(|e| {
            let error = e.to_string();
            trf("Could not start %1: %2", &[&argv[0], &error])
        })?);
        Ok(())
    }

    /// What fisherman said since the last time.
    pub fn take(&mut self, run: u64, batch: Batch, ev: &mut Event<'_>) {
        if run != self.install.run || !self.install.running {
            return;
        }
        for line in &batch.lines {
            self.install.hear(line);
        }
        if let Some(code) = batch.over {
            self.over(code, ev);
        }
    }

    fn over(&mut self, code: Option<i32>, ev: &mut Event<'_>) {
        self.install.process = None;
        let outcome = rules::install_outcome(code, self.install.cancelling);
        let last = match (&outcome, code) {
            (Outcome::Succeeded, _) => tr("✓ Installation complete!"),
            (Outcome::Cancelled, _) => tr("Installation cancelled."),
            (Outcome::Failed, Some(code)) => {
                let code = code.to_string();
                trf("✗ Installation failed (exit code %1)", &[&code])
            }
            (Outcome::Failed, None) => tr("ERROR: the install program stopped unexpectedly."),
        };
        self.install.note(&format!("\n{last}"));
        self.finish(outcome, code.unwrap_or(1), ev);
    }

    fn fail(&mut self, message: &str, ev: &mut Event<'_>) {
        let line = trf("ERROR: %1", &[message]);
        self.install.note(&format!("\n{line}"));
        self.finish(Outcome::Failed, 1, ev);
    }

    fn finish(&mut self, outcome: Outcome, code: i32, ev: &mut Event<'_>) {
        let install = &mut self.install;
        if !install.log_path.is_empty() {
            let line = trf("Log: %1", &[&install.log_path]);
            install.note(&line);
        }
        install.file = None;
        install.running = false;
        install.asking = false;
        install.outcome = Some(outcome);
        install.code = code;
        if self.step == Step::Install {
            self.next(ev);
        }
    }

    /// Stops the install, after the user said so twice.
    pub fn cancel_install(&mut self) {
        if !self.install.running || self.install.cancelling {
            return;
        }
        self.install.cancelling = true;
        self.install.note(&tr("Cancelling installation..."));
        if self.system.daemon && !self.demo {
            // The stream of the install then ends with the word that it was cancelled.
            self.work(
                || call(DAEMON, fishermand::cancel),
                |app, answer, _| {
                    if answer.is_err() {
                        app.install.cancelling = false;
                    }
                },
            );
            return;
        }
        let Some(process) = self.install.process else {
            // The demo has none.
            let run = self.install.run;
            self.later(500, move |app, ev| {
                if run == app.install.run && app.install.running {
                    app.over(Some(130), ev);
                }
            });
            return;
        };
        let _ = hardware::terminate_process_group(process);
        self.later(5000, move |app, _| {
            if app.install.process == Some(process) {
                let group = format!("-{process}");
                let _ = std::process::Command::new("kill")
                    .args(["-KILL", "--", &group])
                    .status();
            }
        });
    }

    // The daemon.

    fn daemon_config(&self) -> Value {
        let mode = match self.keeps_data() {
            true => InstallMode::FreeSpace,
            false => InstallMode::Erase,
        };
        fishermand::daemon_config(&self.recipe, Some(mode))
    }

    fn install_by_daemon(&mut self) {
        let (config, run) = (self.daemon_config(), self.install.run);
        let target = fishermand::configure_params(&self.recipe, self.location);
        let checked = config.clone();
        self.work(
            move || {
                let problems = |reply: Value| {
                    let found = fishermand::daemon_problems(&reply);
                    let lines = found.iter().map(|p| format!("{}: {}", p.field, p.render()));
                    lines.collect::<Vec<_>>().join("\n")
                };
                let answer = call(DAEMON, |c| fishermand::validate(c, checked, false))?;
                let found = problems(answer);
                if !found.is_empty() {
                    return Ok(found);
                }
                call(DAEMON, |c| fishermand::configure_target(c, target)).map(problems)
            },
            move |app, answer: Result<String, String>, ev| {
                if run != app.install.run || !app.install.running {
                    return;
                }
                if app.install.cancelling {
                    return app.end_stream(run, &json!({"event": "cancelled"}), ev);
                }
                let (reason, message) = match answer {
                    Ok(found) if found.is_empty() => return app.stream(config, run),
                    Ok(found) => ("validation_failed", found),
                    Err(error) => (
                        "daemon_unreachable",
                        trf("The installer daemon does not answer: %1", &[&error]),
                    ),
                };
                app.install.reason = reason.into();
                app.fail(&message, ev);
            },
        );
    }

    fn stream(&mut self, config: Value, run: u64) {
        let handle = self.handle();
        self.work(
            move || {
                // Without a window, everything is said at the end.
                let mut said = Vec::new();
                let ended = call(DAEMON, |c| {
                    fishermand::install(c, config, true, |event| {
                        match &handle {
                            Some(handle) => {
                                handle.update(move |app, ev| app.end_stream(run, &event, ev));
                            }
                            None => said.push(event),
                        }
                        true
                    })
                });
                (said, ended.err())
            },
            move |app, (said, error), ev| {
                for event in said {
                    app.end_stream(run, &event, ev);
                }
                if run != app.install.run || !app.install.running {
                    return;
                }
                // It said nothing about the end.
                let error = error.unwrap_or_else(|| tr("The installer daemon does not answer."));
                if app.install.reason.is_empty() {
                    app.install.reason = "daemon_unreachable".into();
                }
                app.fail(&error, ev);
            },
        );
    }

    /// Takes an event of the daemon, which can be the last one.
    pub fn end_stream(&mut self, run: u64, event: &Value, ev: &mut Event<'_>) {
        if run != self.install.run || !self.install.running {
            return;
        }
        let install = &mut self.install;
        if let Some(step) = event["stepId"].as_str().filter(|s| !s.is_empty()) {
            install.last_step = step.into();
        }
        let mut said = String::new();
        let end = fishermand::apply_install_event(&mut install.progress, &mut said, event);
        for line in said.lines() {
            install.note(line);
        }
        let (outcome, code, last) = match end {
            fishermand::Terminal::Continue => return,
            fishermand::Terminal::Complete => {
                (Outcome::Succeeded, 0, tr("✓ Installation complete!"))
            }
            fishermand::Terminal::Cancelled => {
                if ["", "validate_device"].contains(&install.last_step.as_str()) {
                    install.nothing_changed();
                }
                (Outcome::Cancelled, 130, tr("Installation cancelled."))
            }
            fishermand::Terminal::Failed => {
                let text = |key: &str| event[key].as_str().unwrap_or_default();
                install.reason = text("reason").into();
                install.message = sentence(text("message"));
                let last = trf("✗ Installation failed (%1)", &[&install.reason]);
                (Outcome::Failed, 1, last)
            }
        };
        install.note(&format!("\n{last}"));
        self.finish(outcome, code, ev);
        if self.install.succeeded() && self.is_sealed() {
            self.make_recovery_key();
        }
    }

    // The recovery key.

    pub fn make_recovery_key(&mut self) {
        if !self.system.daemon || self.install.key_busy {
            return;
        }
        self.install.key_busy = true;
        self.install.key_error = None;
        let run = self.install.run;
        self.work(
            || call("io.systemd.CryptEnroll", fishermand::make_recovery_key),
            move |app, answer, _| {
                if run != app.install.run {
                    return;
                }
                app.install.key_busy = false;
                match answer {
                    Ok(key) if key.is_empty() => {
                        app.install.key_error = Some(tr("The daemon gave no recovery key."));
                    }
                    Ok(key) => app.install.progress.recovery_key = key,
                    Err(error) => app.install.key_error = Some(error),
                }
            },
        );
    }

    /// Lets the key open the disk, and goes on. Fisherman did the first already when it made it.
    pub fn keep_recovery_key(&mut self, ev: &mut Event<'_>) {
        let install = &mut self.install;
        if install.key_busy || !install.key_kept || install.progress.recovery_key.is_empty() {
            return;
        }
        if !self.system.daemon || install.key_enrolled {
            return self.next(ev);
        }
        install.key_busy = true;
        install.key_error = None;
        let run = install.run;
        let key = install.progress.recovery_key.clone();
        let (node, passphrase) = (
            self.recipe.disk.clone(),
            self.recipe.encryption.passphrase.clone(),
        );
        self.work(
            move || {
                call("io.systemd.CryptEnroll", |c| {
                    fishermand::enroll_recovery(c, &node, &key, &passphrase)
                })
            },
            move |app, answer, ev| {
                if run != app.install.run {
                    return;
                }
                app.install.key_busy = false;
                match answer {
                    Ok(_) => {
                        app.install.key_enrolled = true;
                        app.next(ev);
                    }
                    Err(error) => app.install.key_error = Some(error),
                }
            },
        );
    }

    // The way into the installed system.

    pub fn hand_over(&mut self) {
        let idle = matches!(self.install.handover, Handover::Waiting | Handover::Failed);
        if !self.system.daemon || !self.install.succeeded() || !idle {
            return;
        }
        self.install.handover = Handover::Starting;
        let run = self.install.run;
        self.work(
            || call(DAEMON, |c| fishermand::handoff(c, None)),
            move |app, answer, ev| {
                if run != app.install.run {
                    return;
                }
                let yes = |key: &str| answer.as_ref().is_ok_and(|a| a[key] == true);
                app.install.handover = match yes("started") {
                    true => Handover::Started,
                    false => Handover::Failed,
                };
                app.install.taken_over = yes("started") && yes("sessionKeepsRunning");
                if app.install.taken_over && app.step == Step::Handoff {
                    app.next(ev);
                }
            },
        );
    }

    pub fn restart(&mut self) {
        self.shut_down(true);
    }

    pub fn power_off(&mut self) {
        self.shut_down(false);
    }

    fn shut_down(&mut self, restart: bool) {
        if self.demo || self.install.shutdown_busy {
            return;
        }
        if !self.system.daemon {
            let argv = match restart {
                true => offline::host_command(&["systemctl", "reboot"]),
                false => hardware::poweroff_command(),
            };
            return self.spawn(argv);
        }
        self.install.shutdown_busy = true;
        self.install.shutdown_error = None;
        self.work(
            move || {
                call("io.systemd.Shutdown", |c| match restart {
                    true => fishermand::reboot(c, false),
                    false => fishermand::power_off(c, false),
                })
            },
            |app, answer, _| {
                app.install.shutdown_busy = false;
                app.install.shutdown_error = answer.err();
            },
        );
    }

    pub fn open_network_settings(&mut self) {
        let try_each = "kcmshell6 kcm_networkmanagement || systemsettings kcm_networkmanagement \
                        || nm-connection-editor";
        self.spawn(offline::host_command(&["sh", "-c", try_each]));
    }

    /// Starts a program and doesn't wait for it.
    fn spawn(&mut self, argv: Vec<String>) {
        self.work(
            move || {
                let status = std::process::Command::new(&argv[0])
                    .args(&argv[1..])
                    .status();
                status.err().map(|e| format!("{}: {e}", argv[0]))
            },
            |_, error, _| {
                if let Some(error) = error {
                    eprintln!("could not start {error}");
                }
            },
        );
    }

    /// From the last page back to the choice of the disk.
    pub fn retry(&mut self, ev: &mut Event<'_>) {
        if self.install.running || self.install.succeeded() {
            return;
        }
        let run = self.install.run + 1;
        self.install = Install {
            run,
            ..Install::new(&self.system.brand.name)
        };
        self.go(Step::Disk, Slide::None, ev);
    }

    /// The lines about the copy of this computer's system.
    pub fn reuse_lines(&self) -> Vec<String> {
        let lines = source_check::source_reuse_lines(self.install.progress.source_reuse.as_ref());
        self.said(lines)
    }

    /// What the last page says about the first start.
    pub fn receipt_lines(&self) -> Vec<String> {
        let receipt = self.install.progress.receipt.as_ref();
        if self.system.daemon && receipt.is_none() {
            return Vec::new();
        }
        self.said(source_check::receipt_lines(receipt))
    }

    fn said(&self, lines: Vec<(String, String)>) -> Vec<String> {
        let lines = lines
            .into_iter()
            .map(|(key, value)| self.text_with(&key, &[("value", &value)]));
        lines.filter(|l| !l.is_empty()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_of_an_error_is_no_reason() {
        assert_eq!(readable("io.systemd.Shutdown.Inhibited"), "");
        assert_eq!(readable("The disk is full."), "The disk is full.");
        assert_eq!(readable("no"), "no");
        assert_eq!(sentence(" the disk is gone"), "The disk is gone.");
        assert_eq!(sentence("Why?"), "Why?");
        assert_eq!(sentence(""), "");
    }

    #[test]
    fn the_recovery_key_stays_out_of_what_is_shared() {
        let key = "mkta-rdcw-nnhu-fnbx-kwnv-oixz-ahhh-uahf";
        let mut install = Install::new("Example");
        install.hear(&format!(r#"{{"type":"recovery_key","key":"{key}"}}"#));
        assert_eq!(install.progress.recovery_key, key);
        assert!(install.log.contains(key));
        assert!(!install.shared_log().contains(key));
    }
}
