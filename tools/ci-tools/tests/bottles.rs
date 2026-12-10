//! Bottle matrix resolution tests (non-bottleable exclusions and real Formula/ checks).

mod common;

use ci_tools::{Error, bottles};
use common::*;
use std::{fs, path::PathBuf};

fn repo_formula_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("Formula")
}

#[test]
fn real_formula_dir_all_excludes_non_bottleable_and_bottled() {
    let fdir = repo_formula_dir();
    let mut expected: Vec<String> = fs::read_dir(&fdir)
        .expect("read Formula/")
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("rb"))
        .filter_map(|path| {
            let name = path.file_stem()?.to_str()?.to_owned();
            let text = fs::read_to_string(&path).expect("read formula");
            let eligible = name != "aus-accounting-mcp"
                && !text.contains("Language::Python::Virtualenv")
                && !bottles::has_bottle_block(&text);
            eligible.then_some(name)
        })
        .collect();
    expected.sort();

    let (arg, formulae) = bottles::resolve(&fdir, "all").expect("resolves");
    assert_eq!(arg, "all");
    assert_eq!(formulae, expected);
    assert!(!formulae.contains(&"aus-accounting-mcp".to_owned()));
    assert!(!formulae.contains(&"ozzit".to_owned()));
}

#[test]
fn temp_dir_all_selects_seven_unbottled_rust_formulae() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let fdir = tmp.path().join("Formula");
    fs::create_dir(&fdir).expect("mkdir");
    let unbottled = [
        "australian-tax-calculators",
        "monthly-close-control-plane",
        "release-policy",
        "review-ready-gate",
        "solomons-sword",
        "tax-radar-au",
        "the-exchequer-tally",
    ];
    for name in unbottled {
        fs::write(
            fdir.join(format!("{name}.rb")),
            "depends_on \"rust\" => :build\n",
        )
        .expect("write");
    }
    fs::write(fdir.join("ozzit.rb"), "  bottle do\n  end\n").expect("write");
    fs::write(
        fdir.join("aus-accounting-mcp.rb"),
        "  include Language::Python::Virtualenv\n",
    )
    .expect("write");

    let (arg, formulae) = bottles::resolve(&fdir, "all").expect("resolves");
    assert_eq!(arg, "all");
    assert_eq!(formulae, unbottled);
}

#[test]
fn explicit_dispatch_handles_eligible_non_bottleable_and_unknown() {
    let fdir = repo_formula_dir();
    assert_eq!(
        bottles::resolve(&fdir, " ozzit ").expect("explicit ozzit"),
        ("ozzit".to_owned(), vec!["ozzit".to_owned()])
    );
    assert_eq!(
        bottles::resolve(&fdir, "australian-tax-calculators").expect("explicit rust"),
        (
            "australian-tax-calculators".to_owned(),
            vec!["australian-tax-calculators".to_owned()]
        )
    );
    let err = bottles::resolve(&fdir, "aus-accounting-mcp").expect_err("non-bottleable");
    assert!(
        matches!(&err, Error::Failed(msg) if msg.contains("not bottleable") && msg.contains("NON_BOTTLEABLE")),
        "{err:?}"
    );
    let err = bottles::resolve(&fdir, "does-not-exist").expect_err("unknown");
    assert!(
        matches!(&err, Error::Failed(msg) if msg.contains("unknown formula 'does-not-exist'") && msg.contains("ozzit")),
        "{err:?}"
    );
}

#[test]
fn python_virtualenv_safeguard_excludes_any_virtualenv_formula() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let fdir = tmp.path().join("Formula");
    fs::create_dir(&fdir).expect("mkdir");
    fs::write(
        fdir.join("future-python-tool.rb"),
        "class FuturePythonTool < Formula\n  include Language::Python::Virtualenv\nend\n",
    )
    .expect("write");
    fs::write(fdir.join("bottled.rb"), "  bottle do\n  end\n").expect("write");
    fs::write(
        fdir.join("rust-tool.rb"),
        "  depends_on \"rust\" => :build\n",
    )
    .expect("write");
    fs::write(fdir.join("README.md"), "ignored").expect("write");

    assert_eq!(
        bottles::resolve(&fdir, "all").expect("all"),
        ("all".to_owned(), vec!["rust-tool".to_owned()])
    );
    let err = bottles::resolve(&fdir, "future-python-tool").expect_err("virtualenv rejected");
    assert!(
        matches!(&err, Error::Failed(msg) if msg.contains("Language::Python::Virtualenv")),
        "{err:?}"
    );
}

#[test]
fn bottle_matrix_cli_writes_github_output() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let fdir = tmp.path().join("Formula");
    fs::create_dir(&fdir).expect("mkdir");
    fs::write(fdir.join("alpha.rb"), "  depends_on \"rust\" => :build\n").expect("write");
    let out = tmp.path().join("out");

    let (res, stdout) = run(&[
        "bottle-matrix",
        "--formula-dir",
        s(&fdir),
        "--formula",
        "all",
        "--github-output",
        s(&out),
    ]);
    assert_eq!(res, Ok(()));
    assert_eq!(stdout, "");
    assert_eq!(
        text(&out),
        concat!(
            "matrix={\"include\":[",
            "{\"formula\":\"alpha\",\"os\":\"macos-latest\"},",
            "{\"formula\":\"alpha\",\"os\":\"ubuntu-latest\"},",
            "{\"formula\":\"alpha\",\"os\":\"ubuntu-24.04-arm\"}",
            "]}\n",
            "has_work=true\n",
            "formula_arg=all\n",
            "formulae=alpha\n"
        )
    );
}
