//! The install itself, on either backend, and what comes after it.

use bootc_shared::rules::{Outcome, install_outcome};
use bootc_shared::{fishermand, hardware, offline, plan, progress, redact};
use bootc_wizard::run::{self, Batch};
use rune_libcosmic::prelude::*;
use serde_json::Value;

use crate::app::{DAEMON, Installer, Question, on_daemon};
use crate::page::Page;

impl Installer {
    pub fn start_install(&mut self) {
        if self.preview || self.installing || !self.may_install() {
            return;
        }
        self.page = Page::Installing;
        self.question = None;
        self.installing = true;
        self.install_cancelled = false;
        self.cancel_confirmed = false;
        self.daemon_failure = None;
        self.progress.reset();
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let batch = move |batch: Batch| handle.update(|app, _| app.hear(batch));
        if self.demo {
            return run::start_demo(batch);
        }
        let how = match self.daemon {
            true => "fishermand Install",
            false => "recipe on stdin",
        };
        let header = format!("=== install started, {how} ===");
        self.log_file = offline::InstallLog::start(&self.log_dir, &header);
        if self.daemon {
            return self.start_on_daemon();
        }
        // The plan names the disk by more than its path, so that no other one is erased.
        let recipe = plan::bind(&self.install_recipe(), self.plan.as_ref());
        let started = offline::fisherman(offline::Use::Install, self.live_image.is_some())
            .and_then(|argv| {
                let recipe = serde_json::to_vec(&recipe).map_err(|e| e.to_string())?;
                run::start(&argv, recipe, batch).map_err(|e| e.to_string())
            });
        match started {
            Ok(pid) => self.pid = Some(pid),
            Err(error) => self.finish(Err(format!("Failed to run fisherman: {error}"))),
        }
    }

    /// Takes in what fisherman said.
    pub fn hear(&mut self, batch: Batch) {
        for line in batch.lines {
            if let Some(shown) = self.progress.consume(&line) {
                self.write_log(&format!("{shown}\n"));
            }
        }
        if let Some(code) = batch.over {
            self.pid = None;
            self.finish(Ok(code));
        }
    }

    fn start_on_daemon(&self) {
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let config = fishermand::daemon_config(&self.recipe, Some(self.install_mode()));
        let target = fishermand::configure_params(&self.recipe, self.location_services);
        let has_target = target.as_object().is_some_and(|t| !t.is_empty());
        std::thread::spawn(move || {
            // What is wrong with the account or the region shows before a disk is touched.
            let configured = match has_target {
                true => on_daemon(DAEMON, |c| fishermand::configure_target(c, target)),
                false => Ok(Value::Null),
            };
            let ended = configured
                .map_err(|e| format!("ConfigureTarget failed: {e}"))
                .and_then(|reply| match fishermand::daemon_problems(&reply).first() {
                    Some(problem) => Err(format!("ConfigureTarget: {}", problem.code)),
                    None => Ok(()),
                })
                .and_then(|()| {
                    let hear = |event| {
                        handle.update(move |app, _| app.hear_daemon(&event));
                        true
                    };
                    on_daemon(DAEMON, |c| fishermand::install(c, config, true, hear))
                });
            if let Err(error) = ended {
                handle.update(move |app, _| {
                    // An event can have ended it already.
                    if app.installing {
                        let reason = fishermand::stream_failure_reason(&error);
                        app.daemon_failure = Some(reason.to_owned());
                        app.finish(Err(error));
                    }
                });
            }
        });
    }

    /// Takes in an event of the daemon's install.
    pub fn hear_daemon(&mut self, event: &Value) {
        let mut lines = String::new();
        let end = fishermand::apply_install_event(&mut self.progress, &mut lines, event);
        self.write_log(&lines);
        match end {
            fishermand::Terminal::Continue => {}
            fishermand::Terminal::Complete => self.finish(Ok(Some(0))),
            fishermand::Terminal::Cancelled => {
                self.cancel_confirmed = true;
                self.finish(Ok(Some(130)));
            }
            fishermand::Terminal::Failed => {
                let error = self.progress.error.as_ref();
                let reason = error.map_or("install failed".into(), |e| e.code.clone());
                self.daemon_failure = Some(reason.clone());
                self.finish(Err(reason));
            }
        }
    }

    /// The install is over: with an exit code, none for a signal, or because it couldn't run.
    pub fn finish(&mut self, result: Result<Option<i32>, String>) {
        self.installing = false;
        if self.question == Some(Question::Cancel) {
            self.question = None;
        }
        let outcome = match &result {
            Ok(code) => install_outcome(*code, self.cancel_confirmed),
            Err(_) => Outcome::Failed,
        };
        self.install_ok = outcome == Outcome::Succeeded;
        self.install_cancelled = outcome == Outcome::Cancelled;
        self.write_log(&match result {
            Ok(Some(code)) => format!("\n=== fisherman exited with code {code} ===\n"),
            Ok(None) => "\n=== fisherman exited with a signal ===\n".into(),
            Err(error) => format!("\n=== Error: {error} ===\n"),
        });
        self.open(if self.has_recovery_key() {
            Page::RecoveryKey
        } else if self.install_ok {
            Page::Handoff
        } else {
            Page::Done
        });
    }

    /// Adds whole lines to the log on screen and to its file, which doesn't get the recovery key.
    pub fn write_log(&mut self, text: &str) {
        self.log.push_str(text);
        if let Some(file) = &mut self.log_file {
            file.append(text, &self.progress.recovery_key);
        }
    }

    pub fn copy_log(&self, ev: &mut Event<'_>) {
        let log = redact::recovery_key(&self.log, &self.progress.recovery_key);
        ev.tx.copy(log);
    }

    pub fn request_cancel(&mut self) {
        if self.installing && !self.cancel_confirmed {
            self.question = Some(Question::Cancel);
        }
    }

    pub fn cancel_install(&mut self) {
        self.question = None;
        if !self.installing {
            return;
        }
        if self.daemon {
            self.cancel_confirmed = true;
            return self.ask(
                || on_daemon(DAEMON, fishermand::cancel),
                |app, told| {
                    if let Err(error) = told {
                        app.cancel_confirmed = false;
                        app.write_log(&format!("\n=== Cancel failed: {error} ===\n"));
                    }
                },
            );
        }
        // Fisherman cleans up after its wrapper is gone, and then the last batch comes.
        if let Some(pid) = self.pid {
            self.cancel_confirmed = hardware::terminate_process_group(pid).is_ok();
        }
    }

    /// Back to the confirm page after an install that didn't work, with the choices kept.
    pub fn try_again(&mut self) {
        if self.installing || self.install_ok || self.page != Page::Done {
            return;
        }
        self.install_cancelled = false;
        self.cancel_confirmed = false;
        self.daemon_failure = None;
        self.progress.reset();
        self.open(Page::Confirm);
    }

    // ---------------------------------------------------- the recovery key

    /// Fisherman says its key while it installs. The daemon makes one when the page opens.
    pub fn has_recovery_key(&self) -> bool {
        !self.installing
            && self.install_ok
            && self.recipe.encryption.enc_type != "none"
            && (self.daemon || !self.progress.recovery_key.is_empty())
    }

    /// The key is not saved yet, as far as the person said.
    pub fn holds_restart(&self) -> bool {
        progress::holds_restart(
            self.install_ok,
            &self.progress.recovery_key,
            self.recovery_ack,
        )
    }

    pub fn make_recovery_key(&mut self) {
        if !self.daemon || self.preview {
            return;
        }
        self.recovery_error = None;
        self.ask(
            || on_daemon("io.systemd.CryptEnroll", fishermand::make_recovery_key),
            |app, made| match made {
                Ok(key) => app.progress.recovery_key = key,
                Err(error) => app.recovery_error = Some(error),
            },
        );
    }

    /// Goes on from the recovery key. The daemon's opens the disk only from here on.
    pub fn recovery_done(&mut self) {
        if !self.daemon {
            return self.next();
        }
        if self.recovery_enrolling {
            return;
        }
        let key = self.progress.recovery_key.clone();
        if key.is_empty() {
            return self.make_recovery_key();
        }
        self.recovery_enrolling = true;
        self.recovery_error = None;
        let disk = self.recipe.disk.clone();
        let passphrase = self.recipe.encryption.passphrase.clone();
        self.ask(
            move || {
                on_daemon("io.systemd.CryptEnroll", |c| {
                    fishermand::enroll_recovery(c, &disk, &key, &passphrase).map(|_| ())
                })
            },
            |app, enrolled| {
                app.recovery_enrolling = false;
                match enrolled {
                    Ok(()) => app.next(),
                    Err(error) => app.recovery_error = Some(error),
                }
            },
        );
    }

    // ------------------------------------------------- leaving the installer

    pub fn hand_off(&mut self) {
        if !self.daemon {
            return self.restart();
        }
        if self.handoff_calling {
            return;
        }
        self.handoff_calling = true;
        self.handoff_error = None;
        self.ask(
            || on_daemon(DAEMON, |c| fishermand::handoff(c, None)),
            |app, done| {
                app.handoff_calling = false;
                match done {
                    Ok(_) => app.next(),
                    Err(error) => app.handoff_error = Some(error),
                }
            },
        );
    }

    pub fn restart(&mut self) {
        match self.daemon {
            true => self.shut_down(fishermand::reboot),
            false => self.on_host(&offline::host_command(&["systemctl", "reboot"])),
        }
    }

    pub fn power_off(&mut self) {
        match self.daemon {
            true => self.shut_down(fishermand::power_off),
            false => self.on_host(&hardware::poweroff_command()),
        }
    }

    fn shut_down(
        &self,
        how: fn(&mut fishermand::Connection, bool) -> Result<(), fishermand::Error>,
    ) {
        self.ask(
            move || on_daemon("io.systemd.Shutdown", |c| how(c, false)),
            |app, done| {
                if let Err(error) = done {
                    app.write_log(&format!("\n=== Shutdown failed: {error} ===\n"));
                }
            },
        );
    }
}
