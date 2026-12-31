//! Goes through the wizard by itself, for the end-to-end tests (`tests/e2e`). A build has it with
//! the feature `e2e` alone, and it needs `BOOTC_TEST`. It presses what a person would. With
//! `BOOTC_TEST_ENCRYPT` it also encrypts the disk with a passphrase.

use std::time::Duration;

use bootc_shared::rules::Outcome;

use crate::region::Region;
use crate::wizard::{Page, Remote, Wizard};

const PASSWORD: &str = "e2e-password";
/// Of `shared/e2e/test-credentials.json`. The VM test types it at the boot prompt as US key
/// codes, so it has only keys that are the same on a US and a German layout.
const PASSPHRASE: &str = "kdeluks2026passphrase";
const FIELDS: [(&str, &str); 4] = [
    ("fullname", "E2E User"),
    ("username", "e2euser"),
    ("password", PASSWORD),
    ("password-again", PASSWORD),
];
const REGIONS: [(Region, &str, &str); 3] = [
    (Region::Language, "language", "de_DE.UTF-8"),
    (Region::Keyboard, "keyboard", "de"),
    (Region::Timezone, "timezone", "Europe/Berlin"),
];

/// Takes a step twice a second until the last page is there.
pub fn start(remote: Remote) {
    if std::env::var_os("BOOTC_TEST").is_none() {
        return;
    }
    let encrypt = std::env::var_os("BOOTC_TEST_ENCRYPT").is_some();
    std::thread::spawn(move || {
        let mut shown = None;
        loop {
            std::thread::sleep(Duration::from_millis(500));
            let (send, page) = std::sync::mpsc::channel();
            remote(Box::new(move |wizard| {
                step(wizard, encrypt);
                let _ = send.send(wizard.page);
            }));
            // The window is gone.
            let Ok(page) = page.recv() else { return };
            if shown.replace(page) != Some(page) {
                println!("[e2e] {}", page.id());
            }
        }
    });
}

fn step(wizard: &mut Wizard, encrypt: bool) {
    if wizard.dialog().is_some() {
        // The one of the two that is there.
        wizard.press("erase");
        return wizard.press("install");
    }
    match wizard.page {
        Page::Language | Page::Keyboard | Page::Timezone => {
            for (region, list, value) in REGIONS {
                let rows = &mut wizard.system.regions.lists[region as usize];
                // The machine of the test has few languages.
                if rows.iter().all(|(id, _)| id != value) {
                    rows.push((value.into(), value.into()));
                }
                wizard.pick(list, value);
            }
            wizard.press("next");
        }
        Page::Disk if !wizard.can_continue() => {
            let first = wizard.disks.iter().find(|disk| disk.needs.is_none());
            if let Some(path) = first.map(|disk| disk.info.path.clone()) {
                wizard.pick("disk", &path);
            }
        }
        Page::Encryption => {
            if encrypt {
                wizard.pick("encryption", "luks-passphrase");
                wizard.write("passphrase", PASSPHRASE);
                wizard.write("passphrase-again", PASSPHRASE);
            } else {
                wizard.pick("encryption", "none");
            }
            wizard.press("next");
        }
        Page::Account => {
            for (field, text) in FIELDS {
                wizard.write(field, text);
            }
            wizard.press("next");
        }
        Page::Passphrase => {
            wizard.write("passphrase", PASSWORD);
            wizard.write("passphrase-again", PASSWORD);
            wizard.press("next");
        }
        Page::Recovery => {
            wizard.toggle("key-saved", true);
            wizard.press("next");
        }
        Page::Done => {
            println!("[e2e] title: {}", wizard.screen().title);
            let succeeded = wizard.outcome() == Some(Outcome::Succeeded);
            println!("[e2e] succeeded: {succeeded}");
            wizard.press("close");
        }
        _ => wizard.press("next"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preview;
    use crate::wizard::Desktop;

    #[test]
    fn it_encrypts_the_disk_when_the_test_asks() {
        let mut wizard = preview::open("welcome", Desktop::default()).unwrap();
        // The end-to-end test runs the deprecated command, which asks before the install.
        wizard.system.daemon = false;
        let mut asked_with = None;
        for _ in 0..40 {
            if wizard.dialog().is_some() {
                // The passphrase is forgotten once the install is over.
                let choices = wizard.choices();
                asked_with = Some((choices.encryption, choices.passphrase));
            }
            step(&mut wizard, true);
        }
        assert_eq!(wizard.page, Page::Done);
        let wanted = ("luks-passphrase".to_owned(), PASSPHRASE.to_owned());
        assert_eq!(asked_with, Some(wanted));
    }

    #[test]
    fn it_gets_to_the_last_page() {
        let mut wizard = preview::open("welcome", Desktop::default()).unwrap();
        for _ in 0..40 {
            step(&mut wizard, false);
            if wizard.page == Page::Passphrase {
                // The one of this computer has no TPM.
                wizard.write("passphrase", PASSWORD);
                wizard.write("passphrase-again", PASSWORD);
            }
        }
        assert_eq!(wizard.page, Page::Done);
    }
}
