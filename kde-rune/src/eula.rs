//! The terms of use that an image brings: an AppStream agreement, or plain text.

use bootc_shared::eula::EULA_PATH;
use roxmltree::Node;

#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    Paragraph(String),
    List { ordered: bool, items: Vec<String> },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Section {
    pub heading: String,
    pub blocks: Vec<Block>,
}

/// The terms of this medium. None when it has none, and the page is not shown. Inside, none when
/// they can't be read, and the page says so.
pub fn load() -> Option<Option<Vec<Section>>> {
    let named = std::env::var("TUNA_EULA_FILE").unwrap_or_default();
    let path = [named.as_str(), EULA_PATH]
        .into_iter()
        .find(|p| std::path::Path::new(p).exists())?;
    Some(std::fs::read_to_string(path).ok().and_then(|t| read(&t)))
}

fn read(text: &str) -> Option<Vec<Section>> {
    if !text.trim_start().starts_with('<') {
        return Some(vec![plain(text)]);
    }
    let doc = roxmltree::Document::parse(text).ok()?;
    let agreement = doc
        .descendants()
        .find(|n| n.has_tag_name("agreement") && n.attribute("type") == Some("eula"))?;
    let sections = agreement.children();
    let sections = sections.filter(|n| n.has_tag_name("agreement_section"));
    Some(sections.map(section).collect())
}

fn words(node: Node<'_, '_>) -> String {
    let parts = node.descendants().filter(Node::is_text);
    let text: String = parts.filter_map(|n| n.text()).collect();
    text.trim().to_owned()
}

fn section(node: Node<'_, '_>) -> Section {
    let mut section = Section::default();
    for child in node.children().filter(Node::is_element) {
        match child.tag_name().name() {
            "name" => section.heading = words(child),
            "p" if !words(child).is_empty() => {
                section.blocks.push(Block::Paragraph(words(child)));
            }
            kind @ ("ul" | "ol") => {
                let items = child.children().filter(|n| n.has_tag_name("li"));
                let items: Vec<_> = items.map(words).filter(|t| !t.is_empty()).collect();
                if !items.is_empty() {
                    let ordered = kind == "ol";
                    section.blocks.push(Block::List { ordered, items });
                }
            }
            _ => {}
        }
    }
    section
}

/// Paragraphs with empty lines between them.
fn plain(text: &str) -> Section {
    let mut section = Section::default();
    let mut paragraph = String::new();
    for line in text.lines().chain([""]) {
        if !line.trim().is_empty() {
            paragraph.push_str(line);
            paragraph.push('\n');
        } else if !paragraph.is_empty() {
            let done = std::mem::take(&mut paragraph);
            section
                .blocks
                .push(Block::Paragraph(done.trim().to_owned()));
        }
    }
    section
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fixtures_read_as_in_the_qt_frontend() {
        let xml = include_str!("../../frontends/kde/tests/testdata/eula-agreement.xml");
        let sections = read(xml).unwrap();
        assert_eq!(sections.len(), 2);
        assert_eq!(sections[0].heading, "Use of this system");
        assert_eq!(sections[0].blocks.len(), 3);
        let list = &sections[1].blocks[1];
        assert!(matches!(list, Block::List { ordered: true, items } if items.len() == 2));

        let text = include_str!("../../frontends/kde/tests/testdata/eula-plain.txt");
        let plain = read(text).unwrap();
        assert_eq!(plain.len(), 1);
        assert!(!plain[0].blocks.is_empty());
    }

    #[test]
    fn what_is_no_agreement_cannot_be_read() {
        assert_eq!(read("<component/>"), None);
        assert_eq!(read("<component"), None);
    }
}
