//! Ported from `test_ci_workflow_helpers.py` (the `verify-receipt` cases).

mod common;

use ci_tools::receipt::verify;
use common::*;
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::{symlink, symlink as symlink_file};
#[cfg(windows)]
use std::os::windows::fs::{symlink_dir as symlink, symlink_file};

#[test]
fn verify_receipt_valid_and_cli_outputs() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path();
    let (cellar, ffile) = receipt_tree(root, "ozzit", "3.8.0", Some("3.8.0_1"), "true", None);
    let out_file = root.join("github_output");
    let (result, _) = run(&[
        "verify-receipt",
        "--cellar",
        s(&cellar),
        "--formula",
        "ozzit",
        "--formula-file",
        s(&ffile),
        "--github-output",
        s(&out_file),
    ]);
    assert_eq!(result, Ok(()));
    assert_eq!(text(&out_file), "poured=true\n");

    let (cellar2, ffile2) = receipt_tree(
        &root.join("src"),
        "alpha",
        "1.0.0",
        None,
        "false",
        Some(
            r#"{"tap": "ryanduguid/tap", "path": "C:\\tap\\Formula\\alpha.rb", "versions": {"stable": "1.0.0"}}"#,
        ),
    );
    let out2 = root.join("github_output_2");
    let (result, _) = run(&[
        "verify-receipt",
        "--cellar",
        s(&cellar2),
        "--formula",
        "alpha",
        "--formula-file",
        s(&ffile2),
        "--github-output",
        s(&out2),
    ]);
    assert_eq!(result, Ok(()));
    assert_eq!(text(&out2), "poured=false\n");
}

#[test]
fn verify_receipt_rejects_symlinks() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path();
    let (cellar, _) = default_tree(root);

    let sym_cellar = root.join("CellarLink");
    symlink(&cellar, &sym_cellar).expect("symlink");
    assert_eq!(
        failure(verify(s(&sym_cellar), "ozzit", "3.8.0", "ryanduguid/tap")),
        format!(
            "Expected non-symlink cellar directory: {}",
            sym_cellar.display()
        )
    );

    let sym_fdir_cellar = root.join("CellarFLink");
    fs::create_dir(&sym_fdir_cellar).expect("mkdir");
    symlink(cellar.join("ozzit"), sym_fdir_cellar.join("ozzit")).expect("symlink");
    assert!(
        failure(verify(
            s(&sym_fdir_cellar),
            "ozzit",
            "3.8.0",
            "ryanduguid/tap"
        ))
        .starts_with("Expected non-symlink formula directory: ")
    );

    let sym_ver_cellar = root.join("CellarVerLink");
    fs::create_dir_all(sym_ver_cellar.join("ozzit")).expect("mkdir");
    fs::create_dir_all(sym_ver_cellar.join("other/1.0.0")).expect("mkdir");
    fs::write(
        sym_ver_cellar.join("other/1.0.0/INSTALL_RECEIPT.json"),
        r#"{"poured_from_bottle": true}"#,
    )
    .expect("write");
    symlink(
        sym_ver_cellar.join("other/1.0.0"),
        sym_ver_cellar.join("ozzit/3.8.0"),
    )
    .expect("symlink");
    assert!(
        failure(verify(
            s(&sym_ver_cellar),
            "ozzit",
            "3.8.0",
            "ryanduguid/tap"
        ))
        .starts_with("Expected non-symlink version directory: ")
    );
}

#[test]
fn verify_receipt_rejects_a_symlinked_receipt() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let sym_rcpt = tmp.path().join("SymRcpt");
    let (c_sym, _) = default_tree(&sym_rcpt);
    let rcpt_file = c_sym.join("ozzit/3.8.0/INSTALL_RECEIPT.json");
    let other_json = sym_rcpt.join("other.json");
    fs::copy(&rcpt_file, &other_json).expect("copy");
    fs::remove_file(&rcpt_file).expect("unlink");
    symlink_file(&other_json, &rcpt_file).expect("symlink");
    assert!(
        failure(verify(s(&c_sym), "ozzit", "3.8.0", "ryanduguid/tap"))
            .starts_with("Expected non-symlink receipt file: ")
    );
}

#[test]
fn verify_receipt_rejects_missing_and_mismatched_kegs() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path();
    let (cellar, ffile) = default_tree(root);
    let missing = root.join("MissingCellar");
    assert_eq!(
        failure(verify(s(&missing), "ozzit", "3.8.0", "ryanduguid/tap")),
        format!(
            "Expected non-symlink cellar directory: {}",
            missing.display()
        )
    );

    let empty_cellar = root.join("EmptyCellar");
    fs::create_dir_all(empty_cellar.join("ozzit")).expect("mkdir");
    let message = failure(verify(s(&empty_cellar), "ozzit", "3.8.0", "ryanduguid/tap"));
    assert!(
        message.starts_with("Expected 1 version directory under ")
            && message.ends_with(", found 0")
    );

    let bad_ver = root.join("BadVerCellar");
    fs::create_dir_all(bad_ver.join("ozzit/3.7.0")).expect("mkdir");
    assert_eq!(
        failure(verify(s(&bad_ver), "ozzit", "3.8.0", "ryanduguid/tap")),
        "Unexpected version directory \"3.7.0\" for ozzit 3.8.0"
    );

    let (result, _) = run(&[
        "verify-receipt",
        "--cellar",
        s(&cellar),
        "--formula",
        "wrong-name",
        "--formula-file",
        s(&ffile),
        "--github-output",
        s(&root.join("unused")),
    ]);
    assert_eq!(failure(result), "formula mismatch: wrong-name != ozzit");
    assert!(!root.join("unused").exists());
}

const SOURCE_CASES: [(&str, &str); 6] = [
    ("\"not-a-dict\"", "Receipt tap mismatch for ozzit"),
    (
        r#"{"tap": "homebrew/core", "path": "/x/ozzit.rb", "versions": {"stable": "3.8.0"}}"#,
        "Receipt tap mismatch for ozzit",
    ),
    (
        r#"{"tap": "ryanduguid/tap", "path": 123, "versions": {"stable": "3.8.0"}}"#,
        "Receipt source path mismatch for ozzit: 123",
    ),
    (
        r#"{"tap": "ryanduguid/tap", "path": "/x/other.rb", "versions": {"stable": "3.8.0"}}"#,
        "Receipt source path mismatch for ozzit: \"/x/other.rb\"",
    ),
    (
        r#"{"tap": "ryanduguid/tap", "path": "/x/ozzit.rb", "versions": null}"#,
        "Receipt version mismatch for ozzit",
    ),
    (
        r#"{"tap": "ryanduguid/tap", "path": "/x/ozzit.rb", "versions": {"stable": "3.9.0"}}"#,
        "Receipt version mismatch for ozzit",
    ),
];

#[test]
fn verify_receipt_rejects_corrupt_json_and_source_claims() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path();
    let (bad_json_c, _) = default_tree(&root.join("listjson"));
    let receipt = bad_json_c.join("ozzit/3.8.0/INSTALL_RECEIPT.json");
    fs::write(&receipt, "[]").expect("write");
    let resolved = fs::canonicalize(&receipt).expect("resolve");
    assert_eq!(
        failure(verify(s(&bad_json_c), "ozzit", "3.8.0", "ryanduguid/tap")),
        format!("Expected JSON object in receipt: {}", resolved.display())
    );

    let (c_bad_poured, _) = receipt_tree(
        &root.join("bad_poured"),
        "ozzit",
        "3.8.0",
        None,
        r#""yes""#,
        None,
    );
    assert!(
        failure(verify(s(&c_bad_poured), "ozzit", "3.8.0", "ryanduguid/tap"))
            .ends_with(": \"yes\"")
    );

    for (idx, (source, expected)) in SOURCE_CASES.iter().enumerate() {
        let (c_case, _) = receipt_tree(
            &root.join(format!("c{idx}")),
            "ozzit",
            "3.8.0",
            None,
            "true",
            Some(source),
        );
        assert_eq!(
            failure(verify(s(&c_case), "ozzit", "3.8.0", "ryanduguid/tap")),
            *expected,
            "case {idx}"
        );
    }
}

#[test]
fn verify_receipt_reports_missing_fields_bad_json_and_unsafe_metadata() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path();
    let (cellar, _) = default_tree(root);
    let receipt = cellar.join("ozzit/3.8.0/INSTALL_RECEIPT.json");

    fs::write(&receipt, r#"{"source": {}}"#).expect("write");
    assert!(failure(verify(s(&cellar), "ozzit", "3.8.0", "ryanduguid/tap")).ends_with(": missing"));

    fs::write(
        &receipt,
        r#"{"poured_from_bottle": true, "source": {"tap": "ryanduguid/tap"}}"#,
    )
    .expect("write");
    assert_eq!(
        failure(verify(s(&cellar), "ozzit", "3.8.0", "ryanduguid/tap")),
        "Receipt source path mismatch for ozzit: missing"
    );

    fs::write(&receipt, "{").expect("write");
    assert!(
        failure(verify(s(&cellar), "ozzit", "3.8.0", "ryanduguid/tap"))
            .ends_with("INSTALL_RECEIPT.json: EOF while parsing an object at line 1 column 1")
    );

    assert_eq!(
        failure(verify(s(&cellar), "Bad", "3.8.0", "ryanduguid/tap")),
        "Unsafe formula name: \"Bad\""
    );
}

#[cfg(unix)]
#[test]
fn verify_receipt_reports_an_unreadable_keg() {
    use ci_tools::Error;
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().expect("tempdir");
    let (cellar, _) = default_tree(tmp.path());
    let keg = fs::canonicalize(cellar.join("ozzit")).expect("resolve");
    fs::set_permissions(&keg, fs::Permissions::from_mode(0o000)).expect("chmod");
    let result = verify(s(&cellar), "ozzit", "3.8.0", "ryanduguid/tap");
    fs::set_permissions(&keg, fs::Permissions::from_mode(0o755)).expect("chmod");
    assert_eq!(
        result,
        Err(Error::Failed(format!(
            "{}: Permission denied (os error 13)",
            keg.display()
        )))
    );
}

#[test]
fn verify_receipt_refuses_a_second_keg_entry() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let (cellar, _) = default_tree(tmp.path());
    let keg = fs::canonicalize(cellar.join("ozzit")).expect("resolve");
    fs::write(keg.join(".DS_Store"), "").expect("write");
    assert_eq!(
        failure(verify(s(&cellar), "ozzit", "3.8.0", "ryanduguid/tap")),
        format!(
            "Expected 1 version directory under {}, found 2",
            keg.display()
        )
    );
}

#[test]
fn verify_receipt_reads_the_last_duplicate_key() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let (cellar, _) = default_tree(tmp.path());
    let receipt = cellar.join("ozzit/3.8.0/INSTALL_RECEIPT.json");
    let good =
        r#"{"tap": "ryanduguid/tap", "path": "/x/ozzit.rb", "versions": {"stable": "3.8.0"}}"#;
    let bad = r#"{"tap": "homebrew/core", "path": "/x/ozzit.rb", "versions": {"stable": "3.8.0"}}"#;
    let body = |first: &str, second: &str| {
        format!(r#"{{"poured_from_bottle": false, "source": {first}, "source": {second}}}"#)
    };
    fs::write(&receipt, body(bad, good)).expect("write");
    assert_eq!(
        verify(s(&cellar), "ozzit", "3.8.0", "ryanduguid/tap"),
        Ok(false)
    );
    fs::write(&receipt, body(good, bad)).expect("write");
    assert_eq!(
        failure(verify(s(&cellar), "ozzit", "3.8.0", "ryanduguid/tap")),
        "Receipt tap mismatch for ozzit"
    );
}

#[test]
fn verify_receipt_source_path_takes_the_last_name() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let (cellar, _) = default_tree(tmp.path());
    let receipt = cellar.join("ozzit/3.8.0/INSTALL_RECEIPT.json");
    let write = |path: &str| {
        let source = format!(
            r#"{{"tap": "ryanduguid/tap", "path": "{path}", "versions": {{"stable": "3.8.0"}}}}"#
        );
        fs::write(
            &receipt,
            format!(r#"{{"poured_from_bottle": true, "source": {source}}}"#),
        )
        .expect("write");
    };
    write("/x/ozzit.rb/..");
    assert_eq!(
        failure(verify(s(&cellar), "ozzit", "3.8.0", "ryanduguid/tap")),
        "Receipt source path mismatch for ozzit: \"/x/ozzit.rb/..\""
    );
    write("/x/ozzit.rb/");
    assert_eq!(
        verify(s(&cellar), "ozzit", "3.8.0", "ryanduguid/tap"),
        Ok(true)
    );
}

#[test]
fn verify_receipt_refuses_nan() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let (cellar, _) = default_tree(tmp.path());
    let receipt = cellar.join("ozzit/3.8.0/INSTALL_RECEIPT.json");
    fs::write(&receipt, r#"{"poured_from_bottle": true, "x": NaN}"#).expect("write");
    assert!(
        failure(verify(s(&cellar), "ozzit", "3.8.0", "ryanduguid/tap")).contains("expected value")
    );
}
