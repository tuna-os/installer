//! The window: which pages there are, moving between them, and what they all share.

use bootc_shared::hardware::{self, GateKind, Overrides};
use bootc_shared::image_catalog::ImageLeaf;
use bootc_shared::model::{self, Keyboard, Recipe};
use bootc_shared::readiness;
use bootc_shared::rules::InstallMode;
use bootc_shared::{branding, fishermand, validate};
use bootc_wizard::gate;
use rune_pantheon::rune::{El, ScrollSpec, col, el, row};
use rune_pantheon::{
    App, Build, Button, ButtonStyle, Event, Handle, Label, Style, SystemLook, window,
};
use serde_json::Value;

use crate::checks::Checks;
use crate::dialogs::{self, Asking};
use crate::i18n::{tr, tr_with};
use crate::install;
use crate::pages::{self, Page};
use crate::system::{self, System};
use crate::{autoinstall, gates};

pub const APP_ID: &str = "org.tunaos.InstallerPantheon";

const SHUTDOWN: &str = "io.systemd.Shutdown";

/// The filesystem of an image that names none.
const DEFAULT_FILESYSTEM: &str = "btrfs";
/// What to choose from for such an image.
const FILESYSTEMS: [&str; 4] = ["xfs", "ext4", "btrfs", "zfs"];

pub struct Installer {
    pub system: System,
    /// The installs go through fishermand, and not through fisherman's command.
    pub daemon: bool,
    pub checks: Checks,
    pub region: pages::region::State,
    pub network: pages::network::State,
    pub eula_accepted: bool,
    pub tour: usize,
    pub source: pages::source::State,
    /// The disk to install to, in the order of the probe.
    pub disk: Option<usize>,
    /// What the user picked for a disk with data and room.
    pub wipe: InstallMode,
    pub setup: pages::setup::State,
    pub identity: pages::identity::State,
    pub confirm: pages::confirm::State,
    pub install: install::State,
    pub recovery: pages::recovery::State,
    /// What went wrong on the handoff page or with the restart.
    pub failure: Option<String>,
    pub asking: Option<Asking>,
    /// What shows in place of the wizard, on a computer that lacks something.
    pub gate: Option<GateKind>,
    /// The gates that the user went past.
    pub overrides: Overrides,
    /// The recipe to install without the wizard.
    pub autoinstall: Option<String>,
    groups: Vec<String>,
    page: Page,
    handle: Option<Handle<Installer>>,
    dry_run: bool,
    /// Pictures are in light colours, whatever the session has.
    pictured: bool,
}

impl Installer {
    pub fn new(system: System, daemon: bool, handle: Option<Handle<Self>>) -> Self {
        let dry_run = std::env::var("TUNA_INSTALLER_DRY_RUN").unwrap_or_default();
        let mut app = Self {
            daemon,
            checks: Checks::default(),
            region: pages::region::State::new(&system),
            network: Default::default(),
            eula_accepted: false,
            tour: 0,
            source: pages::source::State::new(&system),
            disk: None,
            wipe: InstallMode::FreeSpace,
            setup: pages::setup::State::new(system.facts.tpm_usable, daemon),
            identity: Default::default(),
            confirm: Default::default(),
            install: Default::default(),
            recovery: Default::default(),
            failure: None,
            asking: None,
            gate: None,
            overrides: gate::overrides(),
            autoinstall: None,
            groups: model::groups_for(system.operator.as_ref()),
            page: Page::Welcome,
            handle,
            dry_run: !["", "0"].contains(&dry_run.as_str()),
            pictured: false,
            system,
        };
        app.pick_first_disk();
        app
    }

    pub fn page(&self) -> Page {
        self.page
    }

    /// Whether this is a running app, and not a test.
    pub fn is_live(&self) -> bool {
        self.handle.is_some()
    }

    pub fn handle(&self) -> Option<Handle<Self>> {
        self.handle.clone()
    }

    /// Whether to show an install without doing one, and without a change to the session. Tests
    /// don't do one either.
    pub fn is_demo(&self) -> bool {
        self.dry_run || !self.is_live()
    }

    pub fn start(&mut self, ev: &mut Event<'_>) {
        match self.autoinstall.take() {
            Some(recipe) => autoinstall::start(self, &recipe, ev),
            None => self.open(ev),
        }
        let shown = self.gate.map_or(self.page.flow_id(), gate::id);
        readiness::stamp_first_frame(APP_ID, shown);
    }

    /// Shows the wizard, unless this computer lacks something.
    pub fn open(&mut self, ev: &mut Event<'_>) {
        if self.pictured {
            return;
        }
        self.gate = gate::shut(&self.system.facts.unmet, &self.overrides);
        if self.gate.is_none() {
            self.go(self.page, ev);
        }
    }

    /// Shows a page out of turn, for a picture of it.
    pub fn picture(&mut self, page: Page) {
        self.pictured = true;
        self.page = page;
    }

    /// Runs `job` on a thread of its own and hands its result to `then`; in a test both run at
    /// once.
    pub fn background<T: Send + 'static>(
        &mut self,
        ev: &mut Event<'_>,
        job: impl FnOnce() -> T + Send + 'static,
        then: impl FnOnce(&mut Self, T, &mut Event<'_>) + Send + 'static,
    ) {
        let Some(handle) = self.handle.clone() else {
            then(self, job(), ev);
            return;
        };
        std::thread::spawn(move || {
            let result = job();
            handle.update(move |app, ev| then(app, result, ev));
        });
    }

    /// The pages of this install, the one that shows included.
    pub fn shown_pages(&self) -> Vec<Page> {
        let pages = Page::ORDER.into_iter();
        pages
            .filter(|p| *p == self.page || p.applies(self))
            .collect()
    }

    pub fn go(&mut self, page: Page, ev: &mut Event<'_>) {
        self.page = page;
        self.failure = None;
        if page == Page::Confirm {
            // Next has the focus from the page before. A second Enter must not erase the disk.
            ev.tx.blur();
        }
        self.enter(page, ev);
    }

    pub fn enter(&mut self, page: Page, ev: &mut Event<'_>) {
        pages::enter(self, page, ev);
    }

    fn neighbour(&self, forward: bool) -> Option<Page> {
        let shown = self.shown_pages();
        let at = shown.iter().position(|p| *p == self.page)?;
        let at = if forward { at + 1 } else { at.checked_sub(1)? };
        shown.get(at).copied()
    }

    pub fn advance(&mut self, ev: &mut Event<'_>) {
        if let Some(page) = self.neighbour(true) {
            self.go(page, ev);
        }
    }

    pub fn back(&mut self, ev: &mut Event<'_>) {
        if let Some(page) = self.neighbour(false) {
            self.go(page, ev);
        }
    }

    /// Goes on when the page has what it needs.
    pub fn next(&mut self, ev: &mut Event<'_>) {
        if !self.page.complete(self) {
            return;
        }
        match self.page {
            Page::Confirm if self.erase_is_forced() => dialogs::ask_erase(self, ev),
            Page::Confirm => install::start(self, None, ev),
            Page::Recovery => pages::recovery::leave(self, ev),
            _ => self.advance(ev),
        }
    }

    /// The image that decides how the disk is laid out: the picked one, or the running system.
    pub fn layout(&self) -> Option<ImageLeaf> {
        match self.source.picked? {
            pages::source::Pick::Live => self.system.live_leaf(),
            pages::source::Pick::Leaf(i) => Some(self.system.catalog.leaves[i].clone()),
        }
    }

    pub fn filesystems(&self) -> Vec<String> {
        match self.layout() {
            Some(leaf) if !leaf.filesystem.is_empty() || !leaf.filesystems.is_empty() => {
                leaf.filesystem_choices()
            }
            _ => FILESYSTEMS.map(String::from).into(),
        }
    }

    /// The picked filesystem, or the one that the image asks for.
    pub fn filesystem(&self) -> String {
        if let Some(picked) = &self.setup.filesystem {
            return picked.clone();
        }
        let asked = self.layout().map(|leaf| leaf.filesystem);
        let asked = asked.filter(|f| !f.is_empty());
        let default = asked.unwrap_or_else(|| DEFAULT_FILESYSTEM.into());
        let choices = self.filesystems();
        match choices.contains(&default) {
            true => default,
            false => choices[0].clone(),
        }
    }

    /// Whether the installer makes the first account.
    pub fn needs_account(&self) -> bool {
        match self.source.picked {
            Some(pages::source::Pick::Leaf(i)) => self.system.catalog.leaves[i].needs_user_creation,
            Some(pages::source::Pick::Live) => {
                let live = &self.system.facts.live_image;
                self.system.catalog.needs_user_creation(live)
            }
            None => true,
        }
    }

    pub fn hostname(&self) -> String {
        let typed = self.identity.hostname.clone();
        typed.unwrap_or_else(|| {
            let picked = match self.source.picked {
                Some(pages::source::Pick::Leaf(i)) => {
                    self.system.catalog.leaves[i].default_hostname.clone()
                }
                _ => String::new(),
            };
            match picked.is_empty() {
                true => branding::get().default_hostname.clone(),
                false => picked,
            }
        })
    }

    /// What the user chose, as fisherman takes it, but for the source that the confirm page
    /// picks.
    pub fn recipe(&self) -> Recipe {
        let mut recipe = Recipe {
            distro_id: branding::get().id.clone(),
            ..Recipe::default()
        };
        if let Some(leaf) = self.layout() {
            recipe.apply_leaf(&leaf, &self.system.machine());
        }
        if self.source.picked == Some(pages::source::Pick::Live) {
            // No image: fisherman then installs the running system, with its Flatpaks, and knows
            // what updates follow.
            recipe.image.clear();
            recipe.target_imgref.clear();
            recipe.flatpaks = None;
            recipe.flatpak_var_path.clear();
            recipe.image_type.clear();
        }
        recipe.choose_filesystem(&self.filesystem());
        recipe.btrfs_subvolumes &= self.setup.subvolumes;
        recipe.disk = self.picked_disk().map_or(String::new(), |d| d.path.clone());
        recipe.choose_encryption(&self.setup.encryption);
        if validate::needs_passphrase(&self.setup.encryption) {
            recipe.encryption.passphrase = self.setup.passphrase.clone();
        }
        recipe.hostname = self.hostname();
        if self.needs_account() {
            let id = &self.identity;
            recipe.user = model::user_block(&id.username, &id.fullname, &id.password, &self.groups);
        }
        recipe.locale = self.region.language.value().into();
        recipe.timezone = self.region.timezone.value().into();
        let layout = self.region.keyboard.value();
        recipe.keyboard = (!layout.is_empty()).then(|| Keyboard {
            layout: layout.into(),
            ..Keyboard::default()
        });
        recipe
    }

    /// The image the install downloads. Empty for the running system.
    pub fn image(&self) -> String {
        self.recipe().image
    }

    /// Whether the install downloads something.
    pub fn needs_network(&self) -> bool {
        let live = self.source.picked == Some(pages::source::Pick::Live);
        let here = &self.system.facts.offline_images;
        !(live || self.confirm.reuse || here.contains(&self.image()))
    }

    pub fn power_off(&mut self, ev: &mut Event<'_>) {
        if self.is_demo() {
            return;
        }
        if !self.daemon {
            bootc_wizard::system::spawn(&hardware::poweroff_command());
            return;
        }
        let job = || {
            let mut conn = system::daemon(SHUTDOWN)?;
            fishermand::power_off(&mut conn, false).map_err(|e| e.to_string())
        };
        self.background(ev, job, |_, result, _| {
            if let Err(error) = result {
                eprintln!("the daemon can't power off: {error}");
                bootc_wizard::system::spawn(&hardware::poweroff_command());
            }
        });
    }

    /// Restarts, or says why it can't.
    pub fn restart(&mut self, ev: &mut Event<'_>) {
        self.failure = None;
        if self.is_demo() {
            return;
        }
        let daemon = self.daemon;
        let job = move || match daemon {
            true => {
                let mut conn = system::daemon(SHUTDOWN)?;
                fishermand::reboot(&mut conn, false).map_err(|e| e.to_string())
            }
            false => match system::run_on_host(&["systemctl", "reboot"]) {
                Some(0) => Ok(()),
                code => Err(format!("systemctl reboot ended with {code:?}")),
            },
        };
        self.background(ev, job, |app, result: Result<(), String>, _| {
            if let Err(error) = result {
                eprintln!("no restart: {error}");
                app.asking = None;
                app.failure = Some(tr("Cannot restart right now. Try again."));
            }
        });
    }

    /// Every way out comes here.
    pub fn close(&mut self, ev: &mut Event<'_>) {
        match self.install.is_running() {
            true => self.asking = Some(Asking::Exit),
            false => ev.close(),
        }
    }

    fn nav(&self, b: &Build<'_, Self>) -> El {
        let can = self.page.complete(self);
        let confirm = self.page == Page::Confirm;
        let label = match self.page {
            Page::Welcome => branding::text("welcome_button"),
            Page::Confirm => branding::text("confirm_button"),
            Page::Recovery => tr("Done"),
            _ => tr("Next"),
        };
        let next = Button::new("next", label)
            .style(match (confirm, can) {
                (true, _) => ButtonStyle::Destructive,
                (false, true) => ButtonStyle::Suggested,
                (false, false) => ButtonStyle::Regular,
            })
            .enabled(can)
            // Enter must not start the install.
            .default(!confirm)
            .on_press(|app: &mut Self, ev| app.next(ev));
        let mut nav = row().w_full().px(12.0).py(12.0).gap(6.0);
        if !matches!(self.page, Page::Welcome | Page::Recovery) {
            let back = Button::new("back", tr("Back"));
            nav = nav.child(back.on_press(|app: &mut Self, ev| app.back(ev)).build(b));
        }
        nav.child(el().grow(1.0)).child(next.build(b))
    }

    /// Where the user is, in words.
    fn step(&self) -> String {
        let shown = self.shown_pages();
        let at = shown.iter().position(|p| *p == self.page).unwrap_or(0);
        tr_with(
            "Step {step} of {total} · {title}",
            &[
                ("step", &(at + 1).to_string()),
                ("total", &shown.len().to_string()),
                ("title", &self.page.step_title()),
            ],
        )
    }
}

/// The title of every window.
pub fn title() -> String {
    tr_with("{product} Installer", &[("product", branding::name())])
}

impl App for Installer {
    fn look(&self, system: SystemLook) -> SystemLook {
        SystemLook {
            dark: system.dark && !self.pictured,
            ..system
        }
    }

    fn may_close(&mut self, ev: &mut Event<'_>) -> bool {
        self.close(ev);
        false
    }

    fn view(&self, b: &mut Build<'_, Self>) -> El {
        if let Some(gate) = self.gate {
            let gate = gates::view(self, gate, b);
            return window(b, &title(), gate);
        }
        let mut content = col().w_full().h_full();
        if self.page != Page::Done {
            let step = Label::new(self.step()).dim().build(b);
            content = content.child(row().w_full().px(12.0).pt(6.0).child(step));
        }
        let page = pages::view(self, b).w_full().px(12.0).py(12.0).gap(12.0);
        let page = match self.page.fills_window() {
            true => page
                .h_full()
                .min_h(260.0 * Style::new(b.look).look.text_scale),
            false => page.min_h_frac(1.0),
        };
        content = content.child(
            col()
                // Each page starts at its top.
                .key(format!("page-{}", self.page.name()))
                .w_full()
                .grow(1.0)
                .shrink()
                .flex_basis(0.0)
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .child(page),
        );
        if self.page.has_next() {
            content = content.child(self.nav(b));
        }
        dialogs::show(self, b);
        window(b, &title(), content)
    }
}

/// The recipe that goes to fisherman.
impl Installer {
    pub fn install_recipe(&self) -> Value {
        self.confirm.with_source(&self.recipe().for_fisherman())
    }
}
