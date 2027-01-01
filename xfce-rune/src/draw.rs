//! The wizard's screens with the widgets of Xfce: a heading with a picture on white, as Xfce's
//! own dialogs have it, the trawl line of this frontend, and the buttons at the bottom right.

use std::f32::consts::TAU;
use std::path::PathBuf;
use std::sync::OnceLock;

use bootc_wizard::icon::Icon;
use bootc_wizard::screen::{
    Block, Choices, Code, Fact, Field, Kind, Paragraph, Picture, Screen, Step, Switch, Tone,
};
use bootc_wizard::wizard::{Effect, Wizard};
use bootc_wizard::words;
use rune_xfce::rune::edit::Key;
use rune_xfce::rune::{
    Align, Color, El, GridTrack, KeyEvent, LineCap, ScrollSpec, Shape, canvas, col, el, row,
};
use rune_xfce::{
    App, Build, Button, CheckButton, Dialog, Entry, Event, ListBox, ListRow, LogView, Style,
    SystemLook, bold, dim, error, grid, icon, label, mono, scrolled, small, title, window,
};

/// The room at the sides of the window, and between two things.
const SIDE: f32 = 24.0;
const GAP: f32 = 12.0;
/// The colour of the frontend, which is not the theme's.
const SONAR: u32 = 0x2ec4b6;

/// The themes that Xfce comes with in the distributions, the best first.
pub fn add_icons() {
    const FOLDERS: &[&str] = &[
        "apps/48",
        "devices/48",
        "places/48",
        "mimes/48",
        "actions/48",
        "status/48",
        "categories/48",
        "emblems/48",
        "preferences/48",
        "actions/24",
        "status/24",
        "emblems/24",
    ];
    for theme in ["elementary-xfce", "elementary"] {
        icon::add_colorful_theme(theme, FOLDERS);
    }
    icon::add(Icon::built_in());
}

fn picture(b: &Build<'_, Installer>, of: Icon, size: f32) -> El {
    let color = Style::of(b).fg;
    if b.look.high_contrast {
        let has = |name: &str| icon::lookup(name).is_some();
        return icon::symbolic(&of.name("-symbolic", has), size, color);
    }
    icon::any(&of.name("", icon::is_colorful), size, color)
}

/// Whether `xsettings.xml` names a dark GTK theme, as Xfce's Appearance settings write it.
/// `None` when the file names no theme.
pub fn names_dark_theme(xml: &str) -> Option<bool> {
    let theme = setting(xml, "ThemeName")?;
    Some(theme.to_ascii_lowercase().ends_with("-dark"))
}

/// The value of a property of `xsettings.xml`. `None` when it is absent or empty.
fn setting<'a>(xml: &'a str, name: &str) -> Option<&'a str> {
    let name = format!("name=\"{name}\"");
    let line = xml.lines().find(|l| l.contains(&name))?;
    line.split("value=\"").nth(1)?.split('"').next()
}

/// The scale of the window on X11, from the `xsettings.xml` files, the first first. Xfce does
/// 200 % with its window scaling factor, which the toolkit doesn't read: it takes the DPI only.
/// `None` without window scaling, so that the toolkit finds the scale by itself. As it then
/// doesn't read the DPI any more, that is in the scale.
pub fn x11_scale(files: &[String]) -> Option<f64> {
    let number = |name| {
        let value = files.iter().find_map(|xml| setting(xml, name))?;
        value.parse::<i32>().ok()
    };
    let factor = number("WindowScalingFactor").filter(|&factor| factor > 1)?;
    let dpi = number("DPI").filter(|&dpi| dpi > 0).unwrap_or(96);
    Some(f64::from(factor) * f64::from(dpi) / 96.0)
}

/// The user's `xsettings.xml`, then the system's (`/run/host` in a Flatpak).
fn xsettings() -> Vec<String> {
    const FILE: &str = "xfce4/xfconf/xfce-perchannel-xml/xsettings.xml";
    let var = |name| std::env::var_os(name).map(PathBuf::from);
    let home = var("HOME").map(|home| home.join(".config"));
    let user = var("HOST_XDG_CONFIG_HOME").or(home);
    let system = ["/run/host/etc/xdg", "/etc/xdg"].map(PathBuf::from);
    let files = user.into_iter().chain(system);
    files
        .filter_map(|dir| std::fs::read_to_string(dir.join(FILE)).ok())
        .collect()
}

/// Gives Xfce's window scaling to the toolkit, which reads `WINIT_X11_SCALE_FACTOR` on X11 and
/// nowhere else. One that the user has set stays.
///
/// # Safety
///
/// It writes the environment, so no other thread may run yet.
pub unsafe fn scale_as_xfce() {
    const VAR: &str = "WINIT_X11_SCALE_FACTOR";
    if std::env::var_os(VAR).is_none()
        && let Some(scale) = x11_scale(&xsettings())
    {
        // SAFETY: the caller has no other thread.
        unsafe { std::env::set_var(VAR, scale.to_string()) };
    }
}

/// Xfce's dark themes don't reach the toolkit: Xfce says nothing to the portal that it asks.
fn dark_theme() -> bool {
    static DARK: OnceLock<bool> = OnceLock::new();
    *DARK.get_or_init(|| {
        let mut files = xsettings().into_iter();
        files
            .find_map(|xml| names_dark_theme(&xml))
            .unwrap_or(false)
    })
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
            Effect::Close => ev.close(),
        }
    }
}

pub struct Installer(pub Wizard);

impl App for Installer {
    fn look(&self, mut system: SystemLook) -> SystemLook {
        system.dark |= dark_theme();
        system
    }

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
        window(b, page)
    }
}

/// Xfce's progress bar. `ProgressBar` of the kit also writes the percentage over it, faint and
/// next to the step's "5 of 8".
fn bar(b: &Build<'_, Installer>, label: &str, fraction: f32) -> El {
    let s = Style::of(b);
    let fraction = fraction.clamp(0.0, 1.0);
    // The edge is half of the bar. In the dark, GTK's dark blue and darker edge are lost in the
    // trough, so both take the lighter selection colour.
    let (trough, color, edge) = match s.look.dark {
        true => (0x282828, s.focus_border, s.focus_border),
        false => (0xe1dedb, s.selected, Color::srgb(0x185fb4)),
    };
    let done = el()
        .key("progress-done")
        .grid_place(0, 1, 0, 1)
        .h(4.0)
        .radius(1.5)
        .fill(color)
        .border(1.0, edge);
    let all = row()
        .key("progress")
        .w_full()
        .h(4.0)
        .grid_columns(&[
            GridTrack::new(0.0, fraction),
            GridTrack::new(0.0, 1.0 - fraction),
        ])
        .radius(3.0)
        .fill(Color::srgb(trough))
        .border(1.0, s.borders)
        .role("progressbar")
        .label(label.to_owned())
        .a11y_value(format!("{:.0}%", fraction * 100.0));
    if fraction > 0.0 { all.child(done) } else { all }
}

/// A page with nothing to fill in is in the middle, around a large picture.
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
    let mut all = col().w_full().h_full();
    if let Some(step) = screen.step {
        all = all.child(trawl(b, step));
    }
    if is_plain(screen) {
        let words = |e: El| row().w_full().justify_center().child(e.center());
        let head = col()
            .w_full()
            .items_center()
            .gap(8.0)
            .child(logo(b, &screen.picture, 96.0).mb(GAP))
            .child(words(title(b, &screen.title)))
            .child(words(label(b, &screen.line)));
        let content = col()
            .w_full()
            .max_w(520.0)
            .gap(2.0 * GAP)
            .py(SIDE)
            .child(head);
        let content = blocks(b, &screen.blocks, true, content);
        // It scrolls when the details are open, and is in the middle otherwise.
        let content = col().w_full().px(SIDE).items_center().child(content);
        let middle = col()
            .w_full()
            .min_h((b.height - 110.0).max(0.0))
            .justify_center()
            .child(content);
        all = all.child(scrolled(b, &place, false, middle));
    } else {
        all = all.child(heading(b, screen));
        let content = col().w_full().px(SIDE).py(18.0).gap(GAP);
        let content = blocks(b, &screen.blocks, false, content);
        all = if screen
            .blocks
            .iter()
            .any(|b| matches!(b, Block::List { .. }))
        {
            // The list scrolls, and what is around it stays.
            all.child(content.grow(1.0).shrink().min_h(0.0))
        } else {
            all.child(scrolled(b, &place, false, content))
        };
    }
    all.child(buttons(b, screen))
}

/// The heading of an Xfce dialog (`XfceTitledDialog`).
fn heading(b: &Build<'_, Installer>, screen: &Screen) -> El {
    let s = Style::of(b);
    let words = col()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .gap(2.0)
        .child(title(b, &screen.title))
        .child(label(b, &screen.line));
    row()
        .w_full()
        .items_center()
        .gap(16.0)
        .px(SIDE)
        .py(GAP)
        .fill(s.base)
        .border_sides([1.0, 0.0, 1.0, 0.0], s.borders)
        .child(logo(b, &screen.picture, 48.0))
        .child(words)
}

fn logo(b: &Build<'_, Installer>, picture_of: &Picture, size: f32) -> El {
    match picture_of {
        Picture::Icon(of) => picture(b, *of, size),
        Picture::Logo(name, of) => match icon::is_colorful(name) {
            true => icon::any(name, size, Style::of(b).fg),
            false => picture(b, *of, size),
        },
    }
}

fn button(of: &bootc_wizard::screen::Button) -> Button<Installer> {
    let id = of.id;
    let button = Button::new(id, &of.words)
        .enabled(of.enabled)
        .on_press(move |app, ev| ask(app, ev, |wizard| wizard.press(id)));
    match of.kind {
        Kind::Plain => button,
        Kind::Suggested => button.suggested(),
        Kind::Destructive => button.destructive(),
    }
}

/// Back is at the start, and the rest at the end.
fn buttons(b: &Build<'_, Installer>, screen: &Screen) -> El {
    let mut bar = row().w_full().items_center().gap(8.0).px(SIDE).py(GAP);
    let (back, rest): (Vec<_>, Vec<_>) = screen.buttons.iter().partition(|b| b.id == "back");
    for one in back {
        bar = bar.child(button(one).build(b));
    }
    bar = bar.child(row().grow(1.0));
    for one in rest {
        bar = bar.child(button(one).build(b));
    }
    bar
}

fn dialog(b: &mut Build<'_, Installer>, screen: &Screen) {
    let words = col()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .gap(GAP)
        .child(label(b, &screen.line));
    let words = blocks(b, &screen.blocks, false, words);
    let top = row()
        .w_full()
        .items_start()
        .gap(16.0)
        .px(6.0)
        .py(6.0)
        .child(logo(b, &screen.picture, 48.0))
        .child(words);
    // Open details can be taller than the window. The title and the buttons stay.
    let room = (b.height - 200.0).max(80.0);
    let body = col().key("dialog-body").w_full().max_h(room);
    let top = body.scroll(ScrollSpec::default()).child(top);
    let mut bar = row().w_full().justify_end().gap(8.0);
    for (at, one) in screen.buttons.iter().enumerate() {
        let one = button(one);
        // The first keeps things as they are.
        let one = if at == 0 { one.autofocus() } else { one };
        bar = bar.child(one.build(b));
    }
    let content = col().w_full().gap(GAP).child(top).child(bar);
    let dialog = Dialog::new(&screen.title, 460.0)
        .on_close(|app: &mut Installer, ev| ask(app, ev, Wizard::escape));
    let asks = screen.buttons.iter().any(|b| b.kind == Kind::Destructive);
    let dialog = if asks { dialog.urgent() } else { dialog };
    dialog.build(b, content);
}

fn blocks(b: &mut Build<'_, Installer>, all: &[Block], centred: bool, to: El) -> El {
    // The fields may be in more than one block. Their names are one column all the same.
    let names: Vec<&str> = all
        .iter()
        .filter_map(|one| match one {
            Block::Fields(fields) => Some(fields),
            _ => None,
        })
        .flatten()
        .map(|field| field.name.as_str())
        .collect();
    all.iter().fold(to, |to, one| {
        let drawn = block(b, one, centred, &names);
        to.child(drawn)
    })
}

fn block(b: &mut Build<'_, Installer>, block: &Block, centred: bool, names: &[&str]) -> El {
    match block {
        Block::Choices(choices) => framed(b, list(choices, b).fits().build(b)),
        Block::List { search, choices } => {
            let id = search.id;
            let entry = Entry::new(id, &search.name, &search.value)
                .search()
                .placeholder(&search.name)
                .on_change(move |app, text, ev| ask(app, ev, |w| w.write(id, &text)))
                .on_enter(|app, ev| ask(app, ev, Wizard::enter))
                .build(b);
            let rows = match search.problem.is_empty() {
                true => list(choices, b).build(b),
                false => {
                    let none = dim(b, &search.problem).role("status");
                    let fill = Style::of(b).base;
                    col().w_full().grow(1.0).fill(fill).center().child(none)
                }
            };
            let rows = framed(b, rows).grow(1.0).shrink().min_h(80.0);
            let all = col().w_full().gap(GAP).grow(1.0).shrink().min_h(0.0);
            all.child(entry).child(rows)
        }
        Block::Fields(all) => fields(b, all, names),
        Block::Switch(switch) => check(b, switch),
        Block::Notice(tone, words) => notice(b, *tone, words),
        Block::Summary(facts) => summary(b, facts),
        Block::Progress(progress) => {
            let step = label(b, &progress.step).grow(1.0).shrink().min_w(0.0);
            let words = row().w_full().items_center().gap(GAP).child(step);
            let words = words.child(dim(b, &progress.count));
            let bar = bar(b, &progress.step, progress.fraction);
            col().w_full().gap(6.0).child(words).child(bar)
        }
        Block::Slide(slide) => {
            let picture = slide
                .image
                .as_deref()
                .filter(|path| icon::is_colorful(path));
            let picture = picture.map(|path| icon::any(path, 128.0, Style::of(b).fg));
            let heading = (!slide.title.is_empty()).then(|| title(b, &slide.title));
            let line = (!slide.description.is_empty()).then(|| label(b, &slide.description));
            // Not `center`, which keeps the text on one line.
            let words = [heading, line].into_iter().flatten();
            let all = col().w_full().items_center().gap(6.0);
            all.children(picture)
                .children(words.map(|e| e.w_full().align(Align::Center)))
        }
        Block::Key { key, code } => {
            // A line has half of it.
            let key = mono(b, key).max_w(330.0);
            let key = row()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .justify_center()
                .child(key);
            let both = row().w_full().items_center().gap(SIDE).px(GAP).py(GAP);
            let both = both.child(squares(code, 176.0)).child(key);
            let fill = Style::of(b).base;
            framed(b, both.fill(fill))
        }
        Block::Code(code, words) => col()
            .w_full()
            .items_center()
            .gap(6.0)
            .child(squares(code, 200.0))
            .child(mono(b, words)),
        Block::Buttons(all) => {
            let bar = row().w_full().gap(8.0);
            let bar = if centred { bar.justify_center() } else { bar };
            all.iter()
                .fold(bar, |bar, one| bar.child(button(one).build(b)))
        }
        Block::Details {
            id,
            title,
            open,
            blocks: inside,
        } => {
            let more = expander(b, id, title, *open);
            let more = row().w_full().child(more);
            let more = if centred { more.justify_center() } else { more };
            let all = col().w_full().gap(8.0).child(more);
            if *open {
                blocks(b, inside, false, all)
            } else {
                all
            }
        }
        Block::Text(paragraphs) => {
            let mut all = col().w_full().gap(8.0).px(GAP).py(GAP);
            for paragraph in paragraphs {
                all = all.child(match paragraph {
                    Paragraph::Heading(words) => bold(b, words).role("heading"),
                    Paragraph::Text(words) => label(b, words),
                    Paragraph::Item(words) => label(b, words).pl(GAP),
                });
            }
            let all = scrolled(b, "text", false, all).fill(Style::of(b).base);
            // What is under it stays in the window.
            framed(b, all).h((b.height - 260.0).max(120.0))
        }
        Block::Log(text) => {
            let log = LogView::new("log", words::say(words::LOG), text);
            framed(b, log.mono().margin(8.0).follow().build(b)).h(200.0)
        }
    }
}

fn framed(b: &Build<'_, Installer>, content: El) -> El {
    let place = col().w_full().border(1.0, Style::of(b).borders);
    place.px(1.0).py(1.0).child(content)
}

fn list(choices: &Choices, b: &Build<'_, Installer>) -> ListBox<Installer> {
    let rows = choices.rows.iter().map(|choice| {
        let row = ListRow::new(&choice.id, &choice.title)
            .detail(&choice.detail)
            .badge(&choice.badge)
            .enabled(choice.enabled);
        match choice.icon {
            Some(of) => row.prefix(picture(b, of, 32.0)),
            None => row,
        }
    });
    let id = choices.id;
    let list = ListBox::new(id, &choices.name, rows)
        .on_select(move |app: &mut Installer, row, ev| ask(app, ev, |w| w.pick(id, &row)));
    match &choices.current {
        Some(current) => list.current(current),
        None => list,
    }
}

fn fields(b: &mut Build<'_, Installer>, all: &[Field], names: &[&str]) -> El {
    const SHOWN: &str = "passwords-shown";
    let shown = b.is_expanded(SHOWN);
    let mut rows = Vec::new();
    for field in all {
        let id = field.id;
        let entry = Entry::new(id, &field.name, &field.value)
            .invalid(!field.problem.is_empty())
            .on_change(move |app: &mut Installer, text, ev| {
                ask(app, ev, |wizard| wizard.write(id, &text));
            })
            .on_enter(|app, ev| ask(app, ev, Wizard::enter));
        let entry = match field.secret {
            true => {
                let words = if shown {
                    words::HIDE_PASSWORDS
                } else {
                    words::SHOW_PASSWORDS
                };
                entry.password(shown, words::say(words), move |_, ev| {
                    ev.set_expanded(SHOWN, !shown);
                })
            }
            false => entry,
        };
        let mut value = col().w_full().gap(4.0).child(entry.build(b));
        if !field.problem.is_empty() {
            value = value.child(error(b, &field.problem));
        }
        // In the middle of the line of its field.
        let name = label(b, &field.name).a11y_hidden();
        let mut name = col().child(row().h(34.0).items_center().child(name));
        // The names of the other blocks, without height: they only make the column as wide.
        if rows.is_empty() && names.len() > all.len() {
            let others = names.iter().map(|one| label(b, *one).a11y_hidden());
            name = name.child(col().h(0.0).clip_rounded(0.0).children(others));
        }
        rows.push((name, value));
    }
    grid(GAP, 8.0, rows)
}

fn check(b: &Build<'_, Installer>, switch: &Switch) -> El {
    let id = switch.id;
    let check = CheckButton::new(id, &switch.title, switch.on)
        .on_toggle(move |app: &mut Installer, on, ev| ask(app, ev, |w| w.toggle(id, on)));
    let all = col().w_full().child(check.build(b));
    match switch.detail.is_empty() {
        true => all,
        false => all.child(
            small(b, &switch.detail)
                .color(Style::of(b).dimmed())
                .pl(SIDE),
        ),
    }
}

/// A bar with words (`GtkInfoBar`).
fn notice(b: &Build<'_, Installer>, tone: Tone, words: &str) -> El {
    let (color, role) = match tone {
        Tone::Info | Tone::Busy => (0x3584e4, "status"),
        Tone::Warning => (0xf57900, "alert"),
        Tone::Error => (0xcc0000, "alert"),
    };
    let color = Color::srgb(color);
    let words = label(b, words).grow(1.0).shrink().min_w(0.0);
    row()
        .w_full()
        .items_center()
        .gap(GAP)
        .px(GAP)
        .py(8.0)
        .radius(3.0)
        .fill(color.alpha(0.12))
        .border(1.0, color.alpha(0.45))
        .role(role)
        .child(picture(b, tone.icon(), 24.0))
        .child(words)
}

/// How wide the names of the facts are beside their values.
const NAME: f32 = 140.0;

/// The facts in two columns. Not a `grid`: its column of names is as wide as the widest, and
/// a name can be a whole sentence with no value.
fn summary(b: &Build<'_, Installer>, facts: &[Fact]) -> El {
    let rows = facts.iter().map(|fact| {
        let words = dim(b, &fact.name).shrink().min_w(0.0);
        let words = match fact.value.is_empty() {
            true => words.grow(1.0),
            false => words.w(NAME),
        };
        let name = row()
            .items_center()
            .gap(GAP)
            .child(picture(b, fact.icon, 24.0))
            .child(words);
        let line = row().w_full().min_h(24.0).items_center().gap(SIDE);
        if fact.value.is_empty() {
            return line.child(name.grow(1.0).shrink().min_w(0.0));
        }
        // An image reference has no space to break at.
        let value = label(b, &fact.value).selectable(true).wrap_anywhere();
        line.child(name).child(value.grow(1.0).shrink().min_w(0.0))
    });
    col().w_full().gap(8.0).children(rows)
}

fn expander(b: &Build<'_, Installer>, id: &'static str, words: &str, open: bool) -> El {
    let arrow = if open {
        "pan-down-symbolic"
    } else {
        "pan-end-symbolic"
    };
    let press = move |app: &mut Installer, ev: &mut Event<'_>| {
        ask(app, ev, |wizard| wizard.toggle(id, !open));
    };
    row()
        .key(id)
        .role("button")
        .label(words)
        .expanded(open)
        .focusable(true)
        .items_center()
        .child(icon::symbolic(arrow, 16.0, Style::of(b).fg))
        .child(label(b, words).a11y_hidden())
        .on_press(b.press(press))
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

/// The line at the top, a trawl line with a knot for each page: the ones before are tied.
fn trawl(b: &Build<'_, Installer>, step: Step) -> El {
    const Y: f32 = 14.0;
    let fg = Style::of(b).fg;
    let accent = if b.look.high_contrast {
        fg
    } else {
        Color::srgb(SONAR)
    };
    let span = b.width - 2.0 * SIDE;
    let gap = span / (step.of.max(2) - 1) as f32;
    let line = |shape: Shape, to: f32, color: Color| {
        shape.line([SIDE, Y], [SIDE + to, Y], 3.0, LineCap::Butt, color)
    };
    let shape = line(Shape::new(), span, fg.alpha(0.25));
    let mut shape = line(shape, step.at as f32 * gap, accent);
    for at in 0..step.of {
        let x = SIDE + at as f32 * gap;
        let knot = |shape: Shape, r: f32, color: Color| {
            shape.rounded_rect([x - r, Y - r, 2.0 * r, 2.0 * r], r, color)
        };
        shape = match at.cmp(&step.at) {
            std::cmp::Ordering::Less => knot(shape, 4.0, accent),
            std::cmp::Ordering::Equal => {
                let points = (0..=48).map(|n| {
                    let (sin, cos) = (n as f32 / 48.0 * TAU).sin_cos();
                    [x + 5.0 * cos, Y + 5.0 * sin]
                });
                shape.stroke(points.collect::<Vec<_>>(), 2.5, accent)
            }
            std::cmp::Ordering::Greater => knot(shape, 3.2, fg.alpha(0.35)),
        };
    }
    canvas(shape)
        .w_full()
        .h(28.0)
        .role("img")
        .label(step.words())
}
