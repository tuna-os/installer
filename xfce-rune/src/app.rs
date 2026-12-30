//! The wizard: what is chosen, which page is shown, and what is around the pages.

use bootc_shared::fishermand::Error;
use bootc_shared::hardware::GateKind;
use bootc_shared::model::DiskInfo;
use bootc_shared::readiness;
use bootc_shared::rules::InstallMode;
use rune_xfce::rune::edit::Key;
use rune_xfce::rune::{El, KeyEvent, col};
use rune_xfce::{App, Build, Button, Event, Handle, actions, dim, scrolled, window};
use serde_json::Value;

use crate::ask::Asked;
use crate::dialogs::{self, Dialog};
use crate::gate;
use crate::i18n::{tr, tr_with};
use crate::pages::account::Account;
use crate::pages::confirm::Confirm;
use crate::pages::disk::Candidate;
use crate::pages::encryption::Encryption;
use crate::pages::end::{Ended, RecoveryKey};
use crate::pages::image::Image;
use crate::pages::progress::Run;
use crate::pages::region::Regions;
use crate::pages::start::Network;
use crate::pages::{Page, end};
use crate::system::System;
use crate::trawl::trawl;

pub const APP_ID: &str = "org.tunaos.InstallerXfce";

pub struct Installer {
    pub system: System,
    handle: Option<Handle<Self>>,
    pub page: Page,
    pub gate: Option<GateKind>,
    pub dialog: Option<Dialog>,
    pub asked: Asked,
    /// How far the line at the top is filled. It stays when the install is over.
    pub fill: f32,

    pub slide: usize,
    pub regions: Regions,
    pub network: Network,
    pub accepted: bool,
    pub query: String,
    pub image: Option<Image>,
    pub candidates: Vec<Candidate>,
    pub disk: Option<String>,
    pub disk_error: String,
    pub mode: InstallMode,
    pub encryption: Encryption,
    pub account: Account,
    pub confirm: Confirm,
    pub run: Run,
    pub key: RecoveryKey,
    pub handoff_problem: String,
    pub ended: Option<Ended>,
    /// A recipe that was given, to install instead of what is chosen here.
    pub finished: Option<Value>,
}

impl Installer {
    pub fn new(system: System, handle: Option<Handle<Self>>) -> Self {
        Self {
            handle,
            page: Page::Welcome,
            gate: None,
            dialog: None,
            asked: Asked::default(),
            fill: 0.0,
            slide: 0,
            regions: Regions::new(&system.regions),
            network: Network::default(),
            accepted: false,
            query: String::new(),
            image: Image::at_start(&system),
            candidates: Vec::new(),
            disk: None,
            disk_error: String::new(),
            mode: InstallMode::Erase,
            encryption: Encryption::new(&system),
            account: Account::new(&system.brand.default_hostname),
            confirm: Confirm::default(),
            run: Run::default(),
            key: RecoveryKey::default(),
            handoff_problem: String::new(),
            ended: None,
            finished: None,
            system,
        }
    }

    /// Whether there is a window and not a test.
    pub fn is_running(&self) -> bool {
        self.handle.is_some()
    }

    pub fn handle(&self) -> Option<Handle<Self>> {
        self.handle.clone()
    }

    /// Runs `job` away from the window and `then` with what it gives. A test waits for it.
    pub fn background<T: Send + 'static>(
        &mut self,
        ev: &mut Event<'_>,
        job: impl FnOnce() -> T + Send + 'static,
        then: impl FnOnce(&mut Self, T, &mut Event<'_>) + Send + 'static,
    ) {
        let Some(handle) = self.handle.clone() else {
            return then(self, job(), ev);
        };
        std::thread::spawn(move || {
            let result = job();
            handle.update(move |app, ev| then(app, result, ev));
        });
    }

    /// [`Self::background`] for a job that asks the daemon. A failure is printed: its name says
    /// nothing to a person.
    pub fn ask_daemon<T: Send + 'static>(
        &mut self,
        ev: &mut Event<'_>,
        job: impl FnOnce() -> Result<T, Error> + Send + 'static,
        then: impl FnOnce(&mut Self, Option<T>, &mut Event<'_>) + Send + 'static,
    ) {
        self.background(
            ev,
            move || {
                job()
                    .inspect_err(|error| eprintln!("the daemon: {error}"))
                    .ok()
            },
            then,
        );
    }

    /// Says that the window is there, once it is known what it shows first.
    pub fn stamp(&self) {
        let shown = self.gate.map_or(self.page.id(), gate::id);
        readiness::stamp_first_frame(APP_ID, shown);
    }

    pub fn disk(&self) -> Option<&DiskInfo> {
        let path = self.disk.as_ref()?;
        let found = self.candidates.iter().find(|c| c.disk.path == *path);
        found.map(|c| &c.disk)
    }

    pub fn show(&mut self, page: Page, ev: &mut Event<'_>) {
        self.page = page;
        // The button that was pressed is on the next page too. With the focus still on it, a
        // second press of Enter would erase the disk.
        ev.tx.blur();
        page.enter(self, ev);
    }

    /// The pages this install stops at. The one it is on is one of them.
    fn steps(&self) -> Vec<Page> {
        Page::all()
            .filter(|page| *page == self.page || page.is_shown(self))
            .collect()
    }

    /// Goes on, when the page lets it.
    pub fn next(&mut self, ev: &mut Event<'_>) {
        if !self.page.can_continue(self) {
            return;
        }
        match self.page {
            Page::RecoveryKey => end::save_key(self, ev),
            Page::Confirm if self.must_erase() => {
                self.dialog = Some(Dialog::Erase { left: 3 });
                dialogs::count_down(self);
            }
            _ => self.advance(ev),
        }
    }

    /// Goes to the page after this one.
    pub fn advance(&mut self, ev: &mut Event<'_>) {
        let steps = self.steps();
        if let Some(page) = steps.into_iter().find(|page| *page > self.page) {
            self.show(page, ev);
        }
    }

    pub fn back(&mut self, ev: &mut Event<'_>) {
        let steps = self.steps();
        if let Some(page) = steps.into_iter().rev().find(|page| *page < self.page) {
            self.show(page, ev);
        }
    }

    fn has_buttons(&self) -> bool {
        !matches!(self.page, Page::Progress | Page::Handoff | Page::Done)
    }

    /// The line, and in words where it stands.
    fn head(&self, b: &Build<'_, Self>) -> El {
        let steps = self.steps();
        let at = steps
            .iter()
            .position(|page| *page == self.page)
            .unwrap_or(0);
        let words = tr_with(
            "Step {step} of {total} · {title}",
            &[
                ("step", &(at + 1).to_string()),
                ("total", &steps.len().to_string()),
                ("title", &self.page.title()),
            ],
        );
        let head = col()
            .w_full()
            .child(trawl(b, steps.len(), at, self.fill).my(6.0));
        // The last page says how it ended.
        match self.page {
            Page::Done => head,
            _ => head.child(dim(b, words).mx(18.0)),
        }
    }

    fn buttons(&self, b: &Build<'_, Self>) -> El {
        let brand = self.system.brand;
        let ready = self.page.can_continue(self);
        let words = match self.page {
            Page::Welcome => brand.text("welcome_button"),
            Page::Confirm => brand.text("confirm_button"),
            Page::RecoveryKey => tr("Done"),
            _ => tr("Next"),
        };
        let next = Button::new("next", words)
            .enabled(ready)
            .on_press(Self::next);
        let next = match self.page {
            Page::Confirm => next.destructive(),
            _ => next.suggested(),
        };
        let back = Button::new("back", tr("Back")).on_press(Self::back);
        // After the install there is no way back: it would start again.
        let can_go_back = !matches!(self.page, Page::Welcome | Page::RecoveryKey);
        let buttons = can_go_back.then(|| back.build(b)).into_iter();
        actions(buttons.chain([next.build(b)])).px(12.0).py(12.0)
    }
}

impl App for Installer {
    /// Enter goes on, except where that starts the install.
    fn key(&mut self, key: &KeyEvent, ev: &mut Event<'_>) -> bool {
        if self.gate.is_some() {
            if key.key == Key::Escape || key.key == Key::Enter {
                ev.close();
            }
            return true;
        }
        let goes_on = key.key == Key::Enter
            && self.dialog.is_none()
            && self.has_buttons()
            && self.page != Page::Confirm;
        if goes_on {
            self.next(ev);
        }
        goes_on
    }

    fn may_close(&mut self, _: &mut Event<'_>) -> bool {
        let installs = self.run.is_on();
        if installs {
            self.dialog = Some(Dialog::Exit);
        }
        !installs
    }

    fn view(&self, b: &mut Build<'_, Self>) -> El {
        if let Some(gate) = self.gate {
            let page = gate::view(gate, self, b);
            return window(b, page);
        }
        let page = self.page.view(self, b);
        let place = format!("page-{}", self.page.id());
        let mut all = col()
            .w_full()
            .h_full()
            .child(self.head(b))
            .child(scrolled(b, &place, false, page));
        if self.has_buttons() {
            all = all.child(self.buttons(b));
        }
        dialogs::view(self, b);
        window(b, all)
    }
}
