//! The install, from the last check to the way into the new system.

use bootc_shared::fishermand::{self, Error, Terminal};
use bootc_shared::model::Recipe;
use bootc_shared::offline::{self, InstallLog};
use bootc_shared::progress::{InstallError, Progress};
use bootc_shared::rules::{self, InstallMode, Outcome};
use bootc_shared::source_check::{self, Request};
use bootc_shared::validate::{self, Problem};
use bootc_shared::{plan, probe, redact};
use serde_json::{Value, json};

use crate::legacy::{self, Process};
use crate::run::{self, Batch};
use crate::wizard::{Page, Wizard};
use crate::{autoinstall, check, system, words};

/// How much of the log the page shows. The file has all of it.
const SHOWN: usize = 32 * 1024;

/// An install, from its start to its end.
pub struct Run {
    pub(crate) on: bool,
    /// The deprecated command's. The daemon has none.
    process: Option<Process>,
    cancelled: bool,
    /// The daemon began: it said something about this install.
    began: bool,
    /// The daemon had nothing to stop yet. It is asked again as soon as it begins.
    cancel_again: bool,
    /// The daemon said that it can't be stopped any more.
    pub(crate) unstoppable: bool,
    /// It broke off where this session can't install any more: only a restart from the medium
    /// helps.
    pub(crate) needs_medium: bool,
    pub progress: Progress,
    /// The encrypted partition, as the daemon named it. One before fisherman #622 names none.
    luks_node: String,
    /// What the backend said, without the recovery key.
    pub text: String,
    log: Option<InstallLog>,
    /// How it ended.
    pub outcome: Option<Outcome>,
}

impl Default for Run {
    fn default() -> Self {
        Self::new("")
    }
}

impl Run {
    pub(crate) fn new(product: &str) -> Self {
        Self {
            on: false,
            process: None,
            cancelled: false,
            began: false,
            cancel_again: false,
            unstoppable: false,
            needs_medium: false,
            progress: Progress::new(product),
            luks_node: String::new(),
            text: String::new(),
            log: None,
            outcome: None,
        }
    }

    pub fn is_on(&self) -> bool {
        self.on
    }

    pub(crate) fn can_cancel(&self) -> bool {
        self.on && !self.cancelled && !self.unstoppable
    }

    /// Shows a line, and writes it to the log file. The recovery key is only for its own page.
    fn say(&mut self, line: &str) {
        self.note(line);
        self.show(line);
    }

    fn show(&mut self, line: &str) {
        self.text += &redact::recovery_key(line, &self.progress.recovery_key);
        self.text.push('\n');
        if let Some(over) = self.text.len().checked_sub(SHOWN) {
            let end = self.text.bytes().skip(over).position(|b| b == b'\n');
            self.text.drain(..=over + end.unwrap_or(0));
        }
    }

    fn note(&mut self, line: &str) {
        if let Some(log) = &mut self.log {
            log.append(&format!("{line}\n"), &self.progress.recovery_key);
        }
    }

    /// Takes a line of the deprecated command. The file has what it said, and the page what a
    /// person can read.
    pub(crate) fn hear(&mut self, line: &str) {
        let shown = self.progress.consume(line);
        self.note(line);
        if let Some(shown) = shown {
            self.show(&shown);
        }
    }

    /// Whether the disk is another than before. None when nobody knows.
    pub(crate) fn disk_changed(&self) -> Option<bool> {
        let state = &self.progress;
        if let Some(error) = &state.error {
            return error.disk_changed;
        }
        match state.step {
            0 => Some(false),
            // The first step of the daemon only looks. The command's has other ids.
            _ => fishermand::disk_changed_at(&state.step_id),
        }
    }
}

/// For the pictures.
impl Run {
    pub(crate) fn preview_on(&mut self) {
        self.on = true;
    }

    pub(crate) fn preview_failure(&mut self, moved: bool) {
        self.outcome = Some(Outcome::Failed);
        self.needs_medium = moved;
        self.progress.error = Some(InstallError {
            message: "no space left on device".into(),
            code: String::new(),
            field: String::new(),
            disk_changed: Some(true),
            step_id: String::new(),
            cleanup: None,
        });
        // More than the box of the log holds, so that a picture shows that it goes on.
        for step in 1..=12 {
            self.show(&format!("Copying part {step} of 12 of the image"));
        }
        self.show("error: no space left on device");
    }
}

/// The key that unlocks the disk when nothing else does. It is in no log.
#[derive(Default)]
pub struct RecoveryKey {
    pub key: String,
    /// The user says that it is written down.
    pub(crate) noted: bool,
    /// It is being made, or on its way to the disk.
    pub(crate) busy: &'static str,
    pub(crate) problem: &'static str,
}

/// The key of the shared progress fixture, which opens nothing.
pub(crate) const EXAMPLE_KEY: &str = "mkta-rdcw-nnhu-fnbx-kwnv-oixz-ahhh-uahf";

impl RecoveryKey {
    pub(crate) fn is_noted(&self) -> bool {
        self.noted && !self.key.is_empty() && self.busy.is_empty()
    }
}

/// The way into the new system.
#[derive(Default)]
pub struct Handoff {
    /// `migrate`, `soft_reboot` or `reboot`, as the daemon decided. It becomes `reboot` when
    /// that doesn't work.
    pub(crate) mode: String,
    pub(crate) busy: bool,
    pub(crate) problem: &'static str,
    /// The daemon's own way didn't work, so that the computer is restarted without it.
    refused: bool,
}

/// Asks the daemon, and prints a failure: its name says nothing to a person.
fn told<T>(answer: Result<T, Error>) -> Option<T> {
    let answer = answer.inspect_err(|error| eprintln!("the daemon: {error}"));
    answer.ok()
}

/// What the image's bootc says about the recipe. Only a feature that it lacks holds the
/// install: a source that can't be checked doesn't. Blocking.
pub(crate) fn check_source(
    request: &Request,
    probe: impl FnOnce(&[String]) -> Result<String, String>,
) -> Value {
    let args = request.probe_args();
    let output = (!args.is_empty()).then(|| probe(&args).ok()).flatten();
    source_check::check(output.as_deref(), request)
}

impl Wizard {
    // Before.

    /// Checks everything that was chosen, before the install can be started.
    pub(crate) fn check_all(&mut self) {
        self.visit += 1;
        self.refused.clear();
        self.plan = None;
        self.source = None;
        self.checking = false;
        self.drop_stale_reuse();
        self.on_battery = self.is_real() && system::on_battery();
        if self.system.daemon {
            let mut recipe = self.config().for_fisherman();
            if self.passphrase_later() {
                recipe["encryption"]["passphrase"] = json!("");
            }
            recipe["installMode"] = json!(self.mode.daemon_name());
            if !self.system.demo {
                self.checking = true;
                let job = move || told(check::ask_daemon(&recipe, false));
                self.checked(job, |wizard, found| {
                    let problems = found.unwrap_or_default();
                    let say = |p| words::problem(&wizard.system.brand, p);
                    wizard.refused = problems.iter().map(say).collect();
                });
            }
            return;
        }
        let recipe = match self.recipe() {
            Ok(recipe) => recipe,
            Err(refusal) => return self.refused.push(refusal.message()),
        };
        if !self.system.demo {
            self.checking = true;
            let copies = self.reused().is_some();
            let request = Request::from_recipe(&recipe, self.system.facts.is_live);
            // Without such a feature the answer can't hold the install, so nobody waits for it.
            let asks = !request.features.is_empty();
            let unasked = request.clone();
            let job = move || {
                let fragment = copies.then(|| source_check::reuse_fragment(&recipe));
                // No answer is no problem: fisherman checks again when it starts.
                let problems = fragment.and_then(|fragment| {
                    let answer = legacy::check(&fragment);
                    let answer = answer.inspect_err(|error| eprintln!("not checked: {error}"));
                    answer.ok()
                });
                let source = asks.then(|| check_source(&request, probe::run_output));
                (problems.unwrap_or_default(), legacy::plan(&recipe), source)
            };
            // Without a plan the page says less, and the install does its own checks.
            self.checked(job, |wizard, (problems, plan, source)| {
                wizard.refuse_reuse(&problems);
                wizard.plan = plan;
                match source {
                    Some(source) => wizard.take_source(source),
                    None => wizard.look_at_source(unasked),
                }
            });
        }
    }

    fn take_source(&mut self, source: Value) {
        if source_check::blocks_install(&source) {
            let brand = &self.system.brand;
            let why = words::copy(brand, "source_check_blocked", words::SOURCE_BLOCKED);
            self.refused.push(why);
        }
        self.source = Some(source);
    }

    /// Checks the image for the details alone.
    fn look_at_source(&mut self, request: Request) {
        let visit = self.visit;
        let job = move || check_source(&request, probe::run_output);
        self.background(job, move |wizard, source| {
            if wizard.visit == visit {
                wizard.source = Some(source);
            }
        });
    }

    /// Shows why the copy of this computer's system would be refused, which holds Install.
    pub(crate) fn refuse_reuse(&mut self, problems: &[Problem]) {
        let said = |problem| words::problem(&self.system.brand, problem);
        self.reuse_problems = problems.iter().map(said).collect();
    }

    fn checked<T: Send + 'static>(
        &mut self,
        job: impl FnOnce() -> T + Send + 'static,
        then: impl FnOnce(&mut Self, T) + Send + 'static,
    ) {
        let visit = self.visit;
        self.background(job, move |wizard, answer| {
            if wizard.visit == visit {
                wizard.checking = false;
                then(wizard, answer);
            }
        });
    }

    /// Installs a finished recipe without the wizard. One that can't be read leaves the wizard.
    pub fn autoinstall(&mut self, path: &str) {
        let recipe = match autoinstall::read(path, offline::in_flatpak()) {
            Ok(recipe) => recipe,
            Err(why) => return eprintln!("{why}"),
        };
        self.gate = None;
        let encryption = &recipe["encryption"];
        self.encryption = encryption["type"].as_str().unwrap_or("none").into();
        self.set_field(
            "passphrase",
            encryption["passphrase"].as_str().unwrap_or(""),
        );
        self.disk = recipe["disk"].as_str().map(str::to_owned);
        self.mode = InstallMode::Erase;
        let (mut asked, daemon) = (recipe.clone(), self.system.daemon);
        asked["installMode"] = json!(self.mode.daemon_name());
        let checked = recipe.clone();
        let other = daemon && !autoinstall::installs(&recipe, &self.system.facts.live_image);
        let job = move || match daemon {
            _ if other => vec![Problem {
                field: "image".into(),
                code: String::new(),
                message: words::say(words::NOT_THIS_IMAGE),
            }],
            false => autoinstall::problems(&checked),
            // One that can't be asked can't install either, and that says so.
            true => told(check::ask_daemon(&asked, false)).unwrap_or_default(),
        };
        self.background(job, |wizard, problems| {
            wizard.finished = Some(recipe);
            if problems.is_empty() {
                return wizard.show(Page::Progress);
            }
            let say = |p| words::problem(&wizard.system.brand, p);
            let lines: Vec<_> = problems.iter().map(say).collect();
            wizard.run = Run::new(&wizard.system.brand.name);
            wizard.run.on = true;
            wizard.fail(&lines.join("\n"));
        });
    }

    // The install.

    pub(crate) fn start_install(&mut self) {
        if self.run.on {
            return;
        }
        self.run = Run::new(&self.system.brand.name);
        self.run.on = true;
        self.copied = false;
        self.handoff = Handoff::default();
        if self.system.demo {
            return self.start_demo();
        }
        let started = match self.system.daemon {
            true => self.start_daemon(),
            false => self.start_legacy(),
        };
        if let Err(why) = started {
            self.fail(&why);
        }
    }

    fn start_demo(&mut self) {
        match self.remote() {
            Some(remote) => run::start_demo(move |batch| {
                remote(Box::new(move |wizard| wizard.hear(&batch)));
            }),
            None => self.hear(&Batch {
                lines: run::half_way().map(Into::into).collect(),
                elapsed: std::time::Duration::ZERO,
                over: Some(Some(0)),
            }),
        }
    }

    fn start_legacy(&mut self) -> Result<(), String> {
        let remote = self.remote().ok_or("there is no window")?;
        let recipe = match self.finished.clone() {
            Some(recipe) => recipe,
            None => self.recipe().map_err(|refusal| refusal.message())?,
        };
        let header = "=== install started: fisherman (recipe on stdin) ===";
        self.run.log = InstallLog::start(&offline::log_dir(), header);
        let hear = move |batch| remote(Box::new(move |wizard: &mut Self| wizard.hear(&batch)));
        let live = self.system.facts.is_live;
        self.run.process = Some(Process::start(&recipe, self.plan.as_ref(), live, hear)?);
        Ok(())
    }

    fn hear(&mut self, batch: &Batch) {
        for line in &batch.lines {
            self.run.hear(line);
        }
        if let Some(code) = batch.over {
            self.run
                .note(&format!("=== fisherman exited: {code:?} ==="));
            self.end(rules::install_outcome(code, self.run.cancelled));
        }
    }

    fn start_daemon(&mut self) -> Result<(), String> {
        let recipe = match &self.finished {
            Some(recipe) => {
                serde_json::from_value::<Recipe>(recipe.clone()).map_err(|e| e.to_string())?
            }
            None => self.config(),
        };
        let mut target = fishermand::configure_params(&recipe, self.location);
        // Always: the daemon keeps what an earlier attempt said until it hears another answer.
        target["autologin"] = json!(self.autologin && recipe.user.is_some());
        if let Some(access) = self.access.told() {
            target["accessibility"] = access;
        }
        let mut config = fishermand::daemon_config(&recipe, Some(self.mode));
        // There and empty, the daemon takes the passphrase after the install.
        if self.passphrase_later() {
            config["encryption"]["passphrase"] = json!("");
        }
        let Some(remote) = self.remote() else {
            let mut events = Vec::new();
            let lost = ask_to_install(target, config, |event| events.push(event));
            for event in &events {
                self.hear_daemon(event);
            }
            if let Some(why) = lost {
                self.lose_daemon(&why);
            }
            return Ok(());
        };
        let header = "=== install started: fishermand ===";
        self.run.log = InstallLog::start(&offline::log_dir(), header);
        std::thread::spawn(move || {
            let hear = |event| {
                remote(Box::new(move |wizard: &mut Self| {
                    wizard.hear_daemon(&event)
                }))
            };
            if let Some(why) = ask_to_install(target, config, hear) {
                remote(Box::new(move |wizard| wizard.lose_daemon(&why)));
            }
        });
        Ok(())
    }

    pub(crate) fn hear_daemon(&mut self, event: &Value) {
        let mut said = String::new();
        let state = fishermand::apply_install_event(&mut self.run.progress, &mut said, event);
        for line in said.lines() {
            self.run.say(line);
        }
        if state == Terminal::Complete {
            let text = |key: &str| event[key].as_str().unwrap_or("").to_owned();
            self.run.progress.recovery_key = text("recoveryKey");
            self.run.luks_node = text("luksNode");
        }
        let outcome = match state {
            Terminal::Continue => return self.daemon_began(),
            Terminal::Complete => Outcome::Succeeded,
            Terminal::Cancelled => Outcome::Cancelled,
            Terminal::Failed => Outcome::Failed,
        };
        // Each of the two says it. An action that is not known here leaves the usual ways on,
        // which begin at the disk again.
        self.run.needs_medium =
            event["nextAction"] == "restart_medium" || event["reason"] == "migrate_failed";
        // The page can say it in other words.
        let why = event["message"].as_str().unwrap_or("").trim();
        if state == Terminal::Failed && !why.is_empty() {
            self.run.say(why);
        }
        self.run
            .note(&format!("=== fishermand install: {state:?} ==="));
        self.end(outcome);
    }

    fn daemon_began(&mut self) {
        self.run.began = true;
        if std::mem::take(&mut self.run.cancel_again) {
            self.cancel_daemon();
        }
    }

    /// The daemon went away. It may go on writing or not.
    fn lose_daemon(&mut self, why: &str) {
        let step = self.run.progress.step_id.clone();
        self.run.note(&format!("=== {why} ==="));
        // The running system may be half on the disk by now.
        let moves = self.system.facts.handoff_mode == "migrate";
        self.run.needs_medium = moves
            && ![
                "",
                "validate_device",
                "partition",
                "luks",
                "tpm2_enroll",
                "mount",
            ]
            .contains(&step.as_str());
        self.run.show(why);
        // One that answers with an error before the first step refused to begin.
        let answered = fishermand::stream_failure_reason(why) != "daemon_unreachable";
        // The other one may be writing to the disk right now.
        let busy = why.ends_with(".InstallInProgress");
        let refused = answered && step.is_empty() && !busy;
        let message = if busy {
            words::ALREADY_INSTALLING
        } else if refused {
            words::NOT_ACCEPTED
        } else {
            words::NO_ANSWER
        };
        self.run.progress.error = Some(InstallError {
            message: words::say(message),
            code: String::new(),
            field: String::new(),
            disk_changed: if refused {
                Some(false)
            } else if busy {
                None
            } else {
                fishermand::disk_changed_at(&step)
            },
            step_id: step,
            cleanup: None,
        });
        self.end(Outcome::Failed);
    }

    /// Stops the install. The page says how it ended when it did.
    pub(crate) fn cancel_install(&mut self) {
        self.dialog = None;
        if !self.run.can_cancel() {
            return;
        }
        self.run.cancelled = true;
        if self.system.demo {
            return self.end(Outcome::Cancelled);
        }
        if self.system.daemon {
            return self.cancel_daemon();
        }
        if let Some(process) = &self.run.process {
            process.stop();
        }
    }

    fn cancel_daemon(&mut self) {
        let stop = || fishermand::cancel(&mut fishermand::connect("io.tunaos.Fisherman")?);
        // One that began and has nothing to stop is over, and says so itself.
        let began = self.run.began;
        self.background(stop, move |wizard, answer| {
            let error = match answer {
                Ok(answer) => {
                    // It checks the choices before it begins, and until then stops nothing.
                    let early = answer["wasInstalling"] == false && !began;
                    if early && wizard.run.on && wizard.run.cancelled {
                        match wizard.run.began {
                            true => wizard.cancel_daemon(),
                            false => wizard.run.cancel_again = true,
                        }
                    }
                    return;
                }
                Err(error) => error,
            };
            eprintln!("the daemon: {error}");
            // It goes on, and says itself how it ends.
            wizard.run.cancelled = false;
            wizard.run.unstoppable |= matches!(&error, Error::Varlink { name, .. }
                if name.ends_with(".NotCancellable"));
        });
    }

    fn fail(&mut self, why: &str) {
        self.run.say(why);
        self.run.progress.error = Some(InstallError {
            message: why.lines().next().unwrap_or("").into(),
            code: String::new(),
            field: String::new(),
            disk_changed: Some(false),
            step_id: String::new(),
            cleanup: None,
        });
        self.end(Outcome::Failed);
    }

    /// Goes to the page that says how it ended.
    fn end(&mut self, outcome: Outcome) {
        if !self.run.on {
            return;
        }
        self.run.on = false;
        self.run.log = None;
        self.run.process = None;
        self.run.outcome = Some(outcome);
        match outcome {
            Outcome::Succeeded => self.advance(),
            _ => self.show(Page::Done),
        }
    }

    /// What the daemon is asked to put a key on.
    fn encrypted(&self) -> String {
        match self.run.luks_node.as_str() {
            "" => self.disk.clone().unwrap_or_default(),
            node => node.to_owned(),
        }
    }

    // The passphrase that the daemon takes after the install.

    pub(crate) fn save_passphrase(&mut self) {
        if self.system.demo {
            return self.advance();
        }
        self.key.busy = words::SAVING_PASSPHRASE;
        self.key.problem = "";
        let node = self.encrypted();
        let passphrase = self.field("passphrase").to_owned();
        let save = move || {
            let mut conn = fishermand::connect("io.systemd.CryptEnroll")?;
            fishermand::enroll_passphrase(&mut conn, &node, &passphrase)
        };
        self.background(
            move || told(save()),
            |wizard, saved| {
                wizard.key.busy = "";
                match saved {
                    Some(_) => wizard.advance(),
                    None => wizard.key.problem = words::PASSPHRASE_NOT_SAVED,
                }
            },
        );
    }

    // The recovery key.

    /// The install already said the key. An older daemon, or one that got the passphrase after
    /// the install, makes it when it is asked.
    pub(crate) fn make_key(&mut self) {
        self.copied = false;
        self.key = RecoveryKey {
            key: self.run.progress.recovery_key.clone(),
            ..RecoveryKey::default()
        };
        if self.system.demo {
            self.key.key = EXAMPLE_KEY.into();
            return;
        }
        if !self.system.daemon || self.key_is_on_disk() {
            return;
        }
        self.key.busy = words::MAKING_KEY;
        let make = || {
            let mut conn = fishermand::connect("io.systemd.CryptEnroll")?;
            fishermand::make_recovery_key(&mut conn)
        };
        self.background(
            move || told(make()),
            |wizard, key| {
                wizard.key.busy = "";
                match key {
                    Some(key) => wizard.key.key = key,
                    None => wizard.key.problem = words::NO_KEY,
                }
            },
        );
    }

    /// The install made the key that the page shows, and put it on the disk.
    fn key_is_on_disk(&self) -> bool {
        !self.run.progress.recovery_key.is_empty()
    }

    /// Puts a key that was made here on the disk before the page is left.
    pub(crate) fn save_key(&mut self) {
        if !self.system.daemon || self.system.demo || self.key_is_on_disk() {
            return self.advance();
        }
        self.key.busy = words::SAVING_KEY;
        self.key.problem = "";
        let node = self.encrypted();
        let key = self.key.key.clone();
        // Sealed to the TPM alone, the disk has an empty passphrase so far.
        let unlock = match validate::needs_passphrase(&self.encryption) {
            true => self.field("passphrase").to_owned(),
            false => String::new(),
        };
        let save = move || {
            let mut conn = fishermand::connect("io.systemd.CryptEnroll")?;
            fishermand::enroll_recovery(&mut conn, &node, &key, &unlock)
        };
        self.background(
            move || told(save()),
            |wizard, saved| {
                wizard.key.busy = "";
                match saved {
                    Some(_) => wizard.advance(),
                    None => wizard.key.problem = words::KEY_NOT_SAVED,
                }
            },
        );
    }

    // The way into the new system.

    pub(crate) fn enter_done(&mut self) {
        // The key and the secrets are of no use any more. A try again keeps what was typed.
        self.key = RecoveryKey::default();
        if self.run.outcome != Some(Outcome::Succeeded) {
            return;
        }
        for secret in [
            "passphrase",
            "passphrase-again",
            "password",
            "password-again",
        ] {
            self.set_field(secret, "");
        }
        let mode = self.system.facts.handoff_mode.clone();
        if !self.system.daemon || self.system.demo {
            let daemon = self.system.daemon && !mode.is_empty();
            self.handoff.mode = if daemon { mode } else { "reboot".into() };
            return;
        }
        // What the install did, and not what was planned: it copies the medium when it can't
        // move the system, and nothing but a restart helps then.
        self.handoff.mode = mode.clone();
        self.handoff.busy = true;
        let ask = || system::probe_daemon().map(|facts| facts.handoff_mode);
        self.background(ask, move |wizard, said| {
            wizard.handoff.busy = false;
            wizard.handoff.mode = said.unwrap_or(mode);
            // Nothing stops for this one, so nobody has to say when.
            if wizard.handoff.mode == "migrate" {
                wizard.hand_off();
            }
        });
    }

    /// Has the daemon go to the new system in the way the page names. It never chooses: a
    /// restart comes only after a press.
    fn hand_off(&mut self) {
        self.handoff.busy = true;
        self.handoff.problem = "";
        let mode = self.handoff.mode.clone();
        let hand = move || {
            let mut conn = fishermand::connect("io.tunaos.Fisherman")?;
            fishermand::handoff(&mut conn, Some(&mode))
        };
        self.background(
            move || told(hand()),
            |wizard, done| {
                wizard.handoff.busy = false;
                if done.is_some() {
                    return;
                }
                // From now on in the way that always works.
                wizard.handoff.refused = true;
                if wizard.handoff.mode == "reboot" {
                    return wizard.reboot();
                }
                wizard.handoff.mode = "reboot".into();
                wizard.handoff.problem = words::NO_HANDOFF;
            },
        );
    }

    /// The product's store, when it has one that a browser can open.
    pub(crate) fn store(&self) -> Option<&str> {
        let url = self.system.brand.store_url.as_str();
        let web = url.starts_with("https://") || url.starts_with("http://");
        web.then_some(url)
    }

    pub(crate) fn open_store(&mut self) {
        let Some(url) = self.store().map(str::to_owned) else {
            return;
        };
        if !self.is_real() {
            return;
        }
        let open = move || system::succeeds(&["xdg-open", &url]);
        self.background(open, |wizard, opened| wizard.no_browser = !opened);
    }

    pub(crate) fn restart(&mut self) {
        if self.system.demo {
            return;
        }
        let installed = self.run.outcome == Some(Outcome::Succeeded);
        match self.system.daemon && installed && !self.handoff.refused {
            true => self.hand_off(),
            false => self.reboot(),
        }
    }

    fn reboot(&mut self) {
        self.handoff.busy = true;
        self.handoff.problem = "";
        let daemon = self.system.daemon;
        let restart = move || {
            if !daemon {
                return system::succeeds(&["systemctl", "reboot"]);
            }
            let ask = || {
                let mut conn = fishermand::connect("io.systemd.Shutdown")?;
                fishermand::reboot(&mut conn, false)
            };
            // Where it has died, the system still restarts the computer.
            told(ask()).is_some() || restart_without_daemon()
        };
        self.background(restart, |wizard, restarts| {
            wizard.handoff.busy = false;
            if !restarts {
                wizard.handoff.problem = words::NO_RESTART;
            }
        });
    }

    /// What the deprecated command said it will do, for the details.
    pub(crate) fn plan_rows(&self) -> Vec<(String, String)> {
        let brand = self.system.brand.clone();
        plan::rows(self.plan.as_ref(), &move |key, values| {
            let line = words::line(&brand, key);
            values.iter().fold(line, |line, (name, value)| {
                line.replace(&format!("{{{name}}}"), value)
            })
        })
    }
}

#[cfg(not(test))]
fn restart_without_daemon() -> bool {
    system::succeeds(&["systemctl", "reboot"])
}

/// A test must not restart the computer that runs it.
#[cfg(test)]
pub(crate) static RESTARTS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

#[cfg(test)]
fn restart_without_daemon() -> bool {
    RESTARTS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    true
}

/// Has the daemon install, and tells what it says until it is over. Returns why it stopped
/// before that.
fn ask_to_install(target: Value, config: Value, mut hear: impl FnMut(Value)) -> Option<String> {
    let mut over = false;
    let mut refused = None;
    let install = || {
        let mut conn = fishermand::connect("io.tunaos.Fisherman")?;
        let reply = fishermand::configure_target(&mut conn, target)?;
        // It stored nothing then, and would install without these choices.
        let problems = fishermand::daemon_problems(&reply);
        if !problems.is_empty() || reply["configured"] == false {
            let lines: Vec<_> = problems.iter().map(Problem::render).collect();
            refused = Some(format!("ConfigureTarget: {}", lines.join(" ")));
            return Ok(());
        }
        fishermand::install(&mut conn, config, true, |event| {
            let kind = event["event"].as_str().unwrap_or("");
            over |= ["complete", "cancelled", "failed"].contains(&kind);
            hear(event);
            !over
        })
    };
    let result = install();
    if refused.is_some() {
        return refused;
    }
    let why = result.err().map(|error| error.to_string());
    (!over).then(|| why.unwrap_or_else(|| "lost the daemon".into()))
}
