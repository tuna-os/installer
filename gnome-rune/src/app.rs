//! The window: which pages there are, moving between them, and the work behind them.

use adw::prelude::*;
use adw::rune::edit::KeyEvent;
use adw::ui::{Signal, Ui, UiApp};
use adw::{AboutDialog, Event, Handle, Preferences};
use bootc_shared::hardware::{GateKind, Overrides};
use bootc_shared::readiness;

use crate::autoinstall;
use crate::checks::Checks;
use crate::credits;
use crate::files;
use crate::gate;
use crate::i18n::tr;
use crate::pages::{self, Page};
use crate::preview;
use crate::recipe::Choices;
use crate::system::{self, System};

pub struct Installer {
    pub ui: Ui,
    pub system: System,
    pub choices: Choices,
    pub checks: Checks,
    pub timezone: pages::timezone::State,
    pub connection: pages::connection::State,
    pub image: pages::image::State,
    pub companion: pages::companion::State,
    pub disk: pages::disk::State,
    pub encryption: pages::encryption::State,
    pub user: pages::user::State,
    pub confirm: pages::confirm::State,
    pub progress: pages::progress::State,
    /// The recipe to install without the wizard.
    pub autoinstall: Option<String>,
    /// What shows in place of the wizard, on a computer that lacks something.
    pub gate: Option<GateKind>,
    /// The gates that the user went past.
    pub overrides: Overrides,
    handle: Option<Handle<Installer>>,
    /// The pages this run has, in order; the ones that don't apply are not shown.
    pages: Vec<Page>,
    page: Page,
    about: bool,
    /// Pictures are in light colours, whatever the session has.
    pictured: bool,
}

impl Installer {
    pub fn new(system: System, handle: Option<Handle<Installer>>) -> Self {
        let mut pages: Vec<Page> = Vec::new();
        for step in &system.steps {
            match Page::of_template(&step.template) {
                Some(page) if !pages.contains(&page) => pages.push(page),
                Some(_) => {}
                None => eprintln!("step {}: no page for {:?}", step.key, step.template),
            }
        }
        pages.extend(Page::LAST);
        let mut app = Self {
            ui: files::load(),
            system,
            choices: Choices::default(),
            checks: Checks::default(),
            timezone: Default::default(),
            connection: Default::default(),
            image: Default::default(),
            companion: Default::default(),
            disk: Default::default(),
            encryption: Default::default(),
            user: Default::default(),
            confirm: Default::default(),
            progress: Default::default(),
            autoinstall: None,
            gate: None,
            overrides: gate::overrides(),
            handle,
            page: pages[0],
            pages,
            about: false,
            pictured: false,
        };
        for page in app.pages.clone() {
            app.ui.append("carousel", page.class(), page.id());
            if page.has_next() {
                app.ui.connect(&page.inner("btn_next"), "clicked", "next");
            }
            page.build(&mut app);
        }
        for (button, handler) in [
            ("btn_back", "back"),
            ("btn_next", "next"),
            ("btn_exit", "exit"),
            ("btn_about", "about"),
            ("btn_credits", "credits"),
        ] {
            app.ui.connect(button, "clicked", handler);
        }
        gate::build(&mut app);
        files::fill_page_headers(&mut app.ui);
        app.relabel();
        app
    }

    pub fn page(&self) -> Page {
        self.page
    }

    /// Whether this is a running app, and not a test.
    pub fn is_live(&self) -> bool {
        self.handle.is_some()
    }

    pub fn handle(&self) -> Option<Handle<Installer>> {
        self.handle.clone()
    }

    /// Whether to show an install without doing one. Tests don't do one either.
    pub fn is_demo(&self) -> bool {
        let demo = std::env::var("BOOTC_DEMO").unwrap_or_default();
        !self.is_live() || !["", "0"].contains(&demo.as_str())
    }

    pub fn is_pictured(&self) -> bool {
        self.pictured
    }

    pub fn start(&mut self, ev: &mut Event<'_>) {
        match self.autoinstall.clone() {
            Some(recipe) => autoinstall::start(self, recipe, ev),
            None => self.open(ev),
        }
        let shown = self.gate.map_or(self.page.id(), gate::id);
        readiness::stamp_first_frame(&system::app_id(), shown);
    }

    /// Shows the wizard, unless this computer lacks something.
    pub fn open(&mut self, ev: &mut Event<'_>) {
        if !self.pictured {
            self.gate = gate::shut(&self.system.facts.unmet, &self.overrides);
        }
        if self.gate.is_none() {
            self.page.enter(self, ev);
        }
        self.refresh();
    }

    /// Shows a gate, for a picture of it.
    pub fn preview_gate(&mut self, gate: GateKind) {
        self.pictured = true;
        self.gate = Some(gate);
    }

    /// Opens a page out of turn, for a picture of it.
    pub fn preview(&mut self, page: Page, ev: &mut Event<'_>) {
        if !self.pages.contains(&page) {
            self.ui.append("carousel", page.class(), page.id());
            self.pages.insert(self.pages.len() - Page::LAST.len(), page);
            page.build(self);
            files::fill_page_headers(&mut self.ui);
        }
        preview::fill(self, page, ev);
        self.pictured = true;
        self.page = page;
        self.refresh();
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
            handle.update(move |app, ev| {
                then(app, result, ev);
                app.refresh();
            });
        });
    }

    fn shown(&self) -> Vec<Page> {
        let pages = self.pages.iter().copied();
        pages
            .filter(|p| *p == self.page || p.applies(self))
            .collect()
    }

    /// Writes again what code, not the files, says in the language of the interface.
    pub fn relabel(&mut self) {
        for page in self.pages.clone() {
            page.relabel(self);
        }
        self.refresh();
    }

    /// Brings the header bar up to date with the page.
    pub fn refresh(&mut self) {
        let shown = self.shown();
        let at = shown.iter().position(|p| *p == self.page).unwrap_or(0);
        self.ui.arrange("carousel", shown.iter().map(|p| p.id()));
        self.ui.set("carousel", "position", at as f64);
        let last = Page::LAST.contains(&self.page);
        let back = at > 0 && (!last || self.page == Page::Confirm);
        self.ui.set("btn_back", "visible", back);
        self.ui
            .set("carousel_indicator_dots", "visible", at > 0 && !last);
        self.ui
            .set("btn_next", "visible", !last && self.page.has_next());
        self.ui
            .set("btn_next", "sensitive", self.page.complete(self));
        self.ui.set(
            "confirm/btn_confirm",
            "sensitive",
            Page::Confirm.complete(self),
        );
    }

    pub fn go(&mut self, page: Page, ev: &mut Event<'_>) {
        if page != Page::Companion {
            pages::companion::stop(self);
        }
        self.page = page;
        self.refresh();
        page.enter(self, ev);
        self.refresh();
    }

    fn neighbour(&self, forward: bool) -> Option<Page> {
        let shown = self.shown();
        let at = shown.iter().position(|p| *p == self.page)?;
        let at = if forward { at + 1 } else { at.checked_sub(1)? };
        shown.get(at).copied()
    }

    /// Goes on when the page has what it needs.
    pub fn next(&mut self, ev: &mut Event<'_>) {
        if self.page.has_next() && self.page.complete(self) && self.page.leave(self, ev) {
            self.advance(ev);
        }
    }

    pub fn advance(&mut self, ev: &mut Event<'_>) {
        if let Some(page) = self.neighbour(true) {
            self.connection.going_back = false;
            self.go(page, ev);
        }
    }

    pub fn back(&mut self, ev: &mut Event<'_>) {
        if let Some(page) = self.neighbour(false) {
            self.connection.going_back = true;
            self.go(page, ev);
        }
    }

    /// The image an install would download with what is picked so far.
    pub fn image_to_download(&self) -> String {
        self.system.source(&self.choices).install
    }

    /// Every way out comes here: the button, Ctrl+Q and what the desktop has to close windows.
    fn ask_exit(&mut self, ev: &mut Event<'_>) {
        if self.gate.is_some() {
            return ev.close();
        }
        let body = match self.progress.running {
            true => tr(
                "An installation is in progress. If you exit now, the installer stops it, and \
                 the disk can be left without a system that starts.",
            ),
            false if self.page == Page::Done => return ev.close(),
            false => tr("Any progress will be lost."),
        };
        self.ui.set("exit_dialog", "body", body);
        self.ui.present("exit_dialog");
    }
}

impl UiApp for Installer {
    fn ui(&mut self) -> &mut Ui {
        &mut self.ui
    }

    fn signal(&mut self, signal: &Signal, ev: &mut Event<'_>) {
        match signal.handler.as_str() {
            "next" => self.next(ev),
            "back" => self.back(ev),
            "exit" => self.ask_exit(ev),
            "exit_response" if signal.detail.as_deref() == Some("exit") => {
                pages::progress::cancel(self, ev);
                ev.close();
            }
            "cancel_response" if signal.detail.as_deref() == Some("stop") => {
                pages::progress::cancel(self, ev);
            }
            "gate" => gate::pressed(self, ev),
            "credits" => credits::show(self),
            "about" => self.about = true,
            handler => {
                // `page.what` or `page.what:which`.
                let (page, what) = handler.split_once('.').unwrap_or((handler, ""));
                let (what, which) = what.split_once(':').unwrap_or((what, ""));
                if let Some(page) = Page::find(page) {
                    page.signal(self, what, which, ev);
                }
            }
        }
        self.refresh();
    }
}

impl App for Installer {
    fn preferences(&self, system: Preferences) -> Preferences {
        Preferences {
            dark: system.dark && !self.pictured,
            ..system
        }
    }

    fn key(&mut self, key: &KeyEvent, ev: &mut Event<'_>) -> bool {
        let quits = key.is_command('q');
        if quits {
            self.ask_exit(ev);
        }
        quits
    }

    fn may_close(&mut self, ev: &mut Event<'_>) -> bool {
        self.ask_exit(ev);
        false
    }

    fn view(&self, _: &ViewCx) -> Window<Self> {
        if let Some(gate) = self.gate {
            return self.ui.window(gate::class(gate));
        }
        let window = self.ui.window("BootcWindow");
        if !self.about {
            return window;
        }
        let brand = &self.system.brand;
        let (name, version) = (tr("bootc Installer"), env!("CARGO_PKG_VERSION"));
        let mut about = AboutDialog::new(name, system::APP_ICON, &brand.vendor, version)
            .license("GPL-3.0")
            .on_close(|app: &mut Self, _| app.about = false);
        if !brand.home_url.is_empty() {
            about = about.link(tr("Website"), &brand.home_url);
        }
        window.dialog(Some(about))
    }
}

#[cfg(test)]
mod tests {
    use adw::testing::Tester;
    use bootc_shared::{branding, image_catalog, probe};

    use super::*;
    use crate::pages::{disk, keyboard, language, progress, recovery_key};
    use crate::recipe::Image;

    /// The wizard on the laptop of the probe's fixtures, with the images of the screenshots.
    fn wizard() -> Tester<Installer> {
        wizard_on(false)
    }

    /// On live media the image is the one that runs.
    fn wizard_on(live: bool) -> Tester<Installer> {
        let recipe: serde_json::Value =
            serde_json::from_str(include_str!("../../recipe.json")).unwrap();
        let laptop = include_str!("../../shared/probe/fixtures/laptop.json");
        let images = include_str!("../../shared/walkthrough/capture-catalog.json");
        let mut facts = probe::parse(laptop).unwrap();
        facts.is_live = live;
        let system = System::new(
            recipe.as_object().unwrap().clone(),
            branding::from_sources(None, Some("ID=hatos\nNAME=\"Hat OS\"\n"), ""),
            facts,
            image_catalog::parse_manifest(images).unwrap(),
        );
        Tester::new(Installer::new(system, None), (900.0, 1000.0))
    }

    /// Goes to a page, filling in the ones before it.
    fn go_to(t: &mut Tester<Installer>, page: Page) {
        for _ in 0..Page::LAST.len() + 12 {
            if t.app().page() == page {
                return;
            }
            t.act(|app, ev| match app.page() {
                Page::Welcome | Page::Connection => app.advance(ev),
                Page::Language => {
                    let german = language::all()
                        .iter()
                        .position(|(id, _)| id == "de_DE.UTF-8");
                    language::pick(app, german.unwrap(), ev);
                    app.next(ev);
                }
                Page::Keyboard => {
                    app.choices.keyboard = Some(keyboard::Layout::of_id("de"));
                    app.next(ev);
                }
                Page::Timezone => {
                    crate::pages::timezone::pick_name(app, "Europe/Berlin", ev);
                    app.next(ev);
                }
                Page::Disk => {
                    disk::pick(app, 0);
                    app.next(ev);
                    page_signal(app, Page::Disk, "apply", ev);
                }
                Page::Encryption => {
                    app.ui
                        .set("encryption/encryption_pass_entry", "text", "correct horse");
                    app.ui.set(
                        "encryption/encryption_pass_entry_confirm",
                        "text",
                        "correct horse",
                    );
                    page_signal(app, Page::Encryption, "typed", ev);
                    app.next(ev);
                }
                Page::User => {
                    app.ui.set("user/fullname_entry", "text", "Ada Example");
                    page_signal(app, Page::User, "name", ev);
                    app.ui.set("user/password_entry", "text", "password1");
                    app.ui
                        .set("user/password_confirmation", "text", "password1");
                    app.next(ev);
                }
                _ => app.next(ev),
            });
        }
        panic!("stuck at {:?} on the way to {page:?}", t.app().page());
    }

    fn page_signal(app: &mut Installer, page: Page, what: &str, ev: &mut Event<'_>) {
        page.signal(app, what, "", ev);
        app.refresh();
    }

    #[test]
    fn from_the_welcome_to_a_running_system() {
        let mut t = wizard();
        go_to(&mut t, Page::Confirm);
        assert!(t.reads("Europe/Berlin"));
        assert!(t.reads("de_DE.UTF-8"));
        let choices = t.app().choices.clone();
        assert!(
            matches!(choices.image, Image::Listed(_)),
            "{:?}",
            choices.image
        );
        t.act(|app, ev| page_signal(app, Page::Confirm, "install", ev));
        assert_eq!(t.app().page(), Page::Progress);
        t.act(|app, ev| {
            progress::line(
                app,
                r#"{"type":"step","step":1,"total_steps":4,"step_name":"x"}"#,
            );
            progress::line(app, r#"{"type":"recovery_key","key":"abcd-efgh"}"#);
            progress::over(app, Some(0), ev);
        });
        assert_eq!(t.app().page(), Page::RecoveryKey);
        assert!(t.reads("abcd-efgh"));
        t.act(|app, ev| recovery_key::signal(app, "continue", ev));
        assert_eq!(
            t.app().page(),
            Page::RecoveryKey,
            "the key is not saved yet"
        );
        t.act(|app, ev| {
            app.ui.set("recovery-key/ack_check", "active", true);
            recovery_key::signal(app, "continue", ev);
        });
        assert_eq!(t.app().page(), Page::Done);
        assert!(!t.app().progress.log.contains("abcd-efgh"));
    }

    #[test]
    fn any_other_image_can_be_typed() {
        let mut t = wizard();
        go_to(&mut t, Page::Image);
        assert!(matches!(t.app().choices.image, Image::Listed(_)));
        let key = |t: &Tester<Installer>, id: &str| t.app().ui.key(id).unwrap();
        let row = key(&t, "image/row_custom");
        t.click(&row);
        assert_eq!(t.app().choices.image, Image::Medium);
        let entry = key(&t, "image/image_url_entry") + "-entry";
        t.click(&entry);
        t.type_text("ghcr.io/example/other:1");
        assert_eq!(
            t.app().choices.image,
            Image::Custom("ghcr.io/example/other:1".into())
        );
    }

    #[test]
    fn live_media_install_what_they_run() {
        let mut t = wizard_on(true);
        go_to(&mut t, Page::Confirm);
        assert_eq!(t.app().choices.image, Image::Medium);
        assert!(!t.app().pages.contains(&Page::Image));
        assert_eq!(t.app().system.image(), "ghcr.io/example/os:stable");
        assert!(t.app().system.build(&t.app().choices).is_ok());
    }

    #[test]
    fn nothing_goes_on_without_a_disk() {
        let mut t = wizard();
        go_to(&mut t, Page::Disk);
        assert!(!t.app().ui.bool("btn_next", "sensitive"));
        t.act(|app, ev| app.next(ev));
        assert_eq!(t.app().page(), Page::Disk);
        // The confirm page refuses it too.
        t.act(|app, ev| {
            app.go(Page::Confirm, ev);
            page_signal(app, Page::Confirm, "install", ev);
        });
        assert_eq!(t.app().page(), Page::Confirm);
    }

    #[test]
    fn passphrases_have_to_match() {
        let mut t = wizard();
        go_to(&mut t, Page::Encryption);
        t.act(|app, ev| {
            app.ui
                .set("encryption/encryption_pass_entry", "text", "correct horse");
            app.ui.set(
                "encryption/encryption_pass_entry_confirm",
                "text",
                "battery",
            );
            page_signal(app, Page::Encryption, "typed", ev);
        });
        assert!(!t.app().ui.bool("btn_next", "sensitive"));
        assert!(t.reads("The passwords do not match."));
    }

    #[test]
    fn a_stopped_install_can_be_tried_again() {
        let mut t = wizard();
        go_to(&mut t, Page::Confirm);
        t.act(|app, ev| page_signal(app, Page::Confirm, "install", ev));
        t.act(progress::cancel);
        assert_eq!(t.app().page(), Page::Done);
        assert!(t.app().ui.bool("done/btn_retry", "visible"));
        assert!(!t.app().ui.bool("done/btn_reboot", "visible"));
        t.act(|app, ev| page_signal(app, Page::Done, "retry", ev));
        assert_eq!(t.app().page(), Page::Confirm);
        t.act(|app, ev| page_signal(app, Page::Confirm, "install", ev));
        assert_eq!(t.app().page(), Page::Progress);
    }

    #[test]
    fn an_image_with_its_own_first_user_skips_the_account() {
        let mut t = wizard();
        let beta = |app: &Installer| {
            let mut leaves = app.system.catalog.leaves.iter();
            leaves.find(|l| !l.needs_user_creation).unwrap().clone()
        };
        t.act(|app, _| app.choices.image = Image::Listed(Box::new(beta(app))));
        assert!(!Page::User.applies(t.app()));
    }

    #[test]
    fn the_gates_come_before_the_wizard() {
        let mut t = wizard();
        let key = |t: &Tester<Installer>, id: &str| t.app().ui.key(id).unwrap();
        t.act(|app, ev| {
            app.system.facts.unmet = vec!["cpu".into(), "ram".into()];
            app.overrides = Overrides::default();
            app.open(ev);
        });
        assert_eq!(t.app().gate, Some(GateKind::Ram));
        let button = key(&t, "BootcRamWindow/btn_continue");
        t.click(&button);
        assert_eq!(t.app().gate, Some(GateKind::Cpu));
        let button = key(&t, "BootcCpuWindow/btn_continue");
        t.click(&button);
        assert_eq!(t.app().gate, None);
        assert_eq!(t.app().page(), Page::Welcome);
        t.act(|app, ev| {
            app.system.facts.unmet = vec!["uefi".into()];
            app.open(ev);
        });
        assert_eq!(t.app().gate, Some(GateKind::Unsupported));
        assert!(t.has(&key(&t, "BootcUnsupportedWindow/btn_poweroff")));
    }

    #[test]
    fn closing_the_window_asks_first() {
        let mut t = wizard();
        t.act(|app, ev| assert!(!app.may_close(ev)));
        assert!(t.reads("Any progress will be lost."));
    }

    /// The account and the hostname come from the phone, and once.
    #[test]
    fn a_phone_fills_in_the_account() {
        let sent = crate::companion::Submission {
            fullname: "Ada Example".into(),
            username: "countess".into(),
            password: "password1".into(),
            hostname: "engine".into(),
        };
        let mut t = wizard();
        go_to(&mut t, Page::Companion);
        t.act(|app, ev| pages::companion::receive(app, sent, ev));
        assert_eq!(t.app().page(), Page::Disk);
        go_to_user(&mut t);
        let text = |t: &Tester<Installer>, id: &str| t.app().ui.string(id, "text");
        assert_eq!(text(&t, "disk/hostname_entry"), "engine");
        assert_eq!(text(&t, "user/username_entry"), "countess");
        assert_eq!(text(&t, "user/fullname_entry"), "Ada Example");
        assert!(t.app().companion.received.is_none());
        t.act(|app, ev| app.next(ev));
        assert_eq!(t.app().page(), Page::Confirm);
    }

    fn go_to_user(t: &mut Tester<Installer>) {
        while t.app().page() != Page::User {
            let next = t.app().page();
            t.act(|app, ev| match next {
                Page::Disk => {
                    disk::pick(app, 0);
                    app.next(ev);
                    page_signal(app, Page::Disk, "apply", ev);
                }
                _ => app.advance(ev),
            });
        }
    }

    #[test]
    fn a_recipe_that_cannot_be_read_ends_on_the_last_page() {
        let mut t = wizard();
        t.act(|app, ev| {
            app.autoinstall = Some("/nowhere/recipe.json".into());
            app.start(ev);
        });
        assert_eq!(t.app().page(), Page::Done);
        assert!(t.reads("The recipe file /nowhere/recipe.json cannot be read"));
    }
}
