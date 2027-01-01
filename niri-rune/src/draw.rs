//! The wizard's screens with the widgets of Dank Material Shell: an icon in a tinted circle,
//! rounded lists and tiles, pill buttons at the bottom, and dots for the steps at the top.

use bootc_wizard::icon::Icon;
use bootc_wizard::screen::{
    self, Block, Choices, Code, Fact, Field, Kind, Paragraph, Picture, Progress, Screen, Step,
    Switch, Tone,
};
use bootc_wizard::wizard::{Effect, Wizard};
use bootc_wizard::words;
use rune_dux::rune::edit::{Key, KeyEvent};
use rune_dux::rune::{Align, Color, El, LiveRegion, ScrollSpec, TextStyle, col, row, text};
use rune_dux::rune_desktop::{App, Build, Event, icon};
use rune_dux::{
    Button, ButtonKind, ListItem, Overlay, RADIUS_L, RadioList, SPACE_L, SPACE_M, SPACE_S,
    SPACE_XL, SPACE_XS, TextField, Theme, card, icon_circle, notice, page, progress_bar, qr_code,
    scroll, scroll_end, step_dots, tile,
};

/// The widest that a page gets: niri makes a window as wide as its column.
const WIDTH: f32 = 640.0;
/// The height of the steps over a page, and of the buttons under it.
const STEPS: f32 = 36.0;
const BUTTONS: f32 = 80.0;
/// In a window less wide than this nothing is side by side.
const NARROW: f32 = 560.0;

/// Those that no theme has. The others are the ones of the theme.
pub fn add_icons() {
    icon::add(Icon::built_in());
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
        let screen = self.0.screen();
        let mut all = page(b).items_center();
        if let Some(step) = screen.step {
            all = all.child(column(steps(b, step)).pt(SPACE_L));
        }
        all = all.child(middle(b, &screen));
        let all = all.child(column(buttons(b, &screen)).pt(SPACE_L).pb(SPACE_XL));
        if let Some(over) = self.0.dialog() {
            dialog(b, &over);
        }
        all
    }
}

/// `content` in the middle of a wide window.
fn column(content: El) -> El {
    let place = col().w_full().max_w(WIDTH + 2.0 * SPACE_XL).px(SPACE_XL);
    place.child(content)
}

/// About how high a part of a page is.
fn height(block: &Block) -> f32 {
    match block {
        Block::Choices(choices) => 60.0 * choices.rows.len() as f32,
        Block::Fields(fields) => 66.0 * fields.len().div_ceil(columns(fields.len())) as f32,
        Block::Summary(facts) => 66.0 * facts.len().div_ceil(2) as f32,
        Block::Key { .. } | Block::Code(..) => 270.0,
        Block::Log(_) => 220.0,
        Block::Slide(slide) if slide.image.is_some() => 210.0,
        Block::Slide(_) => 80.0,
        Block::Details { open, blocks, .. } if *open => {
            52.0 + blocks.iter().map(height).sum::<f32>()
        }
        _ => 60.0,
    }
}

/// Many fields are in pairs: the names of someone, a password and the same again.
fn columns(fields: usize) -> usize {
    if fields > 3 { 2 } else { 1 }
}

/// What is between the steps and the buttons. It is in the middle, around a large picture where
/// there is room for one; a list or a long text takes all the room there is.
fn middle(b: &mut Build<'_, Installer>, screen: &Screen) -> El {
    let fills = |block: &Block| matches!(block, Block::List { .. } | Block::Text(_));
    // Under a secret there is room for the line of advice, also while it isn't there.
    let high = screen.blocks_without_advice().map(|block| {
        let advice = if block.is_secret() {
            60.0 + SPACE_L
        } else {
            0.0
        };
        height(block) + SPACE_L + advice
    });
    let high = high.sum::<f32>() * b.look.text_scale;
    let all = col().w_full().gap(SPACE_L);
    if screen.blocks.iter().any(fills) {
        let all = all.pt(SPACE_L).child(head(b, screen, false));
        let all = blocks(b, &screen.blocks, all);
        return column(all.grow(1.0).shrink().min_h(0.0))
            .grow(1.0)
            .shrink()
            .min_h(0.0);
    }
    let steps = if screen.step.is_some() { STEPS } else { 0.0 };
    let room = (b.height - steps - BUTTONS).max(0.0);
    let large = high + 240.0 < room;
    let all = all.py(SPACE_L).child(head(b, screen, large));
    let all = column(blocks(b, &screen.blocks, all));
    let place = col().w_full().items_center().justify_center();
    let place = place.min_h(room).child(all);
    scroll(b, &format!("page-{}", screen.id), place)
}

fn words(words: &str, font: TextStyle, color: Color) -> El {
    text(words.to_owned()).font(font).color(color).wrap()
}

fn body(b: &Build<'_, Installer>, content: &str) -> El {
    let t = Theme::new(b.look);
    words(content, t.body(), t.text)
}

/// The picture, the title and the line of a page: in the middle, or side by side.
fn head(b: &Build<'_, Installer>, screen: &Screen, large: bool) -> El {
    let t = Theme::new(b.look);
    let title = |font| words(&screen.title, font, t.text).w_full().role("heading");
    let line = |font| words(&screen.line, font, t.text_variant).w_full();
    if large {
        let middle = |e: El| e.align(Align::Center);
        return col()
            .w_full()
            .items_center()
            .gap(SPACE_S)
            .pb(SPACE_S)
            .child(picture(b, screen, 112.0).mb(SPACE_L))
            .child(middle(title(t.headline())))
            .child(middle(line(t.large())));
    }
    let lines = col().grow(1.0).shrink().min_w(0.0).gap(SPACE_XS);
    let lines = lines.child(title(t.title())).child(line(t.body()));
    let head = row().w_full().items_center().gap(SPACE_L);
    head.child(picture(b, screen, 56.0)).child(lines)
}

fn picture(b: &Build<'_, Installer>, screen: &Screen, size: f32) -> El {
    match &screen.picture {
        Picture::Logo(name, _) if icon::is_colorful(name) => {
            icon::any(name, size, Theme::new(b.look).text)
        }
        Picture::Logo(_, of) | Picture::Icon(of) => circle(b, *of, size),
    }
}

/// The icon in a circle, in the colour of what it says.
fn circle(b: &Build<'_, Installer>, of: Icon, size: f32) -> El {
    let t = Theme::new(b.look);
    let color = match of {
        Icon::Success => Some(t.success),
        Icon::Warning => Some(t.warning),
        Icon::Failure | Icon::Erase | Icon::Stopped => Some(t.error),
        _ => None,
    };
    icon_circle(b, &name(of), size, color)
}

/// The name of the icon in the theme, or of the one that is built in.
fn name(of: Icon) -> String {
    of.name("-symbolic", |name| icon::lookup(name).is_some())
}

fn steps(b: &Build<'_, Installer>, step: Step) -> El {
    let t = Theme::new(b.look);
    let place = row().w_full().h(20.0).items_center();
    let words = words(&step.words(), t.small(), t.text_variant);
    let place = place.justify_between().child(words);
    place.child(step_dots(b, step.at, step.of))
}

fn button(b: &Build<'_, Installer>, of: &screen::Button) -> El {
    let id = of.id;
    let button = Button::new(id, &of.words)
        .kind(match of.kind {
            Kind::Plain => ButtonKind::Tonal,
            Kind::Suggested => ButtonKind::Filled,
            Kind::Destructive => ButtonKind::Destructive,
        })
        .enabled(of.enabled)
        .on_press(move |app, ev| ask(app, ev, |wizard| wizard.press(id)));
    match of.icon {
        Some(of) => button.icon(name(of)).build(b),
        None => button.build(b),
    }
}

/// Back is at the start, and the rest at the end.
fn buttons(b: &Build<'_, Installer>, screen: &Screen) -> El {
    let (back, rest): (Vec<_>, Vec<_>) = screen.buttons.iter().partition(|b| b.id == "back");
    let bar = row().w_full().h(40.0).items_center().gap(SPACE_S);
    let bar = bar.children(back.into_iter().map(|one| button(b, one)));
    let bar = bar.child(row().grow(1.0));
    bar.children(rest.into_iter().map(|one| button(b, one)))
}

fn dialog(b: &mut Build<'_, Installer>, screen: &Screen) {
    let t = Theme::new(b.look);
    let line = words(&screen.line, t.body(), t.text_variant);
    let line = line.w_full().align(Align::Center);
    let content = col().w_full().gap(SPACE_L).child(line);
    // A long text scrolls in its own room, and the buttons stay under it.
    let high = (b.height - 280.0).clamp(120.0, 360.0);
    let content = screen.blocks.iter().fold(content, |to, one| {
        let drawn = block(b, one);
        to.child(match one {
            Block::Text(_) => col().w_full().h(high).child(drawn),
            _ => drawn,
        })
    });
    // The first keeps things as they are.
    let buttons = screen.buttons.iter().enumerate().map(|(at, one)| match at {
        0 => button(b, one).autofocus(),
        _ => button(b, one),
    });
    let bar = row().w_full().justify_center().gap(SPACE_S).pt(SPACE_S);
    let bar = bar.children(buttons.collect::<Vec<_>>());
    let over = Overlay::new("dialog", &screen.title)
        .width(440.0)
        .scrim(0.6)
        .picture(picture(b, screen, 56.0))
        .on_close(|app: &mut Installer, ev| ask(app, ev, Wizard::escape));
    let asks = screen.buttons.iter().any(|b| b.kind == Kind::Destructive);
    let over = if asks { over.alert() } else { over };
    // Open details can be taller than the window. The buttons stay.
    let content = col()
        .key("dialog-body")
        .w_full()
        .shrink()
        .min_h(0.0)
        .child(content);
    over.build(b, [content.scroll(ScrollSpec::default()), bar]);
}

fn blocks(b: &mut Build<'_, Installer>, all: &[Block], to: El) -> El {
    all.iter().fold(to, |to, one| to.child(block(b, one)))
}

fn block(b: &mut Build<'_, Installer>, block: &Block) -> El {
    let t = Theme::new(b.look);
    match block {
        Block::Choices(choices) => list(b, choices),
        Block::List { search, choices } => {
            let id = search.id;
            let find = TextField::new(id, &search.name, &search.value)
                .search()
                .placeholder(&search.name)
                .on_change(move |app, text, ev| ask(app, ev, |w| w.write(id, &text)))
                .on_enter(|app, ev| ask(app, ev, Wizard::enter))
                .build(b);
            let rows = match search.problem.is_empty() {
                true => {
                    let rows = list(b, choices);
                    scroll(b, &format!("{}-view", choices.id), rows)
                }
                false => {
                    let none = body(b, &search.problem).color(t.text_variant);
                    col().w_full().grow(1.0).center().child(none.role("status"))
                }
            };
            let all = col().w_full().gap(SPACE_M).grow(1.0).shrink().min_h(0.0);
            all.child(find).child(rows)
        }
        Block::Fields(all) => fields(b, all),
        Block::Switch(switch) => toggle(b, switch),
        Block::Notice(tone, words) => {
            let (color, role) = match tone {
                Tone::Info | Tone::Busy => (t.primary, "status"),
                Tone::Warning => (t.warning, "alert"),
                Tone::Error => (t.error, "alert"),
            };
            let sign = icon::symbolic(&name(tone.icon()), t.sp(20.0), color);
            let words = body(b, words).grow(1.0).shrink().min_w(0.0);
            let both = row().w_full().items_center().gap(SPACE_M).child(sign);
            notice(color, both.child(words)).role(role)
        }
        Block::Summary(facts) => summary(b, facts, 2),
        Block::Progress(progress) => bar(b, progress),
        Block::Slide(slide) => {
            let picture = slide
                .image
                .as_deref()
                .filter(|path| icon::is_colorful(path));
            let picture = picture.map(|path| icon::any(path, 128.0, t.text));
            let title = (!slide.title.is_empty())
                .then(|| words(&slide.title, t.title(), t.text).role("heading"));
            let line = (!slide.description.is_empty())
                .then(|| words(&slide.description, t.body(), t.text_variant));
            let both = [title, line].into_iter().flatten();
            let all = col().w_full().items_center().gap(SPACE_S);
            all.children(picture)
                .children(both.map(|e| e.w_full().align(Align::Center)))
        }
        Block::Key { key, code } => {
            let key = words(key, t.mono(t.large()), t.text).wrap_anywhere();
            let key = key.w_full().align(Align::Center).selectable(true);
            let code = squares(code, 184.0);
            let both = match b.width < NARROW {
                true => col().child(code).child(key),
                false => {
                    let key = col().grow(1.0).shrink().min_w(0.0).child(key);
                    row().child(code).child(key)
                }
            };
            let both = both.w_full().items_center().gap(SPACE_L);
            card(b, "", [both.padding(SPACE_S)]).radius(RADIUS_L)
        }
        Block::Code(code, link) => col()
            .w_full()
            .items_center()
            .gap(SPACE_S)
            .child(squares(code, 200.0))
            .child(words(link, t.mono(t.body()), t.text_variant)),
        Block::Buttons(all) => {
            let place = row().w_full().justify_center().gap(SPACE_S);
            place.children(all.iter().map(|one| button(b, one)))
        }
        Block::Details {
            id,
            title,
            open,
            blocks: inside,
        } => {
            let (id, on) = (*id, !open);
            let more = Button::new(id, title).tonal().expands(*open);
            let more = more.on_press(move |app, ev| ask(app, ev, |w| w.toggle(id, on)));
            let more = row().w_full().justify_center().child(more.build(b));
            let all = col().w_full().gap(SPACE_M).child(more);
            if !open {
                return all;
            }
            inside.iter().fold(all, |all, one| {
                all.child(match one {
                    // These are long.
                    Block::Summary(facts) => summary(b, facts, 1),
                    other => self::block(b, other),
                })
            })
        }
        Block::Text(paragraphs) => {
            let lines = paragraphs.iter().map(|paragraph| match paragraph {
                Paragraph::Heading(title) => words(title, t.label(), t.primary).role("heading"),
                Paragraph::Text(words) => body(b, words),
                Paragraph::Item(words) => body(b, words).pl(SPACE_M),
            });
            let lines = col().w_full().gap(SPACE_S).padding(SPACE_L).children(lines);
            let place = col()
                .w_full()
                .grow(1.0)
                .shrink()
                .min_h(0.0)
                .radius(RADIUS_L);
            place.fill(t.surface_low).child(scroll(b, "text", lines))
        }
        Block::Log(lines) => {
            let lines = words(lines, t.mono(t.small()), t.text_variant).selectable(true);
            let lines = col().w_full().padding(SPACE_M).child(lines);
            let place = col().w_full().h(200.0).radius(RADIUS_L).fill(t.surface_low);
            let place = place.role("group").label(words::say(words::LOG));
            place.child(scroll_end(b, "log", lines))
        }
    }
}

fn list(b: &Build<'_, Installer>, choices: &Choices) -> El {
    let id = choices.id;
    let list = choices.rows.iter().fold(
        RadioList::new(id, &choices.name).current(choices.current.as_deref()),
        |list, choice| {
            let item = ListItem::new(&choice.id, &choice.title)
                .detail(&choice.detail)
                .badge(&choice.badge)
                .enabled(choice.enabled);
            list.item(match choice.icon {
                Some(of) if choices.current.as_ref() == Some(&choice.id) => {
                    let t = Theme::new(b.look);
                    let (fill, sign) = match of {
                        Icon::Erase => (t.error, t.on_error),
                        _ => (t.primary, t.on_primary),
                    };
                    let sign = icon::symbolic(&name(of), 20.0, sign);
                    let circle = row().size(40.0, 40.0).radius(20.0).center();
                    item.leading(circle.fill(fill).child(sign))
                }
                Some(of) => item.leading(circle(b, of, 40.0)),
                None => item.low(),
            })
        },
    );
    list.on_select(move |app, row, ev| ask(app, ev, |w| w.pick(id, &row)))
        .build(b)
}

/// `all` in rows of so many, where the window is wide enough.
fn side_by_side(b: &Build<'_, Installer>, all: Vec<El>, columns: usize) -> El {
    let columns = if b.width < NARROW { 1 } else { columns };
    let mut rows = col().w_full().gap(SPACE_S);
    let mut all = all.into_iter().peekable();
    while all.peek().is_some() {
        let one = all.by_ref().take(columns);
        let one = one.map(|e| col().grow(1.0).shrink().flex_basis(0.0).min_w(0.0).child(e));
        rows = rows.child(row().w_full().items_start().gap(SPACE_S).children(one));
    }
    rows
}

fn summary(b: &Build<'_, Installer>, facts: &[Fact], columns: usize) -> El {
    let tiles = facts.iter().map(|fact| {
        let picture = circle(b, fact.icon, 40.0);
        tile(b, picture, &fact.name, &fact.value)
    });
    side_by_side(b, tiles.collect(), columns)
}

fn fields(b: &mut Build<'_, Installer>, all: &[Field]) -> El {
    const SHOWN: &str = "passwords-shown";
    let t = Theme::new(b.look);
    let shown = b.is_expanded(SHOWN);
    let fields = all.iter().map(|field| {
        let id = field.id;
        let why = format!("{id}-problem");
        let input = TextField::new(id, &field.name, &field.value)
            .labelled()
            .error(!field.problem.is_empty(), &why)
            .on_change(move |app: &mut Installer, text, ev| {
                ask(app, ev, |wizard| wizard.write(id, &text));
            })
            .on_enter(|app, ev| ask(app, ev, Wizard::enter));
        let eye = match shown {
            true => words::HIDE_PASSWORDS,
            false => words::SHOW_PASSWORDS,
        };
        let input = match field.secret {
            true => input.password(shown, words::say(eye), move |_, ev| {
                ev.set_expanded(SHOWN, !shown);
            }),
            false => input,
        };
        let both = col().w_full().gap(SPACE_XS).child(input.build(b));
        if field.problem.is_empty() {
            return both;
        }
        let problem = words(&field.problem, t.small(), t.error).key(why);
        both.child(problem.pl(SPACE_M).role("alert"))
    });
    let fields = fields.collect();
    side_by_side(b, fields, columns(all.len()))
}

fn toggle(b: &Build<'_, Installer>, switch: &Switch) -> El {
    let (id, on) = (switch.id, !switch.on);
    let item = ListItem::new(id, &switch.title).detail(&switch.detail);
    let item = if switch.check {
        item.check()
    } else {
        item.switch()
    };
    item.selected(switch.on)
        .on_press(move |app, ev| ask(app, ev, |wizard| wizard.toggle(id, on)))
        .build(b)
}

fn bar(b: &Build<'_, Installer>, progress: &Progress) -> El {
    let t = Theme::new(b.look);
    let step = words(&progress.step, t.label(), t.text).grow(1.0).shrink();
    let count = words(&progress.count, t.small(), t.text_variant);
    let both = row().w_full().items_center().gap(SPACE_M);
    let both = both.child(step.min_w(0.0)).child(count);
    let bar = progress_bar(b, &progress.step, progress.fraction);
    let inside = col().w_full().gap(SPACE_M).padding(SPACE_XS);
    card(b, "", [inside.child(both).child(bar)])
        .radius(RADIUS_L)
        .fill(t.surface_low)
}

fn squares(code: &Code, size: f32) -> El {
    let dark = |x: usize, y: usize| code.dark[y * code.across + x];
    qr_code(&code.name, size, code.across, dark).radius(SPACE_M)
}
