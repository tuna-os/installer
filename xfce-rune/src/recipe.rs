//! What the wizard asks fisherman for.

use bootc_shared::image_catalog::{self, ImageLeaf};
use bootc_shared::model::{self, Machine, Recipe};
use bootc_shared::{plan, source_check, validate};
use serde_json::{Value, json};

use crate::app::Installer;
use crate::i18n::{tr, tr_with};
use crate::pages::image::Image;

/// What an image that names no filesystem gets, and what can be picked then.
pub const FILESYSTEM: &str = "btrfs";
pub const FILESYSTEMS: [&str; 4] = ["xfs", "ext4", "btrfs", "zfs"];

impl Installer {
    /// The catalog's entry that is picked.
    pub fn leaf(&self) -> Option<&ImageLeaf> {
        match self.image? {
            Image::Listed(at) => self.system.catalog.leaves.get(at),
            Image::Live => None,
        }
    }

    /// What says how the target is laid out: the picked entry, or for the live image what the
    /// medium's builder found.
    pub fn layout(&self) -> Option<ImageLeaf> {
        if self.image? != Image::Live {
            return self.leaf().cloned();
        }
        let live = &self.system.facts.live_image;
        image_catalog::live_leaf(
            self.system.live_entry(),
            live,
            self.system.operator.as_ref(),
        )
    }

    /// The image to install and the one updates come from. Both are empty for the live image.
    pub fn source_and_target(&self) -> (String, String) {
        let facts = &self.system.facts;
        self.leaf().map_or_else(Default::default, |leaf| {
            let nvidia = self.system.has_nvidia;
            image_catalog::source_and_target(leaf, nvidia, facts.is_live, &facts.offline_images)
        })
    }

    pub fn needs_account(&self) -> bool {
        match self.image {
            Some(Image::Live) => {
                let live = &self.system.facts.live_image;
                self.system.catalog.needs_user_creation(live)
            }
            _ => self.leaf().is_none_or(|leaf| leaf.needs_user_creation),
        }
    }

    pub fn needs_network(&self) -> bool {
        let image = self.source_and_target().0;
        let here = !image.is_empty() && self.system.is_offline(&image);
        !(here || self.image == Some(Image::Live) || self.confirm.reuses())
    }

    pub fn filesystem(&self) -> String {
        let picked = self.encryption.filesystem.clone();
        picked.unwrap_or_else(|| default_filesystem(self.layout().as_ref()))
    }

    /// The choices as the shared recipe has them.
    pub fn choices(&self) -> Recipe {
        let system = &self.system;
        let mut recipe = Recipe {
            disk: self.disk().map(|d| d.path.clone()).unwrap_or_default(),
            distro_id: system.brand.id.clone(),
            ..Recipe::default()
        };
        if let Some(layout) = self.layout() {
            let machine = Machine {
                has_nvidia: system.has_nvidia,
                is_live: system.facts.is_live,
                offline_images: system.facts.offline_images.clone(),
            };
            recipe.apply_leaf(&layout, &machine);
        }
        // An empty image is what makes fisherman install the running one.
        (recipe.image, recipe.target_imgref) = self.source_and_target();
        recipe.filesystem = self.filesystem();
        recipe.btrfs_subvolumes = recipe.filesystem == "btrfs" && self.encryption.subvolumes;
        recipe.encryption.passphrase = self.encryption.passphrase.clone();
        recipe.choose_encryption(&self.encryption.kind);
        recipe.hostname = self.account.hostname.clone();
        if self.needs_account() {
            let account = &self.account;
            recipe.user = model::user_block(
                &account.username,
                &account.fullname,
                &account.password,
                &model::groups_for(system.operator.as_ref()),
            );
        }
        let [locale, keyboard, timezone] = &self.regions.picked;
        recipe.locale = locale.clone();
        if !keyboard.is_empty() {
            recipe.choose_keyboard(keyboard);
        }
        recipe.timezone = timezone.clone();
        recipe
    }

    /// The recipe without the choice of the confirm page, or why there can't be one.
    pub fn wizard_recipe(&self) -> Result<Value, String> {
        if self.image == Some(Image::Live) {
            self.check_live_image()?;
        }
        Ok(self.choices().for_fisherman())
    }

    /// An image that neither the catalog nor the medium describes would be installed wrong.
    fn check_live_image(&self) -> Result<(), String> {
        let live = &self.system.facts.live_image;
        let whole = image_catalog::names_whole_layout(self.system.operator.as_ref());
        if whole || self.system.live_entry().is_some() {
            return Ok(());
        }
        Err(if live.is_empty() {
            tr("The live media names no image, so no entry in the image catalog matches.")
        } else {
            tr_with(
                "The image reference '{imgref}' matches no entry in the image catalog.",
                &[("imgref", live)],
            )
        })
    }

    /// The recipe with the source picked on the confirm page.
    pub fn recipe(&self) -> Result<Value, String> {
        let recipe = self.wizard_recipe()?;
        Ok(match &self.confirm.reuse {
            Some(source) if self.confirm.reuses() => source_check::apply_reuse(&recipe, source),
            _ => recipe,
        })
    }

    /// The recipe to install: bound to the disk the confirm page showed.
    pub fn install_recipe(&self) -> Result<Value, String> {
        Ok(plan::bind(&self.recipe()?, self.confirm.plan.as_ref()))
    }

    /// The filesystem and the encryption alone, to check them while they are picked.
    pub fn encryption_recipe(&self) -> Value {
        let picked = &self.encryption;
        let mut encryption = json!({ "type": picked.kind });
        if validate::needs_passphrase(&picked.kind) {
            encryption["passphrase"] = json!(picked.passphrase);
        }
        let filesystem = self.filesystem();
        let mut partial = json!({ "filesystem": filesystem, "encryption": encryption });
        let experimental = model::experimental_for(&filesystem);
        if !experimental.is_empty() {
            partial["experimental"] = json!(experimental);
        }
        if self.layout().is_some_and(|layout| layout.composefs) {
            partial["composeFsBackend"] = json!(true);
        }
        partial
    }

    pub fn account_recipe(&self) -> Value {
        let mut partial = json!({ "hostname": self.account.hostname });
        if self.needs_account() {
            partial["user"] = json!({ "username": self.account.username });
        }
        partial
    }
}

pub fn filesystems(layout: Option<&ImageLeaf>) -> Vec<String> {
    let own = layout.map(|leaf| leaf.filesystems.clone());
    let own = own.filter(|list| !list.is_empty());
    own.unwrap_or_else(|| FILESYSTEMS.map(Into::into).into())
}

pub fn default_filesystem(layout: Option<&ImageLeaf>) -> String {
    let named = layout.map(|leaf| leaf.filesystem.clone());
    let named = named.filter(|name| !name.is_empty());
    named.unwrap_or_else(|| FILESYSTEM.into())
}
