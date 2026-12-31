//! The wizard's screens with the widgets of GNOME: a large picture over the title, boxed lists,
//! round buttons under the page, and dots for the pages in the header bar.

use adw::prelude::*;
use adw::rune::edit::{Key, KeyEvent};
use adw::rune::{Align, Color, El, OverscrollBehavior, ScrollSpec, Shape, canvas, col, row, text};
use adw::{Build, Raw, Style, icon};
use bootc_wizard::icon::Icon;
use bootc_wizard::screen::{
    self, Block, Choices, Code, Fact, Field, Kind, Paragraph as Words, Picture, Screen, Step,
    Switch as Setting, Tone,
};
use bootc_wizard::wizard::{Effect, Wizard};

/// The widest that text and lists get.
const WIDTH: f32 = 560.0;
const GAP: f32 = 12.0;
/// How high the edge is that fades while more is under it.
const FADE: f32 = 32.0;
/// The field to type in has another key than its row.
const FIELD: &str = "-entry";

pub struct Installer(pub Wizard);

/// Does something in the wizard and then what it asks for.
pub fn ask(app: &mut Installer, ev: &mut Event<'_>, job: impl FnOnce(&mut Wizard)) {
    job(&mut app.0);
    for effect in app.0.effects() {
        match effect {
            Effect::Blur => ev.tx.blur(),
            Effect::Focus(field) => ev.tx.focus(field + FIELD, true),
            Effect::Scroll(key) => ev.tx.scroll_into_view(key),
            Effect::Copy(text) => ev.tx.copy(text),
            Effect::CopySecret(text, stays) => {
                ev.tx.copy_secret(text, stays);
            }
            Effect::Close => ev.close(),
        }
    }
}

impl App for Installer {
    fn key(&mut self, key: &KeyEvent, ev: &mut Event<'_>) -> bool {
        let enter = key.key == Key::Enter;
        if enter {
            ask(self, ev, Wizard::enter);
        }
        enter
    }

    fn may_close(&mut self, _: &mut Event<'_>) -> bool {
        self.0.may_close()
    }

    fn view(&self, cx: &ViewCx) -> Window<Self> {
        let s = &cx.style;
        let window = Window::new(page(cx, &self.0.screen()));
        match self.0.dialog() {
            None => window,
            // With only words in it, it is a question.
            Some(over) if over.blocks.is_empty() => window.alert(Some(question(&over))),
            Some(over) => window.dialog(Some(panel(s, &over))),
        }
    }
}

/// What it holds in the middle of a page this high, or from the top where it is higher.
struct Middle(f32, Container<Installer>);

impl Widget<Installer> for Middle {
    fn build(self: Box<Self>, b: &mut Build<'_, Installer>) -> El {
        let place = col().w_full().min_h(self.0).justify_center();
        place.child(Box::new(self.1).build(b))
    }
}

/// What scrolls under the bars, with an edge that fades while something is hidden under it. The
/// page's own scroll has nothing that shows that there is more.
struct Faded(String, Box<dyn Widget<Installer>>);

impl Widget<Installer> for Faded {
    fn build(self: Box<Self>, b: &mut Build<'_, Installer>) -> El {
        let place = col().key(self.0).w_full().h_full();
        let place = place.scroll(ScrollSpec::default()).scroll_edge_fade(FADE);
        // What is scrolled into view stops clear of the fade.
        let place = place.scroll_margin(FADE);
        // It doesn't bounce past its ends, as the page's own scroll doesn't.
        let place = place.overscroll_behavior(OverscrollBehavior::None);
        place.child(self.1.build(b))
    }
}

/// Whether so much is on a page that its picture has to be small.
fn is_full(screen: &Screen) -> bool {
    screen.blocks.iter().any(|block| match block {
        Block::Fields(fields) => fields.len() > 3,
        Block::Summary(_) | Block::Key { .. } | Block::List { .. } => true,
        _ => false,
    })
}

fn page(cx: &ViewCx, screen: &Screen) -> Page<Installer> {
    let s = &cx.style;
    let is_list = |block: &Block| matches!(block, Block::List { .. });
    let long = screen.blocks.iter().any(is_list);
    let mut top = vbox(GAP).child(head(s, screen, is_full(screen)));
    let mut middle = vbox(18.0).margin(0.0, if long { 6.0 } else { 0.0 });
    let mut bottom = vbox(GAP).margin(0.0, 18.0);
    for block in &screen.blocks {
        match block {
            // Only the rows scroll. What is around them stays.
            Block::List { search, choices } => {
                top = top.child(find(search));
                middle = middle.child(match search.problem.is_empty() {
                    true => list(choices),
                    false => PreferencesGroup::new().placeholder(&search.problem),
                });
            }
            _ if long => bottom = bottom.child(draw(s, block)),
            _ => middle = middle.child(draw(s, block)),
        }
    }
    let buttons = screen.buttons.iter().filter(|button| button.id != "back");
    let buttons = buttons.map(|one| button(one).pill());
    bottom = bottom.child(hbox(GAP).centered().children(buttons));
    // The title is the place it is scrolled to, and is not shown.
    let title = format!("{} {}", screen.id, screen.title);
    let content = Clamp::new(middle).max_width(WIDTH);
    let body = format!("body-{}", screen.id);
    let page = if long {
        let content = Faded(body, Box::new(content));
        Page::content(title, content).top_bar(Clamp::new(top).max_width(WIDTH))
    } else {
        // In the middle, as far as there is room.
        let head = Clamp::new(top).max_width(WIDTH);
        let all = vbox(24.0).margin(0.0, 18.0).child(head).child(content);
        let all = Middle((cx.height - 130.0).max(0.0), all);
        Page::content(title, Faded(body, Box::new(all)))
    };
    let page = page.bottom_bar(Clamp::new(bottom).max_width(WIDTH));
    let page = page.title_widget(Raw(screen.step.map_or(row(), |step| dots(s, step))));
    match screen.buttons.iter().any(|button| button.id == "back") {
        true => page.back(|app: &mut Installer, ev| ask(app, ev, |w| w.press("back"))),
        false => page,
    }
}

fn head(s: &Style, screen: &Screen, small: bool) -> Raw {
    let size = if small { 48.0 } else { 96.0 };
    let words = |words: &str| text(words.to_owned()).wrap().align(Align::Center).w_full();
    let title = words(&screen.title).role("heading").font(s.title_1());
    let line = words(&screen.line).font(s.label(LabelStyle::Paragraph));
    let words = col().w_full().gap(6.0).child(title).child(line);
    let gap = if small { GAP } else { 24.0 };
    let head = col().w_full().items_center().gap(gap);
    Raw(head.child(picture(s, screen, size)).child(words))
}

fn picture(s: &Style, screen: &Screen, size: f32) -> El {
    let of = match &screen.picture {
        Picture::Logo(name, _) if icon::is_colorful(name) => return icon::any(name, size, s.fg),
        Picture::Logo(_, of) | Picture::Icon(of) => *of,
    };
    let color = match of {
        Icon::Success => s.success,
        Icon::Failure | Icon::Erase => s.destructive,
        Icon::Warning => s.warning,
        _ => s.accent,
    };
    icon::symbolic(&name(of), size, color)
}

/// The name of the icon in GNOME's theme, or of the one that is built in.
fn name(of: Icon) -> String {
    of.name("-symbolic", |name| icon::lookup(name).is_some())
}

fn button(of: &screen::Button) -> Button<Installer> {
    let id = of.id;
    let style = match of.kind {
        Kind::Plain => ButtonStyle::Regular,
        Kind::Suggested => ButtonStyle::Suggested,
        Kind::Destructive => ButtonStyle::Destructive,
    };
    let button = Button::new(id, &of.words)
        .style(style)
        .enabled(of.enabled)
        .on_press(move |app: &mut Installer, ev| ask(app, ev, |wizard| wizard.press(id)));
    match of.icon {
        Some(of) => button.with_icon(name(of)),
        None => button,
    }
}

fn question(screen: &Screen) -> AlertDialog<Installer> {
    let dialog =
        AlertDialog::new(&screen.title, &screen.line).on_response(|app: &mut Installer, id, ev| {
            ask(app, ev, |wizard| match id.as_str() {
                "close" => wizard.escape(),
                id => wizard.press(id),
            });
        });
    screen.buttons.iter().fold(dialog, |dialog, button| {
        let style = match button.kind {
            Kind::Plain => ResponseStyle::Default,
            Kind::Suggested => ResponseStyle::Suggested,
            Kind::Destructive => ResponseStyle::Destructive,
        };
        let dialog = dialog.response(button.id, &button.words, style);
        dialog.response_enabled(button.id, button.enabled)
    })
}

fn panel(s: &Style, screen: &Screen) -> Dialog<Installer> {
    let line = Label::new(&screen.line).centered();
    let content = vbox(18.0).margin(24.0, 12.0).child(line);
    let content = screen
        .blocks
        .iter()
        .fold(content, |all, one| all.child(draw(s, one)));
    let buttons = screen.buttons.iter().map(|one| button(one).pill());
    let content = content.child(hbox(GAP).centered().children(buttons));
    Dialog::new(&screen.title, content)
        .on_close(|app: &mut Installer, ev| ask(app, ev, Wizard::escape))
}

/// Dots for the pages, the one that is shown the widest (`AdwCarouselIndicatorDots`).
fn dots(s: &Style, step: Step) -> El {
    let dots = row()
        .items_center()
        .gap(6.0)
        .role("img")
        .label(step.words());
    (0..step.of).fold(dots, |dots, at| {
        let (width, color) = match at == step.at {
            true => (18.0, s.accent),
            false => (6.0, s.tint(if at < step.at { 0.45 } else { 0.2 })),
        };
        dots.child(row().size(width, 6.0).radius(3.0).fill(color))
    })
}

/// A part of a page.
fn draw(s: &Style, block: &Block) -> Container<Installer> {
    let all = vbox(GAP);
    match block {
        Block::Choices(choices) => all.child(list(choices)),
        Block::List { search, choices } => all.child(find(search)).child(list(choices)),
        Block::Fields(some) => fields(s, all, some),
        Block::Switch(setting) => all.child(switch(setting)),
        Block::Notice(tone, words) => all.child(notice(s, *tone, words)),
        Block::Summary(facts) => all.child(PreferencesGroup::new().rows(facts.iter().map(fact))),
        Block::Progress(progress) => {
            let count = Label::new(&progress.count)
                .style(LabelStyle::Numeric)
                .dimmed();
            let words = hbox(GAP).child(hbox(0.0).expand().child(Label::new(&progress.step)));
            let bar = ProgressBar::new(progress.fraction.into()).label(&progress.step);
            all.child(words.child(count)).child(bar)
        }
        Block::Slide(slide) => {
            let picture = slide
                .image
                .as_deref()
                .filter(|path| icon::is_colorful(path));
            let picture = picture.map(|path| Raw(icon::any(path, 128.0, s.fg).self_center()));
            let mut all = picture.into_iter().fold(all, Container::child);
            if !slide.title.is_empty() {
                let title = Label::new(&slide.title).style(LabelStyle::Heading);
                all = all.child(title.centered());
            }
            if !slide.description.is_empty() {
                all = all.child(Label::new(&slide.description).centered());
            }
            all
        }
        Block::Key { key, code } => {
            let key = Label::new(key).style(LabelStyle::Monospace).centered();
            let card = vbox(GAP).card().margin(18.0, 18.0).centered();
            all.child(
                card.child(Raw(squares(code, 180.0)))
                    .child(key.selectable()),
            )
        }
        Block::Code(code, words) => {
            let words = Label::new(words).style(LabelStyle::Monospace).centered();
            all.child(Raw(squares(code, 200.0).self_center()))
                .child(words)
        }
        Block::Buttons(buttons) => {
            let buttons = buttons.iter().map(|one| button(one).pill());
            all.child(hbox(GAP).centered().children(buttons))
        }
        Block::Details {
            id,
            title,
            open,
            blocks,
        } => {
            let id = *id;
            let more =
                ExpanderRow::new(id, title).open(*open, move |app: &mut Installer, on, ev| {
                    ask(app, ev, |wizard| wizard.toggle(id, on));
                });
            let mut rest = Vec::new();
            let more = blocks.iter().fold(more, |more, block| match block {
                Block::Summary(facts) => facts.iter().map(fact).fold(more, ExpanderRow::row),
                Block::Choices(choices) => rows(choices).fold(more, ExpanderRow::row),
                other => {
                    rest.push(other);
                    more
                }
            });
            let all = all.child(PreferencesGroup::new().row(more));
            rest.retain(|_| *open);
            rest.into_iter()
                .fold(all, |all, block| all.child(draw(s, block)))
        }
        Block::Text(paragraphs) => {
            let words = paragraphs.iter().map(|paragraph| match paragraph {
                Words::Heading(words) => Label::new(words).style(LabelStyle::Heading),
                Words::Text(words) | Words::Item(words) => Label::new(words),
            });
            all.child(vbox(8.0).card().margin(18.0, 18.0).children(words))
        }
        Block::Log(lines) => all.child(log(s, lines)),
    }
}

/// The backend's words, which stay at their end.
fn log(s: &Style, lines: &str) -> Raw {
    let lines = text(lines.to_owned())
        .font(s.label(LabelStyle::Monospace))
        .wrap()
        .w_full()
        .selectable(true);
    let place = col()
        .key("log")
        .w_full()
        .h(180.0)
        .px(GAP)
        .py(GAP)
        .scroll(ScrollSpec { stick_bottom: true })
        .scroll_edge_fade(FADE)
        .child(lines);
    Raw(s.card(place))
}

fn find(search: &Field) -> Entry<Installer> {
    let id = search.id;
    Entry::new(id, &search.name, &search.value)
        .icon("system-search-symbolic")
        .placeholder(&search.name)
        .on_change(move |app: &mut Installer, text, ev| ask(app, ev, |w| w.write(id, &text)))
        .on_activate(|app, ev| ask(app, ev, Wizard::enter))
}

fn list(choices: &Choices) -> PreferencesGroup<Installer> {
    PreferencesGroup::new().rows(rows(choices))
}

fn rows(choices: &Choices) -> impl Iterator<Item = RadioRow<Installer>> + '_ {
    let list = choices.id;
    choices.rows.iter().map(move |choice| {
        let id = choice.id.clone();
        let row = RadioRow::new(format!("{list}-{id}"), &choice.title)
            .subtitle(&choice.detail)
            .enabled(choice.enabled)
            .active(choices.current.as_ref() == Some(&id))
            .on_activated(move |app: &mut Installer, ev| ask(app, ev, |w| w.pick(list, &id)));
        let row = match choice.icon {
            Some(of) => row.icon(name(of)),
            None => row,
        };
        match choice.badge.is_empty() {
            true => row,
            false => {
                let badge = Label::new(&choice.badge)
                    .style(LabelStyle::Caption)
                    .dimmed();
                row.suffix(badge)
            }
        }
    })
}

/// What is wrong stands under all of them, where it moves nothing that is typed in.
fn fields(s: &Style, all: Container<Installer>, some: &[Field]) -> Container<Installer> {
    let rows = some.iter().map(|field| {
        let id = field.id;
        let row = EntryRow::new(id, &field.name)
            .text(&field.value)
            .error(!field.problem.is_empty())
            .on_change(move |app: &mut Installer, text, ev| ask(app, ev, |w| w.write(id, &text)))
            .on_activate(|app, ev| ask(app, ev, Wizard::enter));
        if field.secret { row.secret() } else { row }
    });
    let all = all.child(PreferencesGroup::new().rows(rows));
    let wrong = some.iter().filter(|field| !field.problem.is_empty());
    let wrong = wrong.map(|field| {
        let words = text(field.problem.clone()).wrap().role("alert");
        Raw(words
            .font(s.label(LabelStyle::Caption))
            .color(s.destructive)
            .px(GAP))
    });
    all.children(wrong)
}

fn switch(of: &Setting) -> Container<Installer> {
    let id = of.id;
    let set = move |app: &mut Installer, on, ev: &mut Event<'_>| {
        ask(app, ev, |wizard| wizard.toggle(id, on));
    };
    if of.check {
        let check = CheckButton::new(id, &of.title, of.on).on_toggle(set);
        return hbox(0.0).centered().child(check);
    }
    let row = SwitchRow::new(id, &of.title)
        .subtitle(&of.detail)
        .active(of.on);
    vbox(0.0).child(PreferencesGroup::new().row(row.on_toggle(set)))
}

fn fact(fact: &Fact) -> ActionRow<Installer> {
    ActionRow::new(format!("fact-{}", fact.name), &fact.name)
        .icon(name(fact.icon))
        .value(&fact.value)
}

fn notice(s: &Style, tone: Tone, words: &str) -> Container<Installer> {
    let (color, role) = match tone {
        Tone::Info | Tone::Busy => (s.accent, "status"),
        Tone::Warning => (s.warning, "alert"),
        Tone::Error => (s.destructive, "alert"),
    };
    let sign = match tone {
        // It is under way.
        Tone::Busy => hbox(0.0).child(Spinner::new(16.0)),
        _ => hbox(0.0).child(Raw(icon::symbolic(&name(tone.icon()), 16.0, color))),
    };
    let words = text(words.to_owned()).font(s.body()).wrap();
    let words = words.role(role).grow(1.0).shrink().min_w(0.0);
    let fill = canvas(Shape::new())
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .radius(GAP)
        .fill(color.alpha(0.13));
    let bar = hbox(GAP).margin(14.0, GAP);
    bar.child(Raw(fill)).child(sign).child(Raw(words))
}

fn squares(code: &Code, size: f32) -> El {
    let one = size / code.across.max(1) as f32;
    let all = Shape::new().rounded_rect([0.0, 0.0, size, size], 6.0, Color::WHITE);
    let all = code.runs().into_iter().fold(all, |all, (x, y, long)| {
        let place = [x as f32, y as f32, long as f32, 1.0].map(|at| at * one);
        all.rect(place, Color::BLACK)
    });
    canvas(all).size(size, size).role("img").label(&code.name)
}
