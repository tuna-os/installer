//! A second disk for /var: when it is offered, which disk it is, and whether what is on it
//! stays. Only the deprecated command takes one.

use crate::disks::Disk;
use crate::recipe::VarDisk;
use crate::wizard::Wizard;

#[derive(Default)]
pub(crate) struct Var {
    pub on: bool,
    pub disk: Option<String>,
    /// What the user wants for a disk that may have something on it.
    pub keep: bool,
    /// Whether the disk has a filesystem, or nothing when the host can't tell. None at all
    /// while it is asked.
    pub found: Option<Option<bool>>,
    /// Counts the questions, so that the answer about another disk is dropped.
    asked: u64,
}

impl Wizard {
    /// Whether this install can have a disk of its own for /var. fisherman refuses one with
    /// composefs or ZFS, and the daemon has no field for it.
    pub(crate) fn var_offered(&self) -> bool {
        let chosen = self.disk().is_some();
        chosen && self.var_allowed() && self.var_disks().next().is_some()
    }

    /// Whether the disk page offers one once the system disk is chosen. A frontend that goes
    /// on at a tap on a disk must not do so then.
    pub fn var_possible(&self) -> bool {
        let usable = self.disks.iter().filter(|disk| disk.needs.is_none());
        usable.count() > 1 && self.var_allowed()
    }

    /// What the backend and the image say, whatever the disks are.
    fn var_allowed(&self) -> bool {
        if self.system.daemon {
            return false;
        }
        let choices = self.choices_without_var_disk();
        let filesystem = self.system.filesystem(&choices);
        self.system.composefs(&choices) == Ok(false)
            && filesystem.is_ok_and(|filesystem| filesystem != "zfs")
    }

    /// The disks that are not the system's. One that is too small, or has no medium, is no
    /// target.
    pub(crate) fn var_disks(&self) -> impl Iterator<Item = &Disk> {
        let others = self.disks.iter();
        others.filter(|disk| disk.needs.is_none() && Some(&disk.info.path) != self.disk.as_ref())
    }

    /// The disk that is to hold /var, when one is picked and can.
    pub(crate) fn var_disk(&self) -> Option<&Disk> {
        let path = self.var.disk.as_ref()?;
        let fits = self.var.on && self.var_offered();
        self.var_disks()
            .find(|disk| fits && disk.info.path == *path)
    }

    /// Whether what is on it stays. A blank disk has nothing to keep.
    pub(crate) fn keeps_var(&self) -> bool {
        self.var.found != Some(Some(false)) && self.var.keep
    }

    /// The disk for the recipe. None before it is known what is on it.
    pub(crate) fn var_choice(&self) -> Option<VarDisk> {
        self.var.found?;
        let path = self.var_disk()?.info.path.clone();
        let keep = self.keeps_var();
        Some(VarDisk { path, keep })
    }

    pub(crate) fn toggle_var(&mut self, on: bool) {
        self.var.on = on;
        if !on {
            self.var.disk = None;
        }
    }

    pub(crate) fn pick_var_disk(&mut self, path: &str) {
        if self.var.disk.as_deref() != Some(path) {
            self.var.keep = true;
        }
        self.var.disk = Some(path.into());
        // It can't be encrypted.
        self.encryption = "none".into();
        self.set_field("passphrase", "");
        self.set_field("passphrase-again", "");
        self.check_encryption();
        self.ask_var_disk();
    }

    /// Asks the host what is on the disk.
    pub(crate) fn ask_var_disk(&mut self) {
        let Some(path) = self.var.disk.clone() else {
            return;
        };
        self.var.found = None;
        self.var.asked += 1;
        let question = self.var.asked;
        let ask = self.system.has_filesystem;
        self.background(
            move || ask(&path),
            move |wizard, found| {
                if wizard.var.asked == question {
                    wizard.var.found = Some(found);
                }
            },
        );
    }

    /// Drops what can't be chosen any more.
    pub(crate) fn settle_var_disk(&mut self) {
        if !self.var.on {
            return;
        }
        if !self.var_offered() {
            self.toggle_var(false);
        } else if self.var_disk().is_none() {
            self.var.disk = None;
        }
    }
}
