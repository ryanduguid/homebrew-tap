//! Explicit formula-to-upstream-release manifest, semver selection and formula rewriting.

use crate::{Error, bottles, formula, py};
use serde_json::Value;
use std::{fmt, fs, path::Path};

/// One Rust CLI formula's upstream release mapping.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ManifestEntry {
    pub formula: &'static str,
    pub repo: &'static str,
    pub tag_prefix: &'static str,
    /// Asset filename template with `{version}`, or `""` for GitHub-generated archives.
    pub asset_template: &'static str,
    pub generated_archive: bool,
    pub requires_version: bool,
    pub coupled: bool,
}

/// Deterministic ordered manifest covering all 8 Rust CLI formulae (excludes `aus-accounting-mcp`).
pub const MANIFEST: [ManifestEntry; 8] = [
    ManifestEntry {
        formula: "australian-tax-calculators",
        repo: "ryanduguid/australian-accounting",
        tag_prefix: "australian-tax-calculators/v",
        asset_template: "australian-tax-calculators-{version}.tar.gz",
        generated_archive: false,
        requires_version: false,
        coupled: true,
    },
    ManifestEntry {
        formula: "monthly-close-control-plane",
        repo: "ryanduguid/accounting-review-pipeline",
        tag_prefix: "monthly-close-control-plane/v",
        asset_template: "monthly-close-control-plane-{version}.tar.gz",
        generated_archive: false,
        requires_version: false,
        coupled: false,
    },
    ManifestEntry {
        formula: "ozzit",
        repo: "ryanduguid/Ozzit",
        tag_prefix: "v",
        asset_template: "",
        generated_archive: true,
        requires_version: true,
        coupled: false,
    },
    ManifestEntry {
        formula: "release-policy",
        repo: "ryanduguid/release-policy",
        tag_prefix: "v",
        asset_template: "release-policy-{version}.tar.gz",
        generated_archive: false,
        requires_version: false,
        coupled: false,
    },
    ManifestEntry {
        formula: "review-ready-gate",
        repo: "ryanduguid/accounting-review-pipeline",
        tag_prefix: "review-ready-gate/v",
        asset_template: "review-ready-gate-{version}.tar.gz",
        generated_archive: false,
        requires_version: false,
        coupled: false,
    },
    ManifestEntry {
        formula: "solomons-sword",
        repo: "ryanduguid/australian-accounting",
        tag_prefix: "solomons-sword/v",
        asset_template: "solomons-sword-{version}.tar.gz",
        generated_archive: false,
        requires_version: false,
        coupled: false,
    },
    ManifestEntry {
        formula: "tax-radar-au",
        repo: "ryanduguid/PaulGoodman",
        tag_prefix: "v",
        asset_template: "au-tax-legislation-corpus-builder-{version}.tar.gz",
        generated_archive: false,
        requires_version: false,
        coupled: false,
    },
    ManifestEntry {
        formula: "the-exchequer-tally",
        repo: "ryanduguid/australian-accounting",
        tag_prefix: "the-exchequer-tally/v",
        asset_template: "the-exchequer-tally-{version}.tar.gz",
        generated_archive: false,
        requires_version: false,
        coupled: false,
    },
];

/// Strict stable `MAJOR.MINOR.PATCH` semantic version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

impl fmt::Display for SemVer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// Outcome of comparing upstream releases against a formula's recorded state.
#[derive(Debug, PartialEq, Eq)]
pub enum ReleaseDecision {
    UpToDate {
        current: SemVer,
        latest: SemVer,
    },
    UpdateAsset {
        entry: ManifestEntry,
        version: SemVer,
        tag: String,
        asset_name: String,
        url: String,
        sha256: String,
    },
    UpdateGeneratedArchive {
        entry: ManifestEntry,
        version: SemVer,
        tag: String,
    },
}

impl ManifestEntry {
    pub fn tag_for(&self, version: &str) -> String {
        format!("{}{version}", self.tag_prefix)
    }

    pub fn asset_name(&self, version: &str) -> Option<String> {
        if self.generated_archive {
            None
        } else {
            Some(self.asset_template.replace("{version}", version))
        }
    }

    pub fn expected_release_url(&self, version: &str) -> Option<String> {
        let asset = self.asset_name(version)?;
        Some(format!(
            "https://github.com/{}/releases/download/{}/{asset}",
            self.repo,
            self.tag_for(version)
        ))
    }

    /// Validate `url` against this formula's upstream repository and URL shape.
    /// Returns `Ok(true)` when `url` is a commit-pinned archive URL.
    pub fn validate_url(&self, version: &str, url: &str) -> Result<bool, Error> {
        if let Some(expected) = self.expected_release_url(version) {
            if url == expected {
                return Ok(false);
            }
            return Err(Error::Failed(format!(
                "{}: url '{url}' does not match expected upstream asset url '{expected}'",
                self.formula
            )));
        }

        let commit_prefix = format!("https://github.com/{}/archive/", self.repo);
        if let Some(rest) = url.strip_prefix(&commit_prefix)
            && let Some(commit_sha) = rest.strip_suffix(".tar.gz")
            && is_hex(commit_sha, 40)
        {
            return Ok(true);
        }

        let tag_url = format!(
            "https://github.com/{}/archive/refs/tags/{}.tar.gz",
            self.repo,
            self.tag_for(version)
        );
        if url == tag_url {
            return Ok(false);
        }

        Err(Error::Failed(format!(
            "{}: url '{url}' does not match expected archive url for {}",
            self.formula, self.repo
        )))
    }
}

/// Look up a formula in the explicit bump manifest.
pub fn lookup(name: &str) -> Result<ManifestEntry, Error> {
    MANIFEST
        .iter()
        .copied()
        .find(|entry| entry.formula == name)
        .ok_or_else(|| Error::Failed(format!("formula '{name}' is not in the bump manifest")))
}

fn is_hex(raw: &str, len: usize) -> bool {
    raw.len() == len
        && raw
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// Parse strict `MAJOR.MINOR.PATCH` without leading zeroes, prerelease or build suffixes.
pub fn parse_semver(raw: &str) -> Result<SemVer, Error> {
    let mut parts = raw.split('.');
    let parse_part = |part: Option<&str>| -> Result<u64, Error> {
        let part = part.ok_or_else(|| Error::Failed(format!("invalid semver: '{raw}'")))?;
        if part.is_empty()
            || !part.bytes().all(|byte| byte.is_ascii_digit())
            || (part.len() > 1 && part.starts_with('0'))
        {
            return Err(Error::Failed(format!("invalid semver: '{raw}'")));
        }
        part.parse::<u64>()
            .map_err(|_| Error::Failed(format!("invalid semver: '{raw}'")))
    };
    let major = parse_part(parts.next())?;
    let minor = parse_part(parts.next())?;
    let patch = parse_part(parts.next())?;
    if parts.next().is_some() {
        return Err(Error::Failed(format!("invalid semver: '{raw}'")));
    }
    Ok(SemVer {
        major,
        minor,
        patch,
    })
}

/// Normalise and validate a 64-hex SHA-256 digest.
pub fn validate_sha256(raw: &str) -> Result<String, Error> {
    let lower = raw.trim().to_ascii_lowercase();
    if !is_hex(&lower, 64) {
        return Err(Error::Failed(format!("invalid sha256: '{raw}'")));
    }
    Ok(lower)
}

fn parse_top_level_quoted<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let rest = line
        .strip_prefix("  ")?
        .strip_prefix(key)?
        .strip_prefix(" \"")?;
    let value = rest.strip_suffix('"')?;
    if value.contains('"') {
        return None;
    }
    Some(value)
}

/// Extract the single top-level stable `url` and `sha256` from a formula's Ruby text.
pub fn extract_top_level_source(text: &str, source: &str) -> Result<(String, String), Error> {
    let mut urls = Vec::new();
    let mut shas = Vec::new();
    for line in text.lines() {
        if let Some(url) = parse_top_level_quoted(line, "url") {
            urls.push(url.to_owned());
        } else if let Some(sha) = parse_top_level_quoted(line, "sha256")
            && is_hex(sha, 64)
        {
            shas.push(sha.to_owned());
        }
    }
    if urls.len() != 1 || shas.len() != 1 {
        return Err(Error::Failed(format!(
            "{source}: expected 1 top-level url and 1 top-level sha256, got {} and {}",
            urls.len(),
            shas.len()
        )));
    }
    Ok((urls.remove(0), shas.remove(0)))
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
    let had_trailing_newline = text.ends_with('\n');
    let lines: Vec<&str> = text.lines().collect();

    let mut url_count = 0usize;
    let mut sha_count = 0usize;
    let mut version_count = 0usize;
    for &line in &lines {
        if parse_top_level_quoted(line, "url").is_some() {
            url_count += 1;
        } else if let Some(existing) = parse_top_level_quoted(line, "sha256")
            && is_hex(existing, 64)
        {
            sha_count += 1;
        } else if parse_top_level_quoted(line, "version").is_some() {
            version_count += 1;
        }
    }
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

    let mut out: Vec<String> = Vec::with_capacity(lines.len() + 1);
    let mut idx = 0usize;
    while idx < lines.len() {
        let line = lines[idx];
        if line == "  bottle do" {
            let mut closed = false;
            idx += 1;
            while idx < lines.len() {
                if lines[idx] == "  end" {
                    closed = true;
                    idx += 1;
                    break;
                }
                idx += 1;
            }
            if !closed {
                return Err(Error::Failed("unclosed bottle do block".into()));
            }
            if idx < lines.len()
                && lines[idx].is_empty()
                && out.last().is_some_and(String::is_empty)
            {
                idx += 1;
            }
            continue;
        }

        if parse_top_level_quoted(line, "url").is_some() {
            out.push(format!("  url \"{new_url}\""));
            if let Some(ver) = explicit_version
                && version_count == 0
            {
                out.push(format!("  version \"{ver}\""));
            }
        } else if let Some(existing) = parse_top_level_quoted(line, "sha256")
            && is_hex(existing, 64)
        {
            out.push(format!("  sha256 \"{sha}\""));
        } else if parse_top_level_quoted(line, "version").is_some() {
            if let Some(ver) = explicit_version {
                out.push(format!("  version \"{ver}\""));
            } else {
                out.push(line.to_owned());
            }
        } else {
            out.push(line.to_owned());
        }
        idx += 1;
    }

    let mut rendered = out.join("\n");
    if had_trailing_newline {
        rendered.push('\n');
    }
    Ok(rendered)
}

/// Validate inputs against the manifest and update `formula_file` in place.
pub fn bump_formula_file(
    formula_name: &str,
    formula_file: &Path,
    version_raw: &str,
    url_raw: &str,
    sha256_raw: &str,
) -> Result<ManifestEntry, Error> {
    let formula_name = formula_name.trim();
    let version = parse_semver(version_raw.trim())?;
    let version_str = version.to_string();
    let url = url_raw.trim();
    let sha256 = validate_sha256(sha256_raw)?;
    let entry = lookup(formula_name)?;
    let is_commit_pinned = entry.validate_url(&version_str, url)?;

    let text = py::read_text(formula_file)?;
    let explicit_version = if entry.requires_version && is_commit_pinned {
        Some(version_str.as_str())
    } else {
        None
    };
    let updated = rewrite_formula(&text, url, &sha256, explicit_version)?;
    fs::write(formula_file, updated)
        .map_err(|error| py::io_error(&error, &formula_file.display().to_string()))?;
    Ok(entry)
}

fn extract_release_asset(
    entry: ManifestEntry,
    version: SemVer,
    tag: &str,
    release: &Value,
) -> Result<(String, String, String), Error> {
    let version_str = version.to_string();
    let expected_name = entry
        .asset_name(&version_str)
        .expect("uploaded asset entry has asset name");
    let expected_url = entry
        .expected_release_url(&version_str)
        .expect("uploaded asset entry has release url");
    let assets = release
        .get("assets")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            Error::Failed(format!(
                "{}: release {tag} has no assets array",
                entry.formula
            ))
        })?;
    let matching: Vec<&Value> = assets
        .iter()
        .filter(|asset| asset.get("name").and_then(Value::as_str) == Some(expected_name.as_str()))
        .collect();
    if matching.len() != 1 {
        return Err(Error::Failed(format!(
            "{}: expected 1 asset named '{expected_name}' in release {tag}, found {}",
            entry.formula,
            matching.len()
        )));
    }
    let asset = matching[0];
    let download_url = asset
        .get("browser_download_url")
        .and_then(Value::as_str)
        .ok_or_else(|| {
            Error::Failed(format!(
                "{}: asset '{expected_name}' in release {tag} missing browser_download_url",
                entry.formula
            ))
        })?;
    if download_url != expected_url {
        return Err(Error::Failed(format!(
            "{}: asset download url '{download_url}' does not match expected '{expected_url}'",
            entry.formula
        )));
    }
    let digest = asset.get("digest").and_then(Value::as_str).ok_or_else(|| {
        Error::Failed(format!(
            "{}: asset '{expected_name}' in release {tag} missing sha256 digest",
            entry.formula
        ))
    })?;
    let hex = digest.strip_prefix("sha256:").ok_or_else(|| {
        Error::Failed(format!(
            "{}: asset '{expected_name}' digest '{digest}' must start with sha256:",
            entry.formula
        ))
    })?;
    let sha256 = validate_sha256(hex)?;
    Ok((expected_name, expected_url, sha256))
}

/// Select the highest valid stable release for `formula_name` from a GitHub releases JSON array.
pub fn select_release(
    formula_name: &str,
    formula_text: &str,
    formula_source: &str,
    releases_json: &str,
) -> Result<ReleaseDecision, Error> {
    let entry = lookup(formula_name)?;
    let parsed = formula::parse_text(formula_name, formula_text, formula_source)?;
    let current = parse_semver(&parsed.version)?;
    let (_, current_sha256) = extract_top_level_source(formula_text, formula_source)?;

    let releases: Value = serde_json::from_str(releases_json).map_err(|error| {
        Error::Failed(format!("{formula_name}: invalid releases JSON: {error}"))
    })?;
    let items = releases
        .as_array()
        .ok_or_else(|| Error::Failed(format!("{formula_name}: releases JSON must be an array")))?;

    let mut best: Option<(SemVer, String, &Value)> = None;
    for release in items {
        if release.get("draft").and_then(Value::as_bool) == Some(true)
            || release.get("prerelease").and_then(Value::as_bool) == Some(true)
        {
            continue;
        }
        let Some(tag) = release.get("tag_name").and_then(Value::as_str) else {
            continue;
        };
        let Some(ver_raw) = tag.strip_prefix(entry.tag_prefix) else {
            continue;
        };
        let Ok(ver) = parse_semver(ver_raw) else {
            continue;
        };
        if best.as_ref().is_none_or(|(best_ver, _, _)| ver > *best_ver) {
            best = Some((ver, tag.to_owned(), release));
        }
    }

    let (best_ver, best_tag, best_release) = best.ok_or_else(|| {
        Error::Failed(format!(
            "{formula_name}: no matching stable release found in {}",
            entry.repo
        ))
    })?;

    if best_ver < current {
        return Ok(ReleaseDecision::UpToDate {
            current,
            latest: best_ver,
        });
    }

    if best_ver == current {
        if !entry.generated_archive {
            let (_, _, asset_sha256) =
                extract_release_asset(entry, best_ver, &best_tag, best_release)?;
            if asset_sha256 != current_sha256 {
                return Err(Error::Failed(format!(
                    "{formula_name}: integrity error: upstream release {best_tag} sha256 {asset_sha256} differs from recorded {current_sha256} for version {current}"
                )));
            }
        }
        return Ok(ReleaseDecision::UpToDate {
            current,
            latest: best_ver,
        });
    }

    if entry.generated_archive {
        if best_release.get("immutable").and_then(Value::as_bool) != Some(true) {
            return Err(Error::Failed(format!(
                "{formula_name}: release {best_tag} must be immutable for generated archive handling"
            )));
        }
        return Ok(ReleaseDecision::UpdateGeneratedArchive {
            entry,
            version: best_ver,
            tag: best_tag,
        });
    }

    let (asset_name, url, sha256) =
        extract_release_asset(entry, best_ver, &best_tag, best_release)?;
    Ok(ReleaseDecision::UpdateAsset {
        entry,
        version: best_ver,
        tag: best_tag,
        asset_name,
        url,
        sha256,
    })
}

/// Format `ReleaseDecision` as `KEY=VALUE` lines for workflow consumption.
pub fn decision_outputs(decision: &ReleaseDecision) -> String {
    match decision {
        ReleaseDecision::UpToDate { current, latest } => {
            format!("status=up_to_date\ncurrent={current}\nlatest={latest}\n")
        }
        ReleaseDecision::UpdateAsset {
            entry,
            version,
            tag,
            asset_name,
            url,
            sha256,
        } => format!(
            "status=update\nversion={version}\ntag={tag}\nrepo={}\nasset_name={asset_name}\nurl={url}\nsha256={sha256}\ngenerated_archive=false\ncoupled={}\ndigest_source=github-release-asset-digest\n",
            entry.repo, entry.coupled
        ),
        ReleaseDecision::UpdateGeneratedArchive {
            entry,
            version,
            tag,
        } => format!(
            "status=update\nversion={version}\ntag={tag}\nrepo={}\ngenerated_archive=true\ncoupled={}\nimmutable=true\n",
            entry.repo, entry.coupled
        ),
    }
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
        let parsed = formula::parse_text(entry.formula, &text, &source)?;
        let version = parse_semver(&parsed.version)?;
        let (url, _) = extract_top_level_source(&text, &source)?;
        entry.validate_url(&version.to_string(), &url)?;
        validated.push(entry);
    }
    Ok(validated)
}

/// Format the manifest as deterministic TSV lines (`formula\trepo\ttag_prefix\tgenerated_archive\tcoupled`).
pub fn format_manifest_tsv(entries: &[ManifestEntry]) -> String {
    entries
        .iter()
        .map(|entry| {
            format!(
                "{}\t{}\t{}\t{}\t{}",
                entry.formula, entry.repo, entry.tag_prefix, entry.generated_archive, entry.coupled
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}
