//! Terminal table and Markdown renderings of a report.

use forkast_engine::{CallDiff, Report};
use std::cmp::Reverse;
use std::fmt::Write;

/// Calls listed in the human-readable formats. JSON always holds all of them.
const TOP: usize = 20;

/// Changed calls, worst first: new failures, changed results, then fee increase.
fn regressions(report: &Report) -> Vec<&CallDiff> {
    let mut calls: Vec<&CallDiff> = report.calls.iter().filter(|c| c.changed).collect();
    calls.sort_by_key(|c| {
        Reverse((
            c.success.before && !c.success.after,
            c.result.changed() || c.events_changed || c.state_changes > 0,
            c.fee_delta().unwrap_or(0),
            c.cpu.after.saturating_sub(c.cpu.before),
        ))
    });
    calls
}

fn what_changed(call: &CallDiff) -> String {
    let mut notes = Vec::new();
    match (call.success.before, call.success.after) {
        (true, false) => notes.push("new failure"),
        (false, true) => notes.push("now succeeds"),
        _ => {}
    }
    if call.result.changed() {
        notes.push("result");
    }
    if call.events_changed {
        notes.push("events");
    }
    if call.state_changes > 0 {
        notes.push("state");
    }
    if notes.is_empty() {
        notes.push("resources");
    }
    notes.join(", ")
}

fn fee_text(call: &CallDiff) -> String {
    match (call.fee.before, call.fee.after) {
        (Some(before), Some(after)) => match call.fee_delta_percent() {
            Some(percent) => format!("{before} -> {after} ({percent:+.1}%)"),
            None => format!("{before} -> {after}"),
        },
        _ => "-".into(),
    }
}

fn cpu_text(call: &CallDiff) -> String {
    format!("{} -> {}", call.cpu.before, call.cpu.after)
}

fn target_text(report: &Report) -> String {
    let target = &report.target;
    let settings = target
        .settings_label
        .as_ref()
        .map(|label| format!(", {label}"))
        .unwrap_or_default();
    format!(
        "protocol {} (soroban-env-host {}){settings}",
        target.protocol, target.host_version
    )
}

fn short(hash: &str) -> &str {
    hash.get(..12).unwrap_or(hash)
}

fn headline(report: &Report) -> Vec<(&'static str, String)> {
    let s = &report.summary;
    let max_fee = s
        .max_fee_delta_percent
        .map_or_else(|| "-".into(), |p| format!("{p:+.1}%"));
    vec![
        ("Selected", s.selected.to_string()),
        ("Replayed", s.replayed.to_string()),
        ("Unreliable", s.unreliable.to_string()),
        ("Changed", s.changed.to_string()),
        ("New failures", s.new_failures.to_string()),
        ("Fixed failures", s.fixed_failures.to_string()),
        ("Largest fee change", max_fee),
        (
            "Total fee (stroops)",
            format!("{} -> {}", s.total_fee.before, s.total_fee.after),
        ),
        (
            "Total CPU instructions",
            format!("{} -> {}", s.total_cpu.before, s.total_cpu.after),
        ),
    ]
}

fn warnings(report: &Report) -> Vec<String> {
    let mut out = Vec::new();
    if report.summary.replayed == 0 {
        out.push("Nothing was diffed, so this report says nothing about the target.".into());
    }
    if report.summary.truncated {
        out.push("The transaction limit was reached; later traffic was not replayed.".into());
    }
    let approximated = report
        .calls
        .iter()
        .filter(|c| !c.approximated.is_empty())
        .count();
    if approximated > 0 {
        out.push(format!(
            "{approximated} diffed call(s) used approximated ledger entries (listed in the JSON report)."
        ));
    }
    let ignored = report
        .calls
        .iter()
        .filter(|c| !c.ignored_checks.is_empty())
        .count();
    if ignored > 0 {
        out.push(format!(
            "{ignored} call(s) had a network rule left unchecked because the control run disagreed with the chain."
        ));
    }
    out
}

pub fn table(report: &Report) -> String {
    let mut out = format!(
        "Forkast replay of ledgers {}..={}\nTarget: {}\n\n",
        report.ledgers.from,
        report.ledgers.to,
        target_text(report)
    );
    for (name, value) in headline(report) {
        let _ = writeln!(out, "  {name:<24}{value}");
    }
    let calls = regressions(report);
    if !calls.is_empty() {
        // Wide enough for the longest list of changes, so columns never touch.
        let longest = calls.iter().take(TOP).map(|c| what_changed(c).len()).max();
        let width = longest.unwrap_or(0).max("CHANGE".len()) + 2;
        let _ = writeln!(
            out,
            "\n{:<14}{:<20}{:<width$}{:<28}CPU",
            "TX", "FUNCTION", "CHANGE", "FEE"
        );
        for call in calls.iter().take(TOP) {
            let _ = writeln!(
                out,
                "{:<14}{:<20}{:<width$}{:<28}{}",
                short(&call.tx_hash),
                call.function.chars().take(19).collect::<String>(),
                what_changed(call),
                fee_text(call),
                cpu_text(call)
            );
        }
        if calls.len() > TOP {
            let _ = writeln!(out, "... and {} more (see JSON)", calls.len() - TOP);
        }
    }
    if !report.unreliable.is_empty() {
        let _ = writeln!(out, "\nExcluded by the control check:");
        for item in report.unreliable.iter().take(TOP) {
            let _ = writeln!(
                out,
                "  {} {}: {}",
                short(&item.tx_hash),
                item.function,
                item.reason
            );
        }
    }
    for warning in warnings(report) {
        let _ = writeln!(out, "\nWarning: {warning}");
    }
    out
}

/// Keeps contract-controlled text from breaking the table or mentioning users.
fn cell(text: &str) -> String {
    text.replace(['\r', '\n'], " ")
        .replace('|', "\\|")
        .replace('<', "&lt;")
        .replace('@', "&#64;")
        .replace('`', "'")
}

pub fn markdown(report: &Report) -> String {
    let mut out = format!(
        "## Forkast replay report\n\nLedgers {}..={}, target {}.\n\n| Metric | Value |\n|---|---|\n",
        report.ledgers.from,
        report.ledgers.to,
        cell(&target_text(report))
    );
    for (name, value) in headline(report) {
        let _ = writeln!(out, "| {name} | {value} |");
    }
    for warning in warnings(report) {
        let _ = writeln!(out, "\n> **Warning:** {warning}");
    }
    let calls = regressions(report);
    if calls.is_empty() {
        if report.summary.replayed > 0 {
            out.push_str("\nNo replayed call changed.\n");
        }
    } else {
        out.push_str("\n### Changed calls\n\n| Transaction | Function | Change | Fee (stroops) | CPU | Error |\n|---|---|---|---|---|---|\n");
        for call in calls.iter().take(TOP) {
            let _ = writeln!(
                out,
                "| `{}` | {} | {} | {} | {} | {} |",
                short(&call.tx_hash),
                cell(&call.function),
                what_changed(call),
                fee_text(call),
                cpu_text(call),
                cell(call.error.after.as_deref().unwrap_or(""))
            );
        }
        if calls.len() > TOP {
            let _ = writeln!(
                out,
                "\n{} more changed calls are in the JSON report.",
                calls.len() - TOP
            );
        }
    }
    if !report.unreliable.is_empty() {
        let _ = writeln!(
            out,
            "\n<details><summary>{} transaction(s) excluded by the control check</summary>\n\n| Transaction | Function | Reason |\n|---|---|---|",
            report.unreliable.len()
        );
        for item in report.unreliable.iter().take(TOP) {
            let _ = writeln!(
                out,
                "| `{}` | {} | {} |",
                short(&item.tx_hash),
                cell(&item.function),
                cell(&item.reason)
            );
        }
        out.push_str("\n</details>\n");
    }
    out
}
