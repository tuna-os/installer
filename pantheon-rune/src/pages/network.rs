use bootc_shared::preflight;
use rune_pantheon::rune::{El, LiveRegion};
use rune_pantheon::{Build, Button, Event};

use super::{button_bar, warning};
use crate::app::Installer;
use crate::i18n::tr;
use crate::system;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Network {
    /// There, or not needed.
    #[default]
    Fine,
    Checking,
    Missing,
    /// Missing, and so is a program to set it up.
    NoSettings,
}

#[derive(Default)]
pub struct State {
    pub network: Network,
    turn: u64,
}

impl State {
    /// Nothing speaks against going on. A check can take a while.
    pub fn is_fine(&self) -> bool {
        matches!(self.network, Network::Fine | Network::Checking)
    }
}

/// Looks for a way to the image, when it has to come over the network.
pub fn check(app: &mut Installer, ev: &mut Event<'_>) {
    app.network.turn += 1;
    let turn = app.network.turn;
    if app.is_demo() || !app.needs_network() {
        app.network.network = Network::Fine;
        return;
    }
    app.network.network = Network::Checking;
    let image = app.image();
    let job = move || preflight::check_connectivity(&image);
    app.background(ev, job, move |app, there, _| {
        if app.network.turn == turn {
            app.network.network = if there {
                Network::Fine
            } else {
                Network::Missing
            };
        }
    });
}

fn settings(app: &mut Installer, ev: &mut Event<'_>) {
    if app.is_demo() {
        return;
    }
    app.background(ev, system::network_settings, |app, there, _| {
        if !there {
            app.network.network = Network::NoSettings;
        }
    });
}

/// What helps when there is no network.
pub fn buttons(b: &Build<'_, Installer>) -> El {
    let settings = Button::new("network-settings", tr("Network settings")).on_press(settings);
    let again = Button::new("recheck", tr("Recheck")).on_press(check);
    button_bar().child(settings.build(b)).child(again.build(b))
}

pub fn view(app: &Installer, mut content: El, b: &mut Build<'_, Installer>) -> El {
    let words = match app.network.network {
        Network::Fine => None,
        Network::Checking => Some(tr("Checking network connection…")),
        Network::Missing => Some(tr("No network connection. Connect, then press Recheck.")),
        Network::NoSettings => Some(tr(
            "No network settings tool was found. Connect with the panel's network icon, then \
             press Recheck.",
        )),
    };
    if let Some(words) = words {
        content = content.child(warning(words, b).live_region(LiveRegion::Polite));
    }
    content.child(buttons(b))
}
