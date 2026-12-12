//! Ported from `test_ci_workflow_helpers.py` (the `select-matrix` cases).

mod common;

use ci_tools::matrix;
use common::*;
use std::{fs, path::Path};

fn select(fdir: &Path, changed: &[&str], ci_changed: bool) -> Vec<String> {
    matrix::select(fdir, changed, ci_changed).expect("selects")
}

/// The Python test's formula tree: a deleted base, a cycle and a rename.
fn sample_tree(root: &Path) -> std::path::PathBuf {
    let fdir = root.join("Formula");
    fs::create_dir(&fdir).expect("mkdir");
    fs::write(
        fdir.join("ext-a.rb"),
        "depends_on \"ryanduguid/tap/deleted-base\"\ndepends_on \"ext-b\"\n",
    )
    .expect("write");
    fs::write(fdir.join("ext-b.rb"), "depends_on \"ext-a\"\n").expect("write");
    fs::write(fdir.join("consumer.rb"), "depends_on \"old-name\"\n").expect("write");
    fs::write(fdir.join("new-name.rb"), "url \"https://x/1.0.0.tar.gz\"\n").expect("write");
    fs::write(
        fdir.join("unrelated.rb"),
        "url \"https://x/1.0.0.tar.gz\"\n",
    )
    .expect("write");

    fdir
}

#[test]
fn select_formulae_handles_deletes_renames_cycles() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let fdir = sample_tree(tmp.path());
    assert_eq!(
        select(
            &fdir,
            &["Formula/deleted-base.rb", "", "Formula/deleted-base.rb"],
            false
        ),
        ["ext-a", "ext-b"]
    );
    assert_eq!(
        select(
            &fdir,
            &["Formula/old-name.rb", "Formula/new-name.rb"],
            false
        ),
        ["consumer", "new-name"]
    );
    assert_eq!(
        select(&fdir, &[], true),
        ["consumer", "ext-a", "ext-b", "new-name", "unrelated"]
    );
}

#[test]
fn select_matrix_cli_writes_outputs() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path();
    let fdir = sample_tree(root);
    let changed = root.join("changed.txt");
    fs::write(&changed, "").expect("write");
    let out_empty = root.join("out_empty");
    let (result, _) = run(&[
        "select-matrix",
        "--formula-dir",
        s(&fdir),
        "--changed-paths-file",
        s(&changed),
        "--ci-changed",
        "false",
        "--github-output",
        s(&out_empty),
    ]);
    assert_eq!(result, Ok(()));
    assert_eq!(
        text(&out_empty),
        "matrix={\"include\": []}\nhas_work=false\n"
    );

    let out_all = root.join("out_all");
    let (result, _) = run(&[
        "select-matrix",
        "--formula-dir",
        s(&fdir),
        "--ci-changed",
        "true",
        "--github-output",
        s(&out_all),
    ]);
    assert_eq!(result, Ok(()));
    let written = text(&out_all);
    assert!(written.ends_with("has_work=true\n"));
    assert!(written.starts_with(
        "matrix={\"include\": [{\"os\": \"ubuntu-latest\", \"formula\": \"consumer\"}, "
    ));
    assert!(written.contains("{\"os\": \"macos-latest\", \"formula\": \"unrelated\"}]}\n"));
}

#[test]
fn select_matrix_reads_changed_lines_and_appends() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path();
    let fdir = root.join("Formula");
    fs::create_dir(&fdir).expect("mkdir");
    fs::write(fdir.join("a.rb"), "").expect("write");
    fs::write(fdir.join("b.rb"), "depends_on 'a'\n").expect("write");
    fs::write(fdir.join("notes.txt"), "").expect("write");
    let changed = root.join("changed.txt");
    fs::write(&changed, "  Formula/a.rb \r\n\r\n").expect("write");
    let out = root.join("out");
    fs::write(&out, "earlier=1\n").expect("write");
    let (result, _) = run(&[
        "select-matrix",
        "--formula-dir",
        s(&fdir),
        "--changed-paths-file",
        s(&changed),
        "--ci-changed",
        "false",
        "--github-output",
        s(&out),
    ]);
    assert_eq!(result, Ok(()));
    assert_eq!(
        text(&out),
        "earlier=1\nmatrix={\"include\": [{\"os\": \"ubuntu-latest\", \"formula\": \"a\"}, \
         {\"os\": \"ubuntu-latest\", \"formula\": \"b\"}, {\"os\": \"macos-latest\", \"formula\": \"a\"}, \
         {\"os\": \"macos-latest\", \"formula\": \"b\"}]}\nhas_work=true\n"
    );
}

#[test]
fn select_matrix_missing_dir_and_unreadable_formula() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path();
    // Every formula is due, so none found is a fault; with only changes due it
    // means nothing changed.
    assert_eq!(
        failure(matrix::select(&root.join("absent"), &[], true)),
        format!("no formulae found in {}", root.join("absent").display())
    );
    assert!(select(&root.join("absent"), &["Formula/a.rb"], false).is_empty());

    let fdir = root.join("Formula");
    fs::create_dir_all(fdir.join("dir.rb")).expect("mkdir");
    assert_eq!(
        failure(matrix::select(&fdir, &[], true)),
        format!(
            "{}: {}",
            fdir.join("dir.rb").display(),
            fs::read(fdir.join("dir.rb")).expect_err("directory")
        )
    );
}

#[test]
fn outputs_escape_names_as_json_dumps_does() {
    assert_eq!(
        matrix::outputs(&["é\"x".to_owned()]),
        "matrix={\"include\": [{\"os\": \"ubuntu-latest\", \"formula\": \"\\u00e9\\\"x\"}, \
         {\"os\": \"macos-latest\", \"formula\": \"\\u00e9\\\"x\"}]}\nhas_work=true\n"
    );
}
