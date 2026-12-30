//! The pages with the choices.

use rune_dux::rune::{Align, El, GridTrack, col, row, text};
use rune_dux::*;

use super::{Ui, alert, back, ends, go_on, line, muted, small, tall, title};
use crate::app::Installer;
use crate::choices::Pick;
use crate::host::Order;
use crate::i18n::{tr, trf};
use crate::session::{Region, Setting};

/// Names on the left, and what they are on the right. The names have `share` of the width, or
/// what they need.
pub fn form(b: Ui<'_, '_>, share: f32, rows: impl IntoIterator<Item = (String, El)>) -> El {
    let mut grid = row()
        .w_full()
        .grid_columns(&[
            GridTrack::minmax(GridTrack::max_content(), GridTrack::fr(share)),
            GridTrack::fr(1.0 - share),
        ])
        .gaps(SPACE_S, SPACE_XL + 0.5)
        .items_center();
    let t = Theme::new(b.look);
    for (name, value) in rows {
        let name = text(name).font(t.body()).color(t.text_variant).nowrap();
        grid = grid.child(name).child(value);
    }
    grid
}

fn network_tool(key: &str) -> Button<Installer> {
    let button = Button::new(key, tr("Network settings")).tonal();
    button.on_press(|app: &mut Installer, ev| app.order(Order::NetworkSettings, ev))
}

fn recheck(app: &Installer, key: &str) -> Button<Installer> {
    let button = Button::new(key, tr("Recheck")).tonal();
    let button = button.enabled(!app.network.checking);
    button.on_press(|app: &mut Installer, ev| app.check_network(ev))
}

/// Why the tool for the network didn't open.
fn no_tool(app: &Installer, b: Ui<'_, '_>) -> Option<El> {
    let shown = app.network.no_tool && app.network.online != Some(true);
    shown.then(|| {
        let t = Theme::new(b.look);
        let why = tr("No network settings tool was found. Use the network menu of your desktop.");
        small(b, why, t.warning).role("alert")
    })
}

/// Says that the image needs a network, on the pages that wait for one.
pub fn offline_notice(app: &Installer, b: Ui<'_, '_>) -> Option<El> {
    if !app.lacks_network() {
        return None;
    }
    let t = Theme::new(b.look);
    let what = match app.network.online {
        Some(_) => tr(
            "This computer is offline, and the selected image needs a download. Connect to a network, then select Recheck.",
        ),
        None => tr("Checking the network…"),
    };
    let what = line(what, t.warning).font(t.body());
    let what = row()
        .w_full()
        .items_center()
        .gap(SPACE_M)
        .child(what.grow(1.0).shrink().min_w(0.0))
        .child(network_tool("offline-network").build(b))
        .child(recheck(app, "offline-recheck").build(b));
    let content = col().w_full().gap(SPACE_S).child(what);
    let content = content.children(no_tool(app, b));
    Some(notice(t.warning, content).key("offline").role("alert"))
}

fn setting(
    b: Ui<'_, '_>,
    key: &str,
    name: String,
    of: fn(&mut Region) -> &mut Setting,
    setting: &Setting,
) -> (String, El) {
    let options = setting.names.clone();
    let combo = ComboBox::new(key, name.clone(), &setting.shown, options)
        .on_change(move |app: &mut Installer, shown, _| of(&mut app.region).shown = shown)
        .build(b);
    (name, combo)
}

pub fn session(app: &Installer, b: Ui<'_, '_>) -> El {
    let t = Theme::new(b.look);
    let region = &app.region;
    let what = match app.is_live() {
        true => tr(
            "Keyboard, language and time zone for this live session and for the installed system, and the network.",
        ),
        false => tr(
            "Keyboard, language and time zone for the installed system. This computer keeps its own.",
        ),
    };

    let rows = [
        setting(
            b,
            "keyboard",
            tr("Keyboard"),
            |r| &mut r.keyboard,
            &region.keyboard,
        ),
        setting(
            b,
            "language",
            tr("Language"),
            |r| &mut r.language,
            &region.language,
        ),
        setting(
            b,
            "timezone",
            tr("Timezone"),
            |r| &mut r.timezone,
            &region.timezone,
        ),
    ];
    let mut languages = vec![form(b, 0.189, rows)];
    if !app.probed || !region.loaded {
        languages.push(muted(b, tr("Checking…")).role("status"));
    }

    let offline = app.network.online == Some(false);
    let network = match app.network.online {
        Some(true) => tr("Connected — downloads will work."),
        Some(false) => tr("Offline — you can install only an image that is on this media."),
        None => tr("Checking…"),
    };
    let color = if offline { t.warning } else { t.text_variant };
    let network = line(network, color).font(t.body()).role("status");
    let mut network = row()
        .w_full()
        .items_center()
        .gap(SPACE_M)
        .child(network.grow(1.0).shrink().min_w(0.0));
    if offline {
        network = network.child(network_tool("network").build(b));
    }
    network = network.child(recheck(app, "recheck").build(b));
    let network = [network].into_iter().chain(no_tool(app, b));
    let network: Vec<El> = network.collect();

    let location = ListItem::new("location", tr("Location services"))
        .detail(tr(
            "Let the installed system detect its location for the time zone.",
        ))
        .switch()
        .selected(region.location == Some(true))
        .on_press(|app: &mut Installer, _| {
            let on = app.region.location == Some(true);
            app.region.location = Some(!on);
        });
    let promise = tr(
        "This installer sends nothing anywhere. It only dials the image registry to test a download.",
    );
    let privacy = col()
        .w_full()
        .gap(SPACE_S)
        .child(location.build(b))
        .child(small(b, promise, t.text_variant));

    let cards = col()
        .w_full()
        .gap(SPACE_M)
        .child(card(b, &tr("Keyboard and language"), languages))
        .child(card(b, &tr("Network"), network))
        .child(card(b, &tr("Privacy"), [privacy]))
        .children(alert(b, "session-warning", &region.warning, t.warning))
        .children(alert(
            b,
            "target-warning",
            &region.target_warning,
            t.warning,
        ));
    tall()
        .child(title(b, tr("Session")))
        .child(muted(b, what))
        .child(scroll("session", cards))
        .child(ends(back(b), go_on(app, b)))
}

fn image_item(app: &Installer, pick: Pick) -> ListItem<Installer> {
    let (key, title, detail) = match pick {
        Pick::Live => (
            "image-live".into(),
            app.brand.text("welcome_install"),
            app.brand.text("welcome_install_subtitle"),
        ),
        Pick::Leaf(at) => {
            let leaf = &app.leaves()[at];
            let where_from = match app.is_offline(&leaf.imgref) {
                true => tr("available offline"),
                false => tr("requires a download"),
            };
            let title = match leaf.breadcrumb.is_empty() {
                true => leaf.imgref.clone(),
                false => leaf.breadcrumb.clone(),
            };
            let detail = format!("{}  ·  {where_from}", leaf.imgref);
            (format!("image-{at}"), title, detail)
        }
        _ => (
            "image-default".into(),
            app.brand.default_image.clone(),
            tr("No catalog found"),
        ),
    };
    ListItem::new(key, title)
        .detail(detail)
        .selected(app.choices.pick == pick)
        .on_press(move |app: &mut Installer, ev| app.pick_image(pick, ev))
}

/// The items, or `else_say` in the middle where they would be.
fn list(b: Ui<'_, '_>, key: &str, name: String, items: Vec<ListItem<Installer>>, or: String) -> El {
    if items.is_empty() {
        let nothing = muted(b, or).align(Align::Center).role("status");
        let place = col().w_full().grow(1.0).center().child(nothing);
        return place;
    }
    let count = items.len();
    let items = items.into_iter().enumerate();
    let items = items.map(|(at, item)| item.place(Place::of(at, count)).build(b));
    scroll(key, group(name, items.collect::<Vec<_>>()))
}

pub fn source(app: &Installer, b: Ui<'_, '_>) -> El {
    let t = Theme::new(b.look);
    let has_catalog = !app.leaves().is_empty();
    let loaded = app.choices.catalog.is_some();
    let mut picks = Vec::new();
    if app.is_live() {
        picks.push(Pick::Live);
    }
    picks.extend(app.matching().into_iter().map(Pick::Leaf));
    if loaded && !has_catalog && !app.is_live() && !app.brand.default_image.is_empty() {
        picks.push(Pick::Default);
    }
    let or = match (loaded, has_catalog) {
        (false, _) => tr("Loading images…"),
        (_, true) => tr("No image matches the search."),
        _ => tr("No image catalog found."),
    };
    let nothing_picked = loaded && !app.has_image() && !picks.is_empty();
    let items = picks.into_iter().map(|pick| image_item(app, pick));
    let question = tr("What do you want to install?");
    let mut page = tall().child(title(b, question.clone())).children(alert(
        b,
        "session-warning",
        &app.region.warning,
        t.warning,
    ));
    if has_catalog {
        let search = tr("Search images");
        let search = TextField::new("search", search.clone(), &app.choices.search)
            .placeholder(search)
            .on_change(|app: &mut Installer, typed, _| app.choices.search = typed);
        page = page.child(search.build(b));
    }
    page = page.child(list(b, "images", question, items.collect(), or));
    if app.choices.pick == Pick::Live && app.is_live_refused() {
        let why = tr(
            "This system cannot be installed: its image is not in the image catalog. Choose another image.",
        );
        page = page.children(alert(b, "refused", &why, t.warning));
    } else if nothing_picked {
        page = page.child(small(b, tr("Choose an image to continue."), t.text_variant));
    }
    page.children(offline_notice(app, b))
        .child(ends(back(b), go_on(app, b)))
}

/// What the install does to the disk.
pub fn disk_warning(app: &Installer) -> String {
    let disk = app.choices.disk.as_ref().map(|d| &d.info);
    let key = match disk.is_some_and(|d| d.removable) {
        true => "confirm_warning_removable",
        false => "confirm_warning",
    };
    let path = disk.map_or_else(|| tr("the selected disk"), |d| d.path.clone());
    app.brand.text_with(key, &[("disk", &path)])
}

pub fn disk(app: &Installer, b: Ui<'_, '_>) -> El {
    let t = Theme::new(b.look);
    let items = app.probe.disks.iter().enumerate().map(|(at, disk)| {
        let info = &disk.info;
        let needs = disk.needs.as_ref();
        let needs = needs.map(|least| trf("needs at least %1", &[least]));
        let needs = needs.unwrap_or_default();
        let detail = [&info.path, &info.size_label, &info.transport_label, &needs];
        let detail: Vec<&str> = detail
            .into_iter()
            .map(String::as_str)
            .filter(|part| !part.is_empty())
            .collect();
        ListItem::new(format!("disk-{at}"), &info.title)
            .detail(detail.join("  ·  "))
            .enabled(disk.needs.is_none())
            .selected(
                app.choices
                    .disk
                    .as_ref()
                    .is_some_and(|d| d.info.path == info.path),
            )
            .on_press(move |app: &mut Installer, _| {
                app.choices.disk = app.probe.disks.get(at).cloned();
            })
    });
    let or = match (app.probe_error.as_str(), app.probed) {
        ("", true) => tr("No disk of at least 50 GiB was found. Connect one to install to."),
        ("", false) => tr("Scanning for disks…"),
        (why, _) => trf("Could not detect disks: %1", &[why]),
    };
    let heading = tr("Destination");
    tall()
        .child(title(b, heading.clone()))
        .child(line(disk_warning(app), t.warning).font(t.body()))
        .child(list(b, "disks", heading, items.collect(), or))
        .child(ends(back(b), go_on(app, b)))
}

/// The copy key of an encryption type.
pub fn encryption_text(app: &Installer, kind: &str, end: &str) -> String {
    let key = format!("encryption_{}_{end}", kind.replace('-', "_"));
    app.brand.text(&key)
}

fn passphrase(app: &Installer, b: Ui<'_, '_>) -> El {
    let t = Theme::new(b.look);
    let choices = &app.choices;
    let problem = app.encryption_problem();
    let first = TextField::new("passphrase", tr("Enter passphrase"), &choices.passphrase)
        .placeholder(tr("Enter passphrase"))
        .secret(!choices.passphrase_shown)
        .on_change(|app: &mut Installer, typed, ev| {
            app.choices.passphrase = typed;
            app.choices.passphrases_differ = false;
            app.check_fields(ev);
        });
    let again = tr("Confirm passphrase");
    let again = TextField::new("passphrase-again", again.clone(), &choices.passphrase_again)
        .placeholder(again)
        .secret(!choices.passphrase_shown)
        .error(choices.passphrases_differ, "passphrase-problem")
        .on_change(|app: &mut Installer, typed, _| {
            app.choices.passphrase_again = typed;
            app.choices.passphrases_differ = false;
        });
    let reveal = match choices.passphrase_shown {
        true => tr("Hide passphrase"),
        false => tr("Show passphrase"),
    };
    let reveal = Button::new("passphrase-reveal", reveal).tonal();
    let reveal = reveal.on_press(|app: &mut Installer, _| {
        app.choices.passphrase_shown = !app.choices.passphrase_shown;
    });
    let field = |field: TextField<Installer>| col().w_full().max_w(360.0).child(field.build(b));
    let (first, again) = (field(first), field(again));
    let content = col()
        .w_full()
        .gap(SPACE_S)
        .child(first)
        .child(again)
        .child(row().child(reveal.build(b)))
        .children(alert(b, "passphrase-problem", &problem, t.error));
    card(b, &tr("Passphrase"), [content])
}

/// What a filesystem is called.
pub fn filesystem_name(app: &Installer, filesystem: &str) -> String {
    let name = match filesystem {
        "zfs" => app.brand.text("filesystem_zfs_label"),
        _ => String::new(),
    };
    if name.is_empty() {
        filesystem.into()
    } else {
        name
    }
}

fn filesystem(app: &Installer, b: Ui<'_, '_>) -> El {
    let t = Theme::new(b.look);
    let choices = &app.choices;
    let label = match app.leaf().is_some_and(|l| !l.filesystem.is_empty()) {
        true => tr("Filesystem (the choices of the selected image)"),
        false => tr("Filesystem"),
    };
    let filesystems = app.filesystems();
    let count = filesystems.len();
    let items = filesystems.into_iter().enumerate().map(|(at, name)| {
        ListItem::new(format!("filesystem-{name}"), filesystem_name(app, &name))
            .mono()
            .place(Place::of(at, count))
            .selected(choices.filesystem == name)
            .on_press(move |app: &mut Installer, ev| {
                app.choices.filesystem.clone_from(&name);
                app.check_fields(ev);
            })
            .build(b)
    });
    let items = group(tr("Filesystem"), items.collect::<Vec<_>>());
    let mut content = col()
        .w_full()
        .gap(SPACE_S)
        .child(small(b, label, t.text_variant))
        .child(items);
    if choices.filesystem == "btrfs" {
        let words = tr("Create btrfs subvolumes (@, @home, @snapshots)");
        let subvolumes = ListItem::new("subvolumes", words)
            .switch()
            .selected(choices.subvolumes)
            .on_press(|app: &mut Installer, ev| {
                app.choices.subvolumes = !app.choices.subvolumes;
                app.check_fields(ev);
            });
        content = content.child(subvolumes.build(b));
    }
    let problem = app.problem(&["filesystem"]);
    content = content.children(alert(b, "filesystem-problem", &problem, t.error));
    card(b, &tr("Advanced"), [content])
}

pub fn encryption(app: &Installer, b: Ui<'_, '_>) -> El {
    let has_tpm = app.probe.facts.tpm_usable;
    let kinds = bootc_shared::rules::encryption_choices_for(has_tpm, app.daemon());
    let count = kinds.len();
    let items = kinds.into_iter().enumerate().map(|(at, kind)| {
        ListItem::new(
            format!("encryption-{kind}"),
            encryption_text(app, kind, "label"),
        )
        .detail(encryption_text(app, kind, "description"))
        .place(Place::of(at, count))
        .selected(app.choices.encryption == kind)
        .on_press(move |app: &mut Installer, ev| {
            app.choices.encryption = kind.into();
            app.check_fields(ev);
        })
        .build(b)
    });
    let heading = tr("Disk encryption");
    let items = group(heading.clone(), items.collect::<Vec<_>>());
    let mut body = col().w_full().gap(SPACE_M).child(items);
    if app.choices.needs_passphrase() {
        body = body.child(passphrase(app, b));
    }
    // The daemon copies the medium, and its filesystem with it.
    if !app.daemon() {
        body = body.child(filesystem(app, b));
    }
    let what = tr(
        "Encryption protects your files if the disk is lost or stolen. It cannot be turned on later without reinstalling.",
    );
    tall()
        .child(title(b, heading))
        .child(muted(b, what))
        .child(scroll("encryption", body))
        .child(ends(back(b), go_on(app, b)))
}

pub fn account(app: &Installer, b: Ui<'_, '_>) -> El {
    let t = Theme::new(b.look);
    let choices = &app.choices;
    let problem = app.problem(&["user.username"]);
    let differ = !choices.password_again.is_empty() && choices.password != choices.password_again;
    let field = |field: TextField<Installer>, why: Option<El>| {
        let field = col().w_full().max_w(300.0).child(field.build(b));
        col().w_full().gap(SPACE_XXS).child(field).children(why)
    };
    let username = TextField::new("username", tr("Username"), &choices.username)
        .mono()
        .error(!problem.is_empty(), "username-problem")
        .on_change(|app: &mut Installer, typed, ev| {
            app.choices.username = typed;
            app.check_fields(ev);
        });
    let full_name = TextField::new("full-name", tr("Full name"), &choices.full_name)
        .placeholder(tr("Optional"))
        .on_change(|app: &mut Installer, typed, _| app.choices.full_name = typed);
    let password = TextField::new("password", tr("Password"), &choices.password)
        .secret(!choices.password_shown)
        .on_change(|app: &mut Installer, typed, _| app.choices.password = typed);
    let again = TextField::new(
        "password-again",
        tr("Password again"),
        &choices.password_again,
    )
    .secret(!choices.password_shown)
    .error(differ, "password-problem")
    .on_change(|app: &mut Installer, typed, _| app.choices.password_again = typed);
    let reveal = match choices.password_shown {
        true => tr("Hide passwords"),
        false => tr("Show passwords"),
    };
    let reveal = Button::new("password-reveal", reveal).tonal();
    let reveal = reveal.on_press(|app: &mut Installer, _| {
        app.choices.password_shown = !app.choices.password_shown;
    });
    let differs = match differ {
        true => tr("Passwords do not match."),
        false => String::new(),
    };
    let username = field(username, None);
    let (full_name, password) = (field(full_name, None), field(password, None));
    let again = field(again, None);
    let rows = [
        (
            tr("Username"),
            username.children(alert(b, "username-problem", &problem, t.error)),
        ),
        (tr("Full name"), full_name),
        (tr("Password"), password),
        (
            tr("Password again"),
            again.children(alert(b, "password-problem", &differs, t.error)),
        ),
        (String::new(), row().child(reveal.build(b))),
    ];
    let form = form(b, 0.267, rows);
    let warning = &app.region.target_warning;
    let body = col()
        .w_full()
        .gap(SPACE_M)
        .child(card(b, &tr("Account"), [form]))
        .children(alert(b, "target-warning", warning, t.warning));
    let what = tr("The account you sign in with. It can administer this computer.");
    tall()
        .child(title(b, tr("Your account")))
        .child(muted(b, what))
        .child(scroll("account", body))
        .child(ends(back(b), go_on(app, b)))
}
