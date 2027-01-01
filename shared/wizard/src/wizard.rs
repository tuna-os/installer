//! The wizard: what is chosen, which page is shown, and what happens on a press. It draws
//! nothing. A renderer shows [`Wizard::screen`] and [`Wizard::dialog`], hands back what the user
//! does by its id, and then does what [`Wizard::effects`] says.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use bootc_shared::hardware::{self, GateKind};
use bootc_shared::image_catalog::ImageLeaf;
use bootc_shared::rules::{self, InstallMode, Outcome};
use bootc_shared::{fishermand, model, offline, preflight, readiness, source_check, validate};
use serde_json::Value;

use crate::access::{Access, ScreenReader};
use crate::check::Asked;
use crate::companion::{self, Submission};
use crate::disks::{self, Disk};
use crate::install::{Handoff, RecoveryKey, Run};
use crate::keyboard::Layout;
use crate::recipe::{Account, Choices, Image, Refusal};
use crate::region::Region;
use crate::screen::{Block, Kind, Screen};
use crate::system::{self, System};
use crate::vardisk::Var;
use crate::{gate, legacy, words};

/// The least characters of a password and of a passphrase.
pub const MIN_PASSWORD: usize = 8;
/// How long a copied key stays in the clipboard.
pub const SECRET_STAYS: Duration = Duration::from_secs(120);
/// How long a slide shows before the next one.
const SLIDE_STAYS: Duration = Duration::from_millis(if cfg!(test) { 100 } else { 8000 });

/// Something to do in the wizard, from another thread.
pub type Job = Box<dyn FnOnce(&mut Wizard) + Send>;
/// Has the thread of the window do a job.
pub type Remote = Arc<dyn Fn(Job) + Send + Sync>;

/// What a desktop has of its own besides its look.
#[derive(Clone, Copy, Debug, Default)]
pub struct Desktop {
    pub app_id: &'static str,
    /// The command that has the session type with a layout; `{id}`, `{layout}` and
    /// `{variant}` are filled in.
    pub keyboard: &'static [&'static str],
    /// The command that opens the desktop's own network settings. Where it is empty or not
    /// there, the first tool of `hardware::network_settings_command` opens.
    pub network_settings: &'static [&'static str],
    /// Whether the account can also be typed on a phone. Only the GNOME frontend ships this;
    /// the others took it out (#293).
    pub phone: bool,
    /// How the screen reader is turned on, where the installer offers that.
    pub screen_reader: ScreenReader,
    /// Whether `cosmic-randr` sets the size of the display.
    pub scales: bool,
}

impl Desktop {
    /// The id of the app, or the one that the environment has for it: a test runs it beside
    /// another.
    pub fn id(&self) -> String {
        let named = std::env::var("BOOTC_APP_ID").ok();
        let named = named.filter(|id| !id.is_empty());
        named.unwrap_or_else(|| self.app_id.into())
    }
}

/// What a renderer does for the wizard, in this order.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// Nothing has the focus. A button of the page before could be on the next one too, and a
    /// second press of Enter would press it.
    Blur,
    Focus(String),
    Scroll(String),
    Copy(String),
    /// Copies a secret, and empties the clipboard after this long.
    CopySecret(String, Duration),
    /// A screen reader says this. The focus moves to a field of a new page, or to nothing, and
    /// neither tells someone who doesn't see it which page that is.
    Say(String),
    Close,
}

/// The pages, in their order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Page {
    Welcome,
    Language,
    Keyboard,
    Timezone,
    Prerelease,
    Terms,
    Image,
    Network,
    Disk,
    Existing,
    Encryption,
    Account,
    Progress,
    Passphrase,
    Recovery,
    Done,
}

pub const PAGES: [Page; 16] = [
    Page::Welcome,
    Page::Language,
    Page::Keyboard,
    Page::Timezone,
    Page::Prerelease,
    Page::Terms,
    Page::Image,
    Page::Network,
    Page::Disk,
    Page::Existing,
    Page::Encryption,
    Page::Account,
    Page::Progress,
    Page::Passphrase,
    Page::Recovery,
    Page::Done,
];

impl Page {
    /// Its name in `shared/flow/screens.yaml`, where that has it.
    pub fn id(self) -> &'static str {
        match self {
            Self::Welcome => "welcome",
            Self::Language => "language",
            Self::Keyboard => "keyboard",
            Self::Timezone => "timezone",
            Self::Prerelease => "prerelease",
            Self::Terms => "eula",
            Self::Image => "image",
            Self::Network => "network",
            Self::Disk => "disk",
            Self::Existing => "wipe-or-free",
            Self::Encryption => "encryption",
            Self::Account => "account",
            Self::Passphrase => "passphrase",
            Self::Progress => "install",
            Self::Recovery => "recovery-key",
            Self::Done => "done",
        }
    }
}

pub(crate) enum Dialog {
    /// Asks whether to begin the install. Where the disk is erased, the button works when
    /// nothing is left.
    Begin { left: u8 },
    /// Stops the install.
    Stop,
    /// Goes on without the recovery key.
    Leave,
    /// Who the product names.
    Credits,
    /// The screen reader and the size of the display.
    Accessibility,
    /// The form on a phone. There is no server when no phone could reach it.
    Phone(Option<companion::Server>),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum Network {
    #[default]
    Unknown,
    Checking,
    Online,
    Offline,
    /// The same, and the desktop has no settings to open.
    OfflineNoTool,
}

pub struct Wizard {
    pub system: System,
    pub desktop: Desktop,
    remote: Option<Remote>,
    pub(crate) effects: Vec<Effect>,
    /// The title of the page that a screen reader was last told.
    said: String,
    pub page: Page,
    pub gate: Option<GateKind>,
    pub(crate) dialog: Option<Dialog>,
    pub(crate) asked: Asked,
    /// What is typed, by the id of its field. Passwords too, so this is never printed.
    fields: BTreeMap<&'static str, String>,
    /// What is wrong with a field or a page.
    pub(crate) problems: BTreeMap<&'static str, validate::Problem>,
    /// The details that are open.
    open: BTreeSet<&'static str>,

    /// The language, the keyboard and the time zone, in the order of [`Region`]. Empty where
    /// the image keeps its own.
    pub(crate) picked: [String; 3],
    pub(crate) location: Option<bool>,
    pub(crate) accepted: bool,
    pub(crate) network: Network,
    pub(crate) image: Image,
    pub(crate) filesystem: Option<String>,
    pub(crate) disks: Vec<Disk>,
    pub(crate) disk: Option<String>,
    /// The disks are looked for again. Until the answer is there, none can be chosen: it would
    /// change the choice behind the user's back.
    pub(crate) scanning: bool,
    pub(crate) var: Var,
    pub(crate) mode: InstallMode,
    pub(crate) encryption: String,
    suggested_username: String,
    suggested_hostname: String,
    pub(crate) autologin: bool,

    /// Counts the questions about the install, so that a late answer is dropped.
    pub(crate) visit: u64,
    pub(crate) checking: bool,
    pub(crate) on_battery: bool,
    /// Why this can't be installed.
    pub(crate) refused: Vec<String>,
    /// The item of this computer's bootc storage that was picked instead of a download.
    reuse: Option<Value>,
    /// Why that copy would be refused.
    pub(crate) reuse_problems: Vec<String>,
    /// What the deprecated command said it will do. The install is bound to it.
    pub(crate) plan: Option<Value>,
    /// What the check of the image found, as `source_check::check` says it.
    pub(crate) source: Option<Value>,
    pub(crate) run: Run,
    /// How many times the slides turned since the progress page was entered.
    pub(crate) slide: usize,
    /// Counts the timers of the slides, so that only the last one goes on.
    slide_timer: u64,
    pub(crate) key: RecoveryKey,
    pub(crate) copied: bool,
    pub(crate) handoff: Handoff,
    /// The store was asked for, and nothing opened it.
    pub(crate) no_browser: bool,
    pub(crate) access: Access,
    /// A recipe that was given, to install instead of what is chosen here.
    pub(crate) finished: Option<Value>,
}

impl Wizard {
    pub fn new(system: System, desktop: Desktop) -> Self {
        let regions = &system.regions;
        let picked = [Region::Language, Region::Keyboard, Region::Timezone].map(|region| {
            let current = &regions.current[region as usize];
            let listed = regions.list(region).iter().any(|(id, _)| id == current);
            current
                .clone()
                .split_off(if listed { 0 } else { current.len() })
        });
        let default = system.catalog.default_index(&system.brand.default_image);
        let leaf = default.filter(|_| !system.daemon && system.asks("image"));
        let image = leaf.map_or(Image::Medium, |at| {
            Image::Listed(Box::new(system.catalog.leaves[at].clone()))
        });
        let mut wizard = Self {
            desktop,
            remote: None,
            effects: Vec::new(),
            said: String::new(),
            page: Page::Welcome,
            gate: None,
            dialog: None,
            asked: Asked::default(),
            fields: BTreeMap::new(),
            problems: BTreeMap::new(),
            open: BTreeSet::new(),
            picked,
            location: None,
            accepted: false,
            network: Network::Unknown,
            image,
            filesystem: None,
            disks: disks::list(&system.facts),
            disk: None,
            scanning: false,
            var: Var::default(),
            mode: InstallMode::Erase,
            encryption: String::new(),
            suggested_username: String::new(),
            suggested_hostname: String::new(),
            autologin: false,
            visit: 0,
            checking: false,
            on_battery: false,
            refused: Vec::new(),
            reuse: None,
            reuse_problems: Vec::new(),
            plan: None,
            source: None,
            run: Run::default(),
            slide: 0,
            slide_timer: 0,
            key: RecoveryKey::default(),
            copied: false,
            handoff: Handoff::default(),
            no_browser: false,
            access: Access::default(),
            finished: None,
            system,
        };
        wizard.choose_encryption();
        wizard
    }

    /// Gives the wizard a window. Without one, as in a test, everything happens at once and
    /// nothing of this session is changed.
    pub fn connect(&mut self, remote: Remote) {
        self.remote = Some(remote);
        if self.is_real() && self.needs_network() {
            self.check_network();
        }
        self.look_at_reader();
    }

    /// Says that the window is there, once it is known what it shows first.
    pub fn stamp(&self) {
        readiness::stamp_first_frame(&self.desktop.id(), self.screen().id);
    }

    pub fn window_title(&self) -> String {
        words::say_with(words::WINDOW, &[("product", &self.system.brand.name)])
    }

    /// Whether there is a window, and what is pressed is meant.
    pub(crate) fn is_real(&self) -> bool {
        self.remote.is_some() && !self.system.demo
    }

    pub(crate) fn remote(&self) -> Option<Remote> {
        self.remote.clone()
    }

    pub(crate) fn effect(&mut self, effect: Effect) {
        self.effects.push(effect);
    }

    /// What the renderer has to do since it last asked.
    pub fn effects(&mut self) -> Vec<Effect> {
        let title = self.screen().title;
        if title != self.said {
            self.said.clone_from(&title);
            self.effect(Effect::Say(title));
        }
        std::mem::take(&mut self.effects)
    }

    /// Runs `job` away from the window and `then` with what it gives.
    pub(crate) fn background<T: Send + 'static>(
        &mut self,
        job: impl FnOnce() -> T + Send + 'static,
        then: impl FnOnce(&mut Self, T) + Send + 'static,
    ) {
        let Some(remote) = self.remote() else {
            let result = job();
            return then(self, result);
        };
        std::thread::spawn(move || {
            let result = job();
            remote(Box::new(move |wizard| then(wizard, result)));
        });
    }

    /// What is in a field.
    pub fn field(&self, id: &str) -> &str {
        self.fields.get(id).map_or("", String::as_str)
    }

    pub(crate) fn set_field(&mut self, id: &'static str, text: impl Into<String>) {
        self.fields.insert(id, text.into());
    }

    pub(crate) fn is_open(&self, id: &str) -> bool {
        self.open.contains(id)
    }

    pub(crate) fn problem(&self, id: &str) -> String {
        let found = self.problems.get(id);
        found.map_or_else(String::new, |p| words::problem(&self.system.brand, p))
    }

    // What is chosen.

    pub(crate) fn disk(&self) -> Option<&Disk> {
        let path = self.disk.as_ref()?;
        self.disks.iter().find(|disk| disk.info.path == *path)
    }

    pub(crate) fn leaf(&self) -> Option<&ImageLeaf> {
        match &self.image {
            Image::Listed(leaf) => Some(leaf),
            _ => None,
        }
    }

    pub(crate) fn needs_account(&self) -> bool {
        let image = match &self.image {
            Image::Listed(leaf) => leaf.needs_user_creation,
            Image::Custom(imgref) => self.system.catalog.needs_user_creation(imgref),
            Image::Medium => self.system.needs_account(),
        };
        image && self.system.asks("user") && !rules::firstboot_owns_user()
    }

    /// Whether the image has to be downloaded.
    pub(crate) fn needs_network(&self) -> bool {
        let system = &self.system;
        let image = system.source(&self.choices()).install;
        let here = system.facts.is_live
            || !system.text("local_imgref").is_empty()
            || system.facts.offline_images.contains(&image);
        !system.daemon && !here
    }

    /// Whether the whole disk is written over. A disk that looks empty counts too: the backend
    /// doesn't report a filesystem that has no partition table around it.
    pub(crate) fn erases(&self) -> bool {
        self.mode == InstallMode::Erase
    }

    pub(crate) fn encryption_kinds(&self) -> Vec<&'static str> {
        if self.var_disk().is_some() {
            return vec!["none"];
        }
        rules::encryption_choices_for(self.system.facts.tpm_usable, self.system.daemon)
    }

    pub(crate) fn choose_encryption(&mut self) {
        let facts = &self.system.facts;
        self.encryption = match self.system.daemon {
            // With Secure Boot off the TPM would open the disk for anything that starts.
            true if facts.tpm_usable && !facts.secure_boot_off => "tpm2-luks",
            true => "luks-passphrase",
            false => "none",
        }
        .into();
    }

    /// The choices for a recipe of the deprecated command.
    pub fn choices(&self) -> Choices {
        Choices {
            var_disk: self.var_choice(),
            ..self.choices_without_var_disk()
        }
    }

    /// What decides whether there can be a second disk.
    pub(crate) fn choices_without_var_disk(&self) -> Choices {
        let some = |text: &str| Some(text.to_owned()).filter(|text| !text.is_empty());
        let [locale, keyboard, timezone] = &self.picked;
        let account = Account {
            username: self.field("username").trim().into(),
            fullname: self.field("fullname").trim().into(),
            password: self.field("password").into(),
        };
        Choices {
            locale: some(locale),
            keyboard: some(keyboard).map(|id| Layout::of_id(&id)),
            typed_with: None,
            timezone: some(timezone),
            image: self.image.clone(),
            disk: self.disk.clone().unwrap_or_default(),
            filesystem: self.filesystem.clone(),
            hostname: self.field("hostname").trim().into(),
            var_disk: None,
            encryption: self.encryption.clone(),
            passphrase: self.field("passphrase").into(),
            account: self.needs_account().then_some(account),
        }
    }

    /// The system of this computer, when the command can copy it instead of a download. The
    /// daemon takes no source, so it offers nothing.
    pub(crate) fn reuse_offer(&self) -> Option<Value> {
        if self.system.daemon {
            return None;
        }
        let update_ref = self.system.source(&self.choices()).track;
        source_check::reuse_source(Some(&self.system.facts.raw), &update_ref)
    }

    /// What was picked, as long as it is still what is offered.
    pub(crate) fn reused(&self) -> Option<Value> {
        let picked = self.reuse.as_ref()?;
        (self.reuse_offer().as_ref() == Some(picked)).then(|| picked.clone())
    }

    /// Forgets a pick that no longer qualifies.
    pub(crate) fn drop_stale_reuse(&mut self) {
        self.reuse = self.reused();
        self.reuse_problems.clear();
    }

    /// The recipe of the deprecated command: what is checked, planned and installed.
    pub(crate) fn recipe(&self) -> Result<Value, Refusal> {
        let recipe = self.system.build(&self.choices())?;
        Ok(match self.reused() {
            Some(source) => source_check::apply_reuse(&recipe, &source),
            None => recipe,
        })
    }

    /// The choices for the daemon. It installs the system that runs.
    pub(crate) fn config(&self) -> model::Recipe {
        let choices = self.choices();
        let mut config = model::Recipe {
            disk: choices.disk,
            hostname: choices.hostname,
            locale: choices.locale.unwrap_or_default(),
            timezone: choices.timezone.unwrap_or_default(),
            keyboard: choices.keyboard.map(|layout| model::Keyboard {
                layout: layout.layout,
                variant: layout.variant,
                model: String::new(),
            }),
            user: choices.account.and_then(|account| {
                let operator = Value::Object(self.system.recipe.clone());
                model::user_block(
                    &account.username,
                    &account.fullname,
                    &account.password,
                    &model::groups_for(Some(&operator)),
                )
            }),
            ..model::Recipe::default()
        };
        config.encryption.passphrase = choices.passphrase;
        config.choose_encryption(&choices.encryption);
        config
    }

    // The way through the pages.

    fn is_shown(&self, page: Page) -> bool {
        let system = &self.system;
        match page {
            Page::Language => system.asks("language"),
            Page::Keyboard => system.asks("keyboard"),
            Page::Timezone => system.asks("timezone"),
            Page::Prerelease => system.disclaimer.is_some(),
            Page::Terms => system.agreement.is_some(),
            Page::Image => {
                let any = system.images().next().is_some() || system.image().is_empty();
                !system.daemon && system.asks("image") && any
            }
            Page::Network => {
                let known = self.network == Network::Online || preflight::conn_check_skipped();
                self.needs_network() && !known && !system.demo
            }
            Page::Existing => system.daemon && self.disk().is_some_and(Disk::has_room),
            // The daemon takes the passphrase after the install.
            Page::Encryption if system.daemon => false,
            Page::Passphrase => self.passphrase_later(),
            Page::Encryption => system.asks("encryption"),
            Page::Recovery => self.makes_key(),
            _ => true,
        }
    }

    /// Whether the install leaves a recovery key to write down.
    fn makes_key(&self) -> bool {
        match self.system.daemon {
            true => self.encryption != "none",
            false => legacy::makes_key(&self.encryption),
        }
    }

    /// Whether the passphrase of the disk is asked for after the install, as GNOME Setup
    /// does. The daemon can; the command needs it in the recipe.
    pub(crate) fn passphrase_later(&self) -> bool {
        self.system.daemon
            && self.finished.is_none()
            && validate::needs_passphrase(&self.encryption)
    }

    /// Whether the two passphrases can be used.
    fn passphrase_fits(&self) -> bool {
        let same = self.field("passphrase") == self.field("passphrase-again");
        let long = self.field("passphrase").chars().count() >= MIN_PASSWORD;
        same && long && self.problem("passphrase").is_empty()
    }

    /// The pages this install stops at. The one it is on is one of them.
    pub(crate) fn way(&self) -> Vec<Page> {
        let mut way = PAGES.to_vec();
        way.retain(|page| *page == self.page || self.is_shown(*page));
        way
    }

    pub(crate) fn can_continue(&self) -> bool {
        let long = |id| self.field(id).chars().count() >= MIN_PASSWORD;
        match self.page {
            Page::Terms => {
                let read = self
                    .system
                    .agreement
                    .as_ref()
                    .is_some_and(|t| !t.is_empty());
                read && self.accepted
            }
            Page::Image => match &self.image {
                Image::Medium => !self.system.image().is_empty(),
                Image::Custom(imgref) => !imgref.is_empty(),
                Image::Listed(_) => true,
            },
            Page::Network => {
                // The image is chosen by now: only its own copy needs no network.
                self.network == Network::Online || self.reuse_offer().is_some()
            }
            Page::Disk => {
                let system = self.disk().is_some_and(|disk| disk.needs.is_none());
                // Switched on, it needs a disk, and to know what is on that.
                let var = !self.var.on || self.var_choice().is_some();
                !self.scanning && system && var
            }
            Page::Encryption => {
                let same = self.field("passphrase") == self.field("passphrase-again");
                let needs = validate::needs_passphrase(&self.encryption);
                self.problem("passphrase").is_empty() && (!needs || long("passphrase") && same)
            }
            Page::Account => {
                let fine = |id| !self.field(id).trim().is_empty() && self.problem(id).is_empty();
                let same = self.field("password") == self.field("password-again");
                let account = fine("username") && long("password") && same;
                fine("hostname") && (account || !self.needs_account())
            }
            Page::Progress => false,
            Page::Passphrase => self.passphrase_fits() && self.key.busy.is_empty(),
            // The deprecated command may have made none. Nobody can save that one.
            Page::Recovery if !self.system.daemon && self.key.key.is_empty() => true,
            Page::Recovery => self.key.is_noted(),
            _ => true,
        }
    }

    pub(crate) fn show(&mut self, page: Page) {
        self.page = page;
        self.dialog = None;
        self.effect(Effect::Blur);
        self.enter_page();
    }

    fn enter_page(&mut self) {
        let list = |region: Region| match region {
            Region::Language => ("language", "search-language"),
            Region::Keyboard => ("keyboard", "search-keyboard"),
            Region::Timezone => ("timezone", "search-timezone"),
        };
        let region = match self.page {
            Page::Language => Some(Region::Language),
            Page::Keyboard => Some(Region::Keyboard),
            Page::Timezone => Some(Region::Timezone),
            _ => None,
        };
        if let Some(region) = region {
            let (list, search) = list(region);
            let row = format!("{list}-{}", self.picked[region as usize]);
            self.effect(Effect::Focus(search.into()));
            self.effect(Effect::Scroll(row));
            return self.check_region(region);
        }
        match self.page {
            Page::Network => self.check_network(),
            // What is known is about to be replaced.
            Page::Disk if self.scanning => {}
            Page::Disk => {
                self.find_disks();
                // It may have another filesystem by now.
                self.ask_var_disk();
            }
            Page::Encryption if validate::needs_passphrase(&self.encryption) => {
                self.effect(Effect::Focus("passphrase".into()));
            }
            Page::Account => {
                let leaf = self.leaf().map(|leaf| leaf.default_hostname.clone());
                let name = self.system.suggest_hostname(&leaf.unwrap_or_default());
                let typed = self.field("hostname");
                if typed.is_empty() || typed == self.suggested_hostname {
                    self.set_field("hostname", name.clone());
                }
                self.suggested_hostname = name;
                let first = if self.needs_account() {
                    "fullname"
                } else {
                    "hostname"
                };
                self.effect(Effect::Focus(first.into()));
                self.check_account();
            }
            Page::Passphrase => {
                self.key = RecoveryKey::default();
                self.effect(Effect::Focus("passphrase".into()));
            }
            Page::Progress => {
                self.start_install();
                self.start_slides();
            }
            Page::Recovery => self.make_key(),
            Page::Done => self.enter_done(),
            _ => {}
        }
    }

    /// Goes to the page after this one, when this one lets it.
    fn next(&mut self) {
        if !self.can_continue() {
            return;
        }
        match self.page {
            Page::Recovery => self.save_key(),
            Page::Passphrase => self.save_passphrase(),
            _ if self.begins_next() => self.ask_to_begin(),
            _ => self.advance(),
        }
    }

    /// Whether the install is what comes after this page.
    pub(crate) fn begins_next(&self) -> bool {
        let next = self.way().into_iter().find(|page| *page > self.page);
        next == Some(Page::Progress)
    }

    pub(crate) fn advance(&mut self) {
        let way = self.way();
        if let Some(page) = way.into_iter().find(|page| *page > self.page) {
            self.show(page);
        }
    }

    fn back(&mut self) {
        let way = self.way();
        if let Some(page) = way.into_iter().rev().find(|page| *page < self.page) {
            self.show(page);
        }
    }

    // What the user does.

    /// What takes the presses: the dialog, when there is one.
    fn front(&self) -> Screen {
        self.dialog().unwrap_or_else(|| self.screen())
    }

    /// A button was pressed. One that isn't there or doesn't work does nothing, so that no
    /// renderer can get around a rule.
    pub fn press(&mut self, id: &str) {
        let front = self.front();
        let there = front
            .all_buttons()
            .into_iter()
            .any(|b| b.id == id && b.enabled);
        if !there {
            return;
        }
        match id {
            "next" => self.next(),
            "back" => self.back(),
            "close" => self.close(),
            "dialog-back" => self.dialog = None,
            "continue-anyway" => self.open_gate(),
            "power-off" => self.power_off(),
            "rescan" => self.rescan(),
            "recheck" => self.check_network(),
            "network-settings" => self.open_network_settings(),
            "use-phone" => self.open_phone(),
            "accessibility" => {
                self.dialog = Some(Dialog::Accessibility);
                self.look_at_reader();
            }
            "credits" => self.dialog = Some(Dialog::Credits),
            "copy-link" => {
                if let Some(Dialog::Phone(Some(server))) = &self.dialog {
                    let link = server.link.clone();
                    self.effect(Effect::CopySecret(link, SECRET_STAYS));
                }
            }
            "install" | "erase" => self.show(Page::Progress),
            "cancel" => self.dialog = Some(Dialog::Stop),
            "cancel-install" => self.cancel_install(),
            "copy-key" => {
                let key = self.key.key.clone();
                self.copied = true;
                self.effect(Effect::CopySecret(key, SECRET_STAYS));
            }
            "copy-log" => {
                // The key is out of it already.
                let log = self.run.text.clone();
                self.copied = true;
                self.effect(Effect::Copy(log));
            }
            "make-key" => self.make_key(),
            // There is nothing to go on to without a passphrase.
            "leave" if self.page == Page::Passphrase => self.effect(Effect::Close),
            "leave" => self.show(Page::Done),
            "try-again" => self.try_again(),
            "restart" => self.restart(),
            "store" => self.open_store(),
            _ => debug_assert!(false, "nothing is done for {id}"),
        }
    }

    /// Enter was pressed where nothing else takes it. It goes on, except where that would
    /// start the install, restart the computer or answer a question.
    pub fn enter(&mut self) {
        let goes_on = |button: &&crate::screen::Button| {
            button.id == "next" && button.kind == Kind::Suggested && button.enabled
        };
        if self.dialog.is_none() && self.screen().buttons.iter().any(|b| goes_on(&b)) {
            self.press("next");
        }
    }

    /// Escape was pressed. It closes a dialog and changes nothing.
    pub fn escape(&mut self) {
        self.dialog = None;
    }

    /// A row was picked.
    pub fn pick(&mut self, list: &str, id: &str) {
        let front = self.front();
        let there = front.all_blocks().into_iter().any(|block| match block {
            Block::Choices(choices) | Block::List { choices, .. } => {
                choices.id == list && choices.rows.iter().any(|row| row.id == id && row.enabled)
            }
            _ => false,
        });
        if !there {
            return;
        }
        match list {
            "language" => self.pick_region(Region::Language, id),
            "keyboard" => self.pick_region(Region::Keyboard, id),
            "timezone" => self.pick_region(Region::Timezone, id),
            "scale" => self.pick_scale(id),
            "image" if id == OTHER => {
                self.image = Image::Custom(self.field("image-url").trim().into());
                self.effect(Effect::Focus("image-url".into()));
            }
            "image" => {
                let leaf = self.system.images().find(|leaf| leaf.imgref == id).cloned();
                if let Some(leaf) = leaf {
                    self.image = Image::Listed(Box::new(leaf));
                    self.filesystem = None;
                }
            }
            "disk" => self.pick_disk(id.into()),
            "var-target" => self.pick_var_disk(id),
            "source" => {
                self.reuse = self.reuse_offer().filter(|_| id == "local");
                self.check_all();
                // The checks are new, and the count of the erase button is one of them.
                self.count_down(self.visit);
            }
            "filesystem" => self.filesystem = Some(id.into()),
            "existing" => {
                self.mode = match id {
                    "keep" => InstallMode::FreeSpace,
                    _ => InstallMode::Erase,
                }
            }
            "encryption" => {
                self.encryption = id.into();
                self.check_encryption();
                if validate::needs_passphrase(id) {
                    self.effect(Effect::Focus("passphrase".into()));
                } else {
                    // Left behind it could reach a disk nobody meant it for.
                    self.set_field("passphrase", "");
                    self.set_field("passphrase-again", "");
                }
            }
            _ => debug_assert!(false, "nothing is picked in {list}"),
        }
        self.settle_var_disk();
    }

    pub(crate) fn pick_disk(&mut self, path: String) {
        self.disk = Some(path);
        self.mode = match self.disk().is_some_and(Disk::has_room) && self.system.daemon {
            true => InstallMode::FreeSpace,
            false => InstallMode::Erase,
        };
        self.settle_var_disk();
    }

    /// Text was typed.
    pub fn write(&mut self, field: &str, text: &str) {
        let front = self.front();
        let mut ids = front
            .all_blocks()
            .into_iter()
            .flat_map(|block| match block {
                Block::List { search, .. } => vec![search.id],
                Block::Fields(fields) => fields.iter().map(|field| field.id).collect(),
                _ => Vec::new(),
            });
        let Some(id) = ids.find(|id| *id == field) else {
            return;
        };
        self.set_field(id, text);
        self.show_found(id);
        match id {
            "image-url" => {
                self.image = Image::Custom(text.trim().into());
                self.settle_var_disk();
            }
            "passphrase" => self.check_encryption(),
            "fullname" => {
                if [&self.suggested_username, ""].contains(&self.field("username")) {
                    let suggested = suggest_username(text);
                    self.set_field("username", suggested.clone());
                    self.suggested_username = suggested;
                    self.check_account();
                }
            }
            "username" | "hostname" => self.check_account(),
            _ => {}
        }
    }

    /// The list under a search stays scrolled where it was, which can hide what was found
    /// above it: scrolls to the first row, or back to the pick when the search is empty.
    fn show_found(&mut self, search_id: &str) {
        let screen = self.front();
        let blocks = screen.all_blocks();
        let row = blocks.into_iter().find_map(|block| match block {
            Block::List { search, choices } if search.id == search_id => {
                let pick = choices.current.as_ref().filter(|_| search.value.is_empty());
                let pick = pick.or_else(|| choices.rows.first().map(|row| &row.id))?;
                Some(format!("{}-{pick}", choices.id))
            }
            _ => None,
        });
        if let Some(row) = row {
            self.effect(Effect::Scroll(row));
        }
    }

    /// A switch was moved or details were opened.
    pub fn toggle(&mut self, id: &str, on: bool) {
        let front = self.front();
        let mut ids = front
            .all_blocks()
            .into_iter()
            .filter_map(|block| match block {
                Block::Switch(switch) => Some((switch.id, false)),
                Block::Details { id, .. } => Some((id, true)),
                _ => None,
            });
        match ids.find(|(own, _)| *own == id) {
            Some((id, true)) if on => {
                self.open.insert(id);
            }
            Some((id, true)) => {
                self.open.remove(id);
            }
            Some(("var-disk", _)) => self.toggle_var(on),
            Some(("var-keep", _)) => self.var.keep = on,
            Some(("location", _)) => {
                self.location = Some(on);
                self.check_region(Region::Timezone);
            }
            Some(("screen-reader", _)) => self.turn_reader(on),
            Some(("accept", _)) => self.accepted = on,
            Some(("autologin", _)) => self.autologin = on,
            Some(("key-saved", _)) => self.key.noted = on,
            _ => {}
        }
    }

    /// Whether the window may close. It asks first where something would be lost.
    pub fn may_close(&mut self) -> bool {
        if self.gate.is_some() {
            return true;
        }
        self.dialog = match self.page {
            Page::Progress if self.run.can_cancel() => Some(Dialog::Stop),
            // It goes on, and the page says why.
            Page::Progress if self.run.is_on() => None,
            // Without its passphrase nothing opens the new disk.
            Page::Passphrase => Some(Dialog::Leave),
            // A key that isn't there can't be lost.
            Page::Recovery if !self.key.key.is_empty() || self.system.daemon => Some(Dialog::Leave),
            _ => return true,
        };
        false
    }

    fn close(&mut self) {
        if self.may_close() {
            self.effect(Effect::Close);
        }
    }

    // What the presses do.

    /// Goes past a gate, to the next that is shut or to the wizard.
    fn open_gate(&mut self) {
        let mut open = gate::overrides();
        // The gates come in this order, so the one before the processor's is open.
        open.ram = true;
        open.cpu |= self.gate == Some(GateKind::Cpu);
        self.gate = gate::shut(&self.system.facts.unmet, &open);
    }

    fn power_off(&mut self) {
        if !self.is_real() {
            return;
        }
        let daemon = self.system.daemon;
        let off = move || {
            let asked = daemon && {
                let conn = fishermand::connect("io.systemd.Shutdown");
                conn.is_ok_and(|mut conn| fishermand::power_off(&mut conn, false).is_ok())
            };
            asked || system::run(&hardware::poweroff_command())
        };
        self.background(off, |_, _| {});
    }

    fn pick_region(&mut self, region: Region, value: &str) {
        self.picked[region as usize] = value.into();
        self.check_region(region);
        if value.is_empty() || self.remote.is_none() {
            return;
        }
        if region == Region::Language {
            words::use_language(value);
        }
        // Only a live session is there to be changed.
        if !self.is_real() || !self.system.facts.is_live {
            return;
        }
        let argv = match region {
            Region::Language => preflight::apply_locale_command(value),
            Region::Timezone => preflight::apply_timezone_command(value),
            Region::Keyboard => {
                let layout = Layout::of_id(value);
                let fill = |part: &&str| {
                    let part = part
                        .replace("{id}", value)
                        .replace("{layout}", &layout.layout);
                    part.replace("{variant}", &layout.variant)
                };
                let argv: Vec<String> = self.desktop.keyboard.iter().map(fill).collect();
                let argv: Vec<&str> = argv.iter().map(String::as_str).collect();
                if argv.is_empty() {
                    return;
                }
                offline::host_command(&argv)
            }
        };
        self.background(move || system::run(&argv), |_, _| {});
    }

    pub(crate) fn check_network(&mut self) {
        if self.system.demo {
            self.network = Network::Online;
            return;
        }
        self.network = Network::Checking;
        let image = self.system.source(&self.choices()).install;
        let job = move || preflight::check_connectivity(&image);
        self.background(job, |wizard, online| {
            wizard.network = match online {
                true => Network::Online,
                false => Network::Offline,
            };
        });
    }

    fn open_network_settings(&mut self) {
        if !self.is_real() {
            return;
        }
        let own = self.desktop.network_settings;
        let spawn = |argv: Vec<String>| {
            let (program, args) = argv.split_first()?;
            let mut child = std::process::Command::new(program)
                .args(args)
                .spawn()
                .ok()?;
            // A moment for it to say that there is none.
            std::thread::sleep(Duration::from_millis(300));
            let ended = child.try_wait().ok().flatten();
            ended.is_none_or(|status| status.success()).then_some(())
        };
        let open = move || {
            let own = (!own.is_empty()).then(|| offline::host_command(own));
            own.and_then(spawn)
                .or_else(|| spawn(hardware::network_settings_command()))
        };
        self.background(open, |wizard, opened| {
            if opened.is_none() {
                wizard.network = Network::OfflineNoTool;
            }
        });
    }

    fn find_disks(&mut self) {
        self.disks = disks::list(&self.system.facts);
        let mut usable = self.disks.iter().filter(|disk| disk.needs.is_none());
        let there = self.disk().is_some_and(|disk| disk.needs.is_none());
        // Of several, the user names the one that is written to.
        let only = usable.next().filter(|_| usable.next().is_none());
        match only.map(|disk| disk.info.path.clone()) {
            _ if there => {}
            Some(path) => self.pick_disk(path),
            None => self.disk = None,
        }
        self.settle_var_disk();
    }

    /// Looks for disks again.
    pub(crate) fn rescan(&mut self) {
        let daemon = self.system.daemon;
        if self.system.demo {
            return self.find_disks();
        }
        if self.scanning {
            return;
        }
        self.scanning = true;
        self.disk = None;
        self.settle_var_disk();
        let job = move || {
            if daemon {
                system::probe_daemon()
            } else {
                legacy::probe()
            }
        };
        self.background(job, |wizard, facts| {
            match facts {
                Ok(facts) => {
                    wizard.system.facts = facts;
                    wizard.system.probe_error = None;
                }
                Err(error) => wizard.system.probe_error = Some(error),
            }
            wizard.scanning = false;
            wizard.find_disks();
        });
    }

    fn try_again(&mut self) {
        // Someone wrote down what to install, and didn't choose it here.
        if self.finished.is_some() {
            return self.show(Page::Progress);
        }
        // What is on the disk is another now.
        self.show(Page::Disk);
        self.rescan();
    }

    fn open_phone(&mut self) {
        let form = companion::form(&self.system.brand);
        let server = self
            .remote()
            .filter(|_| !self.system.demo)
            .and_then(|remote| {
                let received = move |sent: Submission| {
                    remote(Box::new(move |wizard: &mut Self| {
                        wizard.take_account(&sent)
                    }));
                };
                let server = companion::Server::start(form, received);
                server
                    .inspect_err(|error| eprintln!("the phone form: {error:?}"))
                    .ok()
            });
        self.dialog = Some(Dialog::Phone(server));
    }

    /// Fills in what a phone sent.
    fn take_account(&mut self, sent: &Submission) {
        // Too late, or nobody asked for it any more.
        if !matches!(self.dialog, Some(Dialog::Phone(_))) {
            return;
        }
        self.dialog = None;
        self.set_field("fullname", &sent.fullname);
        self.set_field("username", &sent.username);
        self.set_field("password", &sent.password);
        self.set_field("password-again", &sent.password);
        self.set_field("hostname", &sent.hostname);
        self.check_account();
    }

    pub(crate) fn ask_to_begin(&mut self) {
        let left = match self.remote {
            Some(_) if self.erases() => rules::ERASE_COUNTDOWN_SECONDS,
            _ => 0,
        };
        self.dialog = Some(Dialog::Begin { left });
        self.effect(Effect::Blur);
        // A dialog that was closed and opened again has checks and a count of its own.
        self.check_all();
        // The desktop's shortcut may have turned it on since the first page.
        self.look_at_reader();
        self.count_down(self.visit);
    }

    fn count_down(&mut self, visit: u64) {
        if !matches!(self.dialog, Some(Dialog::Begin { left }) if left > 0) {
            return;
        }
        let second = || std::thread::sleep(Duration::from_secs(1));
        self.background(second, move |wizard, ()| {
            if wizard.visit == visit
                && let Some(Dialog::Begin { left }) = &mut wizard.dialog
            {
                *left = left.saturating_sub(1);
                wizard.count_down(visit);
            }
        });
    }

    fn start_slides(&mut self) {
        self.slide = 0;
        self.slide_timer += 1;
        // Without a window nothing waits, and the first slide stays.
        if self.remote.is_some() && self.slides().len() > 1 {
            self.turn_slides(self.slide_timer);
        }
    }

    fn turn_slides(&mut self, timer: u64) {
        let wait = || std::thread::sleep(SLIDE_STAYS);
        self.background(wait, move |wizard, ()| {
            if wizard.slide_timer == timer && wizard.page == Page::Progress {
                wizard.slide += 1;
                wizard.turn_slides(timer);
            }
        });
    }

    /// How the install ended, once it did.
    pub fn outcome(&self) -> Option<Outcome> {
        self.run.outcome
    }
}

/// The row for an image that isn't in the list.
pub(crate) const OTHER: &str = "other";

/// The first word of a name, with what a username can have.
fn suggest_username(fullname: &str) -> String {
    let first = fullname.to_lowercase();
    let first = first.split_whitespace().next().unwrap_or("");
    let fits = |c: &char| c.is_ascii_lowercase() || c.is_ascii_digit() || "_-".contains(*c);
    let name: String = first.chars().filter(fits).collect();
    name.trim_start_matches(|c: char| !c.is_ascii_lowercase())
        .into()
}
