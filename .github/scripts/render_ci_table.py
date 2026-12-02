"""Render and validate the README 'Tested in CI' table from Homebrew CI runs."""

from __future__ import annotations

import argparse
import difflib
import os
import pathlib
import re
import sys
import unicodedata
from collections.abc import Mapping
from dataclasses import dataclass

from ci_log_eval import (
    EXPECTED_OSES,
    OS_DISPLAY,
    FormulaOsResult,
    FormulaSpec,
    JobRecord,
    ParsedLog,
    evaluate_formula_os,
    is_split_job,
    load_formulas,
    parse_job_log,
    validate_formula_metadata,
)
from github_runs import (
    JobKey,
    RunInfo,
    fetch_live_run_bundle,
    load_offline_bundle,
    validate_run_provenance,
)

START_MARKER = "<!-- tested-in-ci:start -->"
END_MARKER = "<!-- tested-in-ci:end -->"
_FORBIDDEN_MD_CHARS = frozenset("[]<>*|")

_CITATION_RE = re.compile(
    r"^Last verified against \[`Test Homebrew formulae` run #(\d+) \(`(\d+)`\)\]"
    r"\(https://github\.com/([A-Za-z0-9._-]+/[A-Za-z0-9._-]+)/actions/runs/(\d+)\) "
    r"on `\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z` "
    r"\(`([A-Za-z0-9_./-]+)` at `[0-9a-f]{7,40}`, "
    r"event `(push|schedule|workflow_dispatch)`, result `[A-Za-z0-9_]+`\)\.$"
)
_TABLE_HEADER = "| Formula | Version | Audit | Test | Bottle |"
_TABLE_SEP = "| --- | --- | --- | --- | --- |"


@dataclass(frozen=True)
class FormulaRow:
    """Rendered row data for one formula across all expected OSes."""

    name: str
    version: str
    audit: str
    test: str
    bottle: str


def _summarize_status(ubuntu_status: str, macos_status: str) -> str:
    """Summarize Audit or Test status cleanly across Ubuntu and macOS."""
    u_lbl, m_lbl = OS_DISPLAY["ubuntu-latest"], OS_DISPLAY["macos-latest"]
    if ubuntu_status == macos_status:
        return f"{ubuntu_status} ({u_lbl}, {m_lbl})"
    return f"{ubuntu_status} ({u_lbl}), {macos_status} ({m_lbl})"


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
    if (
        ubuntu_res.bottle_mode == "unverified"
        and macos_res.bottle_mode == "unverified"
    ):
        return f"{tags} (unverified in legacy log)"
    return (
        f"{tags} ({OS_DISPLAY['ubuntu-latest']} {ubuntu_res.bottle_mode}, "
        f"{OS_DISPLAY['macos-latest']} {macos_res.bottle_mode})"
    )


def _lookup_os_inputs(
    formula_name: str,
    os_key: str,
    jobs: Mapping[JobKey | str, JobRecord],
    logs: Mapping[JobKey | str, str | None],
    run_conclusion: str | None,
) -> tuple[JobRecord | None, str | None, bool]:
    """Resolve job and log for (os_key, formula_name) or legacy combined/str key."""
    for key in ((os_key, formula_name), (os_key, None), os_key):
        if key in jobs:
            raw_log = logs.get(key)
            if raw_log is None and key != os_key:
                raw_log = logs.get(os_key)
            return jobs[key], raw_log, False
    has_split = any(
        isinstance(k, tuple) and k[0] == os_key and k[1] is not None for k in jobs
    )
    return None, None, has_split and run_conclusion == "success"


def build_rows(
    formulas: list[FormulaSpec],
    jobs: Mapping[JobKey | str, JobRecord],
    logs: Mapping[JobKey | str, str | None],
    run_conclusion: str | None = None,
) -> list[FormulaRow]:
    """Build deterministic table rows across all formulas and expected OSes."""
    parsed_cache: dict[JobKey | str, ParsedLog | None] = {}
    rows: list[FormulaRow] = []
    for formula in formulas:
        os_results: dict[str, FormulaOsResult] = {}
        for os_key in EXPECTED_OSES:
            job, raw_log, not_run = _lookup_os_inputs(
                formula.name, os_key, jobs, logs, run_conclusion
            )
            if not_run:
                os_results[os_key] = FormulaOsResult("Not run", "Not run", "not run")
                continue
            parsed_log: ParsedLog | None = None
            if job is not None and not is_split_job(job) and raw_log is not None:
                cache_key: JobKey | str = (os_key, job.formula_name)
                if cache_key not in parsed_cache:
                    parsed_cache[cache_key] = parse_job_log(raw_log)
                parsed_log = parsed_cache[cache_key]
            os_results[os_key] = evaluate_formula_os(
                formula, job, parsed_log, raw_log=raw_log
            )
        u_res, m_res = os_results["ubuntu-latest"], os_results["macos-latest"]
        rows.append(
            FormulaRow(
                name=formula.name,
                version=formula.version,
                audit=_summarize_status(u_res.audit, m_res.audit),
                test=_summarize_status(u_res.test, m_res.test),
                bottle=_format_bottle_cell(formula, u_res, m_res),
            )
        )
    return rows


def _require_safe_text(
    value: str, field: str, allow_parens: bool = False, allow_backticks: bool = False
) -> str:
    """Reject empty, Unicode Cc/LS/PS control or Markdown-breaking characters."""
    if not value:
        raise ValueError(f"{field} must not be empty")
    forbidden = set(_FORBIDDEN_MD_CHARS)
    if not allow_parens:
        forbidden.update("()")
    if not allow_backticks:
        forbidden.add("`")
    if any(
        unicodedata.category(ch) == "Cc" or ch in "\u2028\u2029" or ch in forbidden
        for ch in value
    ):
        raise ValueError(f"Unsafe characters in {field}")
    return value


def _require_safe_url(url: str) -> str:
    """Validate run html_url is an HTTPS URL without Markdown injection tokens."""
    _require_safe_text(url, "run.html_url")
    if not url.startswith("https://") or any(ch.isspace() for ch in url):
        raise ValueError(f"Unsafe run.html_url: {url!r}")
    return url


def render_ci_block(
    run: RunInfo,
    rows: list[FormulaRow],
    expected_repo: str | None = None,
    expected_branch: str | None = None,
) -> str:
    """Render deterministic Markdown section body placed between CI table markers."""
    run_name = _require_safe_text(run.name, "run.name")
    branch = _require_safe_text(run.head_branch, "run.head_branch")
    event = _require_safe_text(run.event, "run.event")
    outcome = _require_safe_text(run.conclusion or run.status, "run.conclusion")
    created_at = _require_safe_text(run.created_at, "run.created_at")
    html_url = _require_safe_url(run.html_url)
    if not re.fullmatch(r"[0-9a-f]{7,40}", run.head_sha):
        raise ValueError(f"Invalid run.head_sha: {run.head_sha!r}")
    short_sha = run.head_sha[:7]
    if expected_repo is not None and expected_branch is not None:
        validate_run_provenance(run, expected_repo, expected_branch)
    citation = (
        f"Last verified against [`{run_name}` run #{run.run_number} (`{run.run_id}`)]"
        f"({html_url}) on `{created_at}` "
        f"(`{branch}` at `{short_sha}`, event `{event}`, result `{outcome}`)."
    )
    lines = [citation, "", _TABLE_HEADER, _TABLE_SEP]
    for row in rows:
        validate_formula_metadata(row.name, row.version)
        audit = _require_safe_text(row.audit, "row.audit", allow_parens=True)
        test = _require_safe_text(row.test, "row.test", allow_parens=True)
        bottle = _require_safe_text(
            row.bottle, "row.bottle", allow_parens=True, allow_backticks=True
        )
        lines.append(f"| `{row.name}` | {row.version} | {audit} | {test} | {bottle} |")
    return "\n".join(lines)


def _extract_block_span(readme_text: str) -> tuple[int, int]:
    """Locate the content span strictly between start and end markers."""
    start_count, end_count = readme_text.count(START_MARKER), readme_text.count(END_MARKER)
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


def _parse_table_rows(
    row_lines: list[str], by_name: dict[str, FormulaSpec], errors: list[str]
) -> list[str]:
    """Parse Markdown table rows and check formatting, versions and safety."""
    seen: list[str] = []
    for row_line in row_lines:
        if not (row_line.startswith("|") and row_line.endswith("|")):
            errors.append(f"Malformed table row: {row_line}")
            continue
        parts = [
            cell.strip()
            for cell in row_line.removeprefix("|").removesuffix("|").split("|")
        ]
        if (
            len(parts) != 5
            or len(parts[0]) < 3
            or not (parts[0].startswith("`") and parts[0].endswith("`"))
            or not parts[0][1:-1].strip()
        ):
            errors.append(f"Malformed table row: {row_line}")
            continue
        if any(not cell for cell in parts):
            errors.append(f"Empty table cell in row: {row_line}")
        name = parts[0][1:-1]
        try:
            validate_formula_metadata(name, parts[1])
            _require_safe_text(parts[2], "audit", allow_parens=True)
            _require_safe_text(parts[3], "test", allow_parens=True)
            _require_safe_text(parts[4], "bottle", allow_parens=True, allow_backticks=True)
        except ValueError as exc:
            errors.append(f"{exc} in row: {row_line}")
        if name in by_name and parts[1] != by_name[name].version:
            errors.append(
                f"Version mismatch for {name}: table has {parts[1]!r}, "
                f"formula has {by_name[name].version!r}"
            )
        seen.append(name)
    return seen


def _validate_ci_header(
    lines: list[str], errors: list[str], expected_repo: str, expected_branch: str
) -> None:
    """Validate citation repo/workflow/branch/event/run-ID, blank line and headers."""
    match = _CITATION_RE.match(lines[0])
    if (
        not match
        or match.group(2) != match.group(4)
        or match.group(3) != expected_repo
        or match.group(5) != expected_branch
    ):
        errors.append("Missing or malformed run citation line")
    if lines[1] != "":
        errors.append("Missing blank line between citation and CI table header")
    if lines[2] != _TABLE_HEADER or lines[3] != _TABLE_SEP:
        errors.append("Missing or malformed Tested in CI Markdown table header")


def check_readme_structure(
    readme_text: str,
    formulas: list[FormulaSpec],
    strict_inventory: bool = False,
    expected_repo: str = "ryanduguid/homebrew-tap",
    expected_branch: str = "main",
) -> list[str]:
    """Validate README markers, bound run citation, columns, versions and rows."""
    errors: list[str] = []
    try:
        start_idx, end_idx = _extract_block_span(readme_text)
    except ValueError as exc:
        return [str(exc)]

    lines = [line.strip() for line in readme_text[start_idx:end_idx].strip().splitlines()]
    if len(lines) < 5:
        return ["CI table block is incomplete"]
    _validate_ci_header(lines, errors, expected_repo, expected_branch)

    by_name = {item.name: item for item in formulas}
    seen = _parse_table_rows(lines[4:], by_name, errors)
    if seen != sorted(set(seen)):
        errors.append("Table formulas must be unique and sorted by name")
    unknown = [name for name in seen if name not in by_name]
    if unknown:
        errors.append(f"Table references unknown formulas: {unknown}")
    if strict_inventory and seen != [item.name for item in formulas]:
        errors.append("Table formula list does not match Formula directory")
    return errors


def extract_cited_run_id(readme_text: str) -> int:
    """Return the workflow run ID cited at the top of the README CI block."""
    start_idx, end_idx = _extract_block_span(readme_text)
    lines = [line.strip() for line in readme_text[start_idx:end_idx].strip().splitlines()]
    if not lines:
        raise ValueError("Missing run citation line")
    match = _CITATION_RE.match(lines[0])
    if not match or match.group(2) != match.group(4):
        raise ValueError(f"Malformed run citation line: {lines[0]!r}")
    return int(match.group(2))


def _build_arg_parser() -> argparse.ArgumentParser:
    """Create CLI argument parser."""
    parser = argparse.ArgumentParser(
        description="Render or verify the README 'Tested in CI' table."
    )
    parser.add_argument("--formula-dir", type=pathlib.Path, default=pathlib.Path("Formula"))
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
    mode.add_argument("--check", action="store_true", help="Verify README matches rendered output.")
    mode.add_argument(
        "--check-readme", action="store_true", help="Validate README structure offline."
    )
    return parser


def _verify_readme_diff(readme_path: pathlib.Path, rendered_block: str) -> int:
    """Compare README against rendered block and print unified diff on mismatch."""
    current = readme_path.read_text(encoding="utf-8")
    expected = replace_ci_block(current, rendered_block)
    if current == expected:
        return 0
    diff = difflib.unified_diff(
        current.splitlines(), expected.splitlines(),
        fromfile=str(readme_path), tofile="rendered", lineterm="",
    )
    print("\n".join(diff), file=sys.stderr)
    return 1


def main(argv: list[str] | None = None) -> int:
    """CLI entry point returning POSIX exit status."""
    args = _build_arg_parser().parse_args(argv)
    if args.check_readme:
        formulas = load_formulas(args.formula_dir)
        errors = check_readme_structure(
            args.readme.read_text(encoding="utf-8"), formulas,
            strict_inventory=args.strict_inventory,
            expected_repo=args.repo, expected_branch=args.branch,
        )
        for err in errors:
            print(err, file=sys.stderr)
        return 1 if errors else 0
    if bool(args.run_json) != bool(args.jobs_json):
        print("--run-json and --jobs-json must be supplied together", file=sys.stderr)
        return 2
    if args.run_json:
        formulas = load_formulas(args.formula_dir)
        run, jobs, logs = load_offline_bundle(args.run_json, args.jobs_json, args.logs_dir)
    else:
        token = os.environ.get("GH_TOKEN") or os.environ.get("GITHUB_TOKEN")
        run, jobs, logs, formulas = fetch_live_run_bundle(
            args.repo, args.run_id, args.branch, token
        )
    rows = build_rows(formulas, jobs, logs, run_conclusion=run.conclusion)
    rendered_block = render_ci_block(
        run, rows, expected_repo=args.repo, expected_branch=args.branch
    )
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
