//! Helpers the tap's workflows run, ported from the retired Python helpers in `.github/scripts`
//! and the retired Ruby LCOV merger `.github/coverage/report.rb`.
//!
//! # Porting notes
//!
//! Exit codes, stdout and every byte written to `GITHUB_OUTPUT` match the
//! Python helper for the command lines the workflows pass: exit 0 on success,
//! 1 on a failure, 2 on a command-line error. Stderr is this crate's own
//! one-line message, not Python's traceback or argparse wording, and `--help`
//! prints a short usage line.
//!
//! Options are full flag names, each followed by its value as the next
//! argument. Anything else exits 2, including what argparse accepted: unique
//! prefixes (`--formula-d`), `--opt=value`, `--`, a repeated option and an
//! option before the command.
//!
//! Inputs the Python accepted and this crate refuses (stricter, never looser):
//! - `select-matrix --ci-changed true` that finds no formula exits 1. Python
//!   wrote `has_work=false`, and the `test-formulae` aggregator then passed
//!   with nothing tested. With `--ci-changed false` an empty selection still
//!   means no formula changed and stays a silent `has_work=false`.
//! - A formula URL whose host contains `[` or `]`, or any non-ASCII character.
//!   Python refused unbalanced brackets, bracketed hosts that are not IPv6 or
//!   IPvFuture literals (`https://[notipv6]/x-1.0.tar.gz`) and non-ASCII hosts
//!   that NFKC-normalise to `/?#@:` (U+2100 `℀`), and accepted valid bracketed
//!   literals (`https://[::1]/x-1.0.tar.gz`) and other non-ASCII hosts. Both
//!   now refuse, so every URL Python refused is still refused.
//! - Receipts containing `NaN`, `Infinity` or `-Infinity`, lone surrogate
//!   escapes such as `"\ud800"`, or nesting deeper than 128 levels (serde_json
//!   refuses them; Python's `json` read them). Homebrew writes none of these.
//! - A command-line argument that is not UTF-8 exits 2 with a usage message.
//! - `ci-table` and `cited-run-id`, from `render_ci_table.py`: a README
//!   citation with digits other than ASCII `0-9` (Python's `\d` took any
//!   script's digits); a run `created_at` outside the extended ISO 8601 forms
//!   `YYYY-MM-DD[T ]HH[:MM[:SS[.f]]]` with `Z` or an offset of hours, minutes
//!   and whole seconds (Python's `fromisoformat` also took basic, week-date and
//!   other-separator forms), or whose UTC year falls outside 1000 to 9999; a
//!   run `conclusion` or `status` that is a JSON float, array or object (Python
//!   printed its `str()` into the table); and an integer field beyond 64 bits.
//! - `ci-table` live mode, from `github_runs` and `https_safe`: a `--run-id`
//!   with spaces, underscores or non-ASCII digits, or beyond 64 bits (usage
//!   error); a first request to any host but `api.github.com` (every URL is
//!   built for it); a redirect to a relative path that does not start with
//!   `/`, to a scheme other than lowercase `https`, to a bracketed host, to a
//!   host with characters other than ASCII letters, digits, `.`, `-` and `_`,
//!   or to a host whose last label is all digits or `0x` and hex digits
//!   (Python refused only the forms `inet_aton` reads); a resolved address
//!   outside IPv6 global unicast (`2000::/3`, less `2001::/23`, `2001:db8::/32`
//!   and `2002::/16`) or in `192.0.0.0/24` or `192.88.99.0/24`; blob content
//!   with characters other than base64, padding and line breaks, or with
//!   incorrect padding; and a request taking over 5 minutes in all.
//!
//! - `formula-coverage-report`, from `.github/coverage/report.rb`: skips
//!   non-file `*.lcov` entries and dot-prefixed paths, avoids recursing into
//!   symlinked directories, checks `DA:` integers against `u64` with saturating
//!   addition (where Ruby used arbitrary-precision `Integer`), reports missing
//!   `--formula-dir` as an I/O error, and prints a structured error instead of
//!   Ruby's `KeyError` on an unknown `SF:` formula path.
//!
//! One output differs: a formula file name that is not UTF-8 appears in the
//! `select-matrix` output with U+FFFD where Python wrote a `\udcXX` escape.
//! Such a formula fails later in both versions (brew and the name check refuse
//! it).
//!
//! Live mode (`ci-table` without `--run-json`, and `latest-run-id`) needs the
//! default `live` feature, which brings in the HTTPS client. The formula test
//! jobs build with `--no-default-features`.
//!
//! # The pull request check
//!
//! On a pull request, `ci.yml` runs `ci-table --check --ignore-citation`
//! against `latest-run-id`, so a merge to `main` no longer turns every open
//! pull request red until the README is refreshed. Any API reply without a
//! qualifying run (other than an empty `workflow_runs` list with
//! `total_count` 0) fails the check, where the Python fell back to the
//! structure check.

pub mod bottles;
pub mod bump;
pub mod coverage;
pub mod eval;
pub mod formula;
#[cfg(feature = "live")]
pub mod https;
#[cfg(feature = "live")]
pub mod live;
pub mod matrix;
pub mod py;
pub mod receipt;
pub mod runs;
pub mod table;

use std::{
    collections::HashMap,
    fmt,
    fs::{self, OpenOptions},
    io::Write,
    path::Path,
};

const HELP: [&str; 2] = ["-h", "--help"];

/// A failure: a command-line error exits 2, anything else 1.
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Failed(String),
    Usage(String),
}

impl Error {
    pub fn exit_code(&self) -> u8 {
        match self {
            Error::Failed(_) => 1,
            Error::Usage(_) => 2,
        }
    }
}

pub(crate) fn fail<T>(message: String) -> Result<T, Error> {
    Err(Error::Failed(message))
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Failed(message) => write!(f, "ci-tools: {message}"),
            Error::Usage(message) => write!(f, "ci-tools: usage error: {message}"),
        }
    }
}

/// How an option takes its value.
#[derive(Clone, Copy)]
enum Arg {
    Required,
    Optional,
    /// Required, and one of these values.
    Choice(&'static [&'static str]),
    /// A flag that takes no value.
    Switch,
}

/// A command's options, and its handler.
type Opts = &'static [(&'static str, Arg)];
type Values = HashMap<&'static str, String>;
type Handler = fn(&Values, &mut dyn Write) -> Result<(), Error>;

const RECEIPT_OPTS: Opts = &[
    ("--cellar", Arg::Required),
    ("--formula", Arg::Required),
    ("--formula-file", Arg::Required),
    ("--github-output", Arg::Required),
];
const MATRIX_OPTS: Opts = &[
    ("--formula-dir", Arg::Required),
    ("--changed-paths-file", Arg::Optional),
    ("--ci-changed", Arg::Choice(&["true", "false"])),
    ("--github-output", Arg::Required),
];
const BOTTLE_MATRIX_OPTS: Opts = &[
    ("--formula-dir", Arg::Required),
    ("--formula", Arg::Required),
    ("--github-output", Arg::Required),
];
const BUMP_MANIFEST_OPTS: Opts = &[("--check-dir", Arg::Optional)];
const SELECT_RELEASE_OPTS: Opts = &[
    ("--formula", Arg::Required),
    ("--formula-file", Arg::Required),
    ("--releases-json", Arg::Required),
    ("--github-output", Arg::Required),
];
const BUMP_FORMULA_OPTS: Opts = &[
    ("--formula", Arg::Required),
    ("--formula-file", Arg::Required),
    ("--version", Arg::Required),
    ("--url", Arg::Required),
    ("--sha256", Arg::Required),
];
const TABLE_OPTS: Opts = &[
    ("--formula-dir", Arg::Optional),
    ("--readme", Arg::Optional),
    ("--repo", Arg::Optional),
    ("--branch", Arg::Optional),
    ("--run-id", Arg::Optional),
    ("--run-json", Arg::Optional),
    ("--jobs-json", Arg::Optional),
    ("--logs-dir", Arg::Optional),
    ("--write", Arg::Switch),
    ("--check", Arg::Switch),
    ("--check-readme", Arg::Switch),
    ("--ignore-citation", Arg::Switch),
];
const CITED_OPTS: Opts = &[("--readme", Arg::Required)];
const COVERAGE_OPTS: Opts = &[
    ("--formula-dir", Arg::Optional),
    ("--lcov-dir", Arg::Required),
    ("--output", Arg::Required),
];
#[cfg(feature = "live")]
const LATEST_OPTS: Opts = &[("--repo", Arg::Required), ("--branch", Arg::Required)];

/// The options after the command: each a full flag name followed by its value.
/// `None` when help was asked for.
fn parse_options(opts: Opts, args: &[String]) -> Result<Option<Values>, Error> {
    let mut values = HashMap::new();
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        if HELP.contains(&arg.as_str()) {
            return Ok(None);
        }
        let Some(&(flag, kind)) = opts.iter().find(|(flag, _)| flag == arg) else {
            return Err(Error::Usage(format!("unrecognised argument {arg}")));
        };
        let value = match kind {
            Arg::Switch => &String::new(),
            _ => rest
                .next()
                .ok_or_else(|| Error::Usage(format!("{flag} needs a value")))?,
        };
        if let Arg::Choice(choices) = kind
            && !choices.contains(&value.as_str())
        {
            return Err(Error::Usage(format!("{flag} must be one of {choices:?}")));
        }
        if values.insert(flag, value.clone()).is_some() {
            return Err(Error::Usage(format!("{flag} given twice")));
        }
    }
    if let Some((flag, _)) = opts.iter().find(|(flag, kind)| {
        matches!(kind, Arg::Required | Arg::Choice(_)) && !values.contains_key(flag)
    }) {
        return Err(Error::Usage(format!("{flag} is required")));
    }
    Ok(Some(values))
}

/// Append `text` to the step output file at `path`.
fn append_output(path: &str, text: &str) -> Result<(), Error> {
    let path = py::path_str(path);
    OpenOptions::new()
        .append(true)
        .create(true)
        .open(&path)
        .and_then(|mut file| file.write_all(text.as_bytes()))
        .map_err(|error| py::io_error(&error, &path))
}

fn verify_receipt(values: &Values, _: &mut dyn Write) -> Result<(), Error> {
    let spec = formula::parse(&py::path_str(&values["--formula-file"]))?;
    if spec.name != values["--formula"] {
        return Err(Error::Failed(format!(
            "formula mismatch: {} != {}",
            values["--formula"], spec.name
        )));
    }
    let poured = receipt::verify(
        &py::path_str(&values["--cellar"]),
        &spec.name,
        &spec.version,
        "ryanduguid/tap",
    )?;
    append_output(&values["--github-output"], &format!("poured={poured}\n"))
}

fn select_matrix(values: &Values, _: &mut dyn Write) -> Result<(), Error> {
    let changed = match values.get("--changed-paths-file") {
        Some(path) => py::read_text(Path::new(&py::path_str(path)))?,
        None => String::new(),
    };
    let selected = matrix::select(
        Path::new(&py::path_str(&values["--formula-dir"])),
        &py::splitlines(&changed),
        values["--ci-changed"] == "true",
    )?;
    append_output(&values["--github-output"], &matrix::outputs(&selected))
}

fn bottle_matrix(values: &Values, _: &mut dyn Write) -> Result<(), Error> {
    let (formula_arg, selected) = bottles::resolve(
        Path::new(&py::path_str(&values["--formula-dir"])),
        &values["--formula"],
    )?;
    append_output(
        &values["--github-output"],
        &bottles::outputs(&formula_arg, &selected),
    )
}

fn bump_manifest(values: &Values, out: &mut dyn Write) -> Result<(), Error> {
    let entries = match values.get("--check-dir") {
        Some(dir) => bump::validate_manifest_dir(Path::new(&py::path_str(dir)))?,
        None => bump::MANIFEST.to_vec(),
    };
    print(out, &bump::format_manifest_tsv(&entries))
}

fn select_release(values: &Values, _: &mut dyn Write) -> Result<(), Error> {
    let formula_path = py::path_str(&values["--formula-file"]);
    let formula_text = py::read_text(Path::new(&formula_path))?;
    let releases_path = py::path_str(&values["--releases-json"]);
    let releases_json = py::read_text(Path::new(&releases_path))?;
    let decision = bump::select_release(
        &values["--formula"],
        &formula_text,
        &formula_path,
        &releases_json,
    )?;
    append_output(
        &values["--github-output"],
        &bump::decision_outputs(&decision),
    )
}

fn bump_formula(values: &Values, out: &mut dyn Write) -> Result<(), Error> {
    let formula_path = py::path_str(&values["--formula-file"]);
    let input = bump::BumpInput {
        formula: &values["--formula"],
        version: &values["--version"],
        url: &values["--url"],
        sha256: &values["--sha256"],
    };
    let entry = bump::bump_formula_file(Path::new(&formula_path), &input)?;
    print(
        out,
        &format!(
            "{}\t{}\t{}\t{}",
            entry.formula,
            entry.repo,
            entry.tag_for(input.version.trim()),
            entry.generated_archive
        ),
    )
}

/// Write `text` to `out`, as stdout.
fn print(out: &mut dyn Write, text: &str) -> Result<(), Error> {
    writeln!(out, "{text}").map_err(|error| py::io_error(&error, "<stdout>"))
}

/// `render_ci_table.py --check-readme`: report each fault in the README's table.
fn check_readme(get: impl Fn(&str, &'static str) -> String) -> Result<(), Error> {
    let formulas = formula::load_dir(&get("--formula-dir", "Formula"))?;
    let readme = get("--readme", "README.md");
    let errors = table::check_readme(
        &py::read_text(Path::new(&readme))?,
        &formulas,
        &get("--repo", "ryanduguid/homebrew-tap"),
        &get("--branch", "main"),
    );
    for error in &errors {
        eprintln!("{error}");
    }
    match errors.len() {
        0 => Ok(()),
        1 => Err(Error::Failed(format!(
            "{readme}: 1 problem in the CI table"
        ))),
        count => Err(Error::Failed(format!(
            "{readme}: {count} problems in the CI table"
        ))),
    }
}

/// `GH_TOKEN`, else `GITHUB_TOKEN`.
#[cfg(feature = "live")]
fn api_token() -> Option<String> {
    let env = |name| std::env::var(name).ok();
    live::token(env("GH_TOKEN"), env("GITHUB_TOKEN"))
}

#[cfg(feature = "live")]
fn latest_run_id(values: &Values, out: &mut dyn Write) -> Result<(), Error> {
    print_latest_run_id(
        &https::Client::default(),
        &values["--repo"],
        &values["--branch"],
        api_token().as_deref(),
        out,
    )
}

/// What `latest-run-id` writes to stdout: the latest completed `ci.yml` run's
/// ID and a newline, or a lone newline when the API reports no run. On failure
/// it writes nothing.
#[cfg(feature = "live")]
pub fn print_latest_run_id(
    transport: &dyn https::Transport,
    repo: &str,
    branch: &str,
    token: Option<&str>,
    out: &mut dyn Write,
) -> Result<(), Error> {
    print(out, &live::latest_run_id(transport, repo, branch, token)?)
}

/// The run, its jobs, logs and formulae: from `--run-json`, `--jobs-json`,
/// `--logs-dir` and `--formula-dir`, or else from the REST API.
#[cfg_attr(not(feature = "live"), allow(unused_variables))]
fn load_run(
    values: &Values,
    repo: &str,
    branch: &str,
) -> Result<(runs::Bundle, Vec<formula::Formula>), Error> {
    let run_id = match values.get("--run-id") {
        Some(id) => Some(
            id.parse::<i64>()
                .map_err(|_| Error::Usage(format!("--run-id must be an integer, not {id:?}")))?,
        ),
        None => None,
    };
    match (values.get("--run-json"), values.get("--jobs-json")) {
        (Some(run_json), Some(jobs_json)) => {
            let dir = values
                .get("--formula-dir")
                .map_or("Formula", String::as_str);
            let formulas = formula::load_dir(dir)?;
            let logs_dir = values.get("--logs-dir").map(String::as_str);
            Ok((runs::load_offline(run_json, jobs_json, logs_dir)?, formulas))
        }
        #[cfg(not(feature = "live"))]
        (None, None) => Err(Error::Failed(
            "live mode needs the default `live` feature; pass --run-json and --jobs-json".into(),
        )),
        #[cfg(feature = "live")]
        (None, None) => live::fetch(
            &https::Client::default(),
            repo,
            run_id,
            branch,
            api_token().as_deref(),
        ),
        _ => Err(Error::Usage(
            "--run-json and --jobs-json must be supplied together".into(),
        )),
    }
}

/// `render_ci_table.py`: render the table from a run, then print it, write it
/// into the README or check the README against it.
fn ci_table(values: &Values, out: &mut dyn Write) -> Result<(), Error> {
    let get = |flag: &str, default: &'static str| {
        values.get(flag).map_or(default, String::as_str).to_owned()
    };
    let modes = ["--write", "--check", "--check-readme"].map(|mode| values.contains_key(mode));
    if modes.iter().filter(|on| **on).count() > 1 {
        return Err(Error::Usage(
            "choose one of --write, --check and --check-readme".into(),
        ));
    }
    let ignore_citation = values.contains_key("--ignore-citation");
    if ignore_citation && !modes[1] {
        return Err(Error::Usage("--ignore-citation needs --check".into()));
    }
    if modes[2] {
        return check_readme(get);
    }
    let (repo, branch) = (
        get("--repo", "ryanduguid/homebrew-tap"),
        get("--branch", "main"),
    );
    let ((run, jobs, logs), formulas) = load_run(values, &repo, &branch)?;
    let rows = table::build_rows(&formulas, &jobs, &logs, run.conclusion.as_deref());
    let mut block = table::render(&run, &rows, &repo, &branch)?;
    let readme = get("--readme", "README.md");
    if ignore_citation {
        let current = py::read_text(Path::new(&readme))?;
        block = table::with_readme_citation(&current, &block, &repo, &branch)?;
    }
    match modes {
        [true, ..] => update_readme(&readme, &block, true),
        [_, true, _] => update_readme(&readme, &block, false),
        _ => print(out, &block),
    }
}

/// Write `block` into the README's table, or (`write` false) check that it is there.
fn update_readme(readme: &str, block: &str, write: bool) -> Result<(), Error> {
    let current = py::read_text(Path::new(readme))?;
    let expected = table::replace_block(&current, block)?;
    if write {
        return fs::write(readme, expected).map_err(|error| py::io_error(&error, readme));
    }
    if current == expected {
        return Ok(());
    }
    eprintln!("--- {readme}\n+++ rendered\n{block}");
    Err(Error::Failed(format!(
        "{readme}: the CI table differs from the rendered run"
    )))
}

/// `extract_cited_run_id`: print the run the README's table cites.
fn cited_run_id(values: &Values, out: &mut dyn Write) -> Result<(), Error> {
    let readme = py::read_text(Path::new(&values["--readme"]))?;
    print(out, &table::cited_run_id(&readme)?)
}

/// `.github/coverage/report.rb`: merge per-process formula LCOV shards.
fn formula_coverage_report(values: &Values, _: &mut dyn Write) -> Result<(), Error> {
    let formula_dir = values
        .get("--formula-dir")
        .map_or("Formula", String::as_str);
    coverage::write_report(
        Path::new(&py::path_str(formula_dir)),
        Path::new(&py::path_str(&values["--lcov-dir"])),
        Path::new(&py::path_str(&values["--output"])),
    )
}

/// Run the command line `args` (program name excluded); help goes to `out`.
pub fn run(args: &[String], out: &mut dyn Write) -> Result<(), Error> {
    let Some((command, rest)) = args.split_first() else {
        return Err(Error::Usage("a command is required".into()));
    };
    let (opts, handler): (Opts, Handler) = match command.as_str() {
        "verify-receipt" => (RECEIPT_OPTS, verify_receipt),
        "select-matrix" => (MATRIX_OPTS, select_matrix),
        "bottle-matrix" => (BOTTLE_MATRIX_OPTS, bottle_matrix),
        "bump-manifest" => (BUMP_MANIFEST_OPTS, bump_manifest),
        "select-release" => (SELECT_RELEASE_OPTS, select_release),
        "bump-formula" => (BUMP_FORMULA_OPTS, bump_formula),
        "ci-table" => (TABLE_OPTS, ci_table),
        "cited-run-id" => (CITED_OPTS, cited_run_id),
        "formula-coverage-report" => (COVERAGE_OPTS, formula_coverage_report),
        #[cfg(feature = "live")]
        "latest-run-id" => (LATEST_OPTS, latest_run_id),
        help if HELP.contains(&help) => return help_text(out),
        _ => return Err(Error::Usage(format!("unknown command {command}"))),
    };
    match parse_options(opts, rest)? {
        Some(values) => handler(&values, out),
        None => help_text(out),
    }
}

fn help_text(out: &mut dyn Write) -> Result<(), Error> {
    print(
        out,
        "usage: ci-tools {verify-receipt,select-matrix,bottle-matrix,bump-manifest,select-release,bump-formula,ci-table,cited-run-id,formula-coverage-report,latest-run-id} [--option [value] ...]",
    )
}
