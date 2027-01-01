//! The wizard's screens with the widgets of COSMIC: a strip with the parts of the install under
//! the header bar, a picture on a tile, cards with rows, and round buttons at the bottom.

use std::cmp::Ordering;

use bootc_wizard::icon::Icon;
use bootc_wizard::screen::{
    self, Block, Choices, Code, Fact, Field, Kind, Paragraph, Picture, Screen, Switch, Tone,
};
use bootc_wizard::wizard::{Effect, Wizard};
use bootc_wizard::words;
use rune_libcosmic::prelude::*;
use rune_libcosmic::rune::edit::Key;
use rune_libcosmic::rune::{Align, Color, KeyEvent, LiveRegion, ScrollSpec, Shape, canvas};
use rune_libcosmic::rune_desktop::icon as theme;

/// The widest that a page gets: one in the middle, and one with much on it.
const NARROW: f32 = 560.0;
const WIDE: f32 = 720.0;

/// COSMIC's fonts and icons, and the wizard's icons for what it has none of.
pub fn add_icons() {
    rune_libcosmic::init();
    theme::add(Icon::built_in());
}

/// Does something in the wizard and then what it asks for.
pub fn ask(app: &mut Installer, ev: &mut Event<'_>, job: impl FnOnce(&mut Wizard)) {
    job(&mut app.0);
    for effect in app.0.effects() {
        match effect {
            Effect::Blur => ev.tx.blur(),
            Effect::Focus(key) => ev.focus(&key),
            Effect::Scroll(key) => ev.tx.scroll_into_view(key),
            Effect::Copy(text) => ev.tx.copy(text),
            Effect::CopySecret(text, stays) => {
                ev.tx.copy_secret(text, stays);
            }
            Effect::Say(title) => ev.tx.announce(title, LiveRegion::Polite),
            Effect::Close => ev.close(),
        }
    }
}

pub struct Installer(pub Wizard);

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

    fn view(&self, b: &mut Build<'_, Self>) -> El {
        let s = Style::of(b.look);
        let title = row().px(space::XS);
        let title = title.child(s.header_text(self.0.window_title()));
        let header = header_bar(b, vec![title], vec![]);
        let mut all = col().w_full().h_full();
        let screen = self.0.screen();
        let phases = self.0.phases();
        if !phases.is_empty() {
            all = all.child(strip(&s, &screen, &phases));
        }
        let all = all.child(page(b, &screen)).child(buttons(b, &screen));
        if let Some(over) = self.0.dialog() {
            dialog(b, &over);
        }
        window(b, header, all)
    }
}

/// The parts of the install, and where it is.
fn strip(s: &Style, screen: &Screen, phases: &[screen::Phase]) -> El {
    let mut strip = row()
        .w_full()
        .h(space::L)
        .justify_center()
        .items_center()
        .gap(space::XXS);
    let mut now = String::new();
    for (i, phase) in phases.iter().enumerate() {
        if i > 0 {
            strip = strip.child(el().size(20.0, 1.0).fill(s.fg.alpha(0.25)));
        }
        let (dot, ink, font) = match phase.at {
            Ordering::Less => (s.accent.alpha(0.5), s.fg, s.caption()),
            Ordering::Equal => (s.accent, s.accent, s.caption_heading()),
            Ordering::Greater => (s.fg.alpha(0.25), s.fg.alpha(0.75), s.caption()),
        };
        if phase.at == Ordering::Equal {
            now = phase.name.clone();
        }
        let name = text(phase.name.clone()).font(font).color(ink).a11y_hidden();
        let dot = el().size(8.0, 8.0).radius(4.0).fill(dot);
        strip = strip.child(dot).child(name);
    }
    let words = screen.step.map_or(now, screen::Step::words);
    strip.role("img").label(words)
}

/// Whether so much is on a page that its picture stands beside the title.
fn is_full(screen: &Screen) -> bool {
    let high = screen.blocks_without_advice().map(|block| match block {
        Block::Choices(choices) => choices.rows.len(),
        Block::Fields(fields) => fields.len() + 1,
        Block::Summary(_) | Block::Text(_) | Block::List { .. } | Block::Key { .. } => 9,
        Block::Notice(..) => 2,
        _ => 1,
    });
    high.sum::<usize>() > 4
}

fn page(b: &mut Build<'_, Installer>, screen: &Screen) -> El {
    let s = Style::of(b.look);
    let full = is_full(screen);
    let title = |words: &str| s.text(words, s.title3()).color(s.title).role("heading");
    let line = |words: &str| s.text(words, s.body());
    let all = col().w_full().gap(space::S).py(space::XS);
    if !full {
        // In the middle, as far as there is room.
        let words = |e: El| e.align(Align::Center).w_full();
        let head = col()
            .w_full()
            .items_center()
            .gap(space::XXXS)
            .child(picture(&s, &screen.picture, 96.0).mb(space::XS))
            .child(words(title(&screen.title)))
            .child(words(line(&screen.line)).mb(space::XXS));
        let all = blocks(b, &screen.blocks, all.max_w(NARROW).child(head));
        let middle = col().w_full().px(space::L).center().child(all);
        return scrollable(b, &format!("page-{}", screen.id), middle);
    }
    let words = col().grow(1.0).shrink().min_w(0.0);
    let words = words.child(title(&screen.title)).child(line(&screen.line));
    let head = row().w_full().items_center().gap(space::S);
    let head = head.child(picture(&s, &screen.picture, 64.0)).child(words);
    let head = col().w_full().max_w(WIDE).py(space::XXS).child(head);
    let content = blocks(b, &screen.blocks, all.max_w(WIDE));
    let is_list = |block: &Block| matches!(block, Block::List { .. });
    let content = if screen.blocks.iter().any(is_list) {
        // The rows scroll, and what is around them stays.
        content.grow(1.0).shrink().min_h(0.0)
    } else {
        let place = col().w_full().px(space::L).items_center().child(content);
        let place = scrollable(b, &format!("page-{}", screen.id), place);
        let head = col().w_full().px(space::L).items_center().child(head);
        let all = col().w_full().grow(1.0).shrink().min_h(0.0);
        return all.child(head).child(place);
    };
    let all = col().w_full().grow(1.0).shrink().min_h(0.0);
    let all = all.px(space::L).items_center();
    all.child(head).child(content)
}

/// The name of the icon in COSMIC's theme, or of the one that is built in.
fn name(of: Icon) -> String {
    // They don't look like what is meant here: an empty sheet, an open bin, a receiver.
    const UNCLEAR: [&str; 6] = [
        "text-x-generic-symbolic",
        "document-properties-symbolic",
        "user-trash-symbolic",
        "system-users-symbolic",
        "phone-symbolic",
        "network-error-symbolic",
    ];
    of.name("-symbolic", |name| {
        !UNCLEAR.contains(&name) && has_icon(name)
    })
}

fn color(s: &Style, of: Icon) -> Color {
    match of {
        Icon::Success => s.success,
        Icon::Failure | Icon::Erase => s.destructive,
        Icon::Warning => s.warning,
        _ => s.accent,
    }
}

/// The large picture of a page, on a tile unless it is the product's own.
fn picture(s: &Style, of: &Picture, size: f32) -> El {
    let of = match of {
        Picture::Logo(name, _) if theme::is_colorful(name) => return theme::any(name, size, s.fg),
        Picture::Logo(_, of) | Picture::Icon(of) => *of,
    };
    let tile = col().size(size, size).center().radius(size / 4.0);
    let sign = theme::symbolic(&name(of), size / 2.0, color(s, of));
    tile.fill(s.component).child(sign)
}

fn button(of: &screen::Button) -> Button<Installer> {
    let id = of.id;
    let button = match of.kind {
        Kind::Plain => Button::standard(id, &of.words),
        Kind::Suggested => Button::suggested(id, &of.words),
        Kind::Destructive => Button::destructive(id, &of.words),
    };
    let button = button
        .on_press(move |app, ev| ask(app, ev, |wizard| wizard.press(id)))
        .live(of.enabled);
    match of.icon {
        Some(of) => button.icon(name(of)),
        None => button,
    }
}

/// Back is at the start, and the rest at the end.
fn buttons(b: &Build<'_, Installer>, screen: &Screen) -> El {
    let (back, rest): (Vec<_>, Vec<_>) = screen.buttons.iter().partition(|b| b.id == "back");
    let draw = |all: Vec<&screen::Button>| {
        let all = all.into_iter().map(|one| button(one).build(b));
        all.collect::<Vec<_>>()
    };
    let bar = row().w_full().items_center().gap(space::XXS);
    let bar = bar.px(space::M).pt(space::XS).pb(space::M);
    bar.children(draw(back))
        .child(el().grow(1.0))
        .children(draw(rest))
}

fn dialog(b: &mut Build<'_, Installer>, screen: &Screen) {
    let s = Style::of(b.look);
    let sign = match &screen.picture {
        Picture::Icon(of) | Picture::Logo(_, of) => *of,
    };
    let mut over = Dialog::new(&screen.title, &screen.line)
        .icon(theme::symbolic(&name(sign), 40.0, color(&s, sign)))
        .on_close(|app: &mut Installer, ev| ask(app, ev, Wizard::escape));
    if screen.buttons.iter().any(|b| b.kind == Kind::Destructive) {
        over = over.urgent();
    }
    if !screen.blocks.is_empty() {
        // Open details can be taller than the window. The title and the buttons stay.
        let content = match screen.blocks.as_slice() {
            // A long text scrolls in its own room, and the answers stay under it.
            [one @ Block::Text(_)] => {
                let drawn = block(b, one, false);
                let place = col().w_full().h(text_height(b.height));
                place.child(scrollable(b, "text", drawn))
            }
            all => blocks(b, all, col().w_full().gap(space::M)),
        };
        let room = (b.height - 12.0 * space::M).max(space::L);
        let body = col().w_full().max_h(room);
        over = over.control(body.child(scrollable(b, "dialog-body", content)));
    }
    let answers = screen.buttons.iter().enumerate().map(|(at, one)| {
        // The first keeps things as they are.
        let one = button(one);
        if at == 0 { one.autofocus() } else { one }.build(b)
    });
    let answers: Vec<_> = answers.collect();
    over.answers(answers).build(b);
}

/// How high a text in a dialog is, in a window this high.
fn text_height(window: f32) -> f32 {
    (window - 260.0).clamp(120.0, 360.0)
}

fn blocks(b: &mut Build<'_, Installer>, all: &[Block], to: El) -> El {
    // A field that is alone on a page has a wide name. One that only has a block of its own
    // has its name as wide as the others, to line up with them.
    let fields = all.iter().filter_map(|one| match one {
        Block::Fields(fields) => Some(fields.len()),
        _ => None,
    });
    let alone = fields.sum::<usize>() == 1;
    all.iter()
        .fold(to, |to, one| to.child(block(b, one, alone)))
}

fn block(b: &mut Build<'_, Installer>, block: &Block, alone: bool) -> El {
    let s = Style::of(b.look);
    let middle = || row().w_full().justify_center().gap(space::XXS);
    match block {
        Block::Choices(choices) => list(b, choices),
        Block::List { search, choices } => {
            let field = field(search).search().placeholder(&search.name).build(b);
            let rows = match search.problem.is_empty() {
                true => {
                    let rows = list(b, choices);
                    scrollable(b, &format!("{}-view", choices.id), rows)
                }
                false => col()
                    .w_full()
                    .grow(1.0)
                    .center()
                    .child(s.text(&search.problem, s.body()).role("status")),
            };
            // The corners stay round while it scrolls.
            let rows = col().w_full().grow(1.0).shrink().min_h(80.0).child(rows);
            let rows = rows.fill(s.component).clip_rounded(RADIUS).radius(RADIUS);
            let all = col().w_full().gap(space::XS).grow(1.0).shrink().min_h(0.0);
            all.child(field).child(rows)
        }
        Block::Fields(all) => fields(b, all, alone),
        Block::Switch(switch) => toggle(b, switch),
        Block::Notice(tone, words) => notice(&s, *tone, words),
        Block::Summary(facts) => summary(b, facts),
        Block::Progress(now) => {
            let step = s.text(&now.step, s.body()).grow(1.0).shrink().min_w(0.0);
            let words = row().w_full().items_center().gap(space::XS).child(step);
            let words = words.child(s.text(&now.count, s.caption()).color(s.fg.alpha(0.75)));
            let bar = progress(b, "progress", &now.step, Some(now.fraction));
            col().w_full().gap(space::XXS).child(words).child(bar)
        }
        Block::Slide(slide) => {
            let picture = slide
                .image
                .as_deref()
                .filter(|path| theme::is_colorful(path));
            let words = |e: El| e.align(Align::Center).w_full();
            let all = col().w_full().items_center().gap(space::XXS);
            let title = (!slide.title.is_empty())
                .then(|| words(s.text(&slide.title, s.heading()).role("heading")));
            let line = (!slide.description.is_empty())
                .then(|| words(s.text(&slide.description, s.body())));
            all.children(picture.map(|path| theme::any(path, 128.0, s.fg)))
                .children(title)
                .children(line)
        }
        Block::Key { key, code } => {
            let key = s.text(key, s.monotext()).selectable(true);
            let key = col().grow(1.0).shrink().min_w(0.0).child(key);
            let both = row().w_full().items_center().gap(space::M);
            card(b, both.child(squares(code, 160.0)).child(key))
        }
        Block::Code(code, words) => {
            let all = col().w_full().items_center().gap(space::XXS);
            all.child(squares(code, 200.0))
                .child(s.text(words, s.monotext()))
        }
        Block::Buttons(all) => {
            let all: Vec<_> = all.iter().map(|one| button(one).build(b)).collect();
            middle().children(all)
        }
        Block::Details {
            id,
            title,
            open,
            blocks: inside,
        } => {
            let more = expander(b, id, title, *open);
            let all = col().w_full().gap(space::XXS).child(more);
            match open {
                true => blocks(b, inside, all),
                false => all,
            }
        }
        Block::Text(paragraphs) => {
            let words = paragraphs.iter().map(|paragraph| match paragraph {
                Paragraph::Heading(words) => s.text(words, s.heading()).role("heading"),
                Paragraph::Text(words) => s.text(words, s.body()),
                Paragraph::Item(words) => s.text(words, s.body()).pl(space::XS),
            });
            let words = col().w_full().gap(space::XXS).children(words);
            card(b, words.px(space::XXS))
        }
        Block::Log(lines) => {
            let lines = s.text(lines.trim_end(), s.monotext());
            let place = col()
                .key("log")
                .w_full()
                .h(172.0)
                .px(space::S)
                .py(space::XS);
            let place = place.radius(RADIUS).fill(s.component);
            let place = place.role("group").label(words::say(words::LOG));
            place
                .scroll(ScrollSpec { stick_bottom: true })
                .child(lines.w_full().selectable(true))
        }
    }
}

fn list(b: &Build<'_, Installer>, choices: &Choices) -> El {
    let s = Style::of(b.look);
    let list = choices.id;
    let rows = choices.rows.iter().map(|choice| {
        let id = choice.id.clone();
        let chosen = choices.current.as_ref() == Some(&id);
        let key = format!("{list}-{id}");
        let row = PickRow::new(
            key,
            &choice.title,
            chosen,
            move |app: &mut Installer, ev| {
                ask(app, ev, |wizard| wizard.pick(list, &id));
            },
        );
        let row = row
            .detail(&choice.detail)
            .badge(&choice.badge)
            .enabled(choice.enabled);
        match choice.icon {
            Some(of) => {
                let ink = if chosen { s.accent } else { s.fg };
                row.prefix(theme::symbolic(&name(of), 24.0, ink))
            }
            None => row,
        }
    });
    pick_list(b, &choices.name, rows.collect())
}

fn field(of: &Field) -> TextField<Installer> {
    let id = of.id;
    TextField::new(id, &of.name, &of.value)
        .invalid(!of.problem.is_empty())
        .on_input(move |app: &mut Installer, text, ev| ask(app, ev, |w| w.write(id, &text)))
        .on_enter(|app, ev| ask(app, ev, Wizard::enter))
}

fn fields(b: &Build<'_, Installer>, all: &[Field], alone: bool) -> El {
    const SHOWN: &str = "passwords-shown";
    let s = Style::of(b.look);
    let shown = b.is_expanded(SHOWN);
    let mut rows = Vec::new();
    for of in all {
        let entry = field(of);
        let entry = if of.secret {
            entry.secret(!shown)
        } else {
            entry
        };
        let mut value = col().grow(1.0).shrink().min_w(0.0).gap(space::XXXS);
        value = value.child(entry.build(b));
        if !of.problem.is_empty() {
            let wrong = s.text(&of.problem, s.caption()).color(s.destructive);
            value = value.child(wrong.role("alert"));
        }
        let name = s.text(&of.name, s.body()).a11y_hidden();
        let wide = if alone { 210.0 } else { 150.0 };
        rows.push(row_item(col().w(wide).child(name)).child(value));
    }
    if all.iter().any(|of| of.secret) {
        let words = words::say(words::SHOW_PASSWORDS);
        let show = toggler(b, SHOWN, &words, shown, |_, on, ev| {
            ev.set_expanded(SHOWN, on);
        });
        rows.push(settings_item(b, &words, None, show));
    }
    list_column(b, rows)
}

fn toggle(b: &Build<'_, Installer>, of: &Switch) -> El {
    let id = of.id;
    let set = move |app: &mut Installer, on, ev: &mut Event<'_>| {
        ask(app, ev, |wizard| wizard.toggle(id, on));
    };
    if of.check {
        let check = checkbox(b, id, &of.title, of.on, set);
        return row().w_full().justify_center().child(check);
    }
    let detail = Some(of.detail.clone()).filter(|words| !words.is_empty());
    let switch = toggler(b, id, &of.title, of.on, set);
    list_column(b, vec![settings_item(b, &of.title, detail, switch)])
}

fn notice(s: &Style, tone: Tone, words: &str) -> El {
    let (color, role) = match tone {
        Tone::Info | Tone::Busy => (s.accent, "status"),
        Tone::Warning => (s.warning, "alert"),
        Tone::Error => (s.destructive, "alert"),
    };
    let words = s.text(words, s.body()).grow(1.0).shrink().min_w(0.0);
    let bar = row().w_full().items_center().gap(space::S);
    bar.px(space::S)
        .py(space::XS)
        .radius(RADIUS)
        .fill(color.alpha(0.12))
        .border(1.0, color.alpha(0.5))
        .role(role)
        .child(theme::symbolic(&name(tone.icon()), 20.0, color))
        .child(words)
}

fn summary(b: &Build<'_, Installer>, facts: &[Fact]) -> El {
    let s = Style::of(b.look);
    let rows = facts.iter().map(|fact| {
        let title = s.text(&fact.name, s.body());
        // A name can be a whole sentence with no value.
        let (title, value) = match fact.value.is_empty() {
            true => (title.grow(1.0).shrink().min_w(0.0), None),
            false => {
                // An image reference has no space to break at.
                let value = s.text(&fact.value, s.body()).selectable(true);
                let value = value.wrap_anywhere().color(s.title);
                (title.w(150.0), Some(value.grow(1.0).shrink().min_w(0.0)))
            }
        };
        let row = row().w_full().min_h(34.0).items_center().gap(space::S);
        row.px(space::S)
            .py(3.0)
            .child(theme::symbolic(&name(fact.icon), 16.0, s.accent))
            .child(title)
            .children(value)
    });
    list_column(b, rows.collect())
}

fn expander(b: &Build<'_, Installer>, id: &'static str, words: &str, open: bool) -> El {
    let s = Style::of(b.look);
    let arrow = match open {
        true => "pan-down-symbolic",
        false => "go-next-symbolic",
    };
    let press = move |app: &mut Installer, ev: &mut Event<'_>| {
        ask(app, ev, |wizard| wizard.toggle(id, !open));
    };
    let title = s.text(words, s.body()).grow(1.0).a11y_hidden();
    row()
        .key(id)
        .role("button")
        .label(words)
        .expanded(open)
        .focusable(true)
        .w_full()
        .min_h(40.0)
        .items_center()
        .px(space::S)
        .radius(RADIUS)
        .fill(s.component)
        .hover_fill(s.hovered(s.component))
        .child(title)
        .child(theme::symbolic(arrow, 16.0, s.fg))
        .on_press(b.press(press))
}

fn squares(code: &Code, size: f32) -> El {
    let one = size / code.across.max(1) as f32;
    let all = Shape::new().rounded_rect([0.0, 0.0, size, size], RADIUS, Color::WHITE);
    let all = code.runs().into_iter().fold(all, |all, (x, y, long)| {
        let place = [x as f32, y as f32, long as f32, 1.0].map(|at| at * one);
        all.rect(place, Color::BLACK)
    });
    canvas(all).size(size, size).role("img").label(&code.name)
}
