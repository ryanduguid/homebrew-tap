"""Parse Homebrew formula metadata and evaluate CI step/log outcomes per formula and OS."""

from __future__ import annotations

import pathlib
import re
import unicodedata
from dataclasses import dataclass, field
from datetime import UTC, datetime
from urllib.parse import urlparse

EXPECTED_OSES = ("ubuntu-latest", "macos-latest")
OS_DISPLAY = {"ubuntu-latest": "Ubuntu", "macos-latest": "macOS"}

STYLE_STEP_NAME = "Check formula style"
AUDIT_STEP_NAME = "Audit formula"
INSTALL_STEP_NAME = "Install formula"
TEST_STEP_NAME = "Test formula"
COMBINED_STEP_NAME = "Audit, install and test changed or all formulae"
AGGREGATOR_STEP_NAME = "Verify OS formula matrix"

_SAFE_FORMULA_NAME_RE = re.compile(r"^[a-z0-9][a-z0-9_-]{0,63}$")
_SAFE_VERSION_RE = re.compile(r"^[A-Za-z0-9][A-Za-z0-9._+-]{0,63}$")
_VERSION_RE = re.compile(r'^ {1,2}version\s+"([^"]+)"', re.MULTILINE)
_URL_RE = re.compile(r'^\s*url\s+"([^"]+)"', re.MULTILINE)
_BOTTLE_SHA_RE = re.compile(
    r'^\s*sha256\s+(?:cellar:\s+:\w+,\s+)?([a-z0-9_]+):\s+"[0-9a-f]{64}"'
)
_ANSI_RE = re.compile(r"\x1b\[[0-9;?]*[ -/]*[@-~]")
_TS_RE = re.compile(r"^(\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2})(?:\.\d+)?Z ")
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
class StepOutcome:
    """Conclusion and UTC window recorded by GitHub Actions for one step."""

    conclusion: str | None
    started_at: str | None = None
    completed_at: str | None = None


@dataclass(frozen=True)
class JobRecord:
    """GitHub Actions job metadata for one OS runner (legacy or per-formula)."""

    job_id: int
    os_key: str
    status: str
    conclusion: str | None
    style_conclusion: str | None
    formula_name: str | None = None
    steps: dict[str, StepOutcome] = field(default_factory=dict)


@dataclass
class FormulaEvents:
    """Markers observed for one formula inside a legacy combined CI job log."""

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


def validate_formula_metadata(name: str, version: str) -> None:
    """Validate formula name and version against strict safe-character grammars."""
    if not _SAFE_FORMULA_NAME_RE.fullmatch(name):
        raise ValueError(f"Unsafe formula name: {name!r}")
    if (
        not _SAFE_VERSION_RE.fullmatch(version)
        or any(unicodedata.category(ch) == "Cc" for ch in version)
    ):
        raise ValueError(f"Unsafe formula version for {name}: {version!r}")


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
    validate_formula_metadata(path.stem, version)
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


def _split_ts_and_line(raw_line: str) -> tuple[datetime | None, str]:
    """Extract optional UTC second timestamp and ANSI-stripped log line."""
    cleaned = _ANSI_RE.sub("", raw_line.rstrip("\r"))
    match = _TS_RE.match(cleaned)
    if not match:
        return None, cleaned
    ts_dt = datetime.fromisoformat(f"{match.group(1)}+00:00")
    return ts_dt, cleaned[match.end() :]


def _parse_step_ts(raw_ts: str | None) -> datetime | None:
    """Parse an optional RFC3339 timestamp to UTC second resolution."""
    if not raw_ts:
        return None
    normalized = f"{raw_ts[:-1]}+00:00" if raw_ts.endswith("Z") else raw_ts
    return datetime.fromisoformat(normalized).astimezone(UTC).replace(microsecond=0)


def parse_job_log(log_text: str) -> ParsedLog:
    """Parse exact runtime phase markers from a legacy combined CI job log."""
    saw_no_change = False
    order: list[str] = []
    events: dict[str, FormulaEvents] = {}
    current_install: str | None = None
    for raw_line in log_text.splitlines():
        line = strip_log_line(raw_line)
        if line == NO_CHANGE_LINE:
            saw_no_change, current_install = True, None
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
            ev.install_started, ev.install_flags = True, tuple(match.group(2).split())
            current_install = name
        elif match := _POURING_RE.match(line):
            filename, poured_name = match.group(1), match.group(2)
            if current_install is not None and poured_name == current_install:
                events[current_install].poured_bottle = filename
        elif match := _TEST_RE.match(line):
            current_install = None
            events.setdefault(match.group(1), FormulaEvents()).test_started = True
    return ParsedLog(saw_no_change=saw_no_change, order=order, events=events)


def _extract_install_poured_bottle(
    formula_name: str, raw_log: str, install_step: StepOutcome
) -> str | None:
    """Read only the Install formula step window to detect bottle pours safely."""
    start_dt = _parse_step_ts(install_step.started_at)
    end_dt = _parse_step_ts(install_step.completed_at)
    state = "pending"
    for raw_line in raw_log.splitlines():
        ts_dt, line = _split_ts_and_line(raw_line)
        if line.startswith("##[group]Run "):
            if state == "in_install":
                break
            if "# Install formula" in line:
                state = "in_install"
            continue
        if state != "in_install":
            continue
        if ts_dt is not None and (
            (start_dt is not None and ts_dt < start_dt)
            or (end_dt is not None and ts_dt > end_dt)
        ):
            continue
        if match := _POURING_RE.match(line):
            if match.group(2) == formula_name:
                return match.group(1)
    return None


def _terminal_outcome(conclusion: str | None) -> str:
    """Map job or step terminal state without guessing a pass."""
    return {
        "failure": "Fail",
        "cancelled": "Cancelled",
        "timed_out": "Timed out",
        "skipped": "Skipped",
    }.get(conclusion or "", "Unknown")


def _step_label(step: StepOutcome | None, job_conclusion: str | None) -> str:
    """Map an individual GitHub Actions step conclusion to its status label."""
    if step is None or step.conclusion is None:
        if job_conclusion in ("cancelled", "timed_out", "skipped"):
            return _terminal_outcome(job_conclusion)
        return "Unknown"
    if step.conclusion == "success":
        return "Pass"
    return _terminal_outcome(step.conclusion)


def is_split_job(job: JobRecord) -> bool:
    """Return True when job represents a per-formula split matrix job."""
    return job.formula_name is not None or any(
        name in job.steps for name in (AUDIT_STEP_NAME, INSTALL_STEP_NAME, TEST_STEP_NAME)
    )


def _evaluate_split_job(
    formula: FormulaSpec, job: JobRecord, raw_log: str | None
) -> FormulaOsResult:
    """Evaluate Audit, Test and Bottle strictly from isolated step conclusions."""
    if job.style_conclusion == "failure":
        return FormulaOsResult("Not run (style failed)", "Not run (style failed)", "not run")
    if job.style_conclusion in ("cancelled", "timed_out"):
        msg = f"Not run ({_terminal_outcome(job.style_conclusion).lower()})"
        return FormulaOsResult(msg, msg, "not run")
    audit = _step_label(job.steps.get(AUDIT_STEP_NAME), job.conclusion)
    if audit != "Pass":
        blocked = {
            "Fail": "Not run",
            "Cancelled": "Not run (cancelled)",
            "Timed out": "Not run (timed out)",
            "Skipped": "Skipped",
        }.get(audit, "Unknown")
        return FormulaOsResult(audit, blocked, "not run")
    install_step = job.steps.get(INSTALL_STEP_NAME)
    if install_step is None or install_step.conclusion != "success":
        inst = _step_label(install_step, job.conclusion)
        blocked = {
            "Fail": "Not run (install failed)",
            "Skipped": "Skipped",
        }.get(inst, f"Not run ({inst.lower()})")
        return FormulaOsResult("Pass", blocked, "not run")
    test = _step_label(job.steps.get(TEST_STEP_NAME), job.conclusion)
    if not formula.bottles:
        bottle_mode = "source"
    elif raw_log is None:
        bottle_mode = "unknown"
    elif _extract_install_poured_bottle(formula.name, raw_log, install_step):
        bottle_mode = "poured"
    else:
        bottle_mode = "source fallback"
    return FormulaOsResult("Pass", test, bottle_mode)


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
    parsed_log: ParsedLog, eff_conc: str | None
) -> FormulaOsResult:
    """Evaluate a formula never audited inside a legacy combined job log."""
    if eff_conc == "success" and (parsed_log.saw_no_change or parsed_log.order):
        return FormulaOsResult("Not run", "Not run", "not run")
    reason_map = {
        "cancelled": "Not run (cancelled)",
        "timed_out": "Not run (timed out)",
        "skipped": "Skipped",
    }
    if eff_conc in reason_map:
        msg = reason_map[eff_conc]
        return FormulaOsResult(msg, msg, "not run")
    if eff_conc == "failure" and parsed_log.order:
        return FormulaOsResult("Not run (prior failure)", "Not run (prior failure)", "not run")
    return FormulaOsResult("Unknown (no markers)", "Unknown (no markers)", "unknown")


def _bottle_mode_for_event(formula: FormulaSpec, ev: FormulaEvents) -> str:
    """Determine how a formula was installed in CI from its legacy log events."""
    if not ev.install_started:
        return "not run"
    if ev.poured_bottle:
        return "poured"
    if "--build-from-source" in ev.install_flags:
        return "source fallback" if formula.bottles else "source"
    return "bottle"


def _combined_step_state(job: JobRecord) -> tuple[bool, str | None]:
    """Return (combined_succeeded, effective_conclusion) for a legacy combined job."""
    if COMBINED_STEP_NAME in job.steps:
        conc = job.steps[COMBINED_STEP_NAME].conclusion
        return conc == "success" and job.conclusion == "success", conc
    if job.steps:
        return False, job.conclusion
    return job.conclusion == "success", job.conclusion


def _evaluate_combined_job(
    formula: FormulaSpec, job: JobRecord, parsed_log: ParsedLog | None
) -> FormulaOsResult:
    """Evaluate legacy combined job; strictly refuse Pass when combined step failed."""
    combined_ok, eff_conc = _combined_step_state(job)
    if job.style_conclusion == "failure":
        return FormulaOsResult("Not run (style failed)", "Not run (style failed)", "not run")
    if parsed_log is None:
        return _evaluate_missing_log(eff_conc)
    ev = parsed_log.events.get(formula.name)
    if ev is None:
        return _evaluate_absent_formula(parsed_log, eff_conc)
    if not combined_ok:
        outcome = _terminal_outcome(eff_conc)
        if not ev.install_started:
            test = "Not run" if outcome == "Fail" else f"Not run ({outcome.lower()})"
        elif not ev.test_started:
            test = (
                "Not run (install failed)"
                if outcome == "Fail"
                else f"Not run ({outcome.lower()})"
            )
        else:
            test = outcome
        return FormulaOsResult(outcome, test, "not run")

    audit = "Pass" if ev.install_started else "Unknown"
    if not ev.install_started:
        test = "Not run"
    elif not ev.test_started:
        test = "Not run (unknown)"
    else:
        test = "Pass"
    return FormulaOsResult(audit=audit, test=test, bottle_mode=_bottle_mode_for_event(formula, ev))


def evaluate_formula_os(
    formula: FormulaSpec,
    job: JobRecord | None,
    parsed_log: ParsedLog | None,
    raw_log: str | None = None,
) -> FormulaOsResult:
    """Evaluate exact Audit, Test and Bottle outcome for one formula on one OS."""
    if job is None:
        return FormulaOsResult("Missing", "Missing", "not run")
    if job.status != "completed":
        return FormulaOsResult("Pending", "Pending", "pending")
    if is_split_job(job):
        return _evaluate_split_job(formula, job, raw_log)
    return _evaluate_combined_job(formula, job, parsed_log)
