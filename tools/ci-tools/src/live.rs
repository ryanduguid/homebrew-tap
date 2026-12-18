//! A run, its jobs, their logs and the run's formulae from the GitHub REST
//! API, ported from `github_runs.fetch_live_run_bundle`.

use crate::{
    Error,
    eval::Job,
    fail,
    formula::{self, Formula},
    https::{self, Reply, Transport},
    runs::{self, Bundle, COMMIT_SHA_RE, JobKey, Run},
};
use base64::Engine;
use regex::Regex;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
};

pub const API_HOST: &str = "api.github.com";
pub const MAX_JOB_PAGES: usize = 20;

static REPO_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\A[A-Za-z0-9._-]+/[A-Za-z0-9._-]+\z").expect("valid pattern"));
static BRANCH_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\A[A-Za-z0-9._/-]+\z").expect("valid pattern"));
static NEXT_LINK_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"<([^>]+)>\s*;\s*rel="next""#).expect("valid pattern"));

/// `GH_TOKEN or GITHUB_TOKEN`: the first that is set and not empty.
pub fn token(gh_token: Option<String>, github_token: Option<String>) -> Option<String> {
    [gh_token, github_token]
        .into_iter()
        .flatten()
        .find(|token| !token.is_empty())
}

/// `_github_headers`; an empty token counts as none.
pub fn headers(token: Option<&str>) -> Vec<(&'static str, String)> {
    let mut headers = vec![
        ("Accept", "application/vnd.github+json".to_owned()),
        ("User-Agent", "homebrew-tap-ci-table".to_owned()),
        ("X-GitHub-Api-Version", "2022-11-28".to_owned()),
    ];
    if let Some(token) = token.filter(|token| !token.is_empty()) {
        headers.push(("Authorization", format!("Bearer {token}")));
    }
    headers
}

/// `_raise_http_error`: a rate limit, an authentication failure or another status.
fn http_error(action: &str, reply: &Reply) -> Error {
    let status = reply.status;
    let remaining = reply.headers.get("x-ratelimit-remaining");
    Error::Failed(match status {
        429 => format!("GitHub API rate limit exceeded (HTTP {status}) {action}"),
        403 if remaining.is_some_and(|left| left == "0") => {
            format!("GitHub API rate limit exceeded (HTTP {status}) {action}")
        }
        401 | 403 => format!("Authentication required (HTTP {status}) {action}"),
        _ => format!("GitHub API request failed (HTTP {status}) {action}"),
    })
}

/// `_validate_repo_and_branch`.
pub fn check_names(repo: &str, branch: &str) -> Result<(), Error> {
    if !REPO_RE.is_match(repo) || repo.contains("..") || repo.split('/').any(|seg| seg == ".") {
        return fail(format!("Invalid repository name: {repo}"));
    }
    if !BRANCH_RE.is_match(branch)
        || branch.starts_with('/')
        || branch.ends_with('/')
        || branch.contains("//")
        || branch.contains("..")
        || branch.split('/').any(|seg| seg == ".")
    {
        return fail(format!("Invalid branch name: {branch}"));
    }
    Ok(())
}

/// `_select_repo_run`: the first candidate in the reply that parses and passes
/// the provenance checks. `None` only when the API reports no run at all: an
/// empty `workflow_runs` list with `total_count` 0. Any other reply without a
/// qualifying run fails closed.
fn select_run(reply: &Value, repo: &str, branch: &str) -> Result<Option<Run>, Error> {
    let candidates = match reply.get("workflow_runs") {
        None => return fail("The runs reply has no workflow_runs list".into()),
        Some(Value::Array(candidates)) => candidates,
        Some(_) => return fail("workflow_runs is not a list".into()),
    };
    let mut fallback: Option<Run> = None;
    for candidate in candidates {
        let run = runs::parse_run(candidate);
        if let Ok(run) =
            run.and_then(|run| runs::check_provenance(&run, repo, branch).map(|()| run))
        {
            if run.conclusion.as_deref() == Some("success") {
                return Ok(Some(run));
            }
            if fallback.is_none() {
                fallback = Some(run);
            }
        }
    }
    if let Some(run) = fallback {
        return Ok(Some(run));
    }
    let total = reply.get("total_count").unwrap_or(&Value::Null);
    match candidates.len() {
        0 if total.as_u64() == Some(0) => Ok(None),
        0 => fail(format!(
            "The runs reply lists no run but gives total_count {total}"
        )),
        count => fail(format!(
            "None of the {count} completed ci.yml runs listed on branch {branch} qualifies"
        )),
    }
}

/// `_next_jobs_page_url`: the next page's URL, which must be another page of `base`.
fn next_page(link: Option<&String>, base: &str) -> Result<Option<String>, Error> {
    let Some(found) = link.and_then(|link| NEXT_LINK_RE.captures(link)) else {
        return Ok(None);
    };
    let next = &found[1];
    if !next.starts_with(&format!("{base}?")) {
        return fail(format!("Unexpected pagination target: {next:?}"));
    }
    Ok(Some(next.to_owned()))
}

/// `_parse_formula_tree_entry`: (stem, blob SHA) of a top-level `.rb` blob.
fn formula_entry(entry: &Value) -> Result<Option<(String, String)>, Error> {
    if entry.get("type").and_then(Value::as_str) != Some("blob") {
        return Ok(None);
    }
    let path = runs::str_or(entry, "path", "");
    let sha = runs::str_or(entry, "sha", "");
    let Some(stem) = path.strip_suffix(".rb").filter(|_| !path.contains('/')) else {
        return Ok(None);
    };
    if !COMMIT_SHA_RE.is_match(&sha) {
        return fail(format!("Invalid blob sha for {path}: {sha:?}"));
    }
    Ok(Some((stem.to_owned(), sha)))
}

/// A tree payload's entries, refusing a truncated or unverified tree.
fn tree_entries<'a>(tree: &'a Value, what: &str, head_sha: &str) -> Result<&'a [Value], Error> {
    if tree.get("truncated") != Some(&Value::Bool(false)) {
        return fail(format!("{what} tree truncated or unverified at {head_sha}"));
    }
    match tree.get("tree") {
        Some(Value::Array(entries)) => Ok(entries),
        _ => fail(format!("{what} tree payload missing tree list")),
    }
}

/// A blob's text: base64 (line breaks ignored) holding UTF-8.
fn blob_text(blob: &Value, stem: &str) -> Result<String, Error> {
    let content = match (blob.get("encoding"), blob.get("content")) {
        (Some(Value::String(encoding)), Some(Value::String(content))) if encoding == "base64" => {
            content
        }
        _ => return fail(format!("Unexpected blob encoding for {stem}.rb")),
    };
    let packed: String = content.split(['\n', '\r']).collect();
    base64::engine::general_purpose::STANDARD
        .decode(packed)
        .ok()
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .ok_or_else(|| Error::Failed(format!("Invalid blob content for {stem}.rb")))
}

/// The REST API for one repository.
struct Api<'a> {
    transport: &'a dyn Transport,
    repo: &'a str,
    headers: Vec<(&'static str, String)>,
}

impl Api<'_> {
    fn url(&self, path: &str) -> String {
        format!("https://{API_HOST}/repos/{}/{path}", self.repo)
    }

    /// The latest completed `ci.yml` run on `branch`, preferring a qualifying
    /// `success` run even when more than 10 newer runs failed; `None` when the
    /// API reports no completed run at all.
    fn latest_run(&self, branch: &str) -> Result<Option<Run>, Error> {
        let success_query = format!("branch={branch}&status=success&per_page=10");
        let (success_payload, _) =
            self.json(&self.url(&format!("actions/workflows/ci.yml/runs?{success_query}")))?;
        if let Some(run) = select_run(&success_payload, self.repo, branch)? {
            return Ok(Some(run));
        }
        let completed_query = format!("branch={branch}&status=completed&per_page=10");
        let (completed_payload, _) =
            self.json(&self.url(&format!("actions/workflows/ci.yml/runs?{completed_query}")))?;
        select_run(&completed_payload, self.repo, branch)
    }

    /// `_fetch_json_with_headers`: a JSON object and the response headers.
    fn json(&self, url: &str) -> Result<(Value, HashMap<String, String>), Error> {
        let reply = https::get(self.transport, url, &self.headers, API_HOST)?;
        if reply.status != 200 {
            return Err(http_error(&format!("for {url}"), &reply));
        }
        let value = std::str::from_utf8(&reply.body)
            .map_err(|error| error.to_string())
            .and_then(|text| {
                serde_json::from_str::<Value>(text).map_err(|error| error.to_string())
            });
        match value {
            Ok(value @ Value::Object(_)) => Ok((value, reply.headers)),
            Ok(_) => fail(format!("Expected JSON object from {url}")),
            Err(error) => fail(format!("{url}: {error}")),
        }
    }

    /// `_fetch_job_log`: `None` only when the log has expired or is missing (404, 410).
    fn log(&self, job_id: u64) -> Result<Option<String>, Error> {
        let url = self.url(&format!("actions/jobs/{job_id}/logs"));
        let reply = https::get(self.transport, &url, &self.headers, API_HOST)?;
        match reply.status {
            200 => Ok(Some(String::from_utf8_lossy(&reply.body).into_owned())),
            404 | 410 => Ok(None),
            _ => Err(http_error(
                &format!("downloading log for job {job_id}"),
                &reply,
            )),
        }
    }

    /// `_fetch_all_jobs`: every page of the run attempt's jobs.
    fn jobs(&self, run: &Run) -> Result<HashMap<JobKey, Job>, Error> {
        let base = self.url(&format!(
            "actions/runs/{}/attempts/{}/jobs",
            run.id, run.attempt
        ));
        let mut url = format!("{base}?per_page=100");
        let mut seen = HashSet::new();
        let mut all = Vec::new();
        let mut expected = None;
        for _ in 0..MAX_JOB_PAGES {
            if !seen.insert(url.clone()) {
                return fail(format!("Pagination loop detected at {url}"));
            }
            let (payload, headers) = self.json(&url)?;
            let Some(total) = payload.get("total_count") else {
                return fail("Jobs payload missing total_count".into());
            };
            let total = runs::pos_int(Some(total), "jobs total_count", true)?;
            if let Some(expected) = expected.filter(|expected| *expected != total) {
                return fail(format!(
                    "Inconsistent jobs total_count: {total} != {expected}"
                ));
            }
            expected = Some(total);
            let Some(Value::Array(jobs)) = payload.get("jobs") else {
                return fail("Jobs payload missing jobs list".into());
            };
            all.extend(jobs.iter().cloned());
            match next_page(headers.get("link"), &base)? {
                Some(next) => url = next,
                None if all.len() as u64 != total => {
                    return fail(format!(
                        "Incomplete jobs response: {} != {total}",
                        all.len()
                    ));
                }
                None => return runs::parse_jobs(&json!({ "jobs": all }), run),
            }
        }
        fail(format!(
            "Exceeded {MAX_JOB_PAGES} job pages for run {}",
            run.id
        ))
    }

    /// `_resolve_formula_tree_sha`: the `Formula` subtree of the commit's root tree.
    fn formula_tree(&self, head_sha: &str) -> Result<String, Error> {
        let (commit, _) = self.json(&self.url(&format!("git/commits/{head_sha}")))?;
        let root = match commit.get("tree") {
            Some(tree @ Value::Object(_)) => runs::str_or(tree, "sha", ""),
            _ => String::new(),
        };
        if !COMMIT_SHA_RE.is_match(&root) {
            return fail(format!("Invalid commit tree sha at {head_sha}: {root:?}"));
        }
        let (tree, _) = self.json(&self.url(&format!("git/trees/{root}")))?;
        for entry in tree_entries(&tree, "Root", head_sha)? {
            if entry.get("path").and_then(Value::as_str) == Some("Formula")
                && entry.get("type").and_then(Value::as_str) == Some("tree")
            {
                let sha = runs::str_or(entry, "sha", "");
                if !COMMIT_SHA_RE.is_match(&sha) {
                    return fail(format!("Invalid Formula tree sha at {head_sha}: {sha:?}"));
                }
                return Ok(sha);
            }
        }
        fail(format!("Formula tree not found at {head_sha}"))
    }

    /// `_fetch_run_formulas`: every `Formula/*.rb` at `head_sha`, sorted by stem.
    fn formulas(&self, head_sha: &str) -> Result<Vec<Formula>, Error> {
        let tree_sha = self.formula_tree(head_sha)?;
        let (tree, _) = self.json(&self.url(&format!("git/trees/{tree_sha}")))?;
        let mut entries = tree_entries(&tree, "Formula", head_sha)?
            .iter()
            .filter_map(|entry| formula_entry(entry).transpose())
            .collect::<Result<Vec<_>, _>>()?;
        if entries.is_empty() {
            return fail(format!("No formula files found in tree {head_sha}:Formula"));
        }
        entries.sort();
        entries
            .iter()
            .map(|(stem, sha)| {
                let (blob, _) = self.json(&self.url(&format!("git/blobs/{sha}")))?;
                let source = format!("{head_sha}:Formula/{stem}.rb");
                formula::parse_text(stem, &blob_text(&blob, stem)?, &source)
            })
            .collect()
    }
}

/// The ID of the latest completed `ci.yml` run on `branch`, or an empty string
/// when the API reports no completed run (a new repository).
pub fn latest_run_id(
    transport: &dyn Transport,
    repo: &str,
    branch: &str,
    token: Option<&str>,
) -> Result<String, Error> {
    check_names(repo, branch)?;
    let api = Api {
        transport,
        repo,
        headers: headers(token),
    };
    Ok(api
        .latest_run(branch)?
        .map_or_else(String::new, |run| run.id.to_string()))
}

/// `fetch_live_run_bundle`: the run (`run_id`, or the latest completed
/// `ci.yml` run on `branch`), its jobs, the logs of its legacy combined jobs
/// and its formulae.
pub fn fetch(
    transport: &dyn Transport,
    repo: &str,
    run_id: Option<i64>,
    branch: &str,
    token: Option<&str>,
) -> Result<(Bundle, Vec<Formula>), Error> {
    check_names(repo, branch)?;
    let api = Api {
        transport,
        repo,
        headers: headers(token),
    };
    let run = match run_id {
        Some(requested) => {
            let Some(id) = u64::try_from(requested).ok().filter(|id| *id > 0) else {
                return fail(format!("Invalid integer for run_id: {requested}"));
            };
            let (payload, _) = api.json(&api.url(&format!("actions/runs/{id}")))?;
            let run = runs::parse_run(&payload)?;
            if run.id != id {
                return fail(format!("Run ID {} != requested {id}", run.id));
            }
            runs::check_provenance(&run, repo, branch)?;
            run
        }
        None => api.latest_run(branch)?.ok_or_else(|| {
            Error::Failed(format!("No completed ci.yml runs found on branch {branch}"))
        })?,
    };
    let jobs = api.jobs(&run)?;
    // The table reads a log only for a legacy combined job, so split jobs' logs are not fetched.
    let mut by_id: Vec<_> = jobs.iter().filter(|(_, job)| !job.is_split()).collect();
    by_id.sort_by_key(|(_, job)| job.id);
    let mut logs = HashMap::new();
    for (key, job) in by_id {
        logs.insert(key.clone(), api.log(job.id)?);
    }
    let formulas = api.formulas(&run.head_sha)?;
    Ok(((run, jobs, logs), formulas))
}
