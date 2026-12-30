//! The pages with something to know before anything is chosen: welcome, network, disclaimer and
//! Intel RST.

use std::path::Path;
use std::sync::Once;

use bootc_shared::branding::{self, LogoSource};
use bootc_shared::{hardware, offline, preflight, tour};
use rune_xfce::rune::{El, col, row};
use rune_xfce::{Build, Button, Event, Style, actions, bold, icon, label, unmarked, warning};

use super::{body, page};
use crate::app::Installer;
use crate::gate::power_off;
use crate::i18n::{tr, tr_with};

/// The product's own picture, when there is one.
pub fn logo(app: &Installer, b: &Build<'_, Installer>) -> Option<El> {
    const SIZE: f32 = 96.0;
    let name = match branding::logo_source(&app.system.brand.logo, offline::in_flatpak()) {
        LogoSource::None => return None,
        LogoSource::File(path) => {
            // The icons have a folder and a name.
            let path = Path::new(&path).to_owned();
            static FOLDER: Once = Once::new();
            FOLDER.call_once(|| {
                if let Some(folder) = path.parent() {
                    icon::add_search_path(folder);
                }
            });
            path.file_stem()?.to_string_lossy().into_owned()
        }
        LogoSource::Theme(name) => name,
    };
    icon::natural_picture(&name, SIZE)?;
    let picture = icon::any(&name, SIZE, Style::of(b).fg);
    Some(row().w_full().child(picture))
}

pub fn welcome(app: &Installer, b: &mut Build<'_, Installer>) -> El {
    let brand = app.system.brand;
    let title = rune_xfce::title(b, brand.text("welcome_title")).mb(12.0);
    let mut all = body();
    if let Some(logo) = logo(app, b) {
        all = all.child(logo);
    }
    all = all.child(title);
    let subtitle = brand.text("welcome_subtitle");
    if !subtitle.is_empty() {
        all = all.child(label(b, subtitle));
    }
    let product = [("product", app.system.product())];
    let words = tr_with(
        "This assistant installs {product} on this computer.\n\nYou'll choose what to install \
         and where; nothing is written to any disk until you confirm on the final step.",
        &product,
    );
    // Trying is what the live session is for: the wizard only gets out of the way.
    let try_it = Button::new("try", tr_with("Try {product}", &product)).wide();
    let try_it = try_it.on_press(|_, ev| ev.close());
    all = all.child(label(b, words)).child(try_it.build(b));
    if app.system.tour.is_empty() {
        return all;
    }
    all.child(slides(app, b))
}

fn slides(app: &Installer, b: &Build<'_, Installer>) -> El {
    let slides = &app.system.tour;
    let at = tour::clamp_index(app.slide, slides.len());
    let (name, about) = &slides[at];
    let slide = col().w_full().gap(2.0);
    let slide = slide.child(bold(b, name)).child(label(b, about));
    let place = tr_with(
        "{current} of {total}",
        &[
            ("current", &(at + 1).to_string()),
            ("total", &slides.len().to_string()),
        ],
    );
    let previous = Button::new("previous", tr("Previous slide"))
        .icon("go-previous-symbolic")
        .enabled(at > 0)
        .on_press(|app: &mut Installer, _| app.slide -= 1);
    let next = Button::new("next-slide", tr("Next slide"))
        .icon("go-next-symbolic")
        .enabled(at + 1 < slides.len())
        .on_press(|app: &mut Installer, _| app.slide += 1);
    let pager = row()
        .gap(8.0)
        .items_center()
        .child(previous.build(b))
        .child(label(b, place))
        .child(next.build(b));
    col()
        .w_full()
        .mt(12.0)
        .gap(6.0)
        .child(slide)
        .child(row().w_full().center().child(pager))
}

pub struct Network {
    pub online: bool,
    pub message: String,
}

impl Default for Network {
    fn default() -> Self {
        Self {
            online: true,
            message: String::new(),
        }
    }
}

pub fn check_network(app: &mut Installer, ev: &mut Event<'_>) {
    app.network = Network::default();
    if app.system.demo {
        return;
    }
    app.network.message = tr("Checking network connection…");
    let image = app.source_and_target().0;
    let job = move || preflight::check_connectivity(&image);
    app.background(ev, job, |app, online, _| {
        app.network = Network {
            online,
            message: match online {
                true => String::new(),
                false => tr("No network connection. Connect, then press Recheck."),
            },
        };
    });
}

/// Opens the desktop's own network settings and says whether there are any.
pub fn open_network_settings() -> bool {
    let command = hardware::network_settings_command();
    let Some((program, args)) = command.split_first() else {
        return false;
    };
    let started = std::process::Command::new(program).args(args).spawn();
    // Give it a moment to say that there is none, and let it be otherwise.
    let Ok(mut child) = started else {
        return false;
    };
    std::thread::sleep(std::time::Duration::from_millis(300));
    !matches!(child.try_wait(), Ok(Some(status)) if !status.success())
}

pub fn network(app: &Installer, b: &mut Build<'_, Installer>) -> El {
    let settings = Button::new("network-settings", tr("Network settings"));
    let settings = settings.on_press(|app: &mut Installer, ev| {
        app.background(ev, open_network_settings, |app, opened, _| {
            if !opened {
                app.network.online = false;
                app.network.message = tr(
                    "No network settings tool was found. Connect with the panel's network icon, \
                     then press Recheck.",
                );
            }
        });
    });
    let recheck = Button::new("recheck", unmarked(&tr("_Recheck"))).on_press(check_network);
    let mut all = page(b, tr("Network"));
    if !app.network.message.is_empty() {
        all = all.child(warning(b, &app.network.message));
    }
    all.child(actions([settings.build(b), recheck.build(b)]))
}

pub fn disclaimer(app: &Installer, b: &mut Build<'_, Installer>) -> El {
    let own = app.system.disclaimer.clone();
    let own = own.filter(|words| !words.is_empty());
    let words = own.unwrap_or_else(|| {
        tr(
            "This is pre-release software. It may break, and it may lose data. Do not install it \
            on a computer that matters.",
        )
    });
    page(b, tr("Disclaimer")).child(label(b, words))
}

pub fn rst(b: &mut Build<'_, Installer>) -> El {
    let words = tr(
        "This computer uses Intel RST (RAID mode), which can hide disks. If the disk that you \
         want is not in the list of the next step, switch the storage to AHCI in the firmware \
         settings.",
    );
    let off = Button::new("power-off", unmarked(&tr("_Power off"))).on_press(|_, _| power_off());
    page(b, tr("Intel RST"))
        .child(warning(b, words).role("alert"))
        .child(actions([off.build(b)]))
}
