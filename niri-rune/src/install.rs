//! The install and what follows it: the recovery key and the handoff to the new system.

use std::time::Duration;

use bootc_shared::branding::Branding;
use bootc_shared::fishermand::{self, Terminal};
use bootc_shared::offline::{self, InstallLog};
use bootc_shared::progress::Progress;
use bootc_shared::rules::{self, Outcome};
use bootc_shared::{hardware, plan, progress, redact};
use bootc_wizard::run::{self, Batch};
use qrcodegen::{QrCode, QrCodeEcc};
use rune_dux::rune_desktop::{Event, Handle};
use serde_json::Value;

use crate::app::{Installer, Page};
use crate::host;
use crate::i18n::tr;

/// How far the handoff of the installed system is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Handoff {
    #[default]
    None,
    Pending,
    /// It worked. True when this session goes on in the new system.
    Done(bool),
    Failed,
}

pub struct Install {
    pub progress: Progress,
    /// What the log on the page says.
    pub log: String,
    file: Option<InstallLog>,
    pub outcome: Option<Outcome>,
    pub running: bool,
    /// The process group a cancel ends.
    process: Option<u32>,
    pub cancelled: bool,
    pub key_acknowledged: bool,
    pub key_error: bool,
    pub key_loading: bool,
    pub handoff: Handoff,
}

impl Install {
    pub fn new(brand: &Branding) -> Self {
        Self {
            progress: Progress::new(brand.name.as_str()),
            log: String::new(),
            file: None,
            outcome: None,
            running: false,
            process: None,
            cancelled: false,
            key_acknowledged: false,
            key_error: false,
            key_loading: false,
            handoff: Handoff::None,
        }
    }

    pub fn is_running(&self) -> bool {
        self.running
    }

    pub fn succeeded(&self) -> bool {
        self.outcome == Some(Outcome::Succeeded)
    }

    pub fn key(&self) -> &str {
        &self.progress.recovery_key
    }

    /// Whether the user has the recovery key.
    pub fn key_saved(&self) -> bool {
        !self.key().is_empty() && self.key_acknowledged
    }

    /// Whether a restart would lose a key that the user has not kept.
    pub fn holds_restart(&self) -> bool {
        progress::holds_restart(self.succeeded(), self.key(), self.key_acknowledged)
    }

    pub fn qr(&self) -> Option<QrCode> {
        let key = Some(self.key()).filter(|key| !key.is_empty())?;
        QrCode::encode_text(key, QrCodeEcc::Medium).ok()
    }

    pub fn goes_on(&self) -> bool {
        self.handoff == Handoff::Done(true)
    }

    /// The log as it may leave the window: without the recovery key.
    pub fn public_log(&self) -> String {
        redact::recovery_key(&self.log, self.key())
    }

    fn write(&mut self, text: &str) {
        self.log.push_str(text);
        if let Some(file) = &mut self.file {
            file.append(text, &self.progress.recovery_key);
        }
    }

    /// Takes in a line of fisherman's.
    pub fn line(&mut self, line: &str) {
        if let Some(shown) = self.progress.consume(line) {
            self.write(&format!("{shown}\n"));
        }
    }
}

/// Where the install writes its log.
pub fn log_path() -> String {
    let path = offline::log_dir().join("install.log");
    path.display().to_string()
}

fn heard(batch: Batch, handle: &Handle<Installer>) {
    handle.update(move |app, ev| {
        for line in &batch.lines {
            app.install.line(line);
        }
        if let Some(code) = batch.over {
            app.over(code, ev);
        }
    });
}

/// Runs the daemon's install to its end, and gives `hear` what it says. The error is for when it
/// never came to an end.
pub fn with_daemon(config: Value, hear: impl Fn(Value)) -> Result<(), String> {
    let mut daemon = fishermand::connect("io.tunaos.Fisherman").map_err(|e| e.to_string())?;
    let ended = std::cell::Cell::new(false);
    let result = fishermand::install(&mut daemon, config, true, |event| {
        let kind = event.get("event").and_then(Value::as_str);
        ended.set(matches!(kind, Some("complete" | "cancelled" | "failed")));
        hear(event);
        !ended.get()
    });
    match result {
        _ if ended.get() => Ok(()),
        Ok(()) => Err("the install ended without a result".into()),
        Err(error) => Err(error.to_string()),
    }
}

impl Installer {
    pub fn start_install(&mut self, ev: &mut Event<'_>) {
        if self.pictured || self.install.running {
            return;
        }
        self.install = Install::new(self.brand);
        self.install.running = true;
        self.go(Page::Progress, ev);
        // Tests say themselves what comes of it.
        let Some(handle) = self.handle() else {
            return;
        };
        if crate::is_demo() {
            run::start_demo(move |batch| heard(batch, &handle));
            return;
        }
        let header = match self.daemon() {
            true => "=== install started: fishermand Install ===",
            false => "=== install started, recipe on stdin ===",
        };
        self.install.file = InstallLog::start(&offline::log_dir(), header);
        if self.daemon() {
            let mode = Some(self.install_mode());
            let config = fishermand::daemon_config(&self.daemon_recipe(), mode);
            std::thread::spawn(move || {
                let hear = |event| handle.update(move |app, ev| app.heard_daemon(&event, ev));
                if let Err(error) = with_daemon(config, hear) {
                    handle.update(move |app, ev| {
                        app.install.write(&format!("{error}\n"));
                        app.over(Some(1), ev);
                    });
                }
            });
            return;
        }
        // The disk of the plan: fisherman stops when another one is in its place.
        let recipe = plan::bind(&self.recipe(), self.summary.plan.as_ref());
        let started = host::install_command(self.is_live()).and_then(|argv| {
            let recipe = recipe.to_string().into_bytes();
            run::start(&argv, recipe, move |batch| heard(batch, &handle)).map_err(|e| e.to_string())
        });
        match started {
            Ok(process) => self.install.process = Some(process),
            Err(error) => {
                self.install.write(&format!("{error}\n"));
                self.over(Some(1), ev);
            }
        }
    }

    /// Takes in what the daemon says of the install.
    pub fn heard_daemon(&mut self, event: &Value, ev: &mut Event<'_>) {
        let mut said = String::new();
        let end = fishermand::apply_install_event(&mut self.install.progress, &mut said, event);
        self.install.write(&said);
        match end {
            Terminal::Continue => {}
            Terminal::Complete => self.over(Some(0), ev),
            Terminal::Cancelled => self.over(Some(130), ev),
            Terminal::Failed => self.over(Some(1), ev),
        }
    }

    /// The install has ended with this exit code, or by a signal.
    pub fn over(&mut self, code: Option<i32>, ev: &mut Event<'_>) {
        let install = &mut self.install;
        (install.running, install.process) = (false, None);
        let outcome = rules::install_outcome(code, install.cancelled);
        install.outcome = Some(outcome);
        let code = code.map_or("a signal".into(), |code| code.to_string());
        if let Some(file) = &mut install.file {
            file.append(&format!("=== install exited: {code} ===\n"), "");
        }
        self.overlays.cancel = false;
        if self.daemon() && outcome == Outcome::Succeeded && self.choices.encryption != "none" {
            self.make_key(ev);
        } else {
            self.next(ev);
        }
    }

    pub fn cancel(&mut self, ev: &mut Event<'_>) {
        self.overlays.cancel = false;
        if !self.install.running {
            return;
        }
        self.install.cancelled = true;
        let process = self.install.process;
        let daemon = self.daemon();
        let job = move || match process {
            Some(process) => stop(process),
            None if daemon => {
                if let Ok(mut daemon) = fishermand::connect("io.tunaos.Fisherman") {
                    let _ = fishermand::cancel(&mut daemon);
                }
            }
            None => {}
        };
        self.background(ev, Duration::ZERO, job, |app, (), ev| {
            // Only the demo has nothing to stop.
            if app.install.running && crate::is_demo() {
                app.over(Some(130), ev);
            }
        });
    }

    /// Makes the recovery key, which the daemon does once the install is there, and shows it.
    pub fn make_key(&mut self, ev: &mut Event<'_>) {
        if self.install.key_loading {
            return;
        }
        self.install.key_loading = true;
        self.install.key_error = false;
        let host = self.host.clone();
        let recipe = self.daemon_recipe();
        let job = move || host.recovery_key(&recipe.disk, &recipe.encryption.passphrase);
        self.background(ev, Duration::ZERO, job, |app, key, ev| {
            app.install.key_loading = false;
            app.install.key_error = key.is_err();
            app.install.progress.recovery_key = key.unwrap_or_default();
            if app.page == Page::Progress {
                app.next(ev);
            }
        });
    }

    /// Hands over once, and again only after a failure.
    pub fn hand_over(&mut self, ev: &mut Event<'_>) {
        if !matches!(self.install.handoff, Handoff::None | Handoff::Failed) {
            return;
        }
        self.install.handoff = Handoff::Pending;
        let host = self.host.clone();
        self.background(
            ev,
            Duration::ZERO,
            move || host.handoff(),
            |app, result, _| {
                app.install.handoff = result.map_or(Handoff::Failed, Handoff::Done);
            },
        );
    }

    pub fn handoff_text(&self) -> String {
        match (
            &self.install.handoff,
            self.probe.facts.handoff_mode.as_str(),
        ) {
            (Handoff::Failed, _) => tr(
                "The handoff failed. Restart to boot the installed system, or close and start over.",
            ),
            (Handoff::None | Handoff::Pending, _) => tr("Handing the installed system over…"),
            (_, "migrate") => tr(
                "The live session has become the installed system. Data from this session carries over.",
            ),
            (_, "soft_reboot") => tr(
                "Restart now to boot into the installed copy. Data from this session does not carry over.",
            ),
            _ => tr("Restart now to boot into the installed system."),
        }
    }
}

/// Ends the group of `process`: with a request, and by force when that is not heard.
fn stop(process: u32) {
    let _ = hardware::terminate_process_group(process);
    let group = format!("-{process}");
    let kill = |signal: &str| {
        let kill = std::process::Command::new("kill")
            .args([signal, "--", &group])
            .output();
        kill.is_ok_and(|out| out.status.success())
    };
    for _ in 0..50 {
        std::thread::sleep(Duration::from_millis(100));
        if !kill("-0") {
            return;
        }
    }
    kill("-KILL");
}
