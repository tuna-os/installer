//! That every page can be drawn and used. What the pages do is tested in `shared/wizard`.

use adw::icon;
use adw::rune::edit::Key;
use adw::testing::Tester;
use bootc_wizard::preview;
use bootc_wizard::screen::Block;
use bootc_wizard::wizard::{Desktop, Page, Wizard};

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
        let asks = wizard
            .dialog()
            .is_some_and(|dialog| dialog.blocks.is_empty());
        let screen = wizard.dialog().unwrap_or_else(|| wizard.screen());
        assert!(t.reads(&screen.title), "{name}: {}", screen.title);
        assert!(t.reads(&screen.line), "{name}: {}", screen.line);
        for button in screen.all_buttons() {
            let key = match button.id {
                // It is the arrow of the header bar.
                "back" => continue,
                id if asks => format!("response-{id}"),
                id => id.into(),
            };
            assert!(t.has(&key), "{name} has no {key}");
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
    t.click("search-language-entry");
    t.press(Key::Enter);
    assert_eq!(page(&t), Page::Keyboard);
    t.click("search-keyboard-entry");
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
        t.click(&format!("{field}-entry"));
        t.type_text("correct horse");
    }
    t.press(Key::Enter);
    assert_eq!(page(&t), Page::Account, "a field lets Enter go on");
    t.click("fullname-entry");
    t.type_text("Jo Fisher");
    for field in ["password", "password-again"] {
        t.click(&format!("{field}-entry"));
        t.type_text("correct horse");
    }
    t.click("next");
    assert_eq!(page(&t), Page::Confirm);
    t.press(Key::Enter);
    assert_eq!(page(&t), Page::Confirm, "Enter doesn't install");
    t.act(|_, ev| ev.tx.scroll_into_view("details"));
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
    t.click("response-erase");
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
    t.click("response-dialog-back");
    assert_eq!(page(&t), Page::Progress);
}

#[test]
fn what_does_not_fit_scrolls_under_a_faded_edge() {
    let mut t = open("confirm");
    let offset = |t: &mut Tester<Installer>| t.runtime().scroll_offset_f64("body-confirm");
    assert_eq!(offset(&mut t).map(|at| at.1), Some(0.0));
    t.act(|_, ev| ev.tx.scroll_into_view("fact-Time zone"));
    assert!(offset(&mut t).unwrap().1 > 0.0, "the last row is below");
}
