//! The wizard: what it knows, which page is next, and the window around the page.

use std::sync::Arc;
use std::time::Duration;

use bootc_shared::branding::{self, Branding};
use bootc_shared::{eula, readiness, tour};
use rune_dux::rune::edit::{Key, KeyEvent};
use rune_dux::rune::{El, Pixels, col, row, text};
use rune_dux::rune_desktop::{App, Build, Event, Handle, SystemLook};
use rune_dux::{SPACE_L, SPACE_M, SPACE_XL, Theme, key_hint, page, step_dots};

use crate::choices::Choices;
use crate::host::{Disk, Host, Order, Probed};
use crate::i18n::{tr, trf};
use crate::install::Install;
use crate::pages;
use crate::session::{Network, Region};
use crate::summary::Summary;
use crate::{overlays, picture};

pub const APP_ID: &str = "org.tunaos.InstallerNiri";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Welcome,
    Session,
    Source,
    Disk,
    Encryption,
    Account,
    Confirm,
    Progress,
    Done,
    IntelRst,
    ExistingData,
    Prerelease,
    Terms,
    RecoveryKey,
    Handoff,
}

impl Page {
    fn name(self) -> String {
        match self {
            Self::Welcome => tr("Welcome"),
            Self::Session => tr("Session"),
            Self::Source => tr("Source"),
            Self::Disk => tr("Disk"),
            Self::Encryption => tr("Encryption"),
            Self::Account => tr("Account"),
            Self::Confirm => tr("Confirm"),
            Self::Progress => tr("Installing"),
            Self::Done => tr("Done"),
            Self::IntelRst => tr("Intel RST"),
            Self::ExistingData => tr("Existing data"),
            Self::Prerelease => tr("Disclaimer"),
            Self::Terms => tr("Terms of use"),
            Self::RecoveryKey => tr("Recovery key"),
            Self::Handoff => tr("Handoff"),
        }
    }

    /// Its name in `shared/flow/screens.yaml`.
    fn id(self, is_live: bool) -> &'static str {
        match self {
            Self::Welcome if is_live => "try-or-install",
            Self::Welcome => "welcome",
            Self::Session => "session",
            Self::Source => "source",
            Self::Disk => "disk",
            Self::Encryption => "encryption",
            Self::Account => "account",
            Self::Confirm => "confirm",
            Self::Progress => "installing",
            Self::Done => "done",
            Self::IntelRst => "rst",
            Self::ExistingData => "wipe-or-free",
            Self::Prerelease => "prerelease",
            Self::Terms => "eula",
            Self::RecoveryKey => "recovery-key",
            Self::Handoff => "handoff",
        }
    }

    /// Whether the way back is shut.
    fn is_final(self) -> bool {
        matches!(
            self,
            Self::Progress | Self::Done | Self::RecoveryKey | Self::Handoff
        )
    }
}

/// The cards over the page.
#[derive(Clone, Copy, Debug, Default)]
pub struct Overlays {
    pub power: bool,
    pub cancel: bool,
    pub tour: bool,
    pub qr: bool,
}

pub struct Installer {
    pub host: Arc<dyn Host>,
    pub brand: &'static Branding,
    pub page: Page,
    /// The hardware check has ended, with an answer or without one.
    pub probed: bool,
    pub probe: Probed,
    pub probe_error: String,
    /// The kind of build (`RELEASE_TYPE`), and which experiment it is.
    pub release: (String, String),
    pub terms: Option<Result<String, String>>,
    pub terms_accepted: bool,
    /// The user went on in spite of what the computer lacks.
    pub gates_accepted: bool,
    pub region: Region,
    pub network: Network,
    pub choices: Choices,
    pub summary: Summary,
    pub install: Install,
    pub overlays: Overlays,
    pub slide: usize,
    pub slide_pictures: Vec<Option<Pixels>>,
    pub logo: Option<Pixels>,
    /// For a picture of a page: nothing is asked of the computer.
    pub pictured: bool,
    handle: Option<Handle<Self>>,
}

impl Installer {
    /// Without a `handle` it is a test, where what runs in the background runs at once.
    pub fn new(host: Arc<dyn Host>, handle: Option<Handle<Self>>) -> Self {
        let brand = branding::get();
        Self {
            host,
            brand,
            page: Page::Welcome,
            probed: false,
            probe: Probed::default(),
            probe_error: String::new(),
            release: branding::release_facts().clone(),
            terms: eula::load(),
            terms_accepted: false,
            gates_accepted: false,
            region: Region::default(),
            network: Network::default(),
            choices: Choices::new(brand),
            summary: Summary::default(),
            install: Install::new(brand),
            overlays: Overlays::default(),
            slide: 0,
            slide_pictures: Vec::new(),
            logo: None,
            pictured: false,
            handle,
        }
    }

    /// Runs `job` on a thread of its own after `pause`, and hands its result to `then`.
    pub fn background<T: Send + 'static>(
        &mut self,
        ev: &mut Event<'_>,
        pause: Duration,
        job: impl FnOnce() -> T + Send + 'static,
        then: impl FnOnce(&mut Self, T, &mut Event<'_>) + Send + 'static,
    ) {
        if self.pictured {
            return;
        }
        let Some(handle) = self.handle.clone() else {
            then(self, job(), ev);
            return;
        };
        std::thread::spawn(move || {
            std::thread::sleep(pause);
            let result = job();
            handle.update(move |app, ev| then(app, result, ev));
        });
    }

    pub fn handle(&self) -> Option<Handle<Self>> {
        self.handle.clone()
    }

    pub fn start(&mut self, ev: &mut Event<'_>) {
        self.look_at_hardware(ev);
        let logo = &self.brand.logo;
        self.background(
            ev,
            Duration::ZERO,
            || picture::logo(logo),
            |app, logo, _| {
                app.logo = logo.map(picture::pixels);
            },
        );
        readiness::stamp_first_frame(APP_ID, self.page.id(self.is_live()));
    }

    fn look_at_hardware(&mut self, ev: &mut Event<'_>) {
        let host = self.host.clone();
        let job = move || host.probe();
        self.background(ev, Duration::ZERO, job, |app, answer, _| app.probed(answer));
    }

    /// Takes in what the hardware check said.
    pub fn probed(&mut self, answer: Result<Probed, String>) {
        self.probed = true;
        self.probe_error = answer.as_ref().err().cloned().unwrap_or_default();
        self.probe = answer.unwrap_or_default();
        let still = |disk: &Disk| self.probe.disks.contains(disk) && disk.needs.is_none();
        self.choices.disk = self.choices.disk.take().filter(still);
        if self.daemon() && self.choices.encryption == "none" {
            // The daemon always encrypts. With a TPM there is nothing to type.
            let tpm = self.probe.facts.tpm_usable;
            self.choices.encryption = if tpm { "tpm2-luks" } else { "luks-passphrase" }.into();
        }
    }

    pub fn daemon(&self) -> bool {
        self.host.daemon()
    }

    pub fn is_live(&self) -> bool {
        self.probe.facts.is_live
    }

    /// What the computer lacks that the wizard knows of.
    pub fn unmet(&self) -> Vec<&str> {
        let unmet = self.probe.facts.unmet.iter().map(String::as_str);
        unmet
            .filter(|u| ["ram", "cpu", "uefi"].contains(u))
            .collect()
    }

    pub fn gate_open(&self) -> bool {
        self.page == Page::Welcome && !self.gates_accepted && !self.unmet().is_empty()
    }

    fn is_covered(&self) -> bool {
        let over = self.overlays;
        self.gate_open() || over.power || over.cancel || over.tour || over.qr
    }

    /// The pages this run has, in order.
    pub fn flow(&self) -> Vec<Page> {
        let mut pages = vec![Page::Welcome, Page::Session, Page::Source];
        if ["pre-release", "experiment"].contains(&self.release.0.as_str()) {
            pages.push(Page::Prerelease);
        }
        if self.terms.is_some() {
            pages.push(Page::Terms);
        }
        if self.probe.facts.intel_rst {
            pages.push(Page::IntelRst);
        }
        pages.push(Page::Disk);
        if self.choices.disk.as_ref().is_some_and(|d| d.data.has_data) {
            pages.push(Page::ExistingData);
        }
        pages.push(Page::Encryption);
        if self.needs_account() {
            pages.push(Page::Account);
        }
        pages.extend([Page::Confirm, Page::Progress]);
        if self.install.succeeded() {
            // Without a daemon only a TPM gets one, and fisherman says it during the install.
            let has_key = self.daemon() || !self.install.key().is_empty();
            if self.choices.encryption != "none" && has_key {
                pages.push(Page::RecoveryKey);
            }
            if self.daemon() {
                pages.push(Page::Handoff);
            }
        }
        pages.push(Page::Done);
        pages
    }

    fn at(&self, flow: &[Page]) -> usize {
        flow.iter().position(|p| *p == self.page).unwrap_or(0)
    }

    pub fn go(&mut self, page: Page, ev: &mut Event<'_>) {
        self.page = page;
        match page {
            Page::Confirm => self.check_install(ev),
            Page::ExistingData => self.choices.enter_existing_data(),
            Page::Handoff => self.hand_over(ev),
            _ => {}
        }
        if page == Page::ExistingData {
            self.count_down(ev);
        }
    }

    /// The next page, whatever the current one says.
    pub fn next(&mut self, ev: &mut Event<'_>) {
        let flow = self.flow();
        let at = (self.at(&flow) + 1).min(flow.len() - 1);
        self.go(flow[at], ev);
    }

    pub fn back(&mut self, ev: &mut Event<'_>) {
        let flow = self.flow();
        let at = self.at(&flow);
        if at > 0 && !self.page.is_final() {
            self.go(flow[at - 1], ev);
        }
    }

    /// Whether the page has what it needs to go on.
    pub fn can_advance(&self) -> bool {
        match self.page {
            Page::Session => self.region_ready(),
            Page::Source => self.source_ready(),
            Page::Disk => self.choices.disk.is_some(),
            Page::Account => self.account_ready() && !self.region.busy,
            Page::Confirm => self.can_install(),
            Page::ExistingData => self.choices.countdown == 0 || !self.choices.erase,
            Page::Terms => self.terms_accepted,
            Page::RecoveryKey => self.install.key_saved(),
            Page::Handoff => self.install.goes_on(),
            Page::Progress | Page::Done => false,
            _ => true,
        }
    }

    /// What Continue does.
    pub fn advance(&mut self, ev: &mut Event<'_>) {
        if !self.can_advance() {
            return;
        }
        match self.page {
            Page::Welcome => {
                self.look_at_hardware(ev);
                self.load_catalog(ev);
                self.load_region(ev);
                self.next(ev);
            }
            Page::Session => self.leave_region(ev),
            Page::Encryption => self.leave_encryption(ev),
            Page::Account => self.leave_account(ev),
            Page::Confirm => self.start_install(ev),
            Page::Handoff => ev.close(),
            _ => self.next(ev),
        }
    }

    pub fn order(&mut self, order: Order, ev: &mut Event<'_>) {
        let host = self.host.clone();
        let job = move || host.order(order);
        self.background(ev, Duration::ZERO, job, move |app, result, _| {
            if order == Order::NetworkSettings {
                app.network.no_tool = result.is_err();
            } else if let Err(error) = result {
                eprintln!("{order:?}: {error}");
            }
        });
    }

    /// Shows the slides of the image. The pictures come from files, and take a moment.
    pub fn open_tour(&mut self, ev: &mut Event<'_>) {
        self.overlays.tour = true;
        self.slide = 0;
        let images = self.slides().into_iter().map(|slide| slide.image);
        let images: Vec<String> = images.collect();
        let job = move || {
            let read = |image: &String| {
                let local = tour::is_local_asset(image);
                local.then(|| picture::read(image.as_ref())).flatten()
            };
            images.iter().map(read).collect::<Vec<_>>()
        };
        self.background(ev, Duration::ZERO, job, |app, pictures, _| {
            let pictures = pictures.into_iter().map(|p| p.map(picture::pixels));
            app.slide_pictures = pictures.collect();
        });
    }

    /// Whether the recovery key comes as a QR code too, as the daemon's does.
    pub fn has_qr(&self) -> bool {
        self.daemon() && !self.install.key().is_empty()
    }

    fn top_bar(&self, b: &Build<'_, Self>) -> El {
        let t = Theme::new(b.look);
        let flow = self.flow();
        let (at, count) = (self.at(&flow), flow.len());
        let (number, of) = ((at + 1).to_string(), count.to_string());
        let step = trf("Step %1 of %2 · %3", &[&number, &of, &self.page.name()]);
        row()
            .w_full()
            .items_center()
            .justify_between()
            .gap(SPACE_M)
            .child(
                text(step)
                    .font(rune_dux::rune::TextStyle {
                        weight: 500.0,
                        ..t.small()
                    })
                    .color(t.text_variant)
                    .role("status"),
            )
            .child(step_dots(b, at, count))
    }

    /// What the keys do, as in the bar of the desktop.
    fn hint_bar(&self, b: &Build<'_, Self>) -> El {
        let on = match self.page {
            Page::Confirm => self.brand.text("confirm_button"),
            _ => tr("Continue"),
        };
        let mut hints = vec![(tr("Enter"), on)];
        if self.page != Page::Welcome {
            hints.push((tr("Shift+Enter"), tr("Back")));
        }
        hints.push((tr("Tab"), tr("Next field")));
        row()
            .w_full()
            .gap(SPACE_L)
            .children(hints.iter().map(|(key, what)| key_hint(b, key, what)))
    }
}

impl App for Installer {
    fn view(&self, b: &mut Build<'_, Self>) -> El {
        b.enabled = !self.is_covered();
        let mut window = page(b)
            .padding(SPACE_XL)
            .gap(SPACE_L)
            .label(trf("%1 Installer", &[&self.brand.name]))
            .child(self.top_bar(b).key("top"))
            .child(
                col()
                    // Each page starts at its top, without what had the focus on the last one.
                    .key(format!("page-{:?}", self.page))
                    .w_full()
                    .grow(1.0)
                    .shrink()
                    .min_h(0.0)
                    .child(pages::view(self, b)),
            );
        if !matches!(self.page, Page::Progress | Page::Done) {
            window = window.child(self.hint_bar(b).key("hints"));
        }
        overlays::build(self, b);
        window
    }

    /// The frontend has a dark style only.
    fn look(&self, system: SystemLook) -> SystemLook {
        let still = std::env::var("TUNA_REDUCED_MOTION").is_ok_and(|v| v == "1");
        SystemLook {
            dark: true,
            reduced_motion: system.reduced_motion || still,
            ..system
        }
    }

    fn key(&mut self, key: &KeyEvent, ev: &mut Event<'_>) -> bool {
        if key.key != Key::Enter || self.is_covered() {
            return false;
        }
        match key.mods.shift {
            true => self.back(ev),
            false => self.advance(ev),
        }
        true
    }

    /// Closing the window in the middle of an install asks first, as Cancel does.
    fn may_close(&mut self, _: &mut Event<'_>) -> bool {
        let running = self.install.is_running();
        self.overlays.cancel |= running;
        !running
    }
}
