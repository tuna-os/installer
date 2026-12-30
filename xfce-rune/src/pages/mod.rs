//! The pages of the wizard, in their order.

pub mod account;
pub mod confirm;
pub mod disk;
pub mod encryption;
pub mod end;
pub mod eula;
pub mod image;
pub mod progress;
pub mod region;
pub mod start;

use rune_xfce::{Build, El, Event};

use crate::app::Installer;
use crate::i18n::tr;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Page {
    Welcome,
    Language,
    Keyboard,
    Timezone,
    Network,
    Disclaimer,
    Agreement,
    Image,
    Rst,
    Disk,
    Wipe,
    Encryption,
    Account,
    Confirm,
    Progress,
    RecoveryKey,
    Handoff,
    Done,
}

/// A page's names: for `--page`, in the shared list of screens, and for a person.
const NAMES: [(Page, &str, &str, &str); 18] = [
    (Page::Welcome, "welcome", "try-or-install", "Welcome"),
    (Page::Language, "language", "language", "Language"),
    (Page::Keyboard, "keyboard", "keyboard", "Keyboard layout"),
    (Page::Timezone, "timezone", "timezone", "Time zone"),
    (Page::Network, "network", "network", "Network"),
    (Page::Disclaimer, "prerelease", "prerelease", "Disclaimer"),
    (Page::Agreement, "eula", "eula", "Terms of use"),
    (Page::Image, "source", "source", "Image"),
    (Page::Rst, "rst", "rst", "Intel RST"),
    (Page::Disk, "destination", "disk", "Disk selection"),
    (Page::Wipe, "wipe", "wipe-or-free", "Existing data found"),
    (Page::Encryption, "setup", "encryption", "Disk encryption"),
    (Page::Account, "identity", "account", "Account"),
    (Page::Confirm, "confirm", "confirm", "Confirm"),
    (Page::Progress, "progress", "install", "Installing"),
    (
        Page::RecoveryKey,
        "recovery",
        "recovery-key",
        "Recovery key",
    ),
    (Page::Handoff, "handoff", "handoff", "Handoff"),
    (Page::Done, "done", "done", "Done"),
];

impl Page {
    pub fn all() -> impl DoubleEndedIterator<Item = Self> {
        NAMES.iter().map(|(page, ..)| *page)
    }

    pub fn find(name: &str) -> Option<Self> {
        let found = NAMES.iter().find(|(_, own, ..)| *own == name);
        found.map(|(page, ..)| *page)
    }

    /// Its name in the shared list of screens, for the readiness stamp.
    pub fn id(self) -> &'static str {
        NAMES[self as usize].2
    }

    pub fn title(self) -> String {
        tr(NAMES[self as usize].3)
    }

    /// Whether the wizard stops here on its way.
    pub fn is_shown(self, app: &Installer) -> bool {
        let system = &app.system;
        match self {
            Self::Network => app.needs_network(),
            Self::Disclaimer => system.disclaimer.is_some(),
            Self::Agreement => system.agreement.is_some(),
            // The daemon installs the image of the medium and takes no other.
            Self::Image => !(system.daemon && system.facts.is_live),
            Self::Rst => system.intel_rst,
            Self::Wipe => disk::offers_free_space(app),
            // Sealed to the TPM there is nothing to type, and the confirm page says so.
            Self::Encryption => !(system.daemon && system.facts.tpm_usable),
            // The daemon makes one for every encrypted disk, and fisherman's command only when
            // nobody chose a passphrase. The page can't be left without a key.
            Self::RecoveryKey => match app.encryption.kind.as_str() {
                "none" => false,
                "tpm2-luks" => true,
                _ => system.daemon,
            },
            _ => true,
        }
    }

    pub fn enter(self, app: &mut Installer, ev: &mut Event<'_>) {
        match self {
            Self::Language | Self::Keyboard | Self::Timezone => region::enter(self, app, ev),
            Self::Network => start::check_network(app, ev),
            Self::Disk => disk::enter(app, ev),
            Self::Encryption => encryption::enter(app, ev),
            Self::Account => account::enter(app, ev),
            Self::Confirm => confirm::enter(app, ev),
            Self::Progress => progress::enter(app, ev),
            Self::RecoveryKey => end::enter_key(app, ev),
            Self::Handoff => app.handoff_problem.clear(),
            _ => {}
        }
    }

    pub fn can_continue(self, app: &Installer) -> bool {
        match self {
            Self::Network => app.network.online,
            Self::Agreement => app.accepted,
            Self::Image => app.image.is_some(),
            Self::Disk => app.disk().is_some(),
            Self::Encryption => encryption::is_complete(app),
            Self::Account => account::is_complete(app),
            Self::Confirm => confirm::is_complete(app),
            Self::RecoveryKey => app.key.is_saved(),
            Self::Progress => false,
            _ => true,
        }
    }

    pub fn view(self, app: &Installer, b: &mut Build<'_, Installer>) -> El {
        match self {
            Self::Welcome => start::welcome(app, b),
            Self::Language | Self::Keyboard | Self::Timezone => region::view(self, app, b),
            Self::Network => start::network(app, b),
            Self::Disclaimer => start::disclaimer(app, b),
            Self::Agreement => eula::view(app, b),
            Self::Image => image::view(app, b),
            Self::Rst => start::rst(b),
            Self::Disk => disk::view(app, b),
            Self::Wipe => disk::wipe(app, b),
            Self::Encryption => encryption::view(app, b),
            Self::Account => account::view(app, b),
            Self::Confirm => confirm::view(app, b),
            Self::Progress => progress::view(app, b),
            Self::RecoveryKey => end::key(app, b),
            Self::Handoff => end::handoff(app, b),
            Self::Done => end::done(app, b),
        }
    }
}

/// A page: its title and what is below it, with GTK's distances. A page that has a list lets it
/// take the height that is left.
pub fn page(b: &Build<'_, Installer>, title: impl Into<String>) -> El {
    let title = rune_xfce::title(b, title).mb(12.0);
    body().child(title)
}

/// A page without a title.
pub fn body() -> El {
    rune_xfce::rune::col()
        .w_full()
        .grow(1.0)
        .px(18.0)
        .py(18.0)
        .gap(12.0)
}
