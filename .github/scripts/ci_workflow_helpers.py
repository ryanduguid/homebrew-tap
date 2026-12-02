"""Workflow helpers for Homebrew install-receipt verification and matrix selection."""

from __future__ import annotations

import argparse
import collections
import json
import pathlib
import re

from ci_log_eval import EXPECTED_OSES, parse_formula, validate_formula_metadata

_DEPENDS_ON_RE = re.compile(
    r'depends_on\s+["\'](?:[a-z0-9_-]+/[a-z0-9_-]+/)?([a-z0-9_-]+)["\']'
)


def _require_real_dir(path: pathlib.Path, label: str) -> pathlib.Path:
    """Ensure path exists as a real directory and is not a symlink."""
    if path.is_symlink() or not path.is_dir():
        raise ValueError(f"Expected non-symlink {label} directory: {path}")
    return path


def _validate_receipt_source(
    source: object, formula_name: str, expected_version: str, expected_tap: str
) -> None:
    """Validate receipt source.tap, source.path and source.versions.stable."""
    if not isinstance(source, dict) or source.get("tap") != expected_tap:
        raise ValueError(f"Receipt tap mismatch for {formula_name}")
    source_path = source.get("path")
    if (
        not isinstance(source_path, str)
        or pathlib.PurePosixPath(source_path.replace("\\", "/")).name
        != f"{formula_name}.rb"
    ):
        raise ValueError(
            f"Receipt source path mismatch for {formula_name}: {source_path!r}"
        )
    versions = source.get("versions")
    if not isinstance(versions, dict) or versions.get("stable") != expected_version:
        raise ValueError(f"Receipt version mismatch for {formula_name}")


def verify_install_receipt(
    cellar: pathlib.Path,
    formula_name: str,
    expected_version: str,
    expected_tap: str = "ryanduguid/tap",
) -> bool:
    """Verify real-path Cellar INSTALL_RECEIPT.json identity and return poured bool."""
    validate_formula_metadata(formula_name, expected_version)
    resolved_cellar = _require_real_dir(cellar, "cellar").resolve()
    formula_dir = _require_real_dir(resolved_cellar / formula_name, "formula")
    entries = sorted(formula_dir.iterdir())
    if len(entries) != 1:
        raise ValueError(
            f"Expected 1 version directory under {formula_dir}, found {len(entries)}"
        )
    ver_dir = _require_real_dir(entries[0], "version")
    if not re.fullmatch(rf"{re.escape(expected_version)}(?:_\d+)?", ver_dir.name):
        raise ValueError(
            f"Unexpected version directory {ver_dir.name!r} for {formula_name} {expected_version}"
        )
    receipt = ver_dir / "INSTALL_RECEIPT.json"
    if receipt.is_symlink() or not receipt.is_file():
        raise ValueError(f"Expected non-symlink receipt file: {receipt}")
    data = json.loads(receipt.read_text(encoding="utf-8"))
    if not isinstance(data, dict):
        raise TypeError(f"Expected JSON object in receipt: {receipt}")
    poured = data.get("poured_from_bottle")
    if not isinstance(poured, bool):
        raise TypeError(f"Invalid poured_from_bottle in {receipt}: {poured!r}")
    _validate_receipt_source(
        data.get("source"), formula_name, expected_version, expected_tap
    )
    return poured


def _reverse_dependencies(available: dict[str, str]) -> dict[str, list[str]]:
    """Build dependency -> sorted dependent formulae mapping from extant Ruby files."""
    dependents: dict[str, set[str]] = collections.defaultdict(set)
    for formula_name, text in available.items():
        for match in _DEPENDS_ON_RE.finditer(text):
            dependents[match.group(1)].add(formula_name)
    return {dep: sorted(names) for dep, names in dependents.items()}


def _seed_changed_stems(
    changed_paths: list[str],
) -> tuple[set[str], collections.deque[str]]:
    """Build initial visited set and BFS queue from changed file paths."""
    visited: set[str] = set()
    queue: collections.deque[str] = collections.deque()
    for raw_path in changed_paths:
        if cleaned := raw_path.strip():
            stem = pathlib.Path(cleaned).stem
            if stem not in visited:
                visited.add(stem)
                queue.append(stem)
    return visited, queue


def select_formulae_to_test(
    formula_dir: pathlib.Path, changed_paths: list[str], ci_changed: bool
) -> list[str]:
    """Select sorted extant formulae and transitive dependents affected by changes."""
    available = {
        path.stem: path.read_text(encoding="utf-8")
        for path in sorted(formula_dir.glob("*.rb"))
    }
    if ci_changed:
        return sorted(available)
    dependents = _reverse_dependencies(available)
    visited, queue = _seed_changed_stems(changed_paths)
    while queue:
        for dependent in dependents.get(queue.popleft(), ()):
            if dependent not in visited:
                visited.add(dependent)
                queue.append(dependent)
    return sorted(name for name in visited if name in available)


def _cmd_verify_receipt(args: argparse.Namespace) -> int:
    """Validate receipt against formula spec and write poured output."""
    spec = parse_formula(args.formula_file)
    if spec.name != args.formula:
        raise ValueError(f"Formula mismatch: {args.formula} != {spec.name}")
    poured = verify_install_receipt(args.cellar, spec.name, spec.version, args.tap)
    with args.github_output.open("a", encoding="utf-8") as fh:
        fh.write(f"poured={'true' if poured else 'false'}\n")
    return 0


def _cmd_select_matrix(args: argparse.Namespace) -> int:
    """Compute matrix JSON and has_work output from changed formula paths."""
    changed = (
        args.changed_paths_file.read_text(encoding="utf-8").splitlines()
        if args.changed_paths_file is not None
        else []
    )
    selected = select_formulae_to_test(
        args.formula_dir, changed, args.ci_changed == "true"
    )
    items = [
        {"os": os_name, "formula": name}
        for os_name in EXPECTED_OSES
        for name in selected
    ]
    with args.github_output.open("a", encoding="utf-8") as fh:
        fh.write("matrix=" + json.dumps({"include": items}) + "\n")
        fh.write(f"has_work={'true' if items else 'false'}\n")
    return 0


def _build_parser() -> argparse.ArgumentParser:
    """Build subcommand CLI parser."""
    parser = argparse.ArgumentParser(description="Homebrew workflow CI helpers.")
    sub = parser.add_subparsers(dest="command", required=True)
    receipt_p = sub.add_parser("verify-receipt")
    receipt_p.add_argument("--cellar", type=pathlib.Path, required=True)
    receipt_p.add_argument("--formula", required=True)
    receipt_p.add_argument("--formula-file", type=pathlib.Path, required=True)
    receipt_p.add_argument("--github-output", type=pathlib.Path, required=True)
    receipt_p.add_argument("--tap", default="ryanduguid/tap")
    receipt_p.set_defaults(handler=_cmd_verify_receipt)

    matrix_p = sub.add_parser("select-matrix")
    matrix_p.add_argument("--formula-dir", type=pathlib.Path, required=True)
    matrix_p.add_argument("--changed-paths-file", type=pathlib.Path, default=None)
    matrix_p.add_argument("--ci-changed", choices=("true", "false"), required=True)
    matrix_p.add_argument("--github-output", type=pathlib.Path, required=True)
    matrix_p.set_defaults(handler=_cmd_select_matrix)
    return parser


def main(argv: list[str] | None = None) -> int:
    """CLI entry point returning POSIX exit status."""
    args = _build_parser().parse_args(argv)
    return int(args.handler(args))


if __name__ == "__main__":
    raise SystemExit(main())
