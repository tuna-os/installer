//! The pages of the wizard. Each module fills the interface file of one page and hears its
//! signals, as `page.what:which`.

pub mod companion;
pub mod confirm;
pub mod connection;
pub mod disk;
pub mod done;
pub mod encryption;
pub mod image;
pub mod keyboard;
pub mod language;
pub mod progress;
pub mod recovery_key;
pub mod search;
pub mod timezone;
pub mod user;
pub mod welcome;

use adw::Event;

use crate::app::Installer;
use crate::checks::Field;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Welcome,
    Language,
    Keyboard,
    Timezone,
    Connection,
    Image,
    Companion,
    Disk,
    Encryption,
    User,
    Confirm,
    Progress,
    RecoveryKey,
    Done,
}

impl Page {
    /// The pages every run ends with; the medium's recipe lists the ones before.
    pub const LAST: [Self; 4] = [Self::Confirm, Self::Progress, Self::RecoveryKey, Self::Done];

    const ALL: [Self; 14] = [
        Self::Welcome,
        Self::Language,
        Self::Keyboard,
        Self::Timezone,
        Self::Connection,
        Self::Image,
        Self::Companion,
        Self::Disk,
        Self::Encryption,
        Self::User,
        Self::Confirm,
        Self::Progress,
        Self::RecoveryKey,
        Self::Done,
    ];

    /// Its name in the interface, and of its template in the medium's recipe.
    pub fn id(self) -> &'static str {
        match self {
            Self::Welcome => "welcome",
            Self::Language => "language",
            Self::Keyboard => "keyboard",
            Self::Timezone => "timezone",
            Self::Connection => "conn-check",
            Self::Image => "image",
            Self::Companion => "qr-companion",
            Self::Disk => "disk",
            Self::Encryption => "encryption",
            Self::User => "user",
            Self::Confirm => "confirm",
            Self::Progress => "progress",
            Self::RecoveryKey => "recovery-key",
            Self::Done => "done",
        }
    }

    pub fn class(self) -> &'static str {
        match self {
            Self::Welcome => "BootcDefaultWelcome",
            Self::Language => "BootcDefaultLanguage",
            Self::Keyboard => "BootcDefaultKeyboard",
            Self::Timezone => "BootcDefaultTimezone",
            Self::Connection => "BootcDefaultConnCheck",
            Self::Image => "BootcDefaultImage",
            Self::Companion => "BootcDefaultQrCompanion",
            Self::Disk => "BootcDefaultDisk",
            Self::Encryption => "BootcDefaultEncryption",
            Self::User => "BootcDefaultUsers",
            Self::Confirm => "BootcConfirm",
            Self::Progress => "BootcProgress",
            Self::RecoveryKey => "BootcRecoveryKey",
            Self::Done => "BootcDone",
        }
    }

    pub fn find(name: &str) -> Option<Self> {
        let name = name.trim().to_lowercase().replace('_', "-");
        Self::ALL.into_iter().find(|p| p.id() == name)
    }

    /// The page of a step in the medium's recipe.
    pub fn of_template(template: &str) -> Option<Self> {
        Self::find(template).filter(|p| !Self::LAST.contains(p))
    }

    /// An object of this page's file.
    pub fn inner(self, id: &str) -> String {
        format!("{}/{id}", self.id())
    }

    /// Whether the header's Next goes on from here. On the others, something else does.
    pub fn has_next(self) -> bool {
        !matches!(self, Self::Welcome | Self::Connection) && !Self::LAST.contains(&self)
    }

    /// Whether this run needs the page.
    pub fn applies(self, app: &Installer) -> bool {
        match self {
            Self::Connection => !app.system.offline(),
            Self::Image => app.system.catalog.leaves.len() > 1,
            Self::User | Self::Companion => user::applies(app),
            _ => true,
        }
    }

    /// Whether the page has what it needs to go on.
    pub fn complete(self, app: &Installer) -> bool {
        match self {
            Self::Language => app.choices.locale.is_some() && app.checks.ok(Field::Locale),
            Self::Keyboard => app.choices.keyboard.is_some() && app.checks.ok(Field::Keyboard),
            Self::Timezone => timezone::complete(app),
            Self::Image => image::complete(app),
            Self::Disk => disk::complete(app),
            Self::Encryption => encryption::complete(app),
            Self::User => user::complete(app),
            Self::Confirm => confirm::complete(app),
            _ => true,
        }
    }

    /// Fills the page once, when the window is made.
    pub fn build(self, app: &mut Installer) {
        match self {
            Self::Welcome => welcome::build(app),
            Self::Language => language::build(app),
            Self::Keyboard => keyboard::build(app),
            Self::Timezone => timezone::build(app),
            Self::Connection => connection::build(app),
            Self::Image => image::build(app),
            Self::Companion => companion::build(app),
            Self::Disk => disk::build(app),
            Self::Encryption => encryption::build(app),
            Self::User => user::build(app),
            Self::Confirm => confirm::build(app),
            Self::Progress => progress::build(app),
            Self::RecoveryKey => recovery_key::build(app),
            Self::Done => done::build(app),
        }
    }

    /// Writes what the code says in the language of the interface.
    pub fn relabel(self, app: &mut Installer) {
        match self {
            Self::Welcome => welcome::relabel(app),
            Self::Timezone => timezone::relabel(app),
            Self::Connection => connection::relabel(app),
            Self::Image => image::relabel(app),
            Self::Companion => companion::relabel(app),
            Self::Disk => disk::relabel(app),
            Self::Encryption => encryption::relabel(app),
            Self::User => user::relabel(app),
            Self::Confirm => confirm::relabel(app),
            Self::Progress => progress::relabel(app),
            Self::RecoveryKey => recovery_key::relabel(app),
            _ => {}
        }
    }

    pub fn enter(self, app: &mut Installer, ev: &mut Event<'_>) {
        match self {
            Self::Timezone => timezone::enter(app, ev),
            Self::Connection => connection::enter(app, ev),
            Self::Companion => companion::enter(app, ev),
            Self::Disk => disk::enter(app),
            Self::User => user::enter(app, ev),
            Self::Confirm => confirm::enter(app, ev),
            _ => {}
        }
    }

    /// Does what the page has to before the next one. False when it goes on by itself later.
    pub fn leave(self, app: &mut Installer, ev: &mut Event<'_>) -> bool {
        match self {
            Self::Keyboard => keyboard::apply(app),
            Self::Disk => return disk::leave(app, ev),
            Self::Encryption => encryption::leave(app),
            _ => {}
        }
        true
    }

    pub fn signal(self, app: &mut Installer, what: &str, which: &str, ev: &mut Event<'_>) {
        match self {
            Self::Welcome => welcome::signal(app, what, ev),
            Self::Language => language::signal(app, what, which, ev),
            Self::Keyboard => keyboard::signal(app, what, which, ev),
            Self::Timezone => timezone::signal(app, what, which, ev),
            Self::Connection => connection::signal(app, what, ev),
            Self::Image => image::signal(app, what, which, ev),
            Self::Companion => companion::signal(app, what, ev),
            Self::Disk => disk::signal(app, what, which, ev),
            Self::Encryption => encryption::signal(app, what, which, ev),
            Self::User => user::signal(app, what, ev),
            Self::Confirm => confirm::signal(app, what, which, ev),
            Self::Progress => progress::signal(app, what, ev),
            Self::RecoveryKey => recovery_key::signal(app, what, ev),
            Self::Done => done::signal(app, what, ev),
        }
    }
}
