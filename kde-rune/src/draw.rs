//! The wizard's screens with the widgets of Plasma: the step in the header with a line of how
//! far it is, form cards, inline messages, and Back and Next in the footer.

use bootc_wizard::bootc_shared::branding::{LogoSource, logo_source};
use bootc_wizard::bootc_shared::offline::in_flatpak;
use bootc_wizard::icon::Icon;
use bootc_wizard::screen::{
    self, Block, Choices, Code, Fact, Field, Kind, Paragraph, Picture, Screen, Step, Switch, Tone,
};
use bootc_wizard::wizard::{Effect, Wizard};
use bootc_wizard::words;
use rune_plasma::rune::edit::{Key, KeyEvent};
use rune_plasma::rune::{
    Align, Color, El, LiveRegion, ScrollSpec, Shape, canvas, col, el, row, text,
};
use rune_plasma::{
    App, Build, Button, Dialog, Event, FormCard, InlineMessage, MessageKind, PickerList, RadioRow,
    Style, TextField, center_row, centered_page, check_row, expander_row, growing_view, heading,
    icon, label, progress_bar, radio_group, scroll_view, search_field, switch_row, units, wide_row,
    window,
};

/// How wide the name of a fact gets beside its value.
const NAME: f32 = 160.0;

/// How wide the cards are.
const WIDTH: f32 = 30.0 * units::GRID_UNIT;
/// Around a page, and between the parts of it.
const SIDE: f32 = units::GRID_UNIT;
const GAP: f32 = 12.0;

type B<'a> = Build<'a, Installer>;

pub struct Installer(pub Wizard);

/// The icon in colour. A folder of Breeze stands for a folder, not for what is done.
fn picture(b: &B<'_>, of: Icon, size: f32) -> El {
    let has = |name: &str| !name.starts_with("folder-") && icon::is_colourful(name);
    icon::colourful(&of.name("", has), size, Style::of(&b.look).text)
}

fn page_picture(b: &B<'_>, of: &Picture, size: f32) -> El {
    let (logo, of) = match of {
        Picture::Logo(logo, of) => (logo_source(logo, in_flatpak()), *of),
        Picture::Icon(of) => (LogoSource::None, *of),
    };
    let logo = match logo {
        LogoSource::File(path) => icon::file(&path, size),
        LogoSource::Theme(name) if icon::is_colourful(&name) || icon::is_colorful(&name) => {
            Some(icon::colourful(&name, size, Style::of(&b.look).text))
        }
        _ => None,
    };
    logo.unwrap_or_else(|| picture(b, of, size))
}

/// Does something in the wizard and then what it asks for.
pub fn ask(app: &mut Installer, ev: &mut Event<'_>, job: impl FnOnce(&mut Wizard)) {
    job(&mut app.0);
    for effect in app.0.effects() {
        match effect {
            Effect::Blur => ev.tx.blur(),
            Effect::Focus(key) => ev.focus(&key),
            // Only the rows that are seen are there, so the list is asked for its row.
            Effect::Scroll(key) => match key.split_once('-') {
                Some((list, row)) => center_row(ev, list, row),
                None => ev.tx.scroll_into_view(key),
            },
            Effect::Copy(text) => ev.tx.copy(text),
            Effect::CopySecret(text, stays) => {
                ev.tx.copy_secret(text, stays);
            }
            Effect::Say(title) => ev.tx.announce(title, LiveRegion::Polite),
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

    fn view(&self, b: &mut B<'_>) -> El {
        let root = window(b);
        let screen = self.0.screen();
        let page = page(b, &screen);
        if let Some(over) = self.0.dialog() {
            dialog(b, &over);
        }
        root.child(header(b, &screen))
            .child(page)
            .child(footer(b, &screen))
    }
}

/// Whether so much is on a page that its title goes to the header.
fn is_long(screen: &Screen) -> bool {
    screen.blocks.iter().any(|block| match block {
        Block::Fields(fields) => fields.len() > 3,
        Block::Summary(_) => true,
        block => fills(block),
    })
}

/// Whether it takes the room that is left and scrolls inside.
fn fills(block: &Block) -> bool {
    matches!(block, Block::List { .. } | Block::Text(_))
}

/// The strip at the top: the step, on a long page also the title, and a line that grows.
fn header(b: &B<'_>, screen: &Screen) -> El {
    let s = Style::of(&b.look);
    let mut all = col().w_full().items_center();
    if let Some(step) = screen.step {
        let words = text(step.words()).font(s.body()).color(s.disabled_text);
        all = all.child(words.mt(units::LARGE_SPACING));
    }
    if is_long(screen) {
        let words = col()
            .grow(1.0)
            .shrink()
            .min_w(0.0)
            .child(heading(b, 1, &screen.title).font(s.primary(1)))
            .child(label(b, &screen.line));
        let title = row()
            .w_full()
            .max_w(WIDTH)
            .items_center()
            .gap(GAP)
            .pt(units::SMALL_SPACING)
            .child(page_picture(b, &screen.picture, 48.0))
            .child(words);
        all = all.child(row().w_full().px(SIDE).justify_center().child(title));
    } else if screen.step.is_none() {
        return all;
    }
    let done = screen
        .step
        .map_or(0.0, |Step { at, of }| (at + 1) as f32 / of.max(1) as f32);
    let line = el().w_full().h(2.0).fill(s.header_line());
    let line = line.child(el().h(2.0).w_frac(done).fill(s.highlight));
    let all = all.gap(units::SMALL_SPACING).pb(units::LARGE_SPACING);
    col().w_full().fill(s.header).child(all).child(line)
}

fn page(b: &mut B<'_>, screen: &Screen) -> El {
    let place = format!("page-{}", screen.id);
    let page = col().w_full().grow(1.0).min_h(0.0);
    let content = col().w_full().gap(GAP);
    if !is_long(screen) {
        let s = Style::of(&b.look);
        let title = heading(b, 1, &screen.title).font(s.primary(1));
        let head = col()
            .w_full()
            .items_center()
            .gap(units::SMALL_SPACING)
            .pb(units::LARGE_SPACING)
            .child(page_picture(b, &screen.picture, 96.0).mb(GAP))
            .child(title.w_full().align(Align::Center))
            .child(label(b, &screen.line).w_full().align(Align::Center));
        let content = blocks(b, &screen.blocks, content.py(SIDE).child(head));
        let content = centered_page(b, &place, WIDTH, content);
        return page.px(SIDE).child(content);
    }
    let long = screen.blocks.iter().any(fills);
    let content = blocks(b, &screen.blocks, content.max_w(WIDTH));
    let page = page.px(SIDE).pt(SIDE).items_center();
    match long {
        true => page.child(content.grow(1.0).shrink().min_h(0.0)),
        false => {
            let content = col().w_full().items_center().child(content);
            page.child(scroll_view(b, &place, content))
        }
    }
}

fn blocks(b: &mut B<'_>, all: &[Block], to: El) -> El {
    all.iter().fold(to, |to, one| to.child(block(b, one)))
}

fn footer(b: &B<'_>, screen: &Screen) -> El {
    let mut bar = row().w_full().items_center().gap(units::MEDIUM_SPACING);
    let (back, rest): (Vec<_>, Vec<_>) = screen.buttons.iter().partition(|b| b.id == "back");
    for one in back {
        let one = button(b, one).icon("go-previous-symbolic");
        bar = bar.child(one.build(b));
    }
    bar = bar.child(el().grow(1.0));
    for one in rest {
        let goes_on = one.id == "next" && screen.step.is_some();
        let one = button(b, one);
        let one = match goes_on {
            true => one.icon_after("go-next-symbolic"),
            false => one,
        };
        bar = bar.child(one.build(b));
    }
    bar.padding(SIDE)
}

fn button(b: &B<'_>, of: &screen::Button) -> Button<Installer> {
    let s = Style::of(&b.look);
    let id = of.id;
    let button = Button::new(id, of.words.replace('&', "&&"))
        .enabled(of.enabled)
        .on_press(move |app: &mut Installer, ev| ask(app, ev, |wizard| wizard.press(id)));
    let button = match of.icon {
        Some(of) => button.icon(of.name("-symbolic", icon::exists)),
        None => button,
    };
    match of.kind {
        Kind::Plain => button,
        Kind::Suggested => button.tint(s.highlight),
        Kind::Destructive => button.tint(s.negative),
    }
}

/// The one that changes nothing is the last, where Plasma has its Cancel, and it has the
/// keyboard at first. The dialog of `rune_plasma` does that only for one with words of its
/// own, so the line is those words and never part of the content.
fn dialog(b: &mut B<'_>, screen: &Screen) {
    let picture = page_picture(b, &screen.picture, 48.0);
    let dialog = Dialog::new("dialog", &screen.title)
        .on_close(|app: &mut Installer, ev| ask(app, ev, Wizard::escape))
        .picture(picture)
        .text(&screen.line);
    let dialog = if screen.blocks.is_empty() {
        dialog
    } else {
        // As wide as the toolkit makes the line beside the picture, so both end at one margin.
        let wide = 400.0_f32.min(b.width - 4.0 * units::GRID_UNIT);
        let content = col().w(wide).px(units::LARGE_SPACING).gap(GAP);
        let content = match screen.blocks.as_slice() {
            // A long text scrolls in its own room, and the buttons stay under it.
            [one @ Block::Text(_)] => {
                let high = (b.height - 260.0).clamp(120.0, 360.0);
                let drawn = block(b, one);
                content.child(col().w_full().h(high).child(drawn))
            }
            all => blocks(b, all, content),
        };
        // Open details can be taller than the window. The buttons stay.
        let room = (b.height - 14.0 * units::GRID_UNIT).max(0.0);
        let body = col().key("dialog-body").max_h(room);
        dialog.content(body.scroll(ScrollSpec::default()).child(content))
    };
    let buttons = screen.buttons.iter().rev();
    let dialog = buttons.fold(dialog, |dialog, one| dialog.button(button(b, one)));
    dialog.build(b);
}

/// A part of a page: something on its own, or a card with rows.
fn block(b: &mut B<'_>, block: &Block) -> El {
    match block {
        Block::List { search, choices } => list(b, search, choices),
        Block::Notice(tone, words) => {
            let kind = match tone {
                Tone::Info | Tone::Busy => MessageKind::Information,
                Tone::Warning => MessageKind::Warning,
                Tone::Error => MessageKind::Error,
            };
            InlineMessage::new(kind, words).build(b)
        }
        Block::Progress(progress) => {
            let s = Style::of(&b.look);
            let step = label(b, &progress.step).grow(1.0).shrink().min_w(0.0);
            let count = label(b, &progress.count).color(s.disabled_text);
            let words = row().w_full().gap(GAP).child(step).child(count);
            let bar = progress_bar(b, &progress.step, progress.fraction);
            col().w_full().child(words).child(bar)
        }
        Block::Slide(slide) => {
            let picture = slide.image.as_deref();
            let picture = picture.and_then(|path| icon::file(path, 128.0));
            let title = (!slide.title.is_empty()).then(|| heading(b, 2, &slide.title));
            let line = (!slide.description.is_empty()).then(|| label(b, &slide.description));
            let words = [title, line].into_iter().flatten();
            let all = col().w_full().items_center().gap(GAP);
            all.children(picture)
                .children(words.map(|e| e.w_full().align(Align::Center)))
        }
        Block::Code(code, words) => {
            let s = Style::of(&b.look);
            let words = label(b, words).font(s.mono());
            let all = col().w_full().items_center().gap(units::LARGE_SPACING);
            all.child(squares(code, 200.0)).child(words)
        }
        Block::Buttons(all) => {
            let bar = row().w_full().justify_center().gap(units::MEDIUM_SPACING);
            all.iter()
                .fold(bar, |bar, one| bar.child(button(b, one).build(b)))
        }
        Block::Text(paragraphs) => {
            let s = Style::of(&b.look);
            let mut all = col().w_full().gap(units::LARGE_SPACING).padding(GAP);
            for paragraph in paragraphs {
                all = all.child(match paragraph {
                    Paragraph::Heading(words) => {
                        label(b, words).font(s.bold()).role("heading").level(2)
                    }
                    Paragraph::Text(words) => label(b, words),
                    Paragraph::Item(words) => label(b, words).pl(GAP),
                });
            }
            let place = col().w_full().grow(1.0).shrink().min_h(0.0).padding(1.0);
            let place = place.fill(s.view).border(1.0, s.frame_border());
            place.child(scroll_view(b, "text", all))
        }
        _ => {
            let rows = rows(b, block);
            rows.into_iter()
                .fold(FormCard::new(WIDTH), FormCard::row)
                .build(b)
        }
    }
}

/// A fact: its name, and its value at the end. The kit's `value_row` does not wrap a long
/// value in a dialog, and draws it over the name. A name can be a whole sentence with no
/// value.
fn fact_row(b: &B<'_>, fact: &Fact) -> El {
    let s = Style::of(&b.look);
    let name = text(fact.name.clone())
        .font(s.body())
        .color(s.disabled_text)
        .wrap();
    // Beside a value it leaves that the larger part.
    let name = match fact.value.is_empty() {
        true => name.grow(1.0),
        false => name.max_w(NAME),
    };
    let value = (!fact.value.is_empty()).then(|| {
        let value = text(fact.value.clone()).font(s.body()).color(s.text);
        let value = value.wrap_anywhere().align(Align::End).selectable(true);
        value.grow(1.0).shrink().min_w(0.0)
    });
    row()
        .w_full()
        .min_h(34.0)
        .items_center()
        .gap(GAP)
        .px(GAP)
        .py(units::SMALL_SPACING)
        .child(picture(b, fact.icon, 24.0))
        .child(name.shrink().min_w(0.0))
        .children(value)
}

/// What goes in a card, row by row.
fn rows(b: &mut B<'_>, block: &Block) -> Vec<El> {
    match block {
        Block::Choices(choices) => vec![radios(b, choices)],
        Block::Fields(all) => all.iter().map(|one| field(b, one)).collect(),
        Block::Switch(one) => vec![switch(b, one)],
        Block::Summary(facts) => facts.iter().map(|fact| fact_row(b, fact)).collect(),
        Block::Key { key, code } => {
            let s = Style::of(&b.look);
            let key = label(b, key).font(s.mono());
            let both = col().w_full().items_center().gap(GAP).padding(SIDE);
            vec![both.child(squares(code, 180.0)).child(key)]
        }
        Block::Details {
            id,
            title,
            open,
            blocks,
        } => {
            let id = *id;
            let more = expander_row(b, id, title, *open, move |app: &mut Installer, on, ev| {
                ask(app, ev, |wizard| wizard.toggle(id, on));
            });
            let mut all = vec![more];
            for inside in blocks.iter().filter(|_| *open) {
                all.extend(rows(b, inside));
            }
            all
        }
        Block::Log(lines) => {
            let s = Style::of(&b.look);
            let lines = label(b, lines).font(s.mono()).selectable(true);
            let lines = lines.w_full().role("log").label(words::say(words::LOG));
            let place = col().w_full().h(170.0).pl(GAP).py(units::SMALL_SPACING);
            vec![place.child(growing_view(b, "log", lines))]
        }
        other => vec![self::block(b, other)],
    }
}

fn list(b: &mut B<'_>, search: &Field, choices: &Choices) -> El {
    let (list, id) = (choices.id, search.id);
    let find = search_field(id, &search.name, &search.value)
        .on_change(move |app: &mut Installer, text, ev| ask(app, ev, |w| w.write(id, &text)))
        .on_submit(|app, ev| ask(app, ev, Wizard::enter))
        .build(b);
    // Rows with more than a name are few.
    let rows = if choices.rows.iter().any(|row| row.icon.is_some()) {
        let card = FormCard::new(WIDTH).row(radios(b, choices)).build(b);
        scroll_view(b, "list", card)
    } else {
        let names = choices.rows.iter();
        let names: Vec<_> = names.map(|r| (r.id.clone(), r.title.clone())).collect();
        let current = choices.current.clone().unwrap_or_default();
        PickerList::new(list, &choices.name, names, current)
            .empty(&search.problem)
            .on_choose(move |app: &mut Installer, row, ev| ask(app, ev, |w| w.pick(list, &row)))
            .build(b)
    };
    let all = col().w_full().grow(1.0).shrink().min_h(80.0).gap(GAP);
    all.child(find).child(rows)
}

fn radios(b: &B<'_>, choices: &Choices) -> El {
    let id = choices.id;
    let rows = choices.rows.iter().map(|choice| {
        let row = RadioRow::new(&choice.id, &choice.title)
            .description(&choice.detail)
            .badge(&choice.badge)
            .enabled(choice.enabled);
        match choice.icon {
            Some(of) => row.icon(picture(b, of, 32.0)),
            None => row,
        }
    });
    let current = choices.current.as_deref().unwrap_or("");
    let pick = move |app: &mut Installer, row: String, ev: &mut Event<'_>| {
        ask(app, ev, |wizard| wizard.pick(id, &row));
    };
    radio_group(b, id, &choices.name, rows, current, pick)
}

fn field(b: &B<'_>, of: &Field) -> El {
    const SHOWN: &str = "passwords-shown";
    let (id, wrong) = (of.id, !of.problem.is_empty());
    let field = TextField::new(id, &of.name, &of.value)
        .problem(wrong)
        .on_change(move |app: &mut Installer, text, ev| ask(app, ev, |w| w.write(id, &text)))
        .on_submit(|app, ev| ask(app, ev, Wizard::enter));
    let field = if of.secret {
        let shown = b.is_expanded(SHOWN);
        let words = if shown {
            words::HIDE_PASSWORDS
        } else {
            words::SHOW_PASSWORDS
        };
        field.secret(shown, words::say(words), move |_, ev| {
            ev.set_expanded(SHOWN, !shown);
        })
    } else {
        field
    };
    let mut content = col().w_full().gap(units::SMALL_SPACING);
    content = content.child(field.build(b));
    if wrong {
        let color = Style::of(&b.look).negative;
        content = content.child(label(b, &of.problem).color(color).role("alert"));
    }
    wide_row(b, &of.name, content)
}

fn switch(b: &B<'_>, of: &Switch) -> El {
    let id = of.id;
    let words = (of.title.as_str(), of.detail.as_str());
    let set = move |app: &mut Installer, on, ev: &mut Event<'_>| {
        ask(app, ev, |wizard| wizard.toggle(id, on));
    };
    match of.check {
        true => check_row(b, id, words, of.on, set),
        false => switch_row(b, id, words, of.on, set),
    }
}

fn squares(code: &Code, size: f32) -> El {
    let one = size / code.across.max(1) as f32;
    let all = Shape::new().rect([0.0, 0.0, size, size], Color::WHITE);
    let all = code.runs().into_iter().fold(all, |all, (x, y, long)| {
        let place = [x as f32, y as f32, long as f32, 1.0].map(|at| at * one);
        all.rect(place, Color::BLACK)
    });
    canvas(all).size(size, size).role("img").label(&code.name)
}
