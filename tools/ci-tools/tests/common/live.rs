//! Fixtures shared by the live-mode integration tests.

use base64::Engine;
use ci_tools::{
    Error,
    https::{Reply, Transport},
    live::fetch,
    runs::Bundle,
};
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    collections::{HashMap, VecDeque},
};

/// A request: URL and headers.
pub type Request = (String, Vec<(&'static str, String)>);

pub const REPO: &str = "ryanduguid/homebrew-tap";
pub const RUN_ID: u64 = 46616423566;
pub const HEAD: &str = "da2d4a6d02b04b73bf559773b6724df338627c0b";
pub const ROOT: &str = "4444444444444444444444444444444444444444";
pub const FORMULA: &str = "5555555555555555555555555555555555555555";
pub const ALPHA: &str = "1111111111111111111111111111111111111111";
pub const OZZIT: &str = "2222222222222222222222222222222222222222";
pub const SUB: &str = "3333333333333333333333333333333333333333";
pub const API: &str = "https://api.github.com";

/// Replies by URL, each URL's in order; records every request.
#[derive(Default)]
pub struct Routes {
    pub replies: RefCell<HashMap<String, VecDeque<Reply>>>,
    pub seen: RefCell<Vec<Request>>,
}

impl Routes {
    pub fn add(self, url: &str, reply: Reply) -> Self {
        self.replies
            .borrow_mut()
            .entry(url.to_owned())
            .or_default()
            .push_back(reply);
        self
    }

    /// `add` for a path under the repository.
    pub fn repo(self, path: &str, reply: Reply) -> Self {
        let url = format!("{API}/repos/{REPO}/{path}");
        self.add(&url, reply)
    }

    pub fn token_sent_to(&self, url: &str) -> Option<bool> {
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

pub fn reply(status: u16, body: &[u8], headers: &[(&str, &str)]) -> Reply {
    Reply {
        status,
        body: body.to_vec(),
        headers: headers
            .iter()
            .map(|(n, v)| ((*n).to_owned(), (*v).to_owned()))
            .collect(),
    }
}

pub fn ok(value: &Value) -> Reply {
    reply(200, value.to_string().as_bytes(), &[])
}

pub fn redirect(location: &str) -> Reply {
    reply(302, b"", &[("location", location)])
}

pub fn run_payload(changes: &Value) -> Value {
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

pub fn job(id: u64, os: &str) -> Value {
    json!({
        "id": id, "run_id": RUN_ID, "run_attempt": 1, "name": format!("test-formulae ({os})"),
        "status": "completed", "conclusion": "success", "labels": [os],
        "steps": [{"name": "Check formula style", "conclusion": "success"},
                  {"name": "Audit, install and test changed or all formulae", "conclusion": "success"}]
    })
}

pub fn b64(text: &str) -> String {
    base64::engine::general_purpose::STANDARD.encode(text)
}

pub fn blob(text: &str) -> Value {
    // GitHub wraps blob content at 60 characters.
    let encoded = b64(text);
    let lines: Vec<String> = encoded
        .as_bytes()
        .chunks(60)
        .map(|c| String::from_utf8_lossy(c).into_owned())
        .collect();
    json!({"encoding": "base64", "content": lines.join("\n")})
}

pub fn tree(entries: &Value) -> Value {
    json!({"truncated": false, "tree": entries})
}

/// The commit, trees and blobs of a run with formulae `alpha-cli` and `ozzit`.
pub fn with_formulae(routes: Routes) -> Routes {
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

pub fn jobs_path() -> String {
    format!("actions/runs/{RUN_ID}/attempts/1/jobs?per_page=100")
}

/// A run with 2 jobs whose logs are `log10` and `log11`.
pub fn routes_by_id(run: &Value, log10: Reply, log11: Reply) -> Routes {
    let jobs =
        json!({"total_count": 2, "jobs": [job(10, "ubuntu-latest"), job(11, "macos-latest")]});
    with_formulae(Routes::default())
        .repo(&format!("actions/runs/{RUN_ID}"), ok(run))
        .repo(&jobs_path(), ok(&jobs))
        .repo("actions/jobs/10/logs", log10)
        .repo("actions/jobs/11/logs", log11)
}

pub fn fetch_id(routes: &Routes) -> Result<(Bundle, Vec<ci_tools::formula::Formula>), Error> {
    fetch(routes, REPO, Some(RUN_ID as i64), "main", None)
}

pub fn key(os: &str) -> (String, Option<String>) {
    (os.to_owned(), None)
}
