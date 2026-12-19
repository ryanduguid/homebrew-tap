//! Formula parsing, ported from `FormulaParsingTests` in `test_ci_log_eval.py`
//! (the name and version cases; bottle tags are tested in `table.rs` and `live.rs`).

mod common;

use ci_tools::formula::{self, Formula, parse_text, version_from_url};
use common::*;
use std::{fs, path::Path};

fn version(text: &str) -> String {
    parse_text("demo", text, "<formula>")
        .expect("parses")
        .version
}

#[test]
fn loads_real_repository_formulas() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Formula");
    let mut names: Vec<String> = fs::read_dir(&dir)
        .expect("Formula directory")
        .map(|entry| entry.expect("entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "rb"))
        .map(|path| {
            let spec = formula::parse(s(&path)).expect("parses");
            assert!(
                spec.version.split('.').count() == 3
                    && spec
                        .version
                        .split('.')
                        .all(|part| part.chars().all(|c| c.is_ascii_digit())),
                "{spec:?}"
            );
            spec.name
        })
        .collect();
    names.sort();
    assert_eq!(
        names,
        [
            "aasb-corpus",
            "aus-accounting-mcp",
            "australian-tax-calculators",
            "monthly-close-control-plane",
            "ozzit",
            "release-policy",
            "review-ready-gate",
            "solomons-sword",
            "tax-radar-au",
            "the-exchequer-tally",
        ]
    );
}

#[test]
fn explicit_version_and_archive_variants() {
    assert_eq!(
        version(
            "class Explicit < Formula\n  version \"2.1.0\"\n  url \"https://example.com/no-ver.tar.gz\"\nend\n"
        ),
        "2.1.0"
    );
    assert_eq!(
        version("  url \"https://example.com/tool-1.2.3-rc1.zip?raw=1\"\n"),
        "1.2.3-rc1"
    );
    assert_eq!(
        version("  url \"https://example.com/tool-1.2.3-rc.1.tar.gz\"\n"),
        "1.2.3-rc.1"
    );
    assert_eq!(
        version(
            "  url \"https://example.com/tool-1.5.0.tar.gz\"\n  resource \"dep\" do\n    version \"9.9.9\"\n  end\n"
        ),
        "1.5.0"
    );
    assert_eq!(
        version("  url \"https://example.com/tool-2.0.0\"\n"),
        "2.0.0"
    );
    assert_eq!(
        version("  url \"https://example.com/tool_v3.0.0.tgz#frag\"\n"),
        "3.0.0"
    );
    assert_eq!(
        version("  url \"https://example.com/a/tool-4.0.0;type=a\"\n"),
        "4.0.0"
    );
}

#[test]
fn invalid_formulas_raise() {
    assert_eq!(
        failure(parse_text(
            "bad",
            "class Bad < Formula\nend\n",
            "Formula/bad.rb"
        )),
        "Formula/bad.rb: missing both version and url declarations"
    );
    assert_eq!(
        failure(version_from_url("https://example.com/archive.tar.gz")),
        "Could not extract version from formula URL: https://example.com/archive.tar.gz"
    );
    assert!(version_from_url("https://example.com/tool-1.2.3-a-b.tar.gz").is_err());
    assert!(version_from_url("https://example.com/tool-1.2.3-rc..1.tar.gz").is_err());
    assert_eq!(
        failure(parse_text(
            "bad[1]",
            "  url \"https://example.com/tool-1.2.3.tar.gz\"\n",
            "x"
        )),
        "Unsafe formula name: \"bad[1]\""
    );
    for bad in [
        "1.0.0[evil](https://x)",
        "1.0.0<x>",
        "1.0.0\u{85}",
        "1.0.0\u{2028}",
    ] {
        let text =
            format!("  version \"{bad}\"\n  url \"https://example.com/tool-1.0.0.tar.gz\"\n");
        assert!(
            failure(parse_text("demo", &text, "x"))
                .starts_with("Unsafe formula version for demo: "),
            "{bad:?}"
        );
    }
}

#[test]
fn bracketed_and_non_ascii_hosts_are_refused() {
    assert_eq!(
        failure(version_from_url("https://[::1/tool-1.0.0.tar.gz")),
        "unsupported URL host: [::1"
    );
    // urllib refused these hosts (bracket checks; NFKC of U+2100 gives `a/c`):
    // they must stay refused. Valid literals and other non-ASCII hosts, which
    // urllib accepted, are refused too.
    for url in [
        "https://[notipv6]/x-1.0.tar.gz",
        "https://[v1]/x-1.0.tar.gz",
        "https://[127.0.0.1]/x-1.0.tar.gz",
        "https://h]/x-1.0.tar.gz",
        "https://h\u{2100}/x-1.0.tar.gz",
        "https://[::1]/x-1.0.tar.gz",
        "https://\u{e9}.com/x-1.0.tar.gz",
    ] {
        assert!(
            failure(version_from_url(url)).starts_with("unsupported URL host: "),
            "{url}"
        );
    }
}

#[test]
fn parse_reads_files_with_universal_newlines() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let path = tmp.path().join("crlf.rb");
    fs::write(
        &path,
        "class Crlf < Formula\r\n  url \"https://e.com/crlf-1.0.0.tar.gz\"\r\nend\r\n",
    )
    .expect("write");
    assert_eq!(
        formula::parse(s(&path)),
        Ok(Formula {
            name: "crlf".into(),
            version: "1.0.0".into(),
            bottles: vec![],
        })
    );
    let missing = tmp.path().join("missing.rb");
    assert_eq!(
        failure(formula::parse(s(&missing))),
        format!(
            "{}: {}",
            missing.display(),
            fs::read(&missing).expect_err("missing formula")
        )
    );
}
