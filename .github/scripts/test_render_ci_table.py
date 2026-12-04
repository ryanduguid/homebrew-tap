"""Unit tests for .github/scripts/render_ci_table.py."""

from __future__ import annotations

import contextlib
import io
import json
import os
import pathlib
import runpy
import sys
import tempfile
import unittest
from dataclasses import replace
from unittest import mock

import ci_log_eval as cle
import github_runs as gr
import render_ci_table as rct
from test_github_runs import (
    FakeHttpsConnectionFactory,
    FakeHttpsResponse,
    make_job,
    make_run_payload,
)

SCRIPT_DIR = pathlib.Path(__file__).resolve().parent
REPO_ROOT = SCRIPT_DIR.parent.parent


def _write_offline_fixture(root: pathlib.Path) -> tuple[pathlib.Path, ...]:
    """Create a complete temporary tap + run/jobs/logs fixture on disk."""
    fdir = root / "Formula"
    fdir.mkdir()
    (fdir / "alpha-cli.rb").write_text(
        'class AlphaCli < Formula\n  url "https://example.com/alpha-cli-1.0.0.tar.gz"\nend\n',
        encoding="utf-8",
    )
    (fdir / "ozzit.rb").write_text(
        f'class Ozzit < Formula\n  url "https://example.com/v3.8.0.tar.gz"\n  bottle do\n'
        f'    sha256 arm64_tahoe: "{"a" * 64}"\n'
        f'    sha256 x86_64_linux: "{"b" * 64}"\n  end\nend\n',
        encoding="utf-8",
    )
    readme = root / "README.md"
    readme.write_text(f"# Tap\n{rct.START_MARKER}\nstale\n{rct.END_MARKER}\n", encoding="utf-8")
    run_json, jobs_json, logs_dir = root / "run.json", root / "jobs.json", root / "logs"
    logs_dir.mkdir()
    run_json.write_text(
        json.dumps(make_run_payload(conclusion=None, status="completed")),
        encoding="utf-8",
    )
    jobs_json.write_text(
        json.dumps({"jobs": [make_job(10, "ubuntu-latest"), make_job(11, "macos-latest")]}),
        encoding="utf-8",
    )
    sample_log = (
        "=== Auditing alpha-cli ===\n"
        "=== Installing alpha-cli (--verbose --build-from-source) ===\n"
        "=== Testing alpha-cli ===\n=== Auditing ozzit ===\n"
        "=== Installing ozzit (--verbose) ===\n"
        "==> Pouring ozzit-3.8.0.x86_64_linux.bottle.tar.gz\n=== Testing ozzit ===\n"
    )
    (logs_dir / "10.log").write_text(sample_log, encoding="utf-8")
    (logs_dir / "11.log").write_text(sample_log, encoding="utf-8")
    return fdir, readme, run_json, jobs_json, logs_dir


class ReadmeAndCliTests(unittest.TestCase):
    """Tests for table rendering, README structure checks and CLI entry points."""

    def test_all_pass_and_bottle_fallback_rendering(self) -> None:
        """Pass across both OSes renders cleanly; fallback and mixed status format."""
        formulas = [
            cle.FormulaSpec(name="alpha-cli", version="1.0.0", bottles=()),
            cle.FormulaSpec(
                name="ozzit", version="3.8.0", bottles=("arm64_tahoe", "x86_64_linux")
            ),
        ]
        run = gr.parse_run_info(make_run_payload())
        jobs = gr.parse_jobs(
            {"jobs": [make_job(10, "ubuntu-latest"), make_job(11, "macos-latest")]}, run
        )
        ubuntu_log = (
            "=== Auditing alpha-cli ===\n"
            "=== Installing alpha-cli (--verbose --build-from-source) ===\n"
            "=== Testing alpha-cli ===\n=== Auditing ozzit ===\n"
            "=== Installing ozzit (--verbose --build-from-source) ===\n=== Testing ozzit ==="
        )
        macos_log = (
            "=== Auditing alpha-cli ===\n"
            "=== Installing alpha-cli (--verbose --build-from-source) ===\n"
            "=== Testing alpha-cli ===\n=== Auditing ozzit ===\n"
            "=== Installing ozzit (--verbose) ===\n"
            "==> Pouring ozzit-3.8.0.arm64_tahoe.bottle.tar.gz\n=== Testing ozzit ==="
        )
        rows = rct.build_rows(
            formulas, jobs, {"ubuntu-latest": ubuntu_log, "macos-latest": macos_log}
        )
        self.assertEqual(rows[0].audit, "Pass (Ubuntu, macOS)")
        self.assertEqual(rows[0].bottle, "Source only")
        self.assertEqual(
            rows[1].bottle,
            "`arm64_tahoe`, `x86_64_linux` (unverified in legacy log)",
        )
        u_job = cle.JobRecord(7, "ubuntu-latest", "completed", "success", "success")
        m_job = cle.JobRecord(9, "macos-latest", "completed", "cancelled", "success")
        mixed_rows = rct.build_rows(
            formulas,
            {"ubuntu-latest": u_job, "macos-latest": m_job},
            {"ubuntu-latest": ubuntu_log, "macos-latest": None},
        )
        self.assertEqual(mixed_rows[0].audit, "Pass (Ubuntu), Cancelled (no log) (macOS)")
        self.assertEqual(mixed_rows[0].bottle, "None")
        self.assertEqual(
            mixed_rows[1].bottle,
            "`arm64_tahoe`, `x86_64_linux` (Ubuntu unverified, macOS not run)",
        )

    def test_live_readme_structure_matches_repository(self) -> None:
        """Current repository README passes structural check.

        Table versions and rows follow the cited main run, so a formula bump or
        a newly added formula lags until the README is re-rendered. CI checks
        the full inventory and versions against that run's tree, not this one.
        """
        errors = rct.check_readme_structure(
            (REPO_ROOT / "README.md").read_text(encoding="utf-8"),
            cle.load_formulas(REPO_ROOT / "Formula"),
        )
        self.assertEqual([e for e in errors if not e.startswith("Version mismatch")], [])

    def test_new_formula_lags_the_table_but_bad_rows_still_fail(self) -> None:
        """A formula the table has not reached passes only the non-strict check."""
        formulas = [
            cle.FormulaSpec(name="alpha-cli", version="1.0.0", bottles=()),
            cle.FormulaSpec(name="beta-cli", version="2.0.0", bottles=()),
        ]
        head = (
            "Last verified against [`Test Homebrew formulae` run #37 (`46616423566`)]"
            "(https://github.com/ryanduguid/homebrew-tap/actions/runs/46616423566) "
            "on `2026-12-01T09:26:14Z` "
            "(`main` at `da2d4a6`, event `schedule`, result `success`)."
        )

        def readme(*rows: str) -> str:
            header = "| Formula | Version | Audit | Test | Bottle |"
            table = [header, "| --- | --- | --- | --- | --- |", *rows]
            return "\n".join([rct.START_MARKER, head, "", *table, rct.END_MARKER])

        alpha = "| `alpha-cli` | 1.0.0 | Pass (Ubuntu, macOS) | Pass (Ubuntu, macOS) | Source only |"
        text = readme(alpha)
        self.assertEqual(rct.check_readme_structure(text, formulas), [])
        self.assertEqual(
            rct.check_readme_structure(text, formulas, strict_inventory=True),
            ["Table formula list does not match Formula directory"],
        )
        ghost = "| `ghost-cli` | 1.0.0 | Pass | Pass | Source only |"
        self.assertEqual(
            rct.check_readme_structure(readme(alpha, ghost), formulas),
            ["Table references unknown formulas: ['ghost-cli']"],
        )
        self.assertEqual(
            rct.check_readme_structure(readme(alpha.replace("1.0.0", "9.9.9")), formulas),
            ["Version mismatch for alpha-cli: table has '9.9.9', formula has '1.0.0'"],
        )
        empty = alpha.replace("Pass (Ubuntu, macOS) |", " |", 1)
        self.assertIn(
            f"Empty table cell in row: {empty}", rct.check_readme_structure(readme(empty), formulas)
        )

    def test_replace_and_check_readme_errors(self) -> None:
        """Marker errors, incomplete blocks, bad headers and inventory drift fail."""
        formulas = [
            cle.FormulaSpec(name="alpha-cli", version="1.0.0", bottles=()),
            cle.FormulaSpec(name="ozzit", version="3.8.0", bottles=()),
        ]
        with self.assertRaises(ValueError):
            rct.replace_ci_block("no markers", "x")
        with self.assertRaises(ValueError):
            rct.replace_ci_block(f"{rct.END_MARKER}\n{rct.START_MARKER}", "x")
        self.assertEqual(len(rct.check_readme_structure("missing", formulas)), 1)
        self.assertEqual(
            rct.check_readme_structure(f"{rct.START_MARKER}\nshort\n{rct.END_MARKER}", formulas),
            ["CI table block is incomplete"],
        )
        bad_block = (
            f"{rct.START_MARKER}\nbad citation\n\n| Wrong | Header |\n| --- | --- |\n"
            "malformed\n| `ozzit` | 3.8.0 | | Pass | Source |\n"
            "| `alpha-cli` | 1.0.0 | Pass | Pass | Source |\n"
            "| `unknown` | 1.0.0 | Pass | Pass | Source |\n"
            "| `alpha-cli` | 1.0.0 | Pass | Pass | Source\n"
            "`alpha-cli` | 1.0.0 | Pass | Pass | Source |\n"
            "| ` | 1.0.0 | Pass | Pass | Source |\n"
            "| `` | 1.0.0 | Pass | Pass | Source |\n"
            "| ` ` | 1.0.0 | Pass | Pass | Source |\n"
            f"|| `alpha-cli` | 1.0.0 | Pass | Pass | Source ||\n{rct.END_MARKER}"
        )
        errs = rct.check_readme_structure(bad_block, formulas, strict_inventory=True)
        self.assertGreaterEqual(len(errs), 11)
        self.assertIn("Malformed table row: | ` | 1.0.0 | Pass | Pass | Source |", errs)
        self.assertIn("Malformed table row: | `` | 1.0.0 | Pass | Pass | Source |", errs)

    def test_citation_and_blank_line_validation(self) -> None:
        """Citation trailing text, mismatched run ID and non-blank separator fail."""
        formulas = [cle.FormulaSpec(name="alpha-cli", version="1.0.0", bottles=())]
        valid_url = "https://github.com/ryanduguid/homebrew-tap/actions/runs/46616423566"
        good_head = (
            f"Last verified against [`Test Homebrew formulae` run #37 (`46616423566`)]"
            f"({valid_url}) on `2026-12-01T09:26:14Z` "
            "(`main` at `da2d4a6`, event `schedule`, result `success`)."
        )
        tail = (
            "| Formula | Version | Audit | Test | Bottle |\n| --- | --- | --- | --- | --- |\n"
            f"| `alpha-cli` | 1.0.0 | Pass | Pass | Source |\n{rct.END_MARKER}"
        )
        self.assertIn(
            "Missing blank line between citation and CI table header",
            rct.check_readme_structure(
                f"{rct.START_MARKER}\n{good_head}\nnot-blank\n{tail}", formulas
            ),
        )
        for bad_cite in [
            f"{good_head} trailing",
            good_head.replace("runs/46616423566", "runs/999999"),
        ]:
            self.assertIn(
                "Missing or malformed run citation line",
                rct.check_readme_structure(
                    f"{rct.START_MARKER}\n{bad_cite}\n\n{tail}", formulas
                ),
            )

    def test_render_ci_block_rejects_unsafe_fields(self) -> None:
        """Rendering rejects empty, non-HTTPS or Markdown-breaking run/row values."""
        run = gr.parse_run_info(make_run_payload())
        row = rct.FormulaRow("alpha-cli", "1.0.0", "Pass", "Pass", "Source only")
        for bad_run in [
            replace(run, name=""),
            replace(run, name="bad`name"),
            replace(run, name="bad\x1b[31m"),
            replace(run, head_branch="a|b"),
            replace(run, head_branch="bad\u2028branch"),
            replace(run, event="push\nevil"),
            replace(run, created_at="2026-12-01\x0b00:00Z"),
            replace(run, html_url=""),
            replace(run, html_url="http://github.com/ryanduguid/homebrew-tap/actions/runs/1"),
            replace(run, html_url="https://github.com/ryanduguid/homebrew-tap/actions/runs/1)"),
        ]:
            with self.assertRaises(ValueError):
                rct.render_ci_block(bad_run, [row])
        for bad_row in [
            rct.FormulaRow("alpha-cli", "1.0.0|evil", "Pass", "Pass", "Source"),
            rct.FormulaRow("alpha-cli", f"1.0{rct.END_MARKER}", "Pass", "Pass", "Source"),
            rct.FormulaRow("alpha-cli", "1.0.0", "", "Pass", "Source"),
            rct.FormulaRow("alpha-cli", "1.0.0", "Pass `x`", "Pass", "Source"),
            rct.FormulaRow("alpha-cli", "1.0.0", "Pass", "Pass `x`", "Source"),
        ]:
            with self.assertRaises(ValueError):
                rct.render_ci_block(run, [bad_row])

    def test_offline_cli_modes_and_entrypoint(self) -> None:
        """Offline bundle handles stdout, --write, --check, --check-readme and __main__."""
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            fdir, readme, run_json, jobs_json, logs_dir = _write_offline_fixture(root)

            with contextlib.redirect_stderr(io.StringIO()):
                self.assertEqual(rct.main(["--run-json", str(run_json)]), 2)

            out = io.StringIO()
            no_logs = [
                "--formula-dir", str(fdir), "--run-json", str(run_json),
                "--jobs-json", str(jobs_json),
            ]
            with contextlib.redirect_stdout(out):
                self.assertEqual(rct.main(no_logs), 0)
            self.assertIn("Unknown (log missing)", out.getvalue())

            base = [*no_logs, "--readme", str(readme), "--logs-dir", str(logs_dir)]
            with contextlib.redirect_stderr(io.StringIO()):
                self.assertEqual(rct.main([*base, "--check"]), 1)
            self.assertEqual(rct.main([*base, "--write"]), 0)
            self.assertEqual(rct.main([*base, "--check"]), 0)
            self.assertEqual(
                rct.main(["--formula-dir", str(fdir), "--readme", str(readme), "--check-readme"]),
                0,
            )

            bad = root / "BAD.md"
            bad.write_text("missing", encoding="utf-8")
            with contextlib.redirect_stderr(io.StringIO()):
                self.assertEqual(
                    rct.main(["--formula-dir", str(fdir), "--readme", str(bad), "--check-readme"]),
                    1,
                )

    @staticmethod
    def _live_routes(head_sha: str, blob_sha: str, alpha_b64: str) -> dict[tuple[str, str], list[FakeHttpsResponse]]:
        """Build GitHub REST API responses for live --run-id test."""
        run_path = "/repos/ryanduguid/homebrew-tap/actions/runs/46616423566"
        root_sha, formula_sha = "4" * 40, "5" * 40
        jobs_body = json.dumps({"total_count": 1, "jobs": [make_job(10, "ubuntu-latest")]}).encode()
        commit_body = json.dumps({"tree": {"sha": root_sha}}).encode()
        root_body = json.dumps(
            {"truncated": False, "tree": [{"type": "tree", "path": "Formula", "sha": formula_sha}]}
        ).encode()
        tree_body = json.dumps(
            {"truncated": False, "tree": [{"type": "blob", "path": "alpha-cli.rb", "sha": blob_sha}]}
        ).encode()
        return {
            ("api.github.com", run_path): [FakeHttpsResponse(200, json.dumps(make_run_payload()).encode())],
            ("api.github.com", f"{run_path}/attempts/1/jobs?per_page=100"): [FakeHttpsResponse(200, jobs_body)],
            ("api.github.com", "/repos/ryanduguid/homebrew-tap/actions/jobs/10/logs"): [FakeHttpsResponse(404, b"missing")],
            ("api.github.com", f"/repos/ryanduguid/homebrew-tap/git/commits/{head_sha}"): [FakeHttpsResponse(200, commit_body)],
            ("api.github.com", f"/repos/ryanduguid/homebrew-tap/git/trees/{root_sha}"): [FakeHttpsResponse(200, root_body)],
            ("api.github.com", f"/repos/ryanduguid/homebrew-tap/git/trees/{formula_sha}"): [FakeHttpsResponse(200, tree_body)],
            ("api.github.com", f"/repos/ryanduguid/homebrew-tap/git/blobs/{blob_sha}"): [
                FakeHttpsResponse(200, json.dumps({"encoding": "base64", "content": alpha_b64}).encode())
            ],
        }

    def test_cli_live_mode_and_main_guard(self) -> None:
        """CLI live --run-id mode binds formulas to run commit rather than local Formula."""
        import base64

        head_sha = "da2d4a6d02b04b73bf559773b6724df338627c0b"
        alpha_b64 = base64.b64encode(
            b'class AlphaCli < Formula\n  url "https://example.com/alpha-cli-2.0.0.tar.gz"\nend\n'
        ).decode("ascii")
        factory = FakeHttpsConnectionFactory(self._live_routes(head_sha, "1" * 40, alpha_b64))
        out = io.StringIO()
        with tempfile.TemporaryDirectory() as tmp:
            fdir = _write_offline_fixture(pathlib.Path(tmp))[0]
            with (
                mock.patch(
                    "https_safe.socket.getaddrinfo",
                    return_value=[(2, 1, 6, "", ("93.184.216.34", 443))],
                ),
                mock.patch("https_safe.PinnedHTTPSConnection", side_effect=factory),
                mock.patch.dict(os.environ, {"GH_TOKEN": "", "GITHUB_TOKEN": "tok-gh"}),
                contextlib.redirect_stdout(out),
            ):
                code = rct.main(["--formula-dir", str(fdir), "--run-id", "46616423566"])
            self.assertEqual(code, 0)
            self.assertIn("| `alpha-cli` | 2.0.0 |", out.getvalue())
            self.assertEqual(factory.recorded[0][2].get("Authorization"), "Bearer tok-gh")

    def test_module_main_guard(self) -> None:
        """Running render_ci_table as __main__ validates repository README."""
        argv = [
            str(SCRIPT_DIR / "render_ci_table.py"),
            "--formula-dir", str(REPO_ROOT / "Formula"),
            "--readme", str(REPO_ROOT / "README.md"), "--check-readme",
        ]
        with mock.patch.object(sys, "argv", argv), self.assertRaises(SystemExit) as ctx:
            runpy.run_path(str(SCRIPT_DIR / "render_ci_table.py"), run_name="__main__")
        self.assertEqual(ctx.exception.code, rct.main(argv[1:]))

    def _split_fixture_block(self) -> tuple[list[cle.FormulaSpec], gr.RunInfo, list[rct.FormulaRow]]:
        """Build a small two-formula split-matrix fixture for rendering tests."""
        formulas = [
            cle.FormulaSpec(name="alpha-cli", version="1.0.0", bottles=()),
            cle.FormulaSpec(
                name="ozzit", version="3.8.0", bottles=("arm64_tahoe", "x86_64_linux")
            ),
        ]
        run = gr.parse_run_info(make_run_payload())
        steps = {
            name: cle.StepOutcome("success")
            for name in (
                cle.STYLE_STEP_NAME,
                cle.AUDIT_STEP_NAME,
                cle.INSTALL_STEP_NAME,
                cle.RECEIPT_STEP_NAME,
                cle.POURED_STEP_NAME,
                cle.TEST_STEP_NAME,
            )
        }
        steps[cle.SOURCE_STEP_NAME] = cle.StepOutcome("skipped")
        split_jobs = {
            ("ubuntu-latest", "ozzit"): cle.JobRecord(
                10, "ubuntu-latest", "completed", "success", "success", "ozzit", steps
            ),
            ("macos-latest", "ozzit"): cle.JobRecord(
                11, "macos-latest", "completed", "success", "success", "ozzit", steps
            ),
        }
        return formulas, run, rct.build_rows(formulas, split_jobs, {}, run_conclusion="success")

    def test_selective_split_matrix_rendering(self) -> None:
        """Split selective PRs mark skipped formulae Not run and bind html_url."""
        _, run, rows = self._split_fixture_block()
        self.assertEqual(
            (rows[0].audit, rows[1].audit, rows[1].bottle),
            (
                "Not run (Ubuntu, macOS)",
                "Pass (Ubuntu, macOS)",
                "`arm64_tahoe`, `x86_64_linux` (poured in CI)",
            ),
        )
        for bad_run in [
            replace(run, head_sha="not-a-sha"),
            replace(run, html_url="https://github.com/other/homebrew-tap/actions/runs/46616423566"),
        ]:
            with self.assertRaises(ValueError):
                rct.render_ci_block(
                    bad_run,
                    rows,
                    expected_repo="ryanduguid/homebrew-tap",
                    expected_branch="main",
                )

    def test_readme_provenance_version_and_extract_cited_run_id(self) -> None:
        """README provenance, version mismatches and cited-run extraction validate strictly."""
        formulas, run, rows = self._split_fixture_block()
        rendered = rct.render_ci_block(
            run, rows, expected_repo="ryanduguid/homebrew-tap", expected_branch="main"
        )
        ok_readme = f"# Tap\n{rct.START_MARKER}\n{rendered}\n{rct.END_MARKER}\n"
        self.assertEqual(rct.check_readme_structure(ok_readme, formulas), [])
        self.assertEqual(rct.extract_cited_run_id(ok_readme), 46616423566)
        for bad_readme in [
            f"{rct.START_MARKER}\n   \n{rct.END_MARKER}",
            f"{rct.START_MARKER}\nmalformed citation\n{rct.END_MARKER}",
        ]:
            with self.assertRaises(ValueError):
                rct.extract_cited_run_id(bad_readme)
        for bad_readme, kw in [
            (ok_readme, {"expected_repo": "other/homebrew-tap"}),
            (ok_readme, {"expected_branch": "dev"}),
            (ok_readme.replace("event `schedule`", "event `pull_request`"), {}),
            (ok_readme.replace("1.0.0", "2.0.0"), {}),
        ]:
            with self.subTest(kw=kw):
                self.assertTrue(rct.check_readme_structure(bad_readme, formulas, **kw))

    def test_markdown_and_unicode_control_sanitisation(self) -> None:
        """Render rejects C1/line-break Unicode controls and Markdown metacharacters."""
        formulas = [cle.FormulaSpec(name="alpha-cli", version="1.0.0", bottles=())]
        run = gr.parse_run_info(make_run_payload())
        base_row = rct.build_rows(formulas, {}, {})[0]
        bad_versions = [
            "1.0.0[x]",
            "1.0.0<script>",
            "1.0.0*x*",
            "1.0.0(x)",
            "1.0.0\x80",
            "1.0.0\u2029",
        ]
        for bad_ver in bad_versions:
            with self.subTest(bad_ver=bad_ver), self.assertRaises(ValueError):
                rct.render_ci_block(run, [replace(base_row, version=bad_ver)])
        for bad_status in ["Pass [x]", "Pass <y>", "Pass *bold*", "Pass `code`", "Pass\x9f"]:
            with self.subTest(bad_status=bad_status), self.assertRaises(ValueError):
                rct.render_ci_block(run, [replace(base_row, audit=bad_status)])


if __name__ == "__main__":
    unittest.main()
