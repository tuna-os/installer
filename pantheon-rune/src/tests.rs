//! That every page can be drawn and used. What the pages do is tested in `shared/wizard`.

use bootc_wizard::preview;
use bootc_wizard::screen::{Block, Choices};
use bootc_wizard::wizard::{Desktop, Page, Wizard};
use rune_pantheon::icon;
use rune_pantheon::rune::edit::Key;
use rune_pantheon::testing::Tester;

#[path = "../../shared/wizard/testing/long_facts.rs"]
mod long_facts;

#[path = "../../shared/wizard/testing/keyboard_walk.rs"]
mod keyboard_walk;

use crate::draw::{Installer, add_icons};

fn open(page: &str) -> Tester<Installer> {
    add_icons();
    let wizard = preview::open(page, Desktop::default()).unwrap();
    Tester::new(Installer(wizard), (860.0, 640.0))
}

fn key(choices: &Choices, row: &str) -> String {
    format!("{}-{row}", choices.id)
}

fn page(t: &Tester<Installer>) -> Page {
    t.app().0.page
}

#[test]
fn every_page_is_drawn_with_all_that_is_on_it() {
    for name in preview::NAMES {
        let mut t = open(name);
        // What is in details is drawn once they are open.
        t.act(|app, _| app.0.toggle("details", true));
        let wizard = &t.app().0;
        let screen = wizard.dialog().unwrap_or_else(|| wizard.screen());
        assert!(t.reads(&screen.title), "{name}: {}", screen.title);
        assert!(t.reads(&screen.line), "{name}: {}", screen.line);
        for button in screen.all_buttons() {
            assert!(t.has(button.id), "{name} has no {}", button.id);
        }
        for block in screen.all_blocks() {
            match block {
                Block::Choices(choices) => {
                    let mut keys = choices.rows.iter().map(|row| key(choices, &row.id));
                    assert!(keys.all(|key| t.has(&key)), "{name}");
                }
                // Only the rows that are seen are there, and the picked one is.
                Block::List { search, choices } => {
                    let current = choices.current.as_ref().expect(name);
                    assert!(t.has(search.id) && t.has(&key(choices, current)), "{name}");
                }
                Block::Fields(fields) => assert!(fields.iter().all(|f| t.has(f.id)), "{name}"),
                Block::Switch(switch) => assert!(t.has(switch.id), "{name}"),
                Block::Notice(_, words) => assert!(t.reads(words), "{name}: {words}"),
                _ => {}
            }
        }
    }
}

#[test]
fn no_picture_is_missing() {
    add_icons();
    for icon in bootc_wizard::icon::Icon::all() {
        assert!(icon::lookup(&icon.own_name()).is_some(), "{icon:?}");
    }
}

#[test]
fn from_the_first_page_into_the_install() {
    let mut t = open("welcome");
    t.click("next");
    t.click("language-de_DE.UTF-8");
    t.click("search-language");
    t.press(Key::Enter);
    assert_eq!(page(&t), Page::Keyboard);
    t.click("search-keyboard");
    t.type_text("neo");
    t.click("keyboard-de+neo");
    t.click("next");
    t.click("next");
    t.click("disk-/dev/mmcblk0");
    t.click("next");
    assert_eq!(page(&t), Page::Disk, "it is too small");
    t.click("disk-/dev/nvme0n1");
    t.click("next");
    t.click("existing-erase");
    t.click("next");
    t.click("fullname");
    t.type_text("Jo Fisher");
    for field in ["password", "password-again"] {
        t.click(field);
        t.type_text("correct horse");
    }
    t.click("next");
    assert!(t.app().0.dialog().is_some(), "the install is asked about");
    t.press(Key::Enter);
    assert_eq!(page(&t), Page::Account, "Enter doesn't install");
    assert!(
        t.app().0.dialog().is_none(),
        "Enter keeps things as they are"
    );
    t.click("next");
    t.click("details");
    assert!(t.reads("S6Z1NJ0W123456"));
    t.press(Key::Escape);
    assert!(t.app().0.dialog().is_none());
    t.click("next");
    t.click("erase");
    assert_eq!(page(&t), Page::Passphrase);
    for field in ["passphrase", "passphrase-again"] {
        t.click(field);
        t.type_text("correct horse");
    }
    t.press(Key::Enter);
    assert_eq!(page(&t), Page::Recovery, "a field lets Enter go on");
    t.press(Key::Enter);
    assert_eq!(page(&t), Page::Recovery);
    t.click("key-saved");
    t.click("next");
    assert_eq!(page(&t), Page::Done);
}

#[test]
fn the_window_asks_before_it_closes() {
    let mut t = open("install");
    t.act(|app, _| assert!(!Wizard::may_close(&mut app.0)));
    t.click("dialog-back");
    assert_eq!(page(&t), Page::Progress);
}

/// Puts this slide on the progress page.
fn show_slide(t: &mut Tester<Installer>, title: &str, description: &str) {
    let slide = bootc_wizard::bootc_shared::tour::Slide {
        title: title.into(),
        description: description.into(),
        image: String::new(),
    };
    t.act(move |app, _| app.0.system.brand.slides = vec![slide]);
}

#[test]
fn a_slide_is_drawn_during_the_install() {
    let mut t = open("install");
    show_slide(&mut t, "Slide title", "Slide text");
    assert!(t.reads("Slide title"));
    assert!(t.reads("Slide text"));
}

#[test]
fn long_slide_text_is_not_cut_off() {
    let title = "A very long title of a slide ".repeat(5).trim().to_owned();
    let description = "A long sentence about the system that is being installed. "
        .repeat(4)
        .trim()
        .to_owned();
    let mut t = open("install");
    show_slide(&mut t, &title, &description);
    let elements = t.runtime().elements();
    for words in [&title, &description] {
        let mut drawn = elements
            .iter()
            .filter(|e| e.text.as_deref() == Some(words.as_str()))
            .peekable();
        assert!(drawn.peek().is_some(), "{words} is not drawn");
        for e in drawn {
            let [x, _, width, _] = e.rect;
            assert!(x >= 0.0 && x + width <= 860.0, "{:?}: {words}", e.rect);
        }
    }
}

#[test]
fn a_slide_draws_nothing_for_the_words_it_has_not() {
    let empty = |t: &mut Tester<Installer>| {
        let elements = t.runtime().elements();
        let empty = elements.iter().filter(|e| {
            e.text.as_deref() == Some("") || (e.role == "heading" && e.label.as_deref() == Some(""))
        });
        empty.count()
    };
    let mut t = open("install");
    let before = empty(&mut t);
    for (title, description) in [("", "Only a description"), ("Only a title", "")] {
        show_slide(&mut t, title, description);
        assert!(t.reads(title) || t.reads(description));
        assert_eq!(empty(&mut t), before, "{title}{description}");
    }
}

/// Where the element with this key is: x, y, width and height.
fn place(t: &mut Tester<Installer>, key: &str) -> [f32; 4] {
    let all = t.runtime().elements();
    let one = all.iter().find(|e| e.key.as_deref() == Some(key));
    one.unwrap_or_else(|| panic!("no {key}")).rect
}

#[test]
fn long_credits_scroll_and_go_back() {
    let mut t = open("credits");
    let max = t.runtime().scroll_max_f64("text").expect("it scrolls").1;
    assert!(max > 0.0, "there are more people than fit");
    let [_, y, _, h] = place(&mut t, "text");
    assert!(h > 100.0 && y >= 0.0 && y + h <= 640.0, "{y} {h}");
    let [_, y, _, h] = place(&mut t, "dialog-back");
    assert!(h > 0.0 && y + h <= 640.0, "Back is in the window: {y} {h}");
    t.click("dialog-back");
    assert!(t.app().0.dialog().is_none());
}

#[test]
fn from_the_first_page_to_the_last_with_the_keyboard() {
    keyboard_walk::run(
        "tests::from_the_first_page_to_the_last_with_the_keyboard",
        keyboard_walk::Toolkit {
            question: "dialog-back",
            arrows: true,
        },
    );
}

/// The credits scroll by themselves. A second scroll around them would cut their card off.
#[test]
fn the_credits_scroll_once() {
    add_icons();
    let wizard = preview::open("credits", Desktop::default()).unwrap();
    let mut t = Tester::new(Installer(wizard), (860.0, 660.0));
    let outer = t.runtime().scroll_max_f64("asked");
    assert!(outer.is_none_or(|max| max.1 == 0.0), "{outer:?}");
    let screen = Wizard::dialog(&t.app().0).expect("the credits are open");
    for button in &screen.buttons {
        let [_, top, _, tall] = place(&mut t, button.id);
        assert!(top + tall <= 660.0, "{}: at {top}", button.id);
    }
}

/// The kit's dialog does not scroll, and what does not fit is drawn over its buttons.
#[test]
fn a_tall_question_scrolls_above_its_buttons() {
    add_icons();
    let wizard = preview::open("account", Desktop::default()).unwrap();
    let mut t = Tester::new(Installer(wizard), (860.0, 640.0));
    t.click("next");
    t.act(|app, _| preview::long_facts(&mut app.0));
    t.click("details");
    let max = t.runtime().scroll_max_f64("asked").expect("it scrolls").1;
    assert!(max > 0.0, "there is more than fits");
    let [_, y, _, high] = place(&mut t, "asked");
    let screen = Wizard::dialog(&t.app().0).expect("the question is asked");
    for button in &screen.buttons {
        let [_, top, _, tall] = place(&mut t, button.id);
        assert!(
            y + high <= top && top + tall <= 640.0,
            "{}: at {top}, and the facts end at {}",
            button.id,
            y + high
        );
    }
}
