//! The wizard's screens with Granite's widgets, laid out as elementary's own installer: a large
//! picture and the title at the left, what there is to do at the right, and dots for the pages
//! between the buttons at the bottom.

use bootc_wizard::icon::Icon;
use bootc_wizard::screen::{
    Block, Choices, Code, Fact, Field, Kind, Paragraph, Picture, Progress, Screen, Step, Switch,
    Tone,
};
use bootc_wizard::wizard::{Effect, Wizard};
use bootc_wizard::words;
use rune_pantheon::rune::edit::Key;
use rune_pantheon::rune::{
    Color, El, KeyEvent, LiveRegion, ScrollSpec, Shape, canvas, col, el, row,
};
use rune_pantheon::{
    App, Build, Button, ButtonStyle, CheckButton, Entry, Event, HEADER_HEIGHT, HeaderLabel, Label,
    ListBox, ListRow, LogView, MessageDialog, ProgressBar, Style, icon, scrolled, window,
};

/// Between two things, and between two parts.
const GAP: f32 = 12.0;
const PART: f32 = 24.0;
/// The widest that a page and one part of it get.
const WIDEST: f32 = 1040.0;
const WIDTH: f32 = 560.0;
/// How high the buttons at the bottom are, with what is around them.
const BAR: f32 = 52.0;

pub struct Installer(pub Wizard);

pub fn add_icons() {
    icon::add(Icon::built_in());
}

/// The name of the icon in elementary's theme, or of the one that is built in.
fn name(of: Icon) -> String {
    of.name("", icon::is_colorful)
}

fn picture(b: &Build<'_, Installer>, of: Icon, size: f32) -> El {
    icon::colorful(&name(of), size, &Style::new(b.look))
}

fn logo(of: &Picture) -> String {
    match of {
        Picture::Logo(name, _) if icon::is_colorful(name) => name.clone(),
        Picture::Logo(_, of) | Picture::Icon(of) => name(*of),
    }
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
        let page = page(b, &screen);
        if let Some(over) = self.0.dialog() {
            dialog(b, &over);
        }
        window(b, &self.0.window_title(), page)
    }
}

/// Whether a page has nothing to fill in or to check. It has no two sides then.
fn is_plain(screen: &Screen) -> bool {
    screen.blocks.iter().all(|block| {
        matches!(
            block,
            Block::Notice(..)
                | Block::Progress(_)
                | Block::Slide(_)
                | Block::Buttons(_)
                | Block::Details { .. }
        )
    })
}

fn page(b: &mut Build<'_, Installer>, screen: &Screen) -> El {
    let place = format!("page-{}", screen.id);
    let high = (b.height - HEADER_HEIGHT - BAR).max(0.0);
    let is_list = |block: &Block| matches!(block, Block::List { .. });
    let middle = |content: El| {
        let content = content.w_full().max_w(WIDTH);
        let place = col().w_full().min_h(high).px(PART).py(PART);
        place.items_center().justify_center().child(content)
    };
    let content = if is_plain(screen) {
        let all = col().gap(PART).child(head(b, screen, true));
        let all = blocks(b, &screen.blocks, true, all);
        scrolled(b, &place, false, middle(all))
    } else {
        let side = middle(head(b, screen, false)).pr(0.0);
        let side = col().h_full().w_frac(0.42).child(side);
        let all = blocks(b, &screen.blocks, false, col().gap(GAP));
        let content = if screen.blocks.iter().any(is_list) {
            // The list scrolls, and what is around it stays.
            let all = all.w_full().max_w(WIDTH).grow(1.0).shrink().min_h(0.0);
            let place = col().w_full().items_center().px(PART).py(PART);
            place.grow(1.0).shrink().min_h(0.0).child(all)
        } else {
            scrolled(b, &place, false, middle(all))
        };
        let content = col().h_full().grow(1.0).shrink().min_w(0.0).child(content);
        let both = row().w_full().h_full().max_w(WIDEST);
        both.child(side).child(content)
    };
    let content = col().w_full().grow(1.0).shrink().min_h(0.0).child(content);
    let content = content.items_center();
    let all = col().w_full().h_full().child(content);
    all.child(buttons(b, screen))
}

/// The picture, the title and the line of a page.
fn head(b: &Build<'_, Installer>, screen: &Screen, alone: bool) -> El {
    let s = Style::new(b.look);
    let title = HeaderLabel::title(&screen.title).centered().build(b);
    let title = if alone {
        title.font(s.title_1())
    } else {
        title
    };
    let line = Label::new(&screen.line).large().dim().centered().build(b);
    let words = col().w_full().gap(6.0).child(title).child(line);
    // Smaller where more is shown under it.
    let is_open = |block: &Block| matches!(block, Block::Details { open: true, .. });
    let small = alone && screen.blocks.iter().any(is_open);
    let size = if small { 64.0 } else { 128.0 };
    let picture = icon::colorful(&logo(&screen.picture), size, &s);
    let all = col().w_full().items_center().gap(GAP);
    all.child(picture).child(words)
}

fn button(of: &bootc_wizard::screen::Button) -> Button<Installer> {
    let id = of.id;
    let style = match of.kind {
        Kind::Plain => ButtonStyle::Regular,
        Kind::Suggested => ButtonStyle::Suggested,
        Kind::Destructive => ButtonStyle::Destructive,
    };
    Button::new(id, &of.words)
        .style(style)
        .min_width(86.0)
        .enabled(of.enabled)
        .on_press(move |app, ev| ask(app, ev, |wizard| wizard.press(id)))
}

/// Back, the dots and the rest, as in elementary's Onboarding.
fn buttons(b: &Build<'_, Installer>, screen: &Screen) -> El {
    let part = || row().gap(6.0).items_center().grow(1.0).flex_basis(0.0);
    let (back, rest): (Vec<_>, Vec<_>) = screen.buttons.iter().partition(|b| b.id == "back");
    let build = |all: Vec<&bootc_wizard::screen::Button>| {
        let all = all.into_iter().map(|one| button(one).build(b));
        all.collect::<Vec<_>>()
    };
    let bar = row().w_full().h(BAR).items_center().gap(GAP).px(GAP);
    let bar = bar.child(part().children(build(back)));
    let bar = match screen.step {
        Some(step) => bar.child(dots(b, step)),
        None => bar,
    };
    bar.child(part().justify_end().children(build(rest)))
}

fn dots(b: &Build<'_, Installer>, step: Step) -> El {
    let s = Style::new(b.look);
    let dots = row().items_center().gap(8.0);
    let dots = dots.role("img").label(step.words());
    (0..step.of).fold(dots, |dots, at| {
        let color = match at.cmp(&step.at) {
            std::cmp::Ordering::Less => s.accent.alpha(0.45),
            std::cmp::Ordering::Equal => s.accent,
            std::cmp::Ordering::Greater => s.tint(0.2),
        };
        dots.child(el().size(8.0, 8.0).radius(4.0).fill(color))
    })
}

/// What a question has above and below what it asks about.
const ASKED_AROUND: f32 = 200.0;

fn dialog(b: &mut Build<'_, Installer>, screen: &Screen) {
    let all = blocks(b, &screen.blocks, false, col().w_full().gap(GAP).pt(6.0));
    // The kit's dialog does not scroll. This leaves room for its title and buttons.
    let high = (b.height - ASKED_AROUND).max(120.0);
    let content = match screen.blocks.as_slice() {
        // A text has its own scroll.
        [Block::Text(_)] => all,
        // Not `scrolled`, which takes the height it gets and here would get none.
        _ => {
            let place = col().key("asked").w_full().max_h(high);
            place.scroll(ScrollSpec::default()).child(all)
        }
    };
    let all = MessageDialog::new("dialog", logo(&screen.picture), &screen.title, &screen.line)
        .on_close(|app: &mut Installer, ev| ask(app, ev, Wizard::escape));
    let all = match screen.blocks.is_empty() {
        true => all,
        false => all.content(content),
    };
    let buttons = screen.buttons.iter().map(button).enumerate();
    // The first keeps things as they are.
    let buttons = buttons.map(|(at, one)| if at == 0 { one.first() } else { one });
    buttons.fold(all, MessageDialog::button).show(b);
}

fn blocks(b: &mut Build<'_, Installer>, all: &[Block], centred: bool, to: El) -> El {
    all.iter().fold(to, |to, one| {
        let drawn = block(b, one, centred);
        to.child(drawn)
    })
}

fn block(b: &mut Build<'_, Installer>, block: &Block, centred: bool) -> El {
    let s = Style::new(b.look);
    let middle = |e: El| if centred { e.justify_center() } else { e };
    match block {
        Block::Choices(choices) => s.card(list(choices).fits().build(b)),
        Block::List { search, choices } => {
            let rows = match search.problem.is_empty() {
                true => list(choices).build(b),
                false => {
                    let none = Label::new(&search.problem).dim().centered().build(b);
                    let place = col().w_full().grow(1.0).px(GAP).justify_center();
                    place.child(none.role("status"))
                }
            };
            let rows = s.card(rows).grow(1.0).shrink();
            let all = col().w_full().gap(GAP).grow(1.0).shrink().min_h(0.0);
            all.child(find(b, search)).child(rows)
        }
        Block::Fields(all) => fields(b, all),
        Block::Switch(switch) => check(b, switch),
        Block::Notice(tone, words) => notice(b, *tone, words),
        Block::Summary(facts) => summary(b, facts),
        Block::Progress(progress) => bar(b, progress),
        Block::Slide(slide) => {
            let picture = slide
                .image
                .as_deref()
                .filter(|path| icon::is_colorful(path));
            let picture = picture.map(|path| icon::colorful(path, 128.0, &s));
            let title = (!slide.title.is_empty())
                .then(|| HeaderLabel::title(&slide.title).centered().build(b));
            let line = (!slide.description.is_empty())
                .then(|| Label::new(&slide.description).centered().build(b));
            let all = col().w_full().items_center().gap(6.0);
            all.children(picture).children(title).children(line)
        }
        Block::Key { key, code } => {
            let key = Label::new(key).mono().centered().build(b);
            let all = col().w_full().items_center().gap(GAP).px(GAP).py(GAP);
            s.card(all.child(squares(code, 200.0)).child(key))
        }
        Block::Code(code, words) => {
            let words = Label::new(words).mono().centered().build(b);
            let all = col().w_full().items_center().gap(6.0);
            all.child(squares(code, 200.0)).child(words)
        }
        Block::Buttons(all) => {
            let all: Vec<_> = all.iter().map(|one| button(one).build(b)).collect();
            middle(row().w_full().flex_wrap().gap(6.0)).children(all)
        }
        Block::Details {
            id,
            title,
            open,
            blocks: inside,
        } => {
            let more = expander(b, id, title, *open);
            let all = col().w_full().gap(GAP);
            let all = all.child(middle(row().w_full()).child(more));
            match open {
                true => blocks(b, inside, false, all),
                false => all,
            }
        }
        Block::Text(paragraphs) => {
            let mut all = col().w_full().gap(6.0).px(GAP).py(GAP);
            for paragraph in paragraphs {
                all = all.child(match paragraph {
                    Paragraph::Heading(words) => HeaderLabel::new(words).build(b),
                    Paragraph::Text(words) => Label::new(words).build(b),
                    Paragraph::Item(words) => Label::new(words).build(b).pl(GAP),
                });
            }
            // What is under it stays in the window.
            let high = (b.height - HEADER_HEIGHT - BAR - 90.0).max(120.0);
            s.card(scrolled(b, "text", false, all)).h(high)
        }
        Block::Log(text) => {
            let log = LogView::new("log", words::say(words::LOG), text).build(b);
            s.card(log.px(GAP).py(6.0)).h(200.0)
        }
    }
}

fn find(b: &Build<'_, Installer>, search: &Field) -> El {
    let id = search.id;
    Entry::new(id, &search.name, &search.value)
        .search()
        .placeholder(&search.name)
        .on_change(move |app: &mut Installer, text, ev| ask(app, ev, |w| w.write(id, &text)))
        .on_submit(|app, ev| ask(app, ev, Wizard::enter))
        .build(b)
}

fn list(choices: &Choices) -> ListBox<Installer> {
    let rows = choices.rows.iter().map(|choice| {
        ListRow::new(&choice.id, &choice.title)
            .icon(choice.icon.map(name).unwrap_or_default())
            .detail(&choice.detail)
            .badge(&choice.badge)
            .enabled(choice.enabled)
    });
    let id = choices.id;
    let list = ListBox::new(id, &choices.name, rows)
        .on_select(move |app: &mut Installer, row, ev| ask(app, ev, |w| w.pick(id, &row)));
    match &choices.current {
        Some(current) => list.current(current),
        None => list,
    }
}

/// Each with its name above, and what is wrong with it below.
fn fields(b: &Build<'_, Installer>, all: &[Field]) -> El {
    const SHOWN: &str = "passwords-shown";
    let shown = b.is_expanded(SHOWN);
    let rows = all.iter().map(|field| {
        let id = field.id;
        let entry = Entry::new(id, &field.name, &field.value)
            .wrong(!field.problem.is_empty())
            .on_change(move |app: &mut Installer, text, ev| ask(app, ev, |w| w.write(id, &text)))
            .on_submit(|app, ev| ask(app, ev, Wizard::enter));
        let entry = if field.secret {
            let (sign, words) = match shown {
                true => ("view-conceal-symbolic", words::HIDE_PASSWORDS),
                false => ("view-reveal-symbolic", words::SHOW_PASSWORDS),
            };
            let words = words::say(words);
            let flip = move |_: &mut _, ev: &mut Event<'_>| ev.set_expanded(SHOWN, !shown);
            entry
                .secret(!shown)
                .end_icon(format!("{id}-show"), sign, words, flip)
        } else {
            entry
        };
        let name = HeaderLabel::new(&field.name).build(b).a11y_hidden();
        let all = col().w_full().child(name).child(entry.build(b));
        match field.problem.is_empty() {
            true => all,
            false => all.child(Label::new(&field.problem).error().build(b).pt(3.0)),
        }
    });
    col().w_full().gap(6.0).children(rows)
}

fn check(b: &Build<'_, Installer>, switch: &Switch) -> El {
    let id = switch.id;
    let check = CheckButton::new(id, &switch.title, switch.on)
        .on_toggle(move |app: &mut Installer, on, ev| ask(app, ev, |w| w.toggle(id, on)));
    let all = col().w_full().gap(3.0).child(check.build(b));
    match switch.detail.is_empty() {
        true => all,
        false => all.child(Label::new(&switch.detail).dim().build(b).pl(21.0)),
    }
}

/// A bar with words (`GtkInfoBar`).
fn notice(b: &Build<'_, Installer>, tone: Tone, words: &str) -> El {
    let s = Style::new(b.look);
    let (color, role) = match tone {
        Tone::Info | Tone::Busy => (s.accent, "status"),
        Tone::Warning => (s.warning, "alert"),
        Tone::Error => (s.error, "alert"),
    };
    let words = Label::new(words).build(b);
    let words = words.grow(1.0).shrink().min_w(0.0);
    row()
        .w_full()
        .items_center()
        .gap(GAP)
        .px(GAP)
        .py(9.0)
        .radius(6.0)
        .fill(color.alpha(0.15))
        .border(1.0, color.alpha(0.4))
        .role(role)
        .child(picture(b, tone.icon(), 24.0))
        .child(words)
}

fn summary(b: &Build<'_, Installer>, facts: &[Fact]) -> El {
    let s = Style::new(b.look);
    let rows = facts.iter().enumerate().map(|(at, fact)| {
        let name = Label::new(&fact.name).dim().build(b);
        // A name can be a whole sentence with no value.
        let (name, value) = match fact.value.is_empty() {
            true => (name.grow(1.0).shrink().min_w(0.0), None),
            false => {
                // An image reference has no space to break at.
                let value = Label::new(&fact.value).selectable().build(b);
                let value = value.wrap_anywhere().grow(1.0).shrink().min_w(0.0);
                (name.w(104.0 * s.look.text_scale), Some(value))
            }
        };
        let line = row().w_full().items_center().gap(GAP).px(GAP).py(6.0);
        let line = line.border_sides([f32::from(at > 0), 0.0, 0.0, 0.0], s.tint(0.08));
        line.child(picture(b, fact.icon, 24.0))
            .child(name)
            .children(value)
    });
    s.card(col().w_full().children(rows))
}

fn bar(b: &Build<'_, Installer>, progress: &Progress) -> El {
    let step = Label::new(&progress.step).build(b);
    let count = Label::new(&progress.count).dim().short().build(b);
    let words = row().w_full().items_center().gap(GAP);
    let words = words.child(step.grow(1.0).shrink().min_w(0.0)).child(count);
    let bar = ProgressBar::new("progress", &progress.step, progress.fraction).build(b);
    col().w_full().gap(6.0).child(words).child(bar)
}

fn expander(b: &Build<'_, Installer>, id: &'static str, words: &str, open: bool) -> El {
    let arrow = match open {
        true => "pan-down-symbolic",
        false => "pan-end-symbolic",
    };
    row()
        .key(id)
        .role("button")
        .label(words)
        .expanded(open)
        .focusable(true)
        .items_center()
        .gap(3.0)
        .child(icon::symbolic(arrow, 16.0, Style::new(b.look).fg))
        .child(Label::new(words).short().build(b).a11y_hidden())
        .on_press(b.press(move |app, ev| ask(app, ev, |w| w.toggle(id, !open))))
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
