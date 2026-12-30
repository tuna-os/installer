//! The pages of the wizard, in order. Each file has what one of them shows and does.

pub mod confirm;
pub mod destination;
pub mod done;
pub mod handoff;
pub mod identity;
pub mod network;
pub mod notices;
pub mod progress;
pub mod recovery;
pub mod region;
pub mod setup;
pub mod source;
pub mod welcome;
pub mod wipe;

use bootc_shared::rules::Outcome;
use bootc_shared::{branding, validate};
use rune_pantheon::rune::{El, LiveRegion, col, row, text};
use rune_pantheon::{Build, Event, HeaderLabel, Label, Style};

use crate::app::Installer;
use crate::i18n::{tr, tr_with};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Page {
    Welcome,
    Language,
    Keyboard,
    Timezone,
    Network,
    Prerelease,
    Eula,
    Source,
    Rst,
    Destination,
    Wipe,
    Setup,
    Identity,
    Confirm,
    Progress,
    Recovery,
    Handoff,
    Done,
}

impl Page {
    pub const ORDER: [Self; 18] = [
        Self::Welcome,
        Self::Language,
        Self::Keyboard,
        Self::Timezone,
        Self::Network,
        Self::Prerelease,
        Self::Eula,
        Self::Source,
        Self::Rst,
        Self::Destination,
        Self::Wipe,
        Self::Setup,
        Self::Identity,
        Self::Confirm,
        Self::Progress,
        Self::Recovery,
        Self::Handoff,
        Self::Done,
    ];

    pub fn find(name: &str) -> Option<Self> {
        Self::ORDER.into_iter().find(|page| page.name() == name)
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Welcome => "welcome",
            Self::Language => "language",
            Self::Keyboard => "keyboard",
            Self::Timezone => "timezone",
            Self::Network => "network",
            Self::Prerelease => "prerelease",
            Self::Eula => "eula",
            Self::Source => "source",
            Self::Rst => "rst",
            Self::Destination => "destination",
            Self::Wipe => "wipe",
            Self::Setup => "setup",
            Self::Identity => "identity",
            Self::Confirm => "confirm",
            Self::Progress => "progress",
            Self::Recovery => "recovery",
            Self::Handoff => "handoff",
            Self::Done => "done",
        }
    }

    /// What `shared/flow/screens.yaml` calls it.
    pub fn flow_id(self) -> &'static str {
        match self {
            Self::Welcome => "try-or-install",
            Self::Destination => "disk",
            Self::Wipe => "wipe-or-free",
            Self::Setup => "encryption",
            Self::Identity => "account",
            Self::Progress => "install",
            Self::Recovery => "recovery-key",
            page => page.name(),
        }
    }

    pub fn title(self) -> String {
        match self {
            Self::Welcome => branding::text("welcome_title"),
            Self::Language => tr("Language"),
            Self::Keyboard => tr("Keyboard layout"),
            Self::Timezone => tr("Time zone"),
            Self::Network => tr("Network"),
            Self::Prerelease => tr("Disclaimer"),
            Self::Eula => tr("Terms of use"),
            Self::Source => tr("What do you want to install?"),
            Self::Rst => tr("Intel RST"),
            Self::Destination => tr_with(
                "Where should {product} be installed?",
                &[("product", branding::name())],
            ),
            Self::Wipe => tr("Existing data found"),
            Self::Setup => tr("Disk encryption"),
            Self::Identity => tr("Name this computer"),
            Self::Confirm => branding::text("confirm_title"),
            Self::Progress => branding::text("progress_title"),
            Self::Recovery => branding::text("recovery_key_title"),
            Self::Handoff => tr("Handoff"),
            Self::Done => tr("Done"),
        }
    }

    /// What the line above the page calls it.
    pub fn step_title(self) -> String {
        match self {
            Self::Progress => tr("Installing"),
            Self::Recovery => tr("Recovery key"),
            page => page.title(),
        }
    }

    /// Whether this install stops at the page.
    pub fn applies(self, app: &Installer) -> bool {
        match self {
            Self::Network => app.needs_network(),
            Self::Prerelease => app.system.disclaimer.is_some(),
            Self::Eula => app.system.eula.is_some(),
            // The daemon installs the medium's own image, and no other.
            Self::Source => !(app.daemon && app.system.facts.is_live),
            Self::Rst => app.system.rst,
            Self::Wipe => app.has_room_beside_data(),
            Self::Recovery => recovery::applies(app),
            _ => true,
        }
    }

    /// Whether the user can go on from it.
    pub fn complete(self, app: &Installer) -> bool {
        match self {
            Self::Network => app.network.is_fine(),
            Self::Eula => app.eula_accepted,
            Self::Source => app.source.picked.is_some(),
            Self::Destination => app.picked_disk().is_some(),
            Self::Setup => setup::complete(app),
            Self::Identity => identity::complete(app),
            Self::Confirm => confirm::complete(app),
            Self::Recovery => app.recovery.complete(),
            Self::Progress | Self::Handoff | Self::Done => false,
            _ => true,
        }
    }

    /// Whether there is a Next button under it.
    pub fn has_next(self) -> bool {
        !matches!(self, Self::Progress | Self::Handoff | Self::Done)
    }

    /// Whether something in it takes the height that is left and scrolls by itself.
    pub fn fills_window(self) -> bool {
        matches!(
            self,
            Self::Language
                | Self::Keyboard
                | Self::Timezone
                | Self::Eula
                | Self::Source
                | Self::Progress
        )
    }
}

pub fn enter(app: &mut Installer, page: Page, ev: &mut Event<'_>) {
    match page {
        Page::Language | Page::Keyboard | Page::Timezone => region::enter(app, page, ev),
        Page::Network => network::check(app, ev),
        Page::Setup => setup::enter(app, ev),
        Page::Identity => identity::enter(app, ev),
        Page::Confirm => confirm::enter(app, ev),
        Page::Recovery => recovery::enter(app, ev),
        _ => {}
    }
}

pub fn view(app: &Installer, b: &mut Build<'_, Installer>) -> El {
    let page = match app.page() {
        Page::Welcome => return welcome::view(app, b),
        Page::Done => return done::view(app, b),
        page => page,
    };
    let title = HeaderLabel::title(page.title()).build(b);
    let content = col().child(title);
    match page {
        Page::Language | Page::Keyboard | Page::Timezone => region::view(app, page, content, b),
        Page::Network => network::view(app, content, b),
        Page::Prerelease => notices::prerelease(app, content, b),
        Page::Eula => notices::eula(app, content, b),
        Page::Source => source::view(app, content, b),
        Page::Rst => notices::rst(content, b),
        Page::Destination => destination::view(app, content, b),
        Page::Wipe => wipe::view(app, content, b),
        Page::Setup => setup::view(app, content, b),
        Page::Identity => identity::view(app, content, b),
        Page::Confirm => confirm::view(app, content, b),
        Page::Progress => progress::view(app, content, b),
        Page::Recovery => recovery::view(app, content, b),
        Page::Handoff => handoff::view(app, content, b),
        Page::Welcome | Page::Done => content,
    }
}

/// Something that isn't fine, with an icon.
fn warning(words: impl Into<String>, b: &Build<'_, Installer>) -> El {
    Label::new(words).status_icon("dialog-warning").build(b)
}

/// The line under a field that says what is wrong with it.
fn problem(words: impl Into<String>, b: &Build<'_, Installer>) -> El {
    Label::new(words)
        .error()
        .build(b)
        .live_region(LiveRegion::Polite)
}

/// Buttons at the end of a line.
fn button_bar() -> El {
    row().w_full().justify_end().flex_wrap().gap(6.0)
}

/// One line of a form: its label, what is in it, and what is wrong with that.
struct Field {
    label: String,
    content: El,
    problem: Option<String>,
}

impl Field {
    fn new(label: String, content: El) -> Self {
        Self {
            label,
            content,
            problem: None,
        }
    }

    fn problem(mut self, problem: Option<String>) -> Self {
        self.problem = problem;
        self
    }
}

/// Fields under each other, with their labels in a column as wide as the longest.
fn form(fields: Vec<Field>, enabled: bool, b: &Build<'_, Installer>) -> El {
    let s = Style::new(b.look);
    let labels: Vec<String> = fields.iter().map(|f| f.label.clone()).collect();
    let color = if enabled { s.fg } else { s.insensitive() };
    let mut form = col().w_full().gap(6.0);
    for field in fields {
        let label = text(field.label).font(s.body()).color(color).a11y_hidden();
        let mut cell = col().w_full().gap(6.0).child(field.content);
        if let Some(words) = field.problem {
            cell = cell.child(problem(words, b));
        }
        let line = row()
            .w_full()
            .gap(12.0)
            .child(col().child(label.py(5.0)).child(widest(&labels, &s)))
            .child(cell.grow(1.0).shrink().min_w(0.0));
        form = form.child(line);
    }
    form
}

/// Takes the width of the longest label, and nothing else.
fn widest(labels: &[String], s: &Style) -> El {
    let labels = labels
        .iter()
        .map(|label| text(label.clone()).font(s.body()));
    col()
        .h(0.0)
        .clip_y()
        .opacity(0.0)
        .a11y_hidden()
        .children(labels)
}

/// How a type of encryption is called, or what it does.
fn encryption_text(enc_type: &str, what: &str) -> String {
    branding::text(&format!("encryption_{}_{what}", enc_type.replace('-', "_")))
}

fn filesystem_label(filesystem: &str) -> String {
    let named = match filesystem {
        "zfs" => branding::text("filesystem_zfs_label"),
        _ => String::new(),
    };
    if named.is_empty() {
        filesystem.into()
    } else {
        named
    }
}

/// Whether the install ended well, and with an encrypted disk.
fn is_encrypted(app: &Installer) -> bool {
    app.setup.encryption != "none"
        && app.install.outcome.unwrap_or(Outcome::Succeeded) == Outcome::Succeeded
}

fn needs_passphrase(app: &Installer) -> bool {
    validate::needs_passphrase(&app.setup.encryption)
}

/// The icon that shows or hides a password, and what it does.
fn reveal(shown: bool) -> (&'static str, String) {
    match shown {
        true => ("view-conceal-symbolic", tr("Hide")),
        false => ("view-reveal-symbolic", tr("Show")),
    }
}
