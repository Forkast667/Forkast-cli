//! End-to-end tests of the binary against the engine's recorded testnet bundle.

use assert_cmd::Command;
use std::path::PathBuf;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../Forkast-engine/tests/fixtures")
}

fn forkast() -> Command {
    let mut command = Command::cargo_bin("forkast").expect("binary");
    command
        .env_remove("STELLAR_RPC_URL")
        .env_remove("FORKAST_DATALAKE_URL");
    command
}

/// `forkast replay` over the whole fixture bundle.
fn replay() -> Command {
    let contracts = std::fs::read_to_string(fixtures().join("contracts.txt"))
        .expect("fixture contracts")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(",");
    let mut command = forkast();
    command
        .args(["replay", "--source", "file", "--contract", &contracts])
        .arg("--file")
        .arg(fixtures().join("testnet.bundle.json"));
    command
}

fn stdout(command: &mut Command) -> String {
    String::from_utf8(command.assert().get_output().stdout.clone()).expect("utf-8")
}

#[test]
fn lists_targets() {
    let out = stdout(forkast().args(["config", "targets"]));
    assert!(out.contains("29.0.2") && out.contains("30.0.1") && out.contains("(next)"));
}

#[test]
fn same_protocol_passes_the_gate_and_writes_both_reports() {
    let dir = tempfile::tempdir().expect("tempdir");
    let json = dir.path().join("report.json");
    let markdown = dir.path().join("report.md");
    replay()
        .args(["--fail-on", "any-change,no-replay"])
        .arg("--out")
        .arg(&json)
        .arg("--markdown-out")
        .arg(&markdown)
        .assert()
        .code(0);
    let report: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(json).expect("json")).expect("valid");
    assert_eq!(report["format"], "forkast-report/1");
    assert_eq!(report["summary"]["changed"], 0);
    let markdown = std::fs::read_to_string(markdown).expect("markdown");
    assert!(markdown.contains("No replayed call changed."));
}

#[test]
fn a_broken_rule_exits_with_1_and_names_it() {
    let dir = tempfile::tempdir().expect("tempdir");
    let change = dir.path().join("override.json");
    std::fs::write(&change, r#"{"label":"dear","cpu_cost_percent":100000}"#).expect("write");
    let assert = replay()
        .arg("--settings-override")
        .arg(change)
        .args(["--fail-on", "new-failure", "--format", "markdown"])
        .assert()
        .code(1);
    let output = assert.get_output();
    assert!(String::from_utf8_lossy(&output.stderr).contains("fail-on new-failure"));
    assert!(String::from_utf8_lossy(&output.stdout).contains("new failure"));
}

#[test]
fn a_recorded_bundle_replays_by_hash() {
    let dir = tempfile::tempdir().expect("tempdir");
    let bundle = dir.path().join("bundle.json");
    let first = stdout(replay().args(["--format", "json", "--record"]).arg(&bundle));
    let report: serde_json::Value = serde_json::from_str(&first).expect("json");
    let hash = report["calls"][0]["tx_hash"].as_str().expect("hash");
    let again = stdout(
        forkast()
            .args(["tx", hash, "--source", "file", "--format", "json", "--file"])
            .arg(&bundle),
    );
    let again: serde_json::Value = serde_json::from_str(&again).expect("json");
    assert_eq!(again["summary"]["replayed"], 1);
}

#[test]
fn usage_and_input_errors_exit_with_2() {
    for args in [
        vec![
            "replay",
            "--contract",
            "nonsense",
            "--from",
            "1",
            "--to",
            "2",
        ],
        vec!["tx", "abc"],
        vec!["replay", "--fail-on", "bogus"],
    ] {
        forkast().args(&args).assert().code(2);
    }
    replay().args(["--target", "99"]).assert().code(2);
}

#[test]
fn rpc_source_requires_a_url() {
    let assert = forkast().args(["tx", &"0".repeat(64)]).assert().code(2);
    let stderr = String::from_utf8_lossy(&assert.get_output().stderr).into_owned();
    assert!(stderr.contains("STELLAR_RPC_URL"), "{stderr}");
}
