"""Fetch or load GitHub Actions run metadata, attempt-bound jobs and job logs.

Requires Python 3.11+ for ``datetime.UTC`` and ``str.removeprefix``.
"""

from __future__ import annotations

import base64
import json
import pathlib
import re
from dataclasses import dataclass
from datetime import UTC, datetime
from typing import NoReturn

from ci_log_eval import (
    AGGREGATOR_STEP_NAME,
    STYLE_STEP_NAME,
    FormulaSpec,
    JobRecord,
    StepOutcome,
    parse_formula_text,
)
from https_safe import https_get

WORKFLOW_FILE = "ci.yml"
WORKFLOW_PATH = f".github/workflows/{WORKFLOW_FILE}"
WORKFLOW_NAME = "Test Homebrew formulae"
API_HOST = "api.github.com"
_ALLOWED_RUN_EVENTS = frozenset({"push", "schedule", "workflow_dispatch"})

_REPO_RE = re.compile(r"^[A-Za-z0-9._-]+/[A-Za-z0-9._-]+$")
_BRANCH_RE = re.compile(r"^[A-Za-z0-9._/-]+$")
_COMMIT_SHA_RE = re.compile(r"^[0-9a-f]{40}$")
_NEXT_LINK_RE = re.compile(r'<([^>]+)>\s*;\s*rel="next"')
_MAX_JOB_PAGES = 20
_JOB_NAME_RE = re.compile(
    r"^test-formulae \((ubuntu-latest|macos-latest)(?:, ([a-z0-9-]+))?\)$"
)

JobKey = tuple[str, str | None]


@dataclass(frozen=True)
class RunInfo:
    """GitHub Actions workflow run metadata."""

    run_id: int
    run_attempt: int
    run_number: int
    name: str
    path: str
    head_branch: str
    head_sha: str
    head_repository: str | None
    event: str
    status: str
    conclusion: str | None
    created_at: str
    html_url: str


def _normalize_iso_utc(raw_timestamp: str) -> str:
    """Validate and normalize an ISO-8601 timestamp to UTC Z format."""
    if not raw_timestamp:
        raise ValueError("Missing run created_at timestamp")
    normalized = f"{raw_timestamp[:-1]}+00:00" if raw_timestamp.endswith("Z") else raw_timestamp
    parsed = datetime.fromisoformat(normalized)
    if parsed.tzinfo is None:
        raise ValueError(f"Timestamp lacks timezone offset: {raw_timestamp}")
    return parsed.astimezone(UTC).strftime("%Y-%m-%dT%H:%M:%SZ")


def _require_pos_int(value: object, field: str, allow_zero: bool = False) -> int:
    """Validate an integer field, rejecting booleans and invalid bounds."""
    if (
        isinstance(value, bool)
        or not isinstance(value, int)
        or (value < 0 if allow_zero else value <= 0)
    ):
        raise ValueError(f"Invalid integer for {field}: {value!r}")
    return value


def parse_run_info(payload: dict[str, object]) -> RunInfo:
    """Parse and validate workflow run JSON metadata."""
    run_id = _require_pos_int(payload.get("id"), "id")
    attempt = _require_pos_int(payload.get("run_attempt", 1), "run_attempt")
    run_number = _require_pos_int(payload.get("run_number", 0), "run_number", allow_zero=True)
    created_raw = str(payload.get("created_at") or payload.get("run_started_at") or "")
    conclusion_raw = payload.get("conclusion")
    head_repo = payload.get("head_repository")
    head_full = (
        str(head_repo.get("full_name"))
        if isinstance(head_repo, dict) and head_repo.get("full_name") is not None
        else None
    )
    return RunInfo(
        run_id=run_id,
        run_attempt=attempt,
        run_number=run_number,
        name=str(payload.get("name") or ""),
        path=str(payload.get("path") or ""),
        head_branch=str(payload.get("head_branch") or ""),
        head_sha=str(payload.get("head_sha") or ""),
        head_repository=head_full,
        event=str(payload.get("event") or ""),
        status=str(payload.get("status") or "unknown"),
        conclusion=str(conclusion_raw) if conclusion_raw is not None else None,
        created_at=_normalize_iso_utc(created_raw),
        html_url=str(payload.get("html_url") or ""),
    )


def validate_run_provenance(
    run: RunInfo, repo: str, branch: str, expected_run_id: int | None = None
) -> None:
    """Bind run metadata strictly to repo, workflow, branch, permitted event and URL."""
    if expected_run_id is not None and run.run_id != expected_run_id:
        raise ValueError(f"Run ID {run.run_id} != requested {expected_run_id}")
    if run.name != WORKFLOW_NAME or run.path != WORKFLOW_PATH:
        raise ValueError(f"Unexpected workflow {run.name!r} ({run.path!r})")
    if run.event not in _ALLOWED_RUN_EVENTS:
        raise ValueError(f"Disallowed workflow run event: {run.event!r}")
    if run.head_branch != branch:
        raise ValueError(f"Run branch {run.head_branch!r} != {branch!r}")
    if run.head_repository != repo:
        raise ValueError(f"Run head_repository {run.head_repository!r} != {repo!r}")
    expected_url = f"https://github.com/{repo}/actions/runs/{run.run_id}"
    if run.html_url != expected_url:
        raise ValueError(f"Run html_url {run.html_url!r} != {expected_url!r}")
    if not _COMMIT_SHA_RE.fullmatch(run.head_sha):
        raise ValueError(f"Invalid run head_sha: {run.head_sha!r}")


def _resolve_job_target(job: dict[str, object]) -> JobKey | None:
    """Resolve (os_key, formula_name_or_none) for test-formulae jobs only."""
    match = _JOB_NAME_RE.match(str(job.get("name") or ""))
    if not match:
        return None
    os_key, formula_name = match.group(1), match.group(2)
    labels = job.get("labels")
    if isinstance(labels, list) and labels and os_key not in labels:
        return None
    return os_key, formula_name


def _extract_steps(job: dict[str, object]) -> dict[str, StepOutcome]:
    """Extract named step conclusions and timestamps from a job JSON entry."""
    raw_steps = job.get("steps")
    if not isinstance(raw_steps, list):
        return {}
    steps: dict[str, StepOutcome] = {}
    for step in raw_steps:
        if not isinstance(step, dict):
            continue
        step_name = step.get("name")
        if not isinstance(step_name, str) or not step_name:
            continue
        conclusion = step.get("conclusion")
        started_at = step.get("started_at")
        completed_at = step.get("completed_at")
        steps[step_name] = StepOutcome(
            conclusion=str(conclusion) if conclusion is not None else None,
            started_at=str(started_at) if started_at is not None else None,
            completed_at=str(completed_at) if completed_at is not None else None,
        )
    return steps


def parse_jobs(payload: dict[str, object], run: RunInfo) -> dict[JobKey, JobRecord]:
    """Parse jobs payload and enforce exact run_id, run_attempt and step extraction."""
    raw_jobs = payload.get("jobs")
    if not isinstance(raw_jobs, list):
        raise TypeError("Jobs payload missing jobs list")
    result: dict[JobKey, JobRecord] = {}
    for job in raw_jobs:
        if not isinstance(job, dict):
            raise TypeError("Job entry must be an object")
        if _require_pos_int(job.get("run_id"), "job run_id") != run.run_id:
            raise ValueError(f"Job run_id {job.get('run_id')} != run {run.run_id}")
        job_attempt = job.get("run_attempt")
        if (
            job_attempt is not None
            and _require_pos_int(job_attempt, "job run_attempt") != run.run_attempt
        ):
            raise ValueError(f"Job run_attempt {job_attempt} != attempt {run.run_attempt}")
        target = _resolve_job_target(job)
        if target is None:
            continue
        steps = _extract_steps(job)
        if AGGREGATOR_STEP_NAME in steps:
            continue
        if target in result:
            raise ValueError(f"Duplicate job entry for {target}")
        os_key, formula_name = target
        job_id = _require_pos_int(job.get("id"), f"job id for {target}")
        conclusion_raw = job.get("conclusion")
        style_step = steps.get(STYLE_STEP_NAME)
        result[target] = JobRecord(
            job_id=job_id,
            os_key=os_key,
            status=str(job.get("status") or "unknown"),
            conclusion=str(conclusion_raw) if conclusion_raw is not None else None,
            style_conclusion=style_step.conclusion if style_step else None,
            formula_name=formula_name,
            steps=steps,
        )
    return result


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


def _raise_http_error(action: str, status: int, headers: dict[str, str]) -> NoReturn:
    """Raise an explicit error distinguishing rate limits from auth or server errors."""
    if status == 429 or (status == 403 and headers.get("x-ratelimit-remaining") == "0"):
        raise RuntimeError(f"GitHub API rate limit exceeded (HTTP {status}) {action}")
    if status in (401, 403):
        raise RuntimeError(f"Authentication required (HTTP {status}) {action}")
    raise RuntimeError(f"GitHub API request failed (HTTP {status}) {action}")


def _fetch_json_with_headers(
    url: str, token: str | None
) -> tuple[dict[str, object], dict[str, str]]:
    """Fetch JSON object and lowercase response headers from GitHub REST API."""
    status, body, resp_headers = https_get(url, _github_headers(token))
    if status != 200:
        _raise_http_error(f"for {url}", status, resp_headers)
    data = json.loads(body.decode("utf-8"))
    if not isinstance(data, dict):
        raise TypeError(f"Expected JSON object from {url}")
    return data, resp_headers


def _fetch_json(url: str, token: str | None) -> dict[str, object]:
    """Fetch JSON object from GitHub REST API."""
    return _fetch_json_with_headers(url, token)[0]


def _fetch_job_log(repo: str, job_id: int, token: str | None) -> str | None:
    """Fetch plain-text job log; return None only on expired/missing logs (404/410)."""
    url = f"https://{API_HOST}/repos/{repo}/actions/jobs/{job_id}/logs"
    status, body, resp_headers = https_get(url, _github_headers(token))
    if status in (404, 410):
        return None
    if status != 200:
        _raise_http_error(f"downloading log for job {job_id}", status, resp_headers)
    return body.decode("utf-8", errors="replace")


def _validate_repo_and_branch(repo: str, branch: str) -> None:
    """Validate repository owner/name and branch reference without traversal."""
    if not _REPO_RE.fullmatch(repo) or ".." in repo or any(
        seg == "." for seg in repo.split("/")
    ):
        raise ValueError(f"Invalid repository name: {repo}")
    if (
        not _BRANCH_RE.fullmatch(branch)
        or branch.startswith("/")
        or branch.endswith("/")
        or "//" in branch
        or ".." in branch
        or any(seg == "." for seg in branch.split("/"))
    ):
        raise ValueError(f"Invalid branch name: {branch}")


def _select_repo_run(candidates: object, repo: str, branch: str) -> RunInfo:
    """Select latest completed, provenance-verified workflow run for repo/branch."""
    if isinstance(candidates, list):
        for candidate in candidates:
            if not isinstance(candidate, dict):
                continue
            try:
                run = parse_run_info(candidate)
                validate_run_provenance(run, repo, branch)
            except ValueError:
                continue
            return run
    raise RuntimeError(f"No completed {WORKFLOW_FILE} runs found on branch {branch}")


def _next_jobs_page_url(link_header: str | None, base_url: str) -> str | None:
    """Extract and scope-validate next-page jobs URL from Link header."""
    if not link_header:
        return None
    match = _NEXT_LINK_RE.search(link_header)
    if not match:
        return None
    next_url = match.group(1)
    if not next_url.startswith(f"{base_url}?"):
        raise RuntimeError(f"Unexpected pagination target: {next_url!r}")
    return next_url


def _update_expected_total(payload: dict[str, object], expected_total: int | None) -> int:
    """Validate required jobs total_count presence and cross-page consistency."""
    if "total_count" not in payload:
        raise RuntimeError("Jobs payload missing total_count")
    page_total = _require_pos_int(payload.get("total_count"), "jobs total_count", allow_zero=True)
    if expected_total is not None and page_total != expected_total:
        raise RuntimeError(f"Inconsistent jobs total_count: {page_total} != {expected_total}")
    return page_total


def _fetch_all_jobs(repo: str, run: RunInfo, token: str | None) -> dict[JobKey, JobRecord]:
    """Fetch all attempt jobs across paginated GitHub REST pages."""
    base_url = (
        f"https://{API_HOST}/repos/{repo}/actions/runs/{run.run_id}"
        f"/attempts/{run.run_attempt}/jobs"
    )
    next_url: str | None = f"{base_url}?per_page=100"
    seen_urls: set[str] = set()
    all_jobs: list[object] = []
    expected_total: int | None = None
    for _ in range(_MAX_JOB_PAGES):
        if next_url in seen_urls:
            raise RuntimeError(f"Pagination loop detected at {next_url}")
        seen_urls.add(next_url)
        payload, headers = _fetch_json_with_headers(next_url, token)
        expected_total = _update_expected_total(payload, expected_total)
        page_jobs = payload.get("jobs")
        if not isinstance(page_jobs, list):
            raise TypeError("Jobs payload missing jobs list")
        all_jobs.extend(page_jobs)
        next_url = _next_jobs_page_url(headers.get("link"), base_url)
        if next_url is None:
            if len(all_jobs) != expected_total:
                raise RuntimeError(f"Incomplete jobs response: {len(all_jobs)} != {expected_total}")
            return parse_jobs({"jobs": all_jobs}, run)
    raise RuntimeError(f"Exceeded {_MAX_JOB_PAGES} job pages for run {run.run_id}")


def _parse_formula_tree_entry(entry: object) -> tuple[str, str] | None:
    """Return (stem, blob_sha) for a top-level .rb blob entry, else None."""
    if not isinstance(entry, dict) or entry.get("type") != "blob":
        return None
    rel_path = str(entry.get("path") or "")
    blob_sha = str(entry.get("sha") or "")
    if "/" in rel_path or not rel_path.endswith(".rb"):
        return None
    if not _COMMIT_SHA_RE.fullmatch(blob_sha):
        raise ValueError(f"Invalid blob sha for {rel_path}: {blob_sha!r}")
    return rel_path[:-3], blob_sha


def _extract_formula_entries(tree_payload: dict[str, object], head_sha: str) -> list[tuple[str, str]]:
    """Extract sorted (formula_stem, blob_sha) pairs from a Git tree payload."""
    if tree_payload.get("truncated") is not False:
        raise RuntimeError(f"Formula tree truncated or unverified at {head_sha}")
    raw_entries = tree_payload.get("tree")
    if not isinstance(raw_entries, list):
        raise TypeError("Formula tree payload missing tree list")
    entries = [
        parsed
        for entry in raw_entries
        if (parsed := _parse_formula_tree_entry(entry)) is not None
    ]
    if not entries:
        raise ValueError(f"No formula files found in tree {head_sha}:Formula")
    return sorted(entries, key=lambda item: item[0])


def _resolve_formula_tree_sha(repo: str, head_sha: str, token: str | None) -> str:
    """Resolve commit head_sha to its root tree SHA and return the Formula subtree SHA."""
    commit = _fetch_json(f"https://{API_HOST}/repos/{repo}/git/commits/{head_sha}", token)
    tree_obj = commit.get("tree")
    root_sha = str(tree_obj.get("sha") or "") if isinstance(tree_obj, dict) else ""
    if not _COMMIT_SHA_RE.fullmatch(root_sha):
        raise ValueError(f"Invalid commit tree sha at {head_sha}: {root_sha!r}")
    root_tree = _fetch_json(f"https://{API_HOST}/repos/{repo}/git/trees/{root_sha}", token)
    if root_tree.get("truncated") is not False:
        raise RuntimeError(f"Root tree truncated or unverified at {head_sha}")
    raw_entries = root_tree.get("tree")
    if not isinstance(raw_entries, list):
        raise TypeError("Root tree payload missing tree list")
    for entry in raw_entries:
        if (
            isinstance(entry, dict)
            and entry.get("path") == "Formula"
            and entry.get("type") == "tree"
        ):
            formula_sha = str(entry.get("sha") or "")
            if not _COMMIT_SHA_RE.fullmatch(formula_sha):
                raise ValueError(f"Invalid Formula tree sha at {head_sha}: {formula_sha!r}")
            return formula_sha
    raise ValueError(f"Formula tree not found at {head_sha}")


def _fetch_run_formulas(repo: str, head_sha: str, token: str | None) -> list[FormulaSpec]:
    """Load all Formula/*.rb definitions directly from head_sha via Git Data API."""
    formula_sha = _resolve_formula_tree_sha(repo, head_sha, token)
    tree_url = f"https://{API_HOST}/repos/{repo}/git/trees/{formula_sha}"
    entries = _extract_formula_entries(_fetch_json(tree_url, token), head_sha)
    formulas: list[FormulaSpec] = []
    for stem, blob_sha in entries:
        blob = _fetch_json(f"https://{API_HOST}/repos/{repo}/git/blobs/{blob_sha}", token)
        content = blob.get("content")
        if blob.get("encoding") != "base64" or not isinstance(content, str):
            raise ValueError(f"Unexpected blob encoding for {stem}.rb")
        text = base64.b64decode(content).decode("utf-8")
        formulas.append(parse_formula_text(stem, text, source=f"{head_sha}:Formula/{stem}.rb"))
    return formulas


def fetch_live_run_bundle(
    repo: str, run_id: int | None, branch: str, token: str | None
) -> tuple[RunInfo, dict[JobKey, JobRecord], dict[JobKey, str | None], list[FormulaSpec]]:
    """Fetch run metadata, paginated jobs, logs and commit-bound formulas."""
    _validate_repo_and_branch(repo, branch)
    if run_id is not None:
        _require_pos_int(run_id, "run_id")
        run_url = f"https://{API_HOST}/repos/{repo}/actions/runs/{run_id}"
        run = parse_run_info(_fetch_json(run_url, token))
        validate_run_provenance(run, repo, branch, expected_run_id=run_id)
    else:
        runs_url = (
            f"https://{API_HOST}/repos/{repo}/actions/workflows/{WORKFLOW_FILE}/runs"
            f"?branch={branch}&status=completed&per_page=10"
        )
        run = _select_repo_run(_fetch_json(runs_url, token).get("workflow_runs"), repo, branch)

    jobs = _fetch_all_jobs(repo, run, token)
    logs = {key: _fetch_job_log(repo, job.job_id, token) for key, job in jobs.items()}
    formulas = _fetch_run_formulas(repo, run.head_sha, token)
    return run, jobs, logs, formulas


def load_offline_bundle(
    run_json: pathlib.Path,
    jobs_json: pathlib.Path,
    logs_dir: pathlib.Path | None,
) -> tuple[RunInfo, dict[JobKey, JobRecord], dict[JobKey, str | None]]:
    """Load run metadata, attempt-bound jobs and optional job logs from disk."""
    run = parse_run_info(json.loads(run_json.read_text(encoding="utf-8")))
    jobs = parse_jobs(json.loads(jobs_json.read_text(encoding="utf-8")), run)
    logs: dict[JobKey, str | None] = {}
    for key, job in jobs.items():
        if logs_dir is None:
            logs[key] = None
            continue
        log_path = logs_dir / f"{job.job_id}.log"
        logs[key] = (
            log_path.read_text(encoding="utf-8", errors="replace")
            if log_path.is_file()
            else None
        )
    return run, jobs, logs
