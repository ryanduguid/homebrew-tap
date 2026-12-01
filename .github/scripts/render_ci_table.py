"""Render and validate the README 'Tested in CI' table from Homebrew CI runs."""

from __future__ import annotations

import argparse
import difflib
import http.client
import json
import os
import pathlib
import re
import sys
from dataclasses import dataclass
from datetime import UTC, datetime
from urllib.parse import urlparse

START_MARKER = "<!-- tested-in-ci:start -->"
END_MARKER = "<!-- tested-in-ci:end -->"
EXPECTED_OSES = ("ubuntu-latest", "macos-latest")
OS_DISPLAY = {"ubuntu-latest": "Ubuntu", "macos-latest": "macOS"}
WORKFLOW_FILE = "ci.yml"
WORKFLOW_NAME = "Test Homebrew formulae"
API_HOST = "api.github.com"

_REPO_RE = re.compile(r"^[A-Za-z0-9._-]+/[A-Za-z0-9._-]+$")
_BRANCH_RE = re.compile(r"^[A-Za-z0-9._/-]+$")
_VERSION_RE = re.compile(r'^\s*version\s+"([^"]+)"', re.MULTILINE)
_URL_RE = re.compile(r'^\s*url\s+"([^"]+)"', re.MULTILINE)
_URL_VER_RE = re.compile(r"(?:^|[-_])v?(\d+(?:\.\d+)+(?:[.-][0-9A-Za-z]+)*)$")
_BOTTLE_BLOCK_RE = re.compile(
    r"^\s*bottle\s+do\b(.*?)^\s*end\b", re.MULTILINE | re.DOTALL
)
_BOTTLE_SHA_RE = re.compile(
    r'sha256\s+(?:cellar:\s+:\w+,\s+)?([a-z0-9_]+):\s+"[0-9a-f]{64}"'
)
_ANSI_RE = re.compile(r"\x1b\[[0-9;?]*[ -/]*[@-~]")
_TS_RE = re.compile(r"^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d+)?Z ")
_AUDIT_RE = re.compile(r"^=== Auditing ([a-z0-9-]+) ===$")
_INSTALL_RE = re.compile(r"^=== Installing ([a-z0-9-]+) \(([^)]+)\) ===$")
_TEST_RE = re.compile(r"^=== Testing ([a-z0-9-]+) ===$")
_POURING_RE = re.compile(
    r"^==> Pouring (([a-z0-9-]+)-(\d[^\s]*\.bottle(?:\.\d+)?\.tar\.gz))$"
)
_NO_CHANGE_LINE = "No formula changed: nothing to audit, install or test."
_ARCHIVE_SUFFIXES = (".tar.gz", ".tar.xz", ".tar.bz2", ".tgz", ".zip")
_CITATION_RE = re.compile(
    r"^Last verified against \[`Test Homebrew formulae` run #(\d+) \(`(\d+)`\)\]"
    r"\((https://github\.com/[^)]+/actions/runs/\d+)\) "
    r"on `(\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z)`"
)
_TABLE_HEADER = "| Formula | Version | Audit | Test | Bottle |"
_TABLE_SEP = "| --- | --- | --- | --- | --- |"


@dataclass(frozen=True)
class FormulaSpec:
    """Metadata parsed from a Homebrew formula Ruby file."""

    name: str
    version: str
    bottles: tuple[str, ...]


@dataclass(frozen=True)
class RunInfo:
    """GitHub Actions workflow run metadata."""

    run_id: int
    run_attempt: int
    run_number: int
    name: str
    head_branch: str
    head_sha: str
    event: str
    status: str
    conclusion: str | None
    created_at: str
    html_url: str


@dataclass(frozen=True)
class JobRecord:
    """GitHub Actions job metadata for one OS runner."""

    job_id: int
    os_key: str
    status: str
    conclusion: str | None
    style_conclusion: str | None


@dataclass
class FormulaEvents:
    """Markers observed for one formula inside a single CI job log."""

    audit_started: bool = False
    install_started: bool = False
    install_flags: tuple[str, ...] = ()
    poured_bottle: str | None = None
    test_started: bool = False


@dataclass
class ParsedLog:
    """Parsed formula lifecycle events from one CI job log."""

    saw_no_change: bool
    order: list[str]
    events: dict[str, FormulaEvents]


@dataclass(frozen=True)
class FormulaOsResult:
    """Evaluated Audit, Test and Bottle status for one formula on one OS."""

    audit: str
    test: str
    bottle_mode: str


@dataclass(frozen=True)
class FormulaRow:
    """Rendered row data for one formula across all expected OSes."""

    name: str
    version: str
    audit: str
    test: str
    bottle: str


def _extract_version_from_url(url: str) -> str:
    """Extract formula version from an upstream archive URL."""
    filename = urlparse(url).path.rsplit("/", 1)[-1]
    for suffix in _ARCHIVE_SUFFIXES:
        if filename.endswith(suffix):
            filename = filename[: -len(suffix)]
            break
    match = _URL_VER_RE.search(filename)
    if not match:
        raise ValueError(f"Could not extract version from formula URL: {url}")
    return match.group(1)


def parse_formula(path: pathlib.Path) -> FormulaSpec:
    """Parse formula name, version and declared bottle tags from a Ruby file."""
    text = path.read_text(encoding="utf-8")
    ver_match = _VERSION_RE.search(text)
    if ver_match:
        version = ver_match.group(1)
    else:
        url_match = _URL_RE.search(text)
        if not url_match:
            raise ValueError(f"{path}: missing both version and url declarations")
        version = _extract_version_from_url(url_match.group(1))
    bottle_match = _BOTTLE_BLOCK_RE.search(text)
    bottles: tuple[str, ...] = ()
    if bottle_match:
        tags = _BOTTLE_SHA_RE.findall(bottle_match.group(1))
        bottles = tuple(dict.fromkeys(tags))
    return FormulaSpec(name=path.stem, version=version, bottles=bottles)


def load_formulas(formula_dir: pathlib.Path) -> list[FormulaSpec]:
    """Load all formulas sorted deterministically by formula name."""
    paths = sorted(formula_dir.glob("*.rb"), key=lambda item: item.stem)
    if not paths:
        raise ValueError(f"No formula files found in {formula_dir}")
    return [parse_formula(path) for path in paths]


def _normalize_iso_utc(raw_timestamp: str) -> str:
    """Validate and normalize an ISO-8601 timestamp to UTC Z format."""
    if not raw_timestamp:
        raise ValueError("Missing run created_at timestamp")
    normalized = (
        raw_timestamp[:-1] + "+00:00"
        if raw_timestamp.endswith("Z")
        else raw_timestamp
    )
    parsed = datetime.fromisoformat(normalized)
    if parsed.tzinfo is None:
        raise ValueError(f"Timestamp lacks timezone offset: {raw_timestamp}")
    return parsed.astimezone(UTC).strftime("%Y-%m-%dT%H:%M:%SZ")


def parse_run_info(payload: dict[str, object]) -> RunInfo:
    """Parse and validate workflow run JSON metadata."""
    run_id = payload.get("id")
    if not isinstance(run_id, int) or run_id <= 0:
        raise ValueError("Run payload missing positive integer id")
    attempt_raw = payload.get("run_attempt", 1)
    if not isinstance(attempt_raw, int) or attempt_raw <= 0:
        raise ValueError("Run payload has invalid run_attempt")
    run_number = payload.get("run_number", 0)
    if not isinstance(run_number, int) or run_number < 0:
        raise ValueError("Run payload has invalid run_number")
    created_raw = str(payload.get("created_at") or payload.get("run_started_at") or "")
    conclusion_raw = payload.get("conclusion")
    return RunInfo(
        run_id=run_id,
        run_attempt=attempt_raw,
        run_number=run_number,
        name=str(payload.get("name") or WORKFLOW_NAME),
        head_branch=str(payload.get("head_branch") or "unknown"),
        head_sha=str(payload.get("head_sha") or ""),
        event=str(payload.get("event") or "unknown"),
        status=str(payload.get("status") or "unknown"),
        conclusion=str(conclusion_raw) if conclusion_raw is not None else None,
        created_at=_normalize_iso_utc(created_raw),
        html_url=str(payload.get("html_url") or ""),
    )


def _resolve_job_os(job: dict[str, object]) -> str | None:
    """Resolve an expected OS matrix key from job labels or job name."""
    labels = job.get("labels")
    if isinstance(labels, list):
        for os_key in EXPECTED_OSES:
            if os_key in labels:
                return os_key
    name = str(job.get("name") or "")
    for os_key in EXPECTED_OSES:
        if f"({os_key})" in name:
            return os_key
    return None


def _find_style_conclusion(job: dict[str, object]) -> str | None:
    """Extract the Check formula style step conclusion if recorded."""
    steps = job.get("steps")
    if not isinstance(steps, list):
        return None
    for step in steps:
        if isinstance(step, dict) and step.get("name") == "Check formula style":
            conclusion = step.get("conclusion")
            return str(conclusion) if conclusion is not None else None
    return None


def parse_jobs(payload: dict[str, object], run: RunInfo) -> dict[str, JobRecord]:
    """Parse jobs payload and enforce exact run_id and run_attempt binding."""
    raw_jobs = payload.get("jobs")
    if not isinstance(raw_jobs, list):
        raise TypeError("Jobs payload missing jobs list")
    result: dict[str, JobRecord] = {}
    for job in raw_jobs:
        if not isinstance(job, dict):
            raise TypeError("Job entry must be an object")
        if job.get("run_id") != run.run_id:
            raise ValueError(
                f"Job run_id {job.get('run_id')} does not match run {run.run_id}"
            )
        job_attempt = job.get("run_attempt")
        if job_attempt is not None and job_attempt != run.run_attempt:
            raise ValueError(
                f"Job run_attempt {job_attempt} does not match attempt {run.run_attempt}"
            )
        os_key = _resolve_job_os(job)
        if os_key is None:
            continue
        if os_key in result:
            raise ValueError(f"Duplicate job entry for OS {os_key}")
        job_id = job.get("id")
        if not isinstance(job_id, int) or job_id <= 0:
            raise ValueError(f"Invalid job id for {os_key}")
        conclusion_raw = job.get("conclusion")
        result[os_key] = JobRecord(
            job_id=job_id,
            os_key=os_key,
            status=str(job.get("status") or "unknown"),
            conclusion=str(conclusion_raw) if conclusion_raw is not None else None,
            style_conclusion=_find_style_conclusion(job),
        )
    return result


def strip_log_line(raw_line: str) -> str:
    """Strip CR, ANSI escapes and leading Actions timestamp, keeping indent."""
    cleaned = _ANSI_RE.sub("", raw_line.rstrip("\r"))
    return _TS_RE.sub("", cleaned, count=1)


def parse_job_log(log_text: str) -> ParsedLog:
    """Parse exact runtime phase markers from a job log."""
    saw_no_change = False
    order: list[str] = []
    events: dict[str, FormulaEvents] = {}
    current_install: str | None = None

    for raw_line in log_text.splitlines():
        line = strip_log_line(raw_line)
        if line == _NO_CHANGE_LINE:
            saw_no_change = True
            current_install = None
            continue
        if match := _AUDIT_RE.match(line):
            name = match.group(1)
            current_install = None
            ev = events.setdefault(name, FormulaEvents())
            ev.audit_started = True
            if name not in order:
                order.append(name)
        elif match := _INSTALL_RE.match(line):
            name = match.group(1)
            ev = events.setdefault(name, FormulaEvents())
            ev.install_started = True
            ev.install_flags = tuple(match.group(2).split())
            current_install = name
        elif match := _POURING_RE.match(line):
            filename, poured_name = match.group(1), match.group(2)
            if (
                current_install is not None
                and poured_name == current_install
                and not filename.startswith(f"{current_install}--")
            ):
                events[current_install].poured_bottle = filename
        elif match := _TEST_RE.match(line):
            name = match.group(1)
            current_install = None
            ev = events.setdefault(name, FormulaEvents())
            ev.test_started = True

    return ParsedLog(saw_no_change=saw_no_change, order=order, events=events)


def _evaluate_missing_log(conclusion: str | None) -> FormulaOsResult:
    """Map missing job log with completed conclusion without guessing passes."""
    if conclusion == "cancelled":
        return FormulaOsResult("Cancelled (no log)", "Cancelled (no log)", "not run")
    if conclusion == "timed_out":
        return FormulaOsResult("Timed out (no log)", "Timed out (no log)", "not run")
    if conclusion == "skipped":
        return FormulaOsResult("Skipped (no log)", "Skipped (no log)", "not run")
    return FormulaOsResult("Unknown (log missing)", "Unknown (log missing)", "unknown")


def _evaluate_absent_formula(
    job: JobRecord, parsed_log: ParsedLog
) -> FormulaOsResult:
    """Evaluate a formula that never reached Auditing inside a completed log."""
    if parsed_log.saw_no_change or (parsed_log.order and job.conclusion == "success"):
        return FormulaOsResult("Not run", "Not run", "not run")
    if job.style_conclusion == "failure":
        return FormulaOsResult(
            "Not run (style failed)", "Not run (style failed)", "not run"
        )
    if job.conclusion == "cancelled":
        return FormulaOsResult("Not run (cancelled)", "Not run (cancelled)", "not run")
    if job.conclusion == "timed_out":
        return FormulaOsResult("Not run (timed out)", "Not run (timed out)", "not run")
    if job.conclusion == "failure" and parsed_log.order:
        return FormulaOsResult(
            "Not run (prior failure)", "Not run (prior failure)", "not run"
        )
    if job.conclusion == "skipped":
        return FormulaOsResult("Skipped", "Skipped", "not run")
    return FormulaOsResult("Unknown (no markers)", "Unknown (no markers)", "unknown")


def _terminal_outcome(conclusion: str | None) -> str:
    """Map job terminal failure/cancellation state for an incomplete step."""
    if conclusion == "failure":
        return "Fail"
    if conclusion == "cancelled":
        return "Cancelled"
    if conclusion == "timed_out":
        return "Timed out"
    return "Unknown"


def _bottle_mode_for_event(formula: FormulaSpec, ev: FormulaEvents) -> str:
    """Determine how a formula was installed in CI from its log events."""
    if not ev.install_started:
        return "not run"
    if ev.poured_bottle:
        return "poured"
    if "--build-from-source" in ev.install_flags:
        return "source fallback" if formula.bottles else "source"
    return "bottle"


def evaluate_formula_os(
    formula: FormulaSpec, job: JobRecord | None, parsed_log: ParsedLog | None
) -> FormulaOsResult:
    """Evaluate exact Audit, Test and Bottle outcome for one formula on one OS."""
    if job is None:
        return FormulaOsResult("Missing", "Missing", "not run")
    if job.status != "completed":
        return FormulaOsResult("Pending", "Pending", "pending")
    if parsed_log is None:
        return _evaluate_missing_log(job.conclusion)
    ev = parsed_log.events.get(formula.name)
    if ev is None:
        return _evaluate_absent_formula(job, parsed_log)

    is_last = parsed_log.order[-1] == formula.name
    if ev.install_started:
        audit = "Pass"
    elif not is_last:
        audit = "Unknown"
    else:
        audit = _terminal_outcome(job.conclusion)

    if not ev.install_started:
        test = "Not run"
    elif not ev.test_started:
        outcome = _terminal_outcome(job.conclusion)
        test = (
            "Not run (install failed)"
            if outcome == "Fail"
            else f"Not run ({outcome.lower()})"
        )
    elif (not is_last) or job.conclusion == "success":
        test = "Pass"
    else:
        test = _terminal_outcome(job.conclusion)

    return FormulaOsResult(
        audit=audit,
        test=test,
        bottle_mode=_bottle_mode_for_event(formula, ev),
    )


def _summarize_status(ubuntu_status: str, macos_status: str) -> str:
    """Summarize Audit or Test status cleanly across Ubuntu and macOS."""
    u_label = OS_DISPLAY["ubuntu-latest"]
    m_label = OS_DISPLAY["macos-latest"]
    if ubuntu_status == macos_status:
        return f"{ubuntu_status} ({u_label}, {m_label})"
    return f"{ubuntu_status} ({u_label}), {macos_status} ({m_label})"


def _format_bottle_cell(
    formula: FormulaSpec, ubuntu_res: FormulaOsResult, macos_res: FormulaOsResult
) -> str:
    """Format Bottle column cell from declared bottles and observed CI installs."""
    if not formula.bottles:
        if ubuntu_res.bottle_mode == "source" and macos_res.bottle_mode == "source":
            return "Source only"
        return "None"
    tags = ", ".join(f"`{tag}`" for tag in formula.bottles)
    if ubuntu_res.bottle_mode == "poured" and macos_res.bottle_mode == "poured":
        return f"{tags} (poured in CI)"
    return (
        f"{tags} ({OS_DISPLAY['ubuntu-latest']} {ubuntu_res.bottle_mode}, "
        f"{OS_DISPLAY['macos-latest']} {macos_res.bottle_mode})"
    )


def build_rows(
    formulas: list[FormulaSpec],
    jobs: dict[str, JobRecord],
    logs: dict[str, str | None],
) -> list[FormulaRow]:
    """Build deterministic table rows across all formulas and expected OSes."""
    parsed_logs: dict[str, ParsedLog | None] = {}
    for os_key in EXPECTED_OSES:
        raw_log = logs.get(os_key)
        parsed_logs[os_key] = parse_job_log(raw_log) if raw_log is not None else None

    rows: list[FormulaRow] = []
    for formula in formulas:
        ubuntu_res = evaluate_formula_os(
            formula, jobs.get("ubuntu-latest"), parsed_logs["ubuntu-latest"]
        )
        macos_res = evaluate_formula_os(
            formula, jobs.get("macos-latest"), parsed_logs["macos-latest"]
        )
        rows.append(
            FormulaRow(
                name=formula.name,
                version=formula.version,
                audit=_summarize_status(ubuntu_res.audit, macos_res.audit),
                test=_summarize_status(ubuntu_res.test, macos_res.test),
                bottle=_format_bottle_cell(formula, ubuntu_res, macos_res),
            )
        )
    return rows


def render_ci_block(run: RunInfo, rows: list[FormulaRow]) -> str:
    """Render deterministic Markdown section body placed between CI table markers."""
    short_sha = run.head_sha[:7] if run.head_sha else "unknown"
    outcome = run.conclusion or run.status
    citation = (
        f"Last verified against [`{run.name}` run #{run.run_number} (`{run.run_id}`)]"
        f"({run.html_url}) on `{run.created_at}` "
        f"(`{run.head_branch}` at `{short_sha}`, event `{run.event}`, result `{outcome}`)."
    )
    lines = [citation, "", _TABLE_HEADER, _TABLE_SEP]
    for row in rows:
        lines.append(
            f"| `{row.name}` | {row.version} | {row.audit} | {row.test} | {row.bottle} |"
        )
    return "\n".join(lines)


def _extract_block_span(readme_text: str) -> tuple[int, int]:
    """Locate the content span strictly between start and end markers."""
    start_count = readme_text.count(START_MARKER)
    end_count = readme_text.count(END_MARKER)
    if start_count != 1 or end_count != 1:
        raise ValueError(
            f"Expected exactly 1 {START_MARKER} and 1 {END_MARKER}, "
            f"found {start_count} and {end_count}"
        )
    start_idx = readme_text.index(START_MARKER) + len(START_MARKER)
    end_idx = readme_text.index(END_MARKER)
    if end_idx <= start_idx:
        raise ValueError(f"{END_MARKER} appears before {START_MARKER}")
    return start_idx, end_idx


def replace_ci_block(readme_text: str, rendered_block: str) -> str:
    """Replace the CI table block between markers deterministically."""
    start_idx, end_idx = _extract_block_span(readme_text)
    return f"{readme_text[:start_idx]}\n{rendered_block}\n{readme_text[end_idx:]}"


def check_readme_structure(
    readme_text: str, formulas: list[FormulaSpec], strict_inventory: bool = False
) -> list[str]:
    """Validate README markers, run citation, columns and formula rows."""
    errors: list[str] = []
    try:
        start_idx, end_idx = _extract_block_span(readme_text)
    except ValueError as exc:
        return [str(exc)]

    lines = [line.strip() for line in readme_text[start_idx:end_idx].strip().splitlines()]
    if len(lines) < 5:
        return ["CI table block is incomplete"]
    if not _CITATION_RE.match(lines[0]):
        errors.append("Missing or malformed run citation line")
    if lines[2] != _TABLE_HEADER or lines[3] != _TABLE_SEP:
        errors.append("Missing or malformed Tested in CI Markdown table header")

    seen: list[str] = []
    for row_line in lines[4:]:
        parts = [cell.strip() for cell in row_line.strip("|").split("|")]
        if len(parts) != 5 or not parts[0].startswith("`") or not parts[0].endswith("`"):
            errors.append(f"Malformed table row: {row_line}")
            continue
        if any(not cell for cell in parts):
            errors.append(f"Empty table cell in row: {row_line}")
        seen.append(parts[0][1:-1])

    known = {item.name for item in formulas}
    if seen != sorted(set(seen)):
        errors.append("Table formulas must be unique and sorted by name")
    unknown = [name for name in seen if name not in known]
    if unknown:
        errors.append(f"Table references unknown formulas: {unknown}")
    if strict_inventory and seen != [item.name for item in formulas]:
        errors.append("Table formula list does not match Formula directory")
    return errors


def _github_headers(token: str | None) -> dict[str, str]:
    """Construct standard headers for GitHub REST API requests."""
    headers = {
        "Accept": "application/vnd.github+json",
        "User-Agent": "homebrew-tap-ci-table",
        "X-GitHub-Api-Version": "2022-11-28",
    }
    if token:
        headers["Authorization"] = f"Bearer {token}"
    return headers


def _https_get(
    url: str, headers: dict[str, str], max_redirects: int = 3
) -> tuple[int, bytes]:
    """Perform HTTPS GET with redirect validation and cross-host auth stripping."""
    current = url
    req_headers = dict(headers)
    for _ in range(max_redirects + 1):
        parsed = urlparse(current)
        if parsed.scheme != "https" or not parsed.netloc:
            raise RuntimeError(f"Refusing non-HTTPS URL: {current}")
        path = parsed.path or "/"
        if parsed.query:
            path = f"{path}?{parsed.query}"
        conn = http.client.HTTPSConnection(parsed.netloc, timeout=30)
        try:
            conn.request("GET", path, headers=req_headers)
            resp = conn.getresponse()
            body = resp.read()
            location = resp.getheader("Location")
        finally:
            conn.close()
        if resp.status in (301, 302, 303, 307, 308) and location:
            if urlparse(location).netloc != parsed.netloc:
                req_headers.pop("Authorization", None)
            current = location
            continue
        return resp.status, body
    raise RuntimeError(f"Exceeded maximum redirects fetching {url}")


def _fetch_json(url: str, token: str | None) -> dict[str, object]:
    """Fetch JSON object from GitHub REST API."""
    status, body = _https_get(url, _github_headers(token))
    if status != 200:
        raise RuntimeError(f"GitHub API request failed ({status}) for {url}")
    data = json.loads(body.decode("utf-8"))
    if not isinstance(data, dict):
        raise TypeError(f"Expected JSON object from {url}")
    return data


def _fetch_job_log(repo: str, job_id: int, token: str | None) -> str | None:
    """Fetch plain-text job log; return None only on expired/missing logs (404/410)."""
    url = f"https://{API_HOST}/repos/{repo}/actions/jobs/{job_id}/logs"
    status, body = _https_get(url, _github_headers(token))
    if status in (404, 410):
        return None
    if status in (401, 403):
        raise RuntimeError(
            f"Authentication required (HTTP {status}) to download log for job {job_id}"
        )
    if status != 200:
        raise RuntimeError(f"Failed to download log for job {job_id} (HTTP {status})")
    return body.decode("utf-8", errors="replace")


def fetch_live_run_bundle(
    repo: str, run_id: int | None, branch: str, token: str | None
) -> tuple[RunInfo, dict[str, JobRecord], dict[str, str | None]]:
    """Fetch run metadata, attempt-bound jobs and job logs from GitHub REST API."""
    if not _REPO_RE.fullmatch(repo):
        raise ValueError(f"Invalid repository name: {repo}")
    if not _BRANCH_RE.fullmatch(branch):
        raise ValueError(f"Invalid branch name: {branch}")

    if run_id is None:
        runs_url = (
            f"https://{API_HOST}/repos/{repo}/actions/workflows/{WORKFLOW_FILE}/runs"
            f"?branch={branch}&status=completed&per_page=10"
        )
        runs_data = _fetch_json(runs_url, token)
        candidates = runs_data.get("workflow_runs")
        if not isinstance(candidates, list) or not candidates:
            raise RuntimeError(
                f"No completed {WORKFLOW_FILE} runs found on branch {branch}"
            )
        run = parse_run_info(candidates[0])
    else:
        run_url = f"https://{API_HOST}/repos/{repo}/actions/runs/{run_id}"
        run = parse_run_info(_fetch_json(run_url, token))

    jobs_url = (
        f"https://{API_HOST}/repos/{repo}/actions/runs/{run.run_id}"
        f"/attempts/{run.run_attempt}/jobs?per_page=100"
    )
    jobs_payload = _fetch_json(jobs_url, token)
    jobs = parse_jobs(jobs_payload, run)
    logs: dict[str, str | None] = {}
    for os_key, job in jobs.items():
        logs[os_key] = _fetch_job_log(repo, job.job_id, token)
    return run, jobs, logs


def load_offline_bundle(
    run_json: pathlib.Path,
    jobs_json: pathlib.Path,
    logs_dir: pathlib.Path | None,
) -> tuple[RunInfo, dict[str, JobRecord], dict[str, str | None]]:
    """Load run metadata, attempt-bound jobs and optional job logs from disk."""
    run = parse_run_info(json.loads(run_json.read_text(encoding="utf-8")))
    jobs = parse_jobs(json.loads(jobs_json.read_text(encoding="utf-8")), run)
    logs: dict[str, str | None] = {}
    for os_key, job in jobs.items():
        if logs_dir is None:
            logs[os_key] = None
            continue
        log_path = logs_dir / f"{job.job_id}.log"
        logs[os_key] = (
            log_path.read_text(encoding="utf-8", errors="replace")
            if log_path.is_file()
            else None
        )
    return run, jobs, logs


def _build_arg_parser() -> argparse.ArgumentParser:
    """Create CLI argument parser."""
    parser = argparse.ArgumentParser(
        description="Render or verify the README 'Tested in CI' table."
    )
    parser.add_argument(
        "--formula-dir", type=pathlib.Path, default=pathlib.Path("Formula")
    )
    parser.add_argument("--readme", type=pathlib.Path, default=pathlib.Path("README.md"))
    parser.add_argument("--repo", default="ryanduguid/homebrew-tap")
    parser.add_argument("--branch", default="main")
    parser.add_argument("--run-id", type=int, default=None)
    parser.add_argument("--run-json", type=pathlib.Path, default=None)
    parser.add_argument("--jobs-json", type=pathlib.Path, default=None)
    parser.add_argument("--logs-dir", type=pathlib.Path, default=None)
    parser.add_argument("--strict-inventory", action="store_true")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--write", action="store_true", help="Update README.md in place.")
    mode.add_argument(
        "--check",
        action="store_true",
        help="Verify README.md matches rendered output.",
    )
    mode.add_argument(
        "--check-readme",
        action="store_true",
        help="Validate README.md markers, table columns and formula rows offline.",
    )
    return parser


def _verify_readme_diff(readme_path: pathlib.Path, rendered_block: str) -> int:
    """Compare README against rendered block and print unified diff on mismatch."""
    current = readme_path.read_text(encoding="utf-8")
    expected = replace_ci_block(current, rendered_block)
    if current == expected:
        return 0
    diff = difflib.unified_diff(
        current.splitlines(),
        expected.splitlines(),
        fromfile=str(readme_path),
        tofile="rendered",
        lineterm="",
    )
    print("\n".join(diff), file=sys.stderr)
    return 1


def main(argv: list[str] | None = None) -> int:
    """CLI entry point returning POSIX exit status."""
    args = _build_arg_parser().parse_args(argv)
    formulas = load_formulas(args.formula_dir)
    if args.check_readme:
        errors = check_readme_structure(
            args.readme.read_text(encoding="utf-8"),
            formulas,
            strict_inventory=args.strict_inventory,
        )
        for err in errors:
            print(err, file=sys.stderr)
        return 1 if errors else 0
    if bool(args.run_json) != bool(args.jobs_json):
        print("--run-json and --jobs-json must be supplied together", file=sys.stderr)
        return 2
    if args.run_json and args.jobs_json:
        run, jobs, logs = load_offline_bundle(args.run_json, args.jobs_json, args.logs_dir)
    else:
        token = os.environ.get("GH_TOKEN") or os.environ.get("GITHUB_TOKEN")
        run, jobs, logs = fetch_live_run_bundle(
            args.repo, args.run_id, args.branch, token
        )
    rendered_block = render_ci_block(run, build_rows(formulas, jobs, logs))
    if args.write:
        updated = replace_ci_block(args.readme.read_text(encoding="utf-8"), rendered_block)
        args.readme.write_text(updated, encoding="utf-8", newline="\n")
        return 0
    if args.check:
        return _verify_readme_diff(args.readme, rendered_block)
    print(rendered_block)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
