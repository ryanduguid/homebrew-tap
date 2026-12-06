//! Helpers the tap's workflows run, ported from the Python in `.github/scripts`.
//!
//! # Porting notes
//!
//! Exit codes, stdout and every byte written to `GITHUB_OUTPUT` match the
//! Python helper: exit 0 on success, 1 on a failure, 2 on a command-line error
//! (option abbreviations, `--opt=value`, negative-number and spaced values and
//! `--` are read as argparse read them). Stderr is this crate's own one-line
//! message, not Python's traceback or argparse wording, and `--help` prints a
//! short usage line.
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
//!
//! One output differs: a formula file name that is not UTF-8 appears in the
//! `select-matrix` output with U+FFFD where Python wrote a `\udcXX` escape.
//! Such a formula fails later in both versions (brew and the name check refuse
//! it).

pub mod formula;
pub mod matrix;
pub mod py;
pub mod receipt;

use std::{collections::HashMap, fmt, fs::OpenOptions, io::Write, path::Path, sync::LazyLock};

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

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Failed(message) => write!(f, "ci-tools: {message}"),
            Error::Usage(message) => write!(f, "ci-tools: usage error: {message}"),
        }
    }
}

/// A command's options as (flag, required, allowed values), and its handler.
type Opts = &'static [(&'static str, bool, &'static [&'static str])];
type Values = HashMap<&'static str, String>;
type Handler = fn(&Values) -> Result<(), Error>;

const RECEIPT_OPTS: Opts = &[
    ("--cellar", true, &[]),
    ("--formula", true, &[]),
    ("--formula-file", true, &[]),
    ("--github-output", true, &[]),
    ("--tap", false, &[]),
];
const MATRIX_OPTS: Opts = &[
    ("--formula-dir", true, &[]),
    ("--changed-paths-file", false, &[]),
    ("--ci-changed", true, &["true", "false"]),
    ("--github-output", true, &[]),
];

/// argparse's match of an option string: exact, else a unique `--` prefix.
fn resolve(arg: &str, flags: &[&'static str]) -> Result<Option<&'static str>, Error> {
    let name = arg.split_once('=').map_or(arg, |(name, _)| name);
    if let Some(flag) = flags.iter().find(|flag| **flag == name) {
        return Ok(Some(flag));
    }
    if !name.starts_with("--") || name == "--" {
        return Ok(None);
    }
    let mut hits = flags.iter().filter(|flag| flag.starts_with(name));
    match (hits.next(), hits.next()) {
        (None, _) => Ok(None),
        (Some(flag), None) => Ok(Some(flag)),
        _ => Err(Error::Usage(format!("ambiguous option {arg}"))),
    }
}

static NEGATIVE_NUMBER_RE: LazyLock<regex::Regex> =
    LazyLock::new(|| regex::Regex::new(r"\A-(?:\d+|\d*\.\d+)\n?\z").expect("valid pattern"));

/// Whether argparse reads `arg` as an option string rather than a value.
fn is_option(arg: &str, flags: &[&'static str]) -> bool {
    if !arg.starts_with('-') || arg == "-" {
        return false;
    }
    if !matches!(resolve(arg, flags), Ok(None)) {
        return true;
    }
    !NEGATIVE_NUMBER_RE.is_match(arg) && !arg.contains(' ')
}

/// The options after the command, or `None` when help was asked for.
/// Arguments argparse would leave over go to `extras`.
fn parse_options(
    opts: Opts,
    args: &[String],
    extras: &mut Vec<String>,
) -> Result<Option<Values>, Error> {
    let flags: Vec<&'static str> = opts.iter().map(|opt| opt.0).chain(HELP).collect();
    let mut values = HashMap::new();
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        if arg == "--" {
            extras.extend(std::iter::once(arg).chain(rest.by_ref()).cloned());
            break;
        }
        let flag = if is_option(arg, &flags) {
            resolve(arg, &flags)?
        } else {
            None
        };
        let Some(flag) = flag else {
            extras.push(arg.clone());
            continue;
        };
        if HELP.contains(&flag) {
            return Ok(None);
        }
        let value = match arg.split_once('=') {
            Some((_, value)) => value.to_owned(),
            None => match rest.as_slice().first() {
                Some(value) if !is_option(value, &flags) => {
                    rest.next();
                    value.clone()
                }
                _ => return Err(Error::Usage(format!("{flag} needs a value"))),
            },
        };
        let (_, _, choices) = opts.iter().find(|opt| opt.0 == flag).expect("known flag");
        if !choices.is_empty() && !choices.contains(&value.as_str()) {
            return Err(Error::Usage(format!("{flag} must be one of {choices:?}")));
        }
        values.insert(flag, value);
    }
    if let Some((flag, ..)) = opts
        .iter()
        .find(|(flag, required, _)| *required && !values.contains_key(flag))
    {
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

fn verify_receipt(values: &Values) -> Result<(), Error> {
    let spec = formula::parse(&py::path_str(&values["--formula-file"]))?;
    if spec.name != values["--formula"] {
        return Err(Error::Failed(format!(
            "formula mismatch: {} != {}",
            values["--formula"], spec.name
        )));
    }
    let tap = values.get("--tap").map_or("ryanduguid/tap", String::as_str);
    let poured = receipt::verify(
        &py::path_str(&values["--cellar"]),
        &spec.name,
        &spec.version,
        tap,
    )?;
    append_output(&values["--github-output"], &format!("poured={poured}\n"))
}

fn select_matrix(values: &Values) -> Result<(), Error> {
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

/// Run the command line `args` (program name excluded); help goes to `out`.
pub fn run(args: &[String], out: &mut dyn Write) -> Result<(), Error> {
    let mut extras = Vec::new();
    let mut rest = args.iter();
    let command = loop {
        let arg = rest
            .next()
            .ok_or_else(|| Error::Usage("a command is required".into()))?;
        // CPython 3.12.3, the runners' python3, takes a leading `--` as the command.
        if arg == "--" || !is_option(arg, &HELP) {
            break arg;
        }
        if resolve(arg, &HELP)?.is_some() {
            return help(out);
        }
        extras.push(arg.clone());
    };
    let (opts, handler): (Opts, Handler) = match command.as_str() {
        "verify-receipt" => (RECEIPT_OPTS, verify_receipt),
        "select-matrix" => (MATRIX_OPTS, select_matrix),
        _ => return Err(Error::Usage(format!("unknown command {command}"))),
    };
    let Some(values) = parse_options(opts, rest.as_slice(), &mut extras)? else {
        return help(out);
    };
    if !extras.is_empty() {
        return Err(Error::Usage(format!(
            "unrecognised arguments: {}",
            extras.join(" ")
        )));
    }
    handler(&values)
}

fn help(out: &mut dyn Write) -> Result<(), Error> {
    writeln!(
        out,
        "usage: ci-tools {{verify-receipt,select-matrix}} [--option value ...]"
    )
    .map_err(|error| py::io_error(&error, "<stdout>"))
}
