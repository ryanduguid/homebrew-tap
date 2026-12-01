"""Render and validate the README 'Tested in CI' table from Homebrew CI runs."""

from __future__ import annotations

import argparse
import difflib
import os
import pathlib
import re
import sys
from dataclasses import dataclass

from ci_log_eval import (
    EXPECTED_OSES,
    OS_DISPLAY,
    FormulaOsResult,
    FormulaSpec,
    JobRecord,
    ParsedLog,
    evaluate_formula_os,
    load_formulas,
    parse_job_log,
)
from github_runs import RunInfo, fetch_live_run_bundle, load_offline_bundle

START_MARKER = "<!-- tested-in-ci:start -->"
END_MARKER = "<!-- tested-in-ci:end -->"

_CITATION_RE = re.compile(
    r"^Last verified against \[`Test Homebrew formulae` run #(\d+) \(`(\d+)`\)\]"
    r"\(https://github\.com/[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+/actions/runs/(\d+)\) "
    r"on `\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z` "
    r"\(`[A-Za-z0-9_./-]+` at `(?:[0-9a-fA-F]{7,40}|unknown)`, "
    r"event `[A-Za-z0-9_]+`, result `[A-Za-z0-9_]+`\)\.$"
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


def _require_safe_text(value: str, field: str, forbid_backtick: bool = True) -> str:
    """Reject empty, control or Markdown-breaking values before rendering."""
    if not value:
        raise ValueError(f"{field} must not be empty")
    bad_tokens = ["|", START_MARKER, END_MARKER]
    if forbid_backtick:
        bad_tokens.append("`")
    if any(ord(ch) < 32 or ch in "\x7f\x85\u2028\u2029" for ch in value) or any(
        token in value for token in bad_tokens
    ):
        raise ValueError(f"Unsafe characters in {field}")
    return value


def _require_safe_url(url: str) -> str:
    """Validate run html_url is an HTTPS URL without Markdown injection tokens."""
    _require_safe_text(url, "run.html_url")
    if not url.startswith("https://") or any(
        ch.isspace() or ch in "[]()" for ch in url
    ):
        raise ValueError(f"Unsafe run.html_url: {url!r}")
    return url


def render_ci_block(run: RunInfo, rows: list[FormulaRow]) -> str:
    """Render deterministic Markdown section body placed between CI table markers."""
    run_name = _require_safe_text(run.name, "run.name")
    branch = _require_safe_text(run.head_branch, "run.head_branch")
    event = _require_safe_text(run.event, "run.event")
    outcome = _require_safe_text(run.conclusion or run.status, "run.conclusion")
    created_at = _require_safe_text(run.created_at, "run.created_at")
    html_url = _require_safe_url(run.html_url)
    short_sha = _require_safe_text(
        run.head_sha[:7] if run.head_sha else "unknown", "run.head_sha"
    )
    citation = (
        f"Last verified against [`{run_name}` run #{run.run_number} (`{run.run_id}`)]"
        f"({html_url}) on `{created_at}` "
        f"(`{branch}` at `{short_sha}`, event `{event}`, result `{outcome}`)."
    )
    lines = [citation, "", _TABLE_HEADER, _TABLE_SEP]
    for row in rows:
        name = _require_safe_text(row.name, "row.name")
        version = _require_safe_text(row.version, "row.version")
        audit = _require_safe_text(row.audit, "row.audit")
        test = _require_safe_text(row.test, "row.test")
        bottle = _require_safe_text(row.bottle, "row.bottle", forbid_backtick=False)
        lines.append(f"| `{name}` | {version} | {audit} | {test} | {bottle} |")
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


def _parse_table_rows(
    row_lines: list[str], errors: list[str]
) -> list[str]:
    """Parse Markdown table rows and collect malformed or empty-cell errors."""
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
        seen.append(parts[0][1:-1])
    return seen


def _validate_ci_header(lines: list[str], errors: list[str]) -> None:
    """Validate citation line, blank separator and CI table column headers."""
    match = _CITATION_RE.match(lines[0])
    if not match or match.group(2) != match.group(3):
        errors.append("Missing or malformed run citation line")
    if lines[1] != "":
        errors.append("Missing blank line between citation and CI table header")
    if lines[2] != _TABLE_HEADER or lines[3] != _TABLE_SEP:
        errors.append("Missing or malformed Tested in CI Markdown table header")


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
    _validate_ci_header(lines, errors)

    seen = _parse_table_rows(lines[4:], errors)
    known = {item.name for item in formulas}
    if seen != sorted(set(seen)):
        errors.append("Table formulas must be unique and sorted by name")
    unknown = [name for name in seen if name not in known]
    if unknown:
        errors.append(f"Table references unknown formulas: {unknown}")
    if strict_inventory and seen != [item.name for item in formulas]:
        errors.append("Table formula list does not match Formula directory")
    return errors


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
    if args.run_json:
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
