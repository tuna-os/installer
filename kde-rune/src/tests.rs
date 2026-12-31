//! That every page can be drawn and used. What the pages do is tested in `shared/wizard`.

use bootc_wizard::preview;
use bootc_wizard::screen::Block;
use bootc_wizard::wizard::{Desktop, Page, Wizard};
use rune_plasma::rune::edit::Key;
use rune_plasma::testing::Tester;
use rune_plasma::{center_row, icon};

use crate::draw::Installer;

fn add_icons() {
    icon::add(bootc_wizard::icon::Icon::built_in());
}

fn open(page: &str) -> Tester<Installer> {
    add_icons();
    let wizard = preview::open(page, Desktop::default()).unwrap();
    Tester::new(Installer(wizard), (860.0, 660.0))
}

fn page(t: &Tester<Installer>) -> Page {
    t.app().0.page
}

#[test]
fn every_page_is_drawn_with_all_that_is_on_it() {
    for name in preview::NAMES {
        let mut t = open(name);
        let wizard = &t.app().0;
        let screen = wizard.dialog().unwrap_or_else(|| wizard.screen());
        assert!(t.reads(&screen.title), "{name}: {}", screen.title);
        assert!(t.reads(&screen.line), "{name}: {}", screen.line);
        for button in screen.all_buttons() {
            assert!(t.has(button.id), "{name} has no {}", button.id);
        }
        for block in screen.all_blocks() {
            match block {
                // It has only the rows that are seen.
                Block::List { choices, .. } => {
                    for row in &choices.rows {
                        t.act(|_, ev| center_row(ev, choices.id, &row.id));
                        assert!(t.has(&format!("{}-{}", choices.id, row.id)), "{name}");
                    }
                }
                Block::Choices(choices) => {
                    let key = |id: &str| format!("{}-{id}", choices.id);
                    assert!(
                        choices.rows.iter().all(|row| t.has(&key(&row.id))),
                        "{name}"
                    );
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
    for field in ["passphrase", "passphrase-again"] {
        t.click(field);
        t.type_text("correct horse");
    }
    t.press(Key::Enter);
    assert_eq!(page(&t), Page::Account, "a field lets Enter go on");
    t.click("fullname");
    t.type_text("Jo Fisher");
    for field in ["password", "password-again"] {
        t.click(field);
        t.type_text("correct horse");
    }
    t.click("next");
    assert_eq!(page(&t), Page::Confirm);
    t.press(Key::Enter);
    assert_eq!(page(&t), Page::Confirm, "Enter doesn't install");
    t.click("details");
    assert!(t.reads("S6Z1NJ0W123456"));
    t.click("install");
    t.press(Key::Enter);
    assert_eq!(
        page(&t),
        Page::Confirm,
        "the button that has the focus is the safe one"
    );
    t.click("install");
    t.press(Key::Escape);
    assert!(t.app().0.dialog().is_none());
    t.click("install");
    t.click("erase");
    assert_eq!(page(&t), Page::Recovery);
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
    assert!(h > 100.0 && y >= 0.0 && y + h <= 660.0, "{y} {h}");
    let [_, y, _, h] = place(&mut t, "dialog-back");
    assert!(h > 0.0 && y + h <= 660.0, "Back is in the window: {y} {h}");
    t.click("dialog-back");
    assert!(t.app().0.dialog().is_none());
}
