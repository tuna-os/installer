//! The pages of the wizard, in order, and the groups of the step rail.

use crate::copy;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Requirements,
    TryOrInstall,
    Image,
    Language,
    Keyboard,
    Timezone,
    Network,
    Prerelease,
    Eula,
    Rst,
    Disk,
    WipeOrFree,
    Encryption,
    Options,
    Account,
    Tour,
    Confirm,
    Installing,
    RecoveryKey,
    Handoff,
    Done,
}

impl Page {
    pub const ORDER: [Page; 21] = [
        Page::Requirements,
        Page::TryOrInstall,
        Page::Image,
        Page::Language,
        Page::Keyboard,
        Page::Timezone,
        Page::Network,
        Page::Prerelease,
        Page::Eula,
        Page::Rst,
        Page::Disk,
        Page::WipeOrFree,
        Page::Encryption,
        Page::Options,
        Page::Account,
        Page::Tour,
        Page::Confirm,
        Page::Installing,
        Page::RecoveryKey,
        Page::Handoff,
        Page::Done,
    ];

    /// The name of its picture, and for `--page`.
    pub const fn slug(self) -> &'static str {
        match self {
            Page::Requirements => "requirements",
            Page::TryOrInstall => "try-or-install",
            Page::Image => "image",
            Page::Language => "language",
            Page::Keyboard => "keyboard",
            Page::Timezone => "timezone",
            Page::Network => "network",
            Page::Prerelease => "prerelease",
            Page::Eula => "eula",
            Page::Rst => "rst",
            Page::Disk => "disk",
            Page::WipeOrFree => "wipe-or-free",
            Page::Encryption => "encryption",
            Page::Options => "options",
            Page::Account => "account",
            Page::Tour => "tour",
            Page::Confirm => "confirm",
            Page::Installing => "installing",
            Page::RecoveryKey => "recovery-key",
            Page::Handoff => "handoff",
            Page::Done => "done",
        }
    }

    /// Its id in `shared/flow/screens.yaml`, for the readiness stamp.
    pub const fn flow_id(self) -> &'static str {
        match self {
            Page::Installing => "install",
            other => other.slug(),
        }
    }

    /// Its name in the header, a message id.
    pub const fn title(self) -> &'static str {
        match self {
            Page::Requirements => copy::REQUIREMENTS_TITLE,
            Page::TryOrInstall => copy::PAGE_WELCOME,
            Page::Image => copy::IMAGE_TITLE,
            Page::Language => copy::LANGUAGE_TITLE,
            Page::Keyboard => copy::KEYBOARD_TITLE,
            Page::Timezone => copy::TIMEZONE_TITLE,
            Page::Network => copy::NETWORK_TITLE,
            Page::Prerelease => copy::PRERELEASE_TITLE,
            Page::Eula => copy::EULA_TITLE,
            Page::Rst => copy::RST_TITLE,
            Page::Disk => copy::DISK_TITLE,
            Page::WipeOrFree => copy::WIPE_TITLE,
            Page::Encryption => copy::OPTIONS_DISK_ENCRYPTION,
            Page::Options => copy::OPTIONS_TITLE,
            Page::Account => copy::ACCOUNT_SECTION,
            Page::Tour => copy::TOUR_TITLE,
            Page::Confirm => copy::PAGE_CONFIRM,
            Page::Installing => copy::PAGE_INSTALLING,
            Page::RecoveryKey => copy::RECOVERY_TITLE,
            Page::Handoff => copy::HANDOFF_TITLE,
            Page::Done => copy::PAGE_DONE,
        }
    }

    pub fn index(self) -> usize {
        self as usize
    }

    pub const fn group(self) -> Group {
        match self {
            Page::Requirements | Page::TryOrInstall | Page::Image => Group::Start,
            Page::Language | Page::Keyboard | Page::Timezone => Group::Basics,
            Page::Network | Page::Prerelease | Page::Eula => Group::Basics,
            Page::Rst | Page::Disk | Page::WipeOrFree => Group::Disk,
            Page::Encryption | Page::Options => Group::Disk,
            Page::Account => Group::Account,
            Page::Tour | Page::Confirm => Group::Review,
            Page::Installing | Page::RecoveryKey | Page::Handoff | Page::Done => Group::Install,
        }
    }
}

/// The parts of the install that the step rail names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    Start,
    Basics,
    Disk,
    Account,
    Review,
    Install,
}

impl Group {
    pub const ORDER: [Group; 6] = [
        Group::Start,
        Group::Basics,
        Group::Disk,
        Group::Account,
        Group::Review,
        Group::Install,
    ];

    pub const fn title(self) -> &'static str {
        match self {
            Group::Start => copy::RAIL_START,
            Group::Basics => copy::RAIL_BASICS,
            Group::Disk => copy::RAIL_DISK,
            Group::Account => copy::ACCOUNT_SECTION,
            Group::Review => copy::RAIL_REVIEW,
            Group::Install => copy::RAIL_INSTALL,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Page;

    #[test]
    fn the_order_is_the_order_of_the_shared_flow() {
        for (i, page) in Page::ORDER.into_iter().enumerate() {
            assert_eq!(page.index(), i);
        }
        let flow = include_str!("../../shared/flow/screens.yaml");
        let mut order = flow
            .lines()
            .skip_while(|l| l.trim_end() != "order:")
            .skip(1);
        let mut at = 0;
        while let Some(id) = order.next().and_then(|l| l.trim().strip_prefix("- ")) {
            let id = id.split('#').next().unwrap().trim();
            let found = Page::ORDER.iter().position(|p| p.flow_id() == id);
            let found = found.unwrap_or_else(|| panic!("no page for {id}"));
            assert!(found >= at, "{id} is out of order");
            at = found;
        }
        assert!(at > 10, "the order of screens.yaml was not read");
    }
}
