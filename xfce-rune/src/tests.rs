//! That every page can be drawn and used. What the pages do is tested in `shared/wizard`.

use bootc_wizard::preview;
use bootc_wizard::screen::Block;
use bootc_wizard::wizard::{Desktop, Page, Wizard};
use rune_xfce::icon;
use rune_xfce::rune::edit::Key;
use rune_xfce::testing::Tester;

use crate::draw::{Installer, add_icons, names_dark_theme};

fn open(page: &str) -> Tester<Installer> {
    add_icons();
    let wizard = preview::open(page, Desktop::default()).unwrap();
    Tester::new(Installer(wizard), (800.0, 600.0))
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
fn a_tall_confirm_dialog_keeps_its_buttons_on_screen() {
    add_icons();
    let wizard = preview::open("confirm-erase", Desktop::default()).unwrap();
    // Low enough that the open details do not fit.
    let mut t = Tester::new(Installer(wizard), (800.0, 440.0));
    t.click("details");
    t.click("erase");
    assert_eq!(page(&t), Page::Passphrase);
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

#[test]
fn the_progress_bar_has_no_number_over_it() {
    let mut t = open("install");
    let bar = t.runtime().elements();
    let bar = bar.iter().find(|e| e.key.as_deref() == Some("progress"));
    assert_eq!(bar.map(|e| e.rect[3]), Some(4.0));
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
    assert!(h > 100.0 && y >= 0.0 && y + h <= 600.0, "{y} {h}");
    let [_, y, _, h] = place(&mut t, "dialog-back");
    assert!(h > 0.0 && y + h <= 600.0, "Back is in the window: {y} {h}");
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

#[test]
fn a_dark_theme_of_xfce_is_read_from_its_settings() {
    let of = |theme| format!("<property name=\"ThemeName\" type=\"string\" value=\"{theme}\"/>");
    assert_eq!(names_dark_theme(&of("Greybird-dark")), Some(true));
    assert_eq!(names_dark_theme(&of("Adwaita-Dark")), Some(true));
    assert_eq!(names_dark_theme(&of("Greybird")), Some(false));
    let unset = "<property name=\"ThemeName\" type=\"empty\"/>";
    assert_eq!(names_dark_theme(unset), None);
}
