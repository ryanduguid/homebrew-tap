//! The README CI table, ported from `test_render_ci_table.py` (offline cases).

mod common;

use ci_tools::{formula, runs, table};
use common::*;
use serde_json::{Value, json};
use std::{fs, path::Path};

const ALPHA: &str = "class Alpha < Formula\n  url \"https://e.com/alpha-1.0.tar.gz\"\n  bottle do\n    sha256 cellar: :any, arm64_tahoe: \"0000000000000000000000000000000000000000000000000000000000000000\"\n    sha256 x86_64_linux: \"1111111111111111111111111111111111111111111111111111111111111111\"\n    sha256 arm64_tahoe: \"2222222222222222222222222222222222222222222222222222222222222222\"\n  end\n    sha256 late: \"3333333333333333333333333333333333333333333333333333333333333333\"\nend\n";
const BETA: &str = "class Beta < Formula\n  url \"https://e.com/beta-2.0.tar.gz\"\nend\n";
const CITATION: &str = "Last verified against [`Test Homebrew formulae` run #3 (`7`)](https://github.com/ryanduguid/homebrew-tap/actions/runs/7) on `2026-12-05T15:43:13Z` (`main` at `0123456`, event `push`, result `success`).";
const TAGS: &str = "`arm64_tahoe`, `x86_64_linux`";

fn split(os: &str, formula: &str, id: u64, poured: bool) -> Value {
    let (p, s) = if poured {
        ("success", "skipped")
    } else {
        ("skipped", "success")
    };
    let steps: Vec<Value> = [
        ("Audit formula", "success"),
        ("Install formula", "success"),
        ("Record install receipt", "success"),
        ("Note poured from bottle", p),
        ("Note built from source", s),
        ("Test formula", "success"),
    ]
    .iter()
    .map(|(name, conclusion)| json!({"name": name, "conclusion": conclusion}))
    .collect();
    json!({"id": id, "run_id": 7, "status": "completed", "conclusion": "success",
           "name": format!("test-formulae ({os}, {formula})"), "steps": steps})
}

fn all_split() -> Vec<Value> {
    vec![
        split("ubuntu-latest", "alpha", 1, true),
        split("macos-latest", "alpha", 2, true),
        split("ubuntu-latest", "beta", 3, false),
        split("macos-latest", "beta", 4, false),
    ]
}

/// A Formula directory, run.json and jobs.json under `root`.
fn tree(root: &Path, run: &Value, jobs: &[Value]) {
    fs::create_dir_all(root.join("Formula")).expect("mkdir");
    fs::write(root.join("Formula/alpha.rb"), ALPHA).expect("write");
    fs::write(root.join("Formula/beta.rb"), BETA).expect("write");
    fs::write(root.join("run.json"), run.to_string()).expect("write");
    fs::write(root.join("jobs.json"), json!({ "jobs": jobs }).to_string()).expect("write");
}

fn table_args(root: &Path, extra: &[&str]) -> Vec<String> {
    let path = |name: &str| s(&root.join(name)).to_owned();
    let mut args = vec!["ci-table".to_owned()];
    for (flag, name) in [
        ("--formula-dir", "Formula"),
        ("--run-json", "run.json"),
        ("--jobs-json", "jobs.json"),
        ("--readme", "README.md"),
    ] {
        args.extend([flag.to_owned(), path(name)]);
    }
    args.extend(extra.iter().map(|arg| (*arg).to_owned()));
    args
}

fn cli(args: &[String]) -> (Result<(), ci_tools::Error>, String) {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    run(&args)
}

fn block(rows: &[&str]) -> String {
    let mut lines = vec![
        CITATION,
        "",
        "| Formula | Version | Audit | Test | Bottle |",
        "| --- | --- | --- | --- | --- |",
    ];
    lines.extend(rows);
    lines.join("\n") + "\n"
}

const PASS: &str = "Pass (Ubuntu, macOS) | Pass (Ubuntu, macOS)";

#[test]
fn renders_split_runs() {
    let alpha_poured = format!("| `alpha` | 1.0 | {PASS} | {TAGS} (poured in CI) |");
    let beta_source = format!("| `beta` | 2.0 | {PASS} | Source only |");
    let mut fallback = all_split();
    fallback[1] = split("macos-latest", "alpha", 2, false);
    let mut missing = all_split();
    missing.remove(2);
    let cases = [
        (all_split(), run_value(), vec![alpha_poured.clone(), beta_source.clone()]),
        (fallback, run_value(), vec![format!("| `alpha` | 1.0 | {PASS} | {TAGS} (Ubuntu poured, macOS source fallback) |"), beta_source.clone()]),
        (missing.clone(), run_value(), vec![alpha_poured.clone(), "| `beta` | 2.0 | Not run (Ubuntu), Pass (macOS) | Not run (Ubuntu), Pass (macOS) | None |".into()]),
    ];
    for (jobs, run_json, rows) in cases {
        let tmp = tempfile::tempdir().expect("tempdir");
        tree(tmp.path(), &run_json, &jobs);
        let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
        assert_eq!(cli(&table_args(tmp.path(), &[])), (Ok(()), block(&rows)));
    }
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut failed = run_value();
    failed["conclusion"] = json!("");
    tree(tmp.path(), &failed, &missing);
    let (result, printed) = cli(&table_args(tmp.path(), &[]));
    assert_eq!(result, Ok(()));
    assert!(printed.contains("result `completed`"), "{printed}");
    assert!(
        printed.contains("| `beta` | 2.0 | Missing (Ubuntu), Pass (macOS) |"),
        "{printed}"
    );
}

#[test]
fn renders_legacy_combined_runs() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let combined = |os: &str, id: u64| {
        json!({"id": id, "run_id": 7, "status": "completed", "conclusion": "success",
               "name": format!("test-formulae ({os})"), "labels": [os],
               "steps": [{"name": "Audit, install and test changed or all formulae", "conclusion": "success"}]})
    };
    tree(
        tmp.path(),
        &run_value(),
        &[combined("ubuntu-latest", 1), combined("macos-latest", 2)],
    );
    let log = "=== Auditing alpha ===\n=== Installing alpha (t) ===\n=== Testing alpha ===\n";
    fs::create_dir(tmp.path().join("logs")).expect("mkdir");
    fs::write(tmp.path().join("logs/1.log"), log).expect("write");
    fs::write(tmp.path().join("logs/2.log"), log).expect("write");
    let logs = s(&tmp.path().join("logs")).to_owned();
    let (result, printed) = cli(&table_args(tmp.path(), &["--logs-dir", &logs]));
    assert_eq!(result, Ok(()));
    assert!(
        printed.contains(&format!(
            "| `alpha` | 1.0 | {PASS} | {TAGS} (unverified in legacy log) |"
        )),
        "{printed}"
    );
    assert!(
        printed.contains(
            "| `beta` | 2.0 | Not run (Ubuntu, macOS) | Not run (Ubuntu, macOS) | None |"
        ),
        "{printed}"
    );
}

#[test]
fn unsafe_rows_are_refused() {
    let run = runs::parse_run(&run_value()).expect("run");
    let good = [
        "alpha",
        "1.0",
        "Pass",
        "Pass",
        "`arm64_tahoe` (poured in CI)",
    ];
    let render = |(cell, value): (usize, &str)| {
        let mut row = good.map(String::from);
        row[cell] = value.to_owned();
        table::render(&run, &[row], "ryanduguid/homebrew-tap", "main")
    };
    assert!(render((1, "1.0")).is_ok());
    for (change, message) in [
        ((0, "Alpha"), "Unsafe formula name: \"Alpha\""),
        (
            (1, "1.0.0|evil"),
            "Unsafe formula version for alpha: \"1.0.0|evil\"",
        ),
        (
            (1, "1.0<!-- tested-in-ci:end -->"),
            "Unsafe formula version for alpha: \"1.0<!-- tested-in-ci:end -->\"",
        ),
        ((2, ""), "row.audit must not be empty"),
        ((2, "`Pass`"), "Unsafe characters in row.audit"),
        ((3, "Pass\u{2028}"), "Unsafe characters in row.test"),
        ((3, "`Pass`"), "Unsafe characters in row.test"),
        ((4, ""), "row.bottle must not be empty"),
        ((4, "[x](y)"), "Unsafe characters in row.bottle"),
    ] {
        assert_eq!(failure(render(change)), message, "{change:?}");
    }
}

#[test]
fn unsafe_runs_are_refused() {
    for (field, value, message) in [
        ("name", json!(""), "run.name must not be empty"),
        ("event", json!("pu`sh"), "Unsafe characters in run.event"),
        (
            "conclusion",
            json!({"a": 1}),
            "Unsafe characters in run.conclusion",
        ),
        (
            "conclusion",
            json!("a\u{2028}b"),
            "Unsafe characters in run.conclusion",
        ),
        (
            "html_url",
            json!("http://x/1"),
            "Unsafe run.html_url: \"http://x/1\"",
        ),
        (
            "html_url",
            json!("https://x\u{a0}y"),
            "Unsafe run.html_url: \"https://x\\u{a0}y\"",
        ),
        ("head_sha", json!("abc"), "Invalid run.head_sha: \"abc\""),
        (
            "head_branch",
            json!("dev"),
            "Run branch \"dev\" != \"main\"",
        ),
    ] {
        let tmp = tempfile::tempdir().expect("tempdir");
        let mut run_json = run_value();
        run_json[field] = value;
        tree(tmp.path(), &run_json, &all_split());
        assert_eq!(
            failure(cli(&table_args(tmp.path(), &[])).0),
            message,
            "{field}"
        );
    }
}

fn readme(block_text: &str) -> String {
    format!(
        "# Tap\n\n<!-- tested-in-ci:start -->\n{block_text}<!-- tested-in-ci:end -->\n\nMore.\n"
    )
}

#[test]
fn write_and_check_the_readme() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path();
    tree(root, &run_value(), &all_split());
    let path = root.join("README.md");
    fs::write(&path, readme("stale\r\n")).expect("write");
    assert_eq!(
        cli(&table_args(root, &["--check"]))
            .0
            .map_err(|e| e.exit_code()),
        Err(1)
    );
    assert_eq!(
        cli(&table_args(root, &["--write"])),
        (Ok(()), String::new())
    );
    let alpha = format!("| `alpha` | 1.0 | {PASS} | {TAGS} (poured in CI) |");
    let beta = format!("| `beta` | 2.0 | {PASS} | Source only |");
    assert_eq!(text(&path), readme(&block(&[&alpha, &beta])));
    assert_eq!(
        cli(&table_args(root, &["--check"])),
        (Ok(()), String::new())
    );
    fs::remove_file(&path).expect("remove");
    assert!(failure(cli(&table_args(root, &["--write"])).0).ends_with("(os error 2)"));
    fs::write(&path, "no markers").expect("write");
    assert!(failure(cli(&table_args(root, &["--check"])).0).starts_with("Expected exactly 1"));
}

/// The citation of the run before the one `run_value` describes.
fn older_citation() -> String {
    CITATION
        .replace("run #3 (`7`)", "run #2 (`6`)")
        .replace("runs/7", "runs/6")
}

#[test]
fn the_pull_request_check_compares_rows_and_ignores_the_cited_run() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path();
    tree(root, &run_value(), &all_split());
    let path = root.join("README.md");
    let alpha = format!("| `alpha` | 1.0 | {PASS} | {TAGS} (poured in CI) |");
    let beta = format!("| `beta` | 2.0 | {PASS} | Source only |");
    let older = older_citation();
    let current = block(&[&alpha, &beta]);
    let check = |text: &str, extra: &[&str]| {
        fs::write(&path, readme(&text.replace(CITATION, &older))).expect("write");
        cli(&table_args(root, extra)).0
    };
    let rows_only = ["--check", "--ignore-citation"];
    // An older cited run beside the latest run's rows passes; the full check refuses it.
    assert_eq!(check(&current, &rows_only), Ok(()));
    assert_eq!(
        failure(check(&current, &["--check"])),
        format!("{}: the CI table differs from the rendered run", s(&path))
    );
    // The push path reads the cited run and checks the structure, as before.
    assert_eq!(cited_run_id_of(&path), "6");
    let formula_dir = root.join("Formula");
    let structure = [
        "ci-table",
        "--check-readme",
        "--readme",
        s(&path),
        "--formula-dir",
        s(&formula_dir),
    ];
    assert_eq!(run(&structure).0, Ok(()));
    // A row that differs from the latest run fails.
    let stale_row = block(&[&alpha, &beta.replace("2.0", "1.9")]);
    assert_eq!(
        failure(check(&stale_row, &rows_only)),
        format!("{}: the CI table differs from the rendered run", s(&path))
    );
}

#[test]
fn the_pull_request_check_still_needs_a_well_formed_citation() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path();
    tree(root, &run_value(), &all_split());
    let path = root.join("README.md");
    let alpha = format!("| `alpha` | 1.0 | {PASS} | {TAGS} (poured in CI) |");
    let beta = format!("| `beta` | 2.0 | {PASS} | Source only |");
    let older = older_citation();
    let current = block(&[&alpha, &beta]);
    let rows_only = ["--check", "--ignore-citation"];
    // The README's citation must cite a run of this repository on the branch.
    for bad in [
        older.replace("ryanduguid/homebrew-tap", "other/tap"),
        older.replace("runs/6", "runs/5"),
        String::new(),
    ] {
        fs::write(&path, readme(&current.replace(CITATION, &bad))).expect("write");
        assert_eq!(
            failure(cli(&table_args(root, &rows_only)).0),
            "Missing or malformed run citation line",
            "{bad}"
        );
    }
    fs::write(&path, readme("")).expect("write");
    assert_eq!(
        failure(cli(&table_args(root, &rows_only)).0),
        "Missing or malformed run citation line"
    );
    for mode in ["--write", "--check-readme"] {
        assert_eq!(
            usage_error(cli(&table_args(root, &[mode, "--ignore-citation"])).0),
            "--ignore-citation needs --check"
        );
    }
}

fn cited_run_id_of(path: &Path) -> String {
    let (result, printed) = run(&["cited-run-id", "--readme", s(path)]);
    assert_eq!(result, Ok(()));
    printed.trim_end().to_owned()
}

#[test]
fn check_readme_mode() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path();
    tree(root, &run_value(), &all_split());
    let path = root.join("README.md");
    let alpha = format!("| `alpha` | 1.0 | {PASS} | {TAGS} (poured in CI) |");
    let beta = format!("| `beta` | 2.0 | {PASS} | Source only |");
    fs::write(&path, readme(&block(&[&alpha, &beta]))).expect("write");
    let check = |extra: &[&str]| {
        let mut args = vec!["ci-table", "--readme", s(&path), "--formula-dir"];
        let formula_dir = root.join("Formula");
        let dir = s(&formula_dir).to_owned();
        args.push(&dir);
        args.extend(extra);
        run(&args).0
    };
    assert_eq!(check(&["--check-readme"]), Ok(()));
    fs::write(root.join("Formula/gamma.rb"), BETA).expect("write");
    assert_eq!(
        failure(check(&["--check-readme"])),
        format!("{}: 1 problem in the CI table", s(&path))
    );
    let older_alpha = alpha.replace("1.0", "0.9");
    fs::write(&path, readme(&block(&[&older_alpha, &beta]))).expect("write");
    assert_eq!(
        failure(check(&["--check-readme"])),
        format!("{}: 2 problems in the CI table", s(&path))
    );
    fs::remove_file(root.join("Formula/gamma.rb")).expect("remove");
    fs::write(&path, readme(&block(&[&alpha, &beta]))).expect("write");
    assert_eq!(
        check(&[
            "--check-readme",
            "--repo",
            "ryanduguid/homebrew-tap",
            "--branch",
            "main"
        ]),
        Ok(())
    );
}

#[test]
fn command_line_modes() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path();
    tree(root, &run_value(), &all_split());
    let readme_path = root.join("README.md");
    fs::write(&readme_path, readme("")).expect("write");
    let mut readonly = fs::metadata(&readme_path).expect("stat").permissions();
    readonly.set_readonly(true);
    fs::set_permissions(&readme_path, readonly).expect("chmod");
    assert_eq!(
        failure(cli(&table_args(root, &["--write"])).0),
        format!(
            "{}: {}",
            s(&readme_path),
            fs::OpenOptions::new()
                .write(true)
                .open(&readme_path)
                .expect_err("read-only file")
        )
    );
    for (extra, message) in [
        (
            vec!["--check", "--write"],
            "choose one of --write, --check and --check-readme",
        ),
        (
            vec!["--check-readme", "--check"],
            "choose one of --write, --check and --check-readme",
        ),
    ] {
        assert_eq!(usage_error(cli(&table_args(root, &extra)).0), message);
    }
    let run_only = ["ci-table", "--run-json", "run.json"].map(String::from);
    assert_eq!(
        usage_error(cli(&run_only).0),
        "--run-json and --jobs-json must be supplied together"
    );
    let jobs_only = ["ci-table", "--jobs-json", "jobs.json"].map(String::from);
    assert_eq!(
        usage_error(cli(&jobs_only).0),
        "--run-json and --jobs-json must be supplied together"
    );
    let mut no_formulae = table_args(root, &[]);
    no_formulae[2] = s(&root.join("absent")).to_owned();
    assert_eq!(
        failure(cli(&no_formulae).0),
        format!("No formula files found in {}", no_formulae[2])
    );
    assert!(failure(formula::load_dir(s(&root.join("run.json")))).starts_with("No formula files"));
}

#[cfg(feature = "live")]
#[test]
fn live_mode_refuses_bad_input_before_any_request() {
    let bad_repo = ["ci-table", "--repo", "bad repo!"].map(String::from);
    assert_eq!(
        failure(cli(&bad_repo).0),
        "Invalid repository name: bad repo!"
    );
    let latest = ["latest-run-id", "--repo", "bad repo!", "--branch", "main"].map(String::from);
    assert_eq!(
        failure(cli(&latest).0),
        "Invalid repository name: bad repo!"
    );
    let no_branch = ["latest-run-id", "--repo", "a/b"].map(String::from);
    assert_eq!(usage_error(cli(&no_branch).0), "--branch is required");
    let zero = ["ci-table", "--run-id", "0"].map(String::from);
    assert_eq!(failure(cli(&zero).0), "Invalid integer for run_id: 0");
    for id in ["5x", " 5", "1_000", ""] {
        let bad_id = ["ci-table", "--run-id", id].map(String::from);
        assert_eq!(
            usage_error(cli(&bad_id).0),
            format!("--run-id must be an integer, not {id:?}")
        );
    }
}

#[cfg(not(feature = "live"))]
#[test]
fn offline_build_refuses_live_mode_and_checks_run_id_syntax() {
    let live_table = ["ci-table", "--repo", "ryanduguid/homebrew-tap"].map(String::from);
    assert_eq!(
        failure(cli(&live_table).0),
        "live mode needs the default `live` feature; pass --run-json and --jobs-json"
    );
    let latest = ["latest-run-id", "--repo", "a/b", "--branch", "main"].map(String::from);
    assert_eq!(usage_error(cli(&latest).0), "unknown command latest-run-id");
    let bad_id = ["ci-table", "--run-id", "5x"].map(String::from);
    assert_eq!(
        usage_error(cli(&bad_id).0),
        "--run-id must be an integer, not \"5x\""
    );
}

const ROWS: [&str; 2] = [
    "| `alpha` | 1.0 | Pass (Ubuntu, macOS) | Pass (Ubuntu, macOS) | `arm64_tahoe`, `x86_64_linux` (poured in CI) |",
    "| `beta` | 2.0 | Pass | Pass | Source only |",
];

fn formulas() -> Vec<formula::Formula> {
    vec![
        formula::parse_text("alpha", ALPHA, "a").expect("parses"),
        formula::parse_text("beta", BETA, "b").expect("parses"),
    ]
}

fn check(text: &str) -> Vec<String> {
    table::check_readme(text, &formulas(), "ryanduguid/homebrew-tap", "main")
}

/// (text to replace once, replacement, expected errors) for `check`.
const STRUCTURE_CASES: [(&str, &str, &[&str]); 17] = [
    (
        "<!-- tested-in-ci:end -->",
        "",
        &[
            "Expected exactly 1 <!-- tested-in-ci:start --> and 1 <!-- tested-in-ci:end -->, found 1 and 0",
        ],
    ),
    (
        "(`7`)",
        "(`8`)",
        &["Missing or malformed run citation line"],
    ),
    (
        "(`main`",
        "(`dev`",
        &["Missing or malformed run citation line"],
    ),
    (
        "ryanduguid/homebrew-tap/actions",
        "a/b/actions",
        &["Missing or malformed run citation line"],
    ),
    (
        ").\n\n|",
        ").\nx\n|",
        &["Missing blank line between citation and CI table header"],
    ),
    (
        "| Version |",
        "| Ver |",
        &["Missing or malformed Tested in CI Markdown table header"],
    ),
    (
        "| `beta` |",
        "`beta` |",
        &[
            "Malformed table row: `beta` | 2.0 | Pass | Pass | Source only |",
            "Table formula list does not match Formula directory",
        ],
    ),
    (
        "| `beta` |",
        "| beta |",
        &[
            "Malformed table row: | beta | 2.0 | Pass | Pass | Source only |",
            "Table formula list does not match Formula directory",
        ],
    ),
    (
        "| `beta` |",
        "| ` ` |",
        &[
            "Malformed table row: | ` ` | 2.0 | Pass | Pass | Source only |",
            "Table formula list does not match Formula directory",
        ],
    ),
    (
        "| Pass | Pass |",
        "|  | Pass |",
        &[
            "Empty table cell in row: | `beta` | 2.0 |  | Pass | Source only |",
            "audit must not be empty in row: | `beta` | 2.0 |  | Pass | Source only |",
        ],
    ),
    (
        "| Pass | Pass |",
        "| Pass | Pass* |",
        &["Unsafe characters in test in row: | `beta` | 2.0 | Pass | Pass* | Source only |"],
    ),
    (
        "Source only",
        "Source <only>",
        &[
            "Unsafe characters in bottle in row: | `beta` | 2.0 | Pass | Pass | Source <only> |",
            "Bottle mismatch for beta: table has \"Source <only>\", formula declares no bottles",
        ],
    ),
    (
        "`arm64_tahoe`, `x86_64_linux` (poured in CI)",
        "`arm64_tahoe` (poured in CI)",
        &[
            "Bottle mismatch for alpha: table has \"`arm64_tahoe` (poured in CI)\", formula declares `arm64_tahoe`, `x86_64_linux`",
        ],
    ),
    (
        "| Source only |",
        "| `arm64_tahoe` (poured in CI) |",
        &[
            "Bottle mismatch for beta: table has \"`arm64_tahoe` (poured in CI)\", formula declares no bottles",
        ],
    ),
    (
        "| 2.0 |",
        "| 3.0 |",
        &["Version mismatch for beta: table has \"3.0\", formula has \"2.0\""],
    ),
    (
        "| `beta` |",
        "| `Beta` |",
        &[
            "Unsafe formula name: \"Beta\" in row: | `Beta` | 2.0 | Pass | Pass | Source only |",
            "Table formulas must be unique and sorted by name",
            "Table references unknown formulas: [\"Beta\"]",
            "Table formula list does not match Formula directory",
        ],
    ),
    (
        "`alpha`",
        "`zeta`",
        &[
            "Table formulas must be unique and sorted by name",
            "Table references unknown formulas: [\"zeta\"]",
            "Table formula list does not match Formula directory",
        ],
    ),
];

#[test]
fn readme_structure_checks() {
    let good = readme(&block(&ROWS));
    assert_eq!(check(&good), Vec::<String>::new());
    for (old, new, expected) in STRUCTURE_CASES {
        assert!(good.contains(old), "{old}");
        assert_eq!(check(&good.replacen(old, new, 1)), expected, "{old}");
    }
    let reversed = "<!-- tested-in-ci:end --><!-- tested-in-ci:start -->";
    assert_eq!(
        check(reversed),
        ["<!-- tested-in-ci:end --> appears before <!-- tested-in-ci:start -->"]
    );
    let short = readme(&format!("{CITATION}\n\n"));
    assert_eq!(check(&short), ["CI table block is incomplete"]);
    let missing_row = readme(&block(&ROWS[..1]));
    assert_eq!(
        check(&missing_row),
        ["Table formula list does not match Formula directory"]
    );
}

#[test]
fn cited_run_ids() {
    let good = readme(&block(&ROWS));
    assert_eq!(table::cited_run_id(&good), Ok("7".into()));
    let zeros = good
        .replace("(`7`)", "(`007`)")
        .replace("runs/7", "runs/007");
    assert_eq!(table::cited_run_id(&zeros), Ok("7".into()));
    let zero = good.replace("(`7`)", "(`00`)").replace("runs/7", "runs/00");
    assert_eq!(table::cited_run_id(&zero), Ok("0".into()));
    assert_eq!(
        failure(table::cited_run_id(&readme(""))),
        "Missing run citation line"
    );
    let mismatch = good.replace("(`7`)", "(`8`)");
    assert!(
        failure(table::cited_run_id(&mismatch))
            .starts_with("Malformed run citation line: \"Last verified")
    );
    assert!(failure(table::cited_run_id("none")).starts_with("Expected exactly 1"));
    assert!(failure(table::replace_block("none", "x")).starts_with("Expected exactly 1"));

    let tmp = tempfile::tempdir().expect("tempdir");
    let path = tmp.path().join("README.md");
    fs::write(&path, good).expect("write");
    assert_eq!(
        run(&["cited-run-id", "--readme", s(&path)]),
        (Ok(()), "7\n".into())
    );
    assert!(
        failure(run(&["cited-run-id", "--readme", s(&tmp.path().join("x"))]).0)
            .ends_with("(os error 2)")
    );
}
