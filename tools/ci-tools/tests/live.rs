//! Live mode, ported from `test_github_runs_http.py`.

mod common;

use ci_tools::Error;
use ci_tools::live::{check_names, fetch, headers, latest_run_id, token};
use ci_tools::print_latest_run_id;
use common::live::*;
use common::*;
use serde_json::{Value, json};

#[test]
fn latest_run_skips_forks_and_follows_log_redirects() {
    let runs_url = runs_url();
    let fork = run_payload(
        &json!({"id": 99, "event": "pull_request", "head_repository": {"full_name": "other/tap"}}),
    );
    let wrong_repo = run_payload(&json!({"id": 98, "head_repository": {"full_name": "other/tap"}}));
    let runs = json!({"workflow_runs": ["bad", fork, wrong_repo, run_payload(&json!({}))]});
    let jobs =
        json!({"total_count": 2, "jobs": [job(10, "ubuntu-latest"), job(11, "macos-latest")]});
    let routes = with_formulae(Routes::default())
        .add(&runs_url, ok(&runs))
        .repo(&jobs_path(), ok(&jobs))
        .repo("actions/jobs/10/logs", redirect("/v2/job10?sig=1"))
        .add(
            &format!("{API}/v2/job10?sig=1"),
            redirect("https://logs.example.invalid/job10?sig=1"),
        )
        .add(
            "https://logs.example.invalid/job10?sig=1",
            reply(
                200,
                b"=== Auditing alpha-cli ===\n=== Testing alpha-cli \xff===\n",
                &[],
            ),
        )
        .repo("actions/jobs/11/logs", reply(410, b"expired", &[]));
    let ((run, jobs, logs), formulas) =
        fetch(&routes, REPO, None, "main", Some("secret-token")).expect("bundle");
    assert_eq!(run.id, RUN_ID);
    let names: Vec<_> = formulas.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["alpha-cli", "ozzit"]);
    assert_eq!(formulas[1].bottles, ["arm64_tahoe", "x86_64_linux"]);
    assert_eq!(jobs.len(), 2);
    assert_eq!(logs[&key("macos-latest")], None);
    assert_eq!(
        logs[&key("ubuntu-latest")].as_deref(),
        Some("=== Auditing alpha-cli ===\n=== Testing alpha-cli \u{fffd}===\n")
    );
    assert_eq!(routes.token_sent_to(&runs_url), Some(true));
    assert_eq!(
        routes.token_sent_to(&format!("{API}/v2/job10?sig=1")),
        Some(true)
    );
    assert_eq!(
        routes.token_sent_to("https://logs.example.invalid/job10?sig=1"),
        Some(false)
    );
}

#[test]
fn a_named_run_without_a_token() {
    let routes = routes_by_id(
        &run_payload(&json!({})),
        reply(404, b"", &[]),
        reply(410, b"", &[]),
    );
    let ((run, _, logs), _) = fetch_id(&routes).expect("bundle");
    assert_eq!(run.id, RUN_ID);
    assert_eq!(logs[&key("ubuntu-latest")], None);
    assert_eq!(
        routes.token_sent_to(&format!("{API}/repos/{REPO}/actions/runs/{RUN_ID}")),
        Some(false)
    );

    assert_eq!(check_names("ryanduguid/.github", "release/v1.2"), Ok(()));
}

#[test]
fn split_jobs_logs_are_not_fetched() {
    let split = json!({
        "id": 12, "run_id": RUN_ID, "run_attempt": 1, "name": "test-formulae (macos-latest, ozzit)",
        "status": "completed", "conclusion": "success", "labels": ["macos-latest"], "steps": []
    });
    let jobs = json!({"total_count": 2, "jobs": [job(10, "ubuntu-latest"), split]});
    let routes = with_formulae(Routes::default())
        .repo(
            &format!("actions/runs/{RUN_ID}"),
            ok(&run_payload(&json!({}))),
        )
        .repo(&jobs_path(), ok(&jobs))
        .repo("actions/jobs/10/logs", reply(200, b"log", &[]));
    let ((_, jobs, logs), _) = fetch_id(&routes).expect("bundle");
    assert_eq!(jobs.len(), 2);
    assert_eq!(logs.len(), 1);
    assert_eq!(logs[&key("ubuntu-latest")].as_deref(), Some("log"));
    let seen = routes.seen.borrow();
    assert!(!seen.iter().any(|(url, _)| url.contains("/jobs/12/")));
}

#[test]
fn token_choice() {
    let some = |text: &str| Some(text.to_owned());
    assert_eq!(token(some("a"), some("b")), some("a"));
    assert_eq!(token(some(""), some("b")), some("b"));
    assert_eq!(token(None, some("b")), some("b"));
    assert_eq!(token(some(""), some("")), None);
    assert_eq!(token(None, None), None);
}

#[test]
fn request_headers() {
    let names = |token| {
        headers(token)
            .into_iter()
            .map(|(name, _)| name)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        names(None),
        ["Accept", "User-Agent", "X-GitHub-Api-Version"]
    );
    assert_eq!(names(Some("")), names(None));
    assert_eq!(
        headers(Some("t"))[3],
        ("Authorization", "Bearer t".to_owned())
    );
}

#[test]
fn bad_repositories_branches_and_run_ids_are_refused_before_any_request() {
    let routes = Routes::default();
    for repo in [
        "bad repo!",
        "./tap",
        "../orgs",
        "owner/.",
        "owner/..",
        "owner",
        "a/b/c",
        "a/b\n",
    ] {
        assert_eq!(
            failure(fetch(&routes, repo, None, "main", None)),
            format!("Invalid repository name: {repo}")
        );
    }
    for branch in [
        "bad!", "/main", "main/", "a//b", "./main", "a/../b", "a/./b", "",
    ] {
        assert_eq!(
            failure(check_names(REPO, branch)),
            format!("Invalid branch name: {branch}")
        );
    }
    for id in [0, -1] {
        assert_eq!(
            failure(fetch(&routes, REPO, Some(id), "main", None)),
            format!("Invalid integer for run_id: {id}")
        );
    }
    assert!(routes.seen.borrow().is_empty());
}

/// The runs URL the latest-run lookups request first (successful runs).
fn runs_url() -> String {
    format!(
        "{API}/repos/{REPO}/actions/workflows/ci.yml/runs?branch=main&status=success&per_page=10"
    )
}

/// The fallback runs URL queried when no successful run exists yet.
fn completed_runs_url() -> String {
    format!(
        "{API}/repos/{REPO}/actions/workflows/ci.yml/runs?branch=main&status=completed&per_page=10"
    )
}

/// The failure of the next latest-run lookup.
fn next_failure(routes: &Routes) -> String {
    failure(fetch(routes, REPO, None, "main", Some("secret-token")))
}

#[test]
fn rate_limits_and_failed_statuses() {
    let runs_url = runs_url();
    let routes = Routes::default()
        .add(&runs_url, reply(429, b"slow down", &[]))
        .add(
            &runs_url,
            reply(403, b"limit", &[("x-ratelimit-remaining", "0")]),
        )
        .add(
            &runs_url,
            reply(403, b"forbidden", &[("x-ratelimit-remaining", "5")]),
        )
        .add(&runs_url, reply(401, b"", &[]))
        .add(&runs_url, reply(500, b"", &[]));
    let action = format!("for {runs_url}");
    assert_eq!(
        next_failure(&routes),
        format!("GitHub API rate limit exceeded (HTTP 429) {action}")
    );
    assert_eq!(
        next_failure(&routes),
        format!("GitHub API rate limit exceeded (HTTP 403) {action}")
    );
    assert_eq!(
        next_failure(&routes),
        format!("Authentication required (HTTP 403) {action}")
    );
    assert_eq!(
        next_failure(&routes),
        format!("Authentication required (HTTP 401) {action}")
    );
    assert_eq!(
        next_failure(&routes),
        format!("GitHub API request failed (HTTP 500) {action}")
    );
}

#[test]
fn malformed_and_empty_run_lists() {
    let runs_url = runs_url();
    let fork_only =
        json!({"workflow_runs": [run_payload(&json!({"id": 5, "event": "pull_request"}))]});
    let routes = Routes::default()
        .add(&runs_url, reply(200, b"[]", &[]))
        .add(&runs_url, reply(200, b"{", &[]))
        .add(&runs_url, reply(200, b"\xff", &[]))
        .add(
            &runs_url,
            ok(&json!({"total_count": 0, "workflow_runs": []})),
        )
        .add(
            &completed_runs_url(),
            ok(&json!({"total_count": 0, "workflow_runs": []})),
        )
        .add(&runs_url, reply(200, b"{\"workflow_runs\": {}}", &[]))
        .add(&runs_url, ok(&fork_only));
    assert_eq!(
        next_failure(&routes),
        format!("Expected JSON object from {runs_url}")
    );
    assert!(next_failure(&routes).starts_with(&format!("{runs_url}: EOF")));
    assert!(next_failure(&routes).starts_with(&format!("{runs_url}: invalid utf-8")));
    assert_eq!(
        next_failure(&routes),
        "No completed ci.yml runs found on branch main"
    );
    assert_eq!(next_failure(&routes), "workflow_runs is not a list");
    assert_eq!(
        next_failure(&routes),
        "None of the 1 completed ci.yml runs listed on branch main qualifies"
    );
}

/// The latest-run lookup's result for one reply to the runs request.
fn latest_for(reply: &Value) -> Result<String, Error> {
    let routes = Routes::default().add(&runs_url(), ok(reply));
    latest_run_id(&routes, REPO, "main", None)
}

/// A qualifying run of this repository's `main` with the given ID.
fn main_run(id: u64) -> Value {
    run_payload(
        &json!({"id": id, "html_url": format!("https://github.com/{REPO}/actions/runs/{id}")}),
    )
}

#[test]
fn the_latest_run_id_is_empty_only_when_the_api_reports_no_run() {
    // A new repository: both success and completed lists are empty, so the
    // caller falls back to a structure check.
    let none = json!({"total_count": 0, "workflow_runs": []});
    let routes = Routes::default()
        .add(&runs_url(), ok(&none))
        .add(&completed_runs_url(), ok(&none));
    assert_eq!(
        latest_run_id(&routes, REPO, "main", None),
        Ok(String::new())
    );
}

#[test]
fn a_reply_without_a_run_list_fails() {
    let missing = "The runs reply has no workflow_runs list";
    assert_eq!(failure(latest_for(&json!({}))), missing);
    assert_eq!(
        failure(latest_for(&json!({"message": "Server Error"}))),
        missing
    );
    assert_eq!(failure(latest_for(&json!({"total_count": 0}))), missing);
    let not_list = "workflow_runs is not a list";
    assert_eq!(
        failure(latest_for(&json!({"workflow_runs": null}))),
        not_list
    );
    assert_eq!(
        failure(latest_for(&json!({"workflow_runs": "[]"}))),
        not_list
    );
}

#[test]
fn an_empty_run_list_with_runs_counted_fails() {
    let empty = |total: Value| {
        failure(latest_for(
            &json!({"total_count": total, "workflow_runs": []}),
        ))
    };
    let message = "The runs reply lists no run but gives total_count";
    assert_eq!(empty(json!(12)), format!("{message} 12"));
    assert_eq!(empty(json!("0")), format!("{message} \"0\""));
    assert_eq!(empty(json!(-1)), format!("{message} -1"));
    assert_eq!(
        failure(latest_for(&json!({"workflow_runs": []}))),
        format!("{message} null")
    );
}

#[test]
fn the_newest_qualifying_run_wins() {
    // The API lists newest first: a newer pull request run is passed over, and
    // of the 2 qualifying runs the newer is chosen.
    let newer_pull_request = run_payload(&json!({"id": 9, "event": "pull_request"}));
    let runs =
        json!({"total_count": 3, "workflow_runs": [newer_pull_request, main_run(8), main_run(7)]});
    assert_eq!(latest_for(&runs), Ok("8".to_owned()));
}

#[test]
fn a_qualifying_success_run_wins_over_a_newer_failed_run() {
    let failed_newest = run_payload(&json!({
        "id": 11,
        "conclusion": "failure",
        "html_url": format!("https://github.com/{REPO}/actions/runs/11"),
    }));
    let failed_older = run_payload(&json!({
        "id": 10,
        "conclusion": "failure",
        "html_url": format!("https://github.com/{REPO}/actions/runs/10"),
    }));
    let with_success = json!({
        "total_count": 3,
        "workflow_runs": [failed_newest, failed_older, main_run(9)],
    });
    assert_eq!(latest_for(&with_success), Ok("9".to_owned()));

    // Even after more than 10 consecutive failed runs, querying status=success
    // first finds the latest qualifying success run without touching completed.
    let success_only = json!({
        "total_count": 1,
        "workflow_runs": [main_run(9)],
    });
    let routes = Routes::default().add(&runs_url(), ok(&success_only));
    assert_eq!(
        latest_run_id(&routes, REPO, "main", None),
        Ok("9".to_owned())
    );
    assert_eq!(routes.seen.borrow().len(), 1);

    // When no successful run exists yet, fall back to status=completed.
    let none = json!({"total_count": 0, "workflow_runs": []});
    let only_failed = json!({
        "total_count": 2,
        "workflow_runs": [failed_newest, failed_older],
    });
    let fallback_routes = Routes::default()
        .add(&runs_url(), ok(&none))
        .add(&completed_runs_url(), ok(&only_failed));
    assert_eq!(
        latest_run_id(&fallback_routes, REPO, "main", None),
        Ok("11".to_owned())
    );
    assert_eq!(fallback_routes.seen.borrow().len(), 2);

    // An error on the status=completed fallback propagates and fails closed.
    let fallback_error = Routes::default()
        .add(&runs_url(), ok(&none))
        .add(&completed_runs_url(), reply(500, b"", &[]));
    assert_eq!(
        failure(latest_run_id(&fallback_error, REPO, "main", None)),
        format!(
            "GitHub API request failed (HTTP 500) for {}",
            completed_runs_url()
        )
    );
}

#[test]
fn the_command_prints_the_id_and_a_newline() {
    let print = |reply: &Value, completed: Option<&Value>| {
        let mut routes = Routes::default().add(&runs_url(), ok(reply));
        if let Some(fallback) = completed {
            routes = routes.add(&completed_runs_url(), ok(fallback));
        }
        let mut out = Vec::new();
        let result = print_latest_run_id(&routes, REPO, "main", None, &mut out);
        (result, String::from_utf8(out).expect("utf-8"))
    };
    let runs = json!({"total_count": 2, "workflow_runs": [main_run(8), main_run(7)]});
    assert_eq!(print(&runs, None), (Ok(()), "8\n".to_owned()));
    let none = json!({"total_count": 0, "workflow_runs": []});
    assert_eq!(print(&none, Some(&none)), (Ok(()), "\n".to_owned()));
    let (result, out) = print(&json!({}), None);
    assert_eq!(failure(result), "The runs reply has no workflow_runs list");
    assert_eq!(out, "");
}

#[test]
fn the_latest_run_id_fails_closed_when_no_listed_run_qualifies() {
    let runs_url = runs_url();
    let fork = run_payload(&json!({"id": 5, "head_repository": {"full_name": "other/tap"}}));
    let pull_request = run_payload(&json!({"id": 6, "event": "pull_request"}));
    let routes = Routes::default()
        .add(
            &runs_url,
            ok(&json!({"workflow_runs": [fork, pull_request]})),
        )
        .add(
            &runs_url,
            ok(&json!({"workflow_runs": [fork, run_payload(&json!({}))]})),
        )
        .add(&runs_url, ok(&json!({"workflow_runs": null})));
    let latest = || latest_run_id(&routes, REPO, "main", Some("secret-token"));
    // Runs listed, none from this repository's main: fail closed.
    assert_eq!(
        failure(latest()),
        "None of the 2 completed ci.yml runs listed on branch main qualifies"
    );
    assert_eq!(latest(), Ok(RUN_ID.to_string()));
    assert_eq!(failure(latest()), "workflow_runs is not a list");
    assert_eq!(routes.token_sent_to(&runs_url), Some(true));
    let unused = Routes::default();
    assert_eq!(
        failure(latest_run_id(&unused, "bad repo!", "main", None)),
        "Invalid repository name: bad repo!"
    );
    assert!(unused.seen.borrow().is_empty());
}

#[test]
fn log_errors_and_unsafe_log_redirects_fail_closed() {
    let run = run_payload(&json!({}));
    let ok_log = || reply(200, b"", &[]);
    for (log, start) in [
        (
            reply(403, b"forbidden", &[]),
            "Authentication required (HTTP 403) downloading log for job 10",
        ),
        (
            reply(502, b"bad gateway", &[]),
            "GitHub API request failed (HTTP 502) downloading log for job 10",
        ),
        (reply(302, b"", &[]), "Redirect 302 missing Location"),
        (redirect("http://insecure.example/x"), "Refusing non-HTTPS"),
        (
            redirect("https://user@example.com/x"),
            "Refusing URL with credentials",
        ),
        (
            redirect("https://example.com:8443/x"),
            "Refusing non-443 port",
        ),
        (redirect("https://localhost./x"), "Refusing local host"),
        (redirect("https://svc.internal/x"), "Refusing local host"),
        (redirect("https://127.0.0.1./x"), "Refusing IP literal"),
        (redirect("https://[::1]/x"), "Refusing IP literal"),
    ] {
        let routes = routes_by_id(&run, log, ok_log());
        let message = failure(fetch_id(&routes));
        assert!(message.starts_with(start), "{start}: {message}");
    }
    let looping = routes_by_id(&run, redirect("https://api.github.com/loop"), ok_log());
    let looping = (0..4).fold(looping, |routes, _| {
        routes.add(&format!("{API}/loop"), redirect("/loop"))
    });
    assert!(failure(fetch_id(&looping)).starts_with("Exceeded maximum redirects"));
}

#[test]
fn a_named_run_must_match_its_provenance() {
    for (field, value, message) in [
        (
            "event",
            json!("pull_request"),
            "Disallowed workflow run event: \"pull_request\"",
        ),
        (
            "path",
            json!(".github/workflows/other.yml"),
            "Unexpected workflow",
        ),
        (
            "head_branch",
            json!("feature"),
            "Run branch \"feature\" != \"main\"",
        ),
        (
            "head_repository",
            json!({"full_name": "other/homebrew-tap"}),
            "Run head_repository",
        ),
        (
            "html_url",
            json!("https://github.com/other/homebrew-tap/actions/runs/46616423566"),
            "Run html_url",
        ),
        ("id", json!(999), "Run ID 999 != requested 46616423566"),
        ("id", json!(0), "Invalid integer for id: 0"),
    ] {
        let routes = Routes::default().repo(
            &format!("actions/runs/{RUN_ID}"),
            ok(&run_payload(&json!({field: value}))),
        );
        let got = failure(fetch_id(&routes));
        assert!(got.starts_with(message), "{field}: {got}");
    }
}
