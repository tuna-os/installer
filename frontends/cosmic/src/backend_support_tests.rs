//! `backends` in frontend.json says what this frontend asks of each backend
//! (#684, shared/README.md, "What each frontend declares"). These tests hold
//! the code to that declaration, and show that the daemon backend gives its
//! reason and never runs the fisherman CLI. They need no mock daemon. A pass
//! here is not evidence of a native install.

use std::collections::BTreeSet;
use std::path::Path;

use serde_json::Value;

use crate::daemon_flow_tests::Wizard;
use crate::offline::Use;
use crate::{fishermand, source_check, Message, Page};

fn declared(backend: &str) -> BTreeSet<String> {
    let meta: Value = serde_json::from_str(include_str!("../frontend.json")).unwrap();
    let operations = meta["backends"][backend].as_array().expect("no declaration");
    operations.iter().map(|o| o.as_str().unwrap().to_string()).collect()
}

/// The code of this crate and of shared/rust without the tests.
fn production_code() -> String {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut all = String::new();
    let trees = [here.join("src"), here.join("../../shared/rust/src")];
    for entry in trees.iter().flat_map(|src| std::fs::read_dir(src).unwrap().flatten()) {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.ends_with(".rs") || name.ends_with("_tests.rs") || name == "recipe_compliance.rs" {
            continue;
        }
        let text = std::fs::read_to_string(entry.path()).unwrap();
        all.push_str(text.split("#[cfg(test)]\nmod tests").next().unwrap());
    }
    all
}

/// The word after each `prefix` in `code`.
fn words_after(code: &str, prefix: &str) -> BTreeSet<String> {
    code.split(prefix)
        .skip(1)
        .map(|rest| rest.chars().take_while(|c| c.is_ascii_alphanumeric()).collect::<String>())
        .filter(|word| !word.is_empty())
        .collect()
}

fn snake_case(method: &str) -> String {
    let mut out = String::new();
    for c in method.chars() {
        if c.is_ascii_uppercase() && !out.is_empty() {
            out.push('_');
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}

#[test]
fn backend_the_daemon_methods_are_the_declared_ones() {
    let code = production_code();
    // Each call names its method by the FISHERMAN constant. The names in
    // full are errors of the daemon.
    let methods = words_after(&code, "\"{FISHERMAN}.");
    assert!(!code.contains("call(\"io.tunaos.") && !code.contains("call_more(\"io.tunaos."));
    assert_eq!(methods, declared("daemon"));
    for method in &methods {
        let call = format!("fishermand::{}(", snake_case(method));
        assert!(code.contains(&call), "the wizard does not call {method}");
    }
}

/// `offline::Use` is each thing that the one resolver can run.
#[test]
fn backend_the_cli_operations_are_the_declared_ones() {
    let code = include_str!("../../../shared/rust/src/offline.rs");
    let (_, body) = code.split_once("pub enum Use {\n").unwrap();
    let (body, _) = body.split_once("\n}").unwrap();
    let operations: BTreeSet<String> = body
        .lines()
        .filter_map(|line| line.trim().strip_suffix(','))
        .filter(|name| name.chars().all(char::is_alphanumeric))
        .map(str::to_lowercase)
        .collect();
    assert_eq!(operations, declared("legacy"));
}

/// The control of the tests below: the legacy backend does reach the CLI,
/// and `cli_calls` sees it.
#[test]
fn backend_legacy_asks_the_cli() {
    let w = Wizard::start_without_daemon(false);
    assert!(w.cli_calls().contains(&Use::Probe), "{:?}", w.cli_calls());
}

#[test]
fn backend_an_unreachable_daemon_is_a_failed_probe() {
    let w = Wizard::start_without_daemon(true);
    let reason = w.app.disk_error().expect("the probe did not fail");
    assert!(reason.contains("cannot reach fishermand"), "{reason}");
    assert_eq!(w.cli_calls(), []);
}

/// The confirm page: no source check, no plan, and a reason that holds
/// Install.
#[test]
fn backend_an_unreachable_daemon_holds_install_on_the_confirm_page() {
    let mut w = Wizard::start_without_daemon(true);
    w.send(Message::HostnameChanged("tuna".into()));
    w.enter(Page::Confirm);
    let problems: Vec<_> = w.app.confirm_problems().iter().map(|p| p.message.clone()).collect();
    assert_eq!(problems, [crate::i18n::tr(crate::ui::copy::DONE_DAEMON_UNREACHABLE)]);
    assert!(w.app.source_rows().is_empty());
    assert!(w.app.plan_rows().is_empty());
    w.app.erase_countdown = 0;
    w.send(Message::StartInstall);
    assert_eq!(w.app.page(), Page::Confirm, "Install started with no daemon");
    assert_eq!(w.cli_calls(), []);
}

/// A daemon that goes away after the confirm page passed.
#[test]
fn backend_an_unreachable_daemon_is_a_failed_install() {
    let mut w = Wizard::start_without_daemon(true);
    w.app.page = Page::Confirm;
    w.send(Message::StartInstall);
    assert_eq!(w.app.page(), Page::Done);
    assert!(!w.app.install_ok());
    assert_eq!(w.app.daemon_failure(), Some("daemon_unreachable"));
    let log = w.install_log();
    assert!(log.contains("cannot reach fishermand"), "{log}");
    assert_eq!(w.cli_calls(), []);
}

/// `ReuseSelected` asks for a source check and a plan, which are the CLI's.
/// Its control shows only with a reuse source, and a Probe reply of the
/// daemon never gives one, also when it carries the CLI's `bootc_store`.
#[test]
fn backend_the_daemon_offers_no_reuse_source() {
    let shared = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shared/probe");
    let read = |path: &str| -> Value {
        serde_json::from_str(&std::fs::read_to_string(shared.join(path)).unwrap()).unwrap()
    };
    let cases = read("source-reuse-cases.json");
    let mut offered = 0;
    let mut w = Wizard::start_without_daemon(true);
    for case in cases["cases"].as_array().unwrap() {
        let Some(fixture) = case["fixture"].as_str() else { continue };
        let update_ref = case["update_ref"].as_str().unwrap();
        let mut probe = serde_json::json!({
            "protocol_version": 1,
            "live": {"is_live": false},
            "bootc_store": read(&format!("fixtures/bootc-store/{fixture}")),
        });
        if source_check::reuse_source(Some(&probe.to_string()), update_ref).is_none() {
            continue;
        }
        offered += 1;
        probe["live"] = serde_json::json!({"isLive": false, "liveImage": null});
        let gates = serde_json::json!({"gates": []});
        let facts = fishermand::daemon_probe_to_facts(&probe, &gates).unwrap();
        w.send(Message::Probed(Ok(facts)));
        w.app.recipe.target_imgref = update_ref.to_string();
        w.app.refresh_reuse();
        assert!(w.app.reuse_source().is_none(), "{fixture}");
    }
    assert!(offered > 0, "no case offers a reuse source");
    assert_eq!(w.cli_calls(), []);
}
