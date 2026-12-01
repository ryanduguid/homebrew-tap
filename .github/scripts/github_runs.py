"""Fetch or load GitHub Actions run metadata, attempt-bound jobs and job logs."""

from __future__ import annotations

import http.client
import json
import pathlib
import re
from dataclasses import dataclass
from datetime import UTC, datetime
from urllib.parse import urlparse

from ci_log_eval import EXPECTED_OSES, JobRecord

WORKFLOW_FILE = "ci.yml"
WORKFLOW_NAME = "Test Homebrew formulae"
API_HOST = "api.github.com"

_REPO_RE = re.compile(r"^[A-Za-z0-9._-]+/[A-Za-z0-9._-]+$")
_BRANCH_RE = re.compile(r"^[A-Za-z0-9._/-]+$")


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


def _require_pos_int(value: object, field: str, allow_zero: bool = False) -> int:
    """Validate an integer run field."""
    if not isinstance(value, int) or (value < 0 if allow_zero else value <= 0):
        raise ValueError(f"Run payload has invalid {field}")
    return value


def parse_run_info(payload: dict[str, object]) -> RunInfo:
    """Parse and validate workflow run JSON metadata."""
    run_id = _require_pos_int(payload.get("id"), "id")
    attempt = _require_pos_int(payload.get("run_attempt", 1), "run_attempt")
    run_number = _require_pos_int(
        payload.get("run_number", 0), "run_number", allow_zero=True
    )
    created_raw = str(payload.get("created_at") or payload.get("run_started_at") or "")
    conclusion_raw = payload.get("conclusion")
    return RunInfo(
        run_id=run_id,
        run_attempt=attempt,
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
    jobs = parse_jobs(_fetch_json(jobs_url, token), run)
    logs = {
        os_key: _fetch_job_log(repo, job.job_id, token)
        for os_key, job in jobs.items()
    }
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
