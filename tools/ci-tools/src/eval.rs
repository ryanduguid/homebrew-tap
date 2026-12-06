//! Per-formula, per-OS results from job step conclusions or, for the legacy
//! combined job, its log, ported from `ci_log_eval`.

use crate::{formula::Formula, py};
use regex::Regex;
use std::{collections::HashMap, sync::LazyLock};

pub const STYLE_STEP: &str = "Check formula style";
pub const AGGREGATOR_STEP: &str = "Verify OS formula matrix";
const AUDIT_STEP: &str = "Audit formula";
const INSTALL_STEP: &str = "Install formula";
const RECEIPT_STEP: &str = "Record install receipt";
const POURED_STEP: &str = "Note poured from bottle";
const SOURCE_STEP: &str = "Note built from source";
const TEST_STEP: &str = "Test formula";
const COMBINED_STEP: &str = "Audit, install and test changed or all formulae";
const NO_CHANGE_LINE: &str = "No formula changed: nothing to audit, install or test.";

static ANSI_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\x1b\[[0-9;?]*[ -/]*[@-~]").expect("valid pattern"));
static TS_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\A\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d+)?Z ").expect("valid pattern")
});
static MARKER_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\A=== (Auditing|Installing|Testing) ([a-z0-9-]+)( \([^)]+\))? ===\z")
        .expect("valid pattern")
});

/// One job of the run: a per-formula split job, or a legacy combined job.
#[derive(Debug, Clone, Default)]
pub struct Job {
    pub id: u64,
    pub status: String,
    pub conclusion: Option<String>,
    pub formula: Option<String>,
    /// Step name to conclusion; a later step of the same name wins.
    pub steps: HashMap<String, Option<String>>,
}

impl Job {
    fn step(&self, name: &str) -> Option<Option<&str>> {
        self.steps.get(name).map(Option::as_deref)
    }

    fn style(&self) -> Option<&str> {
        self.step(STYLE_STEP).flatten()
    }

    /// A per-formula split job, by name or by its steps.
    pub fn is_split(&self) -> bool {
        self.formula.is_some()
            || [
                AUDIT_STEP,
                INSTALL_STEP,
                RECEIPT_STEP,
                POURED_STEP,
                SOURCE_STEP,
                TEST_STEP,
            ]
            .iter()
            .any(|name| self.steps.contains_key(*name))
    }
}

/// Markers seen for one formula in a legacy combined log.
#[derive(Debug, Default, Clone, Copy)]
struct Events {
    install: bool,
    test: bool,
}

/// What a legacy combined log says.
#[derive(Debug, Default)]
pub struct ParsedLog {
    saw_no_change: bool,
    order: Vec<String>,
    events: HashMap<String, Events>,
}

/// Audit, Test and Bottle for one formula on one OS.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    pub audit: String,
    pub test: String,
    pub bottle: &'static str,
}

fn outcome(audit: &str, test: &str, bottle: &'static str) -> Outcome {
    Outcome {
        audit: audit.to_owned(),
        test: test.to_owned(),
        bottle,
    }
}

/// `strip_log_line`: ANSI escapes and the leading Actions timestamp removed.
fn strip_log_line(raw: &str) -> String {
    let cleaned = ANSI_RE.replace_all(raw.trim_end_matches('\r'), "");
    TS_RE.replace(&cleaned, "").into_owned()
}

/// `parse_job_log`.
pub fn parse_log(text: &str) -> ParsedLog {
    let mut parsed = ParsedLog::default();
    for raw in py::splitlines(text) {
        let line = strip_log_line(raw);
        if line == NO_CHANGE_LINE {
            parsed.saw_no_change = true;
            continue;
        }
        let Some(found) = MARKER_RE.captures(&line) else {
            continue;
        };
        // The install marker alone carries the parenthesised tap name.
        if (&found[1] == "Installing") != found.get(3).is_some() {
            continue;
        }
        let name = found[2].to_owned();
        let events = parsed.events.entry(name.clone()).or_default();
        match &found[1] {
            "Auditing" => {
                if !parsed.order.contains(&name) {
                    parsed.order.push(name);
                }
            }
            "Installing" => events.install = true,
            _ => events.test = true,
        }
    }
    parsed
}

/// `_terminal_outcome`.
fn terminal(conclusion: Option<&str>) -> &'static str {
    match conclusion {
        Some("failure") => "Fail",
        Some("cancelled") => "Cancelled",
        Some("timed_out") => "Timed out",
        Some("skipped") => "Skipped",
        _ => "Unknown",
    }
}

/// `_step_label`.
fn step_label(step: Option<Option<&str>>, job_conclusion: Option<&str>) -> &'static str {
    match step.flatten() {
        Some("success") => "Pass",
        Some(conclusion) => terminal(Some(conclusion)),
        None if matches!(job_conclusion, Some("cancelled" | "timed_out" | "skipped")) => {
            terminal(job_conclusion)
        }
        None => "Unknown",
    }
}

/// `_split_bottle_mode`.
fn split_bottle(formula: &Formula, job: &Job) -> &'static str {
    if job.step(RECEIPT_STEP).is_none() {
        return "unknown";
    }
    let bottled = !formula.bottles.is_empty();
    match (job.step(POURED_STEP), job.step(SOURCE_STEP)) {
        (Some(Some("success")), Some(Some("skipped"))) if bottled => "poured",
        (Some(Some("skipped")), Some(Some("success"))) if bottled => "source fallback",
        (Some(Some("skipped")), Some(Some("success"))) => "source",
        _ => "unknown",
    }
}

/// The Test cell when an earlier step stopped the job.
fn blocked_test(label: &str, failed: &str) -> String {
    match label {
        "Fail" => failed.to_owned(),
        "Skipped" => "Skipped".to_owned(),
        other => format!("Not run ({})", other.to_lowercase()),
    }
}

/// `_evaluate_split_job`.
fn split_job(formula: &Formula, job: &Job) -> Outcome {
    let conclusion = job.conclusion.as_deref();
    match job.style() {
        Some("failure") => {
            return outcome(
                "Not run (style failed)",
                "Not run (style failed)",
                "not run",
            );
        }
        Some(style @ ("cancelled" | "timed_out")) => {
            let text = format!("Not run ({})", terminal(Some(style)).to_lowercase());
            return outcome(&text, &text, "not run");
        }
        _ => {}
    }
    let audit = step_label(job.step(AUDIT_STEP), conclusion);
    if audit != "Pass" {
        let test = match audit {
            "Fail" => "Not run",
            "Cancelled" => "Not run (cancelled)",
            "Timed out" => "Not run (timed out)",
            "Skipped" => "Skipped",
            _ => "Unknown",
        };
        return outcome(audit, test, "not run");
    }
    let install = job.step(INSTALL_STEP);
    if install != Some(Some("success")) {
        let test = blocked_test(step_label(install, conclusion), "Not run (install failed)");
        return outcome("Pass", &test, "not run");
    }
    let receipt = job.step(RECEIPT_STEP);
    if receipt.is_some_and(|step| step != Some("success")) {
        let test = blocked_test(step_label(receipt, conclusion), "Not run (receipt failed)");
        return outcome("Pass", &test, "unknown");
    }
    let test = step_label(job.step(TEST_STEP), conclusion);
    outcome("Pass", test, split_bottle(formula, job))
}

/// `_evaluate_missing_log`.
fn missing_log(conclusion: Option<&str>) -> Outcome {
    let label = match conclusion {
        Some("cancelled") => "Cancelled (no log)",
        Some("timed_out") => "Timed out (no log)",
        Some("skipped") => "Skipped (no log)",
        _ => return outcome("Unknown (log missing)", "Unknown (log missing)", "unknown"),
    };
    outcome(label, label, "not run")
}

/// `_evaluate_absent_formula`.
fn absent_formula(log: &ParsedLog, conclusion: Option<&str>) -> Outcome {
    let text = match conclusion {
        Some("success") if log.saw_no_change || !log.order.is_empty() => "Not run",
        Some("cancelled") => "Not run (cancelled)",
        Some("timed_out") => "Not run (timed out)",
        Some("skipped") => "Skipped",
        Some("failure") if !log.order.is_empty() => "Not run (prior failure)",
        _ => return outcome("Unknown (no markers)", "Unknown (no markers)", "unknown"),
    };
    outcome(text, text, "not run")
}

/// `_combined_step_state`: whether the combined step passed, and the
/// conclusion that stands for it.
fn combined_state(job: &Job) -> (bool, Option<&str>) {
    let job_conclusion = job.conclusion.as_deref();
    match job.step(COMBINED_STEP) {
        Some(step) => (
            step == Some("success") && job_conclusion == Some("success"),
            step,
        ),
        None if !job.steps.is_empty() => (false, job_conclusion),
        None => (job_conclusion == Some("success"), job_conclusion),
    }
}

/// `_evaluate_combined_job`.
fn combined_job(formula: &Formula, job: &Job, log: Option<&ParsedLog>) -> Outcome {
    let (passed, conclusion) = combined_state(job);
    if job.style() == Some("failure") {
        return outcome(
            "Not run (style failed)",
            "Not run (style failed)",
            "not run",
        );
    }
    let Some(log) = log else {
        return missing_log(conclusion);
    };
    let Some(events) = log.events.get(&formula.name) else {
        return absent_formula(log, conclusion);
    };
    if !passed {
        let label = terminal(conclusion);
        let test = match (events.install, events.test) {
            (true, true) => label.to_owned(),
            (false, _) if label == "Fail" => "Not run".to_owned(),
            (true, false) if label == "Fail" => "Not run (install failed)".to_owned(),
            _ => format!("Not run ({})", label.to_lowercase()),
        };
        return outcome(label, &test, "not run");
    }
    let (audit, test, bottle) = match (events.install, events.test) {
        (false, _) => ("Unknown", "Not run", "not run"),
        (true, false) => ("Pass", "Not run (unknown)", ""),
        (true, true) => ("Pass", "Pass", ""),
    };
    let bottle = match bottle {
        "" if formula.bottles.is_empty() => "source",
        "" => "unverified",
        other => other,
    };
    outcome(audit, test, bottle)
}

/// `evaluate_formula_os`.
pub fn evaluate(formula: &Formula, job: Option<&Job>, log: Option<&ParsedLog>) -> Outcome {
    match job {
        None => outcome("Missing", "Missing", "not run"),
        Some(job) if job.status != "completed" => outcome("Pending", "Pending", "pending"),
        Some(job) if job.is_split() => split_job(formula, job),
        Some(job) => combined_job(formula, job, log),
    }
}
