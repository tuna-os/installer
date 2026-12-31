//! What the pages say with the German catalog in use. A test binary of its own, because the
//! catalog is one for the whole process and the other tests read English.

use bootc_shared::branding::{self, Branding};
use bootc_shared::fishermand::daemon_probe_to_facts;
use bootc_shared::progress::Progress;
use bootc_shared::validate::Problem;
use bootc_wizard::screen::{Block, Screen};
use bootc_wizard::wizard::Desktop;
use bootc_wizard::{preview, words};
use serde_json::{Value, json};

fn page(name: &str) -> Screen {
    words::use_language("de_DE.UTF-8");
    let wizard = preview::open(name, Desktop::default()).unwrap();
    wizard.dialog().unwrap_or_else(|| wizard.screen())
}

#[test]
fn the_step_of_the_install_is_in_german() {
    let screen = page("install");
    let step = screen.blocks.iter().find_map(|block| match block {
        Block::Progress(progress) => Some(progress.step.clone()),
        _ => None,
    });
    let step = step.unwrap();
    assert!(step.ends_with("wird installiert …"), "{step}");
}

#[test]
fn a_disk_without_a_name_is_in_german() {
    words::use_language("de_DE.UTF-8");
    let probe = json!({
        "protocolVersion": 1,
        "disks": [{
            "path": "/dev/vda", "model": "", "vendor": "", "transport": "virtio",
            "sizeBytes": 64_u64 << 30, "sizeLabel": "64 GiB", "eligible": true,
        }],
    });
    let facts = daemon_probe_to_facts(&probe, &Value::Null).unwrap();
    assert_eq!(facts.disks[0].title, "VirtIO-Datenträger");
}

fn brand() -> Branding {
    branding::from_sources(None, None, "Example OS")
}

#[test]
fn a_step_without_an_id_is_in_german() {
    words::use_language("de_DE.UTF-8");
    let mut progress = Progress::new("Example OS");
    let say = |name: &str, progress: &mut Progress, at: u8| {
        let line = json!({ "type": "step", "step": at, "total_steps": 9, "step_name": name });
        progress.consume(&line.to_string());
        words::step(&brand(), progress)
    };
    assert_eq!(
        say("Installing OS", &mut progress, 1),
        "Example OS wird installiert …"
    );
    assert_eq!(
        say("Partitioning disk", &mut progress, 2),
        "Laufwerk wird eingerichtet …"
    );
    assert_eq!(say("A new step", &mut progress, 3), "A new step");
}

#[test]
fn a_step_of_the_daemon_is_in_german() {
    words::use_language("de_DE.UTF-8");
    let mut progress = Progress::new("Example OS");
    progress.step_id = "validate_device".into();
    assert_eq!(words::step(&brand(), &progress), "Laufwerk wird geprüft …");
}

#[test]
fn a_problem_is_in_german() {
    words::use_language("de_DE.UTF-8");
    let problem = |code: &str| Problem {
        field: "hostname".into(),
        code: code.into(),
        message: "say why".into(),
    };
    let said = words::problem(&brand(), &problem("hostname_required"));
    assert_eq!(said, "Geben Sie einen Namen für diesen Computer ein.");
    assert_eq!(words::problem(&brand(), &problem("brand_new")), "say why");
}

#[test]
fn a_product_keeps_its_own_lines() {
    words::use_language("de_DE.UTF-8");
    let file = json!({ "copy": { "step_partition": "Sorting the hats…" } });
    let brand = branding::from_sources(file.as_object(), None, "");
    assert_eq!(words::line(&brand, "step_partition"), "Sorting the hats…");
    assert_eq!(
        words::line(&brand, "filesystem_zfs_label"),
        "ZFS (experimentell)"
    );
    assert_eq!(words::line(&brand, "filesystem_xfs_label"), "");
}
