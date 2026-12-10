//! Explicit formula-to-upstream-release manifest, semver parsing and release selection.

mod formula;
mod manifest;

pub use self::formula::{
    BumpInput, bump_formula_file, extract_top_level_source, rewrite_formula, validate_manifest_dir,
};
pub use self::manifest::{MANIFEST, ManifestEntry, format_manifest_tsv, lookup};

use crate::{Error, formula as formula_parse};
use serde_json::Value;
use std::fmt;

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
    VerifySameVersionArchive {
        entry: ManifestEntry,
        version: SemVer,
        tag: String,
        recorded_url: String,
        recorded_sha256: String,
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

pub(crate) fn is_hex(raw: &str, len: usize) -> bool {
    raw.len() == len
        && raw
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

fn parse_semver_part(part: Option<&str>, raw: &str) -> Result<u64, Error> {
    let part = part.ok_or_else(|| Error::Failed(format!("invalid semver: '{raw}'")))?;
    let bad_zero = part.len() > 1 && part.starts_with('0');
    if part.is_empty() || bad_zero || !part.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(Error::Failed(format!("invalid semver: '{raw}'")));
    }
    part.parse::<u64>()
        .map_err(|_| Error::Failed(format!("invalid semver: '{raw}'")))
}

/// Parse strict `MAJOR.MINOR.PATCH` without leading zeroes, prerelease or build suffixes.
pub fn parse_semver(raw: &str) -> Result<SemVer, Error> {
    let mut parts = raw.split('.');
    let major = parse_semver_part(parts.next(), raw)?;
    let minor = parse_semver_part(parts.next(), raw)?;
    let patch = parse_semver_part(parts.next(), raw)?;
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

/// Fail closed when a verified upstream digest differs from the formula's recorded digest.
pub fn verify_digest_match(
    formula_name: &str,
    tag: &str,
    recorded_sha256: &str,
    actual_sha256: &str,
) -> Result<(), Error> {
    let recorded = validate_sha256(recorded_sha256)?;
    let actual = validate_sha256(actual_sha256)?;
    if recorded != actual {
        return Err(Error::Failed(format!(
            "{formula_name}: integrity error: upstream release {tag} sha256 {actual} differs from recorded {recorded}"
        )));
    }
    Ok(())
}

fn find_single_asset<'a>(
    entry: ManifestEntry,
    expected_name: &str,
    tag: &str,
    release: &'a Value,
) -> Result<&'a Value, Error> {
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
        .filter(|asset| asset.get("name").and_then(Value::as_str) == Some(expected_name))
        .collect();
    if matching.len() != 1 {
        return Err(Error::Failed(format!(
            "{}: expected 1 asset named '{expected_name}' in release {tag}, found {}",
            entry.formula,
            matching.len()
        )));
    }
    Ok(matching[0])
}

fn extract_asset_digest(
    entry: ManifestEntry,
    expected_name: &str,
    tag: &str,
    asset: &Value,
) -> Result<String, Error> {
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
    validate_sha256(hex)
}

fn extract_release_asset(
    entry: ManifestEntry,
    version: SemVer,
    tag: &str,
    release: &Value,
) -> Result<(String, String, String), Error> {
    let version_str = version.to_string();
    let expected_name = entry.asset_name(&version_str).expect("asset entry");
    let expected_url = entry.expected_release_url(&version_str).expect("asset url");
    let asset = find_single_asset(entry, &expected_name, tag, release)?;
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
    let sha256 = extract_asset_digest(entry, &expected_name, tag, asset)?;
    Ok((expected_name, expected_url, sha256))
}

fn parse_stable_release(release: &Value, tag_prefix: &str) -> Option<(SemVer, String)> {
    let is_draft = release.get("draft").and_then(Value::as_bool) == Some(true);
    let is_pre = release.get("prerelease").and_then(Value::as_bool) == Some(true);
    if is_draft || is_pre {
        return None;
    }
    let tag = release.get("tag_name").and_then(Value::as_str)?;
    let ver = parse_semver(tag.strip_prefix(tag_prefix)?).ok()?;
    Some((ver, tag.to_owned()))
}

fn find_latest_stable(
    entry: ManifestEntry,
    items: &[Value],
) -> Result<(SemVer, String, &Value), Error> {
    items
        .iter()
        .filter_map(|release| {
            let (ver, tag) = parse_stable_release(release, entry.tag_prefix)?;
            Some((ver, tag, release))
        })
        .max_by_key(|(ver, _, _)| *ver)
        .ok_or_else(|| {
            Error::Failed(format!(
                "{}: no matching stable release found in {}",
                entry.formula, entry.repo
            ))
        })
}

fn require_immutable(entry: ManifestEntry, tag: &str, release: &Value) -> Result<(), Error> {
    if release.get("immutable").and_then(Value::as_bool) != Some(true) {
        return Err(Error::Failed(format!(
            "{}: release {tag} must be immutable for generated archive handling",
            entry.formula
        )));
    }
    Ok(())
}

fn same_version_decision(
    entry: ManifestEntry,
    recorded_source: (&str, &str),
    matched: (SemVer, String, &Value),
) -> Result<ReleaseDecision, Error> {
    let (best_ver, best_tag, best_release) = matched;
    if entry.generated_archive {
        require_immutable(entry, &best_tag, best_release)?;
        return Ok(ReleaseDecision::VerifySameVersionArchive {
            entry,
            version: best_ver,
            tag: best_tag,
            recorded_url: recorded_source.0.to_owned(),
            recorded_sha256: recorded_source.1.to_owned(),
        });
    }
    let (_, _, asset_sha256) = extract_release_asset(entry, best_ver, &best_tag, best_release)?;
    verify_digest_match(entry.formula, &best_tag, recorded_source.1, &asset_sha256)?;
    Ok(ReleaseDecision::UpToDate {
        current: best_ver,
        latest: best_ver,
    })
}

fn build_update_decision(
    entry: ManifestEntry,
    version: SemVer,
    tag: String,
    release: &Value,
) -> Result<ReleaseDecision, Error> {
    if entry.generated_archive {
        require_immutable(entry, &tag, release)?;
        return Ok(ReleaseDecision::UpdateGeneratedArchive {
            entry,
            version,
            tag,
        });
    }
    let (asset_name, url, sha256) = extract_release_asset(entry, version, &tag, release)?;
    Ok(ReleaseDecision::UpdateAsset {
        entry,
        version,
        tag,
        asset_name,
        url,
        sha256,
    })
}

/// Select the highest valid stable release for `formula_name` from a GitHub releases JSON array.
pub fn select_release(
    formula_name: &str,
    formula_text: &str,
    formula_source: &str,
    releases_json: &str,
) -> Result<ReleaseDecision, Error> {
    let entry = lookup(formula_name)?;
    let parsed = formula_parse::parse_text(formula_name, formula_text, formula_source)?;
    let current = parse_semver(&parsed.version)?;
    let (recorded_url, recorded_sha256) = extract_top_level_source(formula_text, formula_source)?;

    let releases: Value = serde_json::from_str(releases_json).map_err(|error| {
        Error::Failed(format!("{formula_name}: invalid releases JSON: {error}"))
    })?;
    let items = releases
        .as_array()
        .ok_or_else(|| Error::Failed(format!("{formula_name}: releases JSON must be an array")))?;
    let matched = find_latest_stable(entry, items)?;

    match matched.0.cmp(&current) {
        std::cmp::Ordering::Less => Ok(ReleaseDecision::UpToDate {
            current,
            latest: matched.0,
        }),
        std::cmp::Ordering::Equal => {
            same_version_decision(entry, (&recorded_url, &recorded_sha256), matched)
        }
        std::cmp::Ordering::Greater => {
            build_update_decision(entry, matched.0, matched.1, matched.2)
        }
    }
}

/// Format `ReleaseDecision` as `KEY=VALUE` lines for workflow consumption.
pub fn decision_outputs(decision: &ReleaseDecision) -> String {
    match decision {
        ReleaseDecision::UpToDate { current, latest } => {
            format!("status=up_to_date\ncurrent={current}\nlatest={latest}\n")
        }
        ReleaseDecision::VerifySameVersionArchive {
            entry,
            version,
            tag,
            recorded_url,
            recorded_sha256,
        } => format!(
            "status=verify_same_version\nversion={version}\ntag={tag}\nrepo={}\nrecorded_url={recorded_url}\nrecorded_sha256={recorded_sha256}\ngenerated_archive=true\nimmutable=true\n",
            entry.repo
        ),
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
