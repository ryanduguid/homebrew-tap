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
from unittest import mock

SCRIPT_DIR = pathlib.Path(__file__).resolve().parent
REPO_ROOT = SCRIPT_DIR.parent.parent
if str(SCRIPT_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPT_DIR))

import render_ci_table as rct


def _make_run_payload(**overrides: object) -> dict[str, object]:
    """Build a realistic GitHub Actions workflow run dictionary."""
    base: dict[str, object] = {
        "id": 46616423566,
        "run_attempt": 1,
        "run_number": 37,
        "name": "Test Homebrew formulae",
        "head_branch": "main",
        "head_sha": "da2d4a6d02b04b73bf559773b6724df338627c0b",
        "event": "schedule",
        "status": "completed",
        "conclusion": "success",
        "created_at": "2026-12-01T09:26:14Z",
        "html_url": "https://github.com/ryanduguid/homebrew-tap/actions/runs/46616423566",
    }
    base.update(overrides)
    return base


def _make_job(
    job_id: int,
    os_key: str,
    status: str = "completed",
    conclusion: str | None = "success",
    style_conclusion: str | None = "success",
    run_id: int = 46616423566,
    run_attempt: int | None = 1,
    use_labels: bool = True,
) -> dict[str, object]:
    """Build a realistic GitHub Actions job dictionary."""
    steps = []
    if style_conclusion is not None:
        steps.append({"name": "Check formula style", "conclusion": style_conclusion})
    entry: dict[str, object] = {
        "id": job_id,
        "run_id": run_id,
        "name": f"test-formulae ({os_key})",
        "status": status,
        "conclusion": conclusion,
        "labels": [os_key] if use_labels else [],
        "steps": steps,
    }
    if run_attempt is not None:
        entry["run_attempt"] = run_attempt
    return entry


def _sample_formulas() -> list[rct.FormulaSpec]:
    """Return a deterministic two-formula fixture list."""
    return [
        rct.FormulaSpec(name="alpha-cli", version="1.0.0", bottles=()),
        rct.FormulaSpec(
            name="ozzit",
            version="3.8.0",
            bottles=("arm64_tahoe", "x86_64_linux"),
        ),
    ]


def _write_formula_fixtures(fdir: pathlib.Path) -> None:
    """Write minimal Formula/*.rb test files."""
    fdir.mkdir()
    (fdir / "alpha-cli.rb").write_text(
        'class AlphaCli < Formula\n'
        '  url "https://example.com/alpha-cli-1.0.0.tar.gz"\nend\n',
        encoding="utf-8",
    )
    (fdir / "ozzit.rb").write_text(
        'class Ozzit < Formula\n'
        '  url "https://example.com/v3.8.0.tar.gz"\n'
        '  bottle do\n'
        f'    sha256 arm64_tahoe: "{"a" * 64}"\n'
        f'    sha256 x86_64_linux: "{"b" * 64}"\n'
        '  end\nend\n',
        encoding="utf-8",
    )


def _write_offline_fixture(root: pathlib.Path) -> tuple[pathlib.Path, ...]:
    """Create a complete temporary tap + run/jobs/logs fixture on disk."""
    fdir = root / "Formula"
    _write_formula_fixtures(fdir)
    readme = root / "README.md"
    readme.write_text(
        f"# Tap\n{rct.START_MARKER}\nstale\n{rct.END_MARKER}\n", encoding="utf-8"
    )
    run_json = root / "run.json"
    jobs_json = root / "jobs.json"
    logs_dir = root / "logs"
    logs_dir.mkdir()
    run_json.write_text(
        json.dumps(_make_run_payload(head_sha="", conclusion=None, status="completed")),
        encoding="utf-8",
    )
    jobs_json.write_text(
        json.dumps(
            {"jobs": [_make_job(10, "ubuntu-latest"), _make_job(11, "macos-latest")]}
        ),
        encoding="utf-8",
    )
    sample_log = (
        "=== Auditing alpha-cli ===\n"
        "=== Installing alpha-cli (--verbose --build-from-source) ===\n"
        "=== Testing alpha-cli ===\n"
        "=== Auditing ozzit ===\n"
        "=== Installing ozzit (--verbose) ===\n"
        "==> Pouring ozzit-3.8.0.x86_64_linux.bottle.tar.gz\n"
        "=== Testing ozzit ===\n"
    )
    (logs_dir / "10.log").write_text(sample_log, encoding="utf-8")
    (logs_dir / "11.log").write_text(sample_log, encoding="utf-8")
    return fdir, readme, run_json, jobs_json, logs_dir


class _FakeHttpsResponse:
    """Minimal fake HTTPResponse object for mocked HTTPSConnection."""

    def __init__(
        self, status: int, body: bytes, location: str | None = None
    ) -> None:
        self.status = status
        self._body = body
        self._location = location

    def read(self) -> bytes:
        """Return buffered response bytes."""
        return self._body

    def getheader(self, name: str) -> str | None:
        """Return Location header when configured."""
        return self._location if name.lower() == "location" else None


class _FakeHttpsConnectionFactory:
    """Callable factory simulating sequential HTTPSConnection calls."""

    def __init__(
        self, routes: dict[tuple[str, str], list[_FakeHttpsResponse]]
    ) -> None:
        self.routes = {key: list(val) for key, val in routes.items()}
        self.recorded: list[tuple[str, str, dict[str, str]]] = []

    def __call__(self, host: str, timeout: int = 30) -> object:
        factory = self
        del timeout

        class _Conn:
            def __init__(self) -> None:
                self._next = _FakeHttpsResponse(0, b"")

            def request(
                self,
                method: str,
                path: str,
                headers: dict[str, str] | None = None,
            ) -> None:
                del method
                factory.recorded.append((host, path, dict(headers or {})))
                self._next = factory.routes[(host, path)].pop(0)

            def getresponse(self) -> _FakeHttpsResponse:
                return self._next

            def close(self) -> None:
                return None

        return _Conn()


class FormulaParsingTests(unittest.TestCase):
    """Tests for parsing Formula/*.rb files."""

    def test_loads_real_repository_formulas(self) -> None:
        """All 8 repository formulas parse cleanly in sorted order."""
        formulas = rct.load_formulas(REPO_ROOT / "Formula")
        self.assertEqual(
            [item.name for item in formulas],
            [
                "aus-accounting-mcp",
                "australian-tax-calculators",
                "monthly-close-control-plane",
                "ozzit",
                "release-policy",
                "review-ready-gate",
                "solomons-sword",
                "the-exchequer-tally",
            ],
        )
        by_name = {item.name: item for item in formulas}
        self.assertEqual(by_name["ozzit"].version, "3.8.0")
        self.assertEqual(
            by_name["ozzit"].bottles, ("arm64_tahoe", "x86_64_linux")
        )
        self.assertEqual(by_name["release-policy"].bottles, ())

    def test_explicit_version_and_archive_variants(self) -> None:
        """Explicit version overrides URL, and pre-release/zip URLs parse."""
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            (root / "explicit.rb").write_text(
                'class Explicit < Formula\n  version "2.1.0"\n'
                '  url "https://example.com/no-ver.tar.gz"\nend\n',
                encoding="utf-8",
            )
            (root / "prerelease.rb").write_text(
                'class Prerelease < Formula\n'
                '  url "https://example.com/tool-1.2.3-rc1.zip?raw=1"\nend\n',
                encoding="utf-8",
            )
            (root / "nosuffix.rb").write_text(
                'class Nosuffix < Formula\n'
                '  url "https://example.com/tool-2.0.0"\nend\n',
                encoding="utf-8",
            )
            loaded = rct.load_formulas(root)
        self.assertEqual(loaded[0].version, "2.1.0")
        self.assertEqual(loaded[1].version, "2.0.0")
        self.assertEqual(loaded[2].version, "1.2.3-rc1")

    def test_invalid_formulas_and_empty_dir_raise(self) -> None:
        """Empty formula dir, missing URL/version or bad URL raise ValueError."""
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            with self.assertRaises(ValueError):
                rct.load_formulas(root)
            bad_missing = root / "bad.rb"
            bad_missing.write_text("class Bad < Formula\nend\n", encoding="utf-8")
            with self.assertRaises(ValueError):
                rct.parse_formula(bad_missing)
            bad_url = root / "badurl.rb"
            bad_url.write_text(
                'class Badurl < Formula\n'
                '  url "https://example.com/archive.tar.gz"\nend\n',
                encoding="utf-8",
            )
            with self.assertRaises(ValueError):
                rct.parse_formula(bad_url)


class RunAndJobsParsingTests(unittest.TestCase):
    """Tests for workflow run and attempt-bound job metadata validation."""

    def test_run_info_normalization_and_validation(self) -> None:
        """Run timestamps normalize to UTC Z and invalid fields are rejected."""
        run = rct.parse_run_info(
            _make_run_payload(created_at="2026-12-01T20:26:14+11:00")
        )
        self.assertEqual(run.created_at, "2026-12-01T09:26:14Z")

        for override in [
            {"id": "bad"},
            {"run_attempt": 0},
            {"run_number": -1},
            {"created_at": ""},
            {"created_at": "2026-12-01T09:26:14"},
        ]:
            with self.assertRaises(ValueError):
                rct.parse_run_info(_make_run_payload(**override))

    def test_jobs_binding_and_validation(self) -> None:
        """Jobs bind strictly to run_id and run_attempt and resolve OS fallback."""
        run = rct.parse_run_info(_make_run_payload())
        ubuntu_job = _make_job(1, "ubuntu-latest", run_attempt=None)
        ubuntu_job["steps"] = [
            {"name": "Checkout", "conclusion": "success"},
            {"name": "Check formula style", "conclusion": "success"},
        ]
        macos_job = _make_job(2, "macos-latest", use_labels=False, style_conclusion=None)
        macos_job["labels"] = None
        macos_job["steps"] = [{"name": "Checkout", "conclusion": "success"}]
        payload = {
            "jobs": [
                {"id": 999, "run_id": run.run_id, "name": "unrelated", "labels": []},
                ubuntu_job,
                macos_job,
            ]
        }
        jobs = rct.parse_jobs(payload, run)
        self.assertEqual(set(jobs), {"ubuntu-latest", "macos-latest"})
        self.assertEqual(jobs["ubuntu-latest"].style_conclusion, "success")
        self.assertIsNone(jobs["macos-latest"].style_conclusion)
        no_steps_job = _make_job(3, "ubuntu-latest")
        no_steps_job["steps"] = None
        no_steps_parsed = rct.parse_jobs({"jobs": [no_steps_job]}, run)
        self.assertIsNone(no_steps_parsed["ubuntu-latest"].style_conclusion)

        for bad in [{"jobs": "not-a-list"}, {"jobs": ["not-a-dict"]}]:
            with self.assertRaises(TypeError):
                rct.parse_jobs(bad, run)
        for bad in [
            {"jobs": [_make_job(1, "ubuntu-latest", run_id=123)]},
            {"jobs": [_make_job(1, "ubuntu-latest", run_attempt=2)]},
            {"jobs": [_make_job(1, "ubuntu-latest"), _make_job(2, "ubuntu-latest")]},
            {"jobs": [_make_job(0, "ubuntu-latest")]},
        ]:
            with self.assertRaises(ValueError):
                rct.parse_jobs(bad, run)


class LogParsingAndEvaluationTests(unittest.TestCase):
    """Tests for log marker extraction and per-formula/OS evaluation."""

    def test_strip_log_line_ignores_echoed_script_and_ansi(self) -> None:
        """Echoed workflow script lines and dependency pours are ignored."""
        log = "\n".join(
            [
                '2026-12-01T09:27:15.107Z   echo "=== Auditing $name ==="',
                f'2026-12-01T09:27:15.108Z   echo "{rct._NO_CHANGE_LINE}"',
                "2026-12-01T09:27:15.131Z \x1b[32m=== Auditing ozzit ===\x1b[0m\r",
                "2026-12-01T09:27:15.500Z === Auditing ozzit ===",
                "2026-12-01T09:27:16.000Z ==> Pouring rust--1.100.0.x86_64_linux.bottle.tar.gz",
                "2026-12-01T09:27:19.000Z === Installing ozzit (--verbose) ===",
                "2026-12-01T09:27:20.000Z ==> Pouring gmp--6.3.0.x86_64_linux.bottle.1.tar.gz",
                "2026-12-01T09:27:21.000Z ==> Pouring ozzit-3.8.0.x86_64_linux.bottle.tar.gz",
                "2026-12-01T09:27:22.000Z === Testing ozzit ===",
            ]
        )
        parsed = rct.parse_job_log(log)
        self.assertFalse(parsed.saw_no_change)
        self.assertEqual(parsed.order, ["ozzit"])
        self.assertEqual(
            parsed.events["ozzit"].poured_bottle,
            "ozzit-3.8.0.x86_64_linux.bottle.tar.gz",
        )
        self.assertTrue(parsed.events["ozzit"].test_started)

    def test_all_pass_and_bottle_fallback_rendering(self) -> None:
        """Pass across both OSes renders cleanly; fallback is explicit."""
        formulas = _sample_formulas()
        run = rct.parse_run_info(_make_run_payload())
        jobs = rct.parse_jobs(
            {"jobs": [_make_job(10, "ubuntu-latest"), _make_job(11, "macos-latest")]},
            run,
        )
        ubuntu_log = (
            "=== Auditing alpha-cli ===\n"
            "=== Installing alpha-cli (--verbose --build-from-source) ===\n"
            "=== Testing alpha-cli ===\n"
            "=== Auditing ozzit ===\n"
            "=== Installing ozzit (--verbose --build-from-source) ===\n"
            "=== Testing ozzit ==="
        )
        macos_log = (
            "=== Auditing alpha-cli ===\n"
            "=== Installing alpha-cli (--verbose --build-from-source) ===\n"
            "=== Testing alpha-cli ===\n"
            "=== Auditing ozzit ===\n"
            "=== Installing ozzit (--verbose) ===\n"
            "==> Pouring ozzit-3.8.0.arm64_tahoe.bottle.tar.gz\n"
            "=== Testing ozzit ==="
        )
        rows = rct.build_rows(
            formulas, jobs, {"ubuntu-latest": ubuntu_log, "macos-latest": macos_log}
        )
        self.assertEqual(rows[0].audit, "Pass (Ubuntu, macOS)")
        self.assertEqual(rows[0].bottle, "Source only")
        self.assertEqual(
            rows[1].bottle,
            "`arm64_tahoe`, `x86_64_linux` (Ubuntu source fallback, macOS poured)",
        )

    def test_missing_pending_and_missing_log_states(self) -> None:
        """Missing jobs, pending runs and missing logs never guess a pass."""
        alpha = _sample_formulas()[0]
        cases = [
            (None, "Missing"),
            (rct.JobRecord(6, "ubuntu-latest", "in_progress", None, None), "Pending"),
            (
                rct.JobRecord(7, "ubuntu-latest", "completed", "success", "success"),
                "Unknown (log missing)",
            ),
            (
                rct.JobRecord(2, "ubuntu-latest", "completed", "cancelled", "success"),
                "Cancelled (no log)",
            ),
            (
                rct.JobRecord(3, "ubuntu-latest", "completed", "timed_out", "success"),
                "Timed out (no log)",
            ),
            (
                rct.JobRecord(5, "ubuntu-latest", "completed", "skipped", None),
                "Skipped (no log)",
            ),
        ]
        for job, want_audit in cases:
            self.assertEqual(rct.evaluate_formula_os(alpha, job, None).audit, want_audit)

    def test_audit_install_and_test_failure_states(self) -> None:
        """Failures and cancellations at each phase map to exact statuses."""
        alpha, ozzit = _sample_formulas()
        job_fail = rct.JobRecord(1, "ubuntu-latest", "completed", "failure", "success")
        job_cancel = rct.JobRecord(2, "ubuntu-latest", "completed", "cancelled", "success")
        job_timeout = rct.JobRecord(3, "ubuntu-latest", "completed", "timed_out", "success")

        audit_fail_log = rct.parse_job_log("=== Auditing alpha-cli ===")
        res_a = rct.evaluate_formula_os(alpha, job_fail, audit_fail_log)
        res_b = rct.evaluate_formula_os(ozzit, job_fail, audit_fail_log)
        self.assertEqual((res_a.audit, res_a.test), ("Fail", "Not run"))
        self.assertEqual(res_b.audit, "Not run (prior failure)")

        install_log = rct.parse_job_log(
            "=== Auditing alpha-cli ===\n"
            "=== Installing alpha-cli (--verbose --build-from-source) ==="
        )
        res_inst = rct.evaluate_formula_os(alpha, job_fail, install_log)
        self.assertEqual((res_inst.audit, res_inst.test), ("Pass", "Not run (install failed)"))
        self.assertEqual(
            rct.evaluate_formula_os(alpha, job_cancel, install_log).test,
            "Not run (cancelled)",
        )
        self.assertEqual(
            rct.evaluate_formula_os(ozzit, job_cancel, install_log).audit,
            "Not run (cancelled)",
        )

        test_log = rct.parse_job_log(
            "=== Auditing alpha-cli ===\n"
            "=== Installing alpha-cli (--verbose --build-from-source) ===\n"
            "=== Testing alpha-cli ==="
        )
        self.assertEqual(rct.evaluate_formula_os(alpha, job_fail, test_log).test, "Fail")
        self.assertEqual(
            rct.evaluate_formula_os(alpha, job_timeout, test_log).test, "Timed out"
        )
        self.assertEqual(
            rct.evaluate_formula_os(ozzit, job_timeout, test_log).audit,
            "Not run (timed out)",
        )

    def test_style_failure_skipped_and_no_change_states(self) -> None:
        """Style failures, skipped jobs and no-op PR runs report cleanly."""
        alpha = _sample_formulas()[0]
        job_style_fail = rct.JobRecord(4, "ubuntu-latest", "completed", "failure", "failure")
        job_skipped = rct.JobRecord(5, "ubuntu-latest", "completed", "skipped", None)
        job_success = rct.JobRecord(7, "ubuntu-latest", "completed", "success", "success")

        empty_log = rct.parse_job_log("")
        self.assertEqual(
            rct.evaluate_formula_os(alpha, job_style_fail, empty_log).audit,
            "Not run (style failed)",
        )
        self.assertEqual(
            rct.evaluate_formula_os(alpha, job_skipped, empty_log).audit, "Skipped"
        )
        self.assertEqual(
            rct.evaluate_formula_os(alpha, job_success, empty_log).audit,
            "Unknown (no markers)",
        )
        no_change = rct.parse_job_log("No formula changed: nothing to audit, install or test.")
        self.assertEqual(
            rct.evaluate_formula_os(alpha, job_success, no_change).audit, "Not run"
        )

    def test_anomalous_log_and_mixed_os_summary(self) -> None:
        """Anomalous transitions and differing OS outcomes format accurately."""
        formulas = _sample_formulas()
        alpha, ozzit = formulas
        job_success = rct.JobRecord(7, "ubuntu-latest", "completed", "success", "success")
        job_neutral = rct.JobRecord(8, "ubuntu-latest", "completed", "neutral", "success")
        job_cancel = rct.JobRecord(9, "macos-latest", "completed", "cancelled", "success")

        weird_log = rct.parse_job_log(
            "=== Auditing alpha-cli ===\n=== Auditing ozzit ===\n"
            "=== Installing ozzit (--verbose) ===\n=== Testing ozzit ==="
        )
        self.assertEqual(
            rct.evaluate_formula_os(alpha, job_success, weird_log).audit, "Unknown"
        )
        res_b = rct.evaluate_formula_os(ozzit, job_neutral, weird_log)
        self.assertEqual((res_b.test, res_b.bottle_mode), ("Unknown", "bottle"))

        rows = rct.build_rows(
            formulas,
            {"ubuntu-latest": job_success, "macos-latest": job_cancel},
            {
                "ubuntu-latest": (
                    "=== Auditing alpha-cli ===\n"
                    "=== Installing alpha-cli (--verbose --build-from-source) ===\n"
                    "=== Testing alpha-cli ==="
                ),
                "macos-latest": None,
            },
        )
        self.assertEqual(rows[0].audit, "Pass (Ubuntu), Cancelled (no log) (macOS)")
        self.assertEqual(rows[0].bottle, "None")


def _live_success_routes() -> dict[tuple[str, str], list[_FakeHttpsResponse]]:
    """Build mocked GitHub API responses for a successful live fetch."""
    run_payload = _make_run_payload()
    jobs_payload = {
        "jobs": [_make_job(10, "ubuntu-latest"), _make_job(11, "macos-latest")]
    }
    log_bytes = b"=== Auditing alpha-cli ===\n=== Testing alpha-cli ===\n"
    jobs_path = (
        "/repos/ryanduguid/homebrew-tap/actions/runs/46616423566/"
        "attempts/1/jobs?per_page=100"
    )
    runs_path = (
        "/repos/ryanduguid/homebrew-tap/actions/workflows/ci.yml/runs"
        "?branch=main&status=completed&per_page=10"
    )
    return {
        ("api.github.com", runs_path): [
            _FakeHttpsResponse(200, json.dumps({"workflow_runs": [run_payload]}).encode())
        ],
        ("api.github.com", jobs_path): [
            _FakeHttpsResponse(200, json.dumps(jobs_payload).encode()),
            _FakeHttpsResponse(200, json.dumps(jobs_payload).encode()),
        ],
        ("api.github.com", "/repos/ryanduguid/homebrew-tap/actions/jobs/10/logs"): [
            _FakeHttpsResponse(302, b"", location="https://logs.example.invalid/job10?sig=1"),
            _FakeHttpsResponse(404, b"missing"),
        ],
        ("logs.example.invalid", "/job10?sig=1"): [_FakeHttpsResponse(200, log_bytes)],
        ("api.github.com", "/repos/ryanduguid/homebrew-tap/actions/jobs/11/logs"): [
            _FakeHttpsResponse(410, b"expired"),
            _FakeHttpsResponse(404, b"missing"),
        ],
        ("api.github.com", "/repos/ryanduguid/homebrew-tap/actions/runs/46616423566"): [
            _FakeHttpsResponse(200, json.dumps(run_payload).encode())
        ],
    }


def _live_error_routes() -> dict[tuple[str, str], list[_FakeHttpsResponse]]:
    """Build mocked GitHub API responses covering live fetch failure branches."""
    run_payload = _make_run_payload()
    jobs_payload = {"jobs": [_make_job(10, "ubuntu-latest")]}
    runs_path = (
        "/repos/ryanduguid/homebrew-tap/actions/workflows/ci.yml/runs"
        "?branch=main&status=completed&per_page=10"
    )
    run_path = "/repos/ryanduguid/homebrew-tap/actions/runs/46616423566"
    return {
        ("api.github.com", runs_path): [
            _FakeHttpsResponse(500, b"err"),
            _FakeHttpsResponse(200, b"[]"),
            _FakeHttpsResponse(200, json.dumps({"workflow_runs": []}).encode()),
        ],
        ("api.github.com", run_path): [
            _FakeHttpsResponse(200, json.dumps(run_payload).encode()) for _ in range(4)
        ],
        ("api.github.com", f"{run_path}/attempts/1/jobs?per_page=100"): [
            _FakeHttpsResponse(200, json.dumps(jobs_payload).encode()) for _ in range(4)
        ],
        ("api.github.com", "/repos/ryanduguid/homebrew-tap/actions/jobs/10/logs"): [
            _FakeHttpsResponse(403, b"forbidden"),
            _FakeHttpsResponse(502, b"bad gateway"),
            _FakeHttpsResponse(302, b"", location="http://insecure.example/x"),
            _FakeHttpsResponse(302, b"", location="https://api.github.com/loop"),
        ],
        ("api.github.com", "/loop"): [
            _FakeHttpsResponse(302, b"", location="https://api.github.com/loop")
            for _ in range(4)
        ],
    }


class ReadmeAndCliTests(unittest.TestCase):
    """Tests for README rendering, marker checks, offline/live CLI and repo state."""

    def test_live_readme_structure_matches_repository(self) -> None:
        """Current repository README passes structural and strict inventory checks."""
        code = rct.main(
            [
                "--formula-dir",
                str(REPO_ROOT / "Formula"),
                "--readme",
                str(REPO_ROOT / "README.md"),
                "--check-readme",
            ]
        )
        self.assertEqual(code, 0)

    def test_replace_and_check_readme_errors(self) -> None:
        """Marker errors, incomplete blocks, bad headers and inventory drift fail."""
        formulas = _sample_formulas()
        with self.assertRaises(ValueError):
            rct.replace_ci_block("no markers", "x")
        with self.assertRaises(ValueError):
            rct.replace_ci_block(f"{rct.END_MARKER}\n{rct.START_MARKER}", "x")

        self.assertEqual(len(rct.check_readme_structure("missing", formulas)), 1)
        self.assertEqual(
            rct.check_readme_structure(
                f"{rct.START_MARKER}\nshort\n{rct.END_MARKER}", formulas
            ),
            ["CI table block is incomplete"],
        )
        bad_block = (
            f"{rct.START_MARKER}\n"
            "bad citation\n\n"
            "| Wrong | Header |\n"
            "| --- | --- |\n"
            "malformed\n"
            "| `ozzit` | 3.8.0 | | Pass | Source |\n"
            "| `alpha-cli` | 1.0.0 | Pass | Pass | Source |\n"
            "| `unknown` | 1.0.0 | Pass | Pass | Source |\n"
            f"{rct.END_MARKER}"
        )
        errs = rct.check_readme_structure(bad_block, formulas, strict_inventory=True)
        self.assertGreaterEqual(len(errs), 5)

    def test_offline_cli_write_and_check(self) -> None:
        """Offline bundle handles missing logs, --write, --check and arg errors."""
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            fdir, readme, run_json, jobs_json, logs_dir = _write_offline_fixture(root)

            with contextlib.redirect_stderr(io.StringIO()):
                self.assertEqual(rct.main(["--run-json", str(run_json)]), 2)

            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                code = rct.main(
                    [
                        "--formula-dir",
                        str(fdir),
                        "--run-json",
                        str(run_json),
                        "--jobs-json",
                        str(jobs_json),
                    ]
                )
            self.assertEqual(code, 0)
            self.assertIn("Unknown (log missing)", out.getvalue())

            base = [
                "--formula-dir",
                str(fdir),
                "--readme",
                str(readme),
                "--run-json",
                str(run_json),
                "--jobs-json",
                str(jobs_json),
                "--logs-dir",
                str(logs_dir),
            ]
            with contextlib.redirect_stderr(io.StringIO()):
                self.assertEqual(rct.main([*base, "--check"]), 1)
            self.assertEqual(rct.main([*base, "--write"]), 0)
            self.assertEqual(rct.main([*base, "--check"]), 0)

    def test_offline_cli_check_readme_and_entrypoint(self) -> None:
        """CLI --check-readme, missing log file in --logs-dir and __main__ work."""
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            fdir, readme, run_json, jobs_json, logs_dir = _write_offline_fixture(root)
            base = [
                "--formula-dir",
                str(fdir),
                "--readme",
                str(readme),
                "--run-json",
                str(run_json),
                "--jobs-json",
                str(jobs_json),
                "--logs-dir",
                str(logs_dir),
            ]
            self.assertEqual(rct.main([*base, "--write"]), 0)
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

            (logs_dir / "11.log").unlink()
            with contextlib.redirect_stdout(io.StringIO()):
                self.assertEqual(rct.main(base), 0)

            argv = [
                str(SCRIPT_DIR / "render_ci_table.py"),
                "--formula-dir",
                str(fdir),
                "--readme",
                str(readme),
                "--check-readme",
            ]
            with mock.patch.object(sys, "argv", argv):
                with self.assertRaises(SystemExit) as ctx:
                    runpy.run_path(
                        str(SCRIPT_DIR / "render_ci_table.py"), run_name="__main__"
                    )
                self.assertEqual(ctx.exception.code, 0)

    def test_live_github_fetch_with_mocked_https(self) -> None:
        """Live fetcher resolves runs, redirects, auth stripping and --run-id CLI."""
        factory = _FakeHttpsConnectionFactory(_live_success_routes())
        with mock.patch("http.client.HTTPSConnection", side_effect=factory):
            run, jobs, logs = rct.fetch_live_run_bundle(
                "ryanduguid/homebrew-tap", None, "main", "secret-token"
            )
            self.assertEqual(run.run_id, 46616423566)
            self.assertEqual(set(jobs), {"ubuntu-latest", "macos-latest"})
            self.assertIsNone(logs["macos-latest"])
            redirect = next(
                item for item in factory.recorded if item[0] == "logs.example.invalid"
            )
            self.assertNotIn("Authorization", redirect[2])
            self._run_cli_live_with_run_id()

    def _run_cli_live_with_run_id(self) -> None:
        """Exercise main() with --run-id inside an active HTTPSConnection mock."""
        with tempfile.TemporaryDirectory() as tmp:
            fdir = pathlib.Path(tmp) / "Formula"
            fdir.mkdir()
            (fdir / "alpha-cli.rb").write_text(
                'class AlphaCli < Formula\n  version "1.0.0"\nend\n',
                encoding="utf-8",
            )
            with (
                mock.patch.dict(os.environ, {"GH_TOKEN": "tok"}, clear=False),
                contextlib.redirect_stdout(io.StringIO()),
            ):
                code = rct.main(["--formula-dir", str(fdir), "--run-id", "46616423566"])
            self.assertEqual(code, 0)

    def test_live_fetch_error_branches(self) -> None:
        """Invalid inputs, HTTP failures, non-HTTPS redirects and loops fail closed."""
        with self.assertRaises(ValueError):
            rct.fetch_live_run_bundle("bad repo!", None, "main", None)
        with self.assertRaises(ValueError):
            rct.fetch_live_run_bundle("ryanduguid/homebrew-tap", None, "bad!", None)

        factory = _FakeHttpsConnectionFactory(_live_error_routes())
        with mock.patch("http.client.HTTPSConnection", side_effect=factory):
            with self.assertRaises(RuntimeError):
                rct.fetch_live_run_bundle("ryanduguid/homebrew-tap", None, "main", None)
            with self.assertRaises(TypeError):
                rct.fetch_live_run_bundle("ryanduguid/homebrew-tap", None, "main", None)
            with self.assertRaises(RuntimeError):
                rct.fetch_live_run_bundle("ryanduguid/homebrew-tap", None, "main", None)
            for _ in range(4):
                with self.assertRaises(RuntimeError):
                    rct.fetch_live_run_bundle(
                        "ryanduguid/homebrew-tap", 46616423566, "main", None
                    )


if __name__ == "__main__":
    unittest.main()
