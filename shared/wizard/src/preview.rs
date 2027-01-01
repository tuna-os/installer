//! `--page NAME`: a page as it looks after someone filled it in, for its picture. The computer
//! is made up, so that the pictures are the same everywhere; the product is this one's.

use bootc_shared::fishermand::daemon_probe_to_facts;
use bootc_shared::rules::{InstallMode, Outcome};
use bootc_shared::{branding, image_catalog};
use serde_json::{Map, Value, json};

use crate::access::ScreenReader;
use crate::companion;
use crate::gate;
use crate::install;
use crate::recipe::Image;
use crate::region::Regions;
use crate::run;
use crate::screen::Paragraph;
use crate::system::System;
use crate::wizard::{Desktop, Dialog, Effect, Network, PAGES, Page, Wizard};

/// Every page, and every state of one that has another picture.
pub const NAMES: [&str; 39] = [
    "welcome",
    "language",
    "keyboard",
    "timezone",
    "prerelease",
    "eula",
    "image",
    "network",
    "disk",
    "no-disk",
    "var-disk",
    "wipe-or-free",
    "encryption",
    "passphrase",
    "account",
    "phone",
    "confirm",
    "confirm-erase",
    "confirm-source",
    "install",
    "install-log",
    "cannot-stop",
    "stop",
    "recovery-key",
    "leave",
    "done",
    "done-details",
    "done-soft-reboot",
    "done-migrate",
    "failed",
    "failed-move",
    "failed-log",
    "cancelled",
    "requirements-ram",
    "requirements-cpu",
    "requirements-uefi",
    "rst",
    "credits",
    "accessibility",
];

/// A laptop with another system on its disk, a second disk and two that can't be used.
fn probe() -> Value {
    let gib = 1_u64 << 30;
    let disk = |path: &str, model: &str, transport: &str, size: u64, serial: &str| {
        json!({
            "path": path, "model": model, "vendor": "", "transport": transport,
            "sizeBytes": size * gib, "sizeLabel": format!("{size} GiB"), "serial": serial,
            "removable": transport == "usb", "eligible": true, "freeBytes": size * gib,
            "minimalSizeBytes": 20 * gib,
            "existingData": { "hasPartitionTable": false, "operatingSystems": [] },
        })
    };
    let mut disks = [
        disk(
            "/dev/nvme0n1",
            "Samsung SSD 990 PRO",
            "nvme",
            931,
            "S6Z1NJ0W123456",
        ),
        disk("/dev/sda", "WD Blue 2 TB", "sata", 1863, "WD-WX11A1234567"),
        disk("/dev/sdb", "SanDisk Extreme", "usb", 119, "323130313233"),
        disk("/dev/mmcblk0", "SD Card", "mmc", 15, ""),
    ];
    disks[0]["freeBytes"] = json!(412 * gib);
    disks[0]["existingData"] = json!({
        "hasPartitionTable": true, "partitionTableType": "gpt", "operatingSystems": ["Windows"],
        "partitions": [
            { "path": "/dev/nvme0n1p1", "fstype": "vfat", "sizeBytes": gib / 4 },
            { "path": "/dev/nvme0n1p2", "fstype": "ntfs", "sizeBytes": 518 * gib },
        ],
    });
    json!({
        "protocolVersion": 1, "disks": disks, "tpm": { "usable": false },
        "live": { "isLive": true, "liveImage": "ghcr.io/example/os:stable" },
        "handoff": { "mode": "reboot" },
    })
}

/// Made-up people, more than fit in a window.
fn credits() -> Vec<Paragraph> {
    let sections = ["Maintainers", "Contributors", "Thanks"];
    let people = ["Alex", "Kim", "Noor", "Robin", "Sam", "Toni", "Yuki", "Zoe"];
    let section = |title: &&str| {
        let names = people.map(|name| Paragraph::Text(format!("{name} · {title}")));
        std::iter::once(Paragraph::Heading((*title).into())).chain(names)
    };
    sections.iter().flat_map(section).collect()
}

/// The made-up computer, with fishermand on it.
pub fn system(brand: branding::Branding) -> System {
    let facts = daemon_probe_to_facts(&probe(), &Value::Null).expect("the probe above is one");
    let catalog = include_str!("../../walkthrough/capture-catalog.json");
    let catalog = image_catalog::parse_manifest(catalog).expect("CI has it");
    let list = |values: &[(&str, &str)]| {
        let values = values.iter();
        values
            .map(|(id, name)| ((*id).to_owned(), (*name).to_owned()))
            .collect()
    };
    let mut system = System::new(Map::new(), brand, facts, catalog);
    system.daemon = true;
    system.demo = true;
    // The made-up disks have no answer of their own.
    system.has_filesystem = |_| Some(true);
    system.regions = Regions {
        lists: [
            list(&[
                ("da_DK.UTF-8", "Dansk (Danmark)"),
                ("de_DE.UTF-8", "Deutsch (Deutschland)"),
                ("en_GB.UTF-8", "English (United Kingdom)"),
                ("en_US.UTF-8", "English (United States)"),
                ("es_ES.UTF-8", "Español (España)"),
                ("fr_FR.UTF-8", "Français (France)"),
                ("it_IT.UTF-8", "Italiano (Italia)"),
                ("nl_NL.UTF-8", "Nederlands (Nederland)"),
                ("pl_PL.UTF-8", "Polski (Polska)"),
                ("pt_BR.UTF-8", "Português (Brasil)"),
                ("ru_RU.UTF-8", "Русский (Россия)"),
                ("ja_JP.UTF-8", "日本語 (日本)"),
            ]),
            list(&[
                ("dk", "Danish"),
                ("gb", "English (UK)"),
                ("us", "English (US)"),
                ("us+dvorak", "English (Dvorak)"),
                ("fr", "French"),
                ("de", "German"),
                ("de+neo", "German (Neo 2)"),
                ("it", "Italian"),
                ("no", "Norwegian"),
                ("pl", "Polish"),
                ("es", "Spanish"),
            ]),
            list(&[
                ("Africa/Cairo", "Cairo (Africa)"),
                ("America/Chicago", "Chicago (America)"),
                ("America/New_York", "New York (America)"),
                ("Asia/Tokyo", "Tokyo (Asia)"),
                ("Australia/Sydney", "Sydney (Australia)"),
                ("Europe/Berlin", "Berlin (Europe)"),
                ("Europe/London", "London (Europe)"),
                ("Europe/Paris", "Paris (Europe)"),
                ("UTC", "UTC"),
            ]),
        ],
        current: ["en_US.UTF-8", "us", "Europe/London"].map(Into::into),
    };
    system
}

/// Gives the question before the install the longest facts it can have, for a test of how they
/// are drawn: the plan of the deprecated command, whose names are whole sentences, and an image
/// reference with a digest, which has no space to break at. No page has a picture of it.
pub fn long_facts(wizard: &mut Wizard) {
    wizard.plan = Some(json!({
        "target": {
            "disk": "/dev/nvme0n1",
            "identity": {
                "model": "Samsung SSD 990 PRO",
                "serial": "S6Z1NJ0W123456",
                "size_bytes": 1_000_204_886_016_u64,
            },
        },
        "destroys": [{ "device": "/dev/nvme0n1", "effect": "wipe_disk" }],
    }));
    let digest = "0123456789abcdef".repeat(4);
    wizard.set_field("hostname", format!("ghcr.io/example/os@sha256:{digest}"));
}

/// The page as someone left it, or nothing when there is none of that name.
pub fn open(name: &str, desktop: Desktop) -> Option<Wizard> {
    NAMES.contains(&name).then_some(())?;
    let mut system = system(branding::get().clone());
    match name {
        // Only the deprecated command downloads an image.
        "image" | "network" => {
            system.daemon = false;
            system.facts.is_live = false;
            system.recipe.remove("imgref");
        }
        "encryption" => {
            system.daemon = false;
            system.facts.tpm_usable = true;
        }
        // Only the medium that runs, which is not listed. The minimum is that of the disk page.
        "no-disk" => {
            system.facts.disks.clear();
            system.facts.raw = json!({ "disks": [{
                "path": "/dev/sdb", "eligible": false, "excludedReason": "live_medium",
                "minimalSizeBytes": 20_u64 << 30,
            }] })
            .to_string();
        }
        // Only the deprecated command can copy the system that runs.
        "confirm-source" => {
            system.daemon = false;
            system.facts.is_live = false;
            system.recipe.remove("imgref");
            let store = include_str!("../../probe/fixtures/bootc-store/store-inaccessible.json");
            let store: Value = serde_json::from_str(store).expect("CI has it");
            let probe = json!({
                "protocol_version": 1, "live": { "is_live": false }, "bootc_store": store,
            });
            system.facts.raw = probe.to_string();
        }
        "rst" => system.facts.intel_rst = true,
        // Only the deprecated command takes a second disk.
        "var-disk" => {
            system.daemon = false;
            let composefs = json!(false);
            system.recipe.insert("composeFsBackend".into(), composefs);
        }
        "credits" => system.credits = credits(),
        "prerelease" => system.disclaimer = Some(String::new()),
        "eula" => {
            let heading = |text: &str| Paragraph::Heading(text.into());
            let text = |text: &str| Paragraph::Text(text.into());
            system.agreement = Some(vec![
                heading("Your use of this software"),
                text(
                    "You may use, copy and share this software. It comes as it is, without a \
                      warranty of any kind.",
                ),
                Paragraph::Item("\u{2022} Parts of it have licenses of their own.".into()),
                Paragraph::Item("\u{2022} Those licenses go before this text.".into()),
                heading("Your data"),
                text("Nothing you do is sent anywhere unless you ask for it."),
            ]);
        }
        // The product has a store, and the deprecated command wrote a receipt.
        "done-details" => {
            system.daemon = false;
            system.brand.store_url = "https://example.org/store".into();
        }
        "done-migrate" => system.facts.handoff_mode = "migrate".into(),
        "done-soft-reboot" => system.facts.handoff_mode = "soft_reboot".into(),
        _ => {}
    }
    let mut wizard = Wizard::new(system, desktop);
    if name == "accessibility" && desktop.screen_reader == ScreenReader::Unknown {
        // Drawn on every desktop, also where the first page does not offer it.
        wizard.desktop.screen_reader = ScreenReader::Status;
    }
    let page = PAGES.into_iter().find(|page| page.id() == name);
    let page = page.unwrap_or(match name {
        "no-disk" | "rst" | "var-disk" => Page::Disk,
        "phone" => Page::Account,
        "confirm" | "confirm-erase" | "confirm-source" => Page::Account,
        "install-log" | "cannot-stop" | "stop" => Page::Progress,
        "leave" => Page::Recovery,
        name if name.starts_with("requirements") => Page::Welcome,
        "credits" | "accessibility" => Page::Welcome,
        _ => Page::Done,
    });
    wizard.gate = gate::find(name);
    if name == "confirm-source" {
        // The image that the store above runs.
        wizard.image = Image::Custom("ghcr.io/example/os:stable".into());
    }
    // What comes before the page.
    if page >= Page::Disk && name != "no-disk" {
        wizard.show(Page::Disk);
        wizard.pick_disk("/dev/nvme0n1".into());
    }
    if page >= Page::Encryption {
        wizard.show(Page::Account);
        let filled = [
            ("fullname", "Jo Fisher"),
            ("username", "jo"),
            ("password", "correct horse"),
            ("password-again", "correct horse"),
            ("passphrase", "correct horse"),
            ("passphrase-again", "correct horse"),
            ("hostname", "jo-laptop"),
        ];
        for (id, text) in filled {
            wizard.set_field(id, text);
        }
    }
    if name == "confirm-erase" {
        wizard.mode = InstallMode::Erase;
    }
    if page >= Page::Progress {
        wizard.run = install::Run::new(&wizard.system.brand.name);
        run::half_way().for_each(|line| wizard.run.hear(line));
        wizard.run.progress.recovery_key.clear();
        wizard.page = page;
    }
    match name {
        "var-disk" => {
            wizard.show(page);
            wizard.toggle("var-disk", true);
            wizard.pick("var-target", "/dev/sda");
        }
        "network" => {
            wizard.page = page;
            wizard.network = Network::Offline;
        }
        "eula" => {
            wizard.page = page;
            wizard.toggle("accept", true);
        }
        "confirm" | "confirm-erase" | "confirm-source" => {
            wizard.show(page);
            wizard.ask_to_begin();
        }
        "passphrase" => wizard.page = page,
        "phone" => wizard.dialog = Some(Dialog::Phone(None::<companion::Server>)),
        "credits" => wizard.dialog = Some(Dialog::Credits),
        "accessibility" => wizard.dialog = Some(Dialog::Accessibility),
        "install-log" => wizard.toggle("details", true),
        "cannot-stop" => wizard.run.unstoppable = true,
        "stop" => wizard.dialog = Some(Dialog::Stop),
        "recovery-key" => {
            wizard.show(page);
            wizard.key.noted = true;
        }
        "leave" => {
            wizard.show(page);
            wizard.dialog = Some(Dialog::Leave);
        }
        "done" | "done-migrate" | "done-soft-reboot" => {
            wizard.run.outcome = Some(Outcome::Succeeded);
            wizard.show(page);
        }
        "done-details" => {
            wizard.run.outcome = Some(Outcome::Succeeded);
            wizard.run.progress.receipt = Some(json!({
                "state": "check_set_up", "reason": "",
                "install_id": "0123456789abcdef".repeat(2),
            }));
            wizard.show(page);
            wizard.toggle("details", true);
        }
        "failed" | "failed-move" | "failed-log" => {
            let moved = name == "failed-move";
            wizard.run.preview_failure(moved);
            wizard.page = page;
            wizard.toggle("details", name == "failed-log");
        }
        "cancelled" => wizard.run.outcome = Some(Outcome::Cancelled),
        _ if page < Page::Progress => wizard.show(page),
        _ => {}
    }
    if page == Page::Progress {
        wizard.run.preview_on();
    }
    // A picture has no cursor in it, and shows what is chosen.
    wizard
        .effects
        .retain(|effect| matches!(effect, Effect::Scroll(_)));
    Some(wizard)
}
