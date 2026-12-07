//! Live mode: job pagination and git tree faults, ported from `test_github_runs_http.py`.

mod common;

use ci_tools::{https::Reply, live::MAX_JOB_PAGES};
use common::live::*;
use common::*;
use serde_json::{Value, json};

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

fn base() -> String {
    format!("actions/runs/{RUN_ID}/attempts/1/jobs")
}

/// The second jobs page.
fn p2() -> String {
    format!("{}?per_page=100&page=2", base())
}

/// A `Link` header value pointing at `path` as the next page.
fn link(path: &str) -> String {
    format!("<{API}/repos/{REPO}/{path}>; rel=\"next\"")
}

fn body(total: u64, jobs: Value) -> String {
    json!({"total_count": total, "jobs": jobs}).to_string()
}

fn page(text: String, link: Option<String>) -> Reply {
    let headers: Vec<(&str, &str)> = link.as_deref().map(|l| ("link", l)).into_iter().collect();
    reply(200, text.as_bytes(), &headers)
}

/// A first page of 1 job (2 expected) that links to the second page.
fn first() -> Reply {
    page(
        body(2, json!([job(10, "ubuntu-latest")])),
        Some(link(&p2())),
    )
}

#[test]
fn job_pages_are_followed() {
    let good = with_formulae(paged(vec![
        (jobs_path(), first()),
        (
            p2(),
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
}

/// Each case's pages must fail with its message.
fn assert_page_faults(cases: Vec<(Vec<(String, Reply)>, String)>) {
    for (pages, message) in cases {
        assert_eq!(failure(fetch_id(&paged(pages))), message);
    }
}

#[test]
fn inconsistent_job_pages_are_refused() {
    assert_page_faults(vec![
        (
            vec![(
                jobs_path(),
                page(
                    body(2, json!([])),
                    Some("<https://evil.invalid/j?p=2>; rel=\"next\"".into()),
                ),
            )],
            "Unexpected pagination target: \"https://evil.invalid/j?p=2\"".into(),
        ),
        (
            vec![
                (jobs_path(), first()),
                (p2(), page(body(3, json!([])), None)),
            ],
            "Inconsistent jobs total_count: 3 != 2".into(),
        ),
        (
            vec![(
                jobs_path(),
                page(body(5, json!([job(10, "ubuntu-latest")])), None),
            )],
            "Incomplete jobs response: 1 != 5".into(),
        ),
    ]);
}

#[test]
fn malformed_job_pages_are_refused() {
    assert_page_faults(vec![
        (
            vec![(jobs_path(), page(json!({"jobs": []}).to_string(), None))],
            "Jobs payload missing total_count".into(),
        ),
        (
            vec![(
                jobs_path(),
                page(json!({"total_count": null, "jobs": []}).to_string(), None),
            )],
            "Invalid integer for jobs total_count: null".into(),
        ),
        (
            vec![(
                jobs_path(),
                page(json!({"total_count": 0, "jobs": "bad"}).to_string(), None),
            )],
            "Jobs payload missing jobs list".into(),
        ),
        (
            vec![
                (jobs_path(), first()),
                (
                    p2(),
                    page(
                        body(2, json!([job(11, "macos-latest")])),
                        Some(link(&jobs_path())),
                    ),
                ),
            ],
            format!(
                "Pagination loop detected at {API}/repos/{REPO}/{}",
                jobs_path()
            ),
        ),
    ]);
}

#[test]
fn endless_job_pages_are_capped() {
    let endless: Vec<_> = (1..=MAX_JOB_PAGES + 1)
        .map(|n| {
            let path = if n == 1 {
                jobs_path()
            } else {
                format!("{}?per_page=100&page={n}", base())
            };
            (
                path,
                page(
                    body(0, json!([])),
                    Some(link(&format!("{}?per_page=100&page={}", base(), n + 1))),
                ),
            )
        })
        .collect();
    assert_eq!(
        failure(fetch_id(&paged(endless))),
        format!("Exceeded {MAX_JOB_PAGES} job pages for run {RUN_ID}")
    );
}

fn commit() -> Value {
    json!({"tree": {"sha": ROOT}})
}

/// Each case's failure must equal its message.
fn assert_tree_faults(cases: Vec<(Value, Option<Value>, String)>) {
    for (commit, root, message) in cases {
        assert_eq!(
            failure(fetch_id(&tree_case(commit, root, None, None))),
            message
        );
    }
}

fn unverified_root() -> String {
    format!("Root tree truncated or unverified at {HEAD}")
}

#[test]
fn commit_faults() {
    let invalid = |sha: &str| format!("Invalid commit tree sha at {HEAD}: \"{sha}\"");
    assert_tree_faults(vec![
        (json!({}), None, invalid("")),
        (json!({"tree": "bad"}), None, invalid("")),
        (json!({"tree": {"sha": "bad"}}), None, invalid("bad")),
    ]);
}

#[test]
fn unverified_root_trees() {
    let root = |tree: Value| Some(tree);
    assert_tree_faults(vec![
        (commit(), root(json!({"tree": []})), unverified_root()),
        (
            commit(),
            root(json!({"truncated": null, "tree": []})),
            unverified_root(),
        ),
        (
            commit(),
            root(json!({"truncated": 0, "tree": []})),
            unverified_root(),
        ),
        (
            commit(),
            root(json!({"truncated": true, "tree": []})),
            unverified_root(),
        ),
    ]);
}

#[test]
fn root_tree_content_faults() {
    let root = |tree: Value| Some(tree);
    assert_tree_faults(vec![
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
    ]);
}

/// Each case's failure must start with its message.
fn assert_formula_faults(cases: Vec<(Value, Option<Value>, String)>) {
    let root = Some(tree(
        &json!([{"type": "tree", "path": "Formula", "sha": FORMULA}]),
    ));
    for (formula, blob, message) in cases {
        let got = failure(fetch_id(&tree_case(
            commit(),
            root.clone(),
            Some(formula),
            blob,
        )));
        assert!(got.starts_with(&message), "{message}: {got}");
    }
}

#[test]
fn formula_tree_faults() {
    let no_files = format!("No formula files found in tree {HEAD}:Formula");
    let unverified = format!("Formula tree truncated or unverified at {HEAD}");
    assert_formula_faults(vec![
        (json!({"tree": []}), None, unverified.clone()),
        (json!({"truncated": 0, "tree": []}), None, unverified),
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
            no_files.clone(),
        ),
        (
            tree(&json!([{"type": "blob", "path": "sub/a.rb", "sha": SUB}])),
            None,
            no_files,
        ),
    ]);
}

#[test]
fn blob_faults() {
    let alpha = || tree(&json!([{"type": "blob", "path": "a.rb", "sha": ALPHA}]));
    let invalid = "Invalid blob content for a.rb";
    let encoding = "Unexpected blob encoding for a.rb";
    assert_formula_faults(vec![
        (
            alpha(),
            Some(json!({"encoding": "utf-8", "content": "x"})),
            encoding.into(),
        ),
        (
            alpha(),
            Some(json!({"encoding": "base64", "content": 5})),
            encoding.into(),
        ),
        (
            alpha(),
            Some(json!({"encoding": "base64", "content": "!!!!"})),
            invalid.into(),
        ),
        (
            alpha(),
            Some(json!({"encoding": "base64", "content": "QQ"})),
            invalid.into(),
        ),
        (
            alpha(),
            Some(json!({"encoding": "base64", "content": "/w=="})),
            invalid.into(),
        ),
        (
            alpha(),
            Some(blob("class A < Formula\nend\n")),
            format!("{HEAD}:Formula/a.rb: missing both version and url declarations"),
        ),
    ]);
}
