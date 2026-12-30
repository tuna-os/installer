use rune_plasma::rune::{El, col, row};
use rune_plasma::{
    Button, FormCard, InlineMessage, MessageKind, busy_indicator, check_button, check_row, label,
    units,
};

use super::{
    B, FAR, NEAR, alone, artwork, bold, bold_title, card_width, centered, faint, middle, picture,
    stacked, title,
};
use crate::eula::{Block, Section};
use crate::i18n::{key, tr, trf};
use crate::installer::{Installer, Network};

fn power_off(b: &B<'_>) -> El {
    Button::new("power-off", key(&tr("Power off"), 'p'))
        .icon("system-shutdown-symbolic")
        .on_press(|app: &mut Installer, _| app.power_off())
        .build(b)
}

/// What this computer lacks, in lines.
fn unmet(app: &Installer) -> String {
    let unmet = &app.system.machine.facts.unmet;
    if app.is_unreachable() {
        return trf(
            "The installer daemon does not answer: %1",
            &[&app.system.machine.error],
        );
    }
    if unmet.is_empty() {
        return String::new();
    }
    let known = unmet
        .iter()
        .filter(|u| ["ram", "cpu", "uefi"].contains(&u.as_str()));
    let lines = known.map(|u| app.text(&format!("requirements_{u}")));
    let lines: Vec<_> = [app.text("requirements_title")]
        .into_iter()
        .chain(lines)
        .filter(|l| !l.is_empty())
        .collect();
    lines.join("\n")
}

pub fn requirements(app: &Installer, b: &mut B<'_>) -> El {
    let fatal = app.is_fatal();
    let (name, kind, heading) = match fatal {
        true => (
            "dialog-error",
            MessageKind::Error,
            tr("This computer cannot run the installer"),
        ),
        false => (
            "dialog-warning",
            MessageKind::Warning,
            tr("This computer is below the requirements"),
        ),
    };
    let mut parts = vec![picture(b, name, units::ICON_HUGE), title(b, heading)];
    let lacks = unmet(app);
    if !lacks.is_empty() {
        parts.push(InlineMessage::new(kind, lacks).build(b));
        if !fatal {
            let row = check_row(
                b,
                "continue-anyway",
                (
                    &tr("Continue anyway"),
                    &tr("The installation can be slow or can fail on this computer."),
                ),
                app.continue_anyway,
                |app: &mut Installer, on, _| app.continue_anyway = on,
            );
            parts.push(FormCard::new(card_width(b)).row(row).build(b));
        }
    }
    parts.push(power_off(b));
    centered(b, parts)
}

pub fn welcome(app: &Installer, b: &mut B<'_>) -> El {
    let brand = &app.system.brand;
    let image = brand.assets.get("welcome_image").map_or("", String::as_str);
    let logo = artwork(b, &[image, &brand.logo], "system-software-install");
    let live = app.is_live();
    let what = match live {
        true => trf(
            "Try %1 without changing this computer, or install it.",
            &[&brand.name],
        ),
        false => trf(
            "This wizard will guide you through installing %1 onto this computer.",
            &[&brand.name],
        ),
    };
    let mut parts = vec![
        logo.mb(units::LARGE_SPACING),
        bold_title(b, app.text("welcome_title")),
    ];
    let subtitle = app.text("welcome_subtitle");
    if !subtitle.is_empty() {
        parts.push(middle(b, subtitle));
    }
    parts.push(faint(b, what, 0.75).mb(units::LARGE_SPACING));
    let mut buttons = row().gap(units::LARGE_SPACING);
    if live {
        let label = trf("Try %1", &[&brand.name]);
        let quit = Button::new("try", key(&label, 't'));
        buttons = buttons.child(quit.on_press(|_: &mut Installer, ev| ev.close()).build(b));
    }
    let install = match live {
        true => tr("Install now"),
        false => app.text("welcome_button"),
    };
    let install = Button::new("install-now", key(&install, 'i'))
        .icon("arrow-right-symbolic")
        .on_press(|app: &mut Installer, ev| app.next(ev));
    parts.push(buttons.child(install.build(b)));
    centered(b, parts)
}

pub fn network(app: &Installer, b: &mut B<'_>) -> El {
    let offline = app.network == Network::Offline;
    let heading = match app.network {
        Network::Offline => tr("No internet connection"),
        _ if app.checking_network => tr("Checking the internet connection…"),
        _ => tr("Connected to the internet"),
    };
    let what = match offline {
        true => tr(
            "The selected image needs to be downloaded. Connect this computer to a network, then check again.",
        ),
        false => tr("The selected image is downloaded during the installation."),
    };
    let name = if offline {
        "network-offline"
    } else {
        "network-wired-activated"
    };
    let settings = Button::new("network-settings", key(&tr("Network settings"), 'e'))
        .icon("preferences-system-network-symbolic")
        .on_press(|app: &mut Installer, _| app.open_network_settings());
    let again = Button::new("network-again", key(&tr("Recheck"), 'r'))
        .icon("view-refresh-symbolic")
        .enabled(!app.checking_network)
        .on_press(|app: &mut Installer, _| app.check_network());
    let buttons = row().gap(units::LARGE_SPACING);
    let buttons = buttons.children([settings.build(b), again.build(b)]);
    let parts = vec![
        picture(b, name, units::ICON_HUGE),
        title(b, heading),
        faint(b, what, 0.75),
        buttons,
    ];
    centered(b, parts)
}

/// Says that the image can't be downloaded, on the confirm page.
pub fn network_gate(app: &Installer, b: &B<'_>) -> Option<El> {
    if !app.needs_network() {
        return None;
    }
    if app.checking_network {
        let text = tr("Checking the internet connection…");
        return Some(InlineMessage::new(MessageKind::Information, text).build(b));
    }
    if app.network != Network::Offline {
        return None;
    }
    let text = tr(
        "No internet connection was found, and the selected image needs to be downloaded. Connect and retry.",
    );
    let settings = Button::new("network-settings", tr("Network settings"))
        .icon("preferences-system-network-symbolic")
        .flat()
        .on_press(|app: &mut Installer, _| app.open_network_settings());
    let again = Button::new("network-again", tr("Retry"))
        .icon("view-refresh-symbolic")
        .flat()
        .on_press(|app: &mut Installer, _| app.check_network());
    let message = InlineMessage::new(MessageKind::Error, text);
    Some(message.action(settings).action(again).build(b))
}

pub fn prerelease(app: &Installer, b: &mut B<'_>) -> El {
    let said = app.system.prerelease.clone().filter(|t| !t.is_empty());
    let text = said.unwrap_or_else(|| {
        trf(
            "This copy of %1 is a pre-release. It may break, and its behaviour may change before the final release.",
            &[&app.system.brand.name],
        )
    });
    let sign = picture(b, "dialog-warning", units::ICON_ENORMOUS);
    let parts = vec![
        sign.mb(units::LARGE_SPACING),
        bold_title(b, tr("Disclaimer")),
        middle(b, text),
    ];
    centered(b, parts)
}

fn terms(b: &B<'_>, section: &Section) -> El {
    let mut parts = Vec::new();
    if !section.heading.is_empty() {
        parts.push(bold(b, section.heading.as_str()));
    }
    for block in &section.blocks {
        let text = match block {
            Block::Paragraph(text) => text.clone(),
            Block::List { ordered, items } => {
                let line = |(i, item): (usize, &String)| match ordered {
                    true => format!("{}. {item}", i + 1),
                    false => format!("• {item}"),
                };
                let lines: Vec<_> = items.iter().enumerate().map(line).collect();
                lines.join("\n")
            }
        };
        parts.push(label(b, text).mt(units::SMALL_SPACING));
    }
    col().w_full().gap(units::SMALL_SPACING).children(parts)
}

pub fn eula(app: &Installer, b: &mut B<'_>) -> El {
    let mut parts = vec![(bold_title(b, tr("Terms of use")), FAR)];
    let Some(Some(sections)) = &app.system.eula else {
        let error = tr("the terms of use cannot be read");
        let message = InlineMessage::new(MessageKind::Error, error).build(b);
        parts.push((message, FAR));
        parts.push((alone(power_off(b)), NEAR));
        return stacked(b, parts);
    };
    for section in sections {
        parts.push((terms(b, section), FAR));
    }
    let text = tr("I have read and accept the Terms of Use");
    let on = app.eula_accepted;
    let accept = check_button(b, "eula-accept", &text, on, |app: &mut Installer, on, _| {
        app.eula_accepted = on;
    });
    let accept = row().w_full().mt(units::LARGE_SPACING + 2.0).child(accept);
    parts.push((accept, NEAR));
    stacked(b, parts)
}

pub fn rst(_: &Installer, b: &mut B<'_>) -> El {
    let text = tr(
        "This computer uses Intel RST (RAID mode), which can hide disks. If the disk that you want is not in the list of the next step, switch the storage to AHCI in the firmware settings.",
    );
    let message = InlineMessage::new(MessageKind::Warning, text).build(b);
    let parts = vec![
        (bold_title(b, tr("Intel RST is on")), FAR),
        (message, FAR),
        (alone(power_off(b)), NEAR),
    ];
    stacked(b, parts)
}

/// Something is on its way.
pub fn waiting(b: &B<'_>, text: String) -> El {
    let line = row().items_center().gap(units::LARGE_SPACING);
    line.child(busy_indicator(b, &text, 32.0))
        .child(label(b, text))
}
