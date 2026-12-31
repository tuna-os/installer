//! The recipe fisherman gets, from what the user picked, the medium's recipe and the catalog.
//! The rules are those of the GTK frontend's `utils/processor.py`.

use crate::autoinstall::bare;
use bootc_shared::image_catalog::{self, ImageLeaf};
use bootc_shared::model;
use serde_json::{Map, Value, json};

use crate::keyboard::Layout;
use crate::system::System;
use bootc_shared::i18n::{tr, tr_with};

/// The filesystem of an image that says nothing about one.
pub const FILESYSTEM: &str = "btrfs";
const KNOWN_FILESYSTEMS: [&str; 4] = ["xfs", "ext4", "btrfs", "zfs"];

/// What the user picked, page by page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Choices {
    pub locale: Option<String>,
    pub keyboard: Option<Layout>,
    /// The layout a passphrase was typed with, when no layout is picked.
    pub typed_with: Option<Layout>,
    pub timezone: Option<String>,
    pub image: Image,
    pub disk: String,
    pub filesystem: Option<String>,
    pub hostname: String,
    pub var_disk: Option<VarDisk>,
    /// `none`, or a type of `shared/recipe/encryption-choices.json`.
    pub encryption: String,
    pub passphrase: String,
    pub account: Option<Account>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Image {
    /// The one the medium names.
    #[default]
    Medium,
    Listed(Box<ImageLeaf>),
    Custom(String),
}

impl Image {
    /// What the picked image is called; none for the medium's own and for one typed by hand.
    pub fn name(&self) -> Option<String> {
        match self {
            Self::Listed(leaf) if leaf.product.is_empty() => Some(name_of(&leaf.imgref)),
            Self::Listed(leaf) => Some(leaf.product.clone()),
            _ => None,
        }
    }
}

/// `ghcr.io/example/blue-dx:1` is `Blue DX`.
fn name_of(imgref: &str) -> String {
    let Some((_, name)) = imgref.rsplit_once('/') else {
        return imgref.into();
    };
    let name = name.split(':').next().unwrap_or(name);
    let words = name.split(['-', '_']).enumerate().map(|(i, word)| match i {
        0 => {
            let first: String = word.chars().take(1).collect();
            first.to_uppercase() + &word[first.len()..].to_lowercase()
        }
        _ => word.to_uppercase(),
    });
    words.collect::<Vec<_>>().join(" ")
}

#[derive(Clone, Debug, PartialEq)]
pub struct VarDisk {
    pub path: String,
    pub keep: bool,
}

#[derive(Clone, Default, PartialEq)]
pub struct Account {
    pub username: String,
    pub fullname: String,
    pub password: String,
}

impl std::fmt::Debug for Account {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Account({})", self.username)
    }
}

/// Why there is no recipe.
#[derive(Clone, Debug, PartialEq)]
pub enum Refusal {
    /// The catalog doesn't have this image, so that nothing says how to install it.
    NotInCatalog(String),
    NoImage,
    /// A value of the medium's recipe can't be used.
    Medium(String),
}

impl Refusal {
    pub fn message(&self) -> String {
        match self {
            Self::NotInCatalog(imgref) => tr_with(
                "The image reference '{imgref}' matches no entry in the image catalog.",
                &[("imgref", imgref)],
            ),
            Self::NoImage => tr("No image was selected and the live recipe names no image."),
            Self::Medium(_) => {
                tr("The installation storage configuration is invalid. Check the system recipe.")
            }
        }
    }
}

/// The image that is written and the one updates follow. They differ only for one with an
/// NVIDIA variant.
#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    pub selected: String,
    pub install: String,
    pub track: String,
}

fn named<'a>(recipe: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    let value = recipe.get(key).and_then(Value::as_str);
    value.filter(|v| !v.trim().is_empty())
}

impl System {
    /// The images the medium's recipe lists.
    fn own_images(&self) -> impl Iterator<Item = &Map<String, Value>> {
        let images = self.recipe.get("images").and_then(Value::as_array);
        images.into_iter().flatten().filter_map(Value::as_object)
    }

    /// The image of the medium.
    pub fn image(&self) -> &str {
        if let Some(imgref) = named(&self.recipe, "imgref") {
            return imgref;
        }
        let marked = |i: &&Map<String, Value>| i.get("default") == Some(&true.into());
        let image = self
            .own_images()
            .find(marked)
            .or_else(|| self.own_images().next());
        image.and_then(|i| named(i, "imgref")).unwrap_or("")
    }

    /// What the medium's recipe or the catalog says about an image.
    fn leaf(&self, imgref: &str) -> Option<ImageLeaf> {
        let exact = |leaf: &&ImageLeaf| leaf.imgref == imgref;
        let own = self.recipe_leaves.iter().find(exact);
        let found = own
            .or_else(|| self.catalog.leaves.iter().find(exact))
            .cloned();
        found.or_else(|| {
            // A lone entry that names no image is about the one image there is.
            let names = ["imgref", "tag", "registry", "children"];
            let mut only = self.own_images().next()?.clone();
            if self.own_images().count() != 1 || names.iter().any(|n| only.contains_key(*n)) {
                return None;
            }
            only.insert("imgref".into(), json!(imgref));
            let text = json!({ "images": [only] }).to_string();
            image_catalog::parse_manifest(&text).ok()?.leaves.pop()
        })
    }

    /// What is said about the image that is chosen.
    pub(crate) fn leaf_of(&self, image: &Image) -> Option<ImageLeaf> {
        match image {
            Image::Listed(leaf) => Some(leaf.as_ref().clone()),
            Image::Custom(imgref) => self.leaf(imgref),
            Image::Medium => self.leaf(self.image()),
        }
    }

    /// What is said about the image that a finished recipe installs.
    pub(crate) fn leaf_in(&self, recipe: &Value) -> Option<ImageLeaf> {
        let named = |key: &str| recipe[key].as_str().map(bare).filter(|v| !v.is_empty());
        // Without an image it installs the system that runs.
        let installed = named("image").unwrap_or(self.image());
        // The image that updates follow says more than a local source or a variant.
        let mut names = named("targetImgref").into_iter().chain([installed]);
        names.find_map(|name| {
            if name == self.image() {
                return self.leaf(name);
            }
            let all = || self.recipe_leaves.iter().chain(&self.catalog.leaves);
            let exact = all().find(|leaf| leaf.imgref == name);
            exact
                .or_else(|| all().find(|leaf| leaf.nvidia_imgref == name))
                .cloned()
        })
    }

    pub fn source(&self, choices: &Choices) -> Source {
        let selected = match &choices.image {
            Image::Listed(leaf) => leaf.imgref.clone(),
            Image::Custom(imgref) => imgref.clone(),
            Image::Medium => self.image().into(),
        };
        let leaf = self.leaf_of(&choices.image);
        let (install, track) = match &leaf {
            Some(leaf) => image_catalog::source_and_target(
                leaf,
                self.machine.has_nvidia,
                self.machine.is_live,
                &self.machine.offline_images,
            ),
            None => (selected.clone(), selected.clone()),
        };
        Source {
            selected,
            install,
            track,
        }
    }

    /// Whether the install is a composefs one.
    pub fn composefs(&self, choices: &Choices) -> Result<bool, Refusal> {
        let said = self.recipe.get("composeFsBackend");
        Ok(match (&choices.image, said) {
            (Image::Listed(leaf), _) => leaf.composefs,
            (Image::Custom(_), _) => false,
            (Image::Medium, Some(Value::Bool(said))) => *said,
            (Image::Medium, None) => {
                let leaf = self.leaf(&self.source(choices).selected);
                leaf.is_some_and(|leaf| leaf.composefs)
            }
            _ => return Err(Refusal::Medium("composeFsBackend is not a boolean".into())),
        })
    }

    /// The root filesystem of the new system.
    pub fn filesystem(&self, choices: &Choices) -> Result<String, Refusal> {
        let source = self.source(choices);
        let listed = match &choices.image {
            Image::Listed(leaf) => Some(leaf.as_ref()),
            _ => None,
        };
        let medium = match &choices.image {
            Image::Medium => self.leaf(&source.selected),
            _ => None,
        };
        let only = |leaf: &ImageLeaf| {
            let one = leaf.filesystems.len() <= 1 && !leaf.filesystem.is_empty();
            one.then(|| leaf.filesystem.clone())
        };
        let picked = choices.filesystem.clone();
        let offered = listed.map_or(&[][..], |leaf| &leaf.filesystems);
        let own_pick = picked
            .clone()
            .filter(|p| offered.len() > 1 && offered.contains(p));
        let required = listed
            .and_then(only)
            .or_else(|| named(&self.recipe, "filesystem").map(str::to_owned))
            .or_else(|| medium.as_ref().and_then(only));
        let leaf = listed.or(medium.as_ref());
        let default = leaf.map(|l| l.filesystem.clone()).filter(|f| !f.is_empty());
        let found = own_pick.or(required).or(default).or(picked);
        let found = found.unwrap_or(FILESYSTEM.into());
        if KNOWN_FILESYSTEMS.contains(&found.as_str()) {
            Ok(found)
        } else {
            Err(Refusal::Medium(format!("unknown filesystem {found}")))
        }
    }

    /// The recipe, with the passphrase and the password: it goes to fisherman's standard input
    /// and nowhere else.
    pub fn build(&self, choices: &Choices) -> Result<Value, Refusal> {
        let source = self.source(choices);
        let (listed, custom) = match &choices.image {
            Image::Listed(leaf) => (Some(leaf.as_ref().clone()), false),
            Image::Custom(_) => (None, true),
            Image::Medium => (None, false),
        };
        // What the page says stands over the medium's recipe, and that over the catalog.
        let leaf = if listed.is_some() || custom {
            None
        } else {
            self.leaf(&source.selected)
        };
        let catalog = !self.catalog.leaves.is_empty() || self.own_images().next().is_some();
        let recipe = Value::Object(self.recipe.clone());
        let whole = !source.selected.is_empty() && image_catalog::names_whole_layout(Some(&recipe));
        if catalog && listed.is_none() && !custom && leaf.is_none() && !whole {
            return Err(match source.selected.as_str() {
                "" => Refusal::NoImage,
                imgref => Refusal::NotInCatalog(imgref.into()),
            });
        }
        let text = |of: fn(&ImageLeaf) -> &String, key: &str| -> String {
            let said = |leaf: &Option<ImageLeaf>| leaf.as_ref().map(of).cloned();
            let said = |leaf| said(leaf).filter(|v| !v.is_empty());
            let medium = || named(&self.recipe, key).map(str::to_owned);
            said(&listed)
                .or_else(medium)
                .or_else(|| said(&leaf))
                .unwrap_or_default()
        };
        let composefs = self.composefs(choices)?;
        let image_type = match custom || listed.is_some() {
            true => listed.as_ref().map_or("", |l| &l.image_type).to_owned(),
            false => text(|l| &l.image_type, "imageType"),
        };
        let bootloader = text(|l| &l.bootloader, "bootloader");
        if !["", "grub2", "systemd"].contains(&bootloader.as_str()) {
            return Err(Refusal::Medium(format!("unknown bootloader {bootloader}")));
        }
        let mut image = source.install.clone();
        if let Some(local) = named(&self.recipe, "local_imgref") {
            if named(&self.recipe, "imgref") != Some(&source.selected) {
                let why = "the local source is not of the selected image";
                return Err(Refusal::Medium(why.into()));
            }
            image = local.into();
        }
        let bootc = ["", "bootc"].contains(&image_type.as_str());
        if !composefs && bootc && self.recipe.get("image") == Some(&json!("")) {
            // fisherman installs the system that runs.
            image.clear();
        }
        let filesystem = self.filesystem(choices)?;
        let hostname = [choices.hostname.trim(), self.text("hostname")];
        let hostname = hostname.into_iter().find(|h| !h.is_empty());
        let encryption = match choices.encryption.as_str() {
            "" => "none",
            kind => kind,
        };
        let passphrase = match bootc_shared::validate::needs_passphrase(encryption) {
            true => choices.passphrase.as_str(),
            false => "",
        };
        let flag = |key| self.recipe.get(key) == Some(&Value::Bool(true));
        let mut out = json!({
            "disk": choices.disk,
            "filesystem": filesystem,
            "btrfsSubvolumes": filesystem == "btrfs",
            "encryption": { "type": encryption, "passphrase": passphrase },
            "image": image,
            "targetImgref": source.track,
            "selinuxDisabled": flag("selinuxDisabled"),
            "composeFsBackend": composefs,
            "bootloader": bootloader,
            "hostname": hostname.map_or_else(|| self.suggest_hostname(""), str::to_owned),
            "distroID": self.brand.id,
        });
        let account = choices.account.as_ref().filter(|a| !a.username.is_empty());
        if let Some(account) = account {
            let groups = model::groups_for(Some(&recipe));
            let user = model::user_block(
                &account.username,
                &account.fullname,
                &account.password,
                &groups,
            );
            out["user"] = json!(user);
        }
        if flag("unifiedStorage") {
            out["unifiedStorage"] = json!(true);
        }
        let list = |value: &Value| {
            let items = value.as_array()?;
            items.iter().all(Value::is_string).then(|| value.clone())
        };
        let flatpaks =
            |leaf: &Option<ImageLeaf>| leaf.as_ref()?.flatpaks.as_ref().map(|f| json!(f));
        let medium = || self.recipe.get("flatpaks").and_then(list);
        if let Some(found) = flatpaks(&listed)
            .or_else(medium)
            .or_else(|| flatpaks(&leaf))
        {
            out["flatpaks"] = found;
        }
        let extras = |leaf: &Option<ImageLeaf>| leaf.as_ref()?.extras.as_ref().map(|e| json!(e));
        let medium = || self.recipe.get("extras").filter(|e| e.is_object()).cloned();
        if let Some(found) = extras(&listed).or_else(medium).or_else(|| extras(&leaf)) {
            out["extras"] = found;
        }
        if filesystem == "zfs" {
            out["experimental"] = json!(["zfs"]);
        }
        if let Some(locale) = &choices.locale {
            out["locale"] = json!(locale);
        }
        if let Some(layout) = choices.keyboard.as_ref().or(choices.typed_with.as_ref()) {
            out["keyboard"] = layout.to_json();
        }
        if let Some(timezone) = &choices.timezone {
            out["timezone"] = json!(timezone);
        }
        if !bootc {
            out["imageType"] = json!(image_type);
        }
        let var_path = text(|l| &l.flatpak_var_path, "flatpakVarPath");
        if !var_path.is_empty() {
            out["flatpakVarPath"] = json!(var_path);
        }
        let stores = self.recipe.get("additionalImageStores");
        if let Some(stores) = stores.filter(|s| s.as_array().is_some_and(|s| !s.is_empty())) {
            out["additionalImageStores"] = stores.clone();
        }
        if let Some(var) = &choices.var_disk {
            out["varDisk"] = json!({ "disk": var.path, "keepExisting": var.keep });
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use bootc_shared::branding;
    use bootc_shared::image_catalog::Catalog;
    use bootc_shared::probe::Facts;

    use super::*;

    const FIXTURE: &str = include_str!("../../recipe/fixtures/compliance.json");

    fn text(value: &Value, key: &str) -> String {
        value[key].as_str().unwrap_or("").into()
    }

    /// Takes out what `normalise` of the fixture says means the same as nothing.
    fn normalised(rules: &Value, mut recipe: Value) -> Value {
        fn parent<'a>(recipe: &'a mut Value, path: &[Value]) -> Option<&'a mut Map<String, Value>> {
            let (_, above) = path.split_last()?;
            let start = Some(recipe);
            let found = above
                .iter()
                .fold(start, |at, key| at?.get_mut(key.as_str()?));
            found?.as_object_mut()
        }
        let path = |rule: &Value| rule["key"].as_array().unwrap().clone();
        let last = |path: &[Value]| path.last().unwrap().as_str().unwrap().to_owned();
        for rule in rules["absent_equals"].as_array().unwrap() {
            let (path, name) = (path(rule), last(&path(rule)));
            if let Some(object) = parent(&mut recipe, &path)
                && object.get(&name) == Some(&rule["value"])
            {
                object.remove(&name);
            }
        }
        for rule in rules["absent_without"].as_array().unwrap() {
            let (path, name) = (path(rule), last(&path(rule)));
            let needs = rule["needs"].as_str().unwrap();
            if let Some(object) = parent(&mut recipe, &path)
                && object
                    .get(&name)
                    .is_some_and(|o| o.is_object() && o.get(needs).is_none())
            {
                object.remove(&name);
            }
        }
        recipe
    }

    #[test]
    fn the_recipe_is_the_one_every_frontend_writes() {
        let fixture: Value = serde_json::from_str(FIXTURE).unwrap();
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../");
        let catalog = std::fs::read_to_string(format!("{root}{}", text(&fixture, "catalog")));
        let catalog = image_catalog::parse_manifest(&catalog.unwrap()).unwrap();
        for case in fixture["cases"].as_array().unwrap() {
            let choices = &case["choices"];
            let brand = branding::from_sources(fixture["branding"].as_object(), None, "");
            let machine = &choices["machine"];
            let offline = machine["offline_images"].as_array().unwrap();
            let facts = Facts {
                is_live: machine["is_live"] == true,
                offline_images: offline.iter().map(|i| i.as_str().unwrap().into()).collect(),
                ..Facts::default()
            };
            let mut system = System::new(Map::new(), brand, facts, catalog.clone());
            system.machine.has_nvidia = machine["has_nvidia"] == true;
            let leaf = catalog.leaves[catalog.find(&text(choices, "image")).unwrap()].clone();
            let account = &choices["account"];
            let picked = Choices {
                locale: Some(text(choices, "locale")).filter(|l| !l.is_empty()),
                keyboard: choices["keyboard"].get("layout").map(|layout| Layout {
                    layout: layout.as_str().unwrap().into(),
                    variant: text(&choices["keyboard"], "variant"),
                }),
                typed_with: None,
                timezone: Some(text(choices, "timezone")).filter(|z| !z.is_empty()),
                disk: text(choices, "disk"),
                filesystem: Some(text(choices, "filesystem")),
                hostname: text(choices, "hostname"),
                var_disk: None,
                encryption: text(&choices["encryption"], "type"),
                passphrase: text(&choices["encryption"], "passphrase"),
                account: (leaf.needs_user_creation && account.is_object()).then(|| Account {
                    username: text(account, "username"),
                    fullname: text(account, "fullname"),
                    password: text(account, "password"),
                }),
                image: Image::Listed(Box::new(leaf)),
            };
            let got = normalised(&fixture["normalise"], system.build(&picked).unwrap());
            let want = normalised(&fixture["normalise"], case["recipe"].clone());
            // An object compares without regard to the order of its keys.
            assert_eq!(got, want, "{}", case["name"]);
        }
    }

    fn medium(recipe: Value, catalog: &str) -> System {
        let brand = branding::from_sources(None, Some("ID=hatos\n"), "");
        let catalog = match catalog {
            "" => Catalog::default(),
            catalog => image_catalog::parse_manifest(catalog).unwrap(),
        };
        let recipe = recipe.as_object().unwrap().clone();
        System::new(recipe, brand, Facts::default(), catalog)
    }

    const ONE: &str = r#"{"images": [{"name": "A", "imgref": "example.org/a:1",
        "bootloader": "systemd", "filesystem": "xfs", "composefs": true}]}"#;

    #[test]
    fn an_image_without_a_name_gets_one_from_its_reference() {
        assert_eq!(name_of("ghcr.io/example/blue-dx:1"), "Blue DX");
        assert_eq!(name_of("local"), "local");
    }

    #[test]
    fn an_image_the_catalog_does_not_have_is_refused() {
        let choices = Choices::default();
        let system = medium(json!({"imgref": "example.org/b:1"}), ONE);
        let refused = Refusal::NotInCatalog("example.org/b:1".into());
        assert_eq!(system.build(&choices), Err(refused));
        assert_eq!(
            medium(json!({}), ONE).build(&choices),
            Err(Refusal::NoImage)
        );
        let custom = Choices {
            image: Image::Custom("example.org/b:1".into()),
            ..Choices::default()
        };
        let recipe = medium(json!({}), ONE).build(&custom).unwrap();
        assert_eq!(recipe["image"], "example.org/b:1");
        assert_eq!(recipe["composeFsBackend"], false);
    }

    #[test]
    fn a_medium_that_says_the_whole_layout_needs_no_catalog_entry() {
        let whole = json!({"imgref": "example.org/b:1", "bootloader": "grub2",
            "filesystem": "ext4", "composeFsBackend": false});
        let recipe = medium(whole, ONE).build(&Choices::default()).unwrap();
        assert_eq!(
            (&recipe["bootloader"], &recipe["filesystem"]),
            (&json!("grub2"), &json!("ext4"))
        );
    }

    #[test]
    fn the_medium_stands_over_the_catalog() {
        let own = json!({"imgref": "example.org/a:1", "filesystem": "ext4"});
        let recipe = medium(own, ONE).build(&Choices::default()).unwrap();
        assert_eq!(recipe["filesystem"], "ext4");
        assert_eq!(recipe["bootloader"], "systemd");
        assert_eq!(recipe["composeFsBackend"], true);
        assert_eq!(recipe["btrfsSubvolumes"], false);
    }

    #[test]
    fn a_local_source_is_of_the_image_of_the_medium() {
        let local = json!({"imgref": "example.org/a:1", "local_imgref": "containers-storage:a"});
        let recipe = medium(local, ONE).build(&Choices::default()).unwrap();
        assert_eq!(recipe["image"], "containers-storage:a");
        assert_eq!(recipe["targetImgref"], "example.org/a:1");
        let other = Choices {
            image: Image::Custom("example.org/b:1".into()),
            ..Choices::default()
        };
        let local = json!({"imgref": "example.org/a:1", "local_imgref": "containers-storage:a"});
        assert!(matches!(
            medium(local, ONE).build(&other),
            Err(Refusal::Medium(_))
        ));
    }

    #[test]
    fn a_passphrase_goes_only_where_it_is_used() {
        let choices = Choices {
            encryption: "tpm2-luks".into(),
            passphrase: "left over".into(),
            var_disk: Some(VarDisk {
                path: "/dev/sdb".into(),
                keep: true,
            }),
            ..Choices::default()
        };
        let recipe = medium(json!({"imgref": "example.org/a:1"}), "")
            .build(&choices)
            .unwrap();
        assert_eq!(recipe["encryption"]["passphrase"], "");
        assert_eq!(
            recipe["varDisk"],
            json!({"disk": "/dev/sdb", "keepExisting": true})
        );
        assert_eq!(recipe["filesystem"], FILESYSTEM);
    }
}
