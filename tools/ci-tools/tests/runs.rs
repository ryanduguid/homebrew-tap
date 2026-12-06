//! Run and job metadata, ported from `test_github_runs.py` (offline cases).

mod common;

use ci_tools::runs::{check_provenance, load_offline, parse_jobs, parse_run, utc_timestamp};
use common::*;
use serde_json::{Value, json};
use std::fs;

pub const SHA: &str = "0123456789abcdef0123456789abcdef01234567";

fn run_value() -> Value {
    json!({
        "id": 7, "run_attempt": 2, "run_number": 3, "name": "Test Homebrew formulae",
        "path": ".github/workflows/ci.yml", "head_branch": "main", "head_sha": SHA,
        "head_repository": {"full_name": "ryanduguid/homebrew-tap"}, "event": "push",
        "status": "completed", "conclusion": "success", "created_at": "2026-12-05T15:43:13Z",
        "html_url": "https://github.com/ryanduguid/homebrew-tap/actions/runs/7"
    })
}

/// `run_value` with the fields in `changes` (JSON text) replaced; `"<drop>"` removes one.
fn with(changes: &str) -> Value {
    let changes: Value = serde_json::from_str(changes).expect("JSON");
    let mut run = run_value();
    for (key, value) in changes.as_object().expect("object") {
        if value == "<drop>" {
            run.as_object_mut().expect("object").remove(key);
        } else {
            run[key] = value.clone();
        }
    }
    run
}

const GOOD_TIMESTAMPS: [(&str, &str); 11] = [
    ("2026-11-30T23:00:00-02:00", "2026-12-01T01:00:00Z"),
    ("2026-12-05T15:43:13Z", "2026-12-05T15:43:13Z"),
    ("2026-12-05T15:43:13+10:00", "2026-12-05T05:43:13Z"),
    ("2026-12-31T23:30:00-01:00", "2027-01-01T00:30:00Z"),
    ("2024-02-29T23:00:00-02:00", "2024-03-01T01:00:00Z"),
    ("2000-02-29T00:00:00+01:00", "2000-02-28T23:00:00Z"),
    ("2026-12-05 15:43:13.123456789Z", "2026-12-05T15:43:13Z"),
    ("2026-12-05T15:43:00,5+1000", "2026-12-05T05:43:00Z"),
    ("2026-12-05T15+10", "2026-12-05T05:00:00Z"),
    ("2026-12-05T15:43:13+05:30:30", "2026-12-05T10:12:43Z"),
    ("1000-01-01T01:00:00+01:00", "1000-01-01T00:00:00Z"),
];

const BAD_TIMESTAMPS: [&str; 18] = [
    "2026-04-31T00:00:00Z",
    "2026-12-05",
    "2026-12-05T15:43:13",
    "2026-12-05T15:43:13z",
    "2026-02-29T00:00:00Z",
    "1900-02-29T00:00:00Z",
    "2026-13-01T00:00:00Z",
    "2026-00-01T00:00:00Z",
    "2026-12-00T00:00:00Z",
    "2026-12-05T24:00:00Z",
    "2026-12-05T23:60:00Z",
    "2026-12-05T23:59:60Z",
    "2026-12-05T15:43:13+24:00",
    "2026-12-05T15:43:13+10:60",
    "2026-12-05T15:43:13+10:00:60",
    "1000-01-01T00:30:00+01:00",
    "9999-12-31T23:30:00-01:00",
    "20261205T154313Z",
];

#[test]
fn timestamps_become_utc() {
    for (raw, expected) in GOOD_TIMESTAMPS {
        assert_eq!(utc_timestamp(raw), Ok(expected.to_owned()), "{raw}");
    }
    assert_eq!(
        failure(utc_timestamp("")),
        "Missing run created_at timestamp"
    );
    for raw in BAD_TIMESTAMPS {
        assert_eq!(
            failure(utc_timestamp(raw)),
            format!("Invalid isoformat string: {raw:?}")
        );
    }
}

#[test]
fn run_fields_are_read_as_python_read_them() {
    let run = parse_run(&run_value()).expect("parses");
    assert_eq!((run.id, run.attempt, run.number), (7, 2, 3));
    check_provenance(&run, "ryanduguid/homebrew-tap", "main").expect("provenance");

    let run = parse_run(&with(
        r#"{"run_attempt": "<drop>", "run_number": "<drop>", "created_at": "",
            "run_started_at": "2026-12-05T01:02:03+02:00", "conclusion": false, "status": 0,
            "name": 5, "head_repository": {"full_name": true}, "event": false, "path": [],
            "head_sha": 1.5, "html_url": {"a": 1}}"#,
    ))
    .expect("parses");
    assert_eq!((run.attempt, run.number), (1, 0));
    assert_eq!(run.created_at, "2026-12-04T23:02:03Z");
    assert_eq!(run.conclusion.as_deref(), Some("False"));
    assert_eq!((run.status.as_str(), run.name.as_str()), ("unknown", "5"));
    assert_eq!(run.head_repository.as_deref(), Some("True"));
    assert_eq!((run.event.as_str(), run.path.as_str()), ("", ""));
    assert_eq!((run.head_sha.as_str(), run.html_url.as_str()), ("\0", "\0"));
}

#[test]
fn conclusion_and_repository_forms() {
    for (changes, conclusion, repo) in [
        (
            r#"{"conclusion": null}"#,
            None,
            Some("ryanduguid/homebrew-tap"),
        ),
        (
            r#"{"conclusion": {"a": 1}, "head_repository": "x"}"#,
            Some("\0"),
            None,
        ),
        (
            r#"{"conclusion": 5, "head_repository": {"full_name": null}}"#,
            Some("5"),
            None,
        ),
        (
            r#"{"conclusion": "<drop>", "head_repository": "<drop>"}"#,
            None,
            None,
        ),
    ] {
        let run = parse_run(&with(changes)).expect("parses");
        assert_eq!(run.conclusion.as_deref(), conclusion);
        assert_eq!(run.head_repository.as_deref(), repo);
    }
}

const BAD_RUNS: [(&str, &str); 9] = [
    (r#"{"id": 0}"#, "Invalid integer for id: 0"),
    (r#"{"id": true}"#, "Invalid integer for id: true"),
    (r#"{"id": "<drop>"}"#, "Invalid integer for id: None"),
    (r#"{"id": 7.0}"#, "Invalid integer for id: 7.0"),
    (
        r#"{"run_attempt": 0}"#,
        "Invalid integer for run_attempt: 0",
    ),
    (
        r#"{"run_attempt": null}"#,
        "Invalid integer for run_attempt: null",
    ),
    (
        r#"{"run_number": -1}"#,
        "Invalid integer for run_number: -1",
    ),
    (
        r#"{"created_at": null}"#,
        "Missing run created_at timestamp",
    ),
    (r#"{"created_at": 5}"#, "Invalid isoformat string: \"5\""),
];

const BAD_PROVENANCE: [(&str, &str); 7] = [
    (
        r#"{"name": "x"}"#,
        r#"Unexpected workflow "x" (".github/workflows/ci.yml")"#,
    ),
    (
        r#"{"path": "x"}"#,
        r#"Unexpected workflow "Test Homebrew formulae" ("x")"#,
    ),
    (
        r#"{"event": "pull_request"}"#,
        r#"Disallowed workflow run event: "pull_request""#,
    ),
    (r#"{"head_branch": "dev"}"#, r#"Run branch "dev" != "main""#),
    (
        r#"{"head_repository": "<drop>"}"#,
        r#"Run head_repository None != "ryanduguid/homebrew-tap""#,
    ),
    (
        r#"{"html_url": "x"}"#,
        r#"Run html_url "x" != "https://github.com/ryanduguid/homebrew-tap/actions/runs/7""#,
    ),
    (r#"{"head_sha": "abc"}"#, r#"Invalid run head_sha: "abc""#),
];

#[test]
fn bad_runs_are_refused() {
    assert_eq!(
        failure(parse_run(&json!([1]))),
        "run payload must be a JSON object"
    );
    for (changes, message) in BAD_RUNS {
        assert_eq!(failure(parse_run(&with(changes))), message, "{changes}");
    }
    for (changes, message) in BAD_PROVENANCE {
        let run = parse_run(&with(changes)).expect("parses");
        assert_eq!(
            failure(check_provenance(&run, "ryanduguid/homebrew-tap", "main")),
            message
        );
    }
}

fn split_job(os: &str, formula: &str, id: u64) -> Value {
    json!({
        "id": id, "run_id": 7, "run_attempt": 2, "status": "completed", "conclusion": "success",
        "name": format!("test-formulae ({os}, {formula})"), "labels": [os],
        "steps": [{"name": "Audit formula", "conclusion": "success"}]
    })
}

#[test]
fn jobs_are_bound_to_the_run() {
    let run = parse_run(&run_value()).expect("parses");
    let odd = json!({
        "id": 3, "run_id": 7, "run_attempt": null, "status": null, "conclusion": null,
        "name": "test-formulae (macos-latest, beta)\n", "labels": [],
        "steps": [5, {"name": 3}, {"name": ""}, {"name": "Test formula"},
                  {"name": "Test formula", "conclusion": "failure"}]
    });
    let no_steps = json!({"id": 4, "run_id": 7, "name": "test-formulae (ubuntu-latest, alpha)",
                          "labels": "macos-latest", "steps": {"a": 1}});
    let ignored: Value = serde_json::from_str(
        r#"[{"id": 9, "run_id": 7, "name": "prepare"},
            {"id": 9, "run_id": 7, "name": "test-formulae (ubuntu-latest)", "labels": [1, "macos-latest"]},
            {"id": 9, "run_id": 7, "name": "test-formulae (ubuntu-latest)", "steps": [{"name": "Verify OS formula matrix"}]},
            {"id": 9, "run_id": 7, "name": 5}]"#,
    )
    .expect("JSON");
    let mut list = vec![split_job("ubuntu-latest", "beta", 2), odd, no_steps];
    list.extend(ignored.as_array().expect("array").iter().cloned());
    let jobs = parse_jobs(&json!({ "jobs": list }), &run).expect("parses");
    assert_eq!(jobs.len(), 3);
    let odd = &jobs[&("macos-latest".to_owned(), Some("beta".to_owned()))];
    assert_eq!(
        (odd.id, odd.status.as_str(), odd.conclusion.as_deref()),
        (3, "unknown", None)
    );
    assert_eq!(odd.steps.len(), 1);
    assert_eq!(odd.steps["Test formula"].as_deref(), Some("failure"));
    assert!(
        jobs[&("ubuntu-latest".to_owned(), Some("alpha".to_owned()))]
            .steps
            .is_empty()
    );
}

const BAD_JOBS: [(&str, &str); 7] = [
    ("{}", "Jobs payload missing jobs list"),
    (r#"{"jobs": {}}"#, "Jobs payload missing jobs list"),
    (r#"{"jobs": [5]}"#, "Job entry must be an object"),
    (r#"{"jobs": [{"run_id": 8}]}"#, "Job run_id != run 7"),
    (
        r#"{"jobs": [{"run_id": true}]}"#,
        "Invalid integer for job run_id: true",
    ),
    (
        r#"{"jobs": [{"run_id": 7, "run_attempt": 1}]}"#,
        "Job run_attempt 1 != attempt 2",
    ),
    (
        r#"{"jobs": [{"run_id": 7, "id": "2", "name": "test-formulae (ubuntu-latest)"}]}"#,
        "Invalid integer for job id: \"2\"",
    ),
];

#[test]
fn bad_jobs_are_refused() {
    let run = parse_run(&run_value()).expect("parses");
    for (payload, message) in BAD_JOBS {
        let payload: Value = serde_json::from_str(payload).expect("JSON");
        assert_eq!(failure(parse_jobs(&payload, &run)), message, "{payload}");
    }
    let twice = json!({"jobs": [split_job("ubuntu-latest", "beta", 2), split_job("ubuntu-latest", "beta", 5)]});
    assert_eq!(
        failure(parse_jobs(&twice, &run)),
        "Duplicate job entry for (\"ubuntu-latest\", Some(\"beta\"))"
    );
}

#[test]
fn offline_bundles_read_logs_when_present() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path();
    let write =
        |name: &str, value: &Value| fs::write(root.join(name), value.to_string()).expect("write");
    write("run.json", &run_value());
    write(
        "jobs.json",
        &json!({"jobs": [split_job("ubuntu-latest", "beta", 2), split_job("macos-latest", "beta", 3)]}),
    );
    fs::create_dir(root.join("logs")).expect("mkdir");
    fs::write(root.join("logs/2.log"), b"a\r\nb\xff\rc").expect("write");
    fs::create_dir(root.join("logs/3.log")).expect("mkdir");
    let path = |name: &str| s(&root.join(name)).to_owned();
    let (run, jobs, logs) =
        load_offline(&path("run.json"), &path("jobs.json"), Some(&path("logs"))).expect("loads");
    assert_eq!((run.id, jobs.len()), (7, 2));
    let key = |os: &str| (os.to_owned(), Some("beta".to_owned()));
    assert_eq!(
        logs[&key("ubuntu-latest")].as_deref(),
        Some("a\nb\u{fffd}\nc")
    );
    assert_eq!(logs[&key("macos-latest")], None);
    let (_, _, logs) = load_offline(&path("run.json"), &path("jobs.json"), None).expect("loads");
    assert!(logs.values().all(Option::is_none));

    fs::write(root.join("bad.json"), "{").expect("write");
    assert_eq!(
        failure(load_offline(&path("bad.json"), &path("jobs.json"), None)),
        format!(
            "{}: EOF while parsing an object at line 1 column 1",
            path("bad.json")
        )
    );
    assert!(
        failure(load_offline(&path("absent.json"), &path("jobs.json"), None))
            .ends_with("(os error 2)")
    );
    assert!(
        failure(ci_tools::py::read_text_lossy(&root.join("absent.log"))).ends_with("(os error 2)")
    );
}
