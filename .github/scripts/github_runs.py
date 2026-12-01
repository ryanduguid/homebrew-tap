"""Fetch or load GitHub Actions run metadata, attempt-bound jobs and job logs.

Requires Python 3.11+ for ``datetime.UTC`` and ``str.removeprefix``.
"""

from __future__ import annotations

import http.client
import ipaddress
import json
import pathlib
import re
from dataclasses import dataclass
from datetime import UTC, datetime
from typing import NoReturn
from urllib.parse import urljoin, urlparse

from ci_log_eval import EXPECTED_OSES, JobRecord

WORKFLOW_FILE = "ci.yml"
WORKFLOW_NAME = "Test Homebrew formulae"
API_HOST = "api.github.com"
_MAX_RESPONSE_BYTES = 32 * 1024 * 1024
_ALLOWED_RUN_EVENTS = frozenset({"push", "schedule", "workflow_dispatch"})
_DISALLOWED_HOST_SUFFIXES = (".localhost", ".local", ".internal")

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
        if _require_pos_int(job.get("run_id"), "job run_id") != run.run_id:
            raise ValueError(f"Job run_id {job.get('run_id')} != run {run.run_id}")
        job_attempt = job.get("run_attempt")
        if (
            job_attempt is not None
            and _require_pos_int(job_attempt, "job run_attempt") != run.run_attempt
        ):
            raise ValueError(f"Job run_attempt {job_attempt} != attempt {run.run_attempt}")
        os_key = _resolve_job_os(job)
        if os_key is None:
            continue
        if os_key in result:
            raise ValueError(f"Duplicate job entry for OS {os_key}")
        job_id = _require_pos_int(job.get("id"), f"job id for {os_key}")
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


def _validate_https_host(raw_host: str | None, url: str) -> str:
    """Validate HTTPS host is non-empty, non-local and not an IP literal."""
    norm_host = (raw_host or "").lower().rstrip(".")
    if (
        not norm_host
        or norm_host == "localhost"
        or norm_host.endswith(_DISALLOWED_HOST_SUFFIXES)
    ):
        raise RuntimeError(f"Refusing local host in URL: {url}")
    try:
        ipaddress.ip_address(norm_host)
    except ValueError:
        return norm_host
    raise RuntimeError(f"Refusing IP literal host in URL: {url}")


def _validate_https_url(url: str) -> tuple[str, str]:
    """Validate HTTPS URL, forbidding userinfo, non-443 ports and IP/local hosts."""
    parsed = urlparse(url)
    if parsed.scheme != "https" or not parsed.netloc:
        raise RuntimeError(f"Refusing non-HTTPS URL: {url}")
    if parsed.username is not None or parsed.password is not None:
        raise RuntimeError(f"Refusing URL with credentials: {url}")
    try:
        port = parsed.port
    except ValueError as exc:
        raise RuntimeError(f"Invalid port in URL: {url}") from exc
    if port not in (None, 443):
        raise RuntimeError(f"Refusing non-443 port in URL: {url}")
    norm_host = _validate_https_host(parsed.hostname, url)
    path = parsed.path or "/"
    return norm_host, f"{path}?{parsed.query}" if parsed.query else path


def _https_get(
    url: str, headers: dict[str, str], max_redirects: int = 3
) -> tuple[int, bytes, dict[str, str]]:
    """Perform bounded HTTPS GET with redirect validation and cross-host auth stripping."""
    current = url
    req_headers = dict(headers)
    for _ in range(max_redirects + 1):
        host, path = _validate_https_url(current)
        conn = http.client.HTTPSConnection(host, port=443, timeout=30)
        try:
            conn.request("GET", path, headers=req_headers)
            resp = conn.getresponse()
            body = resp.read(_MAX_RESPONSE_BYTES + 1)
            resp_headers = {key.lower(): val for key, val in resp.getheaders()}
        finally:
            conn.close()
        if len(body) > _MAX_RESPONSE_BYTES:
            raise RuntimeError(f"Response exceeded {_MAX_RESPONSE_BYTES} bytes for {current}")
        location = resp_headers.get("location")
        if resp.status in (301, 302, 303, 307, 308) and location:
            next_url = urljoin(current, location)
            next_host, _ = _validate_https_url(next_url)
            if next_host != host:
                req_headers.pop("Authorization", None)
            current = next_url
            continue
        return resp.status, body, resp_headers
    raise RuntimeError(f"Exceeded maximum redirects fetching {url}")


def _raise_http_error(action: str, status: int, headers: dict[str, str]) -> NoReturn:
    """Raise an explicit error distinguishing rate limits from auth or server errors."""
    if status == 429 or (status == 403 and headers.get("x-ratelimit-remaining") == "0"):
        raise RuntimeError(f"GitHub API rate limit exceeded (HTTP {status}) {action}")
    if status in (401, 403):
        raise RuntimeError(f"Authentication required (HTTP {status}) {action}")
    raise RuntimeError(f"GitHub API request failed (HTTP {status}) {action}")


def _fetch_json(url: str, token: str | None) -> dict[str, object]:
    """Fetch JSON object from GitHub REST API."""
    status, body, resp_headers = _https_get(url, _github_headers(token))
    if status != 200:
        _raise_http_error(f"for {url}", status, resp_headers)
    data = json.loads(body.decode("utf-8"))
    if not isinstance(data, dict):
        raise TypeError(f"Expected JSON object from {url}")
    return data


def _fetch_job_log(repo: str, job_id: int, token: str | None) -> str | None:
    """Fetch plain-text job log; return None only on expired/missing logs (404/410)."""
    url = f"https://{API_HOST}/repos/{repo}/actions/jobs/{job_id}/logs"
    status, body, resp_headers = _https_get(url, _github_headers(token))
    if status in (404, 410):
        return None
    if status != 200:
        _raise_http_error(f"downloading log for job {job_id}", status, resp_headers)
    return body.decode("utf-8", errors="replace")


def _validate_repo_and_branch(repo: str, branch: str) -> None:
    """Validate repository owner/name and branch reference without traversal."""
    if not _REPO_RE.fullmatch(repo) or ".." in repo or any(
        seg in (".", "..") for seg in repo.split("/")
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
    """Select latest completed same-repo push, schedule or dispatch workflow run."""
    if isinstance(candidates, list):
        for candidate in candidates:
            if not isinstance(candidate, dict):
                continue
            if candidate.get("event") not in _ALLOWED_RUN_EVENTS:
                continue
            head_repo = candidate.get("head_repository")
            if isinstance(head_repo, dict) and head_repo.get("full_name") not in (None, repo):
                continue
            return parse_run_info(candidate)
    raise RuntimeError(f"No completed {WORKFLOW_FILE} runs found on branch {branch}")


def fetch_live_run_bundle(
    repo: str, run_id: int | None, branch: str, token: str | None
) -> tuple[RunInfo, dict[str, JobRecord], dict[str, str | None]]:
    """Fetch run metadata, attempt-bound jobs and job logs from GitHub REST API."""
    _validate_repo_and_branch(repo, branch)
    if run_id is not None:
        _require_pos_int(run_id, "run_id")
        run_url = f"https://{API_HOST}/repos/{repo}/actions/runs/{run_id}"
        run = parse_run_info(_fetch_json(run_url, token))
    else:
        runs_url = (
            f"https://{API_HOST}/repos/{repo}/actions/workflows/{WORKFLOW_FILE}/runs"
            f"?branch={branch}&status=completed&per_page=10"
        )
        run = _select_repo_run(_fetch_json(runs_url, token).get("workflow_runs"), repo, branch)

    jobs_url = (
        f"https://{API_HOST}/repos/{repo}/actions/runs/{run.run_id}"
        f"/attempts/{run.run_attempt}/jobs?per_page=100"
    )
    jobs = parse_jobs(_fetch_json(jobs_url, token), run)
    logs = {os_key: _fetch_job_log(repo, job.job_id, token) for os_key, job in jobs.items()}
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
