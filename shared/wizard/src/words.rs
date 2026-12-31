//! Every word of the wizard, in one place. A page has a short title and one plain sentence, a
//! row has a title and at most one short detail; what only an expert needs is in the details.
//! The tests hold the words to that.
//!
//! A message is translated by its English text. `build.rs` takes the translations of all
//! frontends, so a message that one of them has keeps its translations. A product can put other
//! words in place of many of them with `copy` in `branding.json`; [`copy`] asks it first.

use bootc_shared::branding::{self, Branding};
use bootc_shared::fishermand;
use bootc_shared::i18n::{self, tr, tr_with};
use bootc_shared::progress::Progress;
use bootc_shared::validate::{self, Problem};

include!(concat!(env!("OUT_DIR"), "/catalogs.rs"));

/// The title of a page and the sentence below it.
pub struct Head {
    pub title: &'static str,
    pub line: &'static str,
}

const fn head(title: &'static str, line: &'static str) -> Head {
    Head { title, line }
}

/// The most characters of each, in English.
pub const MOST_TITLE: usize = 30;
pub const MOST_LINE: usize = 90;
pub const MOST_DETAIL: usize = 60;

pub const WINDOW: &str = "{product} Installer";

pub const WELCOME: Head = head(
    "Welcome to {name}",
    "A few questions, then {name} is installed on this computer.",
);
pub const LANGUAGE: Head = head("Language", "Choose the language of the new system.");
pub const KEYBOARD: Head = head("Keyboard layout", "Choose the keyboard you type on.");
pub const TIMEZONE: Head = head("Time zone", "Choose the closest city to set the clock.");
pub const NETWORK: Head = head(
    "Connect to the internet",
    "{name} is downloaded during the installation.",
);
pub const PRERELEASE: Head = head(
    "Pre-release software",
    "It can break and lose data. Don't use it on a computer that matters.",
);
pub const CREDITS: Head = head("Credits", "The people who made {name}.");
pub const TERMS: Head = head("Terms of use", "Read and accept the terms to continue.");
pub const IMAGE: Head = head("Choose a system", "Pick what to install on this computer.");
pub const DISK: Head = head(
    "Choose a disk",
    "{name} goes here. Nothing changes until you confirm.",
);
pub const NO_DISK: Head = head(
    "No disk found",
    "Connect a disk of at least {minimum}, then look again.",
);
pub const EXISTING: Head = head(
    "This disk is in use",
    "Keep what is on it, or erase it to use the whole disk.",
);
pub const ENCRYPTION: Head = head(
    "Disk encryption",
    "Encryption keeps your files private if the disk is lost or stolen.",
);
pub const ACCOUNT: Head = head(
    "Create your account",
    "You use it to sign in and to manage this computer.",
);
pub const COMPUTER: Head = head(
    "Name this computer",
    "Other devices on your network see this name.",
);
pub const BEGIN: Head = head(
    "Begin installation?",
    "{name} is installed beside what is on {disk}.",
);
pub const PASSPHRASE_PAGE: Head = head(
    "Set a disk passphrase",
    "You type it each time the computer starts.",
);
pub const LEAVE_PASSPHRASE: Head = head(
    "Leave without a passphrase?",
    "Nothing can open the new disk then. You have to install again.",
);
pub const PROGRESS: Head = head(
    "Installing {name}",
    "This takes a few minutes. Keep the computer turned on.",
);
pub const RECOVERY: Head = head(
    "Save your recovery key",
    "It opens the disk when nothing else does. Keep it somewhere safe.",
);
pub const DONE_REBOOT: Head = head(
    "{name} is installed",
    "Remove the installation media and restart the computer.",
);
pub const DONE_SOFT_REBOOT: Head = head(
    "{name} is installed",
    "Save your open work, then restart into the new system.",
);
pub const DONE_MIGRATE: Head = head(
    "{name} is ready",
    "You are using it now. Take the USB stick or disc out before the next restart.",
);
pub const FAILED: Head = head("Installation failed", "");
pub const CANCELLED: Head = head("Installation cancelled", "");
/// The move of the running system broke off. Only the medium can start this computer again.
pub const FAILED_MOVE: Head = head(
    "Installation failed",
    "The USB stick or disc is unchanged. Restart the computer and start from it again.",
);

/// The sentence of the last two, by what happened to the disk.
pub const DISK_UNCHANGED: &str = "Your disk was not changed. You can try again.";
pub const DISK_CHANGED: &str = "The disk holds an unfinished system. Install again to use it.";
pub const DISK_UNKNOWN: &str = "The disk may have been changed. Install again to use it.";
pub const DISK_BUSY: &str = "The disk is still in use. Restart the computer, then try again.";

pub const LOW_MEMORY: Head = head(
    "Not enough memory",
    "This computer has less than 4 GB of memory, so {name} may run slowly.",
);
pub const LOW_CPU: Head = head(
    "Not enough processing power",
    "This computer has a single processor core, so {name} may run slowly.",
);
pub const NO_UEFI: Head = head(
    "Unsupported firmware",
    "This computer did not start in UEFI mode. Turn it on in the firmware settings.",
);

pub const ERASE: Head = head(
    "Erase the whole disk?",
    "Everything on {disk} is deleted. This cannot be undone.",
);
pub const STOP: Head = head(
    "Cancel the installation?",
    "The disk is left unfinished. You can start again afterwards.",
);
pub const STOP_EARLY: Head = head(
    "Cancel the installation?",
    "Your disk has not been changed yet.",
);
pub const LEAVE: Head = head(
    "Leave without the key?",
    "It is not saved on the disk yet, and it cannot be shown again.",
);
pub const PHONE: Head = head(
    "Use your phone",
    "Scan the code, fill in the form and send it. It appears here.",
);

/// Every page and dialog, for the tests.
pub const HEADS: [&Head; 35] = [
    &WELCOME,
    &LANGUAGE,
    &KEYBOARD,
    &TIMEZONE,
    &NETWORK,
    &PRERELEASE,
    &TERMS,
    &IMAGE,
    &DISK,
    &NO_DISK,
    &EXISTING,
    &ENCRYPTION,
    &ACCOUNT,
    &COMPUTER,
    &BEGIN,
    &PROGRESS,
    &PASSPHRASE_PAGE,
    &LEAVE_PASSPHRASE,
    &RECOVERY,
    &DONE_REBOOT,
    &DONE_SOFT_REBOOT,
    &DONE_MIGRATE,
    &FAILED,
    &CANCELLED,
    &FAILED_MOVE,
    &LOW_MEMORY,
    &LOW_CPU,
    &NO_UEFI,
    &ERASE,
    &STOP,
    &STOP_EARLY,
    &LEAVE,
    &PHONE,
    &Head {
        title: "",
        line: DISK_UNKNOWN,
    },
    &Head {
        title: "",
        line: DISK_BUSY,
    },
];

// Buttons.
pub const BACK: &str = "Back";
pub const NEXT: &str = "Next";
pub const GET_STARTED: &str = "Get started";
pub const TRY: &str = "Try {product}";
pub const INSTALL: &str = "Install";
pub const CLOSE: &str = "Close";
pub const CANCEL: &str = "Cancel";
pub const CONTINUE: &str = "Continue";
pub const CONTINUE_ANYWAY: &str = "Continue anyway";
pub const POWER_OFF: &str = "Power off";
pub const RESCAN: &str = "Look again";
pub const RECHECK: &str = "Recheck";
pub const NETWORK_SETTINGS: &str = "Network settings";
pub const ERASE_IN: &str = "Erase everything ({left})";
pub const ERASE_NOW: &str = "Erase everything";
pub const KEEP_INSTALLING: &str = "Continue installing";
pub const CANCEL_INSTALL: &str = "Cancel installation";
pub const COPY_KEY: &str = "Copy to clipboard";
pub const COPIED: &str = "Copied";
pub const COPY_LINK: &str = "Copy link";
pub const DONE: &str = "Done";
pub const TRY_AGAIN: &str = "Try again";
pub const LEAVE_NOW: &str = "Leave anyway";
pub const NOT_NOW: &str = "Not now";
pub const RESTART: &str = "Restart now";

// Lists and fields.
pub const SEARCH_LANGUAGES: &str = "Search languages";
pub const SEARCH_KEYBOARDS: &str = "Search keyboards";
pub const SEARCH_ZONES: &str = "Search time zones";
pub const SEARCH_IMAGES: &str = "Search images";
pub const NO_MATCH: &str = "Nothing matches your search.";
pub const KEEP_OWN: &str = "Keep the image's setting";
pub const TEST_KEYBOARD: &str = "Type here to test the layout";
pub const OTHER_IMAGE: &str = "Another image";
pub const IMAGE_URL: &str = "Image reference";
pub const FILESYSTEM: &str = "Filesystem";
pub const FULL_NAME: &str = "Full name";
pub const USERNAME: &str = "Username";
pub const PASSWORD: &str = "Password";
pub const PASSWORD_AGAIN: &str = "Confirm password";
pub const PASSPHRASE: &str = "Passphrase";
pub const PASSPHRASE_AGAIN: &str = "Confirm passphrase";
pub const SHOW_PASSWORDS: &str = "Show passwords";
pub const HIDE_PASSWORDS: &str = "Hide passwords";

// Switches.
pub const LOCATION: &str = "Let apps know where you are";
pub const LOCATION_DETAIL: &str = "You can change this later in the settings.";
pub const ACCEPT: &str = "I have read and accept the Terms of Use";
pub const AUTOLOGIN: &str = "Sign in automatically";
pub const AUTOLOGIN_DETAIL: &str = "Whoever starts this computer can use it.";
pub const KEY_SAVED: &str = "I have saved my recovery key";

// Rows.
pub const OFFLINE: &str = "Available offline";
pub const REMOVABLE: &str = "Removable";
pub const TOO_SMALL: &str = "Too small";
pub const NEEDS: &str = "{size}, needs at least {minimum}";
pub const KEEP_DATA: &str = "Install beside it";
pub const KEEP_DATA_DETAIL: &str = "Uses {size} of free space. {found} stays.";
pub const KEEP_OTHER_DETAIL: &str = "Uses {size} of free space. The rest stays.";
pub const ERASE_DATA: &str = "Erase the disk";
pub const ERASE_DATA_DETAIL: &str = "{found} and all files are deleted.";
pub const ERASE_OTHER_DETAIL: &str = "All files on it are deleted.";

/// What a way to encrypt is called, and its detail.
pub const ENCRYPTION_KINDS: [(&str, &str, &str); 4] = [
    (
        "none",
        "No encryption",
        "Anyone with the disk can read your files.",
    ),
    (
        "luks-passphrase",
        "Passphrase",
        "You type it each time the computer starts.",
    ),
    (
        "tpm2-luks",
        "Automatic",
        "This computer unlocks the disk by itself.",
    ),
    (
        "tpm2-luks-passphrase",
        "Automatic, with a passphrase",
        "Unlocks by itself, or with your passphrase.",
    ),
];

// Summary.
pub const FACT_SYSTEM: &str = "System";
pub const FACT_DISK: &str = "Disk";
pub const FACT_DATA: &str = "Existing data";
pub const FACT_ENCRYPTION: &str = "Encryption";
pub const HOSTNAME: &str = "Computer name";
pub const FACT_USER: &str = "User";
pub const FACT_LANGUAGE: &str = "Language";
pub const FACT_KEYBOARD: &str = "Keyboard";
pub const FACT_ZONE: &str = "Time zone";
pub const DATA_KEPT: &str = "Stays on the disk";
pub const DISK_AND_SIZE: &str = "{disk}, {size}";

// Details.
pub const ADVANCED: &str = "Advanced";
pub const DETAILS: &str = "Details";
pub const LOG: &str = "Install log";
pub const PATH: &str = "Path";
pub const SERIAL: &str = "Serial number";
pub const UPDATES: &str = "Updates from";
pub const INSTALLS: &str = "Installs";
pub const LOG_FILE: &str = "Log file";
pub const RECEIPT: &str = "Receipt";
pub const REASON: &str = "Reason";

// Notices.
pub const REMOVABLE_TARGET: &str = "{disk} is a removable drive. Make sure it is the right one.";
pub const CHECKING_CHOICES: &str = "Checking your choices…";
pub const LOOKING_FOR_DISKS: &str = "Looking for disks…";
pub const FINISHING: &str = "Switching to the new system…";
pub const CHECKING_NETWORK: &str = "Checking the connection…";
pub const NO_NETWORK: &str = "There is no internet connection.";
pub const NO_NETWORK_TOOL: &str =
    "No network settings were found. Connect from the desktop's panel instead.";
pub const NO_CATALOG: &str = "There is no list of images. Check that images.json is installed.";
pub const RST: &str =
    "Intel RST can hide disks. If one is missing, switch storage to AHCI in the firmware settings.";
pub const PROBE_FAILED: &str = "Could not detect disks: {error}";
pub const ON_BATTERY: &str = "Plug in the computer. The installation must not lose power.";
pub const SHORT_PASSWORD: &str = "Use at least 8 characters.";
pub const PASSWORDS_DIFFER: &str = "The passwords do not match.";
pub const PASSPHRASES_DIFFER: &str = "The passphrases do not match.";
pub const STRENGTH_WEAK: &str = "Strength: weak";
pub const STRENGTH_FAIR: &str = "Strength: fair";
pub const STRENGTH_STRONG: &str = "Strength: strong";
pub const TERMS_MISSING: &str = "The terms could not be loaded.";
pub const NOT_ACCEPTED: &str = "The installer did not accept these settings.";
pub const ALREADY_INSTALLING: &str = "Another installation is running. Let it finish first.";
pub const NOT_THIS_IMAGE: &str = "This installer can't install the image that the recipe names.";
pub const NO_ANSWER: &str = "The installer stopped answering.";
pub const STARTING: &str = "Starting…";
pub const STEP_OF: &str = "{step} of {total}";
/// The parts of the install, in order.
pub const PHASES: [&str; 5] = ["Start", "Basics", "Disk", "Account", "Install"];
pub const WIZARD_STEP: &str = "Step {step} of {total}";
pub const LANGUAGE_NOT_APPLIED: &str = "The new system uses it. This session stays as it is.";
pub const MAKING_KEY: &str = "Making the key…";
pub const SAVING_PASSPHRASE: &str = "Saving the passphrase…";
pub const PASSPHRASE_NOT_SAVED: &str = "The passphrase could not be saved. Try again.";
pub const SAVING_KEY: &str = "Saving the key on the disk…";
pub const NO_KEY: &str = "The key could not be made. The system is installed. Try again.";
pub const KEY_NOT_SAVED: &str = "The key could not be saved on the disk. Press Done to try again.";
pub const NO_STOP: &str = "It can no longer be stopped. Wait until it is done.";
pub const NO_HANDOFF: &str = "That did not work. Restart the computer instead.";
pub const NO_RESTART: &str = "Cannot restart right now. Try again.";
pub const PHONE_OFFLINE: &str = "Your phone can't reach this computer. Type your details instead.";
pub const PHONE_WAITING: &str = "Waiting for your phone…";
pub const QR_KEY: &str = "Recovery key QR code";
pub const QR_PHONE: &str = "QR code for the phone setup page";
pub const PROGRESS_NAME: &str = "Installation progress";

// This computer's system instead of a download. The keys are those of `copy-defaults.json`.
pub const REUSE_TITLE: &str = "Install source";
pub const REUSE_DOWNLOAD: &str = "Download the image";
pub const REUSE_DOWNLOAD_DETAIL: &str = "The installer downloads {value}.";
pub const REUSE_LOCAL: &str = "This computer's installed system (experimental)";
pub const REUSE_LOCAL_DETAIL: &str = "Works offline. The first update downloads the full image.";
pub const REUSE_INSTALL_FROM: &str = "Install from this computer's bootc storage: {value}";
/// Why the copy would be refused.
pub const REUSE_PROBLEMS: [(&str, &str); 26] = [
    (
        "validate_source_reuse_experimental",
        "The installer did not accept the experimental install from this computer's system. Choose to download the image.",
    ),
    (
        "validate_source_reuse_store_unsupported",
        "The installer cannot install from this storage. Choose to download the image.",
    ),
    (
        "validate_source_reuse_digest_invalid",
        "The identity of this computer's system is not valid. Choose to download the image.",
    ),
    (
        "validate_source_reuse_platform_invalid",
        "The architecture of this computer's system is not valid. Choose to download the image.",
    ),
    (
        "validate_source_reuse_image_conflict",
        "An install from this computer's system cannot also name an image. Choose to download the image.",
    ),
    (
        "validate_source_reuse_target_imgref_required",
        "An install from this computer's system needs an image for updates. Choose to download the image.",
    ),
    (
        "validate_source_reuse_target_imgref_invalid",
        "The image for updates must be in a registry. Choose to download the image.",
    ),
    (
        "validate_source_reuse_backend_unsupported",
        "This system image cannot install from this computer's system. Choose to download the image.",
    ),
    (
        "validate_source_reuse_host_not_bootc",
        "This computer does not run a bootc image. Choose to download the image.",
    ),
    (
        "validate_source_reuse_live_media",
        "This computer runs from installation media. Choose to download the image.",
    ),
    (
        "validate_source_reuse_backend_not_qualified",
        "The system that this computer runs cannot be copied. Choose to download the image.",
    ),
    (
        "validate_source_reuse_item_not_found",
        "This computer no longer has that system. Choose to download the image.",
    ),
    (
        "validate_source_reuse_item_unverified",
        "The installer cannot confirm which image this computer runs. Choose to download the image.",
    ),
    (
        "validate_source_reuse_platform_mismatch",
        "The system of this computer is for a different architecture. Choose to download the image.",
    ),
    (
        "validate_source_reuse_sandboxed",
        "The installer must run on this computer, not in a sandbox, to copy its system. Choose to download the image.",
    ),
    (
        "validate_source_reuse_command_unsupported",
        "The bootc of this computer cannot copy its system. Update bootc, or choose to download the image.",
    ),
    (
        "validate_source_reuse_source_unavailable",
        "The installer cannot read the system of this computer. Choose to download the image.",
    ),
    (
        "validate_source_reuse_source_moved",
        "An update changed the system of this computer. Restart the computer, or choose to download the image.",
    ),
    (
        "validate_source_reuse_estimate_failed",
        "The installer could not calculate the space for the copy. Choose to download the image.",
    ),
    (
        "validate_source_reuse_insufficient_space",
        "This computer does not have enough free space for the copy. Free space in /var, or choose to download the image.",
    ),
    (
        "validate_source_reuse_destination_exists",
        "An earlier copy is still on this computer. Remove the localhost/fisherman-reuse image, or choose to download the image.",
    ),
    (
        "validate_source_reuse_transfer_failed",
        "The copy of this computer's system failed. Choose to download the image.",
    ),
    (
        "validate_source_reuse_disk_exhausted",
        "The disk of this computer became full during the copy. Free space in /var, or choose to download the image.",
    ),
    (
        "validate_source_reuse_verify_failed",
        "The installer could not check the copy. Choose to download the image.",
    ),
    (
        "validate_source_reuse_identity_mismatch",
        "The system of this computer changed during the copy. Try again when no update runs.",
    ),
    (
        "validate_source_reuse_installed_digest_differs",
        "The installed system is not the copy that the installer checked. Report this problem.",
    ),
];
/// What the copy does, and the question before it is cancelled.
pub const REUSE_PROGRESS: [(&str, &str); 23] = [
    (
        "progress_reuse_planned",
        "The copy of this computer's system needs {value} GiB of free space.",
    ),
    (
        "progress_reuse_planned_unknown",
        "The installer does not know how much space the copy needs.",
    ),
    (
        "progress_reuse_copying",
        "The installer copies this computer's system. The disk does not change until the copy is complete.",
    ),
    (
        "progress_reuse_verified",
        "The installer copied this computer's system and checked the copy.",
    ),
    (
        "progress_reuse_verified_digest",
        "Digest of the copy: {value}",
    ),
    (
        "progress_reuse_measured_time",
        "The copy took {value} seconds.",
    ),
    (
        "progress_reuse_measured_space",
        "The copy used up to {value} GiB of free space.",
    ),
    (
        "progress_reuse_failed_command_unsupported",
        "The bootc of this computer cannot copy its system.",
    ),
    (
        "progress_reuse_failed_source_unavailable",
        "The installer cannot read the system of this computer.",
    ),
    (
        "progress_reuse_failed_source_moved",
        "An update changed the system of this computer, so the installer did not copy it.",
    ),
    (
        "progress_reuse_failed_estimate_failed",
        "The installer could not calculate the space for the copy.",
    ),
    (
        "progress_reuse_failed_insufficient_space",
        "This computer does not have enough free space for the copy.",
    ),
    (
        "progress_reuse_failed_destination_exists",
        "An earlier copy is still on this computer.",
    ),
    (
        "progress_reuse_failed_transfer_failed",
        "The copy of this computer's system stopped before the end.",
    ),
    (
        "progress_reuse_failed_disk_exhausted",
        "The disk of this computer became full during the copy.",
    ),
    (
        "progress_reuse_failed_verify_failed",
        "The installer could not check the copy.",
    ),
    (
        "progress_reuse_failed_identity_mismatch",
        "The system of this computer changed during the copy.",
    ),
    (
        "progress_reuse_failed_unknown",
        "The copy of this computer's system failed.",
    ),
    (
        "progress_reuse_released_removed",
        "The installer removed the copy.",
    ),
    (
        "progress_reuse_released_remove_failed",
        "The installer could not remove the copy. To remove it, run: podman rmi {value}",
    ),
    (
        "progress_reuse_released_unknown",
        "The installer released the copy.",
    ),
    (
        "progress_reuse_unreadable",
        "The copy was reported in a format that this installer cannot read.",
    ),
    (
        "progress_reuse_cancel",
        "The installer stops the copy of this computer's system and removes the copy. The disk does not change.",
    ),
];

/// A message in the user's language.
pub fn say(message: &str) -> String {
    tr(message)
}

/// [`say`] with each `{name}` replaced by its value.
pub fn say_with(message: &str, values: &[(&str, &str)]) -> String {
    tr_with(message, values)
}

/// The product's own words for `key` of `copy-defaults.json`, when it has any, else ours.
pub fn copy(brand: &Branding, key: &str, message: &str) -> String {
    let own = brand.copy.get(key);
    if own.is_some_and(|own| Some(own) != defaults().copy.get(key)) {
        return brand.text(key);
    }
    say_with(message, &[("name", &brand.name)])
}

/// The same with places to fill in.
pub fn copy_with(brand: &Branding, key: &str, message: &str, values: &[(&str, &str)]) -> String {
    let own = copy(brand, key, message);
    let values = values.iter();
    values.fold(own, |text, (name, value)| {
        text.replace(&format!("{{{name}}}"), value)
    })
}

/// The line of `copy-defaults.json` for `key`: the product's own, else ours in the user's
/// language. Empty when the contract has no such line, or the product hides it.
pub fn line(brand: &Branding, key: &str) -> String {
    let ours = defaults().copy.get(key).map_or("", String::as_str);
    copy(brand, key, ours)
}

/// What is wrong, by the line for its code, or in the backend's words when there is none.
pub fn problem(brand: &Branding, problem: &Problem) -> String {
    let own = match problem.code.as_str() {
        "" => String::new(),
        code => line(brand, &format!("{}{code}", validate::COPY_PREFIX)),
    };
    match own.is_empty() {
        true => problem.message.clone(),
        false => own,
    }
}

/// What the install is doing. [`Progress::step_label`] does the same in English.
pub fn step(brand: &Branding, progress: &Progress) -> String {
    if !progress.step_id.is_empty() {
        let id = fishermand::step_copy_id(&progress.step_id);
        let own = line(brand, &format!("step_{id}"));
        if !own.is_empty() {
            return own;
        }
    }
    // A step without an id is named by its English line. One that nobody knows stays.
    let name = &progress.step_name;
    let ours = defaults().copy.iter().find(|(key, ours)| {
        key.starts_with("step_") && ours.replace("{name}", &brand.name) == *name
    });
    match ours {
        Some((_, ours)) => say_with(ours, &[("name", &brand.name)]),
        None => name.clone(),
    }
}

/// What a product says that has no words of its own.
fn defaults() -> &'static Branding {
    static NEUTRAL: std::sync::OnceLock<Branding> = std::sync::OnceLock::new();
    NEUTRAL.get_or_init(|| branding::from_sources(None, None, ""))
}

/// The line of a table for `key`, as [`copy`] says it, with `value` filled in; none when the
/// table has no such key.
pub fn table_line(
    brand: &Branding,
    table: &[(&str, &str)],
    key: &str,
    value: &str,
) -> Option<String> {
    let (_, message) = table.iter().find(|(own, _)| *own == key)?;
    Some(copy_with(brand, key, message, &[("value", value)]))
}

/// What a way to encrypt is called, and its detail.
pub fn encryption(brand: &Branding, kind: &str) -> (String, String) {
    let ours = ENCRYPTION_KINDS.iter().find(|(own, ..)| *own == kind);
    let (_, title, detail) = ours.copied().unwrap_or((kind, kind, ""));
    let key = |which| format!("encryption_{}_{which}", kind.replace('-', "_"));
    (
        copy(brand, &key("label"), title),
        copy(brand, &key("description"), detail),
    )
}

/// Shows messages in the language of `locale`, or in English when there is no catalog for it.
pub fn use_language(locale: &str) {
    let found = i18n::language_candidates(locale)
        .into_iter()
        .find_map(|name| CATALOGS.iter().find(|(language, _)| *language == name));
    let catalog = found.map(|(_, json)| serde_json::from_str(json).expect("made by build.rs"));
    i18n::install(catalog.unwrap_or_default());
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A name of the usual length, in place of what is filled in.
    fn filled(message: &str) -> usize {
        let values = [
            ("{name}", "Example OS"),
            ("{disk}", "Samsung SSD 990 PRO"),
            ("{found}", "Windows"),
            ("{size}", "512.0 GiB"),
            ("{minimum}", "50 GiB"),
        ];
        let message = values
            .iter()
            .fold(message.to_owned(), |m, (key, value)| m.replace(key, value));
        assert!(!message.contains('{'), "{message}");
        message.chars().count()
    }

    #[test]
    fn words_are_not_too_many() {
        for Head { title, line } in HEADS {
            assert!(filled(title) <= MOST_TITLE, "{title}");
            assert!(filled(line) <= MOST_LINE, "{line}");
            assert!(line.matches(". ").count() <= 1, "{line}");
        }
        for line in [DISK_UNCHANGED, DISK_CHANGED] {
            assert!(filled(line) <= MOST_LINE, "{line}");
        }
        let kinds = ENCRYPTION_KINDS.iter().map(|(.., detail)| *detail);
        let details = [
            LOCATION_DETAIL,
            AUTOLOGIN_DETAIL,
            NEEDS,
            KEEP_DATA_DETAIL,
            KEEP_OTHER_DETAIL,
            ERASE_DATA_DETAIL,
            ERASE_OTHER_DETAIL,
        ];
        for detail in kinds.chain(details) {
            assert!(filled(detail) <= MOST_DETAIL, "{detail}");
        }
    }

    fn is_copy_key(part: &str) -> bool {
        let mut rows = REUSE_PROBLEMS.iter().chain(&REUSE_PROGRESS);
        rows.any(|(key, _)| *key == part)
    }

    #[test]
    fn the_copy_of_this_system_says_what_the_other_frontends_say() {
        let brand = defaults();
        let one = [
            ("source_reuse_title", REUSE_TITLE),
            ("source_reuse_download", REUSE_DOWNLOAD),
            ("source_reuse_download_detail", REUSE_DOWNLOAD_DETAIL),
            ("source_reuse_local", REUSE_LOCAL),
            ("source_reuse_local_detail", REUSE_LOCAL_DETAIL),
            ("source_reuse_install_from", REUSE_INSTALL_FROM),
        ];
        for (key, message) in one.iter().chain(&REUSE_PROBLEMS).chain(&REUSE_PROGRESS) {
            assert_eq!(*message, brand.copy[*key], "{key}");
        }
        // Each line the shared contract has is here.
        let ours = |key: &&String| {
            key.starts_with("validate_source_reuse_") || key.starts_with("progress_reuse_")
        };
        let theirs = brand.copy.keys().filter(ours).count();
        assert_eq!(theirs, REUSE_PROBLEMS.len() + REUSE_PROGRESS.len());
        assert!(REUSE_LOCAL_DETAIL.chars().count() <= MOST_DETAIL);
    }

    #[test]
    fn every_encryption_type_has_words() {
        for choice in bootc_shared::validate::choices() {
            let found = ENCRYPTION_KINDS
                .iter()
                .any(|(kind, ..)| *kind == choice.enc_type);
            assert!(found, "{}", choice.enc_type);
        }
    }

    #[test]
    fn a_product_can_use_its_own_words() {
        let file = serde_json::json!({ "name": "Hat", "copy": { "done_title": "Hat on!" } });
        let brand = branding::from_sources(file.as_object(), None, "");
        assert_eq!(copy(&brand, "done_title", DONE_REBOOT.title), "Hat on!");
        assert_eq!(
            copy(&brand, "welcome_title", WELCOME.title),
            "Welcome to Hat"
        );
    }

    #[test]
    fn translations_of_the_frontends_are_used() {
        let catalog = |name: &str| -> std::collections::HashMap<String, String> {
            let (_, json) = CATALOGS.iter().find(|(own, _)| *own == name).unwrap();
            serde_json::from_str(json).unwrap()
        };
        assert_eq!(catalog("fr")[BACK], "Retour");
        // Theirs is `Full Name`.
        assert!(catalog("de").contains_key(FULL_NAME));
        assert!(CATALOGS.len() > 20);
        assert!(!catalog("de").contains_key(""));
    }

    /// The literals that the other files translate, as they are in the source but with a
    /// line that goes on joined.
    fn literals_of_the_other_files() -> Vec<String> {
        let folders = [
            concat!(env!("CARGO_MANIFEST_DIR"), "/src"),
            concat!(env!("CARGO_MANIFEST_DIR"), "/../rust/src"),
        ];
        let files = folders.iter().flat_map(|f| std::fs::read_dir(f).unwrap());
        let mut found = Vec::new();
        for file in files {
            let file = file.unwrap().path();
            // Where `tr` is, and the files that are read on their own or are tests.
            if ["words.rs", "tests.rs", "i18n.rs"]
                .iter()
                .any(|name| file.ends_with(name))
            {
                continue;
            }
            // `named` of the phone's form translates what it is given.
            let calls: &[&str] = match file.ends_with("companion.rs") {
                true => &["tr(", "tr_with(", "named("],
                false => &["tr(", "tr_with("],
            };
            let source = std::fs::read_to_string(&file).unwrap();
            let source = source.split("#[cfg(test)]\nmod ").next().unwrap();
            for call in calls {
                for (at, _) in source.match_indices(call) {
                    let before = source[..at].chars().next_back();
                    if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                        continue;
                    }
                    let rest = source[at + call.len()..].trim_start();
                    if let Some(rest) = rest.strip_prefix('"') {
                        found.push(literal(rest));
                    } else if rest.starts_with("DISK_BUS_TITLE") {
                        found.push(bootc_shared::fishermand::DISK_BUS_TITLE.into());
                    } else {
                        // What is not written out here would be missed. The wizard's own
                        // files give constants of `words.rs`.
                        let shared = file.parent().unwrap().ends_with("rust/src");
                        assert!(!shared, "{}: {call}{:.40}", file.display(), rest);
                    }
                }
            }
        }
        found
    }

    /// What is before the quote that ends the literal.
    fn literal(rest: &str) -> String {
        let mut out = String::new();
        let mut chars = rest.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '"' => break,
                '\\' if chars.peek() == Some(&'\n') => {
                    while chars.next_if(|c| c.is_whitespace()).is_some() {}
                }
                '\\' => {
                    out.push(c);
                    out.extend(chars.next());
                }
                c => out.push(c),
            }
        }
        out
    }

    /// The lines of `copy-defaults.json` that the wizard shows without words of its own.
    fn lines_of_the_contract() -> Vec<String> {
        const SHOWN: [&str; 4] = ["step_", "validate_", "confirm_plan_", "filesystem_"];
        let shown = |key: &&String| SHOWN.iter().any(|start| key.starts_with(start));
        let lines = &defaults().copy;
        let escaped = |line: &String| line.replace('\\', "\\\\").replace('"', "\\\"");
        lines
            .keys()
            .filter(shown)
            .map(|key| escaped(&lines[key]))
            .collect()
    }

    /// The languages that every page is in: a new message needs an entry in each.
    #[test]
    fn every_message_is_in_german_and_french() {
        let template = include_str!("../po/bootc-wizard.pot");
        for language in ["de", "fr"] {
            let (_, json) = CATALOGS.iter().find(|(own, _)| *own == language).unwrap();
            let catalog: std::collections::HashMap<String, String> =
                serde_json::from_str(json).unwrap();
            let missing: Vec<_> = template
                .lines()
                .filter_map(|line| line.strip_prefix("msgid \"")?.strip_suffix('"'))
                .filter(|id| !id.is_empty() && !catalog.contains_key(&id.replace("\\\"", "\"")))
                .collect();
            assert!(missing.is_empty(), "not in {language}: {missing:#?}");
        }
    }

    /// `po/bootc-wizard.pot` has every message, for translators. `UPDATE=1` writes it.
    #[test]
    fn the_template_is_up_to_date() {
        let source = include_str!("words.rs");
        let source = source.split("#[cfg(test)]").next().unwrap();
        let mut messages = std::collections::BTreeSet::new();
        // Whole string literals that are not in a function or a comment.
        let consts = source
            .split("/// A message in the user's language.")
            .next()
            .unwrap();
        for line in consts.lines().filter(|l| !l.trim_start().starts_with("//")) {
            for (n, part) in line.split('"').enumerate() {
                let kind = ENCRYPTION_KINDS.iter().any(|(kind, ..)| *kind == part);
                if n % 2 == 1
                    && !part.is_empty()
                    && !kind
                    && !is_copy_key(part)
                    && part != "/catalogs.rs"
                    && part != "OUT_DIR"
                {
                    messages.insert(part);
                }
            }
        }
        let others = literals_of_the_other_files();
        messages.extend(others.iter().map(String::as_str));
        let lines = lines_of_the_contract();
        messages.extend(lines.iter().map(String::as_str));
        let mut pot = String::from(
            "# The words that the wizard shows. Written by its tests with UPDATE=1.\n\
             msgid \"\"\nmsgstr \"Content-Type: text/plain; charset=UTF-8\\n\"\n",
        );
        for message in messages {
            pot += &format!("\nmsgid \"{message}\"\nmsgstr \"\"\n");
        }
        let file = concat!(env!("CARGO_MANIFEST_DIR"), "/po/bootc-wizard.pot");
        if std::env::var_os("UPDATE").is_some() {
            std::fs::write(file, &pot).unwrap();
        }
        assert_eq!(std::fs::read_to_string(file).unwrap_or_default(), pot);
    }
}
