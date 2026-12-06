//! Formula name and version, as `ci_log_eval.parse_formula` reads them.

use crate::{Error, py};
use regex::Regex;
use std::{path::Path, sync::LazyLock};

// Python's `\s` also matches U+001C to U+001F, which Rust's does not.
static VERSION_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?m)^ {1,2}version[\s\x1c-\x1f]+"([^"]+)""#).expect("valid pattern")
});
static URL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?m)^[\s\x1c-\x1f]*url[\s\x1c-\x1f]+"([^"]+)""#).expect("valid pattern")
});
static SAFE_NAME_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\A[a-z0-9][a-z0-9_-]{0,63}\z").expect("valid pattern"));
static SAFE_VERSION_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\A[A-Za-z0-9][A-Za-z0-9._+-]{0,63}\z").expect("valid pattern"));
const ARCHIVE_SUFFIXES: [&str; 5] = [".tar.gz", ".tar.xz", ".tar.bz2", ".tgz", ".zip"];

/// A formula's name and version.
#[derive(Debug, PartialEq, Eq)]
pub struct Formula {
    pub name: String,
    pub version: String,
}

/// Reject a name or version outside the safe character sets.
pub fn validate_metadata(name: &str, version: &str) -> Result<(), Error> {
    if !SAFE_NAME_RE.is_match(name) {
        return Err(Error::Value(format!(
            "Unsafe formula name: {}",
            py::repr(name)
        )));
    }
    if !SAFE_VERSION_RE.is_match(version) {
        return Err(Error::Value(format!(
            "Unsafe formula version for {name}: {}",
            py::repr(version)
        )));
    }
    Ok(())
}

/// Dot-separated numeric parts such as 1.4.0.
fn is_dotted_version(token: &str) -> bool {
    let parts: Vec<&str> = token.split('.').collect();
    parts.len() >= 2 && parts.iter().all(|part| py::isdigit(part))
}

/// Alphanumeric pre-release tags such as rc1 or rc.1.
fn is_prerelease_tag(token: &str) -> bool {
    token.split('.').all(py::isalnum)
}

/// The version in an upstream archive URL.
pub fn version_from_url(url: &str) -> Result<String, Error> {
    let path = py::urlparse_path(url)?;
    let mut filename = path.rsplit('/').next().unwrap_or_default();
    if let Some(stripped) = ARCHIVE_SUFFIXES
        .iter()
        .find_map(|suffix| filename.strip_suffix(suffix))
    {
        filename = stripped;
    }
    let filename = filename.replace('_', "-");
    let tokens: Vec<&str> = filename.split('-').collect();
    let last = tokens.len() - 1;
    for idx in (0..=last).rev() {
        let candidate = tokens[idx].strip_prefix('v').unwrap_or(tokens[idx]);
        if !is_dotted_version(candidate) {
            continue;
        }
        if idx == last {
            return Ok(candidate.to_owned());
        }
        if idx + 1 == last && is_prerelease_tag(tokens[last]) {
            return Ok(format!("{candidate}-{}", tokens[last]));
        }
        break;
    }
    Err(Error::Value(format!(
        "Could not extract version from formula URL: {url}"
    )))
}

/// Parse a formula's version from its Ruby text; `source` names it in errors.
pub fn parse_text(name: &str, text: &str, source: &str) -> Result<Formula, Error> {
    let version = match VERSION_RE.captures(text) {
        Some(found) => found[1].to_owned(),
        None => {
            let url = URL_RE.captures(text).ok_or_else(|| {
                Error::Value(format!(
                    "{source}: missing both version and url declarations"
                ))
            })?;
            version_from_url(&url[1])?
        }
    };
    validate_metadata(name, &version)?;
    Ok(Formula {
        name: name.to_owned(),
        version,
    })
}

/// Parse the formula file at `path`, a `py::path_str` path.
pub fn parse(path: &str) -> Result<Formula, Error> {
    let text = py::read_text(Path::new(path))?;
    parse_text(py::stem(path), &text, path)
}
