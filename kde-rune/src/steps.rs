//! The pages in their order, and the way from one to the next.

use bootc_shared::rules::ERASE_COUNTDOWN_SECONDS;
use rune_plasma::Event;

use crate::i18n::tr;
use crate::installer::{Installer, Network, Region};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Requirements,
    TryOrInstall,
    Language,
    Keyboard,
    Timezone,
    Network,
    Prerelease,
    Eula,
    Rst,
    Disk,
    WipeOrFree,
    Encryption,
    Account,
    Confirm,
    Install,
    RecoveryKey,
    Handoff,
    Done,
}

use Step::*;

/// From where a page comes in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slide {
    None,
    Left,
    Right,
}

impl Step {
    pub const ALL: [Step; 18] = [
        Requirements,
        TryOrInstall,
        Language,
        Keyboard,
        Timezone,
        Network,
        Prerelease,
        Eula,
        Rst,
        Disk,
        WipeOrFree,
        Encryption,
        Account,
        Confirm,
        Install,
        RecoveryKey,
        Handoff,
        Done,
    ];

    /// The id of `shared/flow`.
    pub fn id(self) -> &'static str {
        match self {
            Requirements => "requirements",
            TryOrInstall => "try-or-install",
            Language => "language",
            Keyboard => "keyboard",
            Timezone => "timezone",
            Network => "network",
            Prerelease => "prerelease",
            Eula => "eula",
            Rst => "rst",
            Disk => "disk",
            WipeOrFree => "wipe-or-free",
            Encryption => "encryption",
            Account => "account",
            Confirm => "confirm",
            Install => "install",
            RecoveryKey => "recovery-key",
            Handoff => "handoff",
            Done => "done",
        }
    }

    pub fn name(self) -> String {
        match self {
            Requirements => tr("Requirements"),
            TryOrInstall => tr("Try or Install"),
            Language => tr("Language"),
            Keyboard => tr("Keyboard Layout"),
            Timezone => tr("Time Zone"),
            Network => tr("Network"),
            Prerelease => tr("Disclaimer"),
            Eula => tr("Terms of Use"),
            Rst => tr("Intel RST"),
            Disk => tr("Target Disk"),
            WipeOrFree => tr("Existing Data"),
            Encryption => tr("Disk Encryption"),
            Account => tr("User Account"),
            Confirm => tr("Confirm Installation"),
            Install => tr("Installing"),
            RecoveryKey => tr("Recovery Key"),
            Handoff => tr("Handoff"),
            Done => tr("Finished"),
        }
    }

    /// Whether the page has its own big title, and the header only the small line.
    pub fn is_hero(self) -> bool {
        matches!(
            self,
            Requirements | TryOrInstall | Network | RecoveryKey | Handoff | Done
        )
    }

    pub fn region(self) -> Option<Region> {
        match self {
            Language => Some(Region::Language),
            Keyboard => Some(Region::Keyboard),
            Timezone => Some(Region::Timezone),
            _ => None,
        }
    }

    fn at(self) -> usize {
        self as usize
    }
}

impl Installer {
    pub fn is_skipped(&self, step: Step) -> bool {
        let system = &self.system;
        let facts = &system.machine.facts;
        match step {
            Requirements => facts.unmet.is_empty() && !self.is_unreachable(),
            Network => !self.needs_network(),
            Prerelease => system.prerelease.is_none(),
            Eula => system.eula.is_none(),
            Rst => !facts.intel_rst,
            WipeOrFree => !self.disk_has_data(),
            Encryption => system.daemon && facts.tpm_usable,
            Account => !self.needs_account(),
            RecoveryKey => {
                let key = !self.install.progress.recovery_key.is_empty();
                !self.install.succeeded() || !(key || self.is_sealed())
            }
            Handoff => !self.install.succeeded() || !system.daemon,
            _ => false,
        }
    }

    /// Whether the daemon encrypts the disk, and then makes the recovery key.
    pub fn is_sealed(&self) -> bool {
        self.system.daemon && self.recipe.encryption.enc_type != "none"
    }

    /// Whether the daemon that should install didn't answer.
    pub fn is_unreachable(&self) -> bool {
        self.system.daemon && !self.system.machine.error.is_empty()
    }

    pub fn first_step(&self) -> Step {
        let mut steps = Step::ALL.into_iter();
        steps.find(|s| !self.is_skipped(*s)).unwrap_or(Done)
    }

    /// The place of this page among the ones that are shown, and how many those are.
    pub fn counted(&self) -> (usize, usize) {
        let now = self.step;
        let shown = Step::ALL.into_iter().filter(|s| {
            // These two only show once the install worked, but are certain before it.
            let later = match s {
                RecoveryKey => self.is_sealed(),
                Handoff => self.system.daemon,
                _ => false,
            };
            let later = later && s.at() > now.at() && now.at() <= Install.at();
            *s == now || later || !self.is_skipped(*s)
        });
        let shown: Vec<_> = shown.collect();
        let at = shown.iter().position(|s| *s == now).unwrap_or(0);
        (at + 1, shown.len())
    }

    /// Whether Next works, if the page has it.
    pub fn may_leave(&self) -> bool {
        let system = &self.system;
        match self.step {
            Requirements => {
                let enough = system.machine.facts.unmet.is_empty();
                !self.is_fatal() && (enough || self.continue_anyway)
            }
            Language | Keyboard | Timezone => self.region_problem().is_none(),
            Network => self.network != Network::Offline,
            Eula => matches!(system.eula, Some(Some(_))) && self.eula_accepted,
            Disk => {
                let image =
                    system.catalog.leaves.is_empty() || self.is_live() || self.leaf.is_some();
                !self.recipe.disk.is_empty() && image && self.filesystem_problem().is_none()
            }
            Encryption => {
                let needed =
                    bootc_shared::validate::needs_passphrase(&self.recipe.encryption.enc_type);
                self.problem("encryption").is_none()
                    && (!needed || self.recipe.encryption.passphrase == self.passphrase.again)
            }
            Account => {
                !self.needs_account() || {
                    let typed = &self.account;
                    !typed.username.is_empty()
                        && self.problem("user.username").is_none()
                        && !typed.password.is_empty()
                        && typed.password == typed.again
                }
            }
            Confirm => {
                let account = !self.needs_account()
                    || (!self.account.username.is_empty()
                        && self.problem("user.username").is_none());
                let network = self.network == Network::Offline && self.needs_network();
                !self.held
                    && !self.recipe.disk.is_empty()
                    && self.problem("hostname").is_none()
                    && self.region_problem().is_none()
                    && account
                    && !network
                    && !self.source_blocked()
                    && self.reuse_problem().is_none()
                    && self.catalog_problem().is_none()
            }
            TryOrInstall | Prerelease | Rst | Done => true,
            WipeOrFree | Install | RecoveryKey | Handoff => false,
        }
    }

    /// Whether this computer lacks something that nobody can do without.
    pub fn is_fatal(&self) -> bool {
        let unmet = &self.system.machine.facts.unmet;
        self.is_unreachable() || unmet.iter().any(|u| u != "ram" && u != "cpu")
    }

    pub fn has_back(&self) -> bool {
        self.step != self.first_step()
            && !matches!(self.step, Install | RecoveryKey | Handoff | Done)
    }

    pub fn has_next(&self) -> bool {
        !matches!(
            self.step,
            Install | TryOrInstall | WipeOrFree | RecoveryKey | Handoff
        )
    }

    pub fn next(&mut self, ev: &mut Event<'_>) {
        let rest = &Step::ALL[self.step.at() + 1..];
        if let Some(to) = rest.iter().find(|s| !self.is_skipped(**s)) {
            self.walk(*to, ev);
        }
    }

    pub fn back(&mut self, ev: &mut Event<'_>) {
        let before = &Step::ALL[..self.step.at()];
        if let Some(to) = before.iter().rfind(|s| !self.is_skipped(**s)) {
            self.walk(*to, ev);
        }
    }

    /// Goes to the page next door with a slide, and to one further off at once.
    fn walk(&mut self, to: Step, ev: &mut Event<'_>) {
        let slide = match to.at() as i32 - self.step.at() as i32 {
            1 => Slide::Right,
            -1 => Slide::Left,
            _ => Slide::None,
        };
        self.go(to, slide, ev);
    }

    pub fn go(&mut self, to: Step, slide: Slide, ev: &mut Event<'_>) {
        self.slide = slide;
        self.step = to;
        self.enter(to, ev);
    }

    pub fn enter(&mut self, step: Step, ev: &mut Event<'_>) {
        self.visit += 1;
        let visit = self.visit;
        match step {
            Network => self.check_network(),
            Disk => self.read_machine(),
            WipeOrFree => {
                self.countdown = match self.must_erase() {
                    true => ERASE_COUNTDOWN_SECONDS,
                    false => 0,
                };
                self.count_down(visit);
            }
            Confirm => {
                self.held = true;
                self.later(600, move |app, _| app.held &= visit != app.visit);
                self.confirm();
            }
            _ => {}
        }
        if let Some(region) = step.region() {
            self.show_current(region, ev);
        }
        let first = self.first_control();
        // The Qt pictures show the keyboard's place only in these.
        if !self.pictured || ["search", "fullname", "eula-accept"].contains(&first) {
            ev.focus(first);
        }
    }

    fn count_down(&mut self, visit: u64) {
        if self.countdown == 0 {
            return;
        }
        self.later(1000, move |app, _| {
            if visit == app.visit {
                app.countdown -= 1;
                app.count_down(visit);
            }
        });
    }

    /// The key of the control that gets the keyboard on this page.
    fn first_control(&self) -> &'static str {
        match self.step {
            Requirements if self.is_fatal() => "power-off",
            Requirements => "continue-anyway",
            TryOrInstall if self.is_live() => "try",
            TryOrInstall => "install-now",
            Language | Keyboard | Timezone => "search",
            Network => "network-settings",
            Eula if matches!(self.system.eula, Some(Some(_))) => "eula-accept",
            Eula | Rst => "power-off",
            WipeOrFree if self.must_erase() => "erase",
            WipeOrFree => "free-space",
            Account => "fullname",
            Handoff => "not-now",
            RecoveryKey => "recovery-copy",
            Done if self.install.succeeded() => "restart",
            Done => "retry",
            _ => "page",
        }
    }
}
