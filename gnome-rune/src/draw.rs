//! The wizard's screens the way GNOME Setup lays them out: a large picture over the title,
//! boxed lists, a round button at each side to go back and on, and rows that are tapped.

use adw::prelude::*;
use adw::rune::edit::{Key, KeyEvent};
use adw::rune::{Align, Color, El, OverscrollBehavior, ScrollSpec, Shape, canvas, col, row, text};
use adw::{Build, Raw, Style, icon};
use bootc_wizard::icon::Icon;
use bootc_wizard::screen::{
    self, Block, Choices, Code, Fact, Field, Kind, Paragraph as Words, Picture, Screen,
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
/// Below this width the buttons at the sides move under the page, as in GNOME Setup.
const NARROW: f32 = 700.0;
/// Below this height a long list has no picture over it and its title is in the header bar,
/// which leaves the room to its rows.
const LOW: f32 = 600.0;
/// How far from the edge the buttons at the sides are.
const SIDE: f32 = 18.0;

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
        // Where a second disk can follow, a tap on a disk only picks it.
        let goes_on = !self.0.var_possible();
        let window = Window::new(page(cx, &self.0.screen(), goes_on));
        match self.0.dialog() {
            None => window,
            // With only words in it, it is a question.
            Some(over) if over.blocks.is_empty() => window.alert(Some(question(&over))),
            Some(over) => window.dialog(Some(panel(s, &over, cx.height))),
        }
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

fn page(cx: &ViewCx, screen: &Screen, goes_on: bool) -> Page<Installer> {
    let s = &cx.style;
    let is_list = |block: &Block| matches!(block, Block::List { .. });
    let long = screen.blocks.iter().any(is_list);
    // The first page asks which of two ways to go, so both are under it, as in GNOME Setup.
    let wide = cx.width >= NARROW && screen.id != "welcome";
    let taps = goes_on && screen.blocks.iter().any(is_taps);
    let low = long && cx.height < LOW;
    let size = match screen.id {
        _ if is_full(screen) => 48.0,
        "welcome" | "install" | "done" => 160.0,
        _ => 96.0,
    };
    let mut top = vbox(GAP).child(match low {
        true => Raw(centered(&screen.line).font(s.label(LabelStyle::Paragraph))),
        false => head(s, screen, size),
    });
    let mut middle = vbox(18.0).margin(0.0, if long { 6.0 } else { 0.0 });
    let mut bottom = vbox(GAP).margin(0.0, 18.0);
    for block in &screen.blocks {
        match block {
            // Only the rows scroll. What is around them stays.
            Block::List { search, choices } => {
                top = top.child(find(search));
                middle = match search.problem.is_empty() {
                    true => middle.child(checked(s, choices)),
                    false => middle.child(PreferencesGroup::new().placeholder(&search.problem)),
                };
            }
            _ if long => bottom = bottom.child(draw(s, block)),
            Block::Choices(choices) if taps && is_taps(block) => {
                middle = middle.child(tapped(s, choices))
            }
            _ => middle = middle.child(draw(s, block)),
        }
    }
    // "Next" is the round button at the side, and a tapped row does without it.
    let on = screen.buttons.iter().find(|one| one.id == "next");
    let aside = |one: &&screen::Button| one.id == "back" || (one.id == "next" && (wide || taps));
    let buttons = screen.buttons.iter().filter(|one| !aside(one));
    let buttons = buttons.map(|one| button(one).pill());
    bottom = bottom.child(hbox(GAP).centered().children(buttons));
    let back = screen.buttons.iter().find(|one| one.id == "back");
    let sides = Sides {
        height: (cx.height - 130.0).max(0.0),
        back: back
            .filter(|_| wide)
            .map(|one| round(one, "go-previous-symbolic").style(ButtonStyle::Regular)),
        on: on
            .filter(|_| wide && !taps)
            .map(|one| round(one, "go-next-symbolic").style(ButtonStyle::Suggested)),
    };
    // The title of the page is the place it is scrolled to, and is not shown.
    let title = format!("{} {}", screen.id, screen.title);
    let content = Clamp::new(middle).max_width(WIDTH);
    let body = format!("body-{}", screen.id);
    let page = if long {
        let content = Faded(body, Box::new(sides.around(content)));
        Page::content(title, content).top_bar(Clamp::new(top).max_width(WIDTH))
    } else {
        // In the middle, as far as there is room.
        let head = Clamp::new(top).max_width(WIDTH);
        let all = vbox(24.0).margin(0.0, 18.0).child(head).child(content);
        Page::content(title, Faded(body, Box::new(sides.around(all))))
    };
    let page = page.bottom_bar(Clamp::new(bottom).max_width(WIDTH));
    let page = page.title_widget(Raw(match low {
        true => centered(&screen.title)
            .role("heading")
            .font(s.label(LabelStyle::Heading)),
        false => row(),
    }));
    match back.is_some() && !wide {
        true => page.back(|app: &mut Installer, ev| ask(app, ev, |w| w.press("back"))),
        false => page,
    }
}

/// A button of the page as a round one with only an icon.
fn round(of: &screen::Button, icon: &str) -> Button<Installer> {
    let id = of.id;
    Button::icon(id, icon, &of.words)
        .circular()
        .enabled(of.enabled)
        .on_press(move |app: &mut Installer, ev| ask(app, ev, |w| w.press(id)))
}

/// What is at the left and the right of a page, half way down.
struct Sides {
    height: f32,
    back: Option<Button<Installer>>,
    on: Option<Button<Installer>>,
}

impl Sides {
    fn around(self, content: impl Widget<Installer> + 'static) -> Around {
        Around(self, Box::new(content))
    }
}

struct Around(Sides, Box<dyn Widget<Installer>>);

impl Widget<Installer> for Around {
    fn build(self: Box<Self>, b: &mut Build<'_, Installer>) -> El {
        let Around(sides, content) = *self;
        let mut side = |one: Option<Button<Installer>>| {
            let place = col().w(34.0 + 2.0 * SIDE).items_center().justify_center();
            match one {
                Some(one) => place.child(Box::new(one).build(b)),
                None => place,
            }
        };
        let (back, on) = (side(sides.back), side(sides.on));
        let middle = col().grow(1.0).shrink().min_w(0.0).justify_center();
        let middle = middle.child(content.build(b));
        let all = row().w_full().min_h(sides.height);
        all.child(back).child(middle).child(on)
    }
}

/// Whether a tap on a row of it goes on: GNOME Setup has no "Next" for the disk. Not where a
/// disk for /var can be picked after it.
fn is_taps(block: &Block) -> bool {
    matches!(block, Block::Choices(choices) if choices.id == "disk")
}

/// Rows with an arrow. A tap picks one and goes on.
fn tapped(s: &Style, choices: &Choices) -> Container<Installer> {
    let list = choices.id;
    let rows = choices.rows.iter().map(|choice| {
        let id = choice.id.clone();
        let row = NavigationRow::new(format!("{list}-{id}"), &choice.title)
            .subtitle(&choice.detail)
            .enabled(choice.enabled)
            .on_activated(move |app: &mut Installer, ev| {
                ask(app, ev, |w| {
                    w.pick(list, &id);
                    w.press("next");
                });
            });
        let row = match choice.icon {
            Some(of) => row.prefix(Raw(icon::symbolic(&name(of), 16.0, s.fg))),
            None => row,
        };
        match choice.badge.is_empty() {
            true => row,
            false => row.value(&choice.badge),
        }
    });
    vbox(0.0).child(arrows("list", choices, PreferencesGroup::new().rows(rows)))
}

/// A long list, where the row that is picked has a check mark at its end.
fn checked(s: &Style, choices: &Choices) -> Arrows {
    let list = choices.id;
    let rows = choices.rows.iter().map(|choice| {
        let id = choice.id.clone();
        let on = choices.current.as_ref() == Some(&id);
        let row = ActionRow::new(format!("{list}-{id}"), &choice.title)
            .subtitle(&choice.detail)
            .enabled(choice.enabled)
            .on_activated(move |app: &mut Installer, ev| ask(app, ev, |w| w.pick(list, &id)));
        match on {
            true => row.suffix(Raw(icon::any("object-select-symbolic", 16.0, s.fg))),
            false => row,
        }
    });
    arrows("list", choices, PreferencesGroup::new().rows(rows))
}

fn centered(words: &str) -> El {
    text(words.to_owned()).wrap().align(Align::Center).w_full()
}

fn head(s: &Style, screen: &Screen, size: f32) -> Raw {
    let title = centered(&screen.title).role("heading").font(s.title_1());
    let line = centered(&screen.line).font(s.label(LabelStyle::Paragraph));
    let words = col().w_full().gap(6.0).child(title).child(line);
    let gap = if size < 96.0 { GAP } else { 24.0 };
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

/// What it holds, in a room of this height.
struct High(f32, Faded);

impl Widget<Installer> for High {
    fn build(self: Box<Self>, b: &mut Build<'_, Installer>) -> El {
        let place = col().w_full().h(self.0);
        place.child(Box::new(self.1).build(b))
    }
}

fn panel(s: &Style, screen: &Screen, window: f32) -> Dialog<Installer> {
    let high = (window - 260.0).clamp(120.0, 360.0);
    let line = Label::new(&screen.line).centered();
    let content = vbox(18.0).margin(24.0, 12.0).child(line);
    let content = screen.blocks.iter().fold(content, |all, one| match one {
        // A long text scrolls in its own room, and the buttons stay under it.
        Block::Text(_) => {
            let text = Faded("text".into(), Box::new(draw(s, one)));
            all.child(High(high, text))
        }
        // A smaller code in a low window, so the button under it stays in view.
        Block::Code(code, words) => {
            let size = (window - 330.0).clamp(120.0, 200.0);
            all.child(coded(code, words, size))
        }
        _ => all.child(draw(s, one)),
    });
    let dialog = |content| {
        Dialog::new(&screen.title, content)
            .on_close(|app: &mut Installer, ev| ask(app, ev, Wizard::escape))
    };
    // Two answers go in the header bar, where what is open below can't push them away.
    match screen.buttons.as_slice() {
        // Wide enough for the title between them.
        [start, end] => {
            let wide = dialog(content).size(540.0, 0.0);
            wide.answers(button(start), button(end))
        }
        all => {
            let buttons = all.iter().map(|one| button(one).pill());
            dialog(content.child(hbox(GAP).centered().children(buttons)))
        }
    }
}

/// Something for a phone to scan, of this size, with what is said below it.
fn coded(code: &Code, words: &str, size: f32) -> Container<Installer> {
    let words = Label::new(words).style(LabelStyle::Monospace).centered();
    let code = Raw(squares(code, size).self_center());
    vbox(GAP).child(code).child(words)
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
        Block::Summary(facts) => {
            all.child(PreferencesGroup::new().rows(facts.iter().map(|one| fact(s, one))))
        }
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
        Block::Code(code, words) => all.child(coded(code, words, 200.0)),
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
                Block::Summary(facts) => {
                    let rows = facts.iter().map(|one| fact(s, one));
                    rows.fold(more, ExpanderRow::row)
                }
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

/// Rows that are one stop of the Tab key, as in a `GtkListBox`: it comes in at the row that
/// is picked, and the arrow keys move from there. rune-adwaita's group does not do that itself.
/// The arrows do not pick: a pick can take the focus to a field, or drop what was typed.
struct Arrows {
    role: &'static str,
    name: String,
    picked: Option<String>,
    rows: PreferencesGroup<Installer>,
}

impl Widget<Installer> for Arrows {
    fn build(self: Box<Self>, b: &mut Build<'_, Installer>) -> El {
        let all = col()
            .w_full()
            .role(self.role)
            .label(self.name)
            .focus_group()
            // Rune would press each radio button that the arrows pass.
            .no_focus_follows();
        let all = match self.picked {
            Some(key) => all.focus_group_active(key),
            None => all,
        };
        all.child(Box::new(self.rows).build(b))
    }
}

fn arrows(role: &'static str, of: &Choices, rows: PreferencesGroup<Installer>) -> Arrows {
    let picked = of.current.as_ref().map(|id| format!("{}-{id}", of.id));
    Arrows {
        role,
        name: of.name.clone(),
        picked,
        rows,
    }
}

/// Radio buttons, where Space picks the row that has the focus.
fn list(choices: &Choices) -> Arrows {
    arrows(
        "radiogroup",
        choices,
        PreferencesGroup::new().rows(rows(choices)),
    )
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

/// The longest value that stays at the end of its row, in characters.
const SHORT: usize = 32;

/// Where the name of a row with an icon starts.
const UNDER: f32 = 42.0;

/// A fact. A long value goes under its name: at the end of the row the kit neither breaks
/// inside a word nor leaves the name its room.
fn fact(s: &Style, fact: &Fact) -> ActionRow<Installer> {
    let row = ActionRow::new(format!("fact-{}", fact.name), &fact.name).icon(name(fact.icon));
    if fact.value.chars().count() <= SHORT {
        return row.value(&fact.value);
    }
    let value = text(fact.value.clone())
        .font(s.body())
        .color(s.dimmed())
        .wrap_anywhere();
    // In line with the name, which is past the icon.
    row.below(Raw(value
        .w_full()
        .pl(UNDER)
        .pr(12.0)
        .pb(8.0)
        .selectable(true)))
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
