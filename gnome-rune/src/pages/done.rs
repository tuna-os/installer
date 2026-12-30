//! How it ended, and what to do next.

use adw::Event;
use bootc_shared::progress::{InstallError, failure_lines};
use bootc_shared::rules::Outcome;
use bootc_shared::source_check;

use super::progress::clock;
use super::welcome::icon_name;
use crate::app::Installer;
use crate::autoinstall;
use crate::files::set_header;
use crate::i18n::{fill, tr};
use crate::pages::Page;
use crate::recipe::Image;
use crate::system;

/// The exit code of an install that was stopped.
const STOPPED: i32 = 130;

pub fn build(app: &mut Installer) {
    for (button, what) in [
        ("btn_log", "log"),
        ("btn_retry", "retry"),
        ("btn_reboot", "reboot"),
        ("btn_close", "close"),
    ] {
        let button = format!("done/{button}");
        app.ui.connect(&button, "clicked", &format!("done.{what}"));
    }
    app.ui
        .connect("BootcDialogOutput/btn_copy", "clicked", "done.copy_log");
    app.ui
        .connect("BootcDialogOutput/btn_save", "clicked", "done.save_log");
}

/// The name of what was installed.
fn name(app: &Installer) -> String {
    let name = app.choices.image.name();
    name.unwrap_or_else(|| app.system.brand.name.clone())
}

pub fn set_result(app: &mut Installer, outcome: &Outcome, code: Option<i32>) {
    let success = matches!(outcome, Outcome::Succeeded);
    let failed = matches!(outcome, Outcome::Failed);
    let brand = &app.system.brand;
    let text = |key: &str, else_: &str| match brand.text(key) {
        text if text.is_empty() => tr(else_),
        text => text,
    };
    let (icon, title, subtitle) = match outcome {
        Outcome::Succeeded => {
            let name = name(app);
            let title = brand.text_with("done_title", &[("name", &name)]);
            let mut subtitle = brand.text_with("done_subtitle", &[("name", &name)]);
            if app.progress.elapsed.as_secs() > 0 {
                let took = clock(app.progress.elapsed);
                subtitle = fill(&tr("Installed in %s. "), &[&took]) + &subtitle;
            }
            let icon = match &app.choices.image {
                Image::Listed(leaf) => icon_name(&leaf.icon),
                _ => String::new(),
            };
            (icon, title, subtitle)
        }
        Outcome::Cancelled => {
            let title = text("done_cancelled_title", "Installation cancelled");
            (
                "process-stop-symbolic".into(),
                title,
                exit_hint(Some(STOPPED)),
            )
        }
        _ => {
            let title = text("done_failed_title", "Installation failed");
            ("dialog-error-symbolic".into(), title, why(app, code))
        }
    };
    let icon = match icon.as_str() {
        "" => "object-select-symbolic",
        icon => icon,
    };
    let receipt = match success {
        true => source_check::receipt_lines(app.progress.said.receipt.as_ref()),
        false => Vec::new(),
    };
    let receipt = receipt
        .iter()
        .map(|(key, value)| brand.text_with(key, &[("value", value)]));
    let receipt: Vec<String> = receipt.filter(|line| !line.is_empty()).collect();
    let restart = text("done_restart", "Restart now");
    let (store, qr) = match success && shows_store() {
        true => store(app),
        false => Default::default(),
    };
    let values = [
        ("icon-name", icon),
        ("title", &*title),
        ("subtitle", &*subtitle),
    ];
    set_header(&mut app.ui, "done", &values);
    app.ui
        .set("done/group_verification", "visible", !receipt.is_empty());
    app.ui
        .set("done/lbl_verification", "label", receipt.join("\n\n"));
    app.ui.set("done/btn_reboot", "label", restart);
    app.ui.set("done/btn_reboot", "visible", success);
    app.ui.set("done/btn_close", "visible", !success);
    app.ui.set("done/btn_retry", "visible", !success);
    if failed {
        app.ui.add_css_class("done/btn_log", "suggested-action");
    } else {
        app.ui.remove_css_class("done/btn_log", "suggested-action");
    }
    app.ui.set("done/store_group", "visible", !qr.is_empty());
    app.ui.set("done/store_qr", "file", qr);
    app.ui.set("done/lbl_store", "label", store);
}

/// Says why nothing was started.
pub fn refuse(app: &mut Installer, why: &str) {
    set_result(app, &Outcome::Failed, None);
    set_header(&mut app.ui, "done", &[("subtitle", why)]);
}

/// Asks the registry for the image once, half a minute after an install, so that the first
/// update finds the way to it. It leaves the new disk alone, which is closed by now.
pub fn warm_up(image: &Image) {
    let imgref = match image {
        Image::Listed(leaf) => leaf.imgref.clone(),
        Image::Custom(imgref) => imgref.clone(),
        Image::Medium => return,
    };
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(30));
        let nothing = std::process::Stdio::null;
        // Without skopeo there is nothing to ask with.
        let _ = std::process::Command::new("timeout")
            .args(["60", "skopeo", "inspect", &format!("docker://{imgref}")])
            .stdin(nothing())
            .stdout(nothing())
            .stderr(nothing())
            .status();
    });
}

/// The store's line and the file of its code, when there is one.
fn store(app: &Installer) -> (String, String) {
    let brand = &app.system.brand;
    let qr = brand.assets.get("store_qr").cloned().unwrap_or_default();
    if brand.store_url.is_empty() || qr.is_empty() {
        return Default::default();
    }
    match brand.text("store_label") {
        label if label.is_empty() => (brand.store_url.clone(), qr),
        label => (label, qr),
    }
}

/// The stores ship in the United States only.
fn shows_store() -> bool {
    let var = |name| std::env::var(name).unwrap_or_default();
    let zone = std::fs::read_link("/etc/localtime").unwrap_or_default();
    let zone = zone.to_string_lossy();
    (var("LANG") + &var("LC_ALL")).contains("en_US")
        || zone.contains("/zoneinfo/America/")
        || zone.contains("/zoneinfo/US/")
}

/// What an exit code of the wrapper around fisherman means.
fn exit_hint(code: Option<i32>) -> String {
    match code {
        Some(126) => tr(
            "The administrator password prompt was closed, or the installer helper cannot run. \
             Nothing was changed on the disk. Try again.",
        ),
        Some(127) => tr(
            "The installer did not get administrator rights, or its helper program is missing. \
             Nothing was changed on the disk.",
        ),
        Some(STOPPED) => tr(
            "The installation was stopped before it finished. The disk can hold a partial system \
             that does not start.",
        ),
        _ => String::new(),
    }
}

fn shortened(text: &str, most: usize) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match text.chars().count() > most {
        true => text.chars().take(most - 1).chain(['…']).collect(),
        false => text,
    }
}

/// What fisherman's own error says.
fn error_hint(app: &Installer, error: Option<&InstallError>) -> String {
    let Some(error) = error else {
        return String::new();
    };
    if !error.code.is_empty() {
        let line = app.system.brand.text(&format!("validate_{}", error.code));
        if !line.is_empty() {
            return line;
        }
    }
    match shortened(&error.message, 300) {
        message if message.is_empty() => message,
        message => tr("Error: {}").replacen("{}", &message, 1),
    }
}

/// Why it failed, as far as anything says so.
fn why(app: &Installer, code: Option<i32>) -> String {
    let error = app.progress.said.error.as_ref();
    let mut lines = vec![exit_hint(code)];
    if lines[0].is_empty() {
        lines[0] = error_hint(app, error);
    }
    if lines[0].is_empty() {
        lines[0] = log_hint(&app.progress.log);
    }
    let more = failure_lines(error).into_iter();
    lines.extend(more.map(|key| app.system.brand.text(key)));
    lines.retain(|line| !line.is_empty());
    lines.join("\n\n")
}

const FAILURES: [&str; 30] = [
    "failed",
    "failure",
    "cannot ",
    "could not ",
    "unable to ",
    "denied",
    "no space",
    "enospc",
    "not found",
    "missing",
    "timeout",
    "timed out",
    "exit status",
    "exited with",
    "no such",
    "busy",
    "refused",
    "invalid",
    "corrupt",
    "read-only",
    "abort",
    "killed",
    "unexpected",
    "not permitted",
    "segmentation fault",
    "core dumped",
    "broken pipe",
    "unreachable",
    "unauthorized",
    "forbidden",
];

/// The line of the log that says best what went wrong: the last of the most certain kind.
fn failure_line(log: &str) -> Option<&str> {
    let kind = |line: &str| {
        let lower = line.to_lowercase();
        let harmless = [
            "info:",
            "warn:",
            "warning:",
            "debug:",
            "notice:",
            "recovery key:",
            "+ ",
        ];
        if line.is_empty() || harmless.iter().any(|start| lower.starts_with(start)) {
            return None;
        }
        let errors = ["error:", "err:", "panic:", "traceback", "exception:"];
        if lower.contains("fatal:") {
            Some(3)
        } else if errors.iter().any(|error| lower.contains(error)) {
            Some(2)
        } else {
            FAILURES
                .iter()
                .any(|word| lower.contains(word))
                .then_some(1)
        }
    };
    let lines = log.lines().map(str::trim);
    let certain = lines.filter_map(|line| Some((kind(line)?, line)));
    certain.max_by_key(|(kind, _)| *kind).map(|(_, line)| line)
}

/// What the log says about a failure, as advice.
fn log_hint(log: &str) -> String {
    let unknown = tr("The installer exited unexpectedly. Check the log for details.");
    let Some(line) = failure_line(log) else {
        return unknown;
    };
    let lower = line.to_lowercase();
    let known: [(&[&str], &str); 7] = [
        (
            &["not found in path", "missing required host tool"],
            "A required system tool is missing. Ensure you are running from the official live media.",
        ),
        (
            &["network", "pull", "timeout", "registry"],
            "Network error during image download. Check your internet connection and try again.",
        ),
        (
            &["no space", "enospc"],
            "Not enough disk space. Select a larger disk or free up space.",
        ),
        (
            &["permission", "denied"],
            "Permission denied. The installer needs administrator access to proceed.",
        ),
        (
            &["luks", "cryptsetup"],
            "Disk encryption setup failed. Try disabling encryption or check your passphrase.",
        ),
        (
            &["partition", "sfdisk"],
            "Disk partitioning failed. The disk may be in use or damaged.",
        ),
        (
            &["mount"],
            "Filesystem mount failed. The disk may be in use by another process.",
        ),
    ];
    let known = known
        .iter()
        .find(|(words, _)| words.iter().any(|w| lower.contains(w)));
    if let Some((_, advice)) = known {
        return tr(advice);
    }
    let from = ["fatal:", "error:", "err:"].into_iter().find_map(|start| {
        let at = lower.find(start)?;
        line.get(at + start.len()..)
    });
    match shortened(from.unwrap_or(line), 150) {
        line if line.is_empty() => unknown,
        line => tr("Error: {}").replacen("{}", &line, 1),
    }
}

fn show_log(app: &mut Installer) {
    let log = match app.progress.log.as_str() {
        "" => tr("Log not available."),
        log => log.into(),
    };
    let path = bootc_shared::offline::log_dir().join("install.log");
    let path = tr("Full log: {path}").replace("{path}", &path.to_string_lossy());
    app.ui.set("BootcDialogOutput/log_view", "text", log);
    app.ui.set("BootcDialogOutput/lbl_path", "label", path);
    app.ui
        .set("BootcDialogOutput/save_banner", "revealed", false);
    app.ui.present("BootcDialogOutput");
}

/// Writes the log into a folder, next to what is there.
fn save_log(app: &mut Installer, folder: &std::path::Path) {
    let names = (1..).map(|i| match i {
        1 => "install.log".to_owned(),
        i => format!("install-{i}.log"),
    });
    let file = names
        .map(|name| folder.join(name))
        .find(|file| !file.exists());
    let Some(file) = file else { return };
    if let Err(error) = std::fs::write(file, &app.progress.log) {
        let title = tr("Could not save log: {error}").replace("{error}", &error.to_string());
        app.ui.set("BootcDialogOutput/save_banner", "title", title);
        app.ui
            .set("BootcDialogOutput/save_banner", "revealed", true);
    }
}

fn reboot(app: &mut Installer, ev: &mut Event<'_>) {
    if app.is_demo() {
        return ev.close();
    }
    let commands: [&[&str]; 2] = [&["systemctl", "reboot"], &["reboot"]];
    let job = move || commands.iter().any(|argv| system::ask_host(argv).is_some());
    app.background(ev, job, |app, done, _| {
        if !done {
            app.ui.present("reboot_dialog");
        }
    });
}

pub fn signal(app: &mut Installer, what: &str, ev: &mut Event<'_>) {
    match what {
        "log" => show_log(app),
        "copy_log" => {
            let log = app.progress.log.clone();
            super::progress::copy(app, "BootcDialogOutput/btn_copy", log, ev);
        }
        // Rune asks for a file only to open it, so the log goes into a folder.
        "save_log" => ev.open_folder(tr("Save Log"), |app: &mut Installer, folder, _| {
            save_log(app, &folder);
        }),
        "retry" => match app.autoinstall.clone() {
            Some(recipe) => autoinstall::start(app, recipe, ev),
            None => app.go(Page::Confirm, ev),
        },
        "reboot" => reboot(app, ev),
        "close" => ev.close(),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_most_certain_line_says_what_went_wrong() {
        let log = "info: could not find a cache\nfoo failed\nerror: disk is odd\nbar failed\n";
        assert_eq!(failure_line(log), Some("error: disk is odd"));
        assert_eq!(log_hint(log), "Error: disk is odd");
        assert_eq!(failure_line("all is well\n"), None);
    }

    #[test]
    fn known_failures_come_with_advice() {
        let hint = log_hint("ERROR: write /mnt: no space left on device");
        assert!(hint.starts_with("Not enough disk space."), "{hint}");
    }

    #[test]
    fn long_messages_are_cut() {
        assert_eq!(shortened("a  b\nc", 10), "a b c");
        assert_eq!(shortened("abcdef", 4), "abc…");
    }
}
