//! Tests for `ci-tools formula-coverage-report` (ported from `.github/coverage/report.rb`).

mod common;

use ci_tools::{Error, coverage};
use common::run;
use std::fs;

fn seed_formulae_and_shards(root: &std::path::Path) -> (std::path::PathBuf, std::path::PathBuf) {
    let formula_dir = root.join("Formula");
    let nested = formula_dir.join("sub");
    fs::create_dir_all(&nested).expect("formula dirs");
    fs::write(formula_dir.join("alpha.rb"), "class Alpha < Formula; end\n").expect("alpha");
    fs::write(nested.join("beta.rb"), "class Beta < Formula; end\n").expect("beta");
    fs::write(formula_dir.join(".hidden.rb"), "ignored dotfile\n").expect("dotfile");
    fs::write(formula_dir.join("README.txt"), "ignored\n").expect("ignored");

    let lcov_dir = root.join("shards");
    fs::create_dir_all(&lcov_dir).expect("lcov dir");
    fs::write(lcov_dir.join("ignored.txt"), "not lcov\n").expect("ignored shard");
    fs::write(lcov_dir.join(".hidden.lcov"), "GARBAGE\n").expect("hidden shard");
    fs::write(
        lcov_dir.join("1.lcov"),
        "SF:Formula/alpha.rb\nDA:10,2\nDA:3,0\nend_of_record\n",
    )
    .expect("shard 1");
    fs::write(
        lcov_dir.join("2.lcov"),
        concat!(
            "SF:Formula/alpha.rb\r\n",
            "DA:3,1\r\n",
            "DA:10,4\r\n",
            "end_of_record\r\n",
            "SF:Formula/sub/beta.rb\r\n",
            "DA:1,0\r\n",
            "DA:2,5\r\n",
            "end_of_record\r\n",
        ),
    )
    .expect("shard 2");
    (formula_dir, lcov_dir)
}

#[test]
fn merges_shards_recursively_in_sorted_order() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let (formula_dir, lcov_dir) = seed_formulae_and_shards(tmp.path());
    let out_file = tmp.path().join("merged.lcov");
    let (res, stdout) = run(&[
        "formula-coverage-report",
        "--formula-dir",
        &formula_dir.to_string_lossy(),
        "--lcov-dir",
        &lcov_dir.to_string_lossy(),
        "--output",
        &out_file.to_string_lossy(),
    ]);
    assert_eq!(res, Ok(()));
    assert_eq!(stdout, "");
    assert_eq!(
        fs::read_to_string(&out_file).expect("read merged"),
        concat!(
            "SF:Formula/alpha.rb\n",
            "DA:3,1\n",
            "DA:10,6\n",
            "LF:2\n",
            "LH:2\n",
            "end_of_record\n",
            "SF:Formula/sub/beta.rb\n",
            "DA:1,0\n",
            "DA:2,5\n",
            "LF:2\n",
            "LH:1\n",
            "end_of_record\n",
        )
    );
}

#[test]
fn rejects_missing_formulae_unknown_sf_orphan_da_invalid_and_missing_measurements() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let formula_dir = tmp.path().join("Formula");
    let lcov_dir = tmp.path().join("shards");
    fs::create_dir_all(&formula_dir).expect("formula dir");
    fs::create_dir_all(&lcov_dir).expect("lcov dir");

    assert_eq!(
        coverage::merge_lcov(&formula_dir, &lcov_dir),
        Err(Error::Failed("No formula source files found".into()))
    );

    fs::write(formula_dir.join("a.rb"), "class A < Formula; end\n").expect("a");
    fs::write(formula_dir.join("b.rb"), "class B < Formula; end\n").expect("b");

    assert_eq!(
        coverage::merge_lcov(&formula_dir, &lcov_dir),
        Err(Error::Failed(
            "No line measurements for Formula/a.rb, Formula/b.rb".into()
        ))
    );

    let shard = lcov_dir.join("bad.lcov");
    for (body, prefix) in [
        (
            "SF:Formula/unknown.rb\n",
            "Unknown formula path Formula/unknown.rb",
        ),
        ("DA:1,1\n", "Line data without a formula path"),
        ("SF:Formula/a.rb\nDA:1,x\n", "Invalid data in "),
        ("SF:Formula/a.rb\nDA:,1\n", "Invalid data in "),
        ("SF:Formula/a.rb\nDA:1,\n", "Invalid data in "),
        ("SF:Formula/a.rb\nDA:1\n", "Invalid data in "),
        (
            "SF:Formula/a.rb\nDA:99999999999999999999999,1\n",
            "Invalid data in ",
        ),
        ("GARBAGE\n", "Invalid data in "),
    ] {
        fs::write(&shard, body).expect("write bad shard");
        let Err(Error::Failed(msg)) = coverage::merge_lcov(&formula_dir, &lcov_dir) else {
            panic!("expected failure for {body:?}");
        };
        assert!(msg.starts_with(prefix), "{body:?} -> {msg}");
    }
}

#[test]
fn reports_io_errors_on_unreadable_dirs_or_unwritable_output() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let missing_dir = tmp.path().join("missing");
    assert!(matches!(
        coverage::merge_lcov(&missing_dir, &missing_dir),
        Err(Error::Failed(_))
    ));
    let formula_dir = tmp.path().join("Formula");
    fs::create_dir_all(&formula_dir).expect("formula dir");
    fs::write(formula_dir.join("a.rb"), "class A < Formula; end\n").expect("a");
    assert!(matches!(
        coverage::merge_lcov(&formula_dir, &missing_dir),
        Err(Error::Failed(_))
    ));
    let lcov_dir = tmp.path().join("shards");
    fs::create_dir_all(&lcov_dir).expect("lcov dir");
    fs::write(
        lcov_dir.join("1.lcov"),
        "SF:Formula/a.rb\nDA:1,1\nend_of_record\n",
    )
    .expect("shard");
    let bad_output = tmp.path().join("nonexistent-dir").join("out.lcov");
    assert!(matches!(
        coverage::write_report(&formula_dir, &lcov_dir, &bad_output),
        Err(Error::Failed(_))
    ));
}
