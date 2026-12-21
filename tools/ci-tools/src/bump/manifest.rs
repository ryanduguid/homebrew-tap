//! Explicit formula-to-upstream-release manifest and URL validation.

use super::is_hex;
use crate::Error;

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

/// Deterministic ordered manifest covering the Rust CLI formulae (excludes `aus-accounting-mcp`).
pub const MANIFEST: [ManifestEntry; 9] = [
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
        formula: "aasb-corpus",
        repo: "ryanduguid/aasb-corpus",
        tag_prefix: "v",
        asset_template: "aasb-corpus-{version}.tar.gz",
        generated_archive: false,
        requires_version: false,
        coupled: false,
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

impl ManifestEntry {
    pub fn tag_for(&self, version: &str) -> String {
        format!("{}{version}", self.tag_prefix)
    }

    pub fn asset_name(&self, version: &str) -> Option<String> {
        (!self.generated_archive).then(|| self.asset_template.replace("{version}", version))
    }

    pub fn expected_release_url(&self, version: &str) -> Option<String> {
        let asset = self.asset_name(version)?;
        Some(format!(
            "https://github.com/{}/releases/download/{}/{asset}",
            self.repo,
            self.tag_for(version)
        ))
    }

    pub(crate) fn is_commit_archive_url(&self, url: &str) -> bool {
        let prefix = format!("https://github.com/{}/archive/", self.repo);
        url.strip_prefix(&prefix)
            .and_then(|rest| rest.strip_suffix(".tar.gz"))
            .is_some_and(|sha| is_hex(sha, 40))
    }

    /// Validate a new bump `url`: uploaded assets must match the release asset URL;
    /// generated archives (`ozzit`) must be commit-pinned.
    pub fn validate_bump_url(&self, version: &str, url: &str) -> Result<(), Error> {
        if let Some(expected) = self.expected_release_url(version) {
            if url == expected {
                return Ok(());
            }
            return Err(Error::Failed(format!(
                "{}: url '{url}' does not match expected upstream asset url '{expected}'",
                self.formula
            )));
        }
        if self.is_commit_archive_url(url) {
            return Ok(());
        }
        Err(Error::Failed(format!(
            "{}: url '{url}' must be a commit-pinned archive url for {}",
            self.formula, self.repo
        )))
    }

    /// Validate an existing formula's `url` (also permits legacy tag archive URLs before first bump).
    pub fn validate_existing_url(&self, version: &str, url: &str) -> Result<(), Error> {
        if self.validate_bump_url(version, url).is_ok() {
            return Ok(());
        }
        let tag_url = format!(
            "https://github.com/{}/archive/refs/tags/{}.tar.gz",
            self.repo,
            self.tag_for(version)
        );
        if self.generated_archive && url == tag_url {
            return Ok(());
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
