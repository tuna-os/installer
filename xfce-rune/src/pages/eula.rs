//! The agreement the medium brings.

use bootc_shared::eula::EULA_PATH;
use roxmltree::{Document, Node};
use rune_xfce::rune::{El, col};
use rune_xfce::{Build, Button, CheckButton, Style, bold, label, scrolled, unmarked};

use super::page;
use crate::app::Installer;
use crate::gate::power_off;
use crate::i18n::tr;

#[derive(Debug, PartialEq)]
pub enum Block {
    Heading(String),
    Text(String),
    Item(String),
}

/// What there is to accept; nothing when the file can't be read.
pub type Agreement = Vec<Block>;

/// The agreement, if the medium has one. A file that isn't one is empty: there is nothing to
/// accept then, and no way on.
pub fn load() -> Option<Agreement> {
    let own = std::env::var("TUNA_EULA_FILE").ok();
    let path = own.filter(|path| !path.is_empty());
    let path = path.unwrap_or_else(|| EULA_PATH.into());
    if !std::path::Path::new(&path).is_file() {
        return None;
    }
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    Some(parse(&text).unwrap_or_default())
}

/// The text of a node, with each run of spaces and line breaks as one space.
fn text(node: Node<'_, '_>) -> String {
    let all: String = node
        .descendants()
        .filter_map(|n| n.text().filter(|_| n.is_text()))
        .collect();
    all.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The blocks of an AppStream component's agreement.
fn parse(xml: &str) -> Option<Agreement> {
    fn read(node: Node<'_, '_>, blocks: &mut Agreement) {
        for child in node.children() {
            match child.tag_name().name() {
                "p" => blocks.push(Block::Text(text(child))),
                "ul" | "ol" => {
                    let items = child.children().filter(|n| n.has_tag_name("li"));
                    for (n, item) in items.enumerate() {
                        let mark = match child.tag_name().name() {
                            "ol" => format!("{}.", n + 1),
                            _ => "\u{2022}".into(),
                        };
                        blocks.push(Block::Item(format!("{mark} {}", text(item))));
                    }
                }
                "description" => read(child, blocks),
                _ => {}
            }
        }
    }
    // A document type is refused, and with it every entity.
    let document = Document::parse(xml).ok()?;
    let all = document
        .descendants()
        .filter(|n| n.has_tag_name("agreement"));
    let all: Vec<_> = all.collect();
    let named = all.iter().find(|n| n.attribute("type") == Some("eula"));
    let mut blocks = Vec::new();
    let sections = named.or(all.first())?.children();
    for section in sections.filter(|n| n.has_tag_name("agreement_section")) {
        if let Some(name) = section.children().find(|n| n.has_tag_name("name")) {
            blocks.push(Block::Heading(text(name)));
        }
        read(section, &mut blocks);
    }
    Some(blocks)
}

pub fn view(app: &Installer, b: &mut Build<'_, Installer>) -> El {
    let blocks = app.system.agreement.as_deref().unwrap_or_default();
    let ink = Style::of(b).text;
    let mut terms = col().w_full().px(6.0);
    for (n, block) in blocks.iter().enumerate() {
        terms = terms.child(match block {
            Block::Heading(words) => bold(b, words).color(ink).mt(if n > 0 { 8.0 } else { 0.0 }),
            Block::Text(words) => label(b, words).color(ink),
            Block::Item(words) => label(b, words).color(ink).pl(18.0),
        });
    }
    if blocks.is_empty() {
        let words = tr("The terms could not be loaded.");
        terms = terms.child(label(b, words).color(ink));
    }
    let terms = scrolled(b, "terms", false, terms)
        .fill(Style::of(b).base)
        .role("group")
        .label(tr("Terms of use"));
    let all = page(b, tr("Terms of use")).min_h(0.0).child(terms);
    if blocks.is_empty() {
        let off = Button::new("power-off", unmarked(&tr("_Power off"))).wide();
        return all.child(off.on_press(|_, _| power_off()).build(b));
    }
    let words = tr("I have read and accept the Terms of Use");
    let accept = CheckButton::new("accept", words, app.accepted);
    all.child(
        accept
            .on_toggle(|app: &mut Installer, on, _| app.accepted = on)
            .build(b),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_agreement_is_read_by_block() {
        let xml = "<component><agreement type=\"eula\"><agreement_section><name>One</name>\
            <description><p>Some\n  <em>text</em></p><ul><li>a</li></ul><ol><li>b</li></ol>\
            </description></agreement_section></agreement></component>";
        let want = vec![
            Block::Heading("One".into()),
            Block::Text("Some text".into()),
            Block::Item("\u{2022} a".into()),
            Block::Item("1. b".into()),
        ];
        assert_eq!(parse(xml), Some(want));
        assert_eq!(parse("<component/>"), None);
        assert_eq!(parse("no XML"), None);
        let entity = "<!DOCTYPE a [<!ENTITY b \"c\">]><agreement/>";
        assert_eq!(parse(entity), None);
    }
}
