//! That every page can be drawn and used. What the pages do is tested in `shared/wizard`.

use bootc_wizard::preview;
use bootc_wizard::screen::Block;
use bootc_wizard::wizard::{Desktop, Page, Wizard};
use rune_libcosmic::rune::edit::Key;
use rune_libcosmic::rune_desktop::icon;
use rune_libcosmic::rune_desktop::testing::Tester;

use crate::draw::{Installer, add_icons};

fn open(page: &str) -> Tester<Installer> {
    add_icons();
    let wizard = preview::open(page, Desktop::default()).unwrap();
    Tester::new(Installer(wizard), (900.0, 680.0))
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
                Block::Choices(choices) | Block::List { choices, .. } => {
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
    assert!(h > 100.0 && y >= 0.0 && y + h <= 680.0, "{y} {h}");
    let [_, y, _, h] = place(&mut t, "dialog-back");
    assert!(h > 0.0 && y + h <= 680.0, "Back is in the window: {y} {h}");
    t.click("dialog-back");
    assert!(t.app().0.dialog().is_none());
}

/// The strength line splits the fields into two blocks. The rows must not show it.
#[test]
fn the_computer_name_stands_as_the_other_fields_do() {
    let mut t = open("account");
    let place = |t: &mut Tester<Installer>, id: &str| {
        let all = t.runtime().elements();
        let one = all.iter().find(|e| e.key.as_deref() == Some(id));
        let rect = one.unwrap_or_else(|| panic!("no {id}")).rect;
        (rect[0], rect[2])
    };
    for typed in ["", "correct horse"] {
        t.act(|app, _| app.0.write("password", typed));
        let (name, computer) = (place(&mut t, "username"), place(&mut t, "hostname"));
        assert_eq!(computer, name, "{typed:?}");
    }
}

/// The strength line appears while one types. The head must not change its size then.
#[test]
fn the_head_keeps_its_size_as_a_secret_is_typed() {
    for (name, field) in [("account", "password"), ("passphrase", "passphrase")] {
        let mut t = open(name);
        let mut large = |typed: &str| {
            t.act(|app, _| app.0.write(field, typed));
            let all = t.runtime().elements();
            all.iter().any(|e| e.rect[2..] == [96.0, 96.0])
        };
        let short = large("abcdefg");
        assert_eq!(large("abcdefgh"), short, "{name}");
    }
}
