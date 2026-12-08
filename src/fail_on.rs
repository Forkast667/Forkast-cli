//! `--fail-on` thresholds, for use as a CI gate.

use forkast_engine::{CallDiff, Report};
use std::str::FromStr;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Metric {
    Fee,
    Cpu,
    Mem,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Limit {
    /// Percent increase over the control value.
    Percent(f64),
    /// Absolute increase.
    Absolute(u64),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rule {
    NewFailure,
    ResultChange,
    AnyChange,
    /// Nothing passed the control check, so the report proves nothing.
    NoReplay,
    /// Share of selected transactions that failed the control check, in percent.
    Unreliable(f64),
    Increase(Metric, Limit),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rules(pub Vec<Rule>);

fn percent(text: &str) -> Result<f64, String> {
    text.strip_suffix('%')
        .and_then(|n| n.parse::<f64>().ok())
        .filter(|n| n.is_finite() && *n >= 0.0)
        .ok_or_else(|| format!("expected a percentage such as 20%, got {text:?}"))
}

fn parse_rule(text: &str) -> Result<Rule, String> {
    match text {
        "new-failure" => return Ok(Rule::NewFailure),
        "result-change" => return Ok(Rule::ResultChange),
        "any-change" => return Ok(Rule::AnyChange),
        "no-replay" => return Ok(Rule::NoReplay),
        _ => {}
    }
    let unknown = || {
        format!(
            "unknown rule {text:?}; use new-failure, result-change, any-change, no-replay, \
             unreliable:N%, or fee|cpu|mem:+N[%]"
        )
    };
    let (name, value) = text.split_once(':').ok_or_else(unknown)?;
    let metric = match name {
        "unreliable" => return Ok(Rule::Unreliable(percent(value)?)),
        "fee" => Metric::Fee,
        "cpu" => Metric::Cpu,
        "mem" => Metric::Mem,
        _ => return Err(unknown()),
    };
    let value = value.strip_prefix('+').unwrap_or(value);
    let limit = if value.ends_with('%') {
        Limit::Percent(percent(value)?)
    } else {
        Limit::Absolute(
            value
                .parse()
                .map_err(|_| format!("expected a number or percentage, got {value:?}"))?,
        )
    };
    Ok(Rule::Increase(metric, limit))
}

impl FromStr for Rules {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        text.split(',')
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .map(parse_rule)
            .collect::<Result<_, _>>()
            .map(Rules)
    }
}

fn values(call: &CallDiff, metric: Metric) -> Option<(u64, u64)> {
    // Usage of a failed run stops where it failed, so it is not comparable.
    if !(call.success.before && call.success.after) {
        return None;
    }
    match metric {
        Metric::Fee => Some((
            u64::try_from(call.fee.before?).ok()?,
            u64::try_from(call.fee.after?).ok()?,
        )),
        Metric::Cpu => Some((call.cpu.before, call.cpu.after)),
        Metric::Mem => Some((call.mem.before, call.mem.after)),
    }
}

fn exceeds(call: &CallDiff, metric: Metric, limit: Limit) -> bool {
    let Some((before, after)) = values(call, metric) else {
        return false;
    };
    let increase = after.saturating_sub(before);
    match limit {
        Limit::Absolute(max) => increase > max,
        Limit::Percent(max) => {
            increase > 0 && (before == 0 || increase as f64 * 100.0 / before as f64 > max)
        }
    }
}

impl Rules {
    /// One message per rule the report breaks.
    pub fn violations(&self, report: &Report) -> Vec<String> {
        let summary = &report.summary;
        let count = |predicate: &dyn Fn(&CallDiff) -> bool| {
            report.calls.iter().filter(|c| predicate(c)).count()
        };
        self.0
            .iter()
            .filter_map(|rule| match *rule {
                Rule::NewFailure => (summary.new_failures > 0)
                    .then(|| format!("new-failure: {} call(s)", summary.new_failures)),
                Rule::ResultChange => {
                    let n = count(&|c| c.result.changed() || c.events_changed);
                    (n > 0).then(|| format!("result-change: {n} call(s)"))
                }
                Rule::AnyChange => (summary.changed > 0)
                    .then(|| format!("any-change: {} call(s)", summary.changed)),
                Rule::NoReplay => (summary.replayed == 0)
                    .then(|| "no-replay: no transaction passed the control check".to_string()),
                Rule::Unreliable(max) => {
                    let share = if summary.selected == 0 {
                        0.0
                    } else {
                        summary.unreliable as f64 * 100.0 / summary.selected as f64
                    };
                    (share > max).then(|| format!("unreliable: {share:.1}% exceeds {max}%"))
                }
                Rule::Increase(metric, limit) => {
                    let n = count(&|c| exceeds(c, metric, limit));
                    let limit = match limit {
                        Limit::Percent(p) => format!("{p}%"),
                        Limit::Absolute(a) => a.to_string(),
                    };
                    let name = format!("{metric:?}").to_lowercase();
                    (n > 0).then(|| format!("{name}:+{limit}: {n} call(s)"))
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_documented_rules() {
        let rules: Rules = "fee:+20%, new-failure,cpu:1000,unreliable:50%"
            .parse()
            .unwrap();
        assert_eq!(
            rules.0,
            vec![
                Rule::Increase(Metric::Fee, Limit::Percent(20.0)),
                Rule::NewFailure,
                Rule::Increase(Metric::Cpu, Limit::Absolute(1000)),
                Rule::Unreliable(50.0),
            ]
        );
    }

    #[test]
    fn rejects_unknown_or_malformed_rules() {
        for bad in ["fees:+1%", "fee", "fee:+x%", "fee:-5%", "unreliable:5"] {
            assert!(bad.parse::<Rules>().is_err(), "{bad}");
        }
    }
}
