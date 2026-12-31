//! The agreement the medium brings.

use bootc_shared::eula::EULA_PATH;
use roxmltree::{Document, Node};

use crate::screen::Paragraph;

/// The agreement, if the medium has one. A file that isn't one is empty: there is nothing to
/// accept then, and no way on.
pub fn load() -> Option<Vec<Paragraph>> {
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
fn parse(xml: &str) -> Option<Vec<Paragraph>> {
    fn read(node: Node<'_, '_>, blocks: &mut Vec<Paragraph>) {
        for child in node.children() {
            match child.tag_name().name() {
                "p" => blocks.push(Paragraph::Text(text(child))),
                "ul" | "ol" => {
                    let items = child.children().filter(|n| n.has_tag_name("li"));
                    for (n, item) in items.enumerate() {
                        let mark = match child.tag_name().name() {
                            "ol" => format!("{}.", n + 1),
                            _ => "\u{2022}".into(),
                        };
                        blocks.push(Paragraph::Item(format!("{mark} {}", text(item))));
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
            blocks.push(Paragraph::Heading(text(name)));
        }
        read(section, &mut blocks);
    }
    Some(blocks)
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
            Paragraph::Heading("One".into()),
            Paragraph::Text("Some text".into()),
            Paragraph::Item("\u{2022} a".into()),
            Paragraph::Item("1. b".into()),
        ];
        assert_eq!(parse(xml), Some(want));
        assert_eq!(parse("<component/>"), None);
        assert_eq!(parse("no XML"), None);
        let entity = "<!DOCTYPE a [<!ENTITY b \"c\">]><agreement/>";
        assert_eq!(parse(entity), None);
    }
}
