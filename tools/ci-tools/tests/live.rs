//! Live mode, ported from `test_github_runs_http.py`.

mod common;

use base64::Engine;
use ci_tools::{
    Error,
    https::{Reply, Transport},
    live::{MAX_JOB_PAGES, check_names, fetch, headers, token},
    runs::Bundle,
};
use common::*;
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    collections::{HashMap, VecDeque},
};

/// A request: URL and headers.
type Request = (String, Vec<(&'static str, String)>);

const REPO: &str = "ryanduguid/homebrew-tap";
const RUN_ID: u64 = 46616423566;
const HEAD: &str = "da2d4a6d02b04b73bf559773b6724df338627c0b";
const ROOT: &str = "4444444444444444444444444444444444444444";
const FORMULA: &str = "5555555555555555555555555555555555555555";
const ALPHA: &str = "1111111111111111111111111111111111111111";
const OZZIT: &str = "2222222222222222222222222222222222222222";
const SUB: &str = "3333333333333333333333333333333333333333";
const API: &str = "https://api.github.com";

/// Replies by URL, each URL's in order; records every request.
#[derive(Default)]
struct Routes {
    replies: RefCell<HashMap<String, VecDeque<Reply>>>,
    seen: RefCell<Vec<Request>>,
}

impl Routes {
    fn add(self, url: &str, reply: Reply) -> Self {
        self.replies
            .borrow_mut()
            .entry(url.to_owned())
            .or_default()
            .push_back(reply);
        self
    }

    /// `add` for a path under the repository.
    fn repo(self, path: &str, reply: Reply) -> Self {
        let url = format!("{API}/repos/{REPO}/{path}");
        self.add(&url, reply)
    }

    fn token_sent_to(&self, url: &str) -> Option<bool> {
        let seen = self.seen.borrow();
        let (_, headers) = seen.iter().find(|(seen_url, _)| seen_url == url)?;
        Some(
            headers
                .iter()
                .any(|(name, value)| *name == "Authorization" && value == "Bearer secret-token"),
        )
    }
}

impl Transport for Routes {
    fn get(&self, url: &str, headers: &[(&'static str, String)]) -> Result<Reply, Error> {
        self.seen
            .borrow_mut()
            .push((url.to_owned(), headers.to_vec()));
        let mut replies = self.replies.borrow_mut();
        let queue = replies
            .get_mut(url)
            .unwrap_or_else(|| panic!("no route for {url}"));
        Ok(queue
            .pop_front()
            .unwrap_or_else(|| panic!("no reply left for {url}")))
    }
}

fn reply(status: u16, body: &[u8], headers: &[(&str, &str)]) -> Reply {
    Reply {
        status,
        body: body.to_vec(),
        headers: headers
            .iter()
            .map(|(n, v)| ((*n).to_owned(), (*v).to_owned()))
            .collect(),
    }
}

fn ok(value: &Value) -> Reply {
    reply(200, value.to_string().as_bytes(), &[])
}

fn redirect(location: &str) -> Reply {
    reply(302, b"", &[("location", location)])
}

fn run_payload(changes: &Value) -> Value {
    let mut run = json!({
        "id": RUN_ID, "run_attempt": 1, "run_number": 37, "name": "Test Homebrew formulae",
        "path": ".github/workflows/ci.yml", "head_branch": "main", "head_sha": HEAD,
        "head_repository": {"full_name": REPO}, "event": "schedule", "status": "completed",
        "conclusion": "success", "created_at": "2026-12-01T09:26:14Z",
        "html_url": format!("https://github.com/{REPO}/actions/runs/{RUN_ID}")
    });
    for (key, value) in changes.as_object().expect("object") {
        run[key] = value.clone();
    }
    run
}

fn job(id: u64, os: &str) -> Value {
    json!({
        "id": id, "run_id": RUN_ID, "run_attempt": 1, "name": format!("test-formulae ({os})"),
        "status": "completed", "conclusion": "success", "labels": [os],
        "steps": [{"name": "Check formula style", "conclusion": "success"},
                  {"name": "Audit, install and test changed or all formulae", "conclusion": "success"}]
    })
}

fn b64(text: &str) -> String {
    base64::engine::general_purpose::STANDARD.encode(text)
}

fn blob(text: &str) -> Value {
    // GitHub wraps blob content at 60 characters.
    let encoded = b64(text);
    let lines: Vec<String> = encoded
        .as_bytes()
        .chunks(60)
        .map(|c| String::from_utf8_lossy(c).into_owned())
        .collect();
    json!({"encoding": "base64", "content": lines.join("\n")})
}

fn tree(entries: &Value) -> Value {
    json!({"truncated": false, "tree": entries})
}

/// The commit, trees and blobs of a run with formulae `alpha-cli` and `ozzit`.
fn with_formulae(routes: Routes) -> Routes {
    let ozzit = format!(
        "class Ozzit < Formula\n  url \"https://example.com/v3.8.0.tar.gz\"\n  bottle do\n    sha256 arm64_tahoe: \"{}\"\n    sha256 x86_64_linux: \"{}\"\n  end\nend\n",
        "a".repeat(64),
        "b".repeat(64)
    );
    routes
        .repo(&format!("git/commits/{HEAD}"), ok(&json!({"tree": {"sha": ROOT}})))
        .repo(
            &format!("git/trees/{ROOT}"),
            ok(&tree(&json!([
                {"type": "blob", "path": "README.md", "sha": SUB},
                {"type": "blob", "path": "Formula", "sha": SUB},
                {"type": "tree", "path": "Formula", "sha": FORMULA}
            ]))),
        )
        .repo(
            &format!("git/trees/{FORMULA}"),
            ok(&tree(&json!([
                "bad",
                {"type": "tree", "path": "nested", "sha": SUB},
                {"type": "blob", "path": "README.md", "sha": SUB},
                {"type": "blob", "path": "ozzit.rb", "sha": OZZIT},
                {"type": "blob", "path": "alpha-cli.rb", "sha": ALPHA}
            ]))),
        )
        .repo(
            &format!("git/blobs/{ALPHA}"),
            ok(&blob("class AlphaCli < Formula\n  url \"https://example.com/alpha-cli-1.0.0.tar.gz\"\nend\n")),
        )
        .repo(&format!("git/blobs/{OZZIT}"), ok(&blob(&ozzit)))
}

fn jobs_path() -> String {
    format!("actions/runs/{RUN_ID}/attempts/1/jobs?per_page=100")
}

/// A run with 2 jobs whose logs are `log10` and `log11`.
fn routes_by_id(run: &Value, log10: Reply, log11: Reply) -> Routes {
    let jobs =
        json!({"total_count": 2, "jobs": [job(10, "ubuntu-latest"), job(11, "macos-latest")]});
    with_formulae(Routes::default())
        .repo(&format!("actions/runs/{RUN_ID}"), ok(run))
        .repo(&jobs_path(), ok(&jobs))
        .repo("actions/jobs/10/logs", log10)
        .repo("actions/jobs/11/logs", log11)
}

fn fetch_id(routes: &Routes) -> Result<(Bundle, Vec<ci_tools::formula::Formula>), Error> {
    fetch(routes, REPO, Some(RUN_ID as i64), "main", None)
}

fn key(os: &str) -> (String, Option<String>) {
    (os.to_owned(), None)
}

#[test]
fn latest_run_skips_forks_and_follows_log_redirects() {
    let runs_url = format!(
        "{API}/repos/{REPO}/actions/workflows/ci.yml/runs?branch=main&status=completed&per_page=10"
    );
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

#[test]
fn rate_limits_and_empty_run_lists() {
    let runs_url = format!(
        "{API}/repos/{REPO}/actions/workflows/ci.yml/runs?branch=main&status=completed&per_page=10"
    );
    let fork_only =
        json!({"workflow_runs": [run_payload(&json!({"id": 5, "event": "pull_request"}))]});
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
        .add(&runs_url, reply(500, b"", &[]))
        .add(&runs_url, reply(200, b"[]", &[]))
        .add(&runs_url, reply(200, b"{", &[]))
        .add(&runs_url, reply(200, b"\xff", &[]))
        .add(&runs_url, reply(200, b"{}", &[]))
        .add(&runs_url, reply(200, b"{\"workflow_runs\": {}}", &[]))
        .add(&runs_url, ok(&fork_only));
    let next = || failure(fetch(&routes, REPO, None, "main", Some("secret-token")));
    let action = format!("for {runs_url}");
    assert_eq!(
        next(),
        format!("GitHub API rate limit exceeded (HTTP 429) {action}")
    );
    assert_eq!(
        next(),
        format!("GitHub API rate limit exceeded (HTTP 403) {action}")
    );
    assert_eq!(
        next(),
        format!("Authentication required (HTTP 403) {action}")
    );
    assert_eq!(
        next(),
        format!("Authentication required (HTTP 401) {action}")
    );
    assert_eq!(
        next(),
        format!("GitHub API request failed (HTTP 500) {action}")
    );
    assert_eq!(next(), format!("Expected JSON object from {runs_url}"));
    assert!(next().starts_with(&format!("{runs_url}: EOF")));
    assert!(next().starts_with(&format!("{runs_url}: invalid utf-8")));
    for _ in 0..3 {
        assert_eq!(next(), "No completed ci.yml runs found on branch main");
    }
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

/// A run whose jobs come from `pages` (URL path under the repository, reply).
fn paged(pages: Vec<(String, Reply)>) -> Routes {
    let routes = Routes::default().repo(
        &format!("actions/runs/{RUN_ID}"),
        ok(&run_payload(&json!({}))),
    );
    pages
        .into_iter()
        .fold(routes, |routes, (path, reply)| routes.repo(&path, reply))
}

#[test]
fn job_pages_are_followed_and_checked() {
    let base = format!("actions/runs/{RUN_ID}/attempts/1/jobs");
    let (p1, p2) = (
        format!("{base}?per_page=100"),
        format!("{base}?per_page=100&page=2"),
    );
    let link = |path: &str| format!("<{API}/repos/{REPO}/{path}>; rel=\"next\"");
    let body = |total: u64, jobs: Value| json!({"total_count": total, "jobs": jobs}).to_string();
    let page = |text: String, link: Option<String>| {
        let headers: Vec<(&str, &str)> = link.as_deref().map(|l| ("link", l)).into_iter().collect();
        reply(200, text.as_bytes(), &headers)
    };
    let first = || page(body(2, json!([job(10, "ubuntu-latest")])), Some(link(&p2)));

    let good = with_formulae(paged(vec![
        (p1.clone(), first()),
        (
            p2.clone(),
            page(
                body(2, json!([job(11, "macos-latest")])),
                Some(format!("<{API}/prev>; rel=\"prev\"")),
            ),
        ),
        ("actions/jobs/10/logs".into(), reply(404, b"", &[])),
        ("actions/jobs/11/logs".into(), reply(404, b"", &[])),
    ]));
    let ((_, jobs, _), _) = fetch_id(&good).expect("bundle");
    assert_eq!(jobs.len(), 2);

    let cases: Vec<(Vec<(String, Reply)>, String)> = vec![
        (
            vec![(
                p1.clone(),
                page(
                    body(2, json!([])),
                    Some("<https://evil.invalid/j?p=2>; rel=\"next\"".into()),
                ),
            )],
            "Unexpected pagination target: \"https://evil.invalid/j?p=2\"".into(),
        ),
        (
            vec![
                (p1.clone(), first()),
                (p2.clone(), page(body(3, json!([])), None)),
            ],
            "Inconsistent jobs total_count: 3 != 2".into(),
        ),
        (
            vec![(
                p1.clone(),
                page(body(5, json!([job(10, "ubuntu-latest")])), None),
            )],
            "Incomplete jobs response: 1 != 5".into(),
        ),
        (
            vec![(p1.clone(), page(json!({"jobs": []}).to_string(), None))],
            "Jobs payload missing total_count".into(),
        ),
        (
            vec![(
                p1.clone(),
                page(json!({"total_count": null, "jobs": []}).to_string(), None),
            )],
            "Invalid integer for jobs total_count: null".into(),
        ),
        (
            vec![(
                p1.clone(),
                page(json!({"total_count": 0, "jobs": "bad"}).to_string(), None),
            )],
            "Jobs payload missing jobs list".into(),
        ),
        (
            vec![
                (p1.clone(), first()),
                (
                    p2.clone(),
                    page(body(2, json!([job(11, "macos-latest")])), Some(link(&p1))),
                ),
            ],
            format!("Pagination loop detected at {API}/repos/{REPO}/{p1}"),
        ),
    ];
    for (pages, message) in cases {
        assert_eq!(failure(fetch_id(&paged(pages))), message);
    }

    let endless: Vec<_> = (1..=MAX_JOB_PAGES + 1)
        .map(|n| {
            let path = if n == 1 {
                p1.clone()
            } else {
                format!("{base}?per_page=100&page={n}")
            };
            (
                path,
                page(
                    body(0, json!([])),
                    Some(link(&format!("{base}?per_page=100&page={}", n + 1))),
                ),
            )
        })
        .collect();
    assert_eq!(
        failure(fetch_id(&paged(endless))),
        format!("Exceeded {MAX_JOB_PAGES} job pages for run {RUN_ID}")
    );
}

/// A run with no jobs whose formula tree requests answer `commit`, `root`, `formula` and `blob`.
fn tree_case(
    commit: Value,
    root: Option<Value>,
    formula: Option<Value>,
    blob: Option<Value>,
) -> Routes {
    let routes = paged(vec![(
        jobs_path(),
        ok(&json!({"total_count": 0, "jobs": []})),
    )])
    .repo(&format!("git/commits/{HEAD}"), ok(&commit));
    let routes = match root {
        Some(root) => routes.repo(&format!("git/trees/{ROOT}"), ok(&root)),
        None => routes,
    };
    let routes = match formula {
        Some(formula) => routes.repo(&format!("git/trees/{FORMULA}"), ok(&formula)),
        None => routes,
    };
    match blob {
        Some(blob) => routes.repo(&format!("git/blobs/{ALPHA}"), ok(&blob)),
        None => routes,
    }
}

#[test]
fn commit_and_root_tree_faults() {
    let commit = || json!({"tree": {"sha": ROOT}});
    let root = |tree: Value| Some(tree);
    for (commit, root, message) in [
        (
            json!({}),
            None,
            format!("Invalid commit tree sha at {HEAD}: \"\""),
        ),
        (
            json!({"tree": "bad"}),
            None,
            format!("Invalid commit tree sha at {HEAD}: \"\""),
        ),
        (
            json!({"tree": {"sha": "bad"}}),
            None,
            format!("Invalid commit tree sha at {HEAD}: \"bad\""),
        ),
        (
            commit(),
            root(json!({"tree": []})),
            format!("Root tree truncated or unverified at {HEAD}"),
        ),
        (
            commit(),
            root(json!({"truncated": null, "tree": []})),
            format!("Root tree truncated or unverified at {HEAD}"),
        ),
        (
            commit(),
            root(json!({"truncated": 0, "tree": []})),
            format!("Root tree truncated or unverified at {HEAD}"),
        ),
        (
            commit(),
            root(json!({"truncated": true, "tree": []})),
            format!("Root tree truncated or unverified at {HEAD}"),
        ),
        (
            commit(),
            root(json!({"truncated": false, "tree": "bad"})),
            "Root tree payload missing tree list".into(),
        ),
        (
            commit(),
            root(tree(
                &json!(["bad", {"type": "blob", "path": "Formula", "sha": FORMULA}]),
            )),
            format!("Formula tree not found at {HEAD}"),
        ),
        (
            commit(),
            root(tree(
                &json!([{"type": "tree", "path": "Formula", "sha": "bad"}]),
            )),
            format!("Invalid Formula tree sha at {HEAD}: \"bad\""),
        ),
    ] {
        assert_eq!(
            failure(fetch_id(&tree_case(commit, root, None, None))),
            message
        );
    }
}

#[test]
fn formula_tree_and_blob_faults() {
    let commit = || json!({"tree": {"sha": ROOT}});
    let root = || {
        Some(tree(
            &json!([{"type": "tree", "path": "Formula", "sha": FORMULA}]),
        ))
    };
    let alpha = || tree(&json!([{"type": "blob", "path": "a.rb", "sha": ALPHA}]));
    for (formula, blob, message) in [
        (
            json!({"tree": []}),
            None,
            format!("Formula tree truncated or unverified at {HEAD}"),
        ),
        (
            json!({"truncated": 0, "tree": []}),
            None,
            format!("Formula tree truncated or unverified at {HEAD}"),
        ),
        (
            json!({"truncated": false, "tree": "bad"}),
            None,
            "Formula tree payload missing tree list".into(),
        ),
        (
            tree(&json!([{"type": "blob", "path": "a.rb", "sha": "bad"}])),
            None,
            "Invalid blob sha for a.rb: \"bad\"".into(),
        ),
        (
            tree(&json!([{"type": "tree", "path": "sub", "sha": SUB}])),
            None,
            format!("No formula files found in tree {HEAD}:Formula"),
        ),
        (
            tree(&json!([{"type": "blob", "path": "sub/a.rb", "sha": SUB}])),
            None,
            format!("No formula files found in tree {HEAD}:Formula"),
        ),
        (
            alpha(),
            Some(json!({"encoding": "utf-8", "content": "x"})),
            "Unexpected blob encoding for a.rb".into(),
        ),
        (
            alpha(),
            Some(json!({"encoding": "base64", "content": 5})),
            "Unexpected blob encoding for a.rb".into(),
        ),
        (
            alpha(),
            Some(json!({"encoding": "base64", "content": "!!!!"})),
            "Invalid blob content for a.rb".into(),
        ),
        (
            alpha(),
            Some(json!({"encoding": "base64", "content": "QQ"})),
            "Invalid blob content for a.rb".into(),
        ),
        (
            alpha(),
            Some(json!({"encoding": "base64", "content": "/w=="})),
            "Invalid blob content for a.rb".into(),
        ),
        (
            alpha(),
            Some(blob("class A < Formula\nend\n")),
            format!("{HEAD}:Formula/a.rb: missing both version and url declarations"),
        ),
    ] {
        let got = failure(fetch_id(&tree_case(commit(), root(), Some(formula), blob)));
        assert!(got.starts_with(&message), "{message}: {got}");
    }
}
