"""Unit tests for .github/scripts/ci_log_eval.py."""

from __future__ import annotations

import pathlib
import tempfile
import unittest

import ci_log_eval as cle

REPO_ROOT = pathlib.Path(__file__).resolve().parent.parent.parent


def _sample_formulas() -> list[cle.FormulaSpec]:
    """Return a deterministic two-formula fixture list."""
    return [
        cle.FormulaSpec(name="alpha-cli", version="1.0.0", bottles=()),
        cle.FormulaSpec(
            name="ozzit",
            version="3.8.0",
            bottles=("arm64_tahoe", "x86_64_linux"),
        ),
    ]


class FormulaParsingTests(unittest.TestCase):
    """Tests for parsing Formula/*.rb files."""

    def test_loads_real_repository_formulas(self) -> None:
        """All 8 repository formulas parse cleanly in sorted order."""
        formulas = cle.load_formulas(REPO_ROOT / "Formula")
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
            (root / "dottedrc.rb").write_text(
                'class Dottedrc < Formula\n'
                '  url "https://example.com/tool-1.2.3-rc.1.tar.gz"\nend\n',
                encoding="utf-8",
            )
            (root / "nestedres.rb").write_text(
                'class Nestedres < Formula\n'
                '  url "https://example.com/tool-1.5.0.tar.gz"\n'
                '  resource "dep" do\n    version "9.9.9"\n  end\nend\n',
                encoding="utf-8",
            )
            (root / "nosuffix.rb").write_text(
                'class Nosuffix < Formula\n'
                '  url "https://example.com/tool-2.0.0"\nend\n',
                encoding="utf-8",
            )
            loaded = cle.load_formulas(root)
        by_name = {item.name: item for item in loaded}
        self.assertEqual(by_name["dottedrc"].version, "1.2.3-rc.1")
        self.assertEqual(by_name["explicit"].version, "2.1.0")
        self.assertEqual(by_name["nestedres"].version, "1.5.0")
        self.assertEqual(by_name["nosuffix"].version, "2.0.0")
        self.assertEqual(by_name["prerelease"].version, "1.2.3-rc1")

    def test_invalid_formulas_and_empty_dir_raise(self) -> None:
        """Empty formula dir, missing URL/version or bad URL raise ValueError."""
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            with self.assertRaises(ValueError):
                cle.load_formulas(root)
            bad_missing = root / "bad.rb"
            bad_missing.write_text("class Bad < Formula\nend\n", encoding="utf-8")
            with self.assertRaises(ValueError):
                cle.parse_formula(bad_missing)
            bad_url = root / "badurl.rb"
            bad_url.write_text(
                'class Badurl < Formula\n'
                '  url "https://example.com/archive.tar.gz"\nend\n',
                encoding="utf-8",
            )
            with self.assertRaises(ValueError):
                cle.parse_formula(bad_url)
            bad_suffix = root / "badsuffix.rb"
            bad_suffix.write_text(
                'class Badsuffix < Formula\n'
                '  url "https://example.com/tool-1.2.3-a-b.tar.gz"\nend\n',
                encoding="utf-8",
            )
            with self.assertRaises(ValueError):
                cle.parse_formula(bad_suffix)
            bad_name = root / "bad[1].rb"
            bad_name.write_text(
                'class Bad1 < Formula\n'
                '  url "https://example.com/tool-1.2.3.tar.gz"\nend\n',
                encoding="utf-8",
            )
            with self.assertRaises(ValueError):
                cle.parse_formula(bad_name)
            for idx, bad_ver in enumerate(
                ["1.0.0[evil](https://x)", "1.0.0<x>", "1.0.0\x85", "1.0.0\u2028"]
            ):
                bad_ver_file = root / f"badver{idx}.rb"
                bad_ver_file.write_text(
                    f'class Badver{idx} < Formula\n'
                    f'  version "{bad_ver}"\n'
                    '  url "https://example.com/tool-1.0.0.tar.gz"\nend\n',
                    encoding="utf-8",
                )
                with self.subTest(bad_ver=bad_ver), self.assertRaises(ValueError):
                    cle.parse_formula(bad_ver_file)


class LogParsingAndEvaluationTests(unittest.TestCase):
    """Tests for log marker extraction and per-formula/OS evaluation."""

    def test_strip_log_line_ignores_echoed_script_and_ansi(self) -> None:
        """Echoed workflow script lines and dependency pours are ignored."""
        log = "\n".join(
            [
                '2026-12-01T09:27:15.107Z   echo "=== Auditing $name ==="',
                f'2026-12-01T09:27:15.108Z   echo "{cle.NO_CHANGE_LINE}"',
                "2026-12-01T09:27:15.131Z \x1b[32m=== Auditing ozzit ===\x1b[0m\r",
                "2026-12-01T09:27:15.500Z === Auditing ozzit ===",
                "2026-12-01T09:27:16.000Z ==> Pouring rust--1.100.0.x86_64_linux.bottle.tar.gz",
                "2026-12-01T09:27:19.000Z === Installing ozzit (--verbose) ===",
                "2026-12-01T09:27:20.000Z ==> Pouring gmp--6.3.0.x86_64_linux.bottle.1.tar.gz",
                "2026-12-01T09:27:21.000Z ==> Pouring ozzit-3.8.0.x86_64_linux.bottle.tar.gz",
                "2026-12-01T09:27:22.000Z === Testing ozzit ===",
            ]
        )
        parsed = cle.parse_job_log(log)
        self.assertFalse(parsed.saw_no_change)
        self.assertEqual(parsed.order, ["ozzit"])
        self.assertEqual(
            parsed.events["ozzit"].poured_bottle,
            "ozzit-3.8.0.x86_64_linux.bottle.tar.gz",
        )
        self.assertTrue(parsed.events["ozzit"].test_started)

    def test_missing_pending_and_missing_log_states(self) -> None:
        """Missing jobs, pending runs and missing logs never guess a pass."""
        alpha = _sample_formulas()[0]
        cases = [
            (None, "Missing"),
            (cle.JobRecord(6, "ubuntu-latest", "in_progress", None, None), "Pending"),
            (
                cle.JobRecord(7, "ubuntu-latest", "completed", "success", "success"),
                "Unknown (log missing)",
            ),
            (
                cle.JobRecord(2, "ubuntu-latest", "completed", "cancelled", "success"),
                "Cancelled (no log)",
            ),
            (
                cle.JobRecord(3, "ubuntu-latest", "completed", "timed_out", "success"),
                "Timed out (no log)",
            ),
            (
                cle.JobRecord(5, "ubuntu-latest", "completed", "skipped", None),
                "Skipped (no log)",
            ),
        ]
        for job, want_audit in cases:
            self.assertEqual(cle.evaluate_formula_os(alpha, job, None).audit, want_audit)

    def test_audit_install_and_test_failure_states(self) -> None:
        """Failures and cancellations at each phase map to exact statuses."""
        alpha, ozzit = _sample_formulas()
        job_fail = cle.JobRecord(1, "ubuntu-latest", "completed", "failure", "success")
        job_cancel = cle.JobRecord(2, "ubuntu-latest", "completed", "cancelled", "success")
        job_timeout = cle.JobRecord(3, "ubuntu-latest", "completed", "timed_out", "success")

        audit_fail_log = cle.parse_job_log("=== Auditing alpha-cli ===")
        res_a = cle.evaluate_formula_os(alpha, job_fail, audit_fail_log)
        res_b = cle.evaluate_formula_os(ozzit, job_fail, audit_fail_log)
        self.assertEqual((res_a.audit, res_a.test), ("Fail", "Not run"))
        self.assertEqual(res_b.audit, "Not run (prior failure)")

        install_log = cle.parse_job_log(
            "=== Auditing alpha-cli ===\n"
            "=== Installing alpha-cli (--verbose --build-from-source) ==="
        )
        res_inst = cle.evaluate_formula_os(alpha, job_fail, install_log)
        self.assertEqual(
            (res_inst.audit, res_inst.test), ("Fail", "Not run (install failed)")
        )
        self.assertEqual(
            cle.evaluate_formula_os(alpha, job_cancel, install_log).test,
            "Not run (cancelled)",
        )
        self.assertEqual(
            cle.evaluate_formula_os(ozzit, job_cancel, install_log).audit,
            "Not run (cancelled)",
        )

        test_log = cle.parse_job_log(
            "=== Auditing alpha-cli ===\n"
            "=== Installing alpha-cli (--verbose --build-from-source) ===\n"
            "=== Testing alpha-cli ==="
        )
        self.assertEqual(cle.evaluate_formula_os(alpha, job_fail, test_log).test, "Fail")
        self.assertEqual(
            cle.evaluate_formula_os(alpha, job_timeout, test_log).test, "Timed out"
        )
        self.assertEqual(
            cle.evaluate_formula_os(ozzit, job_timeout, test_log).audit,
            "Not run (timed out)",
        )

    def test_style_failure_skipped_no_change_and_anomalies(self) -> None:
        """Style failures, skipped jobs, no-op PR runs and anomalies report cleanly."""
        alpha, ozzit = _sample_formulas()
        job_style = cle.JobRecord(4, "ubuntu-latest", "completed", "failure", "failure")
        job_skip = cle.JobRecord(5, "ubuntu-latest", "completed", "skipped", None)
        job_ok = cle.JobRecord(7, "ubuntu-latest", "completed", "success", "success")
        job_neutral = cle.JobRecord(8, "ubuntu-latest", "completed", "neutral", "success")

        empty_log = cle.parse_job_log("")
        self.assertEqual(
            cle.evaluate_formula_os(alpha, job_style, empty_log).audit,
            "Not run (style failed)",
        )
        self.assertEqual(cle.evaluate_formula_os(alpha, job_skip, empty_log).audit, "Skipped")
        self.assertEqual(
            cle.evaluate_formula_os(alpha, job_ok, empty_log).audit,
            "Unknown (no markers)",
        )
        no_change = cle.parse_job_log(cle.NO_CHANGE_LINE)
        self.assertEqual(cle.evaluate_formula_os(alpha, job_ok, no_change).audit, "Not run")

        weird_log = cle.parse_job_log(
            "=== Auditing alpha-cli ===\n=== Auditing ozzit ===\n"
            "=== Installing ozzit (--verbose) ===\n=== Testing ozzit ==="
        )
        self.assertEqual(cle.evaluate_formula_os(alpha, job_ok, weird_log).audit, "Unknown")
        res_b = cle.evaluate_formula_os(ozzit, job_neutral, weird_log)
        self.assertEqual((res_b.test, res_b.bottle_mode), ("Unknown", "not run"))

    def test_selective_pr_empty_order_none_conclusion_and_auditless_log(self) -> None:
        """Selective PRs, empty-order failures, None conclusions and auditless logs hold."""
        alpha, ozzit = _sample_formulas()
        job_ok = cle.JobRecord(10, "ubuntu-latest", "completed", "success", "success")
        job_fail = cle.JobRecord(11, "ubuntu-latest", "completed", "failure", "success")
        job_none = cle.JobRecord(12, "ubuntu-latest", "completed", None, "success")

        only_ozzit = cle.parse_job_log("=== Auditing ozzit ===\n=== Testing ozzit ===")
        self.assertEqual(cle.evaluate_formula_os(alpha, job_ok, only_ozzit).audit, "Not run")

        empty_log = cle.parse_job_log("")
        self.assertEqual(
            cle.evaluate_formula_os(alpha, job_fail, empty_log).audit, "Unknown (no markers)"
        )
        self.assertEqual(
            cle.evaluate_formula_os(alpha, job_none, None).audit, "Unknown (log missing)"
        )

        auditless = cle.parse_job_log(
            "=== Installing alpha-cli (--verbose --build-from-source) ===\n"
            "=== Testing alpha-cli ==="
        )
        self.assertEqual(auditless.order, [])
        res_fail = cle.evaluate_formula_os(alpha, job_fail, auditless)
        self.assertEqual((res_fail.audit, res_fail.test), ("Fail", "Fail"))
        res_none = cle.evaluate_formula_os(alpha, job_none, auditless)
        self.assertEqual((res_none.audit, res_none.test), ("Unknown", "Unknown"))
        res_ok = cle.evaluate_formula_os(alpha, job_ok, auditless)
        self.assertEqual((res_ok.audit, res_ok.test), ("Pass", "Pass"))
        self.assertEqual(
            cle.evaluate_formula_os(ozzit, job_none, empty_log).audit,
            "Unknown (no markers)",
        )


_SPLIT_STEP_CASES = (
    (
        {cle.STYLE_STEP_NAME: cle.StepOutcome("failure")},
        "completed",
        "failure",
        "failure",
        ("Not run (style failed)", "Not run (style failed)", "not run"),
    ),
    (
        {cle.STYLE_STEP_NAME: cle.StepOutcome("cancelled")},
        "completed",
        "cancelled",
        "cancelled",
        ("Not run (cancelled)", "Not run (cancelled)", "not run"),
    ),
    (
        {
            cle.STYLE_STEP_NAME: cle.StepOutcome("success"),
            cle.AUDIT_STEP_NAME: cle.StepOutcome("failure"),
            cle.INSTALL_STEP_NAME: cle.StepOutcome("skipped"),
            cle.TEST_STEP_NAME: cle.StepOutcome("skipped"),
        },
        "completed",
        "failure",
        "success",
        ("Fail", "Not run", "not run"),
    ),
    (
        {
            cle.STYLE_STEP_NAME: cle.StepOutcome("success"),
            cle.AUDIT_STEP_NAME: cle.StepOutcome("timed_out"),
        },
        "completed",
        "timed_out",
        "success",
        ("Timed out", "Not run (timed out)", "not run"),
    ),
    (
        {
            cle.STYLE_STEP_NAME: cle.StepOutcome("success"),
            cle.AUDIT_STEP_NAME: cle.StepOutcome("success"),
            cle.INSTALL_STEP_NAME: cle.StepOutcome("cancelled"),
        },
        "completed",
        "cancelled",
        "success",
        ("Pass", "Not run (cancelled)", "not run"),
    ),
    (
        {
            cle.STYLE_STEP_NAME: cle.StepOutcome("success"),
            cle.AUDIT_STEP_NAME: cle.StepOutcome("success"),
            cle.INSTALL_STEP_NAME: cle.StepOutcome("failure"),
        },
        "completed",
        "failure",
        "success",
        ("Pass", "Not run (install failed)", "not run"),
    ),
    (
        {
            cle.STYLE_STEP_NAME: cle.StepOutcome("success"),
            cle.AUDIT_STEP_NAME: cle.StepOutcome("success"),
            cle.INSTALL_STEP_NAME: cle.StepOutcome("success"),
            cle.TEST_STEP_NAME: cle.StepOutcome("failure"),
        },
        "completed",
        "failure",
        "success",
        ("Pass", "Fail", "source"),
    ),
    (
        {
            cle.STYLE_STEP_NAME: cle.StepOutcome("success"),
            cle.AUDIT_STEP_NAME: cle.StepOutcome("success"),
            cle.INSTALL_STEP_NAME: cle.StepOutcome("success"),
        },
        "completed",
        "success",
        "success",
        ("Pass", "Unknown", "source"),
    ),
    (
        {
            cle.STYLE_STEP_NAME: cle.StepOutcome("success"),
            cle.AUDIT_STEP_NAME: cle.StepOutcome("success"),
            cle.INSTALL_STEP_NAME: cle.StepOutcome("success"),
            cle.RECEIPT_STEP_NAME: cle.StepOutcome("success"),
            cle.POURED_STEP_NAME: cle.StepOutcome("skipped"),
            cle.TEST_STEP_NAME: cle.StepOutcome("success"),
        },
        "completed",
        "success",
        "success",
        ("Pass", "Pass", "source"),
    ),
    (
        {
            cle.STYLE_STEP_NAME: cle.StepOutcome("success"),
            cle.AUDIT_STEP_NAME: cle.StepOutcome("success"),
            cle.INSTALL_STEP_NAME: cle.StepOutcome("success"),
            cle.RECEIPT_STEP_NAME: cle.StepOutcome("failure"),
            cle.POURED_STEP_NAME: cle.StepOutcome("skipped"),
            cle.TEST_STEP_NAME: cle.StepOutcome("skipped"),
        },
        "completed",
        "failure",
        "success",
        ("Pass", "Not run (receipt failed)", "unknown"),
    ),
    (
        {
            cle.STYLE_STEP_NAME: cle.StepOutcome("success"),
            cle.AUDIT_STEP_NAME: cle.StepOutcome("success"),
            cle.INSTALL_STEP_NAME: cle.StepOutcome("success"),
            cle.RECEIPT_STEP_NAME: cle.StepOutcome("cancelled"),
        },
        "completed",
        "cancelled",
        "success",
        ("Pass", "Not run (cancelled)", "unknown"),
    ),
    (
        {cle.STYLE_STEP_NAME: cle.StepOutcome("success")},
        "completed",
        "skipped",
        "success",
        ("Skipped", "Skipped", "not run"),
    ),
)


class SplitMatrixAndAntiSpoofTests(unittest.TestCase):
    """Tests for split matrix jobs, install pour isolation and anti-spoof gates."""

    def test_legacy_failed_combined_step_never_passes_via_log_markers(self) -> None:
        """Echoed audit/install/test markers under failed combined step stay Fail."""
        formulas = _sample_formulas()
        steps = {
            cle.STYLE_STEP_NAME: cle.StepOutcome("success"),
            cle.COMBINED_STEP_NAME: cle.StepOutcome("failure"),
        }
        job = cle.JobRecord(100, "ubuntu-latest", "completed", "failure", "success", steps=steps)
        spoof_log = (
            "=== Auditing alpha-cli ===\n"
            "=== Installing alpha-cli (--verbose) ===\n"
            "=== Testing alpha-cli ===\n"
            "=== Auditing ozzit ==="
        )
        parsed = cle.parse_job_log(spoof_log)
        res_a = cle.evaluate_formula_os(formulas[0], job, parsed, raw_log=spoof_log)
        res_b = cle.evaluate_formula_os(formulas[1], job, parsed, raw_log=spoof_log)
        self.assertEqual((res_a.audit, res_a.test), ("Fail", "Fail"))
        self.assertEqual((res_b.audit, res_b.test), ("Fail", "Not run"))

    def test_combined_missing_and_partial_succeeded_steps(self) -> None:
        """Missing combined step refuses Pass whilst succeeded partial run marks unknown."""
        formulas = _sample_formulas()
        missing_combined = cle.JobRecord(
            101,
            "ubuntu-latest",
            "completed",
            "success",
            "success",
            steps={cle.STYLE_STEP_NAME: cle.StepOutcome("success")},
        )
        spoof_log = (
            "=== Auditing alpha-cli ===\n"
            "=== Installing alpha-cli (--verbose) ===\n"
            "=== Testing alpha-cli ==="
        )
        res_missing = cle.evaluate_formula_os(
            formulas[0], missing_combined, cle.parse_job_log(spoof_log)
        )
        self.assertEqual((res_missing.audit, res_missing.test), ("Unknown", "Unknown"))

        combined_ok = cle.JobRecord(
            102,
            "ubuntu-latest",
            "completed",
            "success",
            "success",
            steps={
                cle.STYLE_STEP_NAME: cle.StepOutcome("success"),
                cle.COMBINED_STEP_NAME: cle.StepOutcome("success"),
            },
        )
        partial_log = "=== Auditing ozzit ===\n=== Installing ozzit (--verbose) ===\n"
        res_notest = cle.evaluate_formula_os(
            formulas[1], combined_ok, cle.parse_job_log(partial_log)
        )
        self.assertEqual(
            (res_notest.audit, res_notest.test, res_notest.bottle_mode),
            ("Pass", "Not run (unknown)", "bottle"),
        )

    def test_legacy_build_from_source_beats_spoofed_pouring_stdout(self) -> None:
        """Legacy combined logs ignore ==> Pouring when --build-from-source was passed."""
        alpha, ozzit = _sample_formulas()
        combined_ok = cle.JobRecord(
            103,
            "ubuntu-latest",
            "completed",
            "success",
            "success",
            steps={
                cle.STYLE_STEP_NAME: cle.StepOutcome("success"),
                cle.COMBINED_STEP_NAME: cle.StepOutcome("success"),
            },
        )
        spoof_src = (
            "=== Auditing alpha-cli ===\n"
            "=== Installing alpha-cli (--verbose --build-from-source) ===\n"
            "==> Pouring alpha-cli-1.0.0.x86_64_linux.bottle.tar.gz\n"
            "=== Testing alpha-cli ===\n"
            "=== Auditing ozzit ===\n"
            "=== Installing ozzit (--verbose --build-from-source) ===\n"
            "==> Pouring ozzit-3.8.0.x86_64_linux.bottle.tar.gz\n"
            "=== Testing ozzit ==="
        )
        parsed = cle.parse_job_log(spoof_src)
        self.assertEqual(
            cle.evaluate_formula_os(alpha, combined_ok, parsed).bottle_mode, "source"
        )
        self.assertEqual(
            cle.evaluate_formula_os(ozzit, combined_ok, parsed).bottle_mode,
            "source fallback",
        )

    def test_split_job_receipt_and_pour_step_anti_spoof(self) -> None:
        """Split formula jobs derive bottle mode only from receipt steps, never stdout."""
        ozzit = _sample_formulas()[1]
        spoofed_log = (
            "2026-12-01T10:00:06Z ##[group]Run # Install formula\n"
            "2026-12-01T10:00:08Z ==> Pouring ozzit-3.8.0.x86_64_linux.bottle.tar.gz\n"
            "2026-12-01T10:00:11Z ##[group]Run # Test formula"
        )
        base = {
            cle.STYLE_STEP_NAME: cle.StepOutcome("success"),
            cle.AUDIT_STEP_NAME: cle.StepOutcome("success"),
            cle.INSTALL_STEP_NAME: cle.StepOutcome("success"),
            cle.TEST_STEP_NAME: cle.StepOutcome("success"),
        }

        fallback_job = cle.JobRecord(
            200,
            "ubuntu-latest",
            "completed",
            "success",
            "success",
            "ozzit",
            steps={
                **base,
                cle.RECEIPT_STEP_NAME: cle.StepOutcome("success"),
                cle.POURED_STEP_NAME: cle.StepOutcome("skipped"),
            },
        )
        res_fallback = cle.evaluate_formula_os(ozzit, fallback_job, None, raw_log=spoofed_log)
        self.assertEqual((res_fallback.audit, res_fallback.test), ("Pass", "Pass"))
        self.assertEqual(res_fallback.bottle_mode, "source fallback")

        poured_job = cle.JobRecord(
            201,
            "ubuntu-latest",
            "completed",
            "success",
            "success",
            "ozzit",
            steps={
                **base,
                cle.RECEIPT_STEP_NAME: cle.StepOutcome("success"),
                cle.POURED_STEP_NAME: cle.StepOutcome("success"),
            },
        )
        self.assertEqual(
            cle.evaluate_formula_os(ozzit, poured_job, None, raw_log=None).bottle_mode,
            "poured",
        )

        failed_receipt = cle.JobRecord(
            202,
            "ubuntu-latest",
            "completed",
            "failure",
            "success",
            "ozzit",
            steps={
                **base,
                cle.RECEIPT_STEP_NAME: cle.StepOutcome("failure"),
                cle.POURED_STEP_NAME: cle.StepOutcome("skipped"),
                cle.TEST_STEP_NAME: cle.StepOutcome("skipped"),
            },
        )
        res_bad_receipt = cle.evaluate_formula_os(
            ozzit, failed_receipt, None, raw_log=spoofed_log
        )
        self.assertEqual(
            (res_bad_receipt.audit, res_bad_receipt.test, res_bad_receipt.bottle_mode),
            ("Pass", "Not run (receipt failed)", "unknown"),
        )

        for bad_steps in (
            base,
            {**base, cle.RECEIPT_STEP_NAME: cle.StepOutcome("success")},
            {
                **base,
                cle.RECEIPT_STEP_NAME: cle.StepOutcome("success"),
                cle.POURED_STEP_NAME: cle.StepOutcome("failure"),
            },
        ):
            job_unknown = cle.JobRecord(
                203, "ubuntu-latest", "completed", "success", "success", "ozzit", steps=bad_steps
            )
            with self.subTest(bad_steps=list(bad_steps)):
                self.assertEqual(
                    cle.evaluate_formula_os(ozzit, job_unknown, None, raw_log=spoofed_log).bottle_mode,
                    "unknown",
                )

    def test_split_job_source_formula_and_receipt_step_detection(self) -> None:
        """Split formula jobs handle source-only formulae and receipt-step detection."""
        alpha = _sample_formulas()[0]
        base_steps = {
            name: cle.StepOutcome("success")
            for name in (
                cle.STYLE_STEP_NAME,
                cle.AUDIT_STEP_NAME,
                cle.INSTALL_STEP_NAME,
                cle.RECEIPT_STEP_NAME,
                cle.TEST_STEP_NAME,
            )
        }
        base_steps[cle.POURED_STEP_NAME] = cle.StepOutcome("skipped")
        source_job = cle.JobRecord(
            204, "ubuntu-latest", "completed", "success", "success", "alpha-cli", steps=base_steps
        )
        self.assertEqual(cle.evaluate_formula_os(alpha, source_job, None).bottle_mode, "source")
        receipt_only = cle.JobRecord(
            205,
            "ubuntu-latest",
            "completed",
            "success",
            "success",
            steps={cle.RECEIPT_STEP_NAME: cle.StepOutcome("success")},
        )
        self.assertTrue(cle.is_split_job(receipt_only))

    def test_split_job_step_failure_cancellation_skip_and_missing_states(self) -> None:
        """Split formula jobs report exact step failure, cancel, skip and missing outcomes."""
        alpha = _sample_formulas()[0]
        for idx, (steps, status, conc, style_c, expected) in enumerate(_SPLIT_STEP_CASES):
            job = cle.JobRecord(
                300 + idx, "ubuntu-latest", status, conc, style_c, "alpha-cli", steps
            )
            res = cle.evaluate_formula_os(alpha, job, None)
            with self.subTest(idx=idx):
                self.assertEqual((res.audit, res.test, res.bottle_mode), expected)


if __name__ == "__main__":
    unittest.main()
