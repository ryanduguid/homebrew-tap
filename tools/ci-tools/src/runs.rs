//! Workflow run and job metadata, ported from `github_runs` (offline mode; `live` has the rest).

use crate::{
    Error,
    eval::{AGGREGATOR_STEP, Job},
    py,
};
use regex::Regex;
use serde_json::Value;
use std::{collections::HashMap, path::Path, sync::LazyLock};

pub const WORKFLOW_NAME: &str = "Test Homebrew formulae";
const WORKFLOW_PATH: &str = ".github/workflows/ci.yml";
const ALLOWED_EVENTS: [&str; 3] = ["push", "schedule", "workflow_dispatch"];

/// Stands for a JSON float, array or object where Python would print its
/// `str()`. A control character, so any text check refuses it and it equals
/// no expected value.
const UNREPRESENTED: &str = "\0";

static JOB_NAME_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\Atest-formulae \((ubuntu-latest|macos-latest)(?:, ([a-z0-9-]+))?\)\n?\z")
        .expect("valid pattern")
});
pub(crate) static COMMIT_SHA_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\A[0-9a-f]{40}\z").expect("valid pattern"));
static TIMESTAMP_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"\A([0-9]{4})-([0-9]{2})-([0-9]{2})[T ]([0-9]{2})(?::([0-9]{2})(?::([0-9]{2})(?:[.,][0-9]+)?)?)?",
        r"(?:Z|([+-])([0-9]{2})(?::([0-9]{2})(?::([0-9]{2}))?|([0-9]{2}))?)\z",
    ))
    .expect("valid pattern")
});

/// (runner, formula) for a split job; (runner, `None`) for a combined one.
pub type JobKey = (String, Option<String>);

/// A workflow run's metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    pub id: u64,
    pub attempt: u64,
    pub number: u64,
    pub name: String,
    pub path: String,
    pub head_branch: String,
    pub head_sha: String,
    pub head_repository: Option<String>,
    pub event: String,
    pub status: String,
    pub conclusion: Option<String>,
    pub created_at: String,
    pub html_url: String,
}

/// Python truthiness of a JSON value.
fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(number) => number.as_f64() != Some(0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(map) => !map.is_empty(),
    }
}

/// Python's `str()` of a JSON value other than null (every caller skips
/// null); `UNREPRESENTED` for floats, arrays and objects.
fn py_str(value: &Value) -> String {
    match value {
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        Value::String(text) => text.clone(),
        Value::Number(number) if !number.is_f64() => number.to_string(),
        _ => UNREPRESENTED.into(),
    }
}

/// `str(payload.get(key) or default)`.
pub(crate) fn str_or(payload: &Value, key: &str, default: &str) -> String {
    payload
        .get(key)
        .filter(|value| truthy(value))
        .map_or_else(|| default.to_owned(), py_str)
}

/// `str(value) if value is not None else None`.
fn opt_str(value: Option<&Value>) -> Option<String> {
    value.filter(|value| !value.is_null()).map(py_str)
}

/// `_require_pos_int`: an integer (not a boolean) above zero, or from zero.
pub(crate) fn pos_int(value: Option<&Value>, field: &str, allow_zero: bool) -> Result<u64, Error> {
    match value.and_then(Value::as_u64) {
        Some(number) if allow_zero || number > 0 => Ok(number),
        _ => Err(Error::Failed(format!(
            "Invalid integer for {field}: {}",
            value.map_or("None".into(), Value::to_string)
        ))),
    }
}

/// Days since 1970-01-01 of a proleptic Gregorian date.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let yoe = year - era * 400;
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

/// The date `days` after 1970-01-01, as (year, month, day).
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let doe = days - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(month <= 2), month, day)
}

/// Seconds since the epoch of a `TIMESTAMP_RE` match, or `None` when a field
/// is out of range.
fn epoch_seconds(found: &regex::Captures) -> Option<i64> {
    let num = |group: usize| {
        found
            .get(group)
            .map_or(0, |m| m.as_str().parse::<i64>().unwrap_or(0))
    };
    let (year, month, day) = (num(1), num(2), num(3));
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let month_days = match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    let clock = [num(4), num(5), num(6)];
    let offset = [num(8), num(9).max(num(11)), num(10)];
    let in_range = |[h, m, s]: [i64; 3]| h <= 23 && m <= 59 && s <= 59;
    if !(1..=12).contains(&month)
        || day < 1
        || day > month_days
        || !in_range(clock)
        || !in_range(offset)
    {
        return None;
    }
    let sign = if found.get(7).is_some_and(|m| m.as_str() == "-") {
        -1
    } else {
        1
    };
    let seconds = |[h, m, s]: [i64; 3]| h * 3600 + m * 60 + s;
    Some(days_from_civil(year, month, day) * 86_400 + seconds(clock) - sign * seconds(offset))
}

/// `_normalize_iso_utc`: an ISO 8601 date and time with an offset, as UTC
/// `YYYY-MM-DDTHH:MM:SSZ`. Accepts the extended forms GitHub and most tools
/// write, a subset of what `datetime.fromisoformat` accepts.
pub fn utc_timestamp(raw: &str) -> Result<String, Error> {
    let bad = || Error::Failed(format!("Invalid isoformat string: {raw:?}"));
    if raw.is_empty() {
        return Err(Error::Failed("Missing run created_at timestamp".into()));
    }
    let seconds = TIMESTAMP_RE
        .captures(raw)
        .and_then(|found| epoch_seconds(&found))
        .ok_or_else(bad)?;
    let (year, month, day) = civil_from_days(seconds.div_euclid(86_400));
    if !(1000..=9999).contains(&year) {
        return Err(bad());
    }
    let clock = seconds.rem_euclid(86_400);
    Ok(format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        clock / 3600,
        clock / 60 % 60,
        clock % 60
    ))
}

/// `parse_run_info`.
pub fn parse_run(payload: &Value) -> Result<Run, Error> {
    if !payload.is_object() {
        return Err(Error::Failed("run payload must be a JSON object".into()));
    }
    let id = pos_int(payload.get("id"), "id", false)?;
    let attempt = match payload.get("run_attempt") {
        None => 1,
        value => pos_int(value, "run_attempt", false)?,
    };
    let number = match payload.get("run_number") {
        None => 0,
        value => pos_int(value, "run_number", true)?,
    };
    let created = match payload.get("created_at").filter(|value| truthy(value)) {
        Some(value) => py_str(value),
        None => str_or(payload, "run_started_at", ""),
    };
    let head_repository = payload
        .get("head_repository")
        .filter(|value| value.is_object())
        .and_then(|repo| opt_str(repo.get("full_name")));
    Ok(Run {
        id,
        attempt,
        number,
        name: str_or(payload, "name", ""),
        path: str_or(payload, "path", ""),
        head_branch: str_or(payload, "head_branch", ""),
        head_sha: str_or(payload, "head_sha", ""),
        head_repository,
        event: str_or(payload, "event", ""),
        status: str_or(payload, "status", "unknown"),
        conclusion: opt_str(payload.get("conclusion")),
        created_at: utc_timestamp(&created)?,
        html_url: str_or(payload, "html_url", ""),
    })
}

/// `validate_run_provenance`: the run is this repository's `ci.yml` on
/// `branch`, from a permitted event.
pub fn check_provenance(run: &Run, repo: &str, branch: &str) -> Result<(), Error> {
    let fail = |message: String| Err(Error::Failed(message));
    if run.name != WORKFLOW_NAME || run.path != WORKFLOW_PATH {
        return fail(format!(
            "Unexpected workflow {:?} ({:?})",
            run.name, run.path
        ));
    }
    if !ALLOWED_EVENTS.contains(&run.event.as_str()) {
        return fail(format!("Disallowed workflow run event: {:?}", run.event));
    }
    if run.head_branch != branch {
        return fail(format!("Run branch {:?} != {branch:?}", run.head_branch));
    }
    if run.head_repository.as_deref() != Some(repo) {
        return fail(format!(
            "Run head_repository {:?} != {repo:?}",
            run.head_repository
        ));
    }
    let expected_url = format!("https://github.com/{repo}/actions/runs/{}", run.id);
    if run.html_url != expected_url {
        return fail(format!(
            "Run html_url {:?} != {expected_url:?}",
            run.html_url
        ));
    }
    if !COMMIT_SHA_RE.is_match(&run.head_sha) {
        return fail(format!("Invalid run head_sha: {:?}", run.head_sha));
    }
    Ok(())
}

/// `_resolve_job_target`: the (runner, formula) of a `test-formulae` job.
fn job_target(job: &Value) -> Option<JobKey> {
    let name = str_or(job, "name", "");
    let found = JOB_NAME_RE.captures(&name)?;
    let os = found[1].to_owned();
    if let Some(Value::Array(labels)) = job.get("labels")
        && !labels.is_empty()
        && !labels.iter().any(|label| label.as_str() == Some(&os))
    {
        return None;
    }
    Some((os, found.get(2).map(|m| m.as_str().to_owned())))
}

/// `_extract_steps`: named step conclusions; a later step of the same name wins.
fn job_steps(job: &Value) -> HashMap<String, Option<String>> {
    let Some(Value::Array(steps)) = job.get("steps") else {
        return HashMap::new();
    };
    steps
        .iter()
        .filter_map(|step| match step.get("name") {
            Some(Value::String(name)) if !name.is_empty() => {
                Some((name.clone(), opt_str(step.get("conclusion"))))
            }
            _ => None,
        })
        .collect()
}

/// One entry of the jobs list, or `None` for a job the table ignores.
fn parse_job(job: &Value, run: &Run) -> Result<Option<(JobKey, Job)>, Error> {
    if !job.is_object() {
        return Err(Error::Failed("Job entry must be an object".into()));
    }
    if pos_int(job.get("run_id"), "job run_id", false)? != run.id {
        return Err(Error::Failed(format!("Job run_id != run {}", run.id)));
    }
    if let Some(attempt) = job.get("run_attempt").filter(|value| !value.is_null())
        && pos_int(Some(attempt), "job run_attempt", false)? != run.attempt
    {
        return Err(Error::Failed(format!(
            "Job run_attempt {attempt} != attempt {}",
            run.attempt
        )));
    }
    let Some(key) = job_target(job) else {
        return Ok(None);
    };
    let steps = job_steps(job);
    if steps.contains_key(AGGREGATOR_STEP) {
        return Ok(None);
    }
    let parsed = Job {
        id: pos_int(job.get("id"), "job id", false)?,
        status: str_or(job, "status", "unknown"),
        conclusion: opt_str(job.get("conclusion")),
        formula: key.1.clone(),
        steps,
    };
    Ok(Some((key, parsed)))
}

/// `parse_jobs`: the run's `test-formulae` jobs, bound to its id and attempt.
pub fn parse_jobs(payload: &Value, run: &Run) -> Result<HashMap<JobKey, Job>, Error> {
    let Some(Value::Array(jobs)) = payload.get("jobs") else {
        return Err(Error::Failed("Jobs payload missing jobs list".into()));
    };
    let mut parsed = HashMap::new();
    for job in jobs {
        if let Some((key, job)) = parse_job(job, run)? {
            if parsed.contains_key(&key) {
                return Err(Error::Failed(format!("Duplicate job entry for {key:?}")));
            }
            parsed.insert(key, job);
        }
    }
    Ok(parsed)
}

/// A JSON file, read as `json.loads(path.read_text(encoding="utf-8"))`.
fn read_json(path: &str) -> Result<Value, Error> {
    let text = py::read_text(Path::new(path))?;
    serde_json::from_str(&text).map_err(|error| Error::Failed(format!("{path}: {error}")))
}

/// A run, its jobs and each job's log (`None` when absent).
pub type Bundle = (Run, HashMap<JobKey, Job>, HashMap<JobKey, Option<String>>);

/// `load_offline_bundle`.
pub fn load_offline(
    run_json: &str,
    jobs_json: &str,
    logs_dir: Option<&str>,
) -> Result<Bundle, Error> {
    let run = parse_run(&read_json(run_json)?)?;
    let jobs = parse_jobs(&read_json(jobs_json)?, &run)?;
    let mut logs = HashMap::new();
    for (key, job) in &jobs {
        let log = match logs_dir {
            Some(dir) => {
                let path = Path::new(dir).join(format!("{}.log", job.id));
                if path.is_file() {
                    Some(py::read_text_lossy(&path)?)
                } else {
                    None
                }
            }
            None => None,
        };
        logs.insert(key.clone(), log);
    }
    Ok((run, jobs, logs))
}
