//! That every page can be drawn and used. What the pages do is tested in `shared/wizard`.

use adw::icon;
use adw::rune::edit::Key;
use adw::rune::render::unpack_fade;
use adw::testing::Tester;
use bootc_wizard::preview;
use bootc_wizard::screen::Block;
use bootc_wizard::wizard::{Desktop, Page, Wizard};

#[path = "../../shared/wizard/testing/keyboard_walk.rs"]
mod keyboard_walk;

use crate::draw::{Installer, ask};

#[path = "../../shared/wizard/testing/long_facts.rs"]
mod long_facts;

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
        // What is in details is drawn once they are open.
        t.act(|app, _| app.0.toggle("details", true));
        let wizard = &t.app().0;
        let asks = wizard
            .dialog()
            .is_some_and(|dialog| dialog.blocks.is_empty());
        let taps = !wizard.var_possible();
        let screen = wizard.dialog().unwrap_or_else(|| wizard.screen());
        assert!(t.reads(&screen.title), "{name}: {}", screen.title);
        assert!(t.reads(&screen.line), "{name}: {}", screen.line);
        for button in screen.all_buttons() {
            let key = match button.id {
                // It is the arrow of the header bar.
                "back" => continue,
                // A tap on a disk goes on.
                "next" if screen.id == "disk" && taps => continue,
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
    assert_eq!(page(&t), Page::Disk, "it is too small");
    t.click("disk-/dev/nvme0n1");
    assert_ne!(page(&t), Page::Disk, "a tap on a disk goes on");
    t.click("existing-erase");
    t.click("next");
    t.click("fullname-entry");
    t.type_text("Jo Fisher");
    for field in ["password", "password-again"] {
        t.click(&format!("{field}-entry"));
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
    t.act(|_, ev| ev.tx.scroll_into_view("details"));
    t.click("details");
    assert!(t.reads("S6Z1NJ0W123456"));
    t.press(Key::Escape);
    assert!(t.app().0.dialog().is_none());
    t.click("next");
    t.click("erase");
    assert_eq!(page(&t), Page::Passphrase);
    for field in ["passphrase", "passphrase-again"] {
        t.click(&format!("{field}-entry"));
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
    t.click("response-dialog-back");
    assert_eq!(page(&t), Page::Progress);
}

/// Where the element with this key is: x, y, width and height.
fn rect(t: &mut Tester<Installer>, key: &str) -> [f32; 4] {
    let all = t.runtime().elements();
    let one = all.iter().find(|e| e.key.as_deref() == Some(key));
    one.unwrap_or_else(|| panic!("no {key}")).rect
}

/// Whether what is drawn in the scroll area with this key fades at its bottom edge.
fn fades(t: &mut Tester<Installer>, key: &str) -> bool {
    let [x, y, w, h] = rect(t, key);
    let drawn = t.runtime().instances.iter();
    drawn
        .filter(|one| {
            let [left, top, ..] = one.rect;
            left >= x && left < x + w && top >= y && top < y + h
        })
        .any(|one| unpack_fade(one.fade).0[3] > 0.0)
}

#[test]
fn what_does_not_fit_scrolls_under_a_faded_edge() {
    let mut t = open("timezone");
    let offset = |t: &mut Tester<Installer>| t.runtime().scroll_offset_f64("body-timezone");
    assert_eq!(offset(&mut t).map(|at| at.1), Some(0.0));
    assert!(fades(&mut t, "body-timezone"), "there is more below");
    t.act(|_, ev| ev.tx.scroll_into_view("timezone-UTC"));
    assert!(offset(&mut t).unwrap().1 > 0.0, "the last row is below");
}

#[test]
fn a_long_log_fades_where_it_is_cut() {
    add_icons();
    let wizard = preview::open("failed-log", Desktop::default()).unwrap();
    // So high that the page does not scroll, which leaves only the log's own fade.
    let mut t = Tester::new(Installer(wizard), (860.0, 1000.0));
    rect(&mut t, "body-done");
    let page = t.runtime().scroll_max_f64("body-done");
    assert_eq!(page.map_or(0.0, |at| at.1), 0.0);
    let offset = |t: &mut Tester<Installer>| t.runtime().scroll_offset_f64("log").unwrap().1;
    assert!(offset(&mut t) > 0.0, "the log is longer than its box");
    let [x, y, w, h] = rect(&mut t, "log");
    t.runtime().wheel(x + w / 2.0, y + h / 2.0, 10_000.0);
    t.settle();
    assert_eq!(offset(&mut t), 0.0);
    assert!(fades(&mut t, "log"), "there is more below");
}

#[test]
fn the_chosen_row_stops_clear_of_the_fade() {
    for (name, row) in [
        ("language", "language-en_US.UTF-8"),
        ("keyboard", "keyboard-us"),
        ("timezone", "timezone-Europe/London"),
    ] {
        let mut t = open(name);
        // What `--page` does with the wizard's request.
        t.act(|app, ev| ask(app, ev, |_| {}));
        let body = rect(&mut t, &format!("body-{name}"));
        let row = rect(&mut t, row);
        let end = body[1] + body[3];
        assert!(row[1] >= body[1], "{name}: {row:?} in {body:?}");
        assert!(row[1] + row[3] <= end - 32.0, "{name}: {row:?} in {body:?}");
    }
}

#[test]
fn a_tap_on_a_disk_stays_where_a_second_disk_can_be_picked() {
    let mut t = open("welcome");
    // The command, which takes a disk for /var, on a system that is not composefs.
    t.act(|app, _| {
        app.0.system.daemon = false;
        let composefs = "composeFsBackend".into();
        app.0.system.recipe.insert(composefs, false.into());
    });
    for _ in 0..8 {
        if page(&t) == Page::Disk {
            break;
        }
        if page(&t) == Page::Language {
            t.click("language-de_DE.UTF-8");
        }
        t.click("next");
    }
    assert_eq!(page(&t), Page::Disk);
    assert!(!t.has("var-disk"), "no system disk is chosen");
    t.click("disk-/dev/nvme0n1");
    assert_eq!(page(&t), Page::Disk, "the second disk is still to be seen");
    assert!(t.has("var-disk"), "the switch");
    assert!(t.has("next"), "the way on");
    t.click("next");
    assert_ne!(page(&t), Page::Disk);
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

#[test]
fn the_phone_dialog_shows_its_whole_close_button_in_a_small_window() {
    add_icons();
    let wizard = preview::open("phone", Desktop::default()).unwrap();
    let mut t = Tester::new(Installer(wizard), (640.0, 480.0));
    let [_, top, _, room] = rect(&mut t, "dialog-content");
    let [_, y, _, h] = rect(&mut t, "dialog-back");
    assert!(
        h > 0.0 && y >= top && y + h <= top + room,
        "Close is cut off: {y}+{h} in {top}+{room}"
    );
}

#[test]
fn long_credits_scroll_and_go_back() {
    let mut t = open("credits");
    let max = t.runtime().scroll_max_f64("text").expect("it scrolls").1;
    assert!(max > 0.0, "there are more people than fit");
    let [_, y, _, h] = rect(&mut t, "dialog-back");
    assert!(h > 0.0 && y + h <= 660.0, "Back is in the window: {y} {h}");
    let [x, y, w, h] = rect(&mut t, "text");
    t.runtime().wheel(x + w / 2.0, y + h / 2.0, -10_000.0);
    t.settle();
    let mut offset = t.runtime().scroll_offset_f64("text").unwrap().1;
    if offset == 0.0 {
        t.runtime().wheel(x + w / 2.0, y + h / 2.0, 10_000.0);
        t.settle();
        offset = t.runtime().scroll_offset_f64("text").unwrap().1;
    }
    assert!(offset > 0.0, "the wheel moves it");
    t.click("dialog-back");
    assert!(t.app().0.dialog().is_none());
}

#[test]
fn a_small_window_shows_several_rows_of_a_long_list() {
    add_icons();
    for name in ["language", "keyboard", "timezone"] {
        let wizard = preview::open(name, Desktop::default()).unwrap();
        let mut t = Tester::new(Installer(wizard), (640.0, 480.0));
        // What `--page` does with the wizard's request.
        t.act(|app, ev| ask(app, ev, |_| {}));
        let body = rect(&mut t, &format!("body-{name}"));
        let screen = t.app().0.screen();
        let choices = screen.blocks.iter().find_map(|block| match block {
            Block::List { choices, .. } => Some(choices),
            _ => None,
        });
        let choices = choices.unwrap();
        let elements = t.runtime().elements();
        let full = choices.rows.iter().filter(|row| {
            let key = format!("{}-{}", choices.id, row.id);
            let one = elements.iter().find(|e| e.key.as_deref() == Some(&key));
            one.is_some_and(|e| {
                let [_, y, _, h] = e.rect;
                y >= body[1] && y + h <= body[1] + body[3]
            })
        });
        let full = full.count();
        assert!(full >= 3, "{name}: {full} full rows in {body:?}");
        assert!(t.reads(&screen.title), "{name}: {}", screen.title);
        assert!(t.reads(&screen.line), "{name}: {}", screen.line);
    }
}

#[test]
fn a_list_is_one_tab_stop_and_the_arrows_move_in_it() {
    // A long list, and one of the disks.
    for (name, list) in [("keyboard", "keyboard"), ("disk", "disk")] {
        let mut t = open(name);
        let screen = t.app().0.screen();
        let choices = screen
            .all_blocks()
            .into_iter()
            .find_map(|block| match block {
                Block::Choices(choices) | Block::List { choices, .. } if choices.id == list => {
                    Some(choices.clone())
                }
                _ => None,
            });
        let choices = choices.unwrap();
        let rows = choices.rows.iter().filter(|row| row.enabled);
        let keys: Vec<_> = rows.map(|row| format!("{list}-{}", row.id)).collect();
        assert!(keys.len() > 1, "{name}: {keys:?}");
        let mut stops = Vec::new();
        for _ in 0..30 {
            t.press(Key::Tab);
            let at = t.runtime().focused_key().unwrap_or_default();
            if keys.contains(&at) && !stops.contains(&at) {
                stops.push(at);
            }
        }
        assert_eq!(stops.len(), 1, "{name}: {stops:?}");
        // Tab comes in at the row that is picked.
        if let Some(current) = &choices.current {
            assert_eq!(stops[0], format!("{list}-{current}"), "{name}");
        }
        for _ in 0..30 {
            if t.runtime().focused_key().as_ref() == Some(&stops[0]) {
                break;
            }
            t.press(Key::Tab);
        }
        let from = keys.iter().position(|key| *key == stops[0]).unwrap();
        let (there, back, to) = match from + 1 < keys.len() {
            true => (Key::Down, Key::Up, from + 1),
            false => (Key::Up, Key::Down, from - 1),
        };
        t.press(there);
        assert_eq!(
            t.runtime().focused_key().as_ref(),
            Some(&keys[to]),
            "{name}"
        );
        t.press(back);
        assert_eq!(
            t.runtime().focused_key().as_ref(),
            Some(&keys[from]),
            "{name}"
        );
    }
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

/// What is picked on arrows alone would take the focus to a field, or drop what was typed.
#[test]
fn the_arrows_pass_the_radio_rows_and_space_picks_one() {
    // Every radio list. A pick in the first two moves the focus to a field.
    for (name, list) in [
        ("encryption", "encryption"),
        ("image", "image"),
        ("var-disk", "disk"),
        ("var-disk", "var-target"),
        ("wipe-or-free", "existing"),
        ("confirm-source", "source"),
    ] {
        let mut t = open(name);
        let choices = |t: &Tester<Installer>| {
            let wizard = &t.app().0;
            let screen = wizard.dialog().unwrap_or_else(|| wizard.screen());
            let found = screen
                .all_blocks()
                .into_iter()
                .find_map(|block| match block {
                    Block::Choices(choices) if choices.id == list => Some(choices.clone()),
                    _ => None,
                });
            found.unwrap_or_else(|| panic!("{name} has no list {list}"))
        };
        let before = choices(&t);
        let rows = before.rows.iter().filter(|row| row.enabled);
        let ids: Vec<_> = rows.map(|row| row.id.clone()).collect();
        let keys: Vec<_> = ids.iter().map(|id| format!("{list}-{id}")).collect();
        assert!(keys.len() > 1, "{name}: {keys:?}");
        let focused = |t: &mut Tester<Installer>| t.runtime().focused_key().unwrap_or_default();
        for _ in 0..30 {
            if keys.contains(&focused(&mut t)) {
                break;
            }
            t.press(Key::Tab);
        }
        let at = focused(&mut t);
        let from = keys.iter().position(|key| *key == at);
        let from = from.unwrap_or_else(|| panic!("{name}: Tab does not reach {list}"));
        // All the way round, and back.
        for (key, step) in [(Key::Down, 1), (Key::Up, keys.len() - 1)] {
            let mut to = from;
            for _ in 0..keys.len() {
                to = (to + step) % keys.len();
                t.press(key.clone());
                assert_eq!(focused(&mut t), keys[to], "{name}: {key:?}");
                assert_eq!(choices(&t).current, before.current, "{name}: {key:?}");
            }
        }
        let other = (0..keys.len()).find(|i| before.current.as_ref() != Some(&ids[*i]));
        let other = other.unwrap();
        for _ in 0..(other + keys.len() - from) % keys.len() {
            t.press(Key::Down);
        }
        t.press(Key::Text(" ".into()));
        assert_eq!(choices(&t).current.as_ref(), Some(&ids[other]), "{name}");
    }
}
