//! What the wizard knows, which pages it shows, and what the person's choices do to it.

use std::path::PathBuf;

use bootc_shared::rules::{self, InstallMode};
use bootc_shared::validate::{self, Problem};
use bootc_shared::{
    branding, eula, fishermand, hardware, image_catalog, model, names, offline, plan, preflight,
    probe, progress, readiness, source_check, tour,
};
use image_catalog::ImageLeaf;
use model::{DiskInfo, Recipe};
use rune_libcosmic::prelude::*;
use rune_libcosmic::rune_desktop::Handle;
use serde_json::Value;

use crate::copy;
use crate::i18n::tr;
use crate::page::Page;
use crate::pages;

pub const APP_ID: &str = "org.tunaos.InstallerCosmic";
/// The service of fishermand, the backend that is a daemon.
pub const DAEMON: &str = "io.tunaos.Fisherman";

/// What the window asks before it does something that can't be undone, or shows over the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Question {
    Exit,
    Cancel,
    /// The recovery key as a code for a phone.
    Qr,
}

/// A list of the language, keyboard or time zone page.
#[derive(Default)]
pub struct Choices {
    pub all: Vec<String>,
    /// None keeps what the image has.
    pub selected: Option<usize>,
    pub query: String,
    /// The person picked a row, the one that keeps the image's setting included.
    pub picked: bool,
}

impl Choices {
    /// Takes the pick `row`, none being the image's setting, and says what it is.
    fn pick(&mut self, row: Option<usize>) -> Option<String> {
        self.picked = true;
        self.selected = row.filter(|i| *i < self.all.len());
        self.selected.map(|i| self.all[i].clone())
    }

    /// Selects what the live session has, unless the person picked already.
    fn follow(&mut self, session: &str) -> bool {
        let follows = !self.picked && !session.is_empty();
        if follows {
            self.selected = preflight::current_first(&mut self.all, session);
        }
        follows
    }
}

#[derive(Default)]
pub struct Account {
    pub username: String,
    pub fullname: String,
    pub password: String,
    pub confirm: String,
    pub shown: bool,
    /// The groups it gets.
    pub groups: Vec<String>,
}

pub struct Installer {
    /// None in a test and in a picture: nothing runs outside of the app then.
    pub handle: Option<Handle<Installer>>,
    /// A page filled for a picture, whatever this computer is.
    pub preview: bool,
    /// Plays an install and leaves the computer as it is.
    pub demo: bool,
    /// The backend is fishermand and not the fisherman command.
    pub daemon: bool,
    pub page: Page,
    pub question: Option<Question>,
    /// The person goes back to the live system, which is no failure.
    pub tried: bool,
    pub recipe: Recipe,

    /// The image of the live medium this computer runs from, maybe an empty name.
    pub live_image: Option<String>,
    /// How the system of the live medium is installed.
    pub live_leaf: Option<ImageLeaf>,
    pub probed: bool,
    /// What the probe said, word for word.
    pub probe_output: Option<String>,
    pub probe_error: Option<String>,
    pub has_tpm: bool,
    pub has_nvidia: bool,
    pub intel_rst: bool,
    pub unmet: Vec<String>,
    pub overrides: hardware::Overrides,
    pub offline_images: Vec<String>,
    pub disks: Vec<DiskInfo>,
    /// Of each of `disks`. Only the daemon knows it.
    pub disk_data: Vec<probe::DiskData>,
    pub disk: Option<usize>,
    /// What to do with a disk that has data and free space.
    pub install_mode: Option<InstallMode>,

    pub catalog: image_catalog::Catalog,
    pub image: Option<usize>,
    /// There was an image before anybody chose one.
    pub image_preselected: bool,
    /// A typed image reference. It goes before the picked one.
    pub custom_image: String,
    pub image_query: String,
    pub operator_recipe: Option<Value>,

    pub locales: Choices,
    pub keymaps: Choices,
    pub timezones: Choices,
    pub session: preflight::SessionRegion,
    /// None until the person moves the switch.
    pub location_services: Option<bool>,
    pub net_checking: bool,
    pub net_online: Option<bool>,
    pub eula: Option<Result<String, String>>,
    pub eula_accepted: bool,
    pub tour_index: usize,

    pub passphrase_confirm: String,
    pub passphrase_shown: bool,
    pub account: Account,
    pub hostname_edited: bool,
    /// The installed system asks for the first account when it starts.
    pub firstboot_owns_user: bool,

    /// What fisherman finds wrong with the fields.
    pub problems: Vec<Problem>,
    check: u64,
    /// What the daemon finds wrong with the whole of it, on the confirm page.
    pub confirm_problems: Vec<Problem>,
    /// The number of the visit to the confirm page. Answers for an older one don't count.
    pub visit: u64,
    pub source_view: Option<Value>,
    pub store_view: Option<Value>,
    pub source_visible: bool,
    /// This computer's own system, which can be copied instead of downloaded.
    pub reuse_source: Option<Value>,
    pub reuse_picked: bool,
    pub plan: Option<Value>,
    /// Seconds until a disk that can't be shared may be erased.
    pub erase_countdown: u8,

    pub installing: bool,
    pub install_ok: bool,
    pub install_cancelled: bool,
    /// The person confirmed the cancel, and the install was told.
    pub cancel_confirmed: bool,
    pub progress: progress::Progress,
    pub log: String,
    pub log_dir: PathBuf,
    pub log_file: Option<offline::InstallLog>,
    pub show_details: bool,
    /// The process group of the install.
    pub pid: Option<u32>,
    /// Why the daemon's install failed.
    pub daemon_failure: Option<String>,
    pub recovery_ack: bool,
    pub recovery_error: Option<String>,
    pub recovery_enrolling: bool,
    pub handoff_mode: String,
    pub handoff_calling: bool,
    pub handoff_error: Option<String>,
}

impl App for Installer {
    fn view(&self, b: &mut Build<'_, Self>) -> El {
        if self.handle.is_some() {
            readiness::stamp_first_frame(APP_ID, self.page.flow_id());
        }
        // The pictures of the current frontend are of a window without the focus.
        b.focused &= !self.preview;
        pages::view(self, b)
    }

    fn look(&self, system: SystemLook) -> SystemLook {
        match self.preview {
            true => SystemLook {
                dark: true,
                accent: None,
                ..system
            },
            false => system,
        }
    }

    fn may_close(&mut self, ev: &mut Event<'_>) -> bool {
        self.request_exit(ev);
        false
    }

    fn closing(&mut self) {
        if self.handle.is_some() {
            std::process::exit(i32::from(!self.install_ok && !self.tried));
        }
    }
}

impl Installer {
    /// The wizard before it has asked the computer anything.
    pub fn new() -> Self {
        let brand = branding::get();
        let recipe = Recipe {
            distro_id: brand.id.clone(),
            hostname: brand.default_hostname.clone(),
            image: brand.default_image.clone(),
            ..Recipe::default()
        };
        Self {
            handle: None,
            preview: false,
            demo: false,
            daemon: false,
            page: Page::TryOrInstall,
            question: None,
            tried: false,
            recipe,
            live_image: None,
            live_leaf: None,
            probed: false,
            probe_output: None,
            probe_error: None,
            has_tpm: false,
            has_nvidia: false,
            intel_rst: false,
            unmet: Vec::new(),
            overrides: Default::default(),
            offline_images: Vec::new(),
            disks: Vec::new(),
            disk_data: Vec::new(),
            disk: None,
            install_mode: None,
            catalog: Default::default(),
            image: None,
            image_preselected: false,
            custom_image: String::new(),
            image_query: String::new(),
            operator_recipe: None,
            locales: Default::default(),
            keymaps: Default::default(),
            timezones: Default::default(),
            session: Default::default(),
            location_services: None,
            net_checking: false,
            net_online: None,
            eula: None,
            eula_accepted: false,
            tour_index: 0,
            passphrase_confirm: String::new(),
            passphrase_shown: false,
            account: Account {
                groups: model::groups_for(None),
                ..Default::default()
            },
            hostname_edited: false,
            firstboot_owns_user: false,
            problems: Vec::new(),
            check: 0,
            confirm_problems: Vec::new(),
            visit: 0,
            source_view: None,
            store_view: None,
            source_visible: false,
            reuse_source: None,
            reuse_picked: false,
            plan: None,
            erase_countdown: 0,
            installing: false,
            install_ok: false,
            install_cancelled: false,
            cancel_confirmed: false,
            progress: progress::Progress::new(branding::name()),
            log: String::new(),
            log_dir: offline::log_dir(),
            log_file: None,
            show_details: false,
            pid: None,
            daemon_failure: None,
            recovery_ack: false,
            recovery_error: None,
            recovery_enrolling: false,
            handoff_mode: "reboot".into(),
            handoff_calling: false,
            handoff_error: None,
        }
    }

    /// Reads what this computer has on file, and asks it for the rest.
    pub fn start(&mut self) {
        self.daemon = !self.demo && fishermand::use_daemon();
        self.firstboot_owns_user = rules::firstboot_owns_user();
        self.has_nvidia = hardware::has_nvidia_gpu();
        self.eula = eula::load();
        self.operator_recipe = model::read_operator_recipe(image_catalog::etc_dir());
        self.account.groups = model::groups_for(self.operator_recipe.as_ref());
        self.use_catalog(image_catalog::load_catalog().unwrap_or_default());
        self.probe();
        self.check_fields();
        self.ask(preflight::load_locales, |app, found| {
            let session = std::env::var("LANG").unwrap_or_default();
            app.locales.all = preflight::order_locales(found, &session);
            app.follow_session();
        });
        self.ask(preflight::load_keymaps, |app, mut found| {
            found.sort_by_key(|k| names::keymap(k).to_lowercase());
            app.keymaps.all = found;
            app.follow_session();
        });
        self.ask(preflight::load_timezones, |app, mut found| {
            found.sort_by_key(|z| names::timezone(z).to_lowercase());
            app.timezones.all = found;
            app.follow_session();
        });
        self.ask(preflight::load_session_region, |app, session| {
            app.session = session;
            app.follow_session();
            app.check_fields();
        });
    }

    /// Offers the images of `catalog`. The default one is selected, never just the first.
    pub fn use_catalog(&mut self, catalog: image_catalog::Catalog) {
        let default = &branding::get().default_image;
        self.catalog = catalog;
        self.image = self.catalog.default_index(default);
        self.image_preselected =
            self.image.is_some() || (self.catalog.leaves.is_empty() && !default.is_empty());
        self.sync_image();
    }

    /// Does `work` on a thread of its own, and hands what came of it to `then`.
    pub fn ask<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> T + Send + 'static,
        then: impl FnOnce(&mut Self, T) + Send + 'static,
    ) {
        if let Some(handle) = self.handle.clone() {
            std::thread::spawn(move || {
                let found = work();
                handle.update(move |app, _| then(app, found));
            });
        }
    }

    /// Starts a command on the host, for its effect.
    pub fn on_host(&self, argv: &[String]) {
        if self.handle.is_none() || self.demo {
            return;
        }
        if let Some((program, args)) = argv.split_first() {
            match std::process::Command::new(program).args(args).spawn() {
                Ok(mut child) => drop(std::thread::spawn(move || child.wait())),
                Err(error) => eprintln!("{program} did not start: {error}"),
            }
        }
    }

    // ------------------------------------------------------------ the pages

    /// Whether the page has something to ask or say on this computer.
    pub fn is_shown(&self, page: Page) -> bool {
        match page {
            Page::Requirements => !self.gates().is_empty(),
            Page::Image => {
                self.live_image.is_none()
                    && (self.catalog.leaves.len() > 1 || !self.image_preselected)
            }
            // A computer that can copy its own system gets to that choice without a network.
            Page::Network => {
                self.live_image.is_none()
                    && !source_check::offers_reuse(self.probe_output.as_deref())
            }
            Page::Account => self.needs_account(),
            Page::Prerelease => branding::is_prerelease(&branding::release_facts().0),
            Page::Eula => self.eula.is_some(),
            Page::Rst => self.intel_rst,
            Page::Tour => !self.slides().is_empty(),
            Page::WipeOrFree => self.offers_free_space(),
            Page::Options => !self.daemon,
            // With a TPM the daemon seals the disk and has nothing to ask.
            Page::Encryption => !self.daemon || !self.has_tpm,
            Page::RecoveryKey => self.has_recovery_key(),
            Page::Handoff => self.install_ok && !self.installing,
            _ => true,
        }
    }

    /// The pages of this install, the one on screen included. The ones after the install count
    /// before it when they will show.
    pub fn shown_pages(&self) -> Vec<Page> {
        let before = self.page.index() < Page::Installing.index() || self.installing;
        let later = |page| match page {
            Page::Handoff => before,
            Page::RecoveryKey => before && self.recipe.encryption.enc_type != "none",
            _ => false,
        };
        let shown = |page: &Page| *page == self.page || self.is_shown(*page) || later(*page);
        Page::ORDER.into_iter().filter(shown).collect()
    }

    /// Where the page on screen is, from 1, and how many there are.
    pub fn step(&self) -> (usize, usize) {
        let pages = self.shown_pages();
        let at = pages.iter().position(|p| *p == self.page);
        (at.unwrap_or(0) + 1, pages.len())
    }

    pub fn next(&mut self) {
        let mut later = Page::ORDER.into_iter().skip(self.page.index() + 1);
        if let Some(page) = later.find(|p| self.is_shown(*p)) {
            self.open(page);
        }
    }

    pub fn back(&mut self) {
        let mut earlier = Page::ORDER[..self.page.index()].iter().rev();
        if let Some(page) = earlier.find(|p| self.is_shown(**p)) {
            self.page = *page;
        }
    }

    /// Shows `page`, and starts what it waits for.
    pub fn open(&mut self, page: Page) {
        self.page = page;
        match page {
            Page::Network => self.check_network(),
            // The backend can have set the type before the page opens.
            Page::Encryption => self.check_fields(),
            Page::Tour => self.tour_index = 0,
            // Again, for a disk that was plugged in after the start.
            Page::Disk => self.probe(),
            Page::Confirm => self.enter_confirm(),
            Page::RecoveryKey => self.make_recovery_key(),
            _ => {}
        }
    }

    pub fn answer(&mut self) {
        self.question = None;
    }

    pub fn request_exit(&mut self, ev: &mut Event<'_>) {
        match self.page {
            Page::Done => ev.close(),
            _ => self.question = Some(Question::Exit),
        }
    }

    pub fn try_system(&mut self, ev: &mut Event<'_>) {
        self.tried = true;
        ev.close();
    }

    /// Leaves, and stops the install first when there is one.
    pub fn exit(&mut self, ev: &mut Event<'_>) {
        self.answer();
        if let Some(pid) = self.pid.take().filter(|_| self.installing) {
            let _ = hardware::terminate_process_group(pid);
        }
        ev.close();
    }

    // ------------------------------------------------------ what there is

    pub fn gates(&self) -> Vec<hardware::GateKind> {
        hardware::blocking_gates(&self.unmet, &self.overrides)
    }

    pub fn override_gate(&mut self, gate: hardware::GateKind) {
        match gate {
            hardware::GateKind::Ram => self.overrides.ram = true,
            hardware::GateKind::Cpu => self.overrides.cpu = true,
            hardware::GateKind::Unsupported => {}
        }
        if self.gates().is_empty() {
            self.next();
        }
    }

    fn probe(&self) {
        let daemon = self.daemon;
        let work = move || match daemon {
            true => {
                let probe = on_daemon(DAEMON, fishermand::probe)?;
                let gates = on_daemon(DAEMON, fishermand::requirements)?;
                fishermand::daemon_probe_to_facts(&probe, &gates)
            }
            false => probe::run(),
        };
        self.ask(work, |app, facts| {
            app.apply_probe(facts);
            app.follow_session();
        });
    }

    pub fn apply_probe(&mut self, facts: Result<probe::Facts, String>) {
        let before = self.probed.then(|| self.machine());
        self.probed = true;
        match facts {
            Ok(facts) => {
                self.probe_error = None;
                self.has_tpm = facts.tpm_usable;
                // The daemon only installs encrypted.
                if self.daemon && self.recipe.encryption.enc_type == "none" {
                    self.recipe.choose_encryption(match self.has_tpm {
                        true => "tpm2-luks",
                        false => "luks-passphrase",
                    });
                }
                self.unmet = facts.unmet;
                self.intel_rst = facts.intel_rst;
                self.disk_data = facts.disk_data;
                self.handoff_mode = facts.handoff_mode;
                self.live_image = facts.is_live.then_some(facts.live_image);
                self.offline_images = facts.offline_images;
                self.probe_output = Some(facts.raw);
                // Only when it matters: this puts the image's filesystem back.
                if before != Some(self.machine()) {
                    self.sync_image();
                }
                let kept = self.disk.and_then(|i| self.disks.get(i));
                let kept = kept.map(|d| d.path.clone());
                self.disks = facts.disks;
                let found = self
                    .disks
                    .iter()
                    .position(|d| Some(&d.path) == kept.as_ref());
                self.disk = found.or((!self.disks.is_empty()).then_some(0));
            }
            Err(error) => {
                self.probe_error = Some(error);
                self.disks.clear();
                self.disk = None;
            }
        }
        self.recipe.disk = self.disk_path().unwrap_or_default();
        // The gates come first, but not into the way of somebody who has moved on.
        if !self.preview && self.page == Page::TryOrInstall && !self.gates().is_empty() {
            self.page = Page::Requirements;
        }
    }

    fn machine(&self) -> model::Machine {
        model::Machine {
            has_nvidia: self.has_nvidia,
            is_live: self.live_image.is_some(),
            offline_images: self.offline_images.clone(),
        }
    }

    // --------------------------------------------------------------- image

    /// The live image, unless this is a picture: those show the choice of one on live media too.
    fn live(&self) -> Option<&str> {
        self.live_image.as_deref().filter(|_| !self.preview)
    }

    pub fn select_image(&mut self, leaf: usize) {
        if leaf < self.catalog.leaves.len() {
            self.image = Some(leaf);
            self.sync_image();
        }
        self.check_fields();
    }

    pub fn type_image(&mut self, reference: String) {
        self.custom_image = reference;
        self.sync_image();
        self.check_fields();
    }

    pub fn selected_leaf(&self) -> Option<&ImageLeaf> {
        self.catalog.leaves.get(self.image?)
    }

    /// The entry of the catalog that the recipe follows.
    pub fn active_leaf(&self) -> Option<&ImageLeaf> {
        if self.live().is_some() {
            return self.live_leaf.as_ref();
        }
        match self.custom_image.trim() {
            "" => self.selected_leaf(),
            custom => self.catalog.find(custom).map(|i| &self.catalog.leaves[i]),
        }
    }

    /// Fills what the recipe has of the image, by the choice and by this computer.
    fn sync_image(&mut self) {
        let machine = self.machine();
        if let Some(live) = self.live().map(str::to_owned) {
            let entry = self.catalog.find(&live).map(|i| &self.catalog.leaves[i]);
            self.live_leaf = image_catalog::live_leaf(entry, &live, self.operator_recipe.as_ref());
            match self.live_leaf.clone() {
                Some(leaf) => self.apply_leaf(&leaf, &machine),
                None => self.recipe.apply_unlisted_image(&live),
            }
            // Without an image fisherman installs the running system.
            self.recipe.image.clear();
            return;
        }
        let custom = self.custom_image.trim().to_owned();
        match self.active_leaf().cloned() {
            Some(leaf) => self.apply_leaf(&leaf, &machine),
            None if !custom.is_empty() => {
                self.recipe.apply_unlisted_image(&custom);
                self.default_hostname("");
            }
            // An image of the branding that the catalog doesn't have selects nothing.
            None if self.catalog.leaves.is_empty() => {
                let image = &branding::get().default_image;
                self.recipe.apply_unlisted_image(image);
            }
            None => self.recipe.apply_unlisted_image(""),
        }
    }

    fn apply_leaf(&mut self, leaf: &ImageLeaf, machine: &model::Machine) {
        self.recipe.apply_leaf(leaf, machine);
        self.default_hostname(&leaf.default_hostname);
    }

    fn default_hostname(&mut self, of_leaf: &str) {
        if !self.hostname_edited {
            self.recipe.hostname = match of_leaf {
                "" => branding::get().default_hostname.clone(),
                name => name.into(),
            };
        }
    }

    /// The live medium's image when it can't be installed: the operator's catalog doesn't have
    /// it, and nothing says how its disk is laid out.
    pub fn unlisted_live_image(&self) -> Option<&str> {
        let known = |live: &str| {
            !self.catalog.operator
                || self.catalog.find(live).is_some()
                || image_catalog::names_whole_layout(self.operator_recipe.as_ref())
        };
        self.live().filter(|live| !known(live))
    }

    pub fn slides(&self) -> Vec<tour::Slide> {
        let leaf = self.selected_leaf();
        leaf.map(|l| tour::slides_from_carousel(&l.carousel))
            .unwrap_or_default()
    }

    pub fn tour_next(&mut self) {
        match self.tour_index + 1 < self.slides().len() {
            true => self.tour_index += 1,
            false => self.next(),
        }
    }

    pub fn tour_back(&mut self) {
        match self.tour_index {
            0 => self.back(),
            i => self.tour_index = i - 1,
        }
    }

    // -------------------------------------------------------------- region

    /// On live media the settings of the session are the choice until the person makes one.
    /// Otherwise they are of somebody's installed system, and the image keeps its own.
    fn follow_session(&mut self) {
        if self.live_image.is_none() {
            return;
        }
        let session = &self.session;
        if self.locales.follow(&session.locale) {
            self.recipe.locale.clone_from(&session.locale);
        }
        if self.keymaps.follow(&session.keyboard) {
            self.recipe.choose_keyboard(&session.keyboard);
        }
        if self.timezones.follow(&session.timezone) {
            self.recipe.timezone.clone_from(&session.timezone);
        }
    }

    /// Changes this session to a pick of the three pages.
    fn apply_to_session(&self, argv: Option<Vec<String>>) {
        if let Some(argv) = argv.filter(|_| self.handle.is_some() && !self.demo) {
            preflight::apply_best_effort(&argv);
        }
    }

    pub fn pick_locale(&mut self, row: Option<usize>) {
        let pick = self.locales.pick(row);
        self.apply_to_session(pick.as_deref().map(preflight::apply_locale_command));
        self.recipe.locale = pick.unwrap_or_default();
        self.check_fields();
    }

    pub fn pick_keymap(&mut self, row: Option<usize>) {
        let pick = self.keymaps.pick(row);
        self.apply_to_session(pick.as_deref().map(preflight::apply_keymap_command));
        match pick {
            Some(layout) => self.recipe.choose_keyboard(&layout),
            None => self.recipe.keyboard = None,
        }
        self.check_fields();
    }

    pub fn pick_timezone(&mut self, row: Option<usize>) {
        let pick = self.timezones.pick(row);
        self.apply_to_session(pick.as_deref().map(preflight::apply_timezone_command));
        self.recipe.timezone = pick.unwrap_or_default();
        self.check_fields();
    }

    pub fn check_network(&mut self) {
        if self.preview || self.live_image.is_some() {
            return;
        }
        self.net_checking = true;
        self.net_online = None;
        let image = self.recipe.image.clone();
        self.ask(
            move || preflight::check_connectivity(&image),
            |app, online| {
                app.net_checking = false;
                app.net_online = Some(online);
            },
        );
    }

    // ---------------------------------------------------------------- disk

    pub fn selected_disk(&self) -> Option<&DiskInfo> {
        self.disks.get(self.disk?)
    }

    pub fn disk_path(&self) -> Option<String> {
        self.selected_disk().map(|d| d.path.clone())
    }

    pub fn select_disk(&mut self, disk: usize) {
        if disk < self.disks.len() {
            self.disk = Some(disk);
            self.recipe.disk = self.disk_path().unwrap_or_default();
            self.install_mode = None;
        }
    }

    fn selected_disk_data(&self) -> Option<&probe::DiskData> {
        self.disk_data.get(self.disk?).filter(|_| self.daemon)
    }

    /// The disk has data, and room for the install next to it.
    pub fn offers_free_space(&self) -> bool {
        self.selected_disk_data().is_some_and(|d| d.data_detected())
    }

    pub fn install_mode(&self) -> InstallMode {
        match self.offers_free_space() {
            true => self.install_mode.unwrap_or(InstallMode::FreeSpace),
            false => InstallMode::Erase,
        }
    }

    pub fn keeps_data(&self) -> bool {
        self.offers_free_space() && self.install_mode() == InstallMode::FreeSpace
    }

    /// The disk has data that can't stay, and nobody was asked.
    pub fn forced_erase(&self) -> bool {
        self.selected_disk_data()
            .is_some_and(|d| d.has_data && !d.data_detected())
    }

    pub fn filesystems(&self) -> Vec<String> {
        let own = || image_catalog::OWN_FILESYSTEMS.map(str::to_owned).to_vec();
        self.active_leaf()
            .map_or_else(own, ImageLeaf::filesystem_choices)
    }

    pub fn choose_filesystem(&mut self, name: &str) {
        self.recipe.choose_filesystem(name);
        self.check_fields();
    }

    pub fn encryptions(&self) -> Vec<&'static str> {
        rules::encryption_choices_for(self.has_tpm, self.daemon)
    }

    pub fn choose_encryption(&mut self, enc_type: &str) {
        // A passphrase of an earlier choice doesn't stay.
        if self.recipe.choose_encryption(enc_type) {
            self.passphrase_confirm.clear();
        }
        self.check_fields();
    }

    pub fn passphrases_match(&self) -> bool {
        let chosen = &self.recipe.encryption;
        rules::passphrase_confirmed(
            &chosen.enc_type,
            &chosen.passphrase,
            &self.passphrase_confirm,
        )
    }

    pub fn encryption_ok(&self) -> bool {
        let chosen = &self.recipe.encryption;
        self.problem("encryption").is_none()
            && self.passphrases_match()
            && rules::passphrase_present(&chosen.enc_type, &chosen.passphrase)
    }

    pub fn filesystem_problem(&self) -> Option<&Problem> {
        self.problem("filesystem")
            .or_else(|| self.problem("btrfsSubvolumes"))
    }

    // ------------------------------------------------------------- account

    pub fn needs_account(&self) -> bool {
        let live = self.live();
        !self.firstboot_account()
            && rules::account_required_for(
                &self.catalog,
                live,
                &self.custom_image,
                self.selected_leaf(),
            )
    }

    pub fn firstboot_account(&self) -> bool {
        self.daemon && self.firstboot_owns_user && !self.preview
    }

    /// Changes a field of the account, and the recipe with it.
    pub fn edit_account(&mut self, change: impl FnOnce(&mut Account)) {
        change(&mut self.account);
        let a = &self.account;
        self.recipe.user = model::user_block(&a.username, &a.fullname, &a.password, &a.groups);
    }

    pub fn type_hostname(&mut self, name: String) {
        self.hostname_edited = true;
        self.recipe.hostname = name;
        self.check_fields();
    }

    pub fn account_ok(&self) -> bool {
        let a = &self.account;
        let wrong = |p: &Problem| rules::is_account_field(&p.field) || p.field == "hostname";
        rules::account_complete(&a.username, &a.password, &a.confirm)
            && !self.problems.iter().any(wrong)
    }

    // -------------------------------------------------------------- checks

    /// What fisherman finds wrong with `field` or a part of it.
    pub fn problem(&self, field: &str) -> Option<&Problem> {
        let part = format!("{field}.");
        let mut problems = self.problems.iter();
        problems.find(|p| p.field == field || p.field.starts_with(&part))
    }

    pub fn region_problem(&self) -> Option<&Problem> {
        self.problems
            .iter()
            .find(|p| rules::is_region_field(&p.field))
    }

    /// Asks fisherman about the fields after a pause in the typing. A check that can't run
    /// blocks nothing: the install goes by the same rules before it touches a disk.
    pub fn check_fields(&mut self) {
        self.check += 1;
        let (check, daemon) = (self.check, self.daemon);
        let mut fields = rules::partial_recipe(&self.recipe);
        if self.reuse_selected() {
            let reuse = source_check::reuse_fragment(&self.install_recipe());
            if let (Some(fields), Value::Object(reuse)) = (fields.as_object_mut(), reuse) {
                fields.extend(reuse);
            }
        }
        let work = move || {
            std::thread::sleep(std::time::Duration::from_millis(300));
            match daemon {
                true => validate_on_daemon(fishermand::daemon_config_from_partial(&fields), true),
                false => validate::check(&fields),
            }
        };
        self.ask(work, move |app, found| {
            if check == app.check {
                app.problems = found.unwrap_or_else(|error| {
                    eprintln!("the fields are not checked: {error}");
                    Vec::new()
                });
            }
        });
    }

    fn enter_confirm(&mut self) {
        self.visit += 1;
        self.erase_countdown = 0;
        self.confirm_problems.clear();
        if self.daemon {
            self.source_view = None;
            self.store_view = None;
            self.source_visible = false;
            self.plan = None;
            if self.forced_erase() {
                self.erase_countdown = rules::ERASE_COUNTDOWN_SECONDS;
                self.count_down();
            }
            self.check_config();
        } else {
            self.check_source();
            self.ask_for_plan();
        }
    }

    fn count_down(&self) {
        let visit = self.visit;
        let second = || std::thread::sleep(std::time::Duration::from_secs(1));
        self.ask(second, move |app, ()| {
            if visit == app.visit && app.erase_countdown > 0 {
                app.erase_countdown -= 1;
                app.count_down();
            }
        });
    }

    fn check_config(&mut self) {
        let visit = self.visit;
        let config = fishermand::daemon_config(&self.recipe, Some(self.install_mode()));
        self.ask(
            move || validate_on_daemon(config, false),
            move |app, found| {
                if visit != app.visit {
                    return;
                }
                app.confirm_problems = found.unwrap_or_else(|error| {
                    eprintln!("the daemon did not check the choices: {error}");
                    vec![Problem {
                        field: "daemon".into(),
                        code: String::new(),
                        message: tr(copy::DONE_DAEMON_UNREACHABLE),
                    }]
                });
            },
        );
    }

    /// Asks fisherman whether the image can be had, and offers this computer's own system.
    fn check_source(&mut self) {
        self.source_view = None;
        self.store_view = None;
        self.refresh_reuse();
        let live = self.live_image.is_some();
        let request = source_check::Request::from_recipe(&self.install_recipe(), live);
        let args = request.probe_args();
        self.source_visible = !args.is_empty();
        if args.is_empty() {
            return;
        }
        let visit = self.visit;
        self.ask(
            move || probe::run_output(&args).ok(),
            move |app, output| {
                let view = source_check::check(output.as_deref(), &request);
                if visit == app.visit && view["state"] != "stale" {
                    app.store_view = Some(source_check::bootc_store(output.as_deref()));
                    app.source_view = Some(view);
                }
            },
        );
    }

    fn refresh_reuse(&mut self) {
        let recipe = &self.recipe;
        let reference = match recipe.target_imgref.as_str() {
            "" => &recipe.image,
            target => target,
        };
        let source = source_check::reuse_source(self.probe_output.as_deref(), reference);
        let digest = |s: &Option<Value>| s.as_ref().map(|s| s["digest"].clone());
        self.reuse_picked &= digest(&source) == digest(&self.reuse_source);
        self.reuse_source = source;
    }

    pub fn pick_reuse(&mut self, reuse: bool) {
        self.reuse_picked = reuse;
        self.check_fields();
        self.visit += 1;
        self.check_source();
        self.ask_for_plan();
    }

    pub fn reuse_selected(&self) -> bool {
        self.reuse_picked && self.reuse_source.is_some()
    }

    pub fn reuse_problem(&self) -> Option<&Problem> {
        let mut problems = self.problems.iter().filter(|_| self.reuse_selected());
        problems.find(|p| p.code.starts_with("source_reuse_"))
    }

    fn ask_for_plan(&mut self) {
        self.plan = None;
        let (visit, recipe) = (self.visit, self.install_recipe());
        self.ask(
            move || plan::request(&recipe),
            move |app, answer| match answer {
                Ok(answer) if visit == app.visit => {
                    app.plan = answer.plan.filter(|_| answer.valid);
                }
                Ok(_) => {}
                // An older fisherman makes none.
                Err(error) => eprintln!("no install plan: {error}"),
            },
        );
    }

    /// The recipe that fisherman gets. It can hold a passphrase: it goes to its standard input
    /// and nowhere else.
    pub fn install_recipe(&self) -> Value {
        let recipe = self.recipe.for_fisherman();
        match self.reuse_source.as_ref().filter(|_| self.reuse_picked) {
            Some(source) => source_check::apply_reuse(&recipe, source),
            None => recipe,
        }
    }

    pub fn may_install(&self) -> bool {
        let blocked = self.source_view.as_ref();
        !blocked.is_some_and(source_check::blocks_install)
            && self.reuse_problem().is_none()
            && self.confirm_problems.is_empty()
            && self.unlisted_live_image().is_none()
            && self.erase_countdown == 0
    }
}

/// Calls the daemon once.
pub fn on_daemon<T, E: ToString>(
    service: &str,
    call: impl FnOnce(&mut fishermand::Connection) -> Result<T, E>,
) -> Result<T, String> {
    let connection = fishermand::connect(service);
    let mut connection = connection.map_err(|e| format!("cannot reach fishermand: {e}"))?;
    call(&mut connection).map_err(|e| e.to_string())
}

fn validate_on_daemon(config: Value, partial: bool) -> Result<Vec<Problem>, String> {
    let reply = on_daemon(DAEMON, |c| fishermand::validate(c, config, partial))?;
    Ok(fishermand::daemon_problems(&reply))
}
