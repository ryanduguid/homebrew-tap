//! Helpers the tap's workflows run, ported from the Python in `.github/scripts`.
//!
//! Arguments, step outputs, messages and exit codes match the Python helpers:
//! a failure prints the last line of the Python traceback (`ValueError: ...`)
//! and exits 1; a command-line error exits 2, as argparse did.

pub mod formula;
pub mod matrix;
pub mod py;
pub mod receipt;

use std::{collections::HashMap, fmt, fs::OpenOptions, io::Write, path::Path, sync::LazyLock};

const PROG: &str = "ci-tools";
const COMMANDS: [&str; 2] = ["verify-receipt", "select-matrix"];
const HELP: [&str; 2] = ["-h", "--help"];

/// A failure, printed as the Python helper reported it.
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    /// `ValueError`.
    Value(String),
    /// `TypeError`.
    Type(String),
    /// A file, decoding or JSON error, already prefixed with its Python class.
    Io(String),
    /// A command-line error from the program or command `prog`.
    Usage { prog: String, message: String },
}

impl Error {
    /// The process exit status: 2 for a command-line error, else 1.
    pub fn exit_code(&self) -> u8 {
        if matches!(self, Error::Usage { .. }) {
            2
        } else {
            1
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Value(message) => write!(f, "ValueError: {message}"),
            Error::Type(message) => write!(f, "TypeError: {message}"),
            Error::Io(message) => f.write_str(message),
            Error::Usage { prog, message } => {
                write!(f, "usage: {prog} [-h] ...\n{prog}: error: {message}")
            }
        }
    }
}

fn usage(prog: &str, message: String) -> Error {
    Error::Usage {
        prog: prog.into(),
        message,
    }
}

/// One `--option` taking a value.
struct Opt {
    flag: &'static str,
    required: bool,
    choices: &'static [&'static str],
}

const RECEIPT_OPTS: [Opt; 5] = [
    Opt {
        flag: "--cellar",
        required: true,
        choices: &[],
    },
    Opt {
        flag: "--formula",
        required: true,
        choices: &[],
    },
    Opt {
        flag: "--formula-file",
        required: true,
        choices: &[],
    },
    Opt {
        flag: "--github-output",
        required: true,
        choices: &[],
    },
    Opt {
        flag: "--tap",
        required: false,
        choices: &[],
    },
];
const MATRIX_OPTS: [Opt; 4] = [
    Opt {
        flag: "--formula-dir",
        required: true,
        choices: &[],
    },
    Opt {
        flag: "--changed-paths-file",
        required: false,
        choices: &[],
    },
    Opt {
        flag: "--ci-changed",
        required: true,
        choices: &["true", "false"],
    },
    Opt {
        flag: "--github-output",
        required: true,
        choices: &[],
    },
];

/// argparse's match of an option string: exact, else a unique `--` prefix.
fn resolve(arg: &str, flags: &[&'static str]) -> Result<Option<&'static str>, String> {
    let name = arg.split_once('=').map_or(arg, |(name, _)| name);
    if let Some(flag) = flags.iter().find(|flag| **flag == name) {
        return Ok(Some(flag));
    }
    if !name.starts_with("--") || name == "--" {
        return Ok(None);
    }
    let hits: Vec<&'static str> = flags
        .iter()
        .copied()
        .filter(|flag| flag.starts_with(name))
        .collect();
    match hits.as_slice() {
        [] => Ok(None),
        [flag] => Ok(Some(flag)),
        _ => Err(format!(
            "ambiguous option: {arg} could match {}",
            hits.join(", ")
        )),
    }
}

static NEGATIVE_NUMBER_RE: LazyLock<regex::Regex> =
    LazyLock::new(|| regex::Regex::new(r"\A-(?:\d+|\d*\.\d+)\n?\z").expect("valid pattern"));

/// Whether argparse reads `arg` as an option string rather than a value.
fn is_option(arg: &str, flags: &[&'static str]) -> bool {
    if !arg.starts_with('-') || arg == "-" {
        return false;
    }
    if matches!(resolve(arg, flags), Ok(Some(_)) | Err(_)) {
        return true;
    }
    !NEGATIVE_NUMBER_RE.is_match(arg) && !arg.contains(' ')
}

/// Option values by flag.
type Values = HashMap<&'static str, String>;
/// A command's options and handler.
type Command = (&'static [Opt], fn(&Values) -> Result<(), Error>);

fn parse_options(
    prog: &str,
    opts: &[Opt],
    args: &[String],
    extras: &mut Vec<String>,
    out: &mut dyn Write,
) -> Result<Option<Values>, Error> {
    let flags: Vec<&'static str> = opts.iter().map(|opt| opt.flag).chain(HELP).collect();
    let mut values = HashMap::new();
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        if arg == "--" {
            extras.push(arg.clone());
            extras.extend(rest.by_ref().cloned());
            break;
        }
        if !is_option(arg, &flags) {
            extras.push(arg.clone());
            continue;
        }
        let Some(flag) = resolve(arg, &flags).map_err(|message| usage(prog, message))? else {
            extras.push(arg.clone());
            continue;
        };
        if HELP.contains(&flag) {
            print_help(out, prog, opts)?;
            return Ok(None);
        }
        let value = option_value(prog, flag, arg, &mut rest, &flags)?;
        let spec = opts
            .iter()
            .find(|opt| opt.flag == flag)
            .expect("flag comes from opts");
        if !spec.choices.is_empty() && !spec.choices.contains(&value.as_str()) {
            return Err(invalid_choice(prog, flag, &value, spec.choices));
        }
        values.insert(flag, value);
    }
    require(prog, opts, &values)?;
    Ok(Some(values))
}

/// argparse's error for required options left out.
fn require(prog: &str, opts: &[Opt], values: &Values) -> Result<(), Error> {
    let missing: Vec<&str> = opts
        .iter()
        .filter(|opt| opt.required && !values.contains_key(opt.flag))
        .map(|opt| opt.flag)
        .collect();
    if !missing.is_empty() {
        return Err(usage(
            prog,
            format!(
                "the following arguments are required: {}",
                missing.join(", ")
            ),
        ));
    }
    Ok(())
}

/// The value of `flag`: inline after `=`, else the next argument unless it is an option.
fn option_value(
    prog: &str,
    flag: &str,
    arg: &str,
    rest: &mut std::slice::Iter<'_, String>,
    flags: &[&'static str],
) -> Result<String, Error> {
    if let Some((_, value)) = arg.split_once('=') {
        return Ok(value.to_owned());
    }
    match rest.as_slice().first() {
        Some(value) if !is_option(value, flags) => {
            rest.next();
            Ok(value.clone())
        }
        _ => Err(usage(
            prog,
            format!("argument {flag}: expected one argument"),
        )),
    }
}

/// argparse's error for a value outside `choices`.
fn invalid_choice(prog: &str, argument: &str, value: &str, choices: &[&str]) -> Error {
    let choices: Vec<String> = choices.iter().map(|c| py::repr(c)).collect();
    usage(
        prog,
        format!(
            "argument {argument}: invalid choice: {} (choose from {})",
            py::repr(value),
            choices.join(", ")
        ),
    )
}

fn print_help(out: &mut dyn Write, prog: &str, opts: &[Opt]) -> Result<(), Error> {
    let mut text = format!("usage: {prog} [-h]");
    for opt in opts {
        let metavar = opt
            .flag
            .trim_start_matches('-')
            .replace('-', "_")
            .to_uppercase();
        let item = format!("{} {metavar}", opt.flag);
        text += &if opt.required {
            format!(" {item}")
        } else {
            format!(" [{item}]")
        };
    }
    if opts.is_empty() {
        text += " {verify-receipt,select-matrix} ...\n\nHomebrew workflow CI helpers.";
    }
    writeln!(out, "{text}").map_err(|error| py::os_error(&error, "<stdout>"))
}

/// Append `text` to the step output file at `path`.
fn append_output(path: &str, text: &str) -> Result<(), Error> {
    let path = py::path_str(path);
    OpenOptions::new()
        .append(true)
        .create(true)
        .open(&path)
        .and_then(|mut file| file.write_all(text.as_bytes()))
        .map_err(|error| py::os_error(&error, &path))
}

fn verify_receipt(values: &Values) -> Result<(), Error> {
    let spec = formula::parse(&py::path_str(&values["--formula-file"]))?;
    if spec.name != values["--formula"] {
        return Err(Error::Value(format!(
            "Formula mismatch: {} != {}",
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
        let Some(arg) = rest.next() else {
            return Err(usage(
                PROG,
                "the following arguments are required: command".into(),
            ));
        };
        // CPython 3.12.3, the runners' python3, takes a leading `--` as the command.
        if arg == "--" || !is_option(arg, &HELP) {
            break arg;
        }
        if resolve(arg, &HELP) != Ok(None) {
            return print_help(out, PROG, &[]);
        }
        extras.push(arg.clone());
    };
    let (opts, handler): Command = match command.as_str() {
        "verify-receipt" => (&RECEIPT_OPTS, verify_receipt),
        "select-matrix" => (&MATRIX_OPTS, select_matrix),
        _ => return Err(invalid_choice(PROG, "command", command, &COMMANDS)),
    };
    let prog = format!("{PROG} {command}");
    let Some(values) = parse_options(&prog, opts, rest.as_slice(), &mut extras, out)? else {
        return Ok(());
    };
    if !extras.is_empty() {
        return Err(usage(
            PROG,
            format!("unrecognized arguments: {}", extras.join(" ")),
        ));
    }
    handler(&values)
}
