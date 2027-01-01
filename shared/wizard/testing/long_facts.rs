//! The facts of the question before the install, at their longest: names that are whole
//! sentences, and values with no space to break at. Each frontend on Rune runs this.

use bootc_wizard::preview;
use bootc_wizard::screen::{Block, Fact, Screen};
use bootc_wizard::wizard::{Desktop, Wizard};

use super::{Installer, Tester, add_icons};

/// Wider than this is past the card: no dialog of the six is.
const CARD: f32 = 640.0;

fn facts(screen: &Screen) -> Vec<Fact> {
    let all = screen.all_blocks().into_iter();
    all.filter_map(|block| match block {
        Block::Summary(facts) => Some(facts.clone()),
        _ => None,
    })
    .flatten()
    .collect()
}

#[test]
fn long_facts_are_shown_whole() {
    add_icons();
    let wizard = preview::open("account", Desktop::default()).unwrap();
    // So tall that no row is below the scroll.
    let mut t = Tester::new(Installer(wizard), (860.0, 2000.0));
    t.click("next");
    t.act(|app, _| preview::long_facts(&mut app.0));
    t.click("details");
    let screen = Wizard::dialog(&t.app().0).expect("the question is asked");
    let facts = facts(&screen);
    assert!(facts.iter().any(|f| f.value.is_empty()), "no plan");
    let elements = t.runtime().elements().to_vec();
    // The last one drawn is that of the dialog, which is above the page.
    let drawn = |words: &str| {
        let mut all = elements.iter().filter(|e| e.text.as_deref() == Some(words));
        all.next_back()
            .unwrap_or_else(|| panic!("{words} is not drawn"))
            .rect
    };
    let mut wrong = Vec::new();
    for Fact { name, value, .. } in &facts {
        let [name_x, name_y, name_wide, name_high] = drawn(name);
        if name.len() > 70 && (name_high < 24.0 || name_wide > CARD) {
            wrong.push(format!("{name}: {name_wide} wide, {name_high} high"));
        }
        if value.is_empty() {
            // A sentence has the row to itself.
            if name.len() > 70 && name_wide < 250.0 {
                wrong.push(format!("{name}: only {name_wide} wide, with no value"));
            }
            continue;
        }
        if !t.reads(value) {
            wrong.push(format!("{name}: a screen reader does not read {value}"));
        }
        let [x, y, wide, high] = drawn(value);
        let beside = x + 0.5 >= name_x + name_wide;
        let below = y + 0.5 >= name_y + name_high;
        if !(beside || below) {
            wrong.push(format!("{name}: {value} is drawn over it"));
        }
        // Room for a word or two, and rows that a window still holds.
        if value.len() > 20 && (wide < 150.0 || wide > CARD || high > 140.0) {
            wrong.push(format!("{name}: {value} is {wide} wide, {high} high"));
        }
        // A digest fits on no line.
        if value.len() > 60 && !value.contains(' ') && high < 30.0 {
            wrong.push(format!("{name}: {value} is cut off on one line"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
