//! Command-line parsing, which follows argparse; `test_module_main_guard` is ported
//! as `help_exits_zero`.

mod common;

use ci_tools::Error;
use common::*;
use std::{fs, process::Command};

#[test]
fn help_exits_zero() {
    let output = Command::new(env!("CARGO_BIN_EXE_ci-tools"))
        .arg("--help")
        .output()
        .expect("runs");
    assert_eq!(output.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&output.stdout).contains("{verify-receipt,select-matrix}"));

    let (result, out) = run(&["-h", "nope"]);
    assert_eq!(result, Ok(()));
    assert!(out.ends_with(
        "{verify-receipt,select-matrix} ...

Homebrew workflow CI helpers.
"
    ));

    let (result, out) = run(&["select-matrix", "--he"]);
    assert_eq!(result, Ok(()));
    assert!(out.starts_with(
        "usage: ci-tools select-matrix [-h] --formula-dir FORMULA_DIR [--changed-paths-file"
    ));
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
            "FileNotFoundError: [Errno 2] No such file or directory: '{}'\n",
            missing.display()
        )
    );

    let output = Command::new(env!("CARGO_BIN_EXE_ci-tools"))
        .output()
        .expect("runs");
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        "usage: ci-tools [-h] ...\nci-tools: error: the following arguments are required: command\n"
    );
}

#[test]
fn argparse_errors() {
    let cases: [(&[&str], &str); 11] = [
        (
            &["nope"],
            "argument command: invalid choice: 'nope' (choose from 'verify-receipt', 'select-matrix')",
        ),
        (
            &[
                "--x",
                "select-matrix",
                "--formula-dir",
                "F",
                "--ci-changed",
                "true",
                "--github-output",
                "o",
                "extra",
            ],
            "unrecognized arguments: --x extra",
        ),
        (
            &["--", "select-matrix"],
            "argument command: invalid choice: '--' (choose from 'verify-receipt', 'select-matrix')",
        ),
        (
            &["select-matrix", "--formula-dir"],
            "argument --formula-dir: expected one argument",
        ),
        (
            &["select-matrix", "--formula-dir", "--ci-changed", "true"],
            "argument --formula-dir: expected one argument",
        ),
        (
            &["select-matrix", "--ci-changed", "maybe"],
            "argument --ci-changed: invalid choice: 'maybe' (choose from 'true', 'false')",
        ),
        (
            &["select-matrix", "--ci-changed", "true"],
            "the following arguments are required: --formula-dir, --github-output",
        ),
        (
            &["verify-receipt", "--form", "x"],
            "ambiguous option: --form could match --formula, --formula-file",
        ),
        (
            &["verify-receipt", "--form=x"],
            "ambiguous option: --form=x could match --formula, --formula-file",
        ),
        (
            &[
                "select-matrix",
                "--bogus",
                "--formula-dir",
                "F",
                "--ci-changed",
                "true",
                "--github-output",
                "o",
                "--",
                "--x",
            ],
            "unrecognized arguments: --bogus -- --x",
        ),
        (
            &[
                "select-matrix",
                "--formula-dir",
                "F",
                "--ci-changed",
                "true",
                "--github-output",
                "o",
                "-",
            ],
            "unrecognized arguments: -",
        ),
    ];
    for (args, expected) in cases {
        assert_eq!(usage_error(run(args).0), expected, "{args:?}");
    }
}

#[test]
fn option_values_follow_argparse() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path();
    // A negative number, a value with a space and an abbreviation are accepted;
    // the directories do not exist, so nothing is selected.
    for dir in ["-1", "-x y", "-.5"] {
        let out = root.join("out");
        let (result, _) = run(&[
            "select-matrix",
            "--formula-d",
            dir,
            "--ci-changed=true",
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
        "true",
        "--github-output",
        s(&blocked),
    ]);
    assert_eq!(
        result.map_err(|error| error.to_string()),
        Err(format!(
            "FileNotFoundError: [Errno 2] No such file or directory: '{}'",
            blocked.display()
        ))
    );
}

#[test]
fn failures_print_the_python_exception_line() {
    assert_eq!(Error::Value("v".into()).to_string(), "ValueError: v");
    assert_eq!(Error::Type("t".into()).to_string(), "TypeError: t");
    assert_eq!(Error::Type("t".into()).exit_code(), 1);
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
        Err(Error::Io(
            "OSError: [Errno 32] Broken pipe: '<stdout>'".into()
        ))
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
    assert!(result.is_err_and(|error| error.to_string().starts_with("FileNotFoundError")));

    let fdir = root.join("Formula");
    fs::create_dir_all(fdir.join("dir.rb")).expect("mkdir");
    let (result, _) = run(&[
        "select-matrix",
        "--formula-dir",
        s(&fdir),
        "--ci-changed",
        "true",
        "--github-output",
        s(&out),
    ]);
    assert!(result.is_err_and(|error| error.to_string().starts_with("IsADirectoryError")));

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
