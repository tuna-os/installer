//! What helps someone use this session: a screen reader and a larger display. Both change at
//! once, and the daemon has the new system start with them.

use bootc_shared::offline::host_command;
use serde_json::{Map, Value};

use crate::system;
use crate::wizard::Wizard;
use crate::words;

/// The sizes of the display on offer, in percent. 100 is there to go back to.
pub(crate) const SCALES: [u32; 5] = [100, 125, 150, 175, 200];

/// How the screen reader of a desktop is turned on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScreenReader {
    /// Not by the installer: nobody tried it on this desktop.
    #[default]
    Unknown,
    /// The session starts Orca by the status of the accessibility bus, as for Super+Alt+S.
    Status,
    /// The session reads a setting when it starts, so Orca is also started here.
    Setting,
}

const SETTING: [&str; 2] = [
    "org.gnome.desktop.a11y.applications",
    "screen-reader-enabled",
];
const STATUS: [&str; 4] = [
    "org.a11y.Bus",
    "/org/a11y/bus",
    "org.a11y.Status",
    "ScreenReaderEnabled",
];

impl ScreenReader {
    fn ask(self) -> Option<Vec<String>> {
        let argv = match self {
            Self::Unknown => return None,
            Self::Status => [&["busctl", "--user", "get-property"][..], &STATUS].concat(),
            Self::Setting => [&["gsettings", "get"][..], &SETTING].concat(),
        };
        Some(host_command(&argv))
    }

    fn turn(self, on: bool) -> Option<Vec<String>> {
        let on = if on { "true" } else { "false" };
        let argv = match self {
            Self::Unknown => return None,
            Self::Status => [
                &["busctl", "--user", "set-property"][..],
                &STATUS,
                &["b", on],
            ]
            .concat(),
            Self::Setting => [&["gsettings", "set"][..], &SETTING, &[on]].concat(),
        };
        Some(host_command(&argv))
    }

    /// Turns it on or off in this session, and says whether that worked.
    fn set(self, on: bool) -> bool {
        let done = self.turn(on).is_some_and(|argv| system::run(&argv));
        if done && self == Self::Setting {
            // It runs until it is turned off, so nothing waits for it.
            // Orca has no option that stops it.
            let does: &[&str] = if on {
                &["orca", "--replace"]
            } else {
                &["pkill", "-x", "orca"]
            };
            bootc_shared::preflight::apply_best_effort(&host_command(does));
        }
        done
    }
}

/// What was chosen, and what this session has.
#[derive(Default)]
pub(crate) struct Access {
    pub(crate) reader: bool,
    /// The user moved the switch. The daemon keeps what it was told, so it is told again.
    chosen: bool,
    pub(crate) scale: Option<u32>,
    pub(crate) problem: &'static str,
    /// Counts the changes, so that a late answer about an earlier one is dropped.
    turn: u64,
}

impl Access {
    /// What the daemon is told; nothing when the new system keeps its own.
    pub(crate) fn told(&self) -> Option<Value> {
        let mut told = Map::new();
        // One that was on before the installer started stays on too.
        if self.reader || self.chosen {
            told.insert("screenReader".into(), self.reader.into());
        }
        if let Some(scale) = self.scale {
            told.insert("scalePercent".into(), scale.into());
        }
        (!told.is_empty()).then(|| told.into())
    }
}

/// A screen that is on, in the mode it has. The refresh rate is in thousandths of a hertz.
#[derive(Debug, PartialEq)]
struct Output {
    name: String,
    mode: [u32; 3],
}

/// The screens that `cosmic-randr list --kdl` says are on.
fn outputs(list: &str) -> Vec<Output> {
    let mut found = Vec::new();
    let mut on = None;
    for line in list.lines().map(str::trim) {
        if let Some(output) = line.strip_prefix("output \"") {
            let name = output.split('"').next().unwrap_or("");
            on = output.contains("enabled=#true").then(|| name.to_owned());
        } else if let (Some(mode), Some(name)) = (line.strip_prefix("mode "), &on)
            && mode.contains("current=#true")
        {
            let numbers = mode.split_whitespace().take(3);
            let numbers: Vec<u32> = numbers.filter_map(|n| n.parse().ok()).collect();
            if let Ok(mode) = numbers.try_into() {
                let name = name.clone();
                found.push(Output { name, mode });
            }
        }
    }
    found
}

fn scale_command(output: &Output, percent: u32) -> Vec<String> {
    let [width, height, refresh] = output.mode;
    let scale = format!("{}.{:02}", percent / 100, percent % 100);
    let refresh = format!("{}.{:03}", refresh / 1000, refresh % 1000);
    let (width, height) = (width.to_string(), height.to_string());
    let how = ["--scale", &scale, "--refresh", &refresh];
    let what = [output.name.as_str(), &width, &height];
    host_command(&[&["cosmic-randr", "mode"][..], &how, &what].concat())
}

/// Sets the size on every screen that is on, and says whether that worked.
fn set_scale(percent: u32) -> bool {
    let argv = host_command(&["cosmic-randr", "list", "--kdl"]);
    let list = std::process::Command::new(&argv[0])
        .args(&argv[1..])
        .output();
    let list = list.map(|output| String::from_utf8_lossy(&output.stdout).into_owned());
    let screens = outputs(&list.unwrap_or_default());
    let set = |screen: &Output| system::run(&scale_command(screen, percent));
    // Every one of them, also after one that failed.
    let set: Vec<bool> = screens.iter().map(set).collect();
    !set.is_empty() && set.into_iter().all(|done| done)
}

impl Wizard {
    /// Whether the first page offers it. Only the daemon can hand it to the new system, and
    /// only a live session is there to be changed.
    pub(crate) fn offers_access(&self) -> bool {
        let any = self.desktop.screen_reader != ScreenReader::Unknown || self.desktop.scales;
        any && self.system.daemon && self.system.facts.is_live
    }

    /// Looks whether the screen reader is on: a shortcut of the desktop turns it on too.
    pub(crate) fn look_at_reader(&mut self) {
        if !self.is_real() || !self.offers_access() {
            return;
        }
        let Some(argv) = self.desktop.screen_reader.ask() else {
            return;
        };
        let turn = self.access.turn;
        let ask = move || {
            let output = std::process::Command::new(&argv[0])
                .args(&argv[1..])
                .output();
            let output = output.ok().filter(|output| output.status.success())?;
            Some(output.stdout.trim_ascii().ends_with(b"true"))
        };
        self.background(ask, move |wizard, on| {
            if let Some(on) = on.filter(|_| wizard.access.turn == turn) {
                wizard.access.reader = on;
            }
        });
    }

    pub(crate) fn turn_reader(&mut self, on: bool) {
        let before = std::mem::replace(&mut self.access.reader, on);
        self.access.chosen = true;
        let how = self.desktop.screen_reader;
        self.change_session(
            move || how.set(on),
            move |access| {
                access.reader = before;
                access.problem = words::NO_READER;
            },
        );
    }

    pub(crate) fn pick_scale(&mut self, percent: &str) {
        let percent = percent.parse().ok();
        let Some(percent) = percent.filter(|percent| SCALES.contains(percent)) else {
            return;
        };
        let before = self.access.scale.replace(percent);
        self.change_session(
            move || set_scale(percent),
            move |access| {
                access.scale = before;
                access.problem = words::NO_SCALE;
            },
        );
    }

    /// Does `change` to this session, and `undo` when it doesn't work.
    fn change_session(
        &mut self,
        change: impl FnOnce() -> bool + Send + 'static,
        undo: impl FnOnce(&mut Access) + Send + 'static,
    ) {
        self.access.problem = "";
        self.access.turn += 1;
        if !self.is_real() {
            return;
        }
        let turn = self.access.turn;
        self.background(change, move |wizard, done| {
            if !done && wizard.access.turn == turn {
                undo(&mut wizard.access);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = "output \"eDP-1\" enabled=#true {\n  scale 1.00\n  modes {\n    \
        mode 2560 1600 60002 current=#true preferred=#true\n    mode 1920 1200 59950\n  }\n}\n\
        output \"HDMI-A-1\" enabled=#false {\n  modes {\n    mode 1920 1080 60000 current=#true\n  \
        }\n}\n";

    #[test]
    fn a_screen_that_is_on_keeps_its_mode() {
        let found = outputs(LIST);
        assert_eq!(
            found,
            [Output {
                name: "eDP-1".into(),
                mode: [2560, 1600, 60002]
            }]
        );
        let argv = scale_command(&found[0], 150).join(" ");
        assert!(
            argv.ends_with("cosmic-randr mode --scale 1.50 --refresh 60.002 eDP-1 2560 1600"),
            "{argv}"
        );
        assert!(outputs("no").is_empty());
    }

    #[test]
    fn each_desktop_has_its_own_way_to_the_screen_reader() {
        let turn = |how: ScreenReader| how.turn(true).map(|argv| argv.join(" "));
        let status = turn(ScreenReader::Status).unwrap();
        assert!(status.ends_with("org.a11y.Status ScreenReaderEnabled b true"));
        let setting = turn(ScreenReader::Setting).unwrap();
        assert!(setting.ends_with("screen-reader-enabled true"));
        assert_eq!(turn(ScreenReader::Unknown), None);
    }

    #[test]
    fn the_daemon_is_told_what_was_chosen() {
        let mut access = Access::default();
        assert_eq!(access.told(), None);
        // On before the installer started.
        access.reader = true;
        assert_eq!(
            access.told(),
            Some(serde_json::json!({ "screenReader": true }))
        );
        (access.reader, access.chosen, access.scale) = (false, true, Some(125));
        let told = serde_json::json!({ "screenReader": false, "scalePercent": 125 });
        assert_eq!(access.told(), Some(told));
    }
}
