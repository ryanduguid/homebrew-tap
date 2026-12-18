//! Fixtures shared by the integration tests.
#![allow(dead_code)]

#[cfg(feature = "live")]
pub mod live;

use ci_tools::Error;
use serde_json::{Value, json};
use std::{fs, path::Path, path::PathBuf};

pub const SHA: &str = "0123456789abcdef0123456789abcdef01234567";

pub fn run_value() -> Value {
    json!({
        "id": 7, "run_attempt": 2, "run_number": 3, "name": "Test Homebrew formulae",
        "path": ".github/workflows/ci.yml", "head_branch": "main", "head_sha": SHA,
        "head_repository": {"full_name": "ryanduguid/homebrew-tap"}, "event": "push",
        "status": "completed", "conclusion": "success", "created_at": "2026-12-05T15:43:13Z",
        "html_url": "https://github.com/ryanduguid/homebrew-tap/actions/runs/7"
    })
}

/// Run the CLI with `args`, returning its result and what it printed.
pub fn run(args: &[&str]) -> (Result<(), Error>, String) {
    let args: Vec<String> = args.iter().map(|arg| (*arg).to_owned()).collect();
    let mut out = Vec::new();
    let result = ci_tools::run(&args, &mut out);
    (result, String::from_utf8(out).expect("help is UTF-8"))
}

/// The message of a failure, failing on any other result.
pub fn failure<T: std::fmt::Debug>(result: Result<T, Error>) -> String {
    match result {
        Err(Error::Failed(message)) => message,
        other => panic!("expected a failure, got {other:?}"),
    }
}

/// The message of a command-line error, failing on any other result.
pub fn usage_error<T: std::fmt::Debug>(result: Result<T, Error>) -> String {
    match result {
        Err(Error::Usage(message)) => message,
        other => panic!("expected a usage error, got {other:?}"),
    }
}

pub fn text(path: &Path) -> String {
    fs::read_to_string(path).expect("readable")
}

pub fn s(path: &Path) -> &str {
    path.to_str().expect("UTF-8 path")
}

/// A Cellar keg and Formula file, as `_write_receipt_tree` in the Python tests
/// built them. Returns (cellar, formula file).
pub fn receipt_tree(
    root: &Path,
    formula: &str,
    version: &str,
    dir_version: Option<&str>,
    poured: &str,
    source: Option<&str>,
) -> (PathBuf, PathBuf) {
    let cellar = root.join("Cellar");
    let ver_dir = cellar.join(formula).join(dir_version.unwrap_or(version));
    fs::create_dir_all(&ver_dir).expect("mkdir");
    let default_source = format!(
        r#"{{"tap": "ryanduguid/tap", "path": "/home/tap/Formula/{formula}.rb", "versions": {{"stable": "{version}"}}}}"#
    );
    let payload = format!(
        r#"{{"poured_from_bottle": {poured}, "source": {}}}"#,
        source.unwrap_or(&default_source)
    );
    fs::write(ver_dir.join("INSTALL_RECEIPT.json"), payload).expect("write receipt");
    let fdir = root.join("Formula");
    fs::create_dir_all(&fdir).expect("mkdir");
    let ffile = fdir.join(format!("{formula}.rb"));
    fs::write(
        &ffile,
        format!(
            "class Demo < Formula\n  url \"https://example.com/{formula}-{version}.tar.gz\"\nend\n"
        ),
    )
    .expect("write formula");
    (cellar, ffile)
}

/// The default tree: ozzit 3.8.0, poured.
pub fn default_tree(root: &Path) -> (PathBuf, PathBuf) {
    receipt_tree(root, "ozzit", "3.8.0", None, "true", None)
}
