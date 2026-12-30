//! The window: the strip at the top, the page, and the buttons under it.

use bootc_shared::readiness;
use rune_plasma::rune::edit::{Key, KeyEvent};
use rune_plasma::rune::{CubicBezier, Curve, Easing, Edge, El, Transition, col, el, row};
use rune_plasma::{
    App, Build, Button, Event, Style, SystemLook, mnemonic, page_header, units, window,
};

use crate::i18n::{key, tr, trf};
use crate::installer::Installer;
use crate::pages;
use crate::steps::{Slide, Step};

pub const ID: &str = "org.tunaos.InstallerKde";
pub const SIZE: (f32, f32) = (900.0, 648.0);
pub const LEAST: (f32, f32) = (612.0, 468.0);

impl App for Installer {
    fn look(&self, system: SystemLook) -> SystemLook {
        match self.pictured {
            // The pictures of the Qt frontend are light.
            true => SystemLook {
                dark: false,
                accent: None,
                ..system
            },
            false => system,
        }
    }

    fn key(&mut self, pressed: &KeyEvent, ev: &mut Event<'_>) -> bool {
        if self.install.asking || self.install.qr_open {
            return false;
        }
        match pressed.key {
            Key::Left if pressed.mods.alt && self.has_back() => self.back(ev),
            Key::Right if pressed.mods.alt => {
                let may = self.has_next() && self.may_leave();
                // These two install and close.
                if may && !matches!(self.step, Step::Confirm | Step::Done) {
                    self.next(ev);
                }
            }
            _ => return mnemonic(self, pressed, ev),
        }
        true
    }

    fn poll(&mut self) -> bool {
        if !self.pictured {
            readiness::stamp_first_frame(ID, self.step.id());
        }
        false
    }

    /// An install must end before the window can close.
    fn may_close(&mut self, _: &mut Event<'_>) -> bool {
        if self.install.running {
            self.install.asking = true;
        }
        !self.install.running
    }

    fn view(&self, b: &mut Build<'_, Self>) -> El {
        let root = window(b);
        let (at, count) = self.counted();
        let (at, count) = (at.to_string(), count.to_string());
        let small = trf("Step %1 of %2 · %3", &[&at, &count, &self.step.name()]);
        let title = match self.step {
            Step::Confirm => self.text("confirm_title"),
            step => step.name(),
        };
        let title = (!self.step.is_hero()).then_some(title.as_str());
        let header = page_header(b, &small, title);
        let page = el()
            .key(format!("page-{}", self.step.id()))
            .w_full()
            .h_full()
            .padding(units::GRID_UNIT)
            .child(pages::build(self, b));
        let slide = |edge| {
            let other = if edge == Edge::Trailing {
                Edge::Leading
            } else {
                Edge::Trailing
            };
            Transition::asymmetric(Transition::move_edge(edge), Transition::move_edge(other))
        };
        let page = match self.slide {
            Slide::None => page.transition(Transition::none()),
            Slide::Right => page.transition(slide(Edge::Trailing)),
            Slide::Left => page.transition(slide(Edge::Leading)),
        };
        let easing = CubicBezier::new(0.16, 1.0, 0.3, 1.0);
        let motion = Curve::tween(0.4, Easing::CubicBezier(easing));
        let page = page.transition_motion(motion, motion);
        let pages = col()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .clip_rounded(0.0)
            .child(page);
        let footer = footer(self, b);
        root.child(header).child(pages).child(footer)
    }
}

fn footer(app: &Installer, b: &mut Build<'_, Installer>) -> El {
    let s = Style::of(&b.look);
    let mut line = row().w_full().padding(units::GRID_UNIT).items_center();
    if app.has_back() {
        let back = Button::new("back", key(&tr("Back"), 'b'))
            .icon("arrow-left-symbolic")
            .shortcut("Alt+Left")
            .on_press(|app: &mut Installer, ev| app.back(ev));
        line = line.child(back.build(b));
    }
    // As tall as its buttons, so that a page without any gets the room.
    line = line.child(el().grow(1.0));
    if !app.has_next() {
        return line;
    }
    let next = match app.step {
        Step::Confirm => {
            let button = Button::new("next", key(&app.text("confirm_button"), 'i'))
                .icon("install-symbolic")
                .on_press(|app: &mut Installer, ev| {
                    if !app.held {
                        app.start_install(ev);
                    }
                });
            match app.keeps_data() {
                true => button,
                false => button.text_color(s.negative),
            }
        }
        Step::Done => {
            let letter = if app.install.succeeded() { 'l' } else { 'c' };
            Button::new("next", key(&tr("Close"), letter))
                .icon("window-close-symbolic")
                .on_press(|_: &mut Installer, ev| ev.close())
        }
        _ => Button::new("next", key(&tr("Next"), 'n'))
            .icon_after("arrow-right-symbolic")
            .shortcut("Alt+Right")
            .on_press(|app: &mut Installer, ev| app.next(ev)),
    };
    line.child(next.enabled(app.may_leave()).build(b))
}
