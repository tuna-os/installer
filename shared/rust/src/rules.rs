//! The rules of the wizard that no toolkit is part of: which encryption
//! types a computer is offered, what `fisherman validate` is asked, when a
//! page may continue, who makes the first account, and how an install ended.

use crate::{image_catalog, model, validate};
use crate::model::Recipe;

/// The wipe-or-free choice (screens.yaml `wipe-or-free`): install into the
/// free space, or erase the whole disk. The daemon's `Install` config calls
/// these `free_space` and `erase`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallMode {
    FreeSpace,
    Erase,
}

impl InstallMode {
    pub const fn daemon_name(self) -> &'static str {
        match self {
            InstallMode::FreeSpace => "free_space",
            InstallMode::Erase => "erase",
        }
    }
}

/// The encryption types offered right now, in display order: fisherman's
/// encryption-choices.json (`validate::choices`, compiled in from
/// shared/recipe/). A `needs_tpm2` type is dropped entirely rather than shown
/// disabled when fisherman says no TPM 2.0 is usable (tunaOS#734): a row
/// that produces an unenrollable recipe is worse than one that isn't
/// offered. What each one is called is branding copy
/// (`encryption_<type>_label` / `_description`), read in `ui.rs`.
///
/// On the daemon backend the unencrypted type is not offered: the daemon
/// installs encrypted only and refuses `none` (`unsupported_config`,
/// tuna-os/fisherman#521). The legacy backend keeps every type.
pub fn encryption_choices_for(has_tpm: bool, daemon: bool) -> Vec<&'static str> {
    available_encryption_choices(has_tpm)
        .into_iter()
        .filter(|c| !daemon || validate::needs_passphrase(c) || validate::needs_tpm2(c))
        .collect()
}

/// The types of the legacy backend (see `encryption_choices_for`).
pub fn available_encryption_choices(has_tpm: bool) -> Vec<&'static str> {
    validate::choices()
        .iter()
        .filter(|c| has_tpm || !validate::needs_tpm2(&c.enc_type))
        .map(|c| c.enc_type.as_str())
        .collect()
}

/// The options and account pages' fields as a partial recipe, for
/// `validate --json --partial -` on stdin (never argv: the passphrase is one
/// of them). The passphrase goes only with a needs_passphrase choice. Of the
/// account only the username goes: fisherman has no password rule, so the
/// password never leaves this process before the install.
pub fn partial_recipe(r: &Recipe) -> serde_json::Value {
    let mut encryption = serde_json::json!({ "type": r.encryption.enc_type });
    if validate::needs_passphrase(&r.encryption.enc_type) {
        encryption["passphrase"] = serde_json::json!(r.encryption.passphrase);
    }
    let username = r.user.as_ref().map_or("", |u| u.username.as_str());
    let mut partial = serde_json::json!({
        "hostname": r.hostname,
        "filesystem": r.filesystem,
        "btrfsSubvolumes": r.btrfs_subvolumes,
        "encryption": encryption,
        "user": { "username": username },
    });
    // fisherman refuses zfs without the opt-in, in the same fragment.
    let experimental = model::experimental_for(&r.filesystem);
    if !experimental.is_empty() {
        partial["experimental"] = serde_json::json!(experimental);
    }
    // The region picks, as the recipe has them (#292).
    if !r.locale.is_empty() {
        partial["locale"] = serde_json::json!(r.locale);
    }
    if let Some(keyboard) = &r.keyboard {
        partial["keyboard"] = serde_json::json!(keyboard);
    }
    if !r.timezone.is_empty() {
        partial["timezone"] = serde_json::json!(r.timezone);
    }
    partial
}

/// Whether a fisherman problem belongs to the account page (`user.*`). The
/// two pages share one check; each holds Continue only on its own fields.
pub fn is_account_field(field: &str) -> bool {
    field == "user" || field.starts_with("user.")
}

/// Whether a fisherman problem is about a region pick (`locale`,
/// `keyboard.*`, `timezone`). Confirm shows it; the options page does not
/// wait for it. fisherman refuses the same problem before any disk step.
pub fn is_region_field(field: &str) -> bool {
    field == "locale" || field == "timezone" || field == "keyboard" || field.starts_with("keyboard.")
}

/// The account page's own rules (fisherman checks only the username's
/// form): a username and a password, the password typed the same twice.
pub fn account_complete(username: &str, password: &str, confirm: &str) -> bool {
    !username.is_empty() && !password.is_empty() && password == confirm
}

/// Whether the installer creates the first account
/// (`shared/catalog/README.md`, "The account").
///
/// - On live media there is no image page: the flag is the one of the leaf
///   whose reference is the booted image (`live.live_image`).
/// - Else it is the flag of the typed custom image, when the catalog has
///   it, or of the selected leaf.
/// - An image that the catalog does not have needs an account, and so does
///   an install with no image on record yet. A custom reference used to
///   skip the account, which left an image with nobody to sign in as.
pub fn account_required_for(
    catalog: &image_catalog::Catalog,
    live_image: Option<&str>,
    custom_image: &str,
    selected: Option<&image_catalog::ImageLeaf>,
) -> bool {
    if let Some(live) = live_image {
        return catalog.needs_user_creation(live);
    }
    let custom = custom_image.trim();
    if !custom.is_empty() {
        return catalog.needs_user_creation(custom);
    }
    selected.map_or(true, |leaf| leaf.needs_user_creation)
}

/// How long a forced erase holds the Install button.
pub const ERASE_COUNTDOWN_SECONDS: u8 = 3;

/// The first-boot tools that make the first user. One list for the four
/// native frontends: a medium names the tool of its desktop.
pub const FIRSTBOOT_TOOLS: [&str; 3] = ["cosmic-initial-setup", "plasma-setup", "gnome-initial-setup"];

/// `TUNA_FIRSTBOOT_TOOL=<tool>` says that this first-boot tool makes the
/// first user on the installed system. Only then does the wizard skip the
/// account page for that reason (screens.yaml `account`, `skip_when`).
pub const FIRSTBOOT_ENV: &str = "TUNA_FIRSTBOOT_TOOL";

/// Whether a first-boot tool owns the first user: only when the medium
/// names one of `FIRSTBOOT_TOOLS` in `TUNA_FIRSTBOOT_TOOL`. An empty value,
/// `none` and a name that is not in the list keep the account page. The
/// default is that the installer makes the account.
///
/// The tool on the medium proves nothing. tunaOS ships `plasma-setup` and
/// masks its unit, because each installer frontend makes the account
/// (tunaOS `build_scripts/desktop/install-desktop.sh`). A skip on mere
/// presence installs a system with no user.
pub fn firstboot_owns_user_with(override_value: Option<&str>) -> bool {
    override_value.is_some_and(|value| FIRSTBOOT_TOOLS.contains(&value.trim()))
}

pub fn firstboot_owns_user() -> bool {
    firstboot_owns_user_with(std::env::var(FIRSTBOOT_ENV).ok().as_deref())
}

/// How an install ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Succeeded,
    /// The user stopped it. Not a failure: it has its own page (#299).
    Cancelled,
    Failed,
}

/// The wrapper's exit status as an outcome. `code` is `None` when a signal
/// ended the wrapper. fisherman exits 130 when it is cancelled
/// (shared/recipe/README.md), whoever asked. A signal, or a shell's
/// 128 + signal, is a cancel only after the user confirmed one: this
/// frontend signals the wrapper's group then, and that is what it looks
/// like. Any other signal is a crash.
pub fn install_outcome(code: Option<i32>, cancel_confirmed: bool) -> Outcome {
    match code {
        Some(0) => Outcome::Succeeded,
        Some(130) => Outcome::Cancelled,
        Some(c) if cancel_confirmed && c > 128 => Outcome::Cancelled,
        None if cancel_confirmed => Outcome::Cancelled,
        _ => Outcome::Failed,
    }
}

/// A needs_passphrase choice with no passphrase holds Continue before the
/// backend answers. The backend has the same rule
/// (`encryption_passphrase_required`), but its answer comes after a pause,
/// and the daemon path opens the page with a passphrase type already set.
pub fn passphrase_present(enc_type: &str, passphrase: &str) -> bool {
    !validate::needs_passphrase(enc_type) || !passphrase.is_empty()
}

/// The options page's own rule: a needs_passphrase choice holds Continue
/// until the passphrase was typed the same twice. Other choices carry no
/// passphrase, so there is nothing to confirm.
pub fn passphrase_confirmed(enc_type: &str, passphrase: &str, confirm: &str) -> bool {
    !validate::needs_passphrase(enc_type) || passphrase == confirm
}
