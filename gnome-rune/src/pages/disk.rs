//! The disk to install to, its filesystem, the name of the computer and a second disk for
//! `/var`.

use std::path::Path;
use std::sync::OnceLock;

use adw::Event;
use bootc_shared::model::DiskInfo;
use serde_json::{Value, json};

use crate::app::Installer;
use crate::checks::Field;
use crate::files;
use crate::i18n::{fill, tr, tr_with};
use crate::recipe::{FILESYSTEM, Image, VarDisk};
use crate::system;

#[derive(Default)]
pub struct State {
    /// What the filesystem row offers.
    filesystems: Vec<String>,
    /// The tool of the filesystem that is not there, with the package that has it.
    missing: Option<(&'static str, &'static str)>,
    /// The disk of `BOOTC_VIRTUAL_DISK` is picked.
    virtual_on: bool,
    /// The hostname that was suggested, which a new image may replace.
    suggested: String,
}

/// The tools that make a filesystem, with their packages.
const TOOLS: [(&str, &str, &str); 3] = [
    ("xfs", "mkfs.xfs", "xfsprogs"),
    ("btrfs", "mkfs.btrfs", "btrfs-progs"),
    ("zfs", "zpool", "zfsutils-linux"),
];

/// `953.9 GiB · NVMe · /dev/nvme0n1`.
fn describe(disk: &DiskInfo) -> String {
    let path = if disk.path == disk.title {
        ""
    } else {
        &disk.path
    };
    let facts = [&*disk.size_label, &*disk.transport_label, path];
    let facts: Vec<&str> = facts.into_iter().filter(|f| !f.is_empty()).collect();
    facts.join(" · ")
}

/// The disks fisherman left out because they are too small.
fn too_small(probe: &str) -> Vec<DiskInfo> {
    let probe: Value = serde_json::from_str(probe).unwrap_or_default();
    let disks = probe.get("disks").and_then(Value::as_array);
    let small = disks.into_iter().flatten().filter(|d| {
        d.get("eligible") != Some(&json!(true))
            && d.get("excluded_reason") == Some(&json!("too_small"))
    });
    let disk = |d: &Value| {
        let text = |key: &str| {
            d.get(key)
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_owned()
        };
        let (path, model) = (text("path"), text("model"));
        DiskInfo {
            title: if model.is_empty() {
                path.clone()
            } else {
                model.clone()
            },
            path,
            model,
            size_label: text("size_label"),
            transport_label: text("transport_label"),
            removable: d.get("removable") == Some(&json!(true)),
        }
    };
    small.map(disk).collect()
}

fn row(i: usize) -> String {
    format!("disk-{i}")
}

fn var_row(i: usize) -> String {
    format!("var-disk-{i}")
}

pub fn build(app: &mut Installer) {
    let disks = app.system.facts.disks.clone();
    for (row, class, group) in [
        (row as fn(usize) -> String, "disk.pick", "disk/group_disks"),
        (var_row, "disk.pick_var", "disk/group_var_disks"),
    ] {
        for (i, disk) in disks.iter().enumerate() {
            let id = row(i);
            app.ui.append(group, "BootcDefaultDiskEntry", &id);
            app.ui.set(&id, "title", disk.title.as_str());
            app.ui.set(&id, "subtitle", describe(disk));
            let button = format!("{id}/chk_button");
            if i > 0 {
                let first = format!("{}/chk_button", row(0));
                app.ui.set_object(&button, "group", &first);
            }
            app.ui.connect(&button, "toggled", &format!("{class}:{i}"));
        }
    }
    if virtual_disk().is_some() {
        app.ui.append("disk/group_disks", "PickRow", VIRTUAL);
        let button = format!("{VIRTUAL}/select_button");
        if !disks.is_empty() {
            let first = format!("{}/chk_button", row(0));
            app.ui.set_object(&button, "group", &first);
        }
        app.ui.connect(&button, "toggled", "disk.pick_virtual");
    } else if disks.is_empty() {
        let icon = "dialog-warning-symbolic";
        files::add_fact(&mut app.ui, "disk/group_disks", "no_disks", "", "", icon);
    }
    for (i, disk) in too_small(&app.system.facts.raw).iter().enumerate() {
        let id = format!("small-disk-{i}");
        files::add_fact(&mut app.ui, "disk/group_disks", &id, &disk.title, "", "");
        app.ui.set(&id, "sensitive", false);
    }
    app.ui
        .append("disk/group_device_name", "FieldMessage", "hostname_message");
    for (object, signal, handler) in [
        ("disk/filesystem_row", "notify::selected", "disk.filesystem"),
        ("disk/hostname_entry", "changed", "disk.hostname"),
        ("disk/var_disk_switch", "notify::active", "disk.var"),
        ("disk/var_disk_keep_switch", "notify::active", "disk.keep"),
        (
            "BootcDefaultDiskConfirmModal/btn_cancel",
            "clicked",
            "disk.cancel",
        ),
        (
            "BootcDefaultDiskConfirmModal/btn_apply",
            "clicked",
            "disk.apply",
        ),
    ] {
        app.ui.connect(object, signal, handler);
    }
    let dialog = "BootcDefaultDiskConfirmModal/group_partitions";
    files::add_fact(&mut app.ui, dialog, "erased_disk", "", "", "");
    if disks.len() == 1 {
        pick(app, 0);
    }
    refresh_image(app);
}

/// Picks a disk, as a press on its row does.
pub fn pick(app: &mut Installer, i: usize) {
    if let Some(disk) = app.system.facts.disks.get(i) {
        app.choices.disk = disk.path.clone();
        app.disk.virtual_on = false;
        app.ui
            .set(&format!("{}/chk_button", row(i)), "active", true);
        show_var_disks(app);
    }
}

const VIRTUAL: &str = "virtual-disk";
const VIRTUAL_SIZE: &str = "50G";

/// `BOOTC_VIRTUAL_DISK`, for trying the installer: a loop device that is there already, or
/// anything else to make one.
fn virtual_disk() -> Option<String> {
    std::env::var("BOOTC_VIRTUAL_DISK")
        .ok()
        .filter(|v| !v.is_empty())
}

fn pick_virtual(app: &mut Installer) {
    app.disk.virtual_on = true;
    let device = virtual_disk().filter(|path| path.starts_with("/dev/"));
    app.choices.disk = device.unwrap_or_default();
    show_var_disks(app);
}

/// Makes a file and attaches it as a loop device, whose path it returns.
fn make_virtual_disk() -> Option<String> {
    let folder = std::env::var_os("XDG_CACHE_HOME").map(std::path::PathBuf::from);
    let folder = folder.filter(|f| f.is_absolute()).or_else(|| {
        let home = std::env::var_os("HOME")?;
        Some(Path::new(&home).join(".cache"))
    });
    let folder = folder?.join("bootc-installer");
    let file = folder.join("virtual-disk.img");
    let made = std::fs::create_dir_all(&folder)
        .and_then(|()| {
            let options = std::fs::OpenOptions::new()
                .create(true)
                .truncate(false)
                .write(true)
                .open(&file)?;
            options.set_len(50 << 30)
        })
        .inspect_err(|error| eprintln!("{}: {error}", file.display()));
    made.ok()?;
    let attach = ["pkexec", "losetup", "-fP", "--show", "--", file.to_str()?];
    let device = system::ask_host(&attach).map(|out| out.trim().to_owned());
    device.filter(|device| device.starts_with("/dev/"))
}

/// Puts a name for the computer in its field, as if it were typed.
pub fn set_hostname(app: &mut Installer, name: &str, ev: &mut Event<'_>) {
    app.ui.set("disk/hostname_entry", "text", name);
    signal(app, "hostname", "", ev);
}

/// Brings the page up to date with the image: what filesystems it takes and what it calls the
/// computer.
fn refresh_image(app: &mut Installer) {
    let (choices, default, stem) = match &app.choices.image {
        Image::Listed(leaf) => (
            leaf.filesystems.clone(),
            leaf.filesystem.clone(),
            leaf.default_hostname.clone(),
        ),
        _ => Default::default(),
    };
    let choices = match choices.is_empty() {
        true => vec![FILESYSTEM.to_owned()],
        false => choices,
    };
    if app.disk.filesystems != choices {
        let at = choices.iter().position(|f| *f == default).unwrap_or(0);
        app.choices.filesystem = Some(choices[at].clone());
        app.disk.filesystems = choices;
        show_filesystems(app);
    }
    let typed = app.ui.string("disk/hostname_entry", "text");
    if ["", "localhost", &app.disk.suggested].contains(&typed.trim()) {
        let name = app.system.suggest_hostname(&stem);
        app.ui.set("disk/hostname_entry", "text", name.as_str());
        app.choices.hostname = name.clone();
        app.disk.suggested = name;
    }
    check_tool(app);
    show_var_disks(app);
}

/// The name of a filesystem in the list of the disk page.
fn label(app: &Installer, filesystem: &str) -> String {
    match filesystem {
        "xfs" => "XFS".into(),
        "btrfs" => tr("Btrfs (with subvolumes)"),
        "zfs" => match app.system.brand.text("filesystem_zfs_label") {
            text if text.is_empty() => "ZFS".into(),
            text => text,
        },
        other => other.to_uppercase(),
    }
}

fn show_filesystems(app: &mut Installer) {
    let labels: Vec<String> = app.disk.filesystems.iter().map(|f| label(app, f)).collect();
    let picked = app.choices.filesystem.as_ref();
    let at = app.disk.filesystems.iter().position(|f| Some(f) == picked);
    let several = labels.len() > 1;
    app.ui.set_strings("disk/filesystem_row", labels);
    app.ui
        .set("disk/filesystem_row", "selected", at.unwrap_or(0) as f64);
    app.ui.set("disk/filesystem_row", "visible", several);
}

fn has_tool(tool: &str) -> bool {
    let script = "command -v \"$1\" || test -x \"/usr/sbin/$1\" || test -x \"/sbin/$1\"";
    system::ask_host(&["sh", "-c", script, "sh", tool]).is_some()
}

/// Looks for the tool that makes the filesystem on the host.
fn check_tool(app: &mut Installer) {
    static FOUND: OnceLock<Vec<bool>> = OnceLock::new();
    let live = app.is_live();
    let found = FOUND.get_or_init(|| TOOLS.map(|(_, tool, _)| !live || has_tool(tool)).into());
    let picked = app.choices.filesystem.as_deref().unwrap_or("");
    let missing = TOOLS
        .iter()
        .zip(found)
        .find(|((fs, ..), found)| *fs == picked && !**found);
    app.disk.missing = missing.map(|((_, tool, package), _)| (*tool, *package));
    let (mut about, mut title) = (String::new(), String::new());
    if let Some((tool, package)) = app.disk.missing {
        let install = tr("Install the \"{}\" package on the host to use this filesystem");
        about = install.replacen("{}", package, 1);
        let missing = tr("Missing host tool: \"{}\" — install the \"{}\" package");
        title = missing.replacen("{}", tool, 1).replacen("{}", package, 1);
    }
    let wrong = app.disk.missing.is_some();
    files::set_error(&mut app.ui, "disk/filesystem_row", wrong);
    app.ui.set("disk/filesystem_row", "subtitle", about);
    app.ui.set("disk/fs_tool_error_banner", "title", title);
    app.ui.set("disk/fs_tool_error_banner", "visible", wrong);
    app.ui.set("disk/fs_tool_error_banner", "revealed", wrong);
}

/// Whether the new system can keep `/var` on another disk.
fn takes_var_disk(app: &Installer) -> bool {
    let composefs = matches!(&app.choices.image, Image::Listed(leaf) if leaf.composefs);
    !composefs && app.choices.filesystem.as_deref() != Some("zfs")
}

fn show_var_disks(app: &mut Installer) {
    let offered = takes_var_disk(app);
    let why = match offered {
        true => String::new(),
        false => app
            .system
            .brand
            .text("validate_var_disk_unsupported_composefs"),
    };
    app.ui.set("disk/var_disk_switch", "sensitive", offered);
    app.ui.set("disk/var_disk_switch", "subtitle", why);
    if !offered {
        app.ui.set("disk/var_disk_switch", "active", false);
    }
    let on = app.ui.bool("disk/var_disk_switch", "active");
    let system = app.choices.disk.clone();
    if !on
        || app
            .choices
            .var_disk
            .as_ref()
            .is_some_and(|v| v.path == system)
    {
        app.choices.var_disk = None;
    }
    let picked = app.choices.var_disk.clone();
    let mut others = false;
    for i in 0..app.system.facts.disks.len() {
        let path = &app.system.facts.disks[i].path;
        let (other, active) = (
            *path != system,
            picked.as_ref().is_some_and(|v| v.path == *path),
        );
        others |= other;
        app.ui.set(&var_row(i), "visible", other);
        app.ui
            .set(&format!("{}/chk_button", var_row(i)), "active", active);
    }
    let about = match others {
        true => tr("Select the disk for /var, or turn off “Use a separate data disk”."),
        false => tr("There is no other disk. Turn off “Use a separate data disk” to continue."),
    };
    app.ui.set("disk/group_var_disks", "description", about);
    app.ui.set("disk/group_var_disks", "visible", on);
    if picked.is_none() {
        app.ui.set("disk/group_var_disk_existing", "visible", false);
    }
}

fn pick_var(app: &mut Installer, i: usize, ev: &mut Event<'_>) {
    let Some(disk) = app.system.facts.disks.get(i) else {
        return;
    };
    let path = disk.path.clone();
    // Keeps what is on it until it is known to be empty.
    app.choices.var_disk = Some(VarDisk {
        path: path.clone(),
        keep: true,
    });
    app.ui.set("disk/var_disk_keep_switch", "active", true);
    app.ui.set("disk/group_var_disk_existing", "visible", true);
    let asked = path.clone();
    let job = move || {
        let found = system::ask_host(&["lsblk", "-no", "FSTYPE", "--", &asked])?;
        Some(!found.trim().is_empty())
    };
    app.background(ev, job, move |app, used, _| {
        let var = app.choices.var_disk.as_mut().filter(|v| v.path == path);
        if let (Some(var), Some(false)) = (var, used) {
            var.keep = false;
            app.ui.set("disk/group_var_disk_existing", "visible", false);
        }
    });
}

pub fn relabel(app: &mut Installer) {
    if virtual_disk().is_some() {
        let about = tr("Creates a %s disk image and attaches it as a loop device");
        let title = tr("Virtual disk (for VMs / testing)");
        app.ui.set(VIRTUAL, "title", title);
        app.ui
            .set(VIRTUAL, "subtitle", fill(&about, &[VIRTUAL_SIZE]));
    }
    let small = too_small(&app.system.facts.raw);
    for (i, disk) in small.iter().enumerate() {
        let about = format!("{} · {}", describe(disk), tr("Minimum 50 GiB required"));
        app.ui.set(&format!("small-disk-{i}"), "subtitle", about);
    }
    if app.system.facts.disks.is_empty() {
        let (title, about) = match &app.system.probe_error {
            Some(error) => (tr("Could not detect disks"), error.clone()),
            None => (
                if small.is_empty() {
                    tr("No disks detected")
                } else {
                    tr("No eligible disks")
                },
                tr(
                    "Connect a disk of at least 50 GiB to install to. Nothing can be installed \
                    until one is available.",
                ),
            ),
        };
        app.ui.set("no_disks", "title", title);
        app.ui.set("no_disks", "subtitle", about);
    }
    show_filesystems(app);
    check_tool(app);
    show_var_disks(app);
}

pub fn enter(app: &mut Installer) {
    refresh_image(app);
    let unplugged = on_battery(Path::new("/sys/class/power_supply"));
    app.ui.set("disk/battery_banner", "revealed", unplugged);
}

/// Whether there is a power adapter, and it gives no power.
fn on_battery(supplies: &Path) -> bool {
    let supplies = std::fs::read_dir(supplies).into_iter().flatten().flatten();
    supplies.into_iter().any(|supply| {
        let read = |file: &str| std::fs::read_to_string(supply.path().join(file)).ok();
        let mains = read("type").is_some_and(|t| ["Mains", "UPS"].contains(&t.trim()));
        mains && read("online").is_some_and(|o| o.trim() == "0")
    })
}

pub fn complete(app: &Installer) -> bool {
    let var = app.ui.bool("disk/var_disk_switch", "active");
    (!app.choices.disk.is_empty() || app.disk.virtual_on)
        && app.disk.missing.is_none()
        && app.checks.ok(Field::Hostname)
        && (!var || app.choices.var_disk.is_some())
}

/// Asks once more before going on.
pub fn leave(app: &mut Installer, ev: &mut Event<'_>) -> bool {
    if !app.choices.disk.is_empty() {
        ask(app);
        return false;
    }
    app.background(ev, make_virtual_disk, |app, device, _| match device {
        Some(device) if app.disk.virtual_on => {
            app.choices.disk = device;
            ask(app);
        }
        Some(_) => {}
        None => eprintln!("there is no virtual disk"),
    });
    false
}

fn ask(app: &mut Installer) {
    app.ui
        .set("erased_disk", "title", app.choices.disk.as_str());
    app.ui
        .set("erased_disk", "subtitle", tr("Entire disk will be used."));
    app.ui.present("BootcDefaultDiskConfirmModal");
}

pub fn signal(app: &mut Installer, what: &str, which: &str, ev: &mut Event<'_>) {
    let index = which.parse().unwrap_or(0);
    let pressed =
        |app: &Installer, row: String| app.ui.bool(&format!("{row}/chk_button"), "active");
    match what {
        "pick" if pressed(app, row(index)) => pick(app, index),
        "pick_virtual" if app.ui.bool(&format!("{VIRTUAL}/select_button"), "active") => {
            pick_virtual(app);
        }
        "pick_var" if pressed(app, var_row(index)) => pick_var(app, index, ev),
        "filesystem" => {
            let at = app.ui.number("disk/filesystem_row", "selected") as usize;
            if let Some(filesystem) = app.disk.filesystems.get(at) {
                app.choices.filesystem = Some(filesystem.clone());
                check_tool(app);
                show_var_disks(app);
            }
        }
        "hostname" => {
            let name = app
                .ui
                .string("disk/hostname_entry", "text")
                .trim()
                .to_owned();
            app.check(Field::Hostname, json!({ "hostname": name }), ev);
            app.choices.hostname = name;
        }
        "var" => show_var_disks(app),
        "keep" => {
            let keep = app.ui.bool("disk/var_disk_keep_switch", "active");
            if let Some(var) = &mut app.choices.var_disk {
                var.keep = keep;
            }
        }
        "cancel" => app.ui.close("BootcDefaultDiskConfirmModal"),
        "apply" => {
            app.ui.close("BootcDefaultDiskConfirmModal");
            app.advance(ev);
        }
        _ => {}
    }
}

/// `Model (/dev/sda, 500 GiB)`, for the summary.
pub fn summary(app: &Installer) -> String {
    let path = &app.choices.disk;
    let disk = app.system.facts.disks.iter().find(|d| d.path == *path);
    let (model, size) = disk.map_or(("", ""), |d| (d.model.trim(), &*d.size_label));
    let facts: Vec<&str> = [path.as_str(), size]
        .into_iter()
        .filter(|f| !f.is_empty())
        .collect();
    if model.is_empty() || model == path {
        match size {
            "" => path.clone(),
            size => format!("{path} ({size})"),
        }
    } else {
        format!("{model} ({})", facts.join(", "))
    }
}

/// The disks that lose what is on them, as in "a, b and c".
pub fn list(disks: &[&str]) -> String {
    match disks {
        [] => String::new(),
        [only] => only.to_string(),
        [first @ .., last] => {
            let values = [("first", &*first.join(", ")), ("second", *last)];
            tr_with("{first} and {second}", &values)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_disks_are_told_apart_from_the_other_ones_left_out() {
        let probe = json!({"disks": [
            {"path": "/dev/sda", "model": "Stick", "size_label": "8 GiB", "transport_label": "USB",
             "eligible": false, "excluded_reason": "too_small"},
            {"path": "/dev/sr0", "eligible": false, "excluded_reason": "optical"},
            {"path": "/dev/nvme0n1", "eligible": true},
        ]});
        let small = too_small(&probe.to_string());
        assert_eq!(small.len(), 1);
        assert_eq!(describe(&small[0]), "8 GiB · USB · /dev/sda");
    }

    #[test]
    fn disks_are_listed_as_a_person_would() {
        assert_eq!(list(&["/dev/sda"]), "/dev/sda");
        assert_eq!(list(&["/dev/sda", "/dev/sdb"]), "/dev/sda and /dev/sdb");
    }
}
