//! Keyboard, language and time zone, and whether there is a network.

use std::rc::Rc;
use std::time::Duration;

use bootc_shared::fishermand;
use bootc_shared::model::{Keyboard, Recipe};
use bootc_shared::names;
use bootc_shared::preflight::SessionRegion;
use rune_dux::rune_desktop::Event;

use crate::app::Installer;
use crate::host::Session;
use crate::i18n::{tr, trf};

/// One setting: what the session has, what it can be, and what its field says.
#[derive(Clone, Debug)]
pub struct Setting {
    pub now: String,
    ids: Vec<String>,
    /// What a person reads for each of `ids`.
    pub names: Rc<[String]>,
    pub shown: String,
    name: fn(&str) -> String,
}

impl Setting {
    fn new(name: fn(&str) -> String) -> Self {
        Self {
            now: String::new(),
            ids: Vec::new(),
            names: Rc::new([]),
            shown: String::new(),
            name,
        }
    }

    /// The session's own value is an option too, when the list doesn't have it.
    pub fn load(&mut self, now: String, mut ids: Vec<String>) {
        if !now.is_empty() && !ids.contains(&now) {
            ids.insert(0, now.clone());
        }
        self.shown = self.name_of(&now);
        self.names = ids.iter().map(|id| self.name_of(id)).collect();
        (self.now, self.ids) = (now, ids);
    }

    pub fn name_of(&self, id: &str) -> String {
        (self.name)(id)
    }

    /// The value in the field when it isn't the session's, or nothing. One can type an id.
    fn change(&self) -> String {
        let shown = self.shown.trim();
        let at = self.names.iter().position(|name| name == shown);
        let id = at.map_or(shown, |at| &self.ids[at]);
        if id == self.now { "" } else { id }.to_owned()
    }
}

/// The name of a layout, without the layout itself, which `names::keymap` puts after it.
fn layout_name(layout: &str) -> String {
    let name = names::keymap(layout);
    let end = format!(" ({layout})");
    name.strip_suffix(&end).unwrap_or(&name).to_owned()
}

#[derive(Clone, Debug)]
pub struct Region {
    pub loaded: bool,
    /// Something is being applied.
    pub busy: bool,
    pub keyboard: Setting,
    pub language: Setting,
    pub timezone: Setting,
    /// Whether the installed system may find out where it is. None until the user said.
    pub location: Option<bool>,
    /// What the live session and the daemon could not do.
    pub warning: String,
    pub target_warning: String,
    /// What the recipe gets, and what the installed system has in the end.
    pub install: SessionRegion,
    pub target: SessionRegion,
}

impl Default for Region {
    fn default() -> Self {
        Self {
            loaded: false,
            busy: false,
            keyboard: Setting::new(layout_name),
            language: Setting::new(names::language),
            timezone: Setting::new(names::timezone),
            location: None,
            warning: String::new(),
            target_warning: String::new(),
            install: SessionRegion::default(),
            target: SessionRegion::default(),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Network {
    /// None until the first check has ended.
    pub online: Option<bool>,
    pub checking: bool,
    /// The desktop has no tool for its network.
    pub no_tool: bool,
    /// Counts the checks: only the last one is heard.
    asked: u64,
}

fn is_empty(region: &SessionRegion) -> bool {
    region.keyboard.is_empty() && region.locale.is_empty() && region.timezone.is_empty()
}

/// Puts a region where the recipe has it.
pub fn write(region: &SessionRegion, recipe: &mut Recipe) {
    recipe.locale.clone_from(&region.locale);
    recipe.timezone.clone_from(&region.timezone);
    recipe.keyboard = (!region.keyboard.is_empty()).then(|| Keyboard {
        layout: region.keyboard.clone(),
        ..Default::default()
    });
}

impl Region {
    pub fn load(&mut self, session: Session) {
        self.loaded = true;
        self.keyboard.load(session.now.keyboard, session.keymaps);
        self.language.load(session.now.locale, session.locales);
        self.timezone.load(session.now.timezone, session.timezones);
    }

    fn changes(&self) -> SessionRegion {
        SessionRegion {
            keyboard: self.keyboard.change(),
            locale: self.language.change(),
            timezone: self.timezone.change(),
        }
    }

    /// The changes, and what the session has for the rest.
    fn effective(&self) -> SessionRegion {
        let changes = self.changes();
        let or = |change: String, now: &Setting| match change.is_empty() {
            true => now.now.clone(),
            false => change,
        };
        SessionRegion {
            keyboard: or(changes.keyboard, &self.keyboard),
            locale: or(changes.locale, &self.language),
            timezone: or(changes.timezone, &self.timezone),
        }
    }
}

impl Installer {
    pub fn load_region(&mut self, ev: &mut Event<'_>) {
        let host = self.host.clone();
        self.region.loaded = false;
        let job = move || host.session();
        self.background(ev, Duration::ZERO, job, |app, session, _| {
            app.region.load(session);
        });
    }

    /// Before both answers are here the wizard knows neither the values nor who takes them.
    pub fn region_ready(&self) -> bool {
        self.probed && self.region.loaded && !self.region.busy
    }

    /// Applies what changed to the live session, tells the daemon, and goes on whatever they say.
    pub fn leave_region(&mut self, ev: &mut Event<'_>) {
        let changes = self.region.changes();
        self.region.target = self.region.effective();
        self.region.warning.clear();
        self.region.install = match self.is_live() {
            true => self.region.target.clone(),
            false => changes.clone(),
        };
        self.check_fields(ev);
        // An installed system keeps its own settings.
        if !self.is_live() || is_empty(&changes) {
            self.send_region(ev);
            return;
        }
        self.region.busy = true;
        let host = self.host.clone();
        let sent = changes.clone();
        let job = move || host.apply_session(&sent);
        self.background(ev, Duration::ZERO, job, |app, result, ev| {
            app.region.busy = false;
            match result {
                Ok(()) => {
                    let target = app.region.target.clone();
                    app.region.keyboard.now = target.keyboard;
                    app.region.language.now = target.locale;
                    app.region.timezone.now = target.timezone;
                }
                Err(why) => {
                    app.region.warning = trf("Some settings were not applied: %1", &[&why]);
                }
            }
            app.send_region(ev);
        });
    }

    fn send_region(&mut self, ev: &mut Event<'_>) {
        let mut recipe = Recipe {
            hostname: String::new(),
            ..Default::default()
        };
        write(&self.region.target, &mut recipe);
        self.configure(&recipe, self.region.location, ev);
    }

    /// Tells the daemon, if there is one, what the installed system gets. Then the next page.
    pub fn configure(&mut self, recipe: &Recipe, location: Option<bool>, ev: &mut Event<'_>) {
        if !self.daemon() {
            self.next(ev);
            return;
        }
        self.region.busy = true;
        self.region.target_warning.clear();
        let host = self.host.clone();
        let params = fishermand::configure_params(recipe, location);
        let job = move || host.configure(params);
        self.background(ev, Duration::ZERO, job, |app, result, ev| {
            app.region.busy = false;
            if result.is_err() {
                let warning = tr("Some settings may not reach the installed system.");
                app.region.target_warning = warning;
            }
            app.next(ev);
        });
    }

    /// Checks whether the image can be had, after a pause, for a walk down the list.
    pub fn check_network(&mut self, ev: &mut Event<'_>) {
        self.network.asked += 1;
        self.network.checking = true;
        let asked = self.network.asked;
        let (host, image) = (self.host.clone(), self.image());
        let pause = Duration::from_millis(250);
        self.background(
            ev,
            pause,
            move || host.online(&image),
            move |app, online, _| {
                if app.network.asked == asked {
                    app.network.online = Some(online);
                    app.network.checking = false;
                }
            },
        );
    }
}
