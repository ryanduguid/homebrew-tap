//! Per-formula outcomes, ported from `test_ci_log_eval.py` and
//! `test_ci_log_eval_split.py`.

use ci_tools::{
    eval::{Job, Outcome, evaluate, parse_log},
    formula::Formula,
};

fn formula(bottled: bool) -> Formula {
    Formula {
        name: "alpha".into(),
        version: "1.0".into(),
        bottles: if bottled {
            vec!["arm64_tahoe".into()]
        } else {
            vec![]
        },
    }
}

fn job(conclusion: Option<&str>, formula: Option<&str>, steps: &[(&str, Option<&str>)]) -> Job {
    Job {
        id: 1,
        status: "completed".into(),
        conclusion: conclusion.map(Into::into),
        formula: formula.map(Into::into),
        steps: steps
            .iter()
            .map(|(name, value)| ((*name).to_owned(), value.map(Into::into)))
            .collect(),
    }
}

fn out([audit, test, bottle]: [&'static str; 3]) -> Outcome {
    Outcome {
        audit: audit.into(),
        test: test.into(),
        bottle,
    }
}

const OK: Option<&str> = Some("success");
const SKIP: Option<&str> = Some("skipped");
const FAIL: Option<&str> = Some("failure");
/// Marks a step to remove.
const GONE: Option<&str> = Some("<gone>");
const POURED: &str = "Note poured from bottle";
const SOURCE: &str = "Note built from source";
const RECEIPT: &str = "Record install receipt";

/// Split-job steps with each named step's conclusion replaced.
fn split_steps<'a>(changes: &[(&'a str, Option<&'a str>)]) -> Vec<(&'a str, Option<&'a str>)> {
    let mut steps = vec![
        ("Check formula style", OK),
        ("Audit formula", OK),
        ("Install formula", OK),
        (RECEIPT, OK),
        (POURED, OK),
        (SOURCE, SKIP),
        ("Test formula", OK),
    ];
    for (name, value) in changes {
        let step = steps
            .iter_mut()
            .find(|(step, _)| step == name)
            .expect("known step");
        *step = if *value == GONE {
            ("removed", None)
        } else {
            (name, *value)
        };
    }
    steps
}

/// (bottled, job conclusion, step changes, expected outcome).
type SplitCase = (
    bool,
    Option<&'static str>,
    &'static [(&'static str, Option<&'static str>)],
    [&'static str; 3],
);

const SPLIT_CASES: [SplitCase; 28] = [
    (true, OK, &[], ["Pass", "Pass", "poured"]),
    (false, OK, &[], ["Pass", "Pass", "unknown"]),
    (
        true,
        OK,
        &[(POURED, SKIP), (SOURCE, OK)],
        ["Pass", "Pass", "source fallback"],
    ),
    (
        false,
        OK,
        &[(POURED, SKIP), (SOURCE, OK)],
        ["Pass", "Pass", "source"],
    ),
    (true, OK, &[(SOURCE, OK)], ["Pass", "Pass", "unknown"]),
    // Neither pour step ran, the poured note failed, or the source note was cancelled.
    (true, OK, &[(POURED, SKIP)], ["Pass", "Pass", "unknown"]),
    (true, OK, &[(POURED, FAIL)], ["Pass", "Pass", "unknown"]),
    (
        true,
        OK,
        &[(POURED, SKIP), (SOURCE, Some("cancelled"))],
        ["Pass", "Pass", "unknown"],
    ),
    (true, OK, &[(SOURCE, GONE)], ["Pass", "Pass", "unknown"]),
    (true, OK, &[(POURED, GONE)], ["Pass", "Pass", "unknown"]),
    (true, OK, &[(RECEIPT, GONE)], ["Pass", "Pass", "unknown"]),
    (
        true,
        OK,
        &[("Check formula style", FAIL)],
        [
            "Not run (style failed)",
            "Not run (style failed)",
            "not run",
        ],
    ),
    (
        true,
        OK,
        &[("Check formula style", Some("cancelled"))],
        ["Not run (cancelled)", "Not run (cancelled)", "not run"],
    ),
    (
        true,
        OK,
        &[("Check formula style", Some("timed_out"))],
        ["Not run (timed out)", "Not run (timed out)", "not run"],
    ),
    (
        true,
        OK,
        &[("Audit formula", FAIL)],
        ["Fail", "Not run", "not run"],
    ),
    (
        true,
        OK,
        &[("Audit formula", Some("cancelled"))],
        ["Cancelled", "Not run (cancelled)", "not run"],
    ),
    (
        true,
        OK,
        &[("Audit formula", Some("timed_out"))],
        ["Timed out", "Not run (timed out)", "not run"],
    ),
    (
        true,
        OK,
        &[("Audit formula", SKIP)],
        ["Skipped", "Skipped", "not run"],
    ),
    (
        true,
        OK,
        &[("Audit formula", None)],
        ["Unknown", "Unknown", "not run"],
    ),
    (
        true,
        Some("cancelled"),
        &[("Audit formula", None)],
        ["Cancelled", "Not run (cancelled)", "not run"],
    ),
    (
        true,
        OK,
        &[("Install formula", FAIL)],
        ["Pass", "Not run (install failed)", "not run"],
    ),
    (
        true,
        OK,
        &[("Install formula", SKIP)],
        ["Pass", "Skipped", "not run"],
    ),
    (
        true,
        Some("timed_out"),
        &[("Install formula", GONE)],
        ["Pass", "Not run (timed out)", "not run"],
    ),
    (
        true,
        OK,
        &[(RECEIPT, FAIL)],
        ["Pass", "Not run (receipt failed)", "unknown"],
    ),
    (true, OK, &[(RECEIPT, SKIP)], ["Pass", "Skipped", "unknown"]),
    (
        true,
        OK,
        &[(RECEIPT, Some("cancelled"))],
        ["Pass", "Not run (cancelled)", "unknown"],
    ),
    (
        true,
        OK,
        &[("Test formula", Some("neutral"))],
        ["Pass", "Unknown", "poured"],
    ),
    (
        true,
        OK,
        &[("Test formula", FAIL)],
        ["Pass", "Fail", "poured"],
    ),
];

#[test]
fn split_jobs_follow_their_steps() {
    for (bottled, conclusion, changes, expected) in SPLIT_CASES {
        let job = job(conclusion, None, &split_steps(changes));
        assert!(job.is_split());
        assert_eq!(
            evaluate(&formula(bottled), Some(&job), None),
            out(expected),
            "{changes:?}"
        );
    }
    let named = job(OK, Some("alpha"), &[]);
    assert!(named.is_split());
    assert_eq!(
        evaluate(&formula(true), Some(&named), None),
        out(["Unknown", "Unknown", "not run"])
    );
}

#[test]
fn missing_and_pending_jobs() {
    assert_eq!(
        evaluate(&formula(true), None, None),
        out(["Missing", "Missing", "not run"])
    );
    let mut pending = job(None, Some("alpha"), &[]);
    pending.status = "in_progress".into();
    assert_eq!(
        evaluate(&formula(true), Some(&pending), None),
        out(["Pending", "Pending", "pending"])
    );
}

const FULL_LOG: &str = "\x1b[36;1m2026-12-05T15:43:13.1234567Z \x1b[0m=== Auditing alpha ===\r\n\
    2026-12-05T15:43:13Z === Installing alpha (ryanduguid/tap/alpha) ===\n\
    === Testing alpha ===\nplain text\n=== Auditing alpha ===\n=== Installing beta ===\n=== Auditing beta (x) ===\n";
const INSTALLED_LOG: &str = "=== Auditing alpha ===\n=== Installing alpha (t) ===\n";
const AUDITED_LOG: &str = "=== Auditing alpha ===\n";
const COMBINED: &str = "Audit, install and test changed or all formulae";

/// (bottled, job conclusion, combined step: `None` for no step, log, expected).
type CombinedCase = (
    bool,
    Option<&'static str>,
    Option<Option<&'static str>>,
    &'static str,
    [&'static str; 3],
);

const COMBINED_CASES: [CombinedCase; 12] = [
    (true, OK, Some(OK), FULL_LOG, ["Pass", "Pass", "unverified"]),
    (false, OK, Some(OK), FULL_LOG, ["Pass", "Pass", "source"]),
    (
        false,
        OK,
        Some(OK),
        INSTALLED_LOG,
        ["Pass", "Not run (unknown)", "source"],
    ),
    (
        true,
        OK,
        Some(OK),
        AUDITED_LOG,
        ["Unknown", "Not run", "not run"],
    ),
    (
        true,
        FAIL,
        Some(FAIL),
        FULL_LOG,
        ["Fail", "Fail", "not run"],
    ),
    (
        true,
        FAIL,
        Some(FAIL),
        INSTALLED_LOG,
        ["Fail", "Not run (install failed)", "not run"],
    ),
    (
        true,
        FAIL,
        Some(FAIL),
        AUDITED_LOG,
        ["Fail", "Not run", "not run"],
    ),
    (
        true,
        Some("cancelled"),
        Some(Some("cancelled")),
        AUDITED_LOG,
        ["Cancelled", "Not run (cancelled)", "not run"],
    ),
    (
        true,
        Some("cancelled"),
        Some(Some("cancelled")),
        INSTALLED_LOG,
        ["Cancelled", "Not run (cancelled)", "not run"],
    ),
    (
        true,
        FAIL,
        Some(OK),
        FULL_LOG,
        ["Unknown", "Unknown", "not run"],
    ),
    (true, FAIL, None, FULL_LOG, ["Fail", "Fail", "not run"]),
    // A successful job with other steps but no combined step earns nothing from its log.
    (true, OK, None, FULL_LOG, ["Unknown", "Unknown", "not run"]),
];

fn combined(conclusion: Option<&str>, step: Option<Option<&str>>) -> Job {
    let mut steps = vec![("Check formula style", OK)];
    if let Some(step) = step {
        steps.push((COMBINED, step));
    }
    job(conclusion, None, &steps)
}

#[test]
fn combined_jobs_read_their_logs() {
    for (bottled, conclusion, step, log, expected) in COMBINED_CASES {
        let job = combined(conclusion, step);
        assert!(!job.is_split());
        let log = parse_log(log);
        assert_eq!(
            evaluate(&formula(bottled), Some(&job), Some(&log)),
            out(expected),
            "{job:?}"
        );
    }
    let full = parse_log(FULL_LOG);
    for (conclusion, expected) in [
        (OK, ["Pass", "Pass", "unverified"]),
        (FAIL, ["Fail", "Fail", "not run"]),
    ] {
        let job = job(conclusion, None, &[]);
        assert_eq!(
            evaluate(&formula(true), Some(&job), Some(&full)),
            out(expected)
        );
    }
    let style_failed = job(OK, None, &[("Check formula style", FAIL)]);
    assert_eq!(
        evaluate(&formula(true), Some(&style_failed), Some(&full)),
        out([
            "Not run (style failed)",
            "Not run (style failed)",
            "not run"
        ])
    );
}

#[test]
fn combined_jobs_without_a_log_or_markers() {
    for (conclusion, label, bottle) in [
        ("cancelled", "Cancelled (no log)", "not run"),
        ("timed_out", "Timed out (no log)", "not run"),
        ("skipped", "Skipped (no log)", "not run"),
        ("failure", "Unknown (log missing)", "unknown"),
    ] {
        let job = combined(Some(conclusion), Some(Some(conclusion)));
        assert_eq!(
            evaluate(&formula(true), Some(&job), None),
            out([label, label, bottle])
        );
    }
    let other = "=== Auditing beta ===\n";
    let no_change = "No formula changed: nothing to audit, install or test.\n";
    for (conclusion, log, label, bottle) in [
        ("success", no_change, "Not run", "not run"),
        ("success", other, "Not run", "not run"),
        ("success", "", "Unknown (no markers)", "unknown"),
        ("cancelled", "", "Not run (cancelled)", "not run"),
        ("timed_out", "", "Not run (timed out)", "not run"),
        ("skipped", "", "Skipped", "not run"),
        ("failure", other, "Not run (prior failure)", "not run"),
        ("failure", no_change, "Unknown (no markers)", "unknown"),
    ] {
        let job = combined(Some(conclusion), Some(Some(conclusion)));
        let log = parse_log(log);
        assert_eq!(
            evaluate(&formula(true), Some(&job), Some(&log)),
            out([label, label, bottle]),
            "{conclusion}"
        );
    }
}
