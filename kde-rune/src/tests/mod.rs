//! The wizard without a window. Its work beside the window waits in `Installer::jobs`, and
//! each test says whether to do it.

mod daemon;
mod recipe;
mod walk;

use bootc_shared::branding::{self, Branding};
use bootc_shared::image_catalog::{self, Catalog};
use bootc_shared::model::DiskInfo;
use bootc_shared::probe::Facts;
use rune_plasma::testing::Tester;

use crate::installer::Installer;
use crate::steps::Step;
use crate::system::{Machine, System, empty_catalog};
use crate::{app, region};

const SHARED: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../shared");

fn read(path: &str) -> String {
    let path = format!("{SHARED}/{path}");
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn catalog() -> Catalog {
    image_catalog::parse_manifest(&read("catalog/fixtures/catalog.json")).unwrap()
}

fn brand() -> Branding {
    let file = serde_json::json!({ "id": "example", "name": "Example" });
    branding::from_sources(file.as_object(), None, "")
}

/// A computer with one disk, which has the system on it.
fn system() -> System {
    let disk = DiskInfo {
        path: "/dev/vda".into(),
        title: "Example Disk".into(),
        ..DiskInfo::default()
    };
    let facts = Facts {
        disks: vec![disk],
        ..Facts::default()
    };
    System {
        daemon: false,
        machine: Machine {
            facts,
            ..Machine::default()
        },
        brand: brand(),
        catalog: empty_catalog(),
        operator: None,
        nvidia: false,
        first_boot: false,
        prerelease: None,
        eula: None,
        languages: region::languages(),
        keyboards: region::keyboards(),
        timezones: region::timezones(),
    }
}

/// A wizard that did its first work, if there is a daemon to do it.
fn wizard(system: System) -> Tester<Installer> {
    let mut t = Tester::new(Installer::new(system, None), app::SIZE);
    t.act(|app, ev| app.start(ev));
    t
}

/// Does all the work there is, and what comes of it.
fn work(t: &mut Tester<Installer>) {
    loop {
        let mut jobs = Vec::new();
        t.act(|app, _| jobs = std::mem::take(&mut app.jobs));
        if jobs.is_empty() {
            return;
        }
        for job in jobs {
            t.act(|app, ev| job(app, ev));
        }
    }
}

/// Presses Next, which must lead to `to`.
fn next(t: &mut Tester<Installer>, to: Step) {
    t.click("next");
    assert_eq!(t.app().step, to);
}

/// Types into a field as a user does, who clicks it first.
fn fill(t: &mut Tester<Installer>, field: &str, text: &str) {
    t.click(field);
    t.type_text(text);
}
