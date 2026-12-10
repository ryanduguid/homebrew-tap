//! Top-level formula source extraction, rewriting and manifest directory validation.

use super::{MANIFEST, ManifestEntry, is_hex, lookup, parse_semver, validate_sha256};
use crate::{Error, bottles, formula as formula_parse, py};
use std::{fs, path::Path};

/// Inputs for updating one formula file in place.
#[derive(Debug, Clone, Copy)]
pub struct BumpInput<'a> {
    pub formula: &'a str,
    pub version: &'a str,
    pub url: &'a str,
    pub sha256: &'a str,
}

fn parse_top_level_quoted<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let rest = line
        .strip_prefix("  ")?
        .strip_prefix(key)?
        .strip_prefix(" \"")?;
    let value = rest.strip_suffix('"')?;
    (!value.contains('"')).then_some(value)
}

fn is_top_level_sha256(line: &str) -> Option<&str> {
    parse_top_level_quoted(line, "sha256").filter(|sha| is_hex(sha, 64))
}

/// Extract the single top-level stable `url` and `sha256` from a formula's Ruby text.
pub fn extract_top_level_source(text: &str, source: &str) -> Result<(String, String), Error> {
    let urls: Vec<&str> = text
        .lines()
        .filter_map(|line| parse_top_level_quoted(line, "url"))
        .collect();
    let shas: Vec<&str> = text.lines().filter_map(is_top_level_sha256).collect();
    if urls.len() != 1 || shas.len() != 1 {
        return Err(Error::Failed(format!(
            "{source}: expected 1 top-level url and 1 top-level sha256, got {} and {}",
            urls.len(),
            shas.len()
        )));
    }
    Ok((urls[0].to_owned(), shas[0].to_owned()))
}

struct RewriteTarget<'a> {
    url: &'a str,
    sha: &'a str,
    explicit_version: Option<&'a str>,
    has_version: bool,
}

fn count_top_level_fields(lines: &[&str]) -> Result<bool, Error> {
    let url_count = lines
        .iter()
        .filter(|line| parse_top_level_quoted(line, "url").is_some())
        .count();
    let sha_count = lines
        .iter()
        .filter(|line| is_top_level_sha256(line).is_some())
        .count();
    let version_count = lines
        .iter()
        .filter(|line| parse_top_level_quoted(line, "version").is_some())
        .count();
    if url_count != 1 || sha_count != 1 {
        return Err(Error::Failed(format!(
            "expected 1 top-level url and 1 top-level sha256, got {url_count} and {sha_count}"
        )));
    }
    if version_count > 1 {
        return Err(Error::Failed(format!(
            "expected at most 1 top-level version, got {version_count}"
        )));
    }
    Ok(version_count == 1)
}

fn skip_bottle_block(lines: &[&str], start: usize, prev_blank: bool) -> Result<usize, Error> {
    let end = lines[start + 1..]
        .iter()
        .position(|line| *line == "  end")
        .ok_or_else(|| Error::Failed("unclosed bottle do block".into()))?;
    let mut next = start + 1 + end + 1;
    if prev_blank && lines.get(next).is_some_and(|line| line.is_empty()) {
        next += 1;
    }
    Ok(next)
}

fn rewrite_line(line: &str, target: &RewriteTarget<'_>, out: &mut Vec<String>) {
    if parse_top_level_quoted(line, "url").is_some() {
        out.push(format!("  url \"{}\"", target.url));
        if !target.has_version
            && let Some(ver) = target.explicit_version
        {
            out.push(format!("  version \"{ver}\""));
        }
    } else if is_top_level_sha256(line).is_some() {
        out.push(format!("  sha256 \"{}\"", target.sha));
    } else if parse_top_level_quoted(line, "version").is_some()
        && let Some(ver) = target.explicit_version
    {
        out.push(format!("  version \"{ver}\""));
    } else {
        out.push(line.to_owned());
    }
}

/// Rewrite a formula's single top-level `url` and `sha256`, optionally set/update `version`,
/// and remove any `bottle do ... end` block. Fails closed on unexpected layouts.
pub fn rewrite_formula(
    text: &str,
    new_url: &str,
    new_sha256: &str,
    explicit_version: Option<&str>,
) -> Result<String, Error> {
    let sha = validate_sha256(new_sha256)?;
    let lines: Vec<&str> = text.lines().collect();
    let has_version = count_top_level_fields(&lines)?;
    let target = RewriteTarget {
        url: new_url,
        sha: &sha,
        explicit_version,
        has_version,
    };

    let mut out: Vec<String> = Vec::with_capacity(lines.len() + 1);
    let mut idx = 0usize;
    while idx < lines.len() {
        if lines[idx] == "  bottle do" {
            let prev_blank = out.last().is_some_and(String::is_empty);
            idx = skip_bottle_block(&lines, idx, prev_blank)?;
        } else {
            rewrite_line(lines[idx], &target, &mut out);
            idx += 1;
        }
    }

    let mut rendered = out.join("\n");
    if text.ends_with('\n') {
        rendered.push('\n');
    }
    Ok(rendered)
}

/// Validate `input` against the manifest and update `formula_file` in place.
/// Always enforces commit-pinned URLs and explicit `version` for `requires_version` formulae.
pub fn bump_formula_file(
    formula_file: &Path,
    input: &BumpInput<'_>,
) -> Result<ManifestEntry, Error> {
    let version = parse_semver(input.version.trim())?;
    let version_str = version.to_string();
    let url = input.url.trim();
    let sha256 = validate_sha256(input.sha256)?;
    let entry = lookup(input.formula.trim())?;
    entry.validate_bump_url(&version_str, url)?;

    let text = py::read_text(formula_file)?;
    let explicit_version = entry.requires_version.then_some(version_str.as_str());
    let updated = rewrite_formula(&text, url, &sha256, explicit_version)?;
    fs::write(formula_file, updated)
        .map_err(|error| py::io_error(&error, &formula_file.display().to_string()))?;
    Ok(entry)
}

/// Dry-run validation of all 8 manifest entries against `Formula/*.rb` in `formula_dir`.
pub fn validate_manifest_dir(formula_dir: &Path) -> Result<Vec<ManifestEntry>, Error> {
    let mut validated = Vec::with_capacity(MANIFEST.len());
    for entry in MANIFEST {
        let path = formula_dir.join(format!("{}.rb", entry.formula));
        let source = path.display().to_string();
        let text = py::read_text(&path)?;
        if let Some(reason) = bottles::non_bottleable_reason(entry.formula, &text) {
            return Err(Error::Failed(format!(
                "{}: manifest entry is non-bottleable: {reason}",
                entry.formula
            )));
        }
        let parsed = formula_parse::parse_text(entry.formula, &text, &source)?;
        let version = parse_semver(&parsed.version)?;
        let (url, _) = extract_top_level_source(&text, &source)?;
        entry.validate_existing_url(&version.to_string(), &url)?;
        validated.push(entry);
    }
    Ok(validated)
}
