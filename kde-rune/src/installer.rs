//! What the user chose so far, what the backend says about it, and what follows from both.

use std::rc::Rc;
use std::time::Duration;

use bootc_shared::model::{self, Recipe};
use bootc_shared::rules::{self, InstallMode};
use bootc_shared::validate::{self, Problem};
use bootc_shared::{
    fishermand, image_catalog, offline, plan, preflight, probe, progress, source_check,
};
use rune_plasma::{Event, Handle, center_row};
use serde_json::Value;

use crate::i18n::{tr, trf};
use crate::region;
use crate::run::Install;
use crate::steps::{Slide, Step};
use crate::system::{Machine, System};

/// Work for a test to do when it wants to: see [`Installer::work`].
pub type Job = Box<dyn FnOnce(&mut Installer, &mut Event<'_>)>;

/// A list to pick from, with what is typed in its search field.
pub struct Picker {
    rows: Rc<[(String, String)]>,
    shown: Rc<[(String, String)]>,
    pub search: String,
    /// The row that is on; empty for "Keep the image's setting".
    pub current: String,
    /// Whether the user picked it, and not this computer.
    picked: bool,
}

impl Picker {
    fn new(mut rows: region::Rows) -> Self {
        rows.insert(0, (String::new(), tr("Keep the image's setting")));
        let rows: Rc<[_]> = rows.into();
        Self {
            shown: rows.clone(),
            rows,
            search: String::new(),
            current: String::new(),
            picked: false,
        }
    }

    pub fn shown(&self) -> Rc<[(String, String)]> {
        self.shown.clone()
    }

    pub fn search(&mut self, words: String) {
        let needle = words.trim().to_lowercase();
        let hit = |(id, name): &&(String, String)| {
            name.to_lowercase().contains(&needle) || id.to_lowercase().contains(&needle)
        };
        self.shown = match needle.is_empty() {
            true => self.rows.clone(),
            false => self.rows.iter().filter(hit).cloned().collect(),
        };
        self.search = words;
    }

    fn has(&self, id: &str) -> bool {
        self.rows.iter().any(|(row, _)| row == id)
    }

    fn name(&self, id: &str) -> String {
        let row = self.rows.iter().find(|(row, _)| row == id);
        row.map_or_else(|| id.to_owned(), |(_, name)| name.clone())
    }

    /// Adds a row under the one that keeps the setting.
    fn add(&mut self, id: String, name: String) {
        let mut rows = self.rows.to_vec();
        rows.insert(1, (id, name));
        self.rows = rows.into();
        self.search(self.search.clone());
    }

    /// What the confirm page says about it.
    pub fn chosen(&self) -> Option<String> {
        (!self.current.is_empty()).then(|| self.name(&self.current))
    }
}

/// Which of the three region pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Region {
    Language,
    Keyboard,
    Timezone,
}

impl Region {
    /// The key of its list.
    pub fn key(self) -> &'static str {
        match self {
            Self::Language => "language",
            Self::Keyboard => "keyboard",
            Self::Timezone => "timezone",
        }
    }
}

/// The account page.
#[derive(Default)]
pub struct Account {
    pub fullname: String,
    pub username: String,
    pub password: String,
    pub again: String,
    pub shown: [bool; 2],
}

/// The passphrase, typed a second time, and which of the two fields can be read.
#[derive(Default)]
pub struct Passphrase {
    pub again: String,
    pub shown: [bool; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Network {
    Unknown,
    Online,
    Offline,
}

/// What the confirm page asks fisherman for. A reply counts only for the latest question.
#[derive(Default)]
pub struct Checks {
    source_asked: u64,
    pub source_shown: bool,
    source: Option<Value>,
    store: Option<Value>,
    plan_asked: u64,
    plan: Option<Value>,
    /// This computer's system, when it can be copied instead of downloading it again.
    pub reuse: Option<Value>,
    reuse_on: bool,
}

pub struct Installer {
    handle: Option<Handle<Installer>>,
    /// What tests have still to do.
    pub jobs: Vec<Job>,
    /// Installs nothing, and changes nothing on this computer.
    pub demo: bool,
    /// Only a picture of a page: nothing is asked.
    pub pictured: bool,
    pub system: System,

    pub step: Step,
    pub slide: Slide,
    /// The confirm page was only just opened, and a second click must not install.
    pub held: bool,
    /// Counts the pages opened, for what comes a while later.
    pub visit: u64,

    pub recipe: Recipe,
    pub leaf: Option<usize>,
    pub leaf_search: String,
    pub filesystems: Vec<String>,
    needs_user: bool,
    seeded_hostname: String,
    region_seeded: bool,
    pub language: Picker,
    pub keyboard: Picker,
    pub timezone: Picker,
    /// None until the user moves the switch.
    pub location: Option<bool>,
    pub continue_anyway: bool,
    pub eula_accepted: bool,
    pub install_mode: InstallMode,
    pub countdown: u8,
    pub account: Account,
    pub passphrase: Passphrase,

    pub network: Network,
    pub checking_network: bool,
    validate_asked: u64,
    pub problems: Vec<Problem>,
    pub checks: Checks,
    pub install: Install,
}

impl Installer {
    pub fn new(system: System, handle: Option<Handle<Installer>>) -> Self {
        let facts = &system.machine.facts;
        let mut recipe = Recipe {
            distro_id: system.brand.id.clone(),
            hostname: system.brand.default_hostname.clone(),
            ..Recipe::default()
        };
        if system.daemon {
            let sealed = facts.tpm_usable;
            recipe.choose_encryption(if sealed {
                "tpm2-luks"
            } else {
                "luks-passphrase"
            });
        }
        let picker = |rows: &region::Rows| Picker::new(rows.clone());
        let mut app = Self {
            jobs: Vec::new(),
            demo: false,
            pictured: false,
            step: Step::Requirements,
            slide: Slide::None,
            held: false,
            visit: 0,
            leaf: None,
            leaf_search: String::new(),
            filesystems: own_filesystems(),
            needs_user: true,
            seeded_hostname: recipe.hostname.clone(),
            region_seeded: false,
            language: picker(&system.languages),
            keyboard: picker(&system.keyboards),
            timezone: picker(&system.timezones),
            location: None,
            continue_anyway: false,
            eula_accepted: false,
            install_mode: InstallMode::FreeSpace,
            countdown: 0,
            account: Account::default(),
            passphrase: Passphrase::default(),
            network: Network::Unknown,
            checking_network: false,
            validate_asked: 0,
            problems: Vec::new(),
            checks: Checks::default(),
            install: Install::new(&system.brand.name),
            recipe,
            handle,
            system,
        };
        app.use_image();
        app.step = app.first_step();
        app
    }

    /// Does what the page that is first needs, once there is a window.
    pub fn start(&mut self, ev: &mut Event<'_>) {
        self.seed_region();
        self.check_fields();
        self.enter(self.step, ev);
    }

    /// Does `job` beside the window, and then `done` with what came of it. A test has no window:
    /// it finds the work in `jobs`.
    pub fn work<T: Send + 'static>(
        &mut self,
        job: impl FnOnce() -> T + Send + 'static,
        done: impl FnOnce(&mut Self, T, &mut Event<'_>) + Send + 'static,
    ) {
        if self.pictured {
            return;
        }
        match self.handle.clone() {
            Some(handle) => {
                std::thread::spawn(move || {
                    let answer = job();
                    handle.update(move |app, ev| done(app, answer, ev));
                });
            }
            None => self
                .jobs
                .push(Box::new(move |app, ev| done(app, job(), ev))),
        }
    }

    /// Does `then` after a while, unless this is only a picture.
    pub fn later(
        &mut self,
        ms: u64,
        then: impl FnOnce(&mut Self, &mut Event<'_>) + Send + 'static,
    ) {
        let wait = self.handle.is_some();
        self.work(
            move || {
                if wait {
                    std::thread::sleep(Duration::from_millis(ms));
                }
            },
            move |app, (), ev| then(app, ev),
        );
    }

    pub fn handle(&self) -> Option<Handle<Installer>> {
        self.handle.clone()
    }

    pub fn text(&self, key: &str) -> String {
        self.system.brand.text(key)
    }

    pub fn text_with(&self, key: &str, values: &[(&str, &str)]) -> String {
        self.system.brand.text_with(key, values)
    }

    pub fn is_live(&self) -> bool {
        self.system.machine.facts.is_live
    }

    // The image.

    fn machine(&self) -> model::Machine {
        model::Machine {
            has_nvidia: self.system.nvidia,
            is_live: self.is_live(),
            offline_images: self.system.machine.facts.offline_images.clone(),
        }
    }

    /// Takes the image that nobody has to choose: the running one of a live medium, else the
    /// default one. Without a default the user must choose.
    fn use_image(&mut self) {
        let System { brand, catalog, .. } = &self.system;
        if !self.is_live() {
            match catalog.default_index(&brand.default_image) {
                Some(leaf) => self.choose_leaf(leaf),
                None if catalog.leaves.is_empty() => {
                    let image = brand.default_image.clone();
                    self.recipe.apply_unlisted_image(&image);
                }
                None => {}
            }
            return;
        }
        let live = self.system.machine.facts.live_image.clone();
        let listed = catalog.find(&live).map(|i| &catalog.leaves[i]);
        self.needs_user = catalog.needs_user_creation(&live);
        let leaf = image_catalog::live_leaf(listed, &live, self.system.operator.as_ref());
        self.apply_leaf(&leaf.unwrap_or_default());
        // Fisherman installs the running system and knows where it came from.
        self.recipe.image.clear();
        self.recipe.target_imgref.clear();
    }

    pub fn choose_leaf(&mut self, index: usize) {
        let Some(leaf) = self.system.catalog.leaves.get(index).cloned() else {
            return;
        };
        self.leaf = Some(index);
        self.needs_user = leaf.needs_user_creation;
        self.install.tour = 0;
        self.apply_leaf(&leaf);
        self.sync_user();
        self.check_fields();
    }

    fn apply_leaf(&mut self, leaf: &image_catalog::ImageLeaf) {
        let machine = self.machine();
        self.recipe.apply_leaf(leaf, &machine);
        self.filesystems = match leaf.filesystems.is_empty() {
            true => own_filesystems(),
            false => leaf.filesystems.clone(),
        };
        if self.recipe.hostname == self.seeded_hostname {
            self.recipe.hostname = match leaf.default_hostname.is_empty() {
                true => self.system.brand.default_hostname.clone(),
                false => leaf.default_hostname.clone(),
            };
            self.seeded_hostname = self.recipe.hostname.clone();
        }
    }

    pub fn image_label(&self) -> String {
        let leaf = self.leaf.map(|i| &self.system.catalog.leaves[i]);
        leaf.map(|l| l.label.clone()).unwrap_or_default()
    }

    /// The live system must be in the catalog of whoever made the medium.
    pub fn catalog_problem(&self) -> Option<String> {
        let live = &self.system.machine.facts.live_image;
        let catalog = &self.system.catalog;
        let known = !self.is_live()
            || !catalog.operator
            || catalog.find(live).is_some()
            || image_catalog::names_whole_layout(self.system.operator.as_ref());
        if known {
            return None;
        }
        Some(match live.is_empty() {
            true => tr("The live system names no image, so it has no entry in the image catalog."),
            false => trf(
                "The image reference '%1' matches no entry in the image catalog.",
                &[live],
            ),
        })
    }

    pub fn needs_network(&self) -> bool {
        let offline = &self.system.machine.facts.offline_images;
        !self.is_live() && !offline.contains(&self.recipe.image) && !self.reuse_on()
    }

    pub fn check_network(&mut self) {
        if self.checking_network || self.pictured {
            return;
        }
        self.checking_network = true;
        let image = match self.recipe.image.is_empty() {
            true => self.system.brand.default_image.clone(),
            false => self.recipe.image.clone(),
        };
        self.work(
            move || preflight::check_connectivity(&image),
            |app, online, _| {
                app.checking_network = false;
                app.network = if online {
                    Network::Online
                } else {
                    Network::Offline
                };
            },
        );
    }

    // The region.

    pub fn picker(&self, region: Region) -> &Picker {
        match region {
            Region::Language => &self.language,
            Region::Keyboard => &self.keyboard,
            Region::Timezone => &self.timezone,
        }
    }

    pub fn picker_mut(&mut self, region: Region) -> &mut Picker {
        match region {
            Region::Language => &mut self.language,
            Region::Keyboard => &mut self.keyboard,
            Region::Timezone => &mut self.timezone,
        }
    }

    pub fn pick(&mut self, region: Region, id: String) {
        self.picker_mut(region).picked = true;
        self.set_region(region, id);
        self.check_fields();
    }

    fn set_region(&mut self, region: Region, id: String) {
        match region {
            Region::Language => self.recipe.locale = region::locale_of(&id),
            Region::Keyboard if id.is_empty() => self.recipe.keyboard = None,
            Region::Keyboard => self.recipe.choose_keyboard(&id),
            Region::Timezone => self.recipe.timezone.clone_from(&id),
        }
        self.picker_mut(region).current = id;
    }

    /// On a live medium the system starts from the region of this session. On an installed
    /// system those are the settings of somebody else's.
    fn seed_region(&mut self) {
        if !self.is_live() || self.region_seeded {
            return;
        }
        self.region_seeded = true;
        self.work(preflight::load_session_region, |app, session, ev| {
            if !app.language.picked
                && let Some((id, own_row)) = region::row_of(&session.locale)
            {
                if let Some(name) = own_row.filter(|_| !app.language.has(&id)) {
                    app.language.add(id.clone(), name);
                }
                app.set_region(Region::Language, id);
            }
            let rest = [
                (Region::Keyboard, session.keyboard),
                (Region::Timezone, session.timezone),
            ];
            for (region, id) in rest {
                let picker = app.picker(region);
                if !picker.picked && !id.is_empty() && picker.has(&id) {
                    app.set_region(region, id);
                }
            }
            if let Some(region) = app.step.region() {
                app.show_current(region, ev);
            }
            app.check_fields();
        });
    }

    pub fn show_current(&self, region: Region, ev: &mut Event<'_>) {
        center_row(ev, region.key(), &self.picker(region).current);
    }

    // The disk.

    fn disk_index(&self) -> Option<usize> {
        let disks = &self.system.machine.facts.disks;
        disks.iter().position(|d| d.path == self.recipe.disk)
    }

    pub fn disk(&self) -> Option<&model::DiskInfo> {
        Some(&self.system.machine.facts.disks[self.disk_index()?])
    }

    fn disk_data(&self) -> Option<&probe::DiskData> {
        self.system
            .machine
            .facts
            .disk_data
            .get(self.disk_index()?)
            .filter(|_| self.system.daemon)
    }

    pub fn disk_has_data(&self) -> bool {
        self.disk_data().is_some_and(|d| d.has_data)
    }

    /// Whether what is on the disk can't stay.
    pub fn must_erase(&self) -> bool {
        let Some(data) = self.disk_data() else {
            return false;
        };
        let note = self.system.machine.notes.get(&self.recipe.disk);
        match note.map_or("", |n| n.fit.as_str()) {
            "insufficient_free_space" | "conflicting_disk_label_present" => true,
            "" => data.has_data && data.minimal_bytes > 0 && data.free_bytes < data.minimal_bytes,
            _ => false,
        }
    }

    /// Whether the install leaves what is on the disk alone.
    pub fn keeps_data(&self) -> bool {
        self.disk_has_data() && !self.must_erase() && self.install_mode == InstallMode::FreeSpace
    }

    pub fn disk_systems(&self) -> String {
        let note = self.system.machine.notes.get(&self.recipe.disk);
        note.map(|n| n.systems.join(", ")).unwrap_or_default()
    }

    pub fn free_space(&self) -> String {
        self.disk_data()
            .map(|d| plan::format_size(d.free_bytes))
            .unwrap_or_default()
    }

    pub fn minimal_size(&self) -> String {
        match self.system.machine.minimal_bytes {
            0 => String::new(),
            bytes => plan::format_size(bytes),
        }
    }

    /// The disk as the confirm and progress pages name it.
    pub fn disk_label(&self) -> String {
        let Some(disk) = self.disk().filter(|_| self.system.daemon) else {
            return self.recipe.disk.clone();
        };
        let parts = [disk.path.as_str(), &disk.size_label];
        let parts: Vec<_> = parts.into_iter().filter(|p| !p.is_empty()).collect();
        match disk.title == disk.path {
            true => parts.join(", "),
            false => format!("{} ({})", disk.title, parts.join(", ")),
        }
    }

    /// Asks again about this computer.
    pub fn read_machine(&mut self) {
        let daemon = self.system.daemon;
        self.work(
            move || Machine::read(daemon),
            |app, machine, _| app.take_machine(machine),
        );
    }

    fn take_machine(&mut self, machine: Machine) {
        let known = &mut self.system.machine;
        match machine.error.is_empty() {
            true if self.system.daemon => *known = machine,
            // What this medium is was settled at the start.
            true => {
                known.facts.disks = machine.facts.disks;
                known.error.clear();
            }
            false => {
                known.facts.disks.clear();
                known.facts.disk_data.clear();
                known.too_small.clear();
                known.error = machine.error;
            }
        }
        if self.system.daemon {
            let sealed = self.system.machine.facts.tpm_usable;
            if sealed != validate::needs_tpm2(&self.recipe.encryption.enc_type) {
                let kind = if sealed {
                    "tpm2-luks"
                } else {
                    "luks-passphrase"
                };
                self.recipe.choose_encryption(kind);
            }
        }
        if self.disk_index().is_none() {
            self.recipe.disk.clear();
        }
        self.seed_region();
    }

    // The encryption and the account.

    pub fn choose_encryption(&mut self, kind: &str) {
        if self.recipe.choose_encryption(kind) {
            self.passphrase = Passphrase::default();
        }
        self.check_fields();
    }

    pub fn needs_account(&self) -> bool {
        self.needs_user && !self.system.first_boot
    }

    /// Whether the image wants an account from somebody.
    pub fn sync_user(&mut self) {
        let Account {
            fullname,
            username,
            password,
            ..
        } = &self.account;
        let groups = model::groups_for(self.system.operator.as_ref());
        self.recipe.user = match self.needs_account() {
            true => model::user_block(username, fullname, password, &groups),
            false => None,
        };
    }

    // What fisherman says about the choices.

    /// Asks about them once the user stops typing.
    pub fn check_fields(&mut self) {
        self.validate_asked += 1;
        let asked = self.validate_asked;
        self.later(300, move |app, _| {
            if asked == app.validate_asked {
                app.validate(asked);
            }
        });
    }

    fn validate(&mut self, asked: u64) {
        let mut partial = rules::partial_recipe(&self.recipe);
        if let (true, Some(fields)) = (self.reuse_on(), partial.as_object_mut())
            && let Value::Object(reuse) = source_check::reuse_fragment(&self.install_recipe())
        {
            fields.extend(reuse);
        }
        let daemon = self.system.daemon;
        let job = move || {
            if !daemon {
                return validate::check(&partial);
            }
            let config = fishermand::daemon_config_from_partial(&partial);
            let reply = fishermand::connect("io.tunaos.Fisherman")
                .and_then(|mut c| fishermand::validate(&mut c, config, true));
            reply
                .map(|r| fishermand::daemon_problems(&r))
                .map_err(|e| e.to_string())
        };
        self.work(job, move |app, answer, _| match answer {
            // The install runs the same checks, so no answer holds nothing.
            Err(error) => eprintln!("the choices could not be checked: {error}"),
            Ok(problems) if asked == app.validate_asked => app.problems = problems,
            Ok(_) => {}
        });
    }

    /// What is wrong with a field of the recipe, or with one inside it.
    pub fn problem(&self, field: &str) -> Option<String> {
        let inside = |p: &&Problem| {
            let rest = p.field.strip_prefix(field);
            rest.is_some_and(|r| r.is_empty() || r.starts_with('.'))
        };
        self.problems.iter().find(inside).map(Problem::render)
    }

    pub fn region_problem(&self) -> Option<String> {
        ["locale", "keyboard", "timezone"]
            .iter()
            .find_map(|field| self.problem(field))
    }

    pub fn filesystem_problem(&self) -> Option<String> {
        self.problem("filesystem")
            .or_else(|| self.problem("composeFsBackend"))
    }

    pub fn reuse_problem(&self) -> Option<String> {
        let mut problems = self.problems.iter().filter(|_| self.reuse_on());
        problems
            .find(|p| p.code.starts_with("source_reuse_"))
            .map(Problem::render)
    }

    // The confirm page.

    pub fn reuse_on(&self) -> bool {
        self.checks.reuse_on && self.checks.reuse.is_some()
    }

    pub fn reuse_ref(&self) -> String {
        let source = self.checks.reuse.as_ref();
        let name = source.and_then(|s| s["ref"].as_str());
        name.unwrap_or_default().to_owned()
    }

    pub fn use_reuse(&mut self, on: bool) {
        self.checks.reuse_on = on;
        self.check_fields();
        self.check_source();
        self.ask_plan();
    }

    pub fn confirm(&mut self) {
        if self.pictured {
            self.checks.source_shown = true;
            return;
        }
        if !self.system.daemon {
            self.find_reuse();
        }
        if self.needs_network() {
            self.check_network();
        }
        self.check_source();
        self.ask_plan();
    }

    fn find_reuse(&mut self) {
        let raw = &self.system.machine.facts.raw;
        let raw = Some(raw.as_str()).filter(|r| !r.is_empty());
        let target = [&self.recipe.target_imgref, &self.recipe.image];
        let target = target.into_iter().find(|r| !r.is_empty());
        let found = target.and_then(|t| source_check::reuse_source(raw, t));
        let digest = |source: &Option<Value>| source.as_ref().map(|s| s["digest"].clone());
        if digest(&found) != digest(&self.checks.reuse) {
            self.checks.reuse_on = false;
        }
        self.checks.reuse = found;
    }

    fn check_source(&mut self) {
        self.checks.source_asked += 1;
        self.checks.source = None;
        self.checks.store = None;
        let asked = self.checks.source_asked;
        let request = source_check::Request::from_recipe(&self.install_recipe(), self.is_live());
        let args = request.probe_args();
        self.checks.source_shown = !args.is_empty() && !self.system.daemon;
        if !self.checks.source_shown {
            return;
        }
        // Only the names of the images go out; the recipe stays here.
        self.work(
            move || probe::run_output(&args).ok(),
            move |app, output, _| {
                let view = source_check::check(output.as_deref(), &request);
                if asked != app.checks.source_asked || view["state"] == "stale" {
                    return;
                }
                app.checks.source = Some(view);
                app.checks.store = Some(source_check::bootc_store(output.as_deref()));
            },
        );
    }

    pub fn source_rows(&self) -> Vec<(String, String)> {
        let checks = &self.checks;
        source_check::rows(
            checks.source.as_ref(),
            checks.store.as_ref(),
            self.reuse_on(),
        )
    }

    pub fn source_blocked(&self) -> bool {
        let source = self.checks.source.as_ref();
        source.is_some_and(source_check::blocks_install)
    }

    fn ask_plan(&mut self) {
        self.checks.plan_asked += 1;
        self.checks.plan = None;
        if self.system.daemon {
            return;
        }
        let asked = self.checks.plan_asked;
        let recipe = self.install_recipe();
        self.work(
            move || plan::request(&recipe),
            move |app, answer, _| match answer {
                Err(error) => eprintln!("no install plan: {error}"),
                Ok(answer) if asked == app.checks.plan_asked && answer.valid => {
                    app.checks.plan = answer.plan;
                }
                Ok(_) => {}
            },
        );
    }

    pub fn plan_rows(&self) -> Vec<(String, String)> {
        let brand = self.system.brand.clone();
        plan::rows(self.checks.plan.as_ref(), &move |key, values| {
            brand.text_with(key, values)
        })
    }

    /// The recipe with the names of the images that the install needs.
    pub fn install_recipe(&self) -> Value {
        let mut recipe = self.recipe.clone();
        if recipe.image.is_empty() && !self.is_live() {
            recipe.image = self.system.brand.default_image.clone();
        }
        if recipe.target_imgref.is_empty() {
            recipe.target_imgref = recipe.image.clone();
        }
        let recipe = recipe.for_fisherman();
        match self.checks.reuse.as_ref().filter(|_| self.reuse_on()) {
            Some(source) => source_check::apply_reuse(&recipe, source),
            None => recipe,
        }
    }

    /// The recipe for the disk that the plan on the confirm page is about.
    pub fn confirmed_recipe(&self) -> Value {
        plan::bind(&self.install_recipe(), self.checks.plan.as_ref())
    }

    /// The lines of the last page about what failed.
    pub fn failure_lines(&self) -> Vec<String> {
        let keys = progress::failure_lines(self.install.progress.error.as_ref());
        let lines = keys.into_iter().map(|key| self.text(key));
        lines.filter(|l| !l.is_empty()).collect()
    }

    /// Whether the log goes to the file that every frontend uses.
    pub fn log_dir(&self) -> Option<std::path::PathBuf> {
        (!self.demo && self.handle.is_some()).then(offline::log_dir)
    }
}

fn own_filesystems() -> Vec<String> {
    image_catalog::OWN_FILESYSTEMS.map(str::to_owned).to_vec()
}
