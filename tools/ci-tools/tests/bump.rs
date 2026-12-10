//! Manifest, semver, release-selection and formula-modification tests.

mod common;

use ci_tools::{
    Error,
    bump::{self, ReleaseDecision, SemVer},
};
use common::*;
use std::{fs, path::PathBuf};

const SHA_A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const SHA_B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const COMMIT_SHA: &str = "0123456789abcdef0123456789abcdef01234567";

fn repo_formula_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("Formula")
}

#[test]
fn dry_run_validates_all_eight_rust_formula_mappings() {
    let entries = bump::validate_manifest_dir(&repo_formula_dir()).expect("all 8 valid");
    assert_eq!(entries.len(), 8);
    assert!(
        entries
            .iter()
            .any(|e| e.formula == "australian-tax-calculators" && e.coupled)
    );
    assert!(
        entries
            .iter()
            .any(|e| e.formula == "ozzit" && e.generated_archive && e.requires_version)
    );
    assert!(!entries.iter().any(|e| e.formula == "aus-accounting-mcp"));

    let (res, stdout) = run(&["bump-manifest", "--check-dir", s(&repo_formula_dir())]);
    assert_eq!(res, Ok(()));
    assert_eq!(stdout.lines().count(), 8);
    assert!(stdout.contains("australian-tax-calculators\tryanduguid/australian-accounting\taustralian-tax-calculators/v\tfalse\ttrue"));
    assert!(stdout.contains("ozzit\tryanduguid/Ozzit\tv\ttrue\tfalse"));

    let (res_plain, stdout_plain) = run(&["bump-manifest"]);
    assert_eq!(res_plain, Ok(()));
    assert_eq!(stdout_plain, stdout);
}

#[test]
fn manifest_validation_rejects_python_formula_and_bad_urls() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let fdir = tmp.path().join("Formula");
    fs::create_dir(&fdir).expect("mkdir");
    fs::write(
        fdir.join("australian-tax-calculators.rb"),
        "class AustralianTaxCalculators < Formula\n  include Language::Python::Virtualenv\nend\n",
    )
    .expect("write");
    let err = bump::validate_manifest_dir(&fdir).expect_err("rejects virtualenv");
    assert!(
        matches!(&err, Error::Failed(msg) if msg.contains("non-bottleable")),
        "{err:?}"
    );

    assert!(bump::lookup("aus-accounting-mcp").is_err());

    let atc = bump::lookup("australian-tax-calculators").expect("atc");
    assert_eq!(
        atc.validate_url(
            "2.1.0",
            "https://github.com/ryanduguid/australian-accounting/releases/download/australian-tax-calculators/v2.1.0/australian-tax-calculators-2.1.0.tar.gz"
        ),
        Ok(false)
    );
    assert!(
        atc.validate_url(
            "2.1.0",
            "https://github.com/ryanduguid/other-repo/releases/download/v2.1.0/australian-tax-calculators-2.1.0.tar.gz"
        )
        .is_err()
    );

    let ozzit = bump::lookup("ozzit").expect("ozzit");
    assert_eq!(
        ozzit.validate_url(
            "3.13.0",
            &format!("https://github.com/ryanduguid/Ozzit/archive/{COMMIT_SHA}.tar.gz")
        ),
        Ok(true)
    );
    assert_eq!(
        ozzit.validate_url(
            "3.13.0",
            "https://github.com/ryanduguid/Ozzit/archive/refs/tags/v3.13.0.tar.gz"
        ),
        Ok(false)
    );
    assert!(
        ozzit
            .validate_url(
                "3.13.0",
                "https://github.com/ryanduguid/Ozzit/archive/refs/tags/v3.12.0.tar.gz"
            )
            .is_err()
    );
}

#[test]
fn semver_and_sha256_validation() {
    assert_eq!(
        bump::parse_semver("0.12.0"),
        Ok(SemVer {
            major: 0,
            minor: 12,
            patch: 0
        })
    );
    assert!(bump::parse_semver("1.2.3").unwrap() > bump::parse_semver("1.2.2").unwrap());
    assert!(bump::parse_semver("1.10.0").unwrap() > bump::parse_semver("1.2.9").unwrap());

    for bad in [
        "",
        "1.2",
        "1.2.3.4",
        "v1.2.3",
        "01.2.3",
        "1.02.3",
        "1.2.3-rc.1",
        "1.2.3+build",
        "1.2.a",
        "999999999999999999999999999999.0.0",
    ] {
        assert!(bump::parse_semver(bad).is_err(), "should reject {bad:?}");
    }

    assert_eq!(
        bump::validate_sha256(&SHA_A.to_uppercase()),
        Ok(SHA_A.into())
    );
    assert!(bump::validate_sha256("short").is_err());
    assert!(bump::validate_sha256(&"g".repeat(64)).is_err());
}

#[test]
fn rewrite_formula_updates_url_sha_version_and_strips_bottle_block() {
    let sample = format!(
        concat!(
            "class Ozzit < Formula\n",
            "  desc \"Demo\"\n",
            "  url \"https://github.com/ryanduguid/Ozzit/archive/refs/tags/v3.12.0.tar.gz\"\n",
            "  sha256 \"{sha}\"\n",
            "  license \"Apache-2.0\"\n",
            "\n",
            "  bottle do\n",
            "    root_url \"https://example.invalid\"\n",
            "    sha256 cellar: :any, arm64_linux: \"{sha}\"\n",
            "  end\n",
            "\n",
            "  resource \"keep-me\" do\n",
            "    url \"https://files.pythonhosted.org/keep.tar.gz\"\n",
            "    sha256 \"{sha}\"\n",
            "  end\n",
            "end\n",
        ),
        sha = SHA_A
    );
    let commit_url = format!("https://github.com/ryanduguid/Ozzit/archive/{COMMIT_SHA}.tar.gz");
    let rewritten =
        bump::rewrite_formula(&sample, &commit_url, SHA_B, Some("3.13.0")).expect("rewrites");

    assert!(rewritten.contains(&format!(
        "  url \"{commit_url}\"\n  version \"3.13.0\"\n  sha256 \"{SHA_B}\"\n"
    )));
    assert!(!rewritten.contains("bottle do"));
    assert!(!rewritten.contains("\n\n\n"));
    // Indented resource block is completely untouched.
    assert!(rewritten.contains(&format!(
        "  resource \"keep-me\" do\n    url \"https://files.pythonhosted.org/keep.tar.gz\"\n    sha256 \"{SHA_A}\"\n  end\n"
    )));

    // Updating an already-present version line replaces it in place.
    let updated_again = bump::rewrite_formula(&rewritten, &commit_url, SHA_A, Some("3.14.0"))
        .expect("rewrites version in place");
    assert!(updated_again.contains("  version \"3.14.0\"\n"));
    assert!(!updated_again.contains("3.13.0"));

    // Leaving explicit_version as None preserves an existing version line.
    let preserved =
        bump::rewrite_formula(&updated_again, &commit_url, SHA_B, None).expect("preserves version");
    assert!(preserved.contains("  version \"3.14.0\"\n"));

    // No trailing newline preserved.
    let no_nl = format!("class X < Formula\n  url \"https://a\"\n  sha256 \"{SHA_A}\"\nend");
    let out_no_nl = bump::rewrite_formula(&no_nl, "https://b", SHA_B, None).expect("no nl");
    assert!(!out_no_nl.ends_with('\n'));
}

#[test]
fn rewrite_formula_fails_closed_on_unexpected_layouts() {
    let missing_url = format!("class X < Formula\n  sha256 \"{SHA_A}\"\nend\n");
    assert!(bump::rewrite_formula(&missing_url, "https://b", SHA_B, None).is_err());

    let two_urls = format!(
        "class X < Formula\n  url \"https://a\"\n  url \"https://b\"\n  sha256 \"{SHA_A}\"\nend\n"
    );
    assert!(bump::rewrite_formula(&two_urls, "https://c", SHA_B, None).is_err());

    let two_versions = format!(
        "class X < Formula\n  url \"https://a\"\n  version \"1.0.0\"\n  version \"2.0.0\"\n  sha256 \"{SHA_A}\"\nend\n"
    );
    assert!(bump::rewrite_formula(&two_versions, "https://c", SHA_B, Some("3.0.0")).is_err());

    let unclosed_bottle = format!(
        "class X < Formula\n  url \"https://a\"\n  sha256 \"{SHA_A}\"\n  bottle do\n    sha256 \"{SHA_A}\"\n"
    );
    assert!(bump::rewrite_formula(&unclosed_bottle, "https://c", SHA_B, None).is_err());

    let embedded_quote =
        format!("class X < Formula\n  url \"https://a\"\"b\"\n  sha256 \"{SHA_A}\"\nend\n");
    assert!(bump::rewrite_formula(&embedded_quote, "https://c", SHA_B, None).is_err());
    assert!(bump::extract_top_level_source(&missing_url, "x.rb").is_err());
}

#[test]
fn select_release_filters_monorepo_tags_and_enforces_integrity() {
    let formula_text = format!(
        concat!(
            "class AustralianTaxCalculators < Formula\n",
            "  url \"https://github.com/ryanduguid/australian-accounting/releases/download/australian-tax-calculators/v2.0.0/australian-tax-calculators-2.0.0.tar.gz\"\n",
            "  sha256 \"{sha}\"\n",
            "end\n",
        ),
        sha = SHA_A
    );

    // Monorepo releases: other product, draft, prerelease, malformed tag, older, and newer.
    let releases = format!(
        r#"[
            {{"tag_name": "solomons-sword/v9.9.9", "draft": false, "prerelease": false, "assets": []}},
            {{"tag_name": "australian-tax-calculators/v3.0.0", "draft": true, "prerelease": false, "assets": []}},
            {{"tag_name": "australian-tax-calculators/v3.0.0", "draft": false, "prerelease": true, "assets": []}},
            {{"tag_name": "australian-tax-calculators/v2.2.0-rc.1", "draft": false, "prerelease": false, "assets": []}},
            {{"draft": false, "prerelease": false, "assets": []}},
            {{"tag_name": "australian-tax-calculators/v1.9.0", "draft": false, "prerelease": false, "assets": []}},
            {{
                "tag_name": "australian-tax-calculators/v2.1.0",
                "draft": false,
                "prerelease": false,
                "assets": [
                    {{
                        "name": "australian-tax-calculators-2.1.0.tar.gz",
                        "browser_download_url": "https://github.com/ryanduguid/australian-accounting/releases/download/australian-tax-calculators/v2.1.0/australian-tax-calculators-2.1.0.tar.gz",
                        "digest": "sha256:{SHA_B}"
                    }}
                ]
            }},
            {{"tag_name": "australian-tax-calculators/v1.8.0", "draft": false, "prerelease": false, "assets": []}}
        ]"#
    );
    let decision = bump::select_release(
        "australian-tax-calculators",
        &formula_text,
        "Formula/australian-tax-calculators.rb",
        &releases,
    )
    .expect("selects 2.1.0");
    assert_eq!(
        decision,
        ReleaseDecision::UpdateAsset {
            entry: bump::lookup("australian-tax-calculators").unwrap(),
            version: SemVer {
                major: 2,
                minor: 1,
                patch: 0
            },
            tag: "australian-tax-calculators/v2.1.0".into(),
            asset_name: "australian-tax-calculators-2.1.0.tar.gz".into(),
            url: "https://github.com/ryanduguid/australian-accounting/releases/download/australian-tax-calculators/v2.1.0/australian-tax-calculators-2.1.0.tar.gz".into(),
            sha256: SHA_B.into(),
        }
    );
    let out = bump::decision_outputs(&decision);
    assert!(out.contains("status=update\n"));
    assert!(out.contains("coupled=true\n"));
    assert!(out.contains("digest_source=github-release-asset-digest\n"));

    // Same version with matching checksum -> up_to_date.
    let same_ok = format!(
        r#"[{{"tag_name": "australian-tax-calculators/v2.0.0", "draft": false, "prerelease": false, "assets": [{{"name": "australian-tax-calculators-2.0.0.tar.gz", "browser_download_url": "https://github.com/ryanduguid/australian-accounting/releases/download/australian-tax-calculators/v2.0.0/australian-tax-calculators-2.0.0.tar.gz", "digest": "sha256:{SHA_A}"}}]}}]"#
    );
    let up_to_date = bump::select_release(
        "australian-tax-calculators",
        &formula_text,
        "Formula/australian-tax-calculators.rb",
        &same_ok,
    )
    .expect("same version ok");
    assert!(matches!(up_to_date, ReleaseDecision::UpToDate { .. }));
    assert!(bump::decision_outputs(&up_to_date).contains("status=up_to_date\n"));

    // Same version with DIFFERENT checksum -> integrity incident!
    let same_tampered = format!(
        r#"[{{"tag_name": "australian-tax-calculators/v2.0.0", "draft": false, "prerelease": false, "assets": [{{"name": "australian-tax-calculators-2.0.0.tar.gz", "browser_download_url": "https://github.com/ryanduguid/australian-accounting/releases/download/australian-tax-calculators/v2.0.0/australian-tax-calculators-2.0.0.tar.gz", "digest": "sha256:{SHA_B}"}}]}}]"#
    );
    let err = bump::select_release(
        "australian-tax-calculators",
        &formula_text,
        "Formula/australian-tax-calculators.rb",
        &same_tampered,
    )
    .expect_err("must fail on same-version checksum mismatch");
    assert!(
        matches!(&err, Error::Failed(msg) if msg.contains("integrity error")),
        "{err:?}"
    );

    // Older version only -> up_to_date (never downgrade).
    let older = r#"[{"tag_name": "australian-tax-calculators/v1.9.0", "draft": false, "prerelease": false, "assets": []}]"#;
    assert!(matches!(
        bump::select_release("australian-tax-calculators", &formula_text, "f.rb", older),
        Ok(ReleaseDecision::UpToDate { .. })
    ));
}

#[test]
fn select_release_handles_ozzit_immutable_and_error_cases() {
    let ozzit_text = format!(
        "class Ozzit < Formula\n  url \"https://github.com/ryanduguid/Ozzit/archive/refs/tags/v3.12.0.tar.gz\"\n  sha256 \"{SHA_A}\"\nend\n"
    );

    // Same version for generated archive -> up_to_date.
    let same =
        r#"[{"tag_name": "v3.12.0", "draft": false, "prerelease": false, "immutable": true}]"#;
    assert!(matches!(
        bump::select_release("ozzit", &ozzit_text, "ozzit.rb", same),
        Ok(ReleaseDecision::UpToDate { .. })
    ));

    // Newer non-immutable release -> rejected!
    let mutable =
        r#"[{"tag_name": "v3.13.0", "draft": false, "prerelease": false, "immutable": false}]"#;
    let err = bump::select_release("ozzit", &ozzit_text, "ozzit.rb", mutable)
        .expect_err("mutable rejected");
    assert!(
        matches!(&err, Error::Failed(msg) if msg.contains("immutable")),
        "{err:?}"
    );

    // Newer immutable release -> UpdateGeneratedArchive.
    let immutable =
        r#"[{"tag_name": "v3.13.0", "draft": false, "prerelease": false, "immutable": true}]"#;
    let decision = bump::select_release("ozzit", &ozzit_text, "ozzit.rb", immutable)
        .expect("immutable accepted");
    assert!(matches!(
        decision,
        ReleaseDecision::UpdateGeneratedArchive { .. }
    ));
    let out = bump::decision_outputs(&decision);
    assert!(out.contains("generated_archive=true\n"));
    assert!(out.contains("immutable=true\n"));

    // Malformed JSON / non-array / empty / bad assets.
    assert!(bump::select_release("ozzit", &ozzit_text, "ozzit.rb", "not-json").is_err());
    assert!(bump::select_release("ozzit", &ozzit_text, "ozzit.rb", "{}").is_err());
    assert!(bump::select_release("ozzit", &ozzit_text, "ozzit.rb", "[]").is_err());

    let rp_text = format!(
        "class ReleasePolicy < Formula\n  url \"https://github.com/ryanduguid/release-policy/releases/download/v0.11.0/release-policy-0.11.0.tar.gz\"\n  sha256 \"{SHA_A}\"\nend\n"
    );
    for bad_rel in [
        r#"[{"tag_name": "v0.12.0", "draft": false, "prerelease": false}]"#,
        r#"[{"tag_name": "v0.12.0", "draft": false, "prerelease": false, "assets": []}]"#,
        r#"[{"tag_name": "v0.12.0", "draft": false, "prerelease": false, "assets": [{"name": "release-policy-0.12.0.tar.gz"}]}]"#,
        r#"[{"tag_name": "v0.12.0", "draft": false, "prerelease": false, "assets": [{"name": "release-policy-0.12.0.tar.gz", "browser_download_url": "https://evil.invalid/x.tar.gz"}]}]"#,
        r#"[{"tag_name": "v0.12.0", "draft": false, "prerelease": false, "assets": [{"name": "release-policy-0.12.0.tar.gz", "browser_download_url": "https://github.com/ryanduguid/release-policy/releases/download/v0.12.0/release-policy-0.12.0.tar.gz"}]}]"#,
        r#"[{"tag_name": "v0.12.0", "draft": false, "prerelease": false, "assets": [{"name": "release-policy-0.12.0.tar.gz", "browser_download_url": "https://github.com/ryanduguid/release-policy/releases/download/v0.12.0/release-policy-0.12.0.tar.gz", "digest": "md5:1234"}]}]"#,
    ] {
        assert!(
            bump::select_release("release-policy", &rp_text, "rp.rb", bad_rel).is_err(),
            "should fail for {bad_rel}"
        );
    }
}

#[test]
fn select_release_and_bump_formula_cli_round_trip() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let formula_path = tmp.path().join("ozzit.rb");
    fs::write(
        &formula_path,
        format!(
            "class Ozzit < Formula\n  url \"https://github.com/ryanduguid/Ozzit/archive/refs/tags/v3.12.0.tar.gz\"\n  sha256 \"{SHA_A}\"\n\n  bottle do\n    sha256 cellar: :any, arm64_linux: \"{SHA_A}\"\n  end\nend\n"
        ),
    )
    .expect("write");
    let releases_path = tmp.path().join("releases.json");
    fs::write(
        &releases_path,
        r#"[{"tag_name": "v3.13.0", "draft": false, "prerelease": false, "immutable": true}]"#,
    )
    .expect("write");
    let out_path = tmp.path().join("out");

    let (res, _) = run(&[
        "select-release",
        "--formula",
        "ozzit",
        "--formula-file",
        s(&formula_path),
        "--releases-json",
        s(&releases_path),
        "--github-output",
        s(&out_path),
    ]);
    assert_eq!(res, Ok(()));
    assert!(text(&out_path).contains("version=3.13.0\n"));

    let commit_url = format!("https://github.com/ryanduguid/Ozzit/archive/{COMMIT_SHA}.tar.gz");
    let (res, stdout) = run(&[
        "bump-formula",
        "--formula",
        "ozzit",
        "--formula-file",
        s(&formula_path),
        "--version",
        "3.13.0",
        "--url",
        &commit_url,
        "--sha256",
        SHA_B,
    ]);
    assert_eq!(res, Ok(()));
    assert_eq!(stdout, "ozzit\tryanduguid/Ozzit\tfalse\n");
    let updated = text(&formula_path);
    assert!(updated.contains(&format!(
        "  url \"{commit_url}\"\n  version \"3.13.0\"\n  sha256 \"{SHA_B}\"\n"
    )));
    assert!(!updated.contains("bottle do"));

    // Non-commit-pinned formula does not add an explicit version line.
    let rp_path = tmp.path().join("release-policy.rb");
    fs::write(
        &rp_path,
        format!(
            "class ReleasePolicy < Formula\n  url \"https://github.com/ryanduguid/release-policy/releases/download/v0.11.0/release-policy-0.11.0.tar.gz\"\n  sha256 \"{SHA_A}\"\nend\n"
        ),
    )
    .expect("write");
    let (res, _) = run(&[
        "bump-formula",
        "--formula",
        "release-policy",
        "--formula-file",
        s(&rp_path),
        "--version",
        "0.12.0",
        "--url",
        "https://github.com/ryanduguid/release-policy/releases/download/v0.12.0/release-policy-0.12.0.tar.gz",
        "--sha256",
        SHA_B,
    ]);
    assert_eq!(res, Ok(()));
    assert!(!text(&rp_path).contains("  version "));

    // Unwritable target fails with an I/O error.
    let orig_perms = fs::metadata(&rp_path).expect("meta").permissions();
    let mut ro_perms = orig_perms.clone();
    ro_perms.set_readonly(true);
    fs::set_permissions(&rp_path, ro_perms).expect("set readonly");
    let err = bump::bump_formula_file(
        "release-policy",
        &rp_path,
        "0.13.0",
        "https://github.com/ryanduguid/release-policy/releases/download/v0.13.0/release-policy-0.13.0.tar.gz",
        SHA_A,
    );
    fs::set_permissions(&rp_path, orig_perms).expect("restore permissions");
    assert!(err.is_err());
}
