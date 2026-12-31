//! What was read in one language and is shown after the user picks another. A test binary of its
//! own, and one test, because the catalog is one for the whole process.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;

use bootc_shared::fishermand::daemon_probe_to_facts;
use bootc_wizard::screen::{Block, Screen};
use bootc_wizard::wizard::Desktop;
use bootc_wizard::{disks, preview, words};
use serde_json::{Value, json};

/// A daemon that wants another name for the computer.
fn daemon(folder: &std::path::Path) {
    let listener = UnixListener::bind(folder.join("io.tunaos.Fisherman")).unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut asked = BufReader::new(stream.try_clone().unwrap());
            let mut call = Vec::new();
            while asked.read_until(0, &mut call).is_ok_and(|n| n > 0) {
                call.clear();
                let reply = json!({ "parameters": { "valid": false, "errors": [
                    { "field": "hostname", "code": "hostname_required", "message": "say why" },
                ] } });
                let _ = stream.write_all(format!("{reply}\0").as_bytes());
            }
        }
    });
}

fn hostname_problem(screen: &Screen) -> String {
    let fields = screen
        .all_blocks()
        .into_iter()
        .flat_map(|block| match block {
            Block::Fields(fields) => fields.clone(),
            _ => Vec::new(),
        });
    let mut fields = fields.filter(|field| field.id == "hostname");
    fields.next().expect("the page asks for it").problem
}

#[test]
fn what_is_kept_follows_the_language() {
    let folder = std::env::temp_dir().join(format!("wizard-language-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    // SAFETY: nothing else runs yet.
    unsafe { std::env::set_var("FISHERMAND_SOCKET_DIR", &folder) };
    daemon(&folder);

    words::use_language("en_US.UTF-8");
    let probe = json!({
        "protocolVersion": 1,
        "disks": [{
            "path": "/dev/vda", "model": "", "vendor": "0x1af4", "transport": "virtio",
            "sizeBytes": 64_u64 << 30, "sizeLabel": "64 GiB", "eligible": true,
        }],
    });
    let facts = daemon_probe_to_facts(&probe, &Value::Null).unwrap();
    let disks = disks::list(&facts);
    let mut wizard = preview::open("account", Desktop::default()).unwrap();
    wizard.system.demo = false;
    wizard.write("hostname", "x");
    assert_eq!(disks[0].name(), "VirtIO disk");
    assert_eq!(
        hostname_problem(&wizard.screen()),
        "Enter a name for this computer."
    );

    words::use_language("de_DE.UTF-8");
    let shown = (
        disks[0].name().to_string(),
        hostname_problem(&wizard.screen()),
    );
    std::fs::remove_dir_all(&folder).unwrap();
    assert_eq!(
        shown,
        (
            "VirtIO-Datenträger".to_string(),
            "Geben Sie einen Namen für diesen Computer ein.".to_string()
        )
    );
}
