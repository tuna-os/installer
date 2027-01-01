//! What each page shows.

use bootc_shared::branding::{LogoSource, logo_source};
use bootc_shared::fishermand::disk_changed_at;
use bootc_shared::hardware::{self, GateKind};
use bootc_shared::offline;
use bootc_shared::plan::format_size;
use bootc_shared::rules::{InstallMode, Outcome};
use bootc_shared::source_check;
use bootc_shared::validate::{self, Problem};
use serde_json::Value;

use crate::access::{SCALES, ScreenReader};
use crate::disks::{self, Disk};
use crate::gate;
use crate::icon::Icon;
use crate::recipe::Image;
use crate::region::Region;
use crate::screen::{
    Block, Button, Choice, Choices, Code, Fact, Field, Kind, Phase, Picture, Progress, Screen,
    Slide, Step, Switch, Tone,
};
use crate::wizard::{Dialog, MIN_PASSWORD, Network, OTHER, Page, Wizard};
use crate::words::{self, Head, copy, copy_with, say, say_with};

fn notice(tone: Tone, words: &str) -> Block {
    Block::Notice(tone, say(words))
}

fn fact(icon: Icon, name: &str, value: impl Into<String>) -> Fact {
    Fact {
        icon,
        name: say(name),
        value: value.into(),
    }
}

fn suggested(id: &'static str, words: &str) -> Button {
    Button::new(id, say(words)).kind(Kind::Suggested)
}

/// A message of the backend as a sentence.
fn sentence(message: &str) -> String {
    let message = message.trim();
    let mut letters = message.chars();
    let Some(first) = letters.next() else {
        return String::new();
    };
    let end = if message.ends_with(['.', '!', '?', '…']) {
        ""
    } else {
        "."
    };
    format!("{}{}{end}", first.to_uppercase(), letters.as_str())
}

/// How strong a password or passphrase is. It is only advice: [`MIN_PASSWORD`] is the rule.
pub(crate) fn strength(secret: &str) -> Option<&'static str> {
    // A shorter one is refused, and the field says so.
    if secret.chars().count() < MIN_PASSWORD {
        return None;
    }
    let kinds: [fn(char) -> bool; 4] = [
        char::is_uppercase,
        char::is_lowercase,
        |c| c.is_numeric(),
        |c| !c.is_alphanumeric(),
    ];
    let kinds = kinds.iter().filter(|kind| secret.chars().any(kind)).count();
    Some(if kinds < 2 {
        words::STRENGTH_WEAK
    } else if secret.chars().count() < 12 || kinds < 3 {
        words::STRENGTH_FAIR
    } else {
        words::STRENGTH_STRONG
    })
}

impl Wizard {
    /// The product's artwork for a page, when it is there.
    fn artwork(&self, key: &str, otherwise: Icon) -> Option<Picture> {
        let image = self.system.brand.assets.get(key)?;
        let image = match logo_source(image, offline::in_flatpak()) {
            LogoSource::File(path) => Some(path).filter(|path| is_readable(path)),
            LogoSource::Theme(name) => Some(name),
            LogoSource::None => None,
        };
        image.map(|image| Picture::Logo(image, otherwise))
    }

    /// What the window shows.
    pub fn screen(&self) -> Screen {
        if let Some(gate) = self.gate {
            return self.gate_screen(gate);
        }
        let mut screen = match self.page {
            Page::Welcome => self.welcome(),
            Page::Language => {
                let icon = Icon::Language;
                self.region(
                    Region::Language,
                    icon,
                    &words::LANGUAGE,
                    words::SEARCH_LANGUAGES,
                )
            }
            Page::Keyboard => self.keyboard(),
            Page::Timezone => self.timezone(),
            Page::Prerelease => self.prerelease(),
            Page::Terms => self.terms(),
            Page::Image => self.image_page(),
            Page::Network => self.network_page(),
            Page::Disk => self.disk_page(),
            Page::Existing => self.existing(),
            Page::Encryption => self.encryption_page(),
            Page::Account => self.account(),
            Page::Progress => self.progress(),
            Page::Passphrase => self.passphrase_page(),
            Page::Recovery => self.recovery(),
            Page::Done => self.done(),
        };
        // From the install on there is no way back: it would start again.
        if self.page < Page::Progress {
            let way = self.way();
            let mut asks = way.iter().filter(|page| **page < Page::Progress);
            let of = asks.clone().count();
            let at = asks.position(|page| *page == self.page).unwrap_or(0);
            screen.step = Some(Step { at, of });
            if self.page > Page::Welcome {
                screen
                    .buttons
                    .insert(0, Button::new("back", say(words::BACK)));
            }
            {
                let brand = &self.system.brand;
                let next = match self.page {
                    Page::Welcome => copy(brand, "welcome_button", words::GET_STARTED),
                    _ if self.begins_next() => copy(brand, "confirm_button", words::INSTALL),
                    _ => say(words::NEXT),
                };
                let next = Button::new("next", next).kind(Kind::Suggested);
                screen.buttons.push(next.enabled(self.can_continue()));
            }
        }
        screen
    }

    /// The parts of this install, and which one the page is in. A computer that can't be
    /// installed on has none.
    pub fn phases(&self) -> Vec<Phase> {
        fn part(page: Page) -> usize {
            match page {
                Page::Welcome => 0,
                Page::Disk | Page::Existing | Page::Encryption => 2,
                Page::Account => 3,
                Page::Progress | Page::Passphrase | Page::Recovery | Page::Done => 4,
                _ => 1,
            }
        }
        if self.gate.is_some() {
            return Vec::new();
        }
        let mut parts: Vec<_> = self.way().into_iter().map(part).collect();
        parts.dedup();
        let phases = parts.into_iter().map(|at| Phase {
            name: say(words::PHASES[at]),
            at: at.cmp(&part(self.page)),
        });
        phases.collect()
    }

    fn head(&self, icon: Icon, head: &Head, blocks: Vec<Block>) -> Screen {
        let name = [("name", self.system.brand.name.as_str())];
        Screen {
            id: self.page.id(),
            picture: Picture::Icon(icon),
            title: say_with(head.title, &name),
            line: say_with(head.line, &name),
            blocks,
            buttons: Vec::new(),
            step: None,
        }
    }

    fn gate_screen(&self, gate: GateKind) -> Screen {
        let (icon, head, key) = match gate {
            GateKind::Ram => (Icon::Memory, &words::LOW_MEMORY, "requirements_ram"),
            GateKind::Cpu => (Icon::Firmware, &words::LOW_CPU, "requirements_cpu"),
            GateKind::Unsupported => (Icon::Firmware, &words::NO_UEFI, "requirements_uefi"),
        };
        let mut screen = self.head(icon, head, Vec::new());
        screen.id = gate::id(gate);
        screen.title = copy(&self.system.brand, "requirements_title", &screen.title);
        screen.line = copy(&self.system.brand, key, head.line);
        screen.buttons = vec![Button::new("close", say(words::CLOSE))];
        screen.buttons.push(match hardware::gate_overridable(gate) {
            true => Button::new("continue-anyway", say(words::CONTINUE_ANYWAY)),
            false => Button::new("power-off", say(words::POWER_OFF)).icon(Icon::Power),
        });
        screen
    }

    fn welcome(&self) -> Screen {
        let system = &self.system;
        let mut screen = self.head(Icon::Welcome, &words::WELCOME, Vec::new());
        let logo = || Picture::Logo(system.brand.logo.clone(), Icon::Welcome);
        let artwork = self.artwork("welcome_image", Icon::Welcome);
        screen.picture = artwork.unwrap_or_else(logo);
        let title = copy(&system.brand, "welcome_title", words::WELCOME.title);
        let line = copy(&system.brand, "welcome_subtitle", words::WELCOME.line);
        screen.title = system.welcome_title.clone().unwrap_or(title);
        screen.line = system.welcome_subtitle.clone().unwrap_or(line);
        if system.facts.is_live {
            let words = say_with(words::TRY, &[("product", &system.brand.name)]);
            screen.buttons.push(Button::new("close", words));
        }
        let mut more = Vec::new();
        // The first one on the page, for who needs it to read the rest.
        if self.offers_access() {
            let access = Button::new("accessibility", say(words::ACCESSIBILITY.title));
            more.push(access.icon(Icon::Accessibility));
        }
        if !system.credits.is_empty() {
            more.push(Button::new("credits", say(words::CREDITS.title)));
        }
        if !more.is_empty() {
            screen.blocks.push(Block::Buttons(more));
        }
        screen
    }

    fn access(&self) -> Vec<Block> {
        let mut blocks = Vec::new();
        if !self.access.problem.is_empty() {
            blocks.push(notice(Tone::Error, self.access.problem));
        }
        if self.desktop.screen_reader != ScreenReader::Unknown {
            blocks.push(Block::Switch(Switch {
                id: "screen-reader",
                title: say(words::READER),
                detail: say(words::READER_DETAIL),
                on: self.access.reader,
                check: false,
            }));
        }
        if self.desktop.scales {
            let row = |percent: &u32| {
                Choice::new(
                    percent.to_string(),
                    Some(Icon::Computer),
                    format!("{percent}%"),
                )
            };
            // Two groups, so the second one says what it is.
            blocks.push(notice(Tone::Info, words::SCALE_DETAIL));
            blocks.push(Block::Choices(Choices {
                id: "scale",
                name: say(words::SCALE),
                rows: SCALES.iter().map(row).collect(),
                current: self.access.scale.map(|percent| percent.to_string()),
            }));
        }
        blocks
    }

    fn region(&self, region: Region, icon: Icon, head: &Head, search: &str) -> Screen {
        let (id, search_id) = match region {
            Region::Language => ("language", "search-language"),
            Region::Keyboard => ("keyboard", "search-keyboard"),
            Region::Timezone => ("timezone", "search-timezone"),
        };
        let query = self.field(search_id).trim().to_lowercase();
        let fits = |(value, name): &&(String, String)| {
            let fits = |text: &str| text.to_lowercase().contains(&query);
            fits(name) || fits(value) || fits(&value.replace('_', " "))
        };
        let rows = self.system.regions.list(region).iter().filter(fits);
        let list = self.list(
            Field {
                id: search_id,
                name: say(search),
                value: self.field(search_id).into(),
                ..Field::default()
            },
            Choices {
                id,
                name: say(head.title),
                rows: rows
                    .map(|(value, name)| Choice::new(value, None, name))
                    .collect(),
                current: Some(self.picked[region as usize].clone()),
            },
        );
        let mut blocks = Vec::new();
        let problem = self.problem(id);
        if !problem.is_empty() {
            blocks.push(Block::Notice(Tone::Error, problem));
        }
        blocks.push(list);
        self.head(icon, head, blocks)
    }

    fn list(&self, search: Field, choices: Choices) -> Block {
        match choices.rows.is_empty() && !search.value.is_empty() {
            // The search stays, so that it can be changed.
            true => Block::List {
                search: Field {
                    problem: say(words::NO_MATCH),
                    ..search
                },
                choices,
            },
            false => Block::List { search, choices },
        }
    }

    fn keyboard(&self) -> Screen {
        let (icon, search) = (Icon::Keyboard, words::SEARCH_KEYBOARDS);
        let mut screen = self.region(Region::Keyboard, icon, &words::KEYBOARD, search);
        screen.blocks.push(Block::Fields(vec![
            self.text_field("try-keyboard", words::TEST_KEYBOARD),
        ]));
        screen
    }

    fn timezone(&self) -> Screen {
        let (icon, search) = (Icon::Clock, words::SEARCH_ZONES);
        let mut screen = self.region(Region::Timezone, icon, &words::TIMEZONE, search);
        // The deprecated command has no such setting.
        if self.system.daemon {
            screen.blocks.push(Block::Switch(Switch {
                id: "location",
                title: say(words::LOCATION),
                detail: say(words::LOCATION_DETAIL),
                on: self.location.unwrap_or(false),
                check: false,
            }));
        }
        screen
    }

    fn prerelease(&self) -> Screen {
        let mut screen = self.head(Icon::Warning, &words::PRERELEASE, Vec::new());
        // The product knows better what is unfinished in it.
        let own = self.system.disclaimer.as_deref().unwrap_or("").trim();
        if !own.is_empty() {
            screen.blocks.push(Block::Notice(Tone::Warning, own.into()));
        }
        screen
    }

    fn terms(&self) -> Screen {
        let text = self.system.agreement.clone().unwrap_or_default();
        let blocks = match text.is_empty() {
            true => vec![notice(Tone::Error, words::TERMS_MISSING)],
            false => vec![
                Block::Text(text),
                Block::Switch(Switch {
                    id: "accept",
                    title: say(words::ACCEPT),
                    detail: String::new(),
                    on: self.accepted,
                    check: true,
                }),
            ],
        };
        self.head(Icon::Terms, &words::TERMS, blocks)
    }

    fn image_page(&self) -> Screen {
        let query = self.field("search-image").trim();
        let count = self.system.images().count();
        let mut rows = Vec::new();
        for leaf in self.system.images().filter(|leaf| leaf.matches(query)) {
            let title = if leaf.label.is_empty() {
                &leaf.imgref
            } else {
                &leaf.label
            };
            let here = self.system.facts.offline_images.contains(&leaf.imgref);
            rows.push(Choice {
                badge: if here {
                    say(words::OFFLINE)
                } else {
                    String::new()
                },
                ..Choice::new(&leaf.imgref, Some(Icon::Image), title)
                    .detail(brief(&leaf.description))
            });
        }
        rows.push(Choice::new(
            OTHER,
            Some(Icon::Install),
            say(words::OTHER_IMAGE),
        ));
        let current = match &self.image {
            Image::Listed(leaf) => leaf.imgref.clone(),
            Image::Custom(_) => OTHER.into(),
            Image::Medium => String::new(),
        };
        let choices = Choices {
            id: "image",
            name: say(words::IMAGE.title),
            rows,
            current: Some(current),
        };
        let mut blocks = Vec::new();
        if count == 0 {
            blocks.push(notice(Tone::Warning, words::NO_CATALOG));
        }
        blocks.push(match count > 6 {
            true => Block::List {
                search: self.text_field("search-image", words::SEARCH_IMAGES),
                choices,
            },
            false => Block::Choices(choices),
        });
        if matches!(self.image, Image::Custom(_)) {
            blocks.push(Block::Fields(vec![
                self.text_field("image-url", words::IMAGE_URL),
            ]));
        }
        self.head(Icon::Image, &words::IMAGE, blocks)
    }

    fn network_page(&self) -> Screen {
        let (icon, state) = match self.network {
            Network::Online => (Icon::Network, None),
            Network::Unknown | Network::Checking => {
                (Icon::Network, Some((Tone::Busy, words::CHECKING_NETWORK)))
            }
            Network::Offline => (Icon::Offline, Some((Tone::Warning, words::NO_NETWORK))),
            Network::OfflineNoTool => {
                (Icon::Offline, Some((Tone::Warning, words::NO_NETWORK_TOOL)))
            }
        };
        let mut blocks: Vec<_> = state
            .map(|(tone, words)| notice(tone, words))
            .into_iter()
            .collect();
        if state.is_some() {
            blocks.push(Block::Buttons(vec![
                Button::new("network-settings", say(words::NETWORK_SETTINGS)),
                Button::new("recheck", say(words::RECHECK))
                    .icon(Icon::Refresh)
                    .enabled(self.network != Network::Checking),
            ]));
        }
        self.head(icon, &words::NETWORK, blocks)
    }

    fn disk_page(&self) -> Screen {
        if self.scanning {
            let busy = notice(Tone::Busy, words::LOOKING_FOR_DISKS);
            return self.head(Icon::Disk, &words::DISK, vec![busy]);
        }
        let mut blocks = Vec::new();
        if let Some(error) = &self.system.probe_error {
            let words = say_with(words::PROBE_FAILED, &[("error", error)]);
            blocks.push(Block::Notice(Tone::Error, words));
        }
        if self.system.facts.intel_rst {
            blocks.push(notice(Tone::Warning, words::RST));
        }
        let mut head = &words::DISK;
        if self.disks.iter().all(|disk| disk.needs.is_some()) {
            head = &words::NO_DISK;
        }
        if !self.disks.is_empty() {
            blocks.push(Block::Choices(Choices {
                id: "disk",
                name: say(words::FACT_DISK),
                rows: self.disks.iter().map(disk_row).collect(),
                current: self.disk.clone(),
            }));
        }
        if std::ptr::eq(head, &words::NO_DISK) {
            blocks.push(Block::Buttons(vec![
                Button::new("rescan", say(words::RESCAN)).icon(Icon::Refresh),
                Button::new("power-off", say(words::POWER_OFF)).icon(Icon::Power),
            ]));
        } else {
            blocks.extend(self.var_blocks());
            blocks.extend(self.disk_details());
        }
        let mut screen = self.head(Icon::Disk, head, blocks);
        if std::ptr::eq(head, &words::NO_DISK) {
            let least = disks::least(&self.system.facts);
            let minimum = [("minimum", least.as_str())];
            screen.line = say_with(head.line, &minimum);
        }
        screen
    }

    /// A second disk for /var: the switch, the disks, and what becomes of its data.
    fn var_blocks(&self) -> Vec<Block> {
        if !self.var_offered() {
            return Vec::new();
        }
        let switch = |id, title, detail, on| {
            Block::Switch(Switch {
                id,
                title: say(title),
                detail: say(detail),
                on,
                check: false,
            })
        };
        let (title, detail) = (words::VAR_DISK, words::VAR_DISK_DETAIL);
        let mut blocks = vec![switch("var-disk", title, detail, self.var.on)];
        if !self.var.on {
            return blocks;
        }
        blocks.push(Block::Choices(Choices {
            id: "var-target",
            name: say(words::VAR_DISK_NAME),
            rows: self.var_disks().map(disk_row).collect(),
            current: self.var.disk.clone(),
        }));
        if self.var_disk().is_some() {
            match self.var.found {
                None => blocks.push(notice(Tone::Busy, words::VAR_CHECKING)),
                Some(Some(false)) => {}
                Some(_) => {
                    let (title, detail) = (words::VAR_KEEP, words::VAR_KEEP_DETAIL);
                    blocks.push(switch("var-keep", title, detail, self.var.keep));
                }
            }
        }
        blocks
    }

    /// The disk for /var by its name and path: two of one model differ only in that.
    fn var_name(&self) -> Option<String> {
        let disk = self.var_disk()?;
        let (name, path) = (disk.name(), &disk.info.path);
        Some(match name.as_ref() == path.as_str() {
            true => path.clone(),
            false => format!("{name} ({path})"),
        })
    }

    /// What becomes of the disk for /var: a warning when it is erased, and one more when
    /// that disk is removable.
    fn var_notices(&self) -> Vec<Block> {
        let (Some(disk), Some(name)) = (self.var_disk(), self.var_name()) else {
            return Vec::new();
        };
        let keep = self.keeps_var();
        let (tone, words) = match keep {
            true => (Tone::Info, words::VAR_KEPT),
            false => (Tone::Warning, words::VAR_ERASED),
        };
        let name = [("disk", name.as_str())];
        let mut blocks = vec![Block::Notice(tone, say_with(words, &name))];
        if !keep && disk.info.removable {
            blocks.push(self.removable_warning(&name));
        }
        blocks
    }

    fn removable_warning(&self, disk: &[(&str, &str)]) -> Block {
        let (key, words) = ("confirm_warning_removable", words::REMOVABLE_TARGET);
        let words = copy_with(&self.system.brand, key, words, disk);
        Block::Notice(Tone::Warning, words)
    }

    /// The filesystem, where the image leaves a choice. Few people have an opinion.
    fn disk_details(&self) -> Option<Block> {
        let leaf = self.leaf().filter(|leaf| leaf.filesystems.len() > 1)?;
        let current = self.system.filesystem(&self.choices()).ok();
        let name = |id: &String| {
            let own = words::line(&self.system.brand, &format!("filesystem_{id}_label"));
            if own.is_empty() { id.clone() } else { own }
        };
        let rows = leaf
            .filesystems
            .iter()
            .map(|id| Choice::new(id, None, name(id)));
        Some(Block::Details {
            id: "advanced",
            title: say(words::FILESYSTEM),
            open: self.is_open("advanced"),
            blocks: vec![Block::Choices(Choices {
                id: "filesystem",
                name: say(words::FILESYSTEM),
                rows: rows.collect(),
                current,
            })],
        })
    }

    fn existing(&self) -> Screen {
        let disk = self.disk();
        let found = disk.map(|disk| disk.systems.join(", ")).unwrap_or_default();
        let free = disk
            .and_then(|disk| disk.data.as_ref())
            .map_or(0, |data| data.free_bytes);
        let (keep, erase) = match found.is_empty() {
            true => (words::KEEP_OTHER_DETAIL, words::ERASE_OTHER_DETAIL),
            false => (words::KEEP_DATA_DETAIL, words::ERASE_DATA_DETAIL),
        };
        let size = format_size(free);
        let detail = |words| say_with(words, &[("found", &found), ("size", &size)]);
        // What changes the least comes first.
        let rows = vec![
            Choice::new("keep", Some(Icon::FreeSpace), say(words::KEEP_DATA)).detail(detail(keep)),
            Choice::new("erase", Some(Icon::Erase), say(words::ERASE_DATA)).detail(detail(erase)),
        ];
        let current = match self.mode {
            InstallMode::FreeSpace => "keep",
            InstallMode::Erase => "erase",
        };
        let choices = Block::Choices(Choices {
            id: "existing",
            name: say(words::EXISTING.title),
            rows,
            current: Some(current.into()),
        });
        self.head(Icon::Disk, &words::EXISTING, vec![choices])
    }

    fn encryption_page(&self) -> Screen {
        let kinds = self.encryption_kinds();
        let mut blocks = Vec::new();
        if kinds.len() > 1 {
            let row = |kind: &&str| {
                let (title, detail) = words::encryption(&self.system.brand, kind);
                Choice::new(*kind, Some(Icon::of_encryption(kind)), title).detail(detail)
            };
            blocks.push(Block::Choices(Choices {
                id: "encryption",
                name: say(words::ENCRYPTION.title),
                rows: kinds.iter().map(row).collect(),
                current: Some(self.encryption.clone()),
            }));
        }
        if validate::needs_passphrase(&self.encryption) {
            let names = [words::PASSPHRASE, words::PASSPHRASE_AGAIN];
            let differ = words::PASSPHRASES_DIFFER;
            let ids = ["passphrase", "passphrase-again"];
            blocks.push(Block::Fields(self.secret_twice(ids, names, differ)));
            blocks.extend(self.strength_line("passphrase"));
        } else if !self.problem("passphrase").is_empty() {
            blocks.push(Block::Notice(Tone::Error, self.problem("passphrase")));
        }
        if self.var_disk().is_some() {
            let key = "validate_var_disk_encryption_unsupported";
            let why = copy(&self.system.brand, key, words::VAR_NO_ENCRYPTION);
            blocks.push(Block::Notice(Tone::Info, why));
        }
        self.head(Icon::Lock, &words::ENCRYPTION, blocks)
    }

    fn text_field(&self, id: &'static str, name: &str) -> Field {
        Field {
            id,
            name: say(name),
            value: self.field(id).into(),
            secret: false,
            problem: self.problem(id),
        }
    }

    /// A secret and the same again, with what is wrong with them so far.
    fn secret_twice(&self, ids: [&'static str; 2], names: [&str; 2], differ: &str) -> Vec<Field> {
        let [mut first, mut again] = [0, 1].map(|at| Field {
            secret: true,
            ..self.text_field(ids[at], names[at])
        });
        let long = first.value.chars().count();
        if first.problem.is_empty() && long > 0 && long < MIN_PASSWORD {
            first.problem = say(words::SHORT_PASSWORD);
        }
        // Not while the start of it is still typed.
        if !first.value.starts_with(&again.value) {
            again.problem = say(differ);
        }
        vec![first, again]
    }

    /// How strong the secret of `field` is, once it is long enough.
    fn strength_line(&self, field: &str) -> Option<Block> {
        strength(self.field(field)).map(|words| notice(Tone::Info, words))
    }

    fn account(&self) -> Screen {
        let hostname = self.text_field("hostname", words::HOSTNAME);
        if !self.needs_account() {
            return self.head(
                Icon::Computer,
                &words::COMPUTER,
                vec![Block::Fields(vec![hostname])],
            );
        }
        let mut fields = vec![
            self.text_field("fullname", words::FULL_NAME),
            self.text_field("username", words::USERNAME),
        ];
        let names = [words::PASSWORD, words::PASSWORD_AGAIN];
        let ids = ["password", "password-again"];
        fields.extend(self.secret_twice(ids, names, words::PASSWORDS_DIFFER));
        // The strength stands right after the passwords. The computer's name is in a block of
        // its own with or without it, so that nothing moves to another block while one types.
        let mut blocks = vec![Block::Fields(fields)];
        blocks.extend(self.strength_line("password"));
        blocks.push(Block::Fields(vec![hostname]));
        // The deprecated command can't set it.
        if self.system.daemon {
            blocks.push(Block::Switch(Switch {
                id: "autologin",
                title: say(words::AUTOLOGIN),
                detail: say(words::AUTOLOGIN_DETAIL),
                on: self.autologin,
                check: false,
            }));
        }
        let mut screen = self.head(Icon::User, &words::ACCOUNT, blocks);
        if self.desktop.phone && self.system.asks("qr_companion") {
            screen
                .buttons
                .push(Button::new("use-phone", say(words::PHONE.title)).icon(Icon::Phone));
        }
        screen
    }

    fn disk_name(&self) -> String {
        let named = self.disk().map(|disk| disk.name().into_owned());
        named.or_else(|| self.disk.clone()).unwrap_or_default()
    }

    /// The question before the install: what it does to the disk, and all that was chosen.
    fn begin(&self, left: u8) -> Screen {
        let brand = &self.system.brand;
        let mut blocks = Vec::new();
        let disk = self.disk_name();
        let name = [("disk", disk.as_str()), ("name", brand.name.as_str())];
        // Only what a product says: both are empty in the contract.
        for key in ["confirm_subtitle", "confirm_body"] {
            let own = words::line(brand, key);
            if !own.is_empty() {
                blocks.push(Block::Notice(Tone::Info, own));
            }
        }
        for refusal in &self.refused {
            blocks.push(Block::Notice(Tone::Error, refusal.clone()));
        }
        if self.on_battery {
            blocks.push(notice(Tone::Warning, words::ON_BATTERY));
        }
        if self.disk().is_some_and(|disk| disk.info.removable) {
            blocks.push(self.removable_warning(&name));
        }
        blocks.extend(self.var_notices());
        if self.checking {
            blocks.push(notice(Tone::Busy, words::CHECKING_CHOICES));
        }
        for problem in &self.reuse_problems {
            blocks.push(Block::Notice(Tone::Error, problem.clone()));
        }
        if self.reuse_offer().is_some() {
            blocks.extend(self.source_choice());
        }
        blocks.push(self.confirm_details());
        let erases = self.erases();
        let (icon, head) = match erases {
            true => (Icon::Erase, &words::ERASE),
            false => (Icon::Summary, &words::BEGIN),
        };
        let mut screen = self.head(icon, head, blocks);
        screen.title = copy(brand, "confirm_title", &screen.title);
        screen.line = match erases {
            true => copy_with(brand, "confirm_warning", head.line, &name),
            false => say_with(head.line, &name),
        };
        let refused = !self.refused.is_empty() || !self.reuse_problems.is_empty();
        let ready = !refused && !self.checking && self.disk.is_some();
        let start = if erases {
            let words = match left {
                0 => say(words::ERASE_NOW),
                left => say_with(words::ERASE_IN, &[("left", &left.to_string())]),
            };
            let erase = Button::new("erase", words).kind(Kind::Destructive);
            erase.enabled(ready && left == 0)
        } else {
            let words = copy(brand, "confirm_button", words::INSTALL);
            Button::new("install", words)
                .kind(Kind::Suggested)
                .enabled(ready)
        };
        screen.buttons = vec![Button::new("dialog-back", say(words::BACK)), start];
        screen
    }

    /// The download, or a copy of the system that this computer runs.
    fn source_choice(&self) -> [Block; 2] {
        let brand = &self.system.brand;
        let title = copy(brand, "source_reuse_title", words::REUSE_TITLE);
        let download = copy(brand, "source_reuse_download", words::REUSE_DOWNLOAD);
        let local = copy(brand, "source_reuse_local", words::REUSE_LOCAL);
        let track = self.system.source(&self.choices()).track;
        let downloads = copy_with(
            brand,
            "source_reuse_download_detail",
            words::REUSE_DOWNLOAD_DETAIL,
            &[("value", &source_check::plain_ref(&track))],
        );
        let detail = copy(
            brand,
            "source_reuse_local_detail",
            words::REUSE_LOCAL_DETAIL,
        );
        let current = match self.reused() {
            Some(_) => "local",
            None => "download",
        };
        let choices = Choices {
            id: "source",
            name: title.clone(),
            rows: vec![
                Choice::new("download", Some(Icon::Image), download).detail(downloads),
                Choice::new("local", Some(Icon::Computer), local).detail(detail),
            ],
            current: Some(current.into()),
        };
        [Block::Notice(Tone::Info, title), Block::Choices(choices)]
    }

    /// What is installed, and where.
    fn facts(&self) -> Vec<Fact> {
        let brand = &self.system.brand;
        let system = self.image.name().unwrap_or_else(|| brand.name.clone());
        let mut facts = vec![fact(Icon::Image, words::FACT_SYSTEM, system)];
        if let Some(disk) = self.disk() {
            let icon = Icon::of_disk(&disk.info.transport_label, disk.info.removable);
            let values = [
                ("disk", &*disk.name()),
                ("size", disk.info.size_label.as_str()),
            ];
            let value = say_with(words::DISK_AND_SIZE, &values);
            facts.push(fact(icon, words::FACT_DISK, value));
        }
        if let (Some(disk), Some(name)) = (self.var_disk(), self.var_name()) {
            let icon = Icon::of_disk(&disk.info.transport_label, disk.info.removable);
            let words = match self.keeps_var() {
                true => words::VAR_FACT_KEPT,
                false => words::VAR_FACT_ERASED,
            };
            let value = say_with(words, &[("disk", &name)]);
            facts.push(fact(icon, words::VAR_DISK_NAME, value));
        }
        if self.mode == InstallMode::FreeSpace {
            let kept = say(words::DATA_KEPT);
            facts.push(fact(Icon::FreeSpace, words::FACT_DATA, kept));
        }
        let encryption = words::encryption(brand, &self.encryption).0;
        let icon = Icon::of_encryption(&self.encryption);
        facts.push(fact(icon, words::FACT_ENCRYPTION, encryption));
        if self.needs_account() {
            let [name, id] = [self.field("fullname").trim(), self.field("username").trim()];
            let user = match name {
                "" => id.to_owned(),
                name => format!("{name} ({id})"),
            };
            facts.push(fact(Icon::User, words::FACT_USER, user));
        }
        facts.push(fact(
            Icon::Computer,
            words::HOSTNAME,
            self.field("hostname").trim(),
        ));
        let regions = [
            (Region::Language, Icon::Language, words::FACT_LANGUAGE),
            (Region::Keyboard, Icon::Keyboard, words::FACT_KEYBOARD),
            (Region::Timezone, Icon::Clock, words::FACT_ZONE),
        ];
        for (region, icon, name) in regions {
            let picked = &self.picked[region as usize];
            if !picked.is_empty() {
                facts.push(fact(icon, name, self.system.regions.name(region, picked)));
            }
        }
        facts
    }

    fn confirm_details(&self) -> Block {
        let mut facts = self.facts();
        let mut add = |icon, name: String, value: &str| {
            if !value.is_empty() {
                facts.push(fact(icon, &name, value));
            }
        };
        add(
            Icon::Disk,
            words::PATH.into(),
            self.disk.as_deref().unwrap_or(""),
        );
        let serial = self.disk().map_or("", |disk| &disk.serial);
        add(Icon::Disk, words::SERIAL.into(), serial);
        let parts = self.disk().map_or(&[][..], |disk| &disk.parts);
        let part = |(name, size): &(String, u64)| format!("{name} {}", format_size(*size));
        let parts: Vec<_> = parts.iter().map(part).collect();
        add(Icon::Disk, words::FACT_NOW.into(), &parts.join(" · "));
        if !self.system.daemon {
            let source = self.system.source(&self.choices());
            match self.reused() {
                Some(item) => {
                    let line = copy_with(
                        &self.system.brand,
                        "source_reuse_install_from",
                        words::REUSE_INSTALL_FROM,
                        &[("value", item["ref"].as_str().unwrap_or(""))],
                    );
                    // A summary has a name and a value; the shared line is `name: value`.
                    let (name, value) = line
                        .split_once(": ")
                        .unwrap_or((words::INSTALLS, line.as_str()));
                    add(Icon::Image, name.to_owned(), value);
                }
                None => add(Icon::Image, words::INSTALLS.into(), &source.install),
            }
            add(Icon::Restart, words::UPDATES.into(), &source.track);
            let filesystem = self.system.filesystem(&self.choices());
            add(
                Icon::Disk,
                words::FILESYSTEM.into(),
                &filesystem.unwrap_or_default(),
            );
        } else {
            add(
                Icon::Image,
                words::INSTALLS.into(),
                &self.system.facts.live_image,
            );
        }
        for (title, detail) in self.plan_rows().into_iter().chain(self.source_rows()) {
            facts.push(Fact {
                icon: Icon::Info,
                name: title,
                value: detail,
            });
        }
        self.details(vec![Block::Summary(facts)])
    }

    /// What the backend found out about the image, and what this computer has in its bootc
    /// storage. The daemon copies the system that runs, so it has nothing to say here.
    fn source_rows(&self) -> Vec<(String, String)> {
        if self.system.daemon {
            return Vec::new();
        }
        let brand = &self.system.brand;
        let filled = |key: &str, value: &str| {
            let line = words::line(brand, key).replace("{value}", value);
            // A summary has a name and a value; the shared line is `name: value`.
            match line.split_once(": ") {
                Some((name, value)) => (name.trim_end().to_owned(), value.to_owned()),
                None => (line, String::new()),
            }
        };
        let text = |value: &Value| value.as_str().unwrap_or("").to_owned();
        let mut rows = Vec::new();
        if let Some(check) = &self.source {
            let here = text(&check["live_host_image"]);
            if !here.is_empty() {
                rows.push(filled("source_live_host", &here));
            }
            let state = format!("source_check_{}", text(&check["state"]));
            let why = words::line(brand, &text(&check["reason_key"]));
            rows.push((words::line(brand, &state), why));
            for line in check["defaults"].as_array().into_iter().flatten() {
                rows.push(filled(&text(&line["key"]), &text(&line["value"])));
            }
        }
        let store = source_check::bootc_store(Some(&self.system.facts.raw));
        if store["state"] == "listed" {
            rows.push((words::line(brand, "bootc_store_listed"), String::new()));
            for item in store["items"].as_array().into_iter().flatten() {
                let kind = format!("bootc_store_kind_{}", text(&item["kind"]));
                rows.push((text(&item["ref"]), words::line(brand, &kind)));
            }
        }
        // A product hides a line by leaving it empty.
        rows.retain(|(name, _)| !name.is_empty());
        rows
    }

    /// What is known of the new system: nothing has started it yet. Without words of the
    /// backend there is only that from the daemon, which writes no receipt.
    fn proof(&self) -> Vec<Fact> {
        if self.handoff.mode == "migrate" {
            // It runs already.
            return Vec::new();
        }
        let brand = &self.system.brand;
        let receipt = self.run.progress.receipt.as_ref();
        let lines = source_check::receipt_lines(receipt).into_iter();
        let known = receipt.is_some() || !self.system.daemon;
        let lines = lines.filter(|(key, _)| known || key == "done_verification");
        let lines = lines.map(|(key, value)| words::line(brand, &key).replace("{value}", &value));
        let lines = lines.filter(|line| !line.is_empty());
        // A whole sentence is a name without a value, as in the plan: every frontend shows it whole.
        let fact = |name| Fact {
            icon: Icon::Info,
            name,
            value: String::new(),
        };
        lines.map(fact).collect()
    }

    fn details(&self, blocks: Vec<Block>) -> Block {
        Block::Details {
            id: "details",
            title: say(words::DETAILS),
            open: self.is_open("details"),
            blocks,
        }
    }

    fn log_path(&self) -> Fact {
        let path = offline::log_dir().join("install.log");
        fact(Icon::Terms, words::LOG_FILE, path.display().to_string())
    }

    /// The product's slides, or those of the image that was picked.
    pub(crate) fn slides(&self) -> Vec<Slide> {
        // A finished recipe installs its own image, whatever is picked here.
        let leaf = match &self.finished {
            Some(recipe) => self.system.leaf_in(recipe),
            None => self.system.leaf_of(&self.image),
        };
        let carousel = leaf.as_ref().map_or(&[][..], |leaf| &leaf.carousel);
        let slides = self.system.brand.slides_or(carousel).into_iter();
        let slides = slides.map(|slide| {
            let image = match logo_source(&slide.image, offline::in_flatpak()) {
                LogoSource::File(path) => Some(path).filter(|path| is_readable(path)),
                _ => None,
            };
            Slide {
                title: slide.title,
                description: slide.description,
                image,
            }
        });
        // A picture that is not there can leave a slide with nothing to show.
        let shows =
            |s: &Slide| !s.title.is_empty() || !s.description.is_empty() || s.image.is_some();
        slides.filter(shows).collect()
    }

    fn passphrase_page(&self) -> Screen {
        let names = [words::PASSPHRASE, words::PASSPHRASE_AGAIN];
        let ids = ["passphrase", "passphrase-again"];
        let fields = self.secret_twice(ids, names, words::PASSPHRASES_DIFFER);
        let mut blocks = vec![Block::Fields(fields)];
        blocks.extend(self.strength_line("passphrase"));
        if !self.key.busy.is_empty() {
            blocks.push(notice(Tone::Busy, self.key.busy));
        } else if !self.key.problem.is_empty() {
            blocks.push(notice(Tone::Error, self.key.problem));
        }
        let mut screen = self.head(Icon::Lock, &words::PASSPHRASE_PAGE, blocks);
        let next = suggested("next", words::NEXT).enabled(self.can_continue());
        screen.buttons.push(next);
        screen
    }

    fn progress(&self) -> Screen {
        let state = &self.run.progress;
        let step = match words::step(&self.system.brand, state) {
            step if step.is_empty() => say(words::STARTING),
            step => step,
        };
        let count = match state.total_steps {
            0 => String::new(),
            total => {
                let values = [
                    ("step", &state.step.to_string()),
                    ("total", &total.to_string()),
                ];
                say_with(
                    words::STEP_OF,
                    &values.map(|(name, value)| (name, value.as_str())),
                )
            }
        };
        let mut blocks = vec![Block::Progress(Progress {
            fraction: state.fraction.clamp(0.0, 1.0),
            step,
            count,
        })];
        let slides = self.slides();
        if let Some(at) = self.slide.checked_rem(slides.len()) {
            blocks.push(Block::Slide(slides[at].clone()));
        }
        let lines = source_check::source_reuse_lines(state.source_reuse.as_ref());
        let lines = lines.iter().filter_map(|(key, value)| {
            words::table_line(&self.system.brand, &words::REUSE_PROGRESS, key, value)
        });
        // A product hides a line by leaving it empty.
        let lines: Vec<_> = lines.filter(|line| !line.is_empty()).collect();
        if !lines.is_empty() {
            blocks.push(Block::Notice(Tone::Info, lines.join("\n")));
        }
        if self.run.unstoppable {
            blocks.push(notice(Tone::Info, words::NO_STOP));
        }
        blocks.push(self.details(vec![Block::Log(self.run.text.clone())]));
        let mut screen = self.head(Icon::Install, &words::PROGRESS, blocks);
        screen.title = copy(&self.system.brand, "progress_title", &screen.title);
        screen.line = copy(&self.system.brand, "progress_note", &screen.line);
        if self.run.can_cancel() {
            screen
                .buttons
                .push(Button::new("cancel", say(words::CANCEL)));
        }
        screen
    }

    fn recovery(&self) -> Screen {
        let brand = &self.system.brand;
        let key = &self.key;
        let mut blocks = Vec::new();
        if !key.key.is_empty() {
            blocks.push(Block::Key {
                key: key.key.clone(),
                code: Code::of(say(words::QR_KEY), &key.key),
            });
            let copied = if self.copied {
                say(words::COPIED)
            } else {
                copy(brand, "recovery_key_copy", words::COPY_KEY)
            };
            blocks.push(Block::Buttons(vec![
                Button::new("copy-key", copied).icon(Icon::Copy),
            ]));
            blocks.push(Block::Switch(Switch {
                id: "key-saved",
                title: copy(brand, "recovery_key_ack", words::KEY_SAVED),
                detail: String::new(),
                on: key.noted,
                check: true,
            }));
        }
        if !key.busy.is_empty() {
            blocks.push(notice(Tone::Busy, key.busy));
        } else if !key.problem.is_empty() {
            blocks.push(notice(Tone::Error, key.problem));
        }
        if self.system.daemon && key.key.is_empty() && key.busy.is_empty() {
            blocks.push(Block::Buttons(vec![Button::new(
                "make-key",
                say(words::TRY_AGAIN),
            )]));
        }
        let mut screen = self.head(Icon::Key, &words::RECOVERY, blocks);
        screen.title = copy(brand, "recovery_key_title", words::RECOVERY.title);
        // The shared default says the same in three sentences.
        screen.line = copy(brand, "recovery_key_body", words::RECOVERY.line);
        let done = suggested("next", words::DONE).enabled(self.can_continue());
        screen.buttons.push(done);
        screen
    }

    fn done(&self) -> Screen {
        match self.run.outcome {
            Some(Outcome::Succeeded) => self.installed(),
            Some(Outcome::Cancelled) => self.stopped(Icon::Stopped, &words::CANCELLED),
            _ => self.stopped(Icon::Failure, &words::FAILED),
        }
    }

    fn installed(&self) -> Screen {
        let brand = &self.system.brand;
        let state = &self.handoff;
        let mut blocks = Vec::new();
        if state.busy {
            blocks.push(notice(Tone::Busy, words::FINISHING));
        }
        if !state.problem.is_empty() {
            blocks.push(notice(Tone::Error, state.problem));
        }
        if let Some(url) = self.store() {
            let label = copy(brand, "store_label", words::STORE);
            if !label.is_empty() {
                blocks.push(Block::Buttons(vec![Button::new("store", label)]));
            }
            if self.no_browser {
                let words = say_with(words::NO_BROWSER, &[("url", url)]);
                blocks.push(Block::Notice(Tone::Info, words));
            }
        }
        let mut more = vec![self.log_path()];
        let receipt = self.run.progress.receipt.as_ref();
        if let Some(id) = receipt.and_then(|receipt| receipt["install_id"].as_str()) {
            more.push(fact(Icon::Info, words::RECEIPT, id));
        }
        more.extend(self.proof());
        blocks.push(self.details(vec![Block::Summary(more)]));
        let head = match state.mode.as_str() {
            "migrate" => &words::DONE_MIGRATE,
            "soft_reboot" => &words::DONE_SOFT_REBOOT,
            _ => &words::DONE_REBOOT,
        };
        let mut screen = self.head(Icon::Success, head, blocks);
        if let Some(artwork) = self.artwork("complete_image", Icon::Success) {
            screen.picture = artwork;
        }
        if state.mode == "migrate" {
            let done = suggested("close", words::DONE).enabled(!state.busy);
            screen.buttons = vec![done];
            return screen;
        }
        screen.title = copy(brand, "done_title", head.title);
        if state.mode != "soft_reboot" {
            screen.line = copy(brand, "done_subtitle", head.line);
        }
        let restart = copy(brand, "done_restart", words::RESTART);
        let restart = Button::new("restart", restart).kind(Kind::Suggested);
        screen.buttons = vec![
            Button::new("close", say(words::NOT_NOW)),
            restart.icon(Icon::Restart).enabled(!state.busy),
        ];
        screen
    }

    /// An install that failed or was stopped.
    fn stopped(&self, icon: Icon, head: &Head) -> Screen {
        let brand = &self.system.brand;
        let error = self.run.progress.error.as_ref();
        let cancelled = self.run.outcome == Some(Outcome::Cancelled);
        let mut blocks = Vec::new();
        if let Some(error) = error.filter(|_| !cancelled) {
            let problem = Problem {
                field: error.field.clone(),
                code: error.code.clone(),
                message: error.message.clone(),
            };
            let why = sentence(&words::problem(brand, &problem));
            if !why.is_empty() {
                blocks.push(Block::Notice(Tone::Error, why));
            }
        }
        if !self.handoff.problem.is_empty() {
            blocks.push(notice(Tone::Error, self.handoff.problem));
        }
        let copied = match self.copied {
            true => words::COPIED,
            false => words::COPY_LOG,
        };
        let copy_log = Button::new("copy-log", say(copied));
        blocks.push(self.details(vec![
            Block::Summary(vec![self.log_path()]),
            Block::Log(self.run.text.clone()),
            Block::Buttons(vec![copy_log.icon(Icon::Copy)]),
        ]));
        if self.run.needs_medium {
            // This session can't install any more, whatever is tried.
            let mut screen = self.head(icon, &words::FAILED_MOVE, blocks);
            let restart = suggested("restart", words::RESTART).icon(Icon::Restart);
            screen.buttons = vec![restart.enabled(!self.handoff.busy)];
            return screen;
        }
        let mut screen = self.head(icon, head, blocks);
        let key = if cancelled {
            "done_cancelled_title"
        } else {
            "done_failed_title"
        };
        screen.title = copy(brand, key, head.title);
        let cleanup = error.and_then(|error| error.cleanup.as_ref());
        let busy = cleanup.and_then(|cleanup| match cleanup.status.as_str() {
            "failed" => Some("done_failed_cleanup_failed"),
            "timed_out" => Some("done_failed_cleanup_timed_out"),
            _ => None,
        });
        screen.line = match (busy, self.run.disk_changed()) {
            (Some(key), _) => copy(brand, key, words::DISK_BUSY),
            (_, Some(true)) => copy(brand, "done_failed_disk_changed", words::DISK_CHANGED),
            (_, Some(false)) => copy(brand, "done_failed_disk_unchanged", words::DISK_UNCHANGED),
            (_, None) => say(words::DISK_UNKNOWN),
        };
        screen.buttons = vec![
            Button::new("close", say(words::CLOSE)),
            suggested("try-again", words::TRY_AGAIN).icon(Icon::Refresh),
        ];
        screen
    }

    /// The dialog over the page, if there is one.
    pub fn dialog(&self) -> Option<Screen> {
        let back = |words: &str| Button::new("dialog-back", say(words));
        let screen = match self.dialog.as_ref()? {
            Dialog::Begin { left } => self.begin(*left),
            Dialog::Stop => {
                let step = &self.run.progress.step_id;
                // A step that is not known here may be one that writes.
                let early = self.system.daemon && disk_changed_at(step) == Some(false);
                let progress = &self.run.progress;
                // Before the first step the copy is all that a cancel stops.
                let copying =
                    source_check::copy_cancel(progress.source_reuse.as_ref(), progress.step);
                let head = if early || copying {
                    &words::STOP_EARLY
                } else {
                    &words::STOP
                };
                let key = "progress_reuse_cancel";
                let words_of_copy = copying.then(|| {
                    words::table_line(&self.system.brand, &words::REUSE_PROGRESS, key, "")
                });
                let blocks = words_of_copy.flatten().filter(|line| !line.is_empty());
                let blocks = blocks.map(|line| Block::Notice(Tone::Info, line));
                let mut screen = self.head(Icon::Stopped, head, blocks.into_iter().collect());
                let stop = Button::new("cancel-install", say(words::CANCEL_INSTALL));
                screen.buttons = vec![back(words::KEEP_INSTALLING), stop.kind(Kind::Destructive)];
                screen
            }
            Dialog::Leave => {
                let head = match self.page {
                    Page::Passphrase => &words::LEAVE_PASSPHRASE,
                    _ => &words::LEAVE,
                };
                let mut screen = self.head(Icon::Warning, head, Vec::new());
                let leave = Button::new("leave", say(words::LEAVE_NOW));
                screen.buttons = vec![back(words::BACK), leave.kind(Kind::Destructive)];
                screen
            }
            Dialog::Credits => {
                let text = Block::Text(self.system.credits.clone());
                let mut screen = self.head(Icon::Info, &words::CREDITS, vec![text]);
                screen.buttons = vec![back(words::BACK)];
                screen
            }
            Dialog::Accessibility => {
                let mut screen =
                    self.head(Icon::Accessibility, &words::ACCESSIBILITY, self.access());
                screen.buttons = vec![suggested("dialog-back", words::DONE)];
                screen
            }
            Dialog::Phone(server) => {
                let code = |link: &str, host: &str| {
                    let code = Code::of(say(words::QR_PHONE), link);
                    vec![
                        Block::Code(code, host.into()),
                        notice(Tone::Busy, words::PHONE_WAITING),
                    ]
                };
                let mut buttons = vec![back(words::CLOSE)];
                let blocks = match server {
                    Some(server) => {
                        let copy = Button::new("copy-link", say(words::COPY_LINK));
                        buttons.push(copy.icon(Icon::Copy));
                        code(&server.link, &server.host)
                    }
                    None if self.system.demo => {
                        code("https://192.0.2.10:8443/?token=example", "192.0.2.10:8443")
                    }
                    None => vec![notice(Tone::Error, words::PHONE_OFFLINE)],
                };
                let mut screen = self.head(Icon::Phone, &words::PHONE, blocks);
                screen.buttons = buttons;
                screen
            }
        };
        // The question about the install keeps the name it had as a page.
        let id = match self.dialog {
            Some(Dialog::Begin { .. }) => "confirm",
            _ => "dialog",
        };
        Some(Screen { id, ..screen })
    }
}

fn is_readable(path: &str) -> bool {
    std::path::Path::new(path).is_file() && std::fs::File::open(path).is_ok()
}

/// The first sentence of a text, as far as a row has room.
fn brief(text: &str) -> String {
    let first = text
        .split_inclusive(['.', '!', '?', '\n'])
        .next()
        .unwrap_or("");
    let first = first.trim();
    if first.chars().count() <= words::MOST_DETAIL {
        return first.into();
    }
    let mut cut = String::new();
    for word in first.split_whitespace() {
        if cut.chars().count() + word.chars().count() + 2 > words::MOST_DETAIL {
            break;
        }
        cut = format!("{cut} {word}");
    }
    format!("{}…", cut.trim())
}

fn disk_row(disk: &Disk) -> Choice {
    let info = &disk.info;
    let row = Choice::new(
        &info.path,
        Some(Icon::of_disk(&info.transport_label, info.removable)),
        disk.name().into_owned(),
    );
    if let Some(minimum) = &disk.needs {
        let values = [
            ("size", info.size_label.as_str()),
            ("minimum", minimum.as_str()),
        ];
        return Choice {
            detail: say_with(words::NEEDS, &values),
            badge: say(words::TOO_SMALL),
            enabled: false,
            ..row
        };
    }
    // Two disks of one model differ in their path.
    let name = disk.name();
    let parts = [&info.size_label, &info.transport_label, &info.path];
    let parts = parts
        .into_iter()
        .filter(|part| !part.is_empty() && *part != &name);
    Choice {
        detail: parts.cloned().collect::<Vec<_>>().join(" · "),
        badge: if info.removable {
            say(words::REMOVABLE)
        } else {
            String::new()
        },
        ..row
    }
}

#[cfg(test)]
mod tests {
    use super::{brief, sentence};

    #[test]
    fn a_row_has_one_short_sentence() {
        assert_eq!(brief("One. Two."), "One.");
        let long = "word ".repeat(30);
        assert!(brief(&long).chars().count() <= crate::words::MOST_DETAIL);
        assert!(brief(&long).ends_with("word…"));
    }

    #[test]
    fn a_message_becomes_a_sentence() {
        assert_eq!(sentence("no space left "), "No space left.");
        assert_eq!(sentence("Is it on?"), "Is it on?");
        assert_eq!(sentence(" "), "");
    }
}
