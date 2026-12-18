//! Command-line parsing: full flag names with their values; anything else
//! exits 2. `test_module_main_guard` is ported as `help_exits_zero`.

mod common;

use ci_tools::Error;
use common::*;
use std::{fs, process::Command};

const USAGE: &str = "usage: ci-tools {verify-receipt,select-matrix,bottle-matrix,bump-manifest,select-release,bump-formula,ci-table,cited-run-id,formula-coverage-report,latest-run-id} [--option [value] ...]\n";

#[test]
fn help_exits_zero() {
    let output = Command::new(env!("CARGO_BIN_EXE_ci-tools"))
        .arg("--help")
        .output()
        .expect("runs");
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&output.stdout), USAGE);
    for args in [&["-h", "nope"][..], &["select-matrix", "--help"]] {
        assert_eq!(run(args), (Ok(()), USAGE.to_owned()), "{args:?}");
    }
}

#[test]
fn errors_exit_one_and_usage_errors_exit_two() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let missing = tmp.path().join("missing.rb");
    let output = Command::new(env!("CARGO_BIN_EXE_ci-tools"))
        .args([
            "verify-receipt",
            "--cellar",
            "c",
            "--formula",
            "f",
            "--github-output",
            "o",
            "--formula-file",
        ])
        .arg(&missing)
        .output()
        .expect("runs");
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        format!(
            "ci-tools: {}: {}\n",
            missing.display(),
            fs::read(&missing).expect_err("missing file")
        )
    );

    let output = Command::new(env!("CARGO_BIN_EXE_ci-tools"))
        .output()
        .expect("runs");
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        "ci-tools: usage error: a command is required\n"
    );
}

#[test]
fn non_utf8_arguments_are_usage_errors() {
    #[cfg(unix)]
    let invalid = <std::ffi::OsStr as std::os::unix::ffi::OsStrExt>::from_bytes(b"\xff");
    #[cfg(windows)]
    let invalid = <std::ffi::OsString as std::os::windows::ffi::OsStringExt>::from_wide(&[0xd800]);
    let output = Command::new(env!("CARGO_BIN_EXE_ci-tools"))
        .arg(invalid)
        .output()
        .expect("runs");
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        "ci-tools: usage error: arguments must be UTF-8\n"
    );
}

const MATRIX: [&str; 7] = [
    "select-matrix",
    "--formula-dir",
    "F",
    "--ci-changed",
    "true",
    "--github-output",
    "o",
];

/// `MATRIX` with `extra` appended.
fn matrix_with(extra: &[&'static str]) -> Vec<&'static str> {
    MATRIX.iter().chain(extra).copied().collect()
}

/// (arguments after `MATRIX` or alone, whether to prefix `MATRIX`, message).
const USAGE_CASES: [(&[&str], bool, &str); 14] = [
    (&["nope"], false, "unknown command nope"),
    (&["--x", "select-matrix"], false, "unknown command --x"),
    (&["--", "select-matrix"], false, "unknown command --"),
    (&["extra"], true, "unrecognised argument extra"),
    (&["-"], true, "unrecognised argument -"),
    (&["--", "--x"], true, "unrecognised argument --"),
    (
        &["select-matrix", "--formula-d", "F"],
        false,
        "unrecognised argument --formula-d",
    ),
    (
        &["select-matrix", "--ci-changed=true"],
        false,
        "unrecognised argument --ci-changed=true",
    ),
    (
        &["select-matrix", "--formula-dir"],
        false,
        "--formula-dir needs a value",
    ),
    (
        &["select-matrix", "--ci-changed", "maybe"],
        false,
        "--ci-changed must be one of [\"true\", \"false\"]",
    ),
    (
        &["select-matrix", "--ci-changed", "true"],
        false,
        "--formula-dir is required",
    ),
    (
        &["select-matrix", "--formula-dir", "F"],
        false,
        "--ci-changed is required",
    ),
    (&["--formula-dir", "G"], true, "--formula-dir given twice"),
    (
        &["verify-receipt", "--formula", "x"],
        false,
        "--cellar is required",
    ),
];

#[test]
fn usage_errors() {
    let cases = USAGE_CASES.map(|(args, prefixed, message)| {
        let args = if prefixed {
            matrix_with(args)
        } else {
            args.to_vec()
        };
        (args, message)
    });
    for (args, expected) in cases {
        let result = run(&args).0;
        assert_eq!(
            result.as_ref().map_err(Error::exit_code),
            Err(2),
            "{args:?}"
        );
        assert_eq!(usage_error(result), expected, "{args:?}");
    }
    assert_eq!(
        Error::Usage("u".into()).to_string(),
        "ci-tools: usage error: u"
    );
}

#[test]
fn values_are_taken_verbatim() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path();
    // A value may start with `-` or hold a space; these directories do not
    // exist, so nothing is selected.
    for dir in ["-1", "-x y", "--ci-changed"] {
        let out = root.join("out");
        let (result, _) = run(&[
            "select-matrix",
            "--formula-dir",
            dir,
            "--ci-changed",
            "false",
            "--github-output",
            s(&out),
        ]);
        assert_eq!(result, Ok(()), "{dir}");
        assert_eq!(text(&out), "matrix={\"include\": []}\nhas_work=false\n");
        fs::remove_file(&out).expect("remove");
    }
    let blocked = root.join("no-such-dir/out");
    let (result, _) = run(&[
        "select-matrix",
        "--formula-dir",
        "F",
        "--ci-changed",
        "false",
        "--github-output",
        s(&blocked),
    ]);
    assert_eq!(
        result.map_err(|error| error.to_string()),
        Err(format!(
            "ci-tools: {}: {}",
            blocked.display(),
            fs::read(&blocked).expect_err("missing output directory")
        ))
    );
}

#[test]
fn ci_changed_true_without_formulae_fails_and_writes_nothing() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let fdir = tmp.path().join("Formula");
    fs::create_dir(&fdir).expect("mkdir");
    fs::write(fdir.join("notes.txt"), "").expect("write");
    let out = tmp.path().join("out");
    let output = Command::new(env!("CARGO_BIN_EXE_ci-tools"))
        .args(["select-matrix", "--formula-dir"])
        .arg(&fdir)
        .args(["--ci-changed", "true", "--github-output"])
        .arg(&out)
        .output()
        .expect("runs");
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        format!("ci-tools: no formulae found in {}\n", fdir.display())
    );
    assert!(!out.exists());
}

/// A writer that always fails, as a closed stdout would.
struct Closed;

impl std::io::Write for Closed {
    fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
        Err(std::io::Error::from_raw_os_error(32))
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn command_failures_propagate() {
    let args = |list: &[&str]| -> Vec<String> { list.iter().map(|a| (*a).to_owned()).collect() };
    assert_eq!(
        ci_tools::run(&args(&["select-matrix", "-h"]), &mut Closed),
        Err(Error::Failed(format!(
            "<stdout>: {}",
            std::io::Error::from_raw_os_error(32)
        )))
    );

    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path();
    let out = root.join("out");
    let missing = root.join("missing.txt");
    let (result, _) = run(&[
        "select-matrix",
        "--formula-dir",
        "F",
        "--changed-paths-file",
        s(&missing),
        "--ci-changed",
        "false",
        "--github-output",
        s(&out),
    ]);
    assert_eq!(
        failure(result),
        format!(
            "{}: {}",
            missing.display(),
            fs::read(&missing).expect_err("missing changes")
        )
    );
    assert!(!out.exists());
}

#[test]
fn receipt_failures_write_no_output() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path();
    let out = root.join("out");
    let (cellar, ffile) = default_tree(&root.join("keg"));
    fs::write(cellar.join("ozzit/3.8.0/INSTALL_RECEIPT.json"), "[]").expect("write");
    let (result, _) = run(&[
        "verify-receipt",
        "--cellar",
        s(&cellar),
        "--formula",
        "ozzit",
        "--formula-file",
        s(&ffile),
        "--github-output",
        s(&out),
    ]);
    assert!(result.is_err_and(|error| error.exit_code() == 1));
    assert!(!out.exists());
}
