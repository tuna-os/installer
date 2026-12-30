//! What to install, where, and how: the image, the disk, the encryption and the account.

use std::collections::HashMap;
use std::time::Duration;

use bootc_shared::branding::Branding;
use bootc_shared::image_catalog::{self, Catalog, ImageLeaf};
use bootc_shared::model::{self, Machine, Recipe};
use bootc_shared::rules::{self, InstallMode};
use bootc_shared::validate::{self, Problem};
use bootc_shared::{source_check, tour};
use rune_dux::rune_desktop::Event;
use serde_json::{Value, json};

use crate::app::Installer;
use crate::host::Disk;
use crate::i18n::tr;
use crate::session;

/// The filesystems on offer for an image that names none.
const OWN_FILESYSTEMS: [&str; 4] = ["xfs", "ext4", "btrfs", "zfs"];

/// The image picked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pick {
    #[default]
    None,
    /// The system that runs now.
    Live,
    /// The one at this place in the catalog.
    Leaf(usize),
    /// The product's own image, where there is no catalog.
    Default,
}

pub struct Choices {
    pub catalog: Option<Catalog>,
    /// The operator's `recipe.json`.
    pub operator: Option<Value>,
    pub pick: Pick,
    pub search: String,
    /// Copy the system this computer runs, rather than download it.
    pub reuse: bool,
    pub disk: Option<Disk>,
    /// Erase the disk, rather than use its free space.
    pub erase: bool,
    /// Seconds until the erase can go on.
    pub countdown: u8,
    counts: u64,
    pub encryption: String,
    pub passphrase: String,
    pub passphrase_again: String,
    pub passphrase_shown: bool,
    pub passphrases_differ: bool,
    pub filesystem: String,
    pub subvolumes: bool,
    pub hostname: String,
    pub hostname_typed: bool,
    pub username: String,
    pub full_name: String,
    pub password: String,
    pub password_again: String,
    pub password_shown: bool,
    /// What fisherman has against the choices so far, by field.
    pub problems: HashMap<String, Problem>,
    /// Counts the checks: only the last one is heard.
    asked: u64,
}

impl Choices {
    pub fn new(brand: &Branding) -> Self {
        Self {
            catalog: None,
            operator: None,
            pick: Pick::None,
            search: String::new(),
            reuse: false,
            disk: None,
            erase: true,
            countdown: 0,
            counts: 0,
            encryption: "none".into(),
            passphrase: String::new(),
            passphrase_again: String::new(),
            passphrase_shown: false,
            passphrases_differ: false,
            filesystem: "xfs".into(),
            subvolumes: false,
            hostname: first_hostname("", brand),
            hostname_typed: false,
            username: String::new(),
            full_name: String::new(),
            password: String::new(),
            password_again: String::new(),
            password_shown: false,
            problems: HashMap::new(),
            asked: 0,
        }
    }

    pub fn enter_existing_data(&mut self) {
        self.erase = self.needs_erase();
        self.countdown = match self.erase {
            true => rules::ERASE_COUNTDOWN_SECONDS,
            false => 0,
        };
    }

    /// Whether the free space of the disk is too little.
    pub fn needs_erase(&self) -> bool {
        let data = self.disk.as_ref().map(|d| &d.data);
        data.is_some_and(|d| d.has_data && !d.data_detected())
    }

    pub fn needs_passphrase(&self) -> bool {
        validate::needs_passphrase(&self.encryption)
    }
}

fn first_hostname(image: &str, brand: &Branding) -> String {
    let names = [image, brand.default_hostname.as_str(), "linux"];
    let name = names.into_iter().find(|name| !name.is_empty());
    name.unwrap_or_default().to_owned()
}

impl Installer {
    pub fn load_catalog(&mut self, ev: &mut Event<'_>) {
        let host = self.host.clone();
        let job = move || host.catalog();
        self.background(ev, Duration::ZERO, job, |app, (catalog, operator), ev| {
            app.set_catalog(catalog, operator, ev);
        });
    }

    /// Selects what the medium or the product says. An image that neither names is never picked
    /// for the user.
    pub fn set_catalog(&mut self, catalog: Catalog, operator: Option<Value>, ev: &mut Event<'_>) {
        let first = catalog.default_index(&self.brand.default_image);
        let is_empty = catalog.leaves.is_empty();
        self.choices.catalog = Some(catalog);
        self.choices.operator = operator;
        if self.choices.pick == Pick::None {
            let own = is_empty && !self.brand.default_image.is_empty();
            self.choices.pick = match first {
                _ if self.is_live() => Pick::Live,
                Some(at) => Pick::Leaf(at),
                None if own => Pick::Default,
                None => Pick::None,
            };
        }
        self.pick_image(self.choices.pick, ev);
    }

    /// Takes an image, with its filesystem and its name for the computer.
    pub fn pick_image(&mut self, pick: Pick, ev: &mut Event<'_>) {
        self.choices.pick = pick;
        let leaf = self.leaf().unwrap_or_default();
        let choices = self.filesystems();
        let is_offered = choices.iter().any(|f| f == "xfs");
        self.choices.filesystem = match leaf.filesystem.as_str() {
            "" if is_offered => "xfs".into(),
            "" => choices[0].clone(),
            own => own.into(),
        };
        if !self.choices.hostname_typed {
            self.choices.hostname = first_hostname(&leaf.default_hostname, self.brand);
        }
        self.choices.reuse &= self.reuse_source().is_some();
        self.check_fields(ev);
        self.check_network(ev);
    }

    pub fn leaves(&self) -> &[ImageLeaf] {
        self.choices.catalog.as_ref().map_or(&[], |c| &c.leaves)
    }

    /// The places of the images that match the search, those that need no download first.
    pub fn matching(&self) -> Vec<usize> {
        let search = self.choices.search.to_lowercase();
        let has_every_word = |leaf: &ImageLeaf| {
            let title = format!("{} {}", leaf.breadcrumb, leaf.imgref).to_lowercase();
            search.split_whitespace().all(|word| title.contains(word))
        };
        let leaves = self.leaves();
        let found = (0..leaves.len()).filter(|at| has_every_word(&leaves[*at]));
        let (mut here, away): (Vec<_>, Vec<_>) =
            found.partition(|at| self.is_offline(&leaves[*at].imgref));
        here.extend(away);
        here
    }

    pub fn is_offline(&self, image: &str) -> bool {
        let images = &self.probe.facts.offline_images;
        images.iter().any(|i| i == image)
    }

    /// The catalog's entry for the pick. For the system that runs now, what the medium says about
    /// it stands over the catalog.
    pub fn leaf(&self) -> Option<ImageLeaf> {
        match self.choices.pick {
            Pick::Leaf(at) => self.leaves().get(at).cloned(),
            Pick::Live => {
                let live = &self.probe.facts.live_image;
                let catalog = self.choices.catalog.as_ref()?;
                let leaf = catalog.find(live).map(|at| &catalog.leaves[at]);
                image_catalog::live_leaf(leaf, live, self.choices.operator.as_ref())
            }
            _ => None,
        }
    }

    /// Whether the system that runs now can't be installed: the medium has a catalog that leaves
    /// it out, and doesn't say how to boot it. The daemon reads no catalog.
    pub fn is_live_refused(&self) -> bool {
        let Some(catalog) = &self.choices.catalog else {
            return false;
        };
        !self.daemon()
            && catalog.operator
            && catalog.find(&self.probe.facts.live_image).is_none()
            && !image_catalog::names_whole_layout(self.choices.operator.as_ref())
    }

    pub fn filesystems(&self) -> Vec<String> {
        let leaf = self.leaf().unwrap_or_default();
        match leaf.filesystems.is_empty() {
            true => OWN_FILESYSTEMS.map(String::from).into(),
            false => leaf.filesystems,
        }
    }

    pub fn slides(&self) -> Vec<tour::Slide> {
        match self.choices.pick {
            Pick::Leaf(_) => self.leaf().map(|l| tour::slides_from_carousel(&l.carousel)),
            _ => None,
        }
        .unwrap_or_default()
    }

    pub fn needs_account(&self) -> bool {
        match self.choices.pick {
            Pick::Leaf(at) => self.leaves()[at].needs_user_creation,
            Pick::Live => {
                let catalog = self.choices.catalog.as_ref();
                catalog.is_none_or(|c| c.needs_user_creation(&self.probe.facts.live_image))
            }
            _ => true,
        }
    }

    pub fn has_image(&self) -> bool {
        match self.choices.pick {
            Pick::None => false,
            Pick::Live => !self.is_live_refused(),
            _ => true,
        }
    }

    /// The recipe as the choices make it, from a download.
    fn download_recipe(&self) -> Recipe {
        let choices = &self.choices;
        let mut recipe = Recipe::default();
        if !self.brand.id.is_empty() {
            recipe.distro_id.clone_from(&self.brand.id);
        }
        if let Some(leaf) = self.leaf() {
            let machine = Machine {
                has_nvidia: self.probe.has_nvidia,
                is_live: self.is_live(),
                offline_images: self.probe.facts.offline_images.clone(),
            };
            recipe.apply_leaf(&leaf, &machine);
        }
        match choices.pick {
            // Without an image fisherman installs the system that runs.
            Pick::Live => recipe.image.clear(),
            Pick::Default => recipe.apply_unlisted_image(&self.brand.default_image),
            _ => {}
        }
        recipe.filesystem.clone_from(&choices.filesystem);
        recipe.btrfs_subvolumes = choices.filesystem == "btrfs" && choices.subvolumes;
        if let Some(disk) = &choices.disk {
            recipe.disk.clone_from(&disk.info.path);
        }
        recipe.encryption.passphrase.clone_from(&choices.passphrase);
        recipe.choose_encryption(&choices.encryption);
        recipe.hostname.clone_from(&choices.hostname);
        session::write(&self.region.install, &mut recipe);
        if self.needs_account() {
            let groups = model::groups_for(choices.operator.as_ref());
            let (name, full) = (&choices.username, &choices.full_name);
            recipe.user = model::user_block(name, full, &choices.password, &groups);
        }
        recipe
    }

    /// What fisherman gets.
    pub fn recipe(&self) -> Value {
        let recipe = self.download_recipe().for_fisherman();
        match self.reuse_source().filter(|_| self.choices.reuse) {
            Some(source) => source_check::apply_reuse(&recipe, &source),
            None => recipe,
        }
    }

    /// The recipe in the form that the daemon's calls are made from.
    pub fn daemon_recipe(&self) -> Recipe {
        self.download_recipe()
    }

    pub fn install_mode(&self) -> InstallMode {
        match self.choices.erase {
            true => InstallMode::Erase,
            false => InstallMode::FreeSpace,
        }
    }

    /// The image that is downloaded or copied. Empty for the system that runs now.
    pub fn image(&self) -> String {
        self.download_recipe().image
    }

    /// The image that updates come from.
    pub fn update_image(&self) -> String {
        self.download_recipe().target_imgref
    }

    /// This computer's own system, when it is the image picked and fisherman can copy it.
    pub fn reuse_source(&self) -> Option<Value> {
        let recipe = self.download_recipe();
        let image = [recipe.target_imgref, recipe.image];
        let image = image.into_iter().find(|i| !i.is_empty())?;
        let probe = Some(self.probe.facts.raw.as_str());
        source_check::reuse_source(probe, &source_check::plain_ref(&image))
    }

    pub fn needs_download(&self) -> bool {
        let image = self.image();
        self.has_image() && !image.is_empty() && !self.is_offline(&image) && !self.choices.reuse
    }

    pub fn lacks_network(&self) -> bool {
        self.needs_download() && self.network.online != Some(true)
    }

    /// An image this computer can copy goes on without a network: that is a choice of the last
    /// page.
    pub fn source_ready(&self) -> bool {
        self.has_image()
            && self.choices.catalog.is_some()
            && (!self.lacks_network() || self.reuse_source().is_some())
    }

    /// The parts of the recipe that fisherman can judge now. The password is not one: it has no
    /// rule for it.
    pub fn partial_recipe(&self) -> Value {
        let recipe = self.download_recipe();
        let mut partial = rules::partial_recipe(&recipe);
        let whole = recipe.for_fisherman();
        for key in [
            "image",
            "targetImgref",
            "bootloader",
            "composeFsBackend",
            "imageType",
        ] {
            if let Some(value) = whole.get(key) {
                partial[key] = value.clone();
            }
        }
        if self.needs_account() {
            partial["user"] = json!({ "username": self.choices.username });
        } else if let Some(fields) = partial.as_object_mut() {
            fields.remove("user");
        }
        if let Some(source) = self.reuse_source().filter(|_| self.choices.reuse) {
            let reuse = source_check::reuse_fragment(&source_check::apply_reuse(&partial, &source));
            for (key, value) in reuse.as_object().into_iter().flatten() {
                partial[key] = value.clone();
            }
        }
        partial
    }

    /// Asks fisherman about the choices so far, after a pause in the typing. When it can't answer
    /// nothing is held.
    pub fn check_fields(&mut self, ev: &mut Event<'_>) {
        self.choices.asked += 1;
        let asked = self.choices.asked;
        let host = self.host.clone();
        let partial = self.partial_recipe();
        let job = move || host.validate(&partial).unwrap_or_default();
        self.background(ev, Duration::from_millis(300), job, move |app, found, _| {
            if app.choices.asked == asked {
                let found = found.into_iter().rev();
                app.choices.problems = found.map(|p| (p.field.clone(), p)).collect();
            }
        });
    }

    /// What is wrong with the first of `fields` that has something wrong.
    pub fn problem(&self, fields: &[&str]) -> String {
        let found = fields.iter().find_map(|f| self.choices.problems.get(*f));
        found.map(Problem::render).unwrap_or_default()
    }

    pub fn encryption_problem(&self) -> String {
        match self.choices.passphrases_differ {
            true => tr("Passphrases do not match."),
            false => self.problem(&["encryption.passphrase", "encryption.type"]),
        }
    }

    pub fn leave_encryption(&mut self, ev: &mut Event<'_>) {
        let choices = &mut self.choices;
        let same = choices.passphrase == choices.passphrase_again;
        choices.passphrases_differ = choices.needs_passphrase() && !same;
        let present = rules::passphrase_present(&choices.encryption, &choices.passphrase);
        let problems = [self.encryption_problem(), self.problem(&["filesystem"])];
        if present && problems.iter().all(String::is_empty) {
            self.next(ev);
        }
    }

    pub fn account_ready(&self) -> bool {
        let c = &self.choices;
        rules::account_complete(&c.username, &c.password, &c.password_again)
            && self.problem(&["user.username"]).is_empty()
    }

    pub fn leave_account(&mut self, ev: &mut Event<'_>) {
        let whole = self.download_recipe();
        let recipe = Recipe {
            hostname: whole.hostname,
            user: whole.user,
            ..Default::default()
        };
        self.configure(&recipe, None, ev);
    }

    /// Lets the erase go on once the user has had the time to read what it does.
    pub fn count_down(&mut self, ev: &mut Event<'_>) {
        self.choices.counts += 1;
        self.count(self.choices.counts, ev);
    }

    fn count(&mut self, run: u64, ev: &mut Event<'_>) {
        if self.choices.countdown == 0 {
            return;
        }
        self.background(
            ev,
            Duration::from_secs(1),
            || (),
            move |app, (), ev| {
                if app.choices.counts == run {
                    app.choices.countdown = app.choices.countdown.saturating_sub(1);
                    app.count(run, ev);
                }
            },
        );
    }
}
