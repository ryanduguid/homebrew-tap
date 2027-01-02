//! Manifest, semver, release-selection and formula-modification tests.

mod common;

use ci_tools::{
    Error,
    bump::{self, BumpInput, ReleaseDecision, SemVer},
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

fn atc_formula_text() -> String {
    format!(
        "class AustralianTaxCalculators < Formula\n  url \"https://github.com/ryanduguid/australian-accounting/releases/download/australian-tax-calculators/v2.0.0/australian-tax-calculators-2.0.0.tar.gz\"\n  sha256 \"{SHA_A}\"\nend\n"
    )
}

#[test]
fn aasb_uses_only_the_namespaced_workspace_release() {
    let entry = bump::lookup("aasb-corpus").unwrap();
    let old = "https://github.com/ryanduguid/aasb-corpus/releases/download/v0.5.0/aasb-corpus-0.5.0.tar.gz";
    let new = "https://github.com/ryanduguid/PaulGoodman/releases/download/aasb-corpus/v0.5.1/aasb-corpus-0.5.1.tar.gz";
    assert!(entry.validate_existing_url("0.5.0", old).is_err());
    assert_eq!(entry.validate_existing_url("0.5.1", new), Ok(()));
    assert!(entry.validate_bump_url("0.5.0", old).is_err());
    assert_eq!(entry.validate_bump_url("0.5.1", new), Ok(()));
}

#[test]
fn dry_run_validates_all_rust_formula_mappings() {
    let entries = bump::validate_manifest_dir(&repo_formula_dir()).expect("all mappings valid");
    assert_eq!(entries.len(), 10);
    for entry in &entries {
        let archive = matches!(entry.formula, "aus-accounting-mcp" | "ozzit");
        assert_eq!(entry.generated_archive, archive, "{}", entry.formula);
        assert_eq!(entry.requires_version, archive, "{}", entry.formula);
    }

    let (res, stdout) = run(&["bump-manifest", "--check-dir", s(&repo_formula_dir())]);
    assert_eq!(res, Ok(()));
    assert_eq!(stdout.lines().count(), 10);
    assert!(stdout.contains("aasb-corpus\tryanduguid/PaulGoodman\taasb-corpus/v\tfalse"));
    assert!(stdout.contains(
        "aus-accounting-mcp\tryanduguid/australian-accounting\taus-accounting-mcp/v\ttrue"
    ));
    assert!(stdout.contains("australian-tax-calculators\tryanduguid/australian-accounting\taustralian-tax-calculators/v\tfalse"));
    assert!(stdout.contains("ozzit\tryanduguid/Ozzit\tv\ttrue"));

    let (res_plain, stdout_plain) = run(&["bump-manifest"]);
    assert_eq!(res_plain, Ok(()));
    assert_eq!(stdout_plain, stdout);
}

#[test]
fn manifest_rejects_python_formula_and_unknown_lookup() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let fdir = tmp.path().join("Formula");
    fs::create_dir(&fdir).expect("mkdir");
    fs::write(
        fdir.join("aus-accounting-mcp.rb"),
        "class AusAccountingMcp < Formula\n  include Language::Python::Virtualenv\nend\n",
    )
    .expect("write");
    let err = bump::validate_manifest_dir(&fdir).expect_err("rejects virtualenv");
    assert!(
        matches!(&err, Error::Failed(msg) if msg.contains("non-bottleable")),
        "{err:?}"
    );
    assert!(bump::lookup("unknown-formula").is_err());
}

#[test]
fn manifest_url_validation_covers_assets_and_ozzit_archives() {
    let atc = bump::lookup("australian-tax-calculators").expect("atc");
    let good_atc = "https://github.com/ryanduguid/australian-accounting/releases/download/australian-tax-calculators/v2.1.0/australian-tax-calculators-2.1.0.tar.gz";
    let bad_atc = "https://github.com/ryanduguid/other-repo/releases/download/v2.1.0/australian-tax-calculators-2.1.0.tar.gz";
    assert_eq!(atc.validate_bump_url("2.1.0", good_atc), Ok(()));
    assert!(atc.validate_bump_url("2.1.0", bad_atc).is_err());

    let ozzit = bump::lookup("ozzit").expect("ozzit");
    let commit_url = format!("https://github.com/ryanduguid/Ozzit/archive/{COMMIT_SHA}.tar.gz");
    let tag_url = "https://github.com/ryanduguid/Ozzit/archive/refs/tags/v3.13.0.tar.gz";
    let wrong_tag = "https://github.com/ryanduguid/Ozzit/archive/refs/tags/v3.12.0.tar.gz";
    assert_eq!(ozzit.validate_bump_url("3.13.0", &commit_url), Ok(()));
    assert!(ozzit.validate_bump_url("3.13.0", tag_url).is_err());
    assert_eq!(ozzit.validate_existing_url("3.13.0", tag_url), Ok(()));
    assert!(ozzit.validate_existing_url("3.13.0", wrong_tag).is_err());

    let mcp = bump::lookup("aus-accounting-mcp").expect("mcp");
    let mcp_commit =
        format!("https://github.com/ryanduguid/australian-accounting/archive/{COMMIT_SHA}.tar.gz");
    assert_eq!(mcp.tag_for("1.0.2"), "aus-accounting-mcp/v1.0.2");
    assert_eq!(mcp.validate_bump_url("1.0.2", &mcp_commit), Ok(()));
    assert!(mcp.validate_bump_url("1.0.2", &commit_url).is_err());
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
    assert_eq!(
        bump::verify_digest_match("ozzit", "v3.12.0", SHA_A, SHA_A),
        Ok(())
    );
    assert!(bump::verify_digest_match("ozzit", "v3.12.0", SHA_A, SHA_B).is_err());
}

#[test]
fn rewrite_formula_updates_url_sha_version_and_strips_bottle_block() {
    let sample = format!(
        "class Ozzit < Formula\n  desc \"Demo\"\n  url \"https://github.com/ryanduguid/Ozzit/archive/refs/tags/v3.12.0.tar.gz\"\n  sha256 \"{SHA_A}\"\n  license \"Apache-2.0\"\n\n  bottle do\n    root_url \"https://example.invalid\"\n    sha256 cellar: :any, arm64_linux: \"{SHA_A}\"\n  end\n\n  resource \"keep-me\" do\n    url \"https://files.pythonhosted.org/keep.tar.gz\"\n    sha256 \"{SHA_A}\"\n  end\nend\n"
    );
    let commit_url = format!("https://github.com/ryanduguid/Ozzit/archive/{COMMIT_SHA}.tar.gz");
    let rewritten =
        bump::rewrite_formula(&sample, &commit_url, SHA_B, Some("3.13.0")).expect("rewrites");

    assert!(rewritten.contains(&format!(
        "  url \"{commit_url}\"\n  version \"3.13.0\"\n  sha256 \"{SHA_B}\"\n"
    )));
    assert!(!rewritten.contains("bottle do") && !rewritten.contains("\n\n\n"));
    assert!(rewritten.contains(&format!("  resource \"keep-me\" do\n    url \"https://files.pythonhosted.org/keep.tar.gz\"\n    sha256 \"{SHA_A}\"\n  end\n")));

    let updated =
        bump::rewrite_formula(&rewritten, &commit_url, SHA_A, Some("3.14.0")).expect("in place");
    assert!(updated.contains("  version \"3.14.0\"\n") && !updated.contains("3.13.0"));
    let preserved = bump::rewrite_formula(&updated, &commit_url, SHA_B, None).expect("preserves");
    assert!(preserved.contains("  version \"3.14.0\"\n"));

    let no_nl = format!("class X < Formula\n  url \"https://a\"\n  sha256 \"{SHA_A}\"\nend");
    assert!(
        !bump::rewrite_formula(&no_nl, "https://b", SHA_B, None)
            .expect("no nl")
            .ends_with('\n')
    );
}

#[test]
fn rewrite_formula_fails_closed_on_unexpected_layouts() {
    let missing_url = format!("class X < Formula\n  sha256 \"{SHA_A}\"\nend\n");
    let two_urls = format!(
        "class X < Formula\n  url \"https://a\"\n  url \"https://b\"\n  sha256 \"{SHA_A}\"\nend\n"
    );
    let two_versions = format!(
        "class X < Formula\n  url \"https://a\"\n  version \"1.0.0\"\n  version \"2.0.0\"\n  sha256 \"{SHA_A}\"\nend\n"
    );
    let unclosed = format!(
        "class X < Formula\n  url \"https://a\"\n  sha256 \"{SHA_A}\"\n  bottle do\n    sha256 \"{SHA_A}\"\n"
    );
    let bad_quote =
        format!("class X < Formula\n  url \"https://a\"\"b\"\n  sha256 \"{SHA_A}\"\nend\n");

    assert!(bump::rewrite_formula(&missing_url, "https://b", SHA_B, None).is_err());
    assert!(bump::rewrite_formula(&two_urls, "https://c", SHA_B, None).is_err());
    assert!(bump::rewrite_formula(&two_versions, "https://c", SHA_B, Some("3.0.0")).is_err());
    assert!(bump::rewrite_formula(&unclosed, "https://c", SHA_B, None).is_err());
    assert!(bump::rewrite_formula(&bad_quote, "https://c", SHA_B, None).is_err());
    assert!(bump::extract_top_level_source(&missing_url, "x.rb").is_err());
}

#[test]
fn select_release_filters_monorepo_tags_and_picks_newest_stable() {
    let releases = format!(
        r#"[
            {{"tag_name": "solomons-sword/v9.9.9", "draft": false, "prerelease": false, "assets": []}},
            {{"tag_name": "australian-tax-calculators/v3.0.0", "draft": true, "prerelease": false, "assets": []}},
            {{"tag_name": "australian-tax-calculators/v3.0.0", "draft": false, "prerelease": true, "assets": []}},
            {{"tag_name": "australian-tax-calculators/v2.2.0-rc.1", "draft": false, "prerelease": false, "assets": []}},
            {{"draft": false, "prerelease": false, "assets": []}},
            {{"tag_name": "australian-tax-calculators/v1.9.0", "draft": false, "prerelease": false, "assets": []}},
            {{"tag_name": "australian-tax-calculators/v2.1.0", "draft": false, "prerelease": false, "immutable": true, "assets": [{{"name": "australian-tax-calculators-2.1.0.tar.gz", "browser_download_url": "https://github.com/ryanduguid/australian-accounting/releases/download/australian-tax-calculators/v2.1.0/australian-tax-calculators-2.1.0.tar.gz", "digest": "sha256:{SHA_B}"}}]}},
            {{"tag_name": "australian-tax-calculators/v1.8.0", "draft": false, "prerelease": false, "assets": []}}
        ]"#
    );
    let decision = bump::select_release(
        "australian-tax-calculators",
        &atc_formula_text(),
        "Formula/australian-tax-calculators.rb",
        &releases,
    )
    .expect("selects 2.1.0");
    assert_eq!(
        decision,
        ReleaseDecision::UpdateAsset {
            entry: bump::lookup("australian-tax-calculators").unwrap(),
            version: SemVer { major: 2, minor: 1, patch: 0 },
            tag: "australian-tax-calculators/v2.1.0".into(),
            asset_name: "australian-tax-calculators-2.1.0.tar.gz".into(),
            url: "https://github.com/ryanduguid/australian-accounting/releases/download/australian-tax-calculators/v2.1.0/australian-tax-calculators-2.1.0.tar.gz".into(),
            sha256: SHA_B.into(),
        }
    );
    let out = bump::decision_outputs(&decision);
    assert!(
        out.contains("status=update\n")
            && out.contains("generated_archive=false\n")
            && out.contains("digest_source=github-release-asset-digest\n")
    );
}

#[test]
fn select_release_enforces_same_version_integrity_and_no_downgrade() {
    let formula_text = atc_formula_text();
    let same_ok = format!(
        r#"[{{"tag_name": "australian-tax-calculators/v2.0.0", "draft": false, "prerelease": false, "immutable": true, "assets": [{{"name": "australian-tax-calculators-2.0.0.tar.gz", "browser_download_url": "https://github.com/ryanduguid/australian-accounting/releases/download/australian-tax-calculators/v2.0.0/australian-tax-calculators-2.0.0.tar.gz", "digest": "sha256:{SHA_A}"}}]}}]"#
    );
    let up_to_date = bump::select_release(
        "australian-tax-calculators",
        &formula_text,
        "f.rb",
        &same_ok,
    )
    .expect("same version ok");
    assert!(matches!(up_to_date, ReleaseDecision::UpToDate { .. }));
    assert!(bump::decision_outputs(&up_to_date).contains("status=up_to_date\n"));

    let same_tampered = same_ok.replace(SHA_A, SHA_B);
    let err = bump::select_release(
        "australian-tax-calculators",
        &formula_text,
        "f.rb",
        &same_tampered,
    )
    .expect_err("must fail on same-version checksum mismatch");
    assert!(
        matches!(&err, Error::Failed(msg) if msg.contains("integrity error")),
        "{err:?}"
    );

    let older = r#"[{"tag_name": "australian-tax-calculators/v1.9.0", "draft": false, "prerelease": false, "assets": []}]"#;
    assert!(matches!(
        bump::select_release("australian-tax-calculators", &formula_text, "f.rb", older),
        Ok(ReleaseDecision::UpToDate { .. })
    ));
}

#[test]
fn select_release_handles_ozzit_same_version_and_immutable_checks() {
    let ozzit_text = format!(
        "class Ozzit < Formula\n  url \"https://github.com/ryanduguid/Ozzit/archive/refs/tags/v3.12.0.tar.gz\"\n  sha256 \"{SHA_A}\"\nend\n"
    );
    let same_mutable =
        r#"[{"tag_name": "v3.12.0", "draft": false, "prerelease": false, "immutable": false}]"#;
    assert!(bump::select_release("ozzit", &ozzit_text, "ozzit.rb", same_mutable).is_err());

    let same_immut =
        r#"[{"tag_name": "v3.12.0", "draft": false, "prerelease": false, "immutable": true}]"#;
    let verify =
        bump::select_release("ozzit", &ozzit_text, "ozzit.rb", same_immut).expect("verify");
    assert!(matches!(
        verify,
        ReleaseDecision::VerifySameVersionArchive { .. }
    ));
    let verify_out = bump::decision_outputs(&verify);
    assert!(verify_out.contains("status=verify_same_version\n") && verify_out.contains(SHA_A));

    let mutable =
        r#"[{"tag_name": "v3.13.0", "draft": false, "prerelease": false, "immutable": false}]"#;
    let err = bump::select_release("ozzit", &ozzit_text, "ozzit.rb", mutable).expect_err("mutable");
    assert!(
        matches!(&err, Error::Failed(msg) if msg.contains("immutable")),
        "{err:?}"
    );

    let immutable =
        r#"[{"tag_name": "v3.13.0", "draft": false, "prerelease": false, "immutable": true}]"#;
    let decision = bump::select_release("ozzit", &ozzit_text, "ozzit.rb", immutable).expect("ok");
    assert!(matches!(
        decision,
        ReleaseDecision::UpdateGeneratedArchive { .. }
    ));
    let out = bump::decision_outputs(&decision);
    assert!(out.contains("generated_archive=true\n") && out.contains("immutable=true\n"));
}

#[test]
fn select_release_requires_immutable_for_asset_updates() {
    let formula_text = atc_formula_text();
    let asset = format!(
        r#"[{{"name": "australian-tax-calculators-2.1.0.tar.gz", "browser_download_url": "https://github.com/ryanduguid/australian-accounting/releases/download/australian-tax-calculators/v2.1.0/australian-tax-calculators-2.1.0.tar.gz", "digest": "sha256:{SHA_B}"}}]"#
    );
    for extra in [r#", "immutable": false"#, ""] {
        let releases = format!(
            r#"[{{"tag_name": "australian-tax-calculators/v2.1.0", "draft": false, "prerelease": false{extra}, "assets": {asset}}}]"#
        );
        let err = bump::select_release(
            "australian-tax-calculators",
            &formula_text,
            "f.rb",
            &releases,
        )
        .expect_err("asset update must require immutable release");
        assert!(
            matches!(&err, Error::Failed(msg) if msg.contains("immutable")),
            "{err:?}"
        );
    }

    let immutable = format!(
        r#"[{{"tag_name": "australian-tax-calculators/v2.1.0", "draft": false, "prerelease": false, "immutable": true, "assets": {asset}}}]"#
    );
    let decision = bump::select_release(
        "australian-tax-calculators",
        &formula_text,
        "f.rb",
        &immutable,
    )
    .expect("immutable asset update ok");
    assert!(matches!(decision, ReleaseDecision::UpdateAsset { .. }));
}

#[test]
fn select_release_rejects_malformed_json_and_bad_assets() {
    let rp_text = format!(
        "class ReleasePolicy < Formula\n  url \"https://github.com/ryanduguid/release-policy/releases/download/v0.11.0/release-policy-0.11.0.tar.gz\"\n  sha256 \"{SHA_A}\"\nend\n"
    );
    for bad in [
        "not-json",
        "{}",
        "[]",
        r#"[{"tag_name": "v0.12.0", "draft": false, "prerelease": false, "immutable": true}]"#,
        r#"[{"tag_name": "v0.12.0", "draft": false, "prerelease": false, "immutable": true, "assets": []}]"#,
        r#"[{"tag_name": "v0.12.0", "draft": false, "prerelease": false, "immutable": true, "assets": [{"name": "release-policy-0.12.0.tar.gz"}]}]"#,
        r#"[{"tag_name": "v0.12.0", "draft": false, "prerelease": false, "immutable": true, "assets": [{"name": "release-policy-0.12.0.tar.gz", "browser_download_url": "https://evil.invalid/x.tar.gz"}]}]"#,
        r#"[{"tag_name": "v0.12.0", "draft": false, "prerelease": false, "immutable": true, "assets": [{"name": "release-policy-0.12.0.tar.gz", "browser_download_url": "https://github.com/ryanduguid/release-policy/releases/download/v0.12.0/release-policy-0.12.0.tar.gz"}]}]"#,
        r#"[{"tag_name": "v0.12.0", "draft": false, "prerelease": false, "immutable": true, "assets": [{"name": "release-policy-0.12.0.tar.gz", "browser_download_url": "https://github.com/ryanduguid/release-policy/releases/download/v0.12.0/release-policy-0.12.0.tar.gz", "digest": "md5:1234"}]}]"#,
    ] {
        assert!(
            bump::select_release("release-policy", &rp_text, "rp.rb", bad).is_err(),
            "{bad}"
        );
    }
}

#[test]
fn select_release_cli_writes_output() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let formula_path = tmp.path().join("ozzit.rb");
    let releases_path = tmp.path().join("releases.json");
    let out_path = tmp.path().join("out");
    fs::write(
        &formula_path,
        format!("class Ozzit < Formula\n  url \"https://github.com/ryanduguid/Ozzit/archive/refs/tags/v3.12.0.tar.gz\"\n  sha256 \"{SHA_A}\"\nend\n"),
    )
    .expect("write");
    fs::write(
        &releases_path,
        r#"[{"tag_name": "v3.13.0", "draft": false, "prerelease": false, "immutable": true}]"#,
    )
    .expect("write");
    let args = [
        "select-release",
        "--formula",
        "ozzit",
        "--formula-file",
        s(&formula_path),
        "--releases-json",
        s(&releases_path),
        "--github-output",
        s(&out_path),
    ];
    assert_eq!(run(&args).0, Ok(()));
    assert!(text(&out_path).contains("version=3.13.0\n"));
}

#[test]
fn bump_formula_cli_updates_ozzit_and_strips_bottle() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let formula_path = tmp.path().join("ozzit.rb");
    fs::write(
        &formula_path,
        format!("class Ozzit < Formula\n  url \"https://github.com/ryanduguid/Ozzit/archive/refs/tags/v3.12.0.tar.gz\"\n  sha256 \"{SHA_A}\"\n\n  bottle do\n    sha256 cellar: :any, arm64_linux: \"{SHA_A}\"\n  end\nend\n"),
    )
    .expect("write");
    let commit_url = format!("https://github.com/ryanduguid/Ozzit/archive/{COMMIT_SHA}.tar.gz");
    let args = [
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
    ];
    assert_eq!(
        run(&args),
        (Ok(()), "ozzit\tryanduguid/Ozzit\tv3.13.0\ttrue\n".into())
    );
    let updated = text(&formula_path);
    assert!(updated.contains(&format!(
        "  url \"{commit_url}\"\n  version \"3.13.0\"\n  sha256 \"{SHA_B}\"\n"
    )));
    assert!(!updated.contains("bottle do"));
}

#[test]
fn bump_formula_asset_and_readonly_error() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let rp_path = tmp.path().join("release-policy.rb");
    fs::write(
        &rp_path,
        format!("class ReleasePolicy < Formula\n  url \"https://github.com/ryanduguid/release-policy/releases/download/v0.11.0/release-policy-0.11.0.tar.gz\"\n  sha256 \"{SHA_A}\"\nend\n"),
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

    let orig_perms = fs::metadata(&rp_path).expect("meta").permissions();
    let mut ro_perms = orig_perms.clone();
    ro_perms.set_readonly(true);
    fs::set_permissions(&rp_path, ro_perms).expect("set readonly");
    let input = BumpInput {
        formula: "release-policy",
        version: "0.13.0",
        url: "https://github.com/ryanduguid/release-policy/releases/download/v0.13.0/release-policy-0.13.0.tar.gz",
        sha256: SHA_A,
    };
    let err = bump::bump_formula_file(&rp_path, &input);
    fs::set_permissions(&rp_path, orig_perms).expect("restore permissions");
    assert!(err.is_err());
}
