//! That every page can be drawn and used. What the pages do is tested in `shared/wizard`.

use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;

use bootc_wizard::preview;
use bootc_wizard::screen::{Block, Step};
use bootc_wizard::wizard::{Desktop, Page, Wizard};
use bootc_wizard::xsettings::{HIGH_CONTRAST, theme_of, watch_theme};
use rune_xfce::icon;
use rune_xfce::rune::edit::Key;
use rune_xfce::rune::{Color, Env};
use rune_xfce::testing::Tester;

#[path = "../../shared/wizard/testing/long_facts.rs"]
mod long_facts;

#[path = "../../shared/wizard/testing/keyboard_walk.rs"]
mod keyboard_walk;

use crate::draw::{Installer, THEME, add_icons, trawl_shape};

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

/// The contrast of two opaque colours, as WCAG counts it.
fn contrast(a: Color, b: Color) -> f32 {
    let (a, b) = (a.luminance(), b.luminance());
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// The contrast with the trough of the progress bar of what is done: its fill and its edge.
fn bar_contrast(dark: bool) -> (f32, f32) {
    let mut t = open("install");
    t.runtime().env = Env::new(dark, 1.0);
    t.act(|_, _| {});
    let all = t.runtime().elements();
    let of = |key| {
        let one = all.iter().find(|e| e.key.as_deref() == Some(key));
        one.unwrap_or_else(|| panic!("no {key}"))
    };
    let (trough, done) = (of("progress"), of("progress-done"));
    let edge = done.border_color.expect("an edge");
    (
        contrast(done.fill, trough.fill),
        contrast(edge, trough.fill),
    )
}

/// The bar is 4 points high and the edge is half of it, so both must stand out.
#[test]
fn what_is_done_stands_out_from_the_trough_in_the_dark_theme() {
    let (fill, edge) = bar_contrast(true);
    assert!(fill >= 3.0 && edge >= 3.0, "fill {fill}, edge {edge}");
}

#[test]
fn what_is_done_stands_out_as_before_in_the_light_theme() {
    let (fill, edge) = bar_contrast(false);
    assert!(fill >= 2.79 && edge >= 4.68, "fill {fill}, edge {edge}");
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
            assert!(x >= 0.0 && x + width <= 800.0, "{:?}: {words}", e.rect);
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

fn settings_of(theme: &str) -> String {
    format!("<property name=\"ThemeName\" type=\"string\" value=\"{theme}\"/>")
}

/// The background of the window and the colour of a line on it.
fn colors(t: &mut Tester<Installer>) -> Vec<(Color, Option<Color>)> {
    let all = t.runtime().elements();
    all.iter().map(|e| (e.fill, e.border_color)).collect()
}

/// In high contrast the border of a notice is as strong as the text.
fn assert_faint_lines_are_strong(name: &str) {
    let mut seen = 0;
    for page in preview::NAMES {
        let mut t = open(page);
        for e in t.runtime().elements() {
            if matches!(e.role, "alert" | "status") {
                let border = e.border_color.expect("a notice has a border");
                assert_eq!(border.a, 1.0, "{name}: {page}");
                seen += 1;
            }
        }
    }
    assert!(seen > 0, "no notice in any page");
}

#[test]
fn an_open_window_follows_a_change_of_the_theme() {
    let file = std::env::temp_dir().join(format!("xsettings-{}.xml", std::process::id()));
    // A rename leaves no moment when the file is empty for the watcher to read.
    let write = |name| {
        let next = file.with_extension("new");
        std::fs::write(&next, settings_of(name)).unwrap();
        std::fs::rename(next, &file).unwrap();
    };
    write("Greybird");
    let (tx, rx) = std::sync::mpsc::channel();
    watch_theme(
        vec![file.clone()],
        Duration::from_millis(10),
        move |theme| {
            let _ = tx.send(theme);
        },
    );
    assert_eq!(rx.recv_timeout(Duration::from_secs(10)), Ok(0));
    let mut t = open("account");
    let light = colors(&mut t);
    let mut drawn = vec![light.clone()];
    for name in ["Adwaita-dark", "HighContrast", "HighContrastInverse"] {
        write(name);
        let theme = rx.recv_timeout(Duration::from_secs(10)).expect(name);
        assert_eq!(Some(theme), theme_of(&settings_of(name)), "{name}");
        t.act(move |_, _| THEME.store(theme, Relaxed));
        let now = colors(&mut t);
        assert!(!drawn.contains(&now), "{name} looks as before");
        drawn.push(now);
        if theme & HIGH_CONTRAST != 0 {
            assert_faint_lines_are_strong(name);
        }
    }
    write("Greybird");
    let theme = rx
        .recv_timeout(Duration::from_secs(10))
        .expect("light again");
    t.act(move |_, _| THEME.store(theme, Relaxed));
    assert_eq!(colors(&mut t), light);
    std::fs::remove_file(file).unwrap();
}

#[test]
fn the_lines_of_the_step_indicator_are_strong_only_in_high_contrast() {
    let step = Step { at: 1, of: 4 };
    let fg = Color::WHITE;
    let (line, knot) = (
        format!("{:?}", fg.alpha(0.25)),
        format!("{:?}", fg.alpha(0.35)),
    );
    let light = format!("{:?}", trawl_shape(800.0, step, fg, false));
    assert!(light.contains(&line) && light.contains(&knot), "light look");
    let strong = format!("{:?}", trawl_shape(800.0, step, fg, true));
    assert!(
        !strong.contains(&line),
        "the line is faint in high contrast"
    );
    assert!(!strong.contains(&knot), "a knot is faint in high contrast");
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

/// A value that has no space to break at, as an image reference has none.
#[test]
fn a_long_fact_wraps_inside_its_word() {
    add_icons();
    let mut wizard = preview::open("account", Desktop::default()).unwrap();
    let name = "a".repeat(60);
    wizard.write("hostname", &name);
    let mut t = Tester::new(Installer(wizard), (860.0, 660.0));
    t.click("next");
    t.click("details");
    let elements = t.runtime().elements();
    let mut drawn = elements
        .iter()
        .filter(|e| e.text.as_deref() == Some(name.as_str()));
    let [_, _, wide, high] = drawn.next_back().expect("the name is a fact").rect;
    assert!(
        high > 30.0,
        "cut off on one line, {wide} wide and {high} high"
    );
}
