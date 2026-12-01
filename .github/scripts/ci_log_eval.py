"""Parse Homebrew formula metadata and evaluate CI job logs per formula and OS."""

from __future__ import annotations

import pathlib
import re
from dataclasses import dataclass
from urllib.parse import urlparse

EXPECTED_OSES = ("ubuntu-latest", "macos-latest")
OS_DISPLAY = {"ubuntu-latest": "Ubuntu", "macos-latest": "macOS"}

_VERSION_RE = re.compile(r'^ {1,2}version\s+"([^"]+)"', re.MULTILINE)
_URL_RE = re.compile(r'^\s*url\s+"([^"]+)"', re.MULTILINE)
_BOTTLE_SHA_RE = re.compile(
    r'^\s*sha256\s+(?:cellar:\s+:\w+,\s+)?([a-z0-9_]+):\s+"[0-9a-f]{64}"'
)
_ANSI_RE = re.compile(r"\x1b\[[0-9;?]*[ -/]*[@-~]")
_TS_RE = re.compile(r"^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d+)?Z ")
_AUDIT_RE = re.compile(r"^=== Auditing ([a-z0-9-]+) ===$")
_INSTALL_RE = re.compile(r"^=== Installing ([a-z0-9-]+) \(([^)]+)\) ===$")
_TEST_RE = re.compile(r"^=== Testing ([a-z0-9-]+) ===$")
_POURING_RE = re.compile(
    r"^==> Pouring (([a-z0-9-]+)-(\d\S*\.bottle(?:\.\d+)?\.tar\.gz))$"
)
NO_CHANGE_LINE = "No formula changed: nothing to audit, install or test."
_ARCHIVE_SUFFIXES = (".tar.gz", ".tar.xz", ".tar.bz2", ".tgz", ".zip")


@dataclass(frozen=True)
class FormulaSpec:
    """Metadata parsed from a Homebrew formula Ruby file."""

    name: str
    version: str
    bottles: tuple[str, ...]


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


def _is_dotted_version(token: str) -> bool:
    """Return True when token is dot-separated numeric parts like 1.4.0."""
    parts = token.split(".")
    return len(parts) >= 2 and all(part.isdigit() for part in parts)


def _is_prerelease_tag(token: str) -> bool:
    """Return True for alphanumeric pre-release tags such as rc1 or rc.1."""
    return all(part.isalnum() for part in token.split("."))


def _extract_version_from_url(url: str) -> str:
    """Extract formula version from an upstream archive URL."""
    filename = urlparse(url).path.rsplit("/", 1)[-1]
    for suffix in _ARCHIVE_SUFFIXES:
        if filename.endswith(suffix):
            filename = filename[: -len(suffix)]
            break
    tokens = filename.replace("_", "-").split("-")
    for idx in range(len(tokens) - 1, -1, -1):
        candidate = tokens[idx].removeprefix("v")
        if not _is_dotted_version(candidate):
            continue
        if idx == len(tokens) - 1:
            return candidate
        if idx == len(tokens) - 2 and _is_prerelease_tag(tokens[-1]):
            return f"{candidate}-{tokens[-1]}"
        break
    raise ValueError(f"Could not extract version from formula URL: {url}")


def _extract_bottle_tags(text: str) -> tuple[str, ...]:
    """Scan a Ruby formula linearly for bottle do ... end sha256 tags."""
    in_bottle = False
    tags: list[str] = []
    for raw_line in text.splitlines():
        stripped = raw_line.strip()
        if not in_bottle:
            if stripped == "bottle do":
                in_bottle = True
            continue
        if stripped == "end":
            break
        if match := _BOTTLE_SHA_RE.match(raw_line):
            tags.append(match.group(1))
    return tuple(dict.fromkeys(tags))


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
    return FormulaSpec(
        name=path.stem, version=version, bottles=_extract_bottle_tags(text)
    )


def load_formulas(formula_dir: pathlib.Path) -> list[FormulaSpec]:
    """Load all formulas sorted deterministically by formula name."""
    paths = sorted(formula_dir.glob("*.rb"), key=lambda item: item.stem)
    if not paths:
        raise ValueError(f"No formula files found in {formula_dir}")
    return [parse_formula(path) for path in paths]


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
        if line == NO_CHANGE_LINE:
            saw_no_change = True
            current_install = None
            continue
        if match := _AUDIT_RE.match(line):
            name = match.group(1)
            current_install = None
            events.setdefault(name, FormulaEvents()).audit_started = True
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
            if current_install is not None and poured_name == current_install:
                events[current_install].poured_bottle = filename
        elif match := _TEST_RE.match(line):
            current_install = None
            events.setdefault(match.group(1), FormulaEvents()).test_started = True

    return ParsedLog(saw_no_change=saw_no_change, order=order, events=events)


def _evaluate_missing_log(conclusion: str | None) -> FormulaOsResult:
    """Map missing job log with completed conclusion without guessing passes."""
    mapping = {
        "cancelled": "Cancelled (no log)",
        "timed_out": "Timed out (no log)",
        "skipped": "Skipped (no log)",
    }
    label = mapping.get(conclusion or "", "Unknown (log missing)")
    mode = "not run" if conclusion in mapping else "unknown"
    return FormulaOsResult(label, label, mode)


def _evaluate_absent_formula(
    job: JobRecord, parsed_log: ParsedLog
) -> FormulaOsResult:
    """Evaluate a formula that never reached Auditing inside a completed log."""
    if parsed_log.saw_no_change or (parsed_log.order and job.conclusion == "success"):
        return FormulaOsResult("Not run", "Not run", "not run")
    if job.style_conclusion == "failure":
        msg = "Not run (style failed)"
        return FormulaOsResult(msg, msg, "not run")
    reason_map = {
        "cancelled": "Not run (cancelled)",
        "timed_out": "Not run (timed out)",
        "skipped": "Skipped",
    }
    if job.conclusion in reason_map:
        msg = reason_map[job.conclusion]
        return FormulaOsResult(msg, msg, "not run")
    if job.conclusion == "failure" and parsed_log.order:
        msg = "Not run (prior failure)"
        return FormulaOsResult(msg, msg, "not run")
    return FormulaOsResult("Unknown (no markers)", "Unknown (no markers)", "unknown")


def _terminal_outcome(conclusion: str | None) -> str:
    """Map job terminal failure/cancellation state for an incomplete step."""
    return {
        "failure": "Fail",
        "cancelled": "Cancelled",
        "timed_out": "Timed out",
    }.get(conclusion or "", "Unknown")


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

    is_last = not parsed_log.order or parsed_log.order[-1] == formula.name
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
        audit=audit, test=test, bottle_mode=_bottle_mode_for_event(formula, ev)
    )
