//! What a page shows, as data. `Wizard::screen` makes one and a renderer draws it with the
//! widgets of its desktop. A renderer has no words and no rules of its own: it hands what is
//! pressed, picked and typed back by its id.

use crate::icon::Icon;
use crate::words::{self, say_with};

/// The picture at the top of a page.
#[derive(Clone, Debug, PartialEq)]
pub enum Picture {
    Icon(Icon),
    /// The product's logo: a path, or a name in the icon theme. The icon is for when it is
    /// not there.
    Logo(String, Icon),
}

/// A page, or a dialog over it.
#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    /// Its name in the shared list of screens, for the readiness stamp and for scrolling.
    pub id: &'static str,
    pub picture: Picture,
    pub title: String,
    /// The one sentence that says what to do or what happens.
    pub line: String,
    pub blocks: Vec<Block>,
    /// At the bottom, the one that goes on last.
    pub buttons: Vec<Button>,
    /// How far the wizard is; none where that says nothing.
    pub step: Option<Step>,
}

/// Where a page is among the ones of this install.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    /// From 0.
    pub at: usize,
    pub of: usize,
}

/// A part of the install, for a desktop that names them instead of counting pages.
#[derive(Clone, Debug, PartialEq)]
pub struct Phase {
    pub name: String,
    /// Before, at or after the page that shows.
    pub at: std::cmp::Ordering,
}

/// A part of a page, from the top down.
#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    /// A few things of which one is picked: `Wizard::pick`.
    Choices(Choices),
    /// Many of them, with a search above: `Wizard::write` with the id of the search.
    List {
        search: Field,
        choices: Choices,
    },
    /// What is typed: `Wizard::write`.
    Fields(Vec<Field>),
    /// What is on or off: `Wizard::toggle`.
    Switch(Switch),
    Notice(Tone, String),
    Summary(Vec<Fact>),
    Progress(Progress),
    /// Something to look at while the install runs.
    Slide(Slide),
    /// A secret to write down, with the same as a code to scan. It is read aloud nowhere.
    Key {
        key: String,
        code: Code,
    },
    /// Something for a phone to scan, with what is said below it.
    Code(Code, String),
    /// Buttons that belong to the page and not to its end.
    Buttons(Vec<Button>),
    /// What most people don't need, behind a title. It is closed at first: `Wizard::toggle`.
    Details {
        id: &'static str,
        title: String,
        open: bool,
        blocks: Vec<Block>,
    },
    /// A long text to read, such as the terms of use.
    Text(Vec<Paragraph>),
    /// What the backend says, in a typewriter's letters. It stays at its end.
    Log(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Info,
    Warning,
    Error,
    /// Something is being waited for.
    Busy,
}

impl Tone {
    pub fn icon(self) -> Icon {
        match self {
            Self::Info | Self::Busy => Icon::Info,
            Self::Warning => Icon::Warning,
            Self::Error => Icon::Failure,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Choices {
    pub id: &'static str,
    /// What is chosen, for those who can't see the page.
    pub name: String,
    pub rows: Vec<Choice>,
    pub current: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Choice {
    pub id: String,
    pub icon: Option<Icon>,
    pub title: String,
    /// At most one short line.
    pub detail: String,
    /// A word at the end of the row, or nothing.
    pub badge: String,
    pub enabled: bool,
}

impl Choice {
    pub fn new(id: impl Into<String>, icon: Option<Icon>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            icon,
            title: title.into(),
            enabled: true,
            ..Self::default()
        }
    }

    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = detail.into();
        self
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Field {
    pub id: &'static str,
    pub name: String,
    pub value: String,
    /// It is a password: dots, never read aloud, never in a log.
    pub secret: bool,
    /// What is wrong with it, or nothing.
    pub problem: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Switch {
    pub id: &'static str,
    pub title: String,
    pub detail: String,
    pub on: bool,
    /// Something the user confirms, which a desktop shows as a check box.
    pub check: bool,
}

/// A line of a summary.
#[derive(Clone, Debug, PartialEq)]
pub struct Fact {
    pub icon: Icon,
    pub name: String,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Progress {
    /// From 0 to 1.
    pub fraction: f32,
    /// What it does now.
    pub step: String,
    /// `3 of 9`, or nothing.
    pub count: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Slide {
    pub title: String,
    pub description: String,
    /// A picture: the path of a file that is there.
    pub image: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Paragraph {
    Heading(String),
    Text(String),
    Item(String),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Plain,
    /// The usual way on.
    Suggested,
    /// It deletes something.
    Destructive,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Button {
    pub id: &'static str,
    pub words: String,
    pub icon: Option<Icon>,
    pub kind: Kind,
    pub enabled: bool,
}

impl Button {
    pub fn new(id: &'static str, words: String) -> Self {
        Self {
            id,
            words,
            enabled: true,
            ..Self::default()
        }
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn kind(mut self, kind: Kind) -> Self {
        self.kind = kind;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
}

impl Step {
    /// `Step 3 of 9`, counted from one.
    pub fn words(self) -> String {
        let [at, of] = [self.at + 1, self.of].map(|n| n.to_string());
        say_with(words::WIZARD_STEP, &[("step", &at), ("total", &of)])
    }
}

/// A QR code: what to say about it, and its squares.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Code {
    pub name: String,
    /// Squares across, with the white around them that a camera needs. None when there is no
    /// code yet.
    pub across: usize,
    /// Row by row, true where it is dark.
    pub dark: Vec<bool>,
}

impl Code {
    pub fn of(name: String, text: &str) -> Self {
        const QUIET: usize = 4;
        let encoded = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Medium);
        let Some(code) = encoded.ok().filter(|_| !text.is_empty()) else {
            return Self {
                name,
                ..Self::default()
            };
        };
        let across = code.size() as usize + 2 * QUIET;
        let at = |i: usize| i as i32 - QUIET as i32;
        let dark = (0..across * across).map(|i| code.get_module(at(i % across), at(i / across)));
        Self {
            name,
            across,
            dark: dark.collect(),
        }
    }

    /// The dark squares as runs along each row: column, row and length. Fewer shapes to draw,
    /// and no light between two squares.
    pub fn runs(&self) -> Vec<(usize, usize, usize)> {
        let mut runs: Vec<(usize, usize, usize)> = Vec::new();
        for (i, _) in self.dark.iter().enumerate().filter(|(_, dark)| **dark) {
            let (x, y) = (i % self.across, i / self.across);
            match runs.last_mut() {
                Some((from, row, long)) if *row == y && *from + *long == x => *long += 1,
                _ => runs.push((x, y, 1)),
            }
        }
        runs
    }
}

impl Block {
    /// Whether something secret is typed into it.
    pub fn is_secret(&self) -> bool {
        matches!(self, Block::Fields(fields) if fields.iter().any(|field| field.secret))
    }
}

impl Screen {
    /// Every button there is, also the ones between and behind other things.
    pub fn all_buttons(&self) -> Vec<&Button> {
        let mut found: Vec<_> = self.buttons.iter().collect();
        for block in self.all_blocks() {
            if let Block::Buttons(buttons) = block {
                found.extend(buttons);
            }
        }
        found
    }

    /// The blocks but the line of advice under a secret, which comes and goes while one types.
    /// A layout that depends on how much is on a page goes by these, so that it doesn't change
    /// under someone who types.
    pub fn blocks_without_advice(&self) -> impl Iterator<Item = &Block> {
        let before = std::iter::once(None).chain(self.blocks.iter().map(Some));
        let both = before.zip(&self.blocks);
        both.filter_map(|(before, block)| {
            let advice = matches!(block, Block::Notice(Tone::Info, _))
                && before.is_some_and(Block::is_secret);
            (!advice).then_some(block)
        })
    }

    /// Every block, also the ones in details.
    pub fn all_blocks(&self) -> Vec<&Block> {
        fn add<'a>(blocks: &'a [Block], found: &mut Vec<&'a Block>) {
            for block in blocks {
                found.push(block);
                if let Block::Details { blocks, .. } = block {
                    add(blocks, found);
                }
            }
        }
        let mut found = Vec::new();
        add(&self.blocks, &mut found);
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_has_white_around_it() {
        let code = Code::of(
            String::new(),
            "https://192.0.2.10:8443/?token=0123456789abcdef",
        );
        assert!(code.dark[..code.across * 4].iter().all(|dark| !dark));
        assert_eq!(code.runs()[0], (4, 4, 7), "the pattern at the top left");
        let drawn: usize = code.runs().iter().map(|(.., long)| long).sum();
        assert_eq!(drawn, code.dark.iter().filter(|dark| **dark).count());
        assert_eq!(Code::of(String::new(), "").across, 0);
    }
}
