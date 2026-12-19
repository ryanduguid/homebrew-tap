//! The README 'Tested in CI' table, ported from `render_ci_table`.

use crate::{
    Error,
    eval::{self, Job, Outcome, ParsedLog},
    fail,
    formula::{self, Formula},
    matrix::EXPECTED_OSES,
    py,
    runs::{self, JobKey, Run},
};
use regex::Regex;
use std::{collections::HashMap, sync::LazyLock};

const START: &str = "<!-- tested-in-ci:start -->";
const END: &str = "<!-- tested-in-ci:end -->";
const HEADER: &str = "| Formula | Version | Audit | Test | Bottle |";
const SEPARATOR: &str = "| --- | --- | --- | --- | --- |";

// ASCII digits only, where Python's `\d` also took other scripts' digits.
static CITATION_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"\ALast verified against \[`Test Homebrew formulae` run #([0-9]+) \(`([0-9]+)`\)\]",
        r"\(https://github\.com/([A-Za-z0-9._-]+/[A-Za-z0-9._-]+)/actions/runs/([0-9]+)\) ",
        r"on `[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z` ",
        r"\(`([A-Za-z0-9_./-]+)` at `[0-9a-f]{7,40}`, ",
        r"event `(push|schedule|workflow_dispatch)`, result `[A-Za-z0-9_]+`\)\.\n?\z",
    ))
    .expect("valid pattern")
});
static SHORT_SHA_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\A[0-9a-f]{7,40}\z").expect("valid pattern"));

/// `_summarize_status`.
fn summarise(ubuntu: &str, macos: &str) -> String {
    if ubuntu == macos {
        format!("{ubuntu} (Ubuntu, macOS)")
    } else {
        format!("{ubuntu} (Ubuntu), {macos} (macOS)")
    }
}

/// The formula's bottle tags as the table lists them.
fn bottle_tags(formula: &Formula) -> String {
    let tags: Vec<String> = formula
        .bottles
        .iter()
        .map(|tag| format!("`{tag}`"))
        .collect();
    tags.join(", ")
}

/// `_format_bottle_cell`.
fn bottle_cell(formula: &Formula, ubuntu: &Outcome, macos: &Outcome) -> String {
    if formula.bottles.is_empty() {
        return if ubuntu.bottle == "source" && macos.bottle == "source" {
            "Source only".into()
        } else {
            "None".into()
        };
    }
    let tags = bottle_tags(formula);
    match (ubuntu.bottle, macos.bottle) {
        ("poured", "poured") => format!("{tags} (poured in CI)"),
        ("unverified", "unverified") => format!("{tags} (unverified in legacy log)"),
        (u, m) => format!("{tags} (Ubuntu {u}, macOS {m})"),
    }
}

/// The outcome of `formula` on `os` (`build_rows` with `_lookup_os_inputs`).
fn os_outcome(
    formula: &Formula,
    os: &str,
    jobs: &HashMap<JobKey, Job>,
    logs: &HashMap<JobKey, Option<String>>,
    run_conclusion: Option<&str>,
) -> Outcome {
    let keys = [
        (os.to_owned(), Some(formula.name.clone())),
        (os.to_owned(), None),
    ];
    let Some(key) = keys.iter().find(|key| jobs.contains_key(*key)) else {
        let has_split = jobs
            .keys()
            .any(|(job_os, name)| job_os == os && name.is_some());
        if has_split && run_conclusion == Some("success") {
            return Outcome {
                audit: "Not run".into(),
                test: "Not run".into(),
                bottle: "not run",
            };
        }
        return eval::evaluate(formula, None, None);
    };
    let job = &jobs[key];
    let log: Option<ParsedLog> = match logs.get(key) {
        Some(Some(text)) if !job.is_split() => Some(eval::parse_log(text)),
        _ => None,
    };
    eval::evaluate(formula, Some(job), log.as_ref())
}

/// One rendered table row: name, version, Audit, Test, Bottle.
pub type Row = [String; 5];

/// `build_rows`.
pub fn build_rows(
    formulas: &[Formula],
    jobs: &HashMap<JobKey, Job>,
    logs: &HashMap<JobKey, Option<String>>,
    run_conclusion: Option<&str>,
) -> Vec<Row> {
    formulas
        .iter()
        .map(|formula| {
            let [ubuntu, macos] =
                EXPECTED_OSES.map(|os| os_outcome(formula, os, jobs, logs, run_conclusion));
            [
                formula.name.clone(),
                formula.version.clone(),
                summarise(&ubuntu.audit, &macos.audit),
                summarise(&ubuntu.test, &macos.test),
                bottle_cell(formula, &ubuntu, &macos),
            ]
        })
        .collect()
}

/// `_require_safe_text`: refuse empty text, control characters, line and
/// paragraph separators and Markdown-breaking characters.
fn safe_text<'a>(
    value: &'a str,
    field: &str,
    parens: bool,
    backticks: bool,
) -> Result<&'a str, Error> {
    if value.is_empty() {
        return fail(format!("{field} must not be empty"));
    }
    let unsafe_char = |c: char| {
        c.is_control()
            || "\u{2028}\u{2029}[]<>*|".contains(c)
            || (!parens && "()".contains(c))
            || (!backticks && c == '`')
    };
    if value.chars().any(unsafe_char) {
        return fail(format!("Unsafe characters in {field}"));
    }
    Ok(value)
}

/// `render_ci_block`: the Markdown between the markers.
pub fn render(run: &Run, rows: &[Row], repo: &str, branch: &str) -> Result<String, Error> {
    let name = safe_text(&run.name, "run.name", false, false)?;
    let branch_text = safe_text(&run.head_branch, "run.head_branch", false, false)?;
    let event = safe_text(&run.event, "run.event", false, false)?;
    let result = match run.conclusion.as_deref() {
        Some(conclusion) if !conclusion.is_empty() => conclusion,
        _ => &run.status,
    };
    let result = safe_text(result, "run.conclusion", false, false)?;
    let created = safe_text(&run.created_at, "run.created_at", false, false)?;
    let url = safe_text(&run.html_url, "run.html_url", false, false)?;
    if !url.starts_with("https://") || url.chars().any(py::is_space) {
        return fail(format!("Unsafe run.html_url: {url:?}"));
    }
    if !SHORT_SHA_RE.is_match(&run.head_sha) {
        return fail(format!("Invalid run.head_sha: {:?}", run.head_sha));
    }
    runs::check_provenance(run, repo, branch)?;
    let mut lines = vec![
        format!(
            "Last verified against [`{name}` run #{} (`{}`)]({url}) on `{created}` (`{branch_text}` at `{}`, event `{event}`, result `{result}`).",
            run.number,
            run.id,
            &run.head_sha[..7]
        ),
        String::new(),
        HEADER.into(),
        SEPARATOR.into(),
    ];
    for [name, version, audit, test, bottle] in rows {
        formula::validate_metadata(name, version)?;
        let audit = safe_text(audit, "row.audit", true, false)?;
        let test = safe_text(test, "row.test", true, false)?;
        let bottle = safe_text(bottle, "row.bottle", true, true)?;
        lines.push(format!(
            "| `{name}` | {version} | {audit} | {test} | {bottle} |"
        ));
    }
    Ok(lines.join("\n"))
}

/// `_extract_block_span`: the byte range strictly between the markers.
fn block_span(readme: &str) -> Result<(usize, usize), Error> {
    let (starts, ends) = (readme.matches(START).count(), readme.matches(END).count());
    if starts != 1 || ends != 1 {
        return fail(format!(
            "Expected exactly 1 {START} and 1 {END}, found {starts} and {ends}"
        ));
    }
    let start = readme.find(START).expect("counted") + START.len();
    let end = readme.find(END).expect("counted");
    if end <= start {
        return fail(format!("{END} appears before {START}"));
    }
    Ok((start, end))
}

/// `replace_ci_block`.
pub fn replace_block(readme: &str, block: &str) -> Result<String, Error> {
    let (start, end) = block_span(readme)?;
    Ok(format!("{}\n{block}\n{}", &readme[..start], &readme[end..]))
}

/// The block's lines, stripped, as the checks read them.
fn block_lines(readme: &str) -> Result<Vec<&str>, Error> {
    let (start, end) = block_span(readme)?;
    Ok(py::splitlines(py::strip(&readme[start..end]))
        .into_iter()
        .map(py::strip)
        .collect())
}

/// The cells of a table row, or why it is malformed.
fn row_cells(line: &str) -> Result<Vec<&str>, String> {
    let malformed = || format!("Malformed table row: {line}");
    let inner = line
        .strip_prefix('|')
        .and_then(|rest| rest.strip_suffix('|'))
        .ok_or_else(malformed)?;
    let cells: Vec<&str> = inner.split('|').map(py::strip).collect();
    let name = cells[0];
    let quoted = name.chars().count() >= 3 && name.starts_with('`') && name.ends_with('`');
    if cells.len() != 5 || !quoted || py::strip(&name[1..name.len() - 1]).is_empty() {
        return Err(malformed());
    }
    Ok(cells)
}

/// `_parse_table_rows`: the formula names in the table, in order.
fn table_names(
    lines: &[&str],
    by_name: &HashMap<&str, &Formula>,
    errors: &mut Vec<String>,
) -> Vec<String> {
    let mut seen = Vec::new();
    for line in lines {
        let cells = match row_cells(line) {
            Ok(cells) => cells,
            Err(message) => {
                errors.push(message);
                continue;
            }
        };
        if cells.iter().any(|cell| cell.is_empty()) {
            errors.push(format!("Empty table cell in row: {line}"));
        }
        let name = &cells[0][1..cells[0].len() - 1];
        let checked = formula::validate_metadata(name, cells[1])
            .and_then(|()| safe_text(cells[2], "audit", true, false))
            .and_then(|_| safe_text(cells[3], "test", true, false))
            .and_then(|_| safe_text(cells[4], "bottle", true, true));
        if let Err(Error::Failed(message) | Error::Usage(message)) = checked {
            errors.push(format!("{message} in row: {line}"));
        }
        if let Some(formula) = by_name.get(name) {
            if cells[1] != formula.version {
                errors.push(format!(
                    "Version mismatch for {name}: table has {:?}, formula has {:?}",
                    cells[1], formula.version
                ));
            }
            let tags = bottle_tags(formula);
            let matches = if tags.is_empty() {
                matches!(cells[4], "Source only" | "None")
            } else {
                cells[4]
                    .strip_prefix(&tags)
                    .is_some_and(|rest| rest.starts_with(" ("))
            };
            if !matches {
                let declared = if tags.is_empty() { "no bottles" } else { &tags };
                errors.push(format!(
                    "Bottle mismatch for {name}: table has {:?}, formula declares {declared}",
                    cells[4]
                ));
            }
        }
        seen.push(name.to_owned());
    }
    seen
}

/// Whether `line` cites a run of `repo` on `branch`, with matching run IDs.
fn cites(line: &str, repo: &str, branch: &str) -> bool {
    CITATION_RE
        .captures(line)
        .is_some_and(|found| found[2] == found[4] && &found[3] == repo && &found[5] == branch)
}

/// `block` with its citation line replaced by the README's own, which must
/// cite a run of `repo` on `branch`: checking the README against the result
/// compares the rows alone.
pub fn with_readme_citation(
    readme: &str,
    block: &str,
    repo: &str,
    branch: &str,
) -> Result<String, Error> {
    let lines = block_lines(readme)?;
    let Some(citation) = lines.first().filter(|line| cites(line, repo, branch)) else {
        return fail("Missing or malformed run citation line".into());
    };
    let (_, rows) = block.split_once('\n').expect("a rendered block has rows");
    Ok(format!("{citation}\n{rows}"))
}

/// `_validate_ci_header`.
fn header_errors(lines: &[&str], repo: &str, branch: &str, errors: &mut Vec<String>) {
    if !cites(lines[0], repo, branch) {
        errors.push("Missing or malformed run citation line".into());
    }
    if !lines[1].is_empty() {
        errors.push("Missing blank line between citation and CI table header".into());
    }
    if lines[2] != HEADER || lines[3] != SEPARATOR {
        errors.push("Missing or malformed Tested in CI Markdown table header".into());
    }
}

/// `check_readme_structure`: what is wrong with the README's table.
pub fn check_readme(readme: &str, formulas: &[Formula], repo: &str, branch: &str) -> Vec<String> {
    let lines = match block_lines(readme) {
        Ok(lines) => lines,
        Err(Error::Failed(message) | Error::Usage(message)) => return vec![message],
    };
    if lines.len() < 5 {
        return vec!["CI table block is incomplete".into()];
    }
    let mut errors = Vec::new();
    header_errors(&lines, repo, branch, &mut errors);
    let by_name: HashMap<&str, &Formula> = formulas.iter().map(|f| (f.name.as_str(), f)).collect();
    let seen = table_names(&lines[4..], &by_name, &mut errors);
    let mut sorted = seen.clone();
    sorted.sort();
    sorted.dedup();
    if seen != sorted {
        errors.push("Table formulas must be unique and sorted by name".into());
    }
    let unknown: Vec<&String> = seen
        .iter()
        .filter(|name| !by_name.contains_key(name.as_str()))
        .collect();
    if !unknown.is_empty() {
        errors.push(format!("Table references unknown formulas: {unknown:?}"));
    }
    if !seen.iter().eq(formulas.iter().map(|f| &f.name)) {
        errors.push("Table formula list does not match Formula directory".into());
    }
    errors
}

/// `extract_cited_run_id`: the run the README's table cites.
pub fn cited_run_id(readme: &str) -> Result<String, Error> {
    let lines = block_lines(readme)?;
    let Some(first) = lines.first() else {
        return fail("Missing run citation line".into());
    };
    match CITATION_RE.captures(first) {
        Some(found) if found[2] == found[4] => {
            let digits = found[2].trim_start_matches('0');
            Ok(if digits.is_empty() { "0" } else { digits }.to_owned())
        }
        _ => fail(format!("Malformed run citation line: {first:?}")),
    }
}
