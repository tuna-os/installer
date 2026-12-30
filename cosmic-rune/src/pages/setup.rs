//! The pages up to the account.

use bootc_shared::rules::InstallMode;
use bootc_shared::{branding, hardware, names, preflight, probe, validate};
use rune_libcosmic::prelude::*;

use super::*;
use crate::app::{Account, Choices};

pub fn requirements(app: &Installer, b: &Bld<'_>) -> El {
    let gates = app.gates();
    let met = gates.is_empty();
    let unmet = probe::requirements_lines(&app.unmet).into_iter();
    let mut parts: Vec<El> = unmet.map(|line| warning_card(b, line)).collect();
    if parts.is_empty() {
        parts.push(body_text(b, tr(copy::REQUIREMENTS_READY_BODY)));
    }
    let mut actions = Vec::new();
    if let Some(gate) = gates.into_iter().find(|g| hardware::gate_overridable(*g)) {
        let anyway = Button::suggested("override", tr(copy::REQUIREMENTS_CONTINUE_ANYWAY))
            .on_press(move |app: &mut Installer, _| app.override_gate(gate));
        actions.push(anyway.build(b));
    }
    actions.push(firmware_button(b));
    let off = Button::destructive("power-off", tr(copy::REQUIREMENTS_POWER_OFF));
    let off = off.on_press(|app: &mut Installer, _| app.power_off());
    actions.push(off.build(b));
    parts.push(foot(vec![], actions));
    let (title, subtitle) = match met {
        true => (copy::REQUIREMENTS_READY_TITLE, String::new()),
        false => (copy::REQUIREMENTS_TITLE, tr(copy::REQUIREMENTS_SUBTITLE)),
    };
    let body = scrollable(b, "requirements-list", stack(space::S, parts));
    let next = met.then(|| next_button(b, true));
    let foot = foot(vec![], next.into_iter().collect());
    page_frame(b, tr(title), subtitle, body, foot)
}

fn firmware_button(b: &Bld<'_>) -> El {
    Button::standard("firmware", tr(copy::REQUIREMENTS_FIRMWARE))
        .on_press(|app: &mut Installer, _| app.on_host(&hardware::firmware_setup_command()))
        .build(b)
}

fn power_off_button(b: &Bld<'_>) -> El {
    Button::standard("power-off", tr(copy::REQUIREMENTS_POWER_OFF))
        .on_press(|app: &mut Installer, _| app.power_off())
        .build(b)
}

pub fn welcome(app: &Installer, b: &Bld<'_>) -> El {
    let s = Style::of(b.look);
    let logo = artwork(b, "welcome_image").unwrap_or_else(|| {
        let e = el().size(96.0, 96.0).radius(48.0).center();
        let computer = desktop_icon::symbolic("computer-symbolic", 48.0, s.accent);
        e.fill(s.accent.alpha(0.18)).child(computer)
    });
    let title = s.text(line("welcome_title"), s.title1()).role("heading");
    let mut parts = vec![logo, title, body_text(b, with_product(copy::WELCOME_BODY))];
    let subtitle = line("welcome_subtitle");
    if !subtitle.is_empty() {
        parts.push(body_text(b, subtitle));
    }
    parts.push(s.text(tr(copy::WELCOME_CAPTION), s.caption()));
    let unmet = probe::requirements_lines(&app.unmet);
    if !unmet.is_empty() {
        let e = row().items_center().gap(space::XS);
        let e = e.child(icon(b, "dialog-warning-symbolic", 16.0));
        parts.push(e.child(body_text(b, unmet.join("\n"))));
    }
    let live = Button::standard("try", with_product(copy::TRY_SYSTEM))
        .on_press(|app: &mut Installer, ev| app.try_system(ev));
    let install = Button::suggested("continue", line("welcome_button"))
        .on_press(|app: &mut Installer, _| app.next());
    let foot = foot(vec![live.build(b)], vec![install.build(b)]);
    let space = || el().grow(1.0);
    tall_stack(space::M, vec![space(), hero(parts), space(), foot])
}

pub fn image(app: &Installer, b: &Bld<'_>) -> El {
    let s = Style::of(b.look);
    let list = if app.catalog.leaves.is_empty() {
        body_text(b, tr(copy::IMAGE_EMPTY))
    } else {
        let leaves = app.catalog.leaves.iter().enumerate();
        let found = leaves.filter(|(_, leaf)| leaf.matches(&app.image_query));
        let rows = found.map(|(i, leaf)| {
            let detail = match leaf.description.as_str() {
                "" => &leaf.imgref,
                words => words,
            };
            let press = move |app: &mut Installer, _: &mut Event<'_>| app.select_image(i);
            let chosen = app.image == Some(i);
            PickRow::new(format!("image-{i}"), &leaf.breadcrumb, chosen, press).detail(detail)
        });
        let rows: Vec<_> = rows.collect();
        let results = match rows.is_empty() {
            true => body_text(b, tr(copy::IMAGE_NO_MATCH)),
            false => pick_list(b, &tr(copy::IMAGE_TITLE), rows),
        };
        let search = search(b, copy::IMAGE_SEARCH_HINT, &app.image_query, |app, text| {
            app.image_query = text;
        });
        tall_stack(space::S, vec![search, scrolled(b, "images", results)])
    };
    let label = tr(copy::IMAGE_CUSTOM_LABEL);
    let custom = TextField::new("custom-image", &label, &app.custom_image)
        .placeholder(tr(copy::IMAGE_CUSTOM_HINT))
        .width(320.0)
        .on_input(|app: &mut Installer, text, _| app.type_image(text));
    let item = settings_item(b, &label, None, custom.build(b));
    let list = col().w_full().grow(1.0).min_h(0.0).child(list);
    let mut parts = vec![list, section(b, &label, vec![item])];
    let chosen = app.image.is_some() || !app.custom_image.trim().is_empty();
    if !chosen {
        parts.push(s.text(tr(copy::IMAGE_CHOOSE), s.caption()));
    }
    page_frame(
        b,
        tr(copy::IMAGE_TITLE),
        tr(copy::IMAGE_SUBTITLE),
        tall_stack(space::M, parts),
        match chosen {
            true => nav(b, true),
            false => foot(vec![back_button(b)], vec![]),
        },
    )
}

/// `content` that scrolls in what the page has left.
fn scrolled(b: &Bld<'_>, key: &str, content: El) -> El {
    let e = col().w_full().grow(1.0).min_h(0.0);
    e.child(scrollable(b, key, content))
}

fn search(
    b: &Bld<'_>,
    hint: &str,
    query: &str,
    typed: impl Fn(&mut Installer, String) + 'static,
) -> El {
    TextField::new("search", tr(hint), query)
        .placeholder(tr(hint))
        .on_input(move |app: &mut Installer, text, _| typed(app, text))
        .build(b)
}

/// The rows of a page of the region, after the one that keeps what the image has.
fn choice_list(
    b: &Bld<'_>,
    title: &str,
    rows: Vec<(usize, String)>,
    choices: &Choices,
    pick: fn(&mut Installer, Option<usize>),
) -> El {
    let list = |(i, name): (Option<usize>, String)| {
        let key = i.map_or("keep-image".into(), |i| format!("row-{i}"));
        PickRow::new(
            key,
            name,
            choices.selected == i,
            move |app: &mut Installer, _| pick(app, i),
        )
    };
    let rows = rows.into_iter().map(|(i, name)| (Some(i), name));
    let keep = std::iter::once((None, tr(copy::REGION_KEEP)));
    let rows = keep.chain(rows).map(list).collect();
    scrolled(b, "choices", pick_list(b, &tr(title), rows))
}

pub fn language(app: &Installer, b: &Bld<'_>) -> El {
    let choices = &app.locales;
    let names = choices.all.iter().map(|l| names::language(l));
    let body = match choices.all.is_empty() {
        true => body_text(b, tr(copy::LANGUAGE_EMPTY)),
        false => {
            let rows = names.enumerate().collect();
            choice_list(
                b,
                copy::LANGUAGE_TITLE,
                rows,
                choices,
                Installer::pick_locale,
            )
        }
    };
    let title = tr(copy::LANGUAGE_TITLE);
    page_frame(b, title, tr(copy::LANGUAGE_SUBTITLE), body, nav(b, true))
}

pub fn keyboard(app: &Installer, b: &Bld<'_>) -> El {
    let choices = &app.keymaps;
    let query = choices.query.trim().to_lowercase();
    let names = choices.all.iter().map(|k| names::keymap(k)).enumerate();
    let found = names.filter(|(_, name)| name.to_lowercase().contains(&query));
    let rows: Vec<_> = found.collect();
    let body = if choices.all.is_empty() {
        body_text(b, tr(copy::KEYBOARD_EMPTY))
    } else {
        let search = search(
            b,
            copy::KEYBOARD_SEARCH_HINT,
            &choices.query,
            |app, text| {
                app.keymaps.query = text;
            },
        );
        let list = match rows.is_empty() {
            true => body_text(b, tr(copy::KEYBOARD_NO_MATCH)),
            false => choice_list(
                b,
                copy::KEYBOARD_TITLE,
                rows,
                choices,
                Installer::pick_keymap,
            ),
        };
        tall_stack(space::S, vec![search, list])
    };
    let title = tr(copy::KEYBOARD_TITLE);
    page_frame(b, title, tr(copy::KEYBOARD_SUBTITLE), body, nav(b, true))
}

pub fn timezone(app: &Installer, b: &Bld<'_>) -> El {
    /// A whole world of rows is slow to draw, and nobody reads it.
    const MOST: usize = 50;
    let choices = &app.timezones;
    let found = preflight::filter_timezones(&choices.all, &choices.query, MOST);
    let rows = found.into_iter().filter_map(|zone| {
        let at = choices.all.iter().position(|z| z == zone)?;
        Some((at, names::timezone(zone)))
    });
    let rows: Vec<_> = rows.collect();
    let search = search(
        b,
        copy::TIMEZONE_SEARCH_HINT,
        &choices.query,
        |app, text| {
            app.timezones.query = text;
        },
    );
    let list = match rows.is_empty() {
        true => body_text(b, tr(copy::TIMEZONE_EMPTY)),
        false => choice_list(
            b,
            copy::TIMEZONE_TITLE,
            rows,
            choices,
            Installer::pick_timezone,
        ),
    };
    let mut parts = vec![search, list];
    // The recipe has no field for it.
    if app.daemon {
        let label = tr(copy::TIMEZONE_LOCATION);
        let on = app.location_services.unwrap_or(false);
        let switch = toggler(b, "location", &label, on, |app: &mut Installer, on, _| {
            app.location_services = Some(on);
        });
        let detail = tr(copy::TIMEZONE_LOCATION_DETAIL);
        parts.push(list_column(
            b,
            vec![settings_item(b, &label, Some(detail), switch)],
        ));
    }
    let title = tr(copy::TIMEZONE_TITLE);
    let body = tall_stack(space::S, parts);
    page_frame(b, title, tr(copy::TIMEZONE_SUBTITLE), body, nav(b, true))
}

pub fn network(app: &Installer, b: &Bld<'_>) -> El {
    let mut parts = Vec::new();
    let mut actions = Vec::new();
    let online = app.net_online == Some(true);
    if app.net_checking {
        let checking = tr(copy::NETWORK_CHECKING);
        parts.push(progress(b, "checking", &checking, None));
        parts.push(body_text(b, checking));
    } else if online {
        let e = row().items_center().gap(space::XS);
        let e = e.child(icon(b, "emblem-ok-symbolic", 16.0));
        parts.push(e.child(body_text(b, tr(copy::NETWORK_ONLINE))));
    } else {
        parts.push(body_text(b, tr(copy::NETWORK_OFFLINE)));
        let settings = Button::suggested("network-settings", tr(copy::NETWORK_SETTINGS));
        let open = |app: &mut Installer, _: &mut Event<'_>| {
            app.on_host(&hardware::network_settings_command());
        };
        actions.push(settings.on_press(open).build(b));
    }
    let recheck = Button::standard("recheck", tr(copy::NETWORK_RECHECK))
        .on_press(|app: &mut Installer, _| app.check_network())
        .live(!app.net_checking);
    actions.push(recheck.build(b));
    parts.push(buttons(actions));
    let title = tr(copy::NETWORK_TITLE);
    let body = stack(space::S, parts);
    page_frame(b, title, tr(copy::NETWORK_SUBTITLE), body, nav(b, online))
}

pub fn prerelease(_: &Installer, b: &Bld<'_>) -> El {
    let mut parts = vec![body_text(b, tr(copy::PRERELEASE_BODY))];
    let experiment = &branding::release_facts().1;
    if !experiment.is_empty() {
        parts.push(body_text(b, experiment));
    }
    let title = tr(copy::PRERELEASE_TITLE);
    let body = stack(space::S, parts);
    page_frame(b, title, tr(copy::PRERELEASE_SUBTITLE), body, nav(b, true))
}

pub fn eula(app: &Installer, b: &Bld<'_>) -> El {
    let (body, live) = match &app.eula {
        Some(Err(_)) => {
            let parts = vec![body_text(b, tr(copy::EULA_UNREADABLE)), power_off_button(b)];
            (stack(space::S, parts).items_start(), false)
        }
        terms => {
            let terms = terms.as_ref().and_then(|t| t.as_ref().ok());
            let terms = body_text(b, terms.cloned().unwrap_or_default());
            let label = tr(copy::EULA_ACCEPT);
            let accept = |app: &mut Installer, on, _: &mut Event<'_>| app.eula_accepted = on;
            let accept = checkbox(b, "accept", &label, app.eula_accepted, accept);
            let parts = vec![scrolled(b, "terms", terms), accept];
            (tall_stack(space::S, parts), app.eula_accepted)
        }
    };
    let next = live.then(|| next_button(b, true));
    let foot = foot(vec![back_button(b)], next.into_iter().collect());
    page_frame(b, tr(copy::EULA_TITLE), tr(copy::EULA_SUBTITLE), body, foot)
}

pub fn rst(_: &Installer, b: &Bld<'_>) -> El {
    let actions = buttons(vec![power_off_button(b), firmware_button(b)]);
    let body = stack(space::S, vec![body_text(b, tr(copy::RST_BODY)), actions]);
    let title = tr(copy::RST_TITLE);
    page_frame(b, title, tr(copy::RST_SUBTITLE), body, nav(b, true))
}

pub fn disk(app: &Installer, b: &Bld<'_>) -> El {
    let body = if app.disks.is_empty() {
        let mut parts = Vec::new();
        match &app.probe_error {
            Some(error) => {
                parts.push(body_text(b, tr(copy::DISK_PROBE_FAILED)));
                parts.push(body_text(b, error));
            }
            None if app.probed => parts.push(body_text(b, tr(copy::DISK_NONE))),
            None => {
                let scanning = tr(copy::DISK_SCANNING);
                parts.push(progress(b, "scanning", &scanning, None));
                parts.push(body_text(b, scanning));
            }
        }
        stack(space::S, parts)
    } else {
        let rows = app.disks.iter().enumerate().map(|(i, disk)| {
            let detail = [&disk.path, &disk.size_label, &disk.transport_label];
            let detail = detail.map(String::as_str);
            let last = if detail[2].is_empty() { 2 } else { 3 };
            let press = move |app: &mut Installer, _: &mut Event<'_>| app.select_disk(i);
            PickRow::new(format!("disk-{i}"), &disk.title, app.disk == Some(i), press)
                .detail(detail[..last].join(" \u{b7} "))
        });
        let list = pick_list(b, &tr(copy::DISK_TITLE), rows.collect());
        scrollable(b, "disks", list)
    };
    let foot = nav(b, app.disk.is_some());
    page_frame(b, tr(copy::DISK_TITLE), tr(copy::DISK_SUBTITLE), body, foot)
}

pub fn wipe_or_free(app: &Installer, b: &Bld<'_>) -> El {
    let chosen = app.install_mode.unwrap_or(InstallMode::FreeSpace);
    let row = |key: &str, title, detail, mode| {
        PickRow::new(
            key,
            tr(title),
            chosen == mode,
            move |app: &mut Installer, _| {
                app.install_mode = Some(mode);
            },
        )
        .detail(tr(detail))
    };
    let free = InstallMode::FreeSpace;
    let rows = vec![
        row(
            "free-space",
            copy::WIPE_FREE_SPACE,
            copy::WIPE_FREE_SPACE_HINT,
            free,
        ),
        row(
            "erase",
            copy::WIPE_ERASE,
            copy::WIPE_ERASE_HINT,
            InstallMode::Erase,
        ),
    ];
    let title = tr(copy::WIPE_TITLE);
    let body = pick_list(b, &title, rows);
    page_frame(b, title, tr(copy::WIPE_SUBTITLE), body, nav(b, true))
}

pub fn encryption(app: &Installer, b: &Bld<'_>) -> El {
    let s = Style::of(b.look);
    let chosen = &app.recipe.encryption;
    let rows = app.encryptions().into_iter().map(|name| {
        let press = move |app: &mut Installer, _: &mut Event<'_>| app.choose_encryption(name);
        let title = encryption_text(name, "label");
        PickRow::new(name, title, chosen.enc_type == name, press)
            .detail(encryption_text(name, "description"))
    });
    let heading = tr(copy::OPTIONS_ENCRYPTION);
    let list = pick_list(b, &heading, rows.collect());
    let mut choice = vec![s.text(heading, s.heading()).role("heading"), list];
    if let Some(problem) = app.problem("encryption") {
        choice.push(s.text(problem.render(), s.caption()));
    }
    let mut parts = vec![stack(space::XXS, choice)];
    if validate::needs_passphrase(&chosen.enc_type) {
        let secret = |key: &str, label, hint, value: &str| {
            TextField::new(key, tr(label), value)
                .placeholder(tr(hint))
                .secret(!app.passphrase_shown)
                .width(260.0)
        };
        let label = copy::OPTIONS_PASSPHRASE;
        let hint = copy::OPTIONS_PASSPHRASE_HINT;
        let first = secret("passphrase", label, hint, &chosen.passphrase);
        let first = first.on_input(|app: &mut Installer, text, _| {
            app.recipe.encryption.passphrase = text;
            app.check_fields();
        });
        let label = copy::OPTIONS_PASSPHRASE_CONFIRM;
        let hint = copy::OPTIONS_PASSPHRASE_CONFIRM_HINT;
        let second = secret("passphrase-confirm", label, hint, &app.passphrase_confirm);
        let second = second.on_input(|app: &mut Installer, text, _| app.passphrase_confirm = text);
        let differs = !app.passphrase_confirm.is_empty() && !app.passphrases_match();
        let differs = differs.then(|| tr(copy::OPTIONS_PASSPHRASE_MISMATCH));
        let show = |app: &mut Installer, on, _: &mut Event<'_>| app.passphrase_shown = on;
        let label = tr(copy::OPTIONS_PASSPHRASE_SHOW);
        let show = checkbox(b, "show-passphrase", &label, app.passphrase_shown, show);
        parts.push(list_column(
            b,
            vec![
                settings_item(b, &tr(copy::OPTIONS_PASSPHRASE), None, first.build(b)),
                settings_item(
                    b,
                    &tr(copy::OPTIONS_PASSPHRASE_CONFIRM),
                    differs,
                    second.build(b),
                ),
                row_item(show),
            ],
        ));
    }
    page_frame(
        b,
        tr(copy::OPTIONS_DISK_ENCRYPTION),
        tr(copy::ENCRYPTION_SUBTITLE),
        scrollable(b, "encryption-form", stack(space::M, parts)),
        nav(b, app.encryption_ok()),
    )
}

pub fn options(app: &Installer, b: &Bld<'_>) -> El {
    let s = Style::of(b.look);
    let rows = app.filesystems().into_iter().map(|name| {
        let chosen = name == app.recipe.filesystem;
        let title = filesystem_label(&name);
        PickRow::new(
            format!("fs-{name}"),
            title,
            chosen,
            move |app: &mut Installer, _| {
                app.choose_filesystem(&name);
            },
        )
    });
    let label = tr(copy::OPTIONS_FILESYSTEM);
    let heading = s.text(tr(copy::OPTIONS_SYSTEM), s.heading());
    let list = pick_list(b, &label, rows.collect());
    let mut parts = vec![heading.role("heading"), body_text(b, label), list];
    let problem = app.filesystem_problem();
    if let Some(problem) = problem {
        parts.push(s.text(problem.render(), s.caption()));
    }
    page_frame(
        b,
        tr(copy::OPTIONS_TITLE),
        tr(copy::OPTIONS_SUBTITLE),
        scrollable(b, "options-form", stack(space::XXS, parts)),
        nav(b, problem.is_none()),
    )
}

pub fn account(app: &Installer, b: &Bld<'_>) -> El {
    let a = &app.account;
    let field = |key: &str, label, hint: &str, value: &str| {
        TextField::new(key, tr(label), value)
            .placeholder(hint)
            .width(260.0)
    };
    let edits = |change: fn(&mut Account, String), checked: bool| {
        move |app: &mut Installer, text: String, _: &mut Event<'_>| {
            app.edit_account(|a| change(a, text));
            // Fisherman has no rule for the other fields.
            if checked {
                app.check_fields();
            }
        }
    };
    let hint = tr(copy::ACCOUNT_USERNAME_HINT);
    let username = field("username", copy::ACCOUNT_USERNAME, &hint, &a.username)
        .on_input(edits(|a, text| a.username = text, true));
    let hint = tr(copy::ACCOUNT_FULLNAME_HINT);
    let fullname = field("fullname", copy::ACCOUNT_FULLNAME, &hint, &a.fullname)
        .on_input(edits(|a, text| a.fullname = text, false));
    let hint = tr(copy::ACCOUNT_PASSWORD_HINT);
    let password = field("password", copy::ACCOUNT_PASSWORD, &hint, &a.password)
        .secret(!a.shown)
        .on_input(edits(|a, text| a.password = text, false));
    let label = copy::ACCOUNT_PASSWORD_CONFIRM;
    let hint = tr(copy::ACCOUNT_PASSWORD_CONFIRM_HINT);
    let confirm = field("password-confirm", label, &hint, &a.confirm)
        .secret(!a.shown)
        .on_input(edits(|a, text| a.confirm = text, false));
    let hint = &branding::get().default_hostname;
    let hostname = field(
        "hostname",
        copy::OPTIONS_HOSTNAME,
        hint,
        &app.recipe.hostname,
    )
    .on_input(|app: &mut Installer, text, _| app.type_hostname(text));
    let show = |app: &mut Installer, on, _: &mut Event<'_>| app.account.shown = on;
    let show = checkbox(
        b,
        "show-passwords",
        &tr(copy::ACCOUNT_PASSWORD_SHOW),
        a.shown,
        show,
    );
    let problem = |field| app.problem(field).map(validate::Problem::render);
    let differs = !a.confirm.is_empty() && a.password != a.confirm;
    let differs = differs.then(|| tr(copy::ACCOUNT_PASSWORD_MISMATCH));
    let item = |label, problem, field: TextField<Installer>| {
        settings_item(b, &tr(label), problem, field.build(b))
    };
    let rows = vec![
        item(copy::ACCOUNT_USERNAME, problem("user"), username),
        item(copy::ACCOUNT_FULLNAME, None, fullname),
        item(copy::ACCOUNT_PASSWORD, None, password),
        item(copy::ACCOUNT_PASSWORD_CONFIRM, differs, confirm),
        row_item(show),
        item(copy::OPTIONS_HOSTNAME, problem("hostname"), hostname),
    ];
    page_frame(
        b,
        tr(copy::ACCOUNT_TITLE),
        tr(copy::ACCOUNT_SUBTITLE),
        scrollable(b, "account-form", stack(0.0, vec![list_column(b, rows)])),
        nav(b, app.account_ok()),
    )
}
