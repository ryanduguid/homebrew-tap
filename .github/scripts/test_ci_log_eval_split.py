"""Split matrix, install receipt anti-spoof and legacy precedence tests."""

from __future__ import annotations

import unittest

import ci_log_eval as cle
from test_ci_log_eval import _sample_formulas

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
        ("Pass", "Fail", "unknown"),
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
        ("Pass", "Unknown", "unknown"),
    ),
    (
        {
            cle.STYLE_STEP_NAME: cle.StepOutcome("success"),
            cle.AUDIT_STEP_NAME: cle.StepOutcome("success"),
            cle.INSTALL_STEP_NAME: cle.StepOutcome("success"),
            cle.RECEIPT_STEP_NAME: cle.StepOutcome("success"),
            cle.POURED_STEP_NAME: cle.StepOutcome("skipped"),
            cle.SOURCE_STEP_NAME: cle.StepOutcome("success"),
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

_SPOOFED_POUR_LOG = (
    "2026-12-01T10:00:06Z ##[group]Run # Install formula\n"
    "2026-12-01T10:00:08Z ==> Pouring ozzit-3.8.0.x86_64_linux.bottle.tar.gz\n"
    "2026-12-01T10:00:11Z ##[group]Run # Test formula"
)


def _split_job(
    steps: dict[str, cle.StepOutcome],
    formula_name: str | None = "ozzit",
    conclusion: str = "success",
) -> cle.JobRecord:
    """Build a split-matrix JobRecord with explicit step outcomes."""
    return cle.JobRecord(
        200, "ubuntu-latest", "completed", conclusion, "success", formula_name, steps=steps
    )


def _split_base_steps() -> dict[str, cle.StepOutcome]:
    """Return baseline passed style/audit/install/test steps for split jobs."""
    return {
        cle.STYLE_STEP_NAME: cle.StepOutcome("success"),
        cle.AUDIT_STEP_NAME: cle.StepOutcome("success"),
        cle.INSTALL_STEP_NAME: cle.StepOutcome("success"),
        cle.TEST_STEP_NAME: cle.StepOutcome("success"),
    }


class SplitMatrixAndAntiSpoofTests(unittest.TestCase):
    """Tests for split matrix jobs, receipt anti-spoof gates and legacy fallbacks."""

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
            ("Pass", "Not run (unknown)", "unverified"),
        )

    def test_legacy_combined_downgrades_bottled_and_ignores_spoofed_markers(self) -> None:
        """Legacy combined logs mark bottled formulae unverified even on forged markers."""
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
            "=== Installing ozzit (--verbose) ===\n"
            "==> Pouring ozzit-3.8.0.x86_64_linux.bottle.tar.gz\n"
            "=== Testing ozzit ==="
        )
        parsed = cle.parse_job_log(spoof_src)
        self.assertEqual(
            cle.evaluate_formula_os(alpha, combined_ok, parsed).bottle_mode, "source"
        )
        self.assertEqual(
            cle.evaluate_formula_os(ozzit, combined_ok, parsed).bottle_mode,
            "unverified",
        )

    def test_split_job_receipt_and_pour_steps_ignore_stdout(self) -> None:
        """Split formula jobs derive bottle mode from receipt steps and ignore stdout."""
        ozzit = _sample_formulas()[1]
        base = _split_base_steps()
        fallback_job = _split_job(
            {
                **base,
                cle.RECEIPT_STEP_NAME: cle.StepOutcome("success"),
                cle.POURED_STEP_NAME: cle.StepOutcome("skipped"),
                cle.SOURCE_STEP_NAME: cle.StepOutcome("success"),
            }
        )
        res_fallback = cle.evaluate_formula_os(
            ozzit, fallback_job, None, raw_log=_SPOOFED_POUR_LOG
        )
        self.assertEqual((res_fallback.audit, res_fallback.test), ("Pass", "Pass"))
        self.assertEqual(res_fallback.bottle_mode, "source fallback")

        poured_job = _split_job(
            {
                **base,
                cle.RECEIPT_STEP_NAME: cle.StepOutcome("success"),
                cle.POURED_STEP_NAME: cle.StepOutcome("success"),
                cle.SOURCE_STEP_NAME: cle.StepOutcome("skipped"),
            }
        )
        self.assertEqual(
            cle.evaluate_formula_os(ozzit, poured_job, None, raw_log=None).bottle_mode,
            "poured",
        )

    def test_split_job_failed_receipt_fails_closed(self) -> None:
        """Failed receipt step marks bottle unknown and skips Test cleanly."""
        ozzit = _sample_formulas()[1]
        base = _split_base_steps()
        failed_receipt = _split_job(
            {
                **base,
                cle.RECEIPT_STEP_NAME: cle.StepOutcome("failure"),
                cle.POURED_STEP_NAME: cle.StepOutcome("skipped"),
                cle.SOURCE_STEP_NAME: cle.StepOutcome("skipped"),
                cle.TEST_STEP_NAME: cle.StepOutcome("skipped"),
            },
            conclusion="failure",
        )
        res = cle.evaluate_formula_os(ozzit, failed_receipt, None, raw_log=_SPOOFED_POUR_LOG)
        self.assertEqual((res.audit, res.test, res.bottle_mode), ("Pass", "Not run (receipt failed)", "unknown"))

    def test_split_job_missing_cancelled_or_ambiguous_pour_steps_return_unknown(self) -> None:
        """Missing, cancelled-skip or contradictory receipt/pour/source steps stay unknown."""
        ozzit = _sample_formulas()[1]
        base = _split_base_steps()
        for bad_steps in (
            base,
            {**base, cle.RECEIPT_STEP_NAME: cle.StepOutcome("success")},
            {
                **base,
                cle.RECEIPT_STEP_NAME: cle.StepOutcome("success"),
                cle.POURED_STEP_NAME: cle.StepOutcome("skipped"),
                cle.SOURCE_STEP_NAME: cle.StepOutcome("skipped"),
            },
            {
                **base,
                cle.RECEIPT_STEP_NAME: cle.StepOutcome("success"),
                cle.POURED_STEP_NAME: cle.StepOutcome("success"),
                cle.SOURCE_STEP_NAME: cle.StepOutcome("success"),
            },
            {
                **base,
                cle.RECEIPT_STEP_NAME: cle.StepOutcome("success"),
                cle.POURED_STEP_NAME: cle.StepOutcome("failure"),
                cle.SOURCE_STEP_NAME: cle.StepOutcome("skipped"),
            },
            {
                **base,
                cle.RECEIPT_STEP_NAME: cle.StepOutcome("success"),
                cle.POURED_STEP_NAME: cle.StepOutcome("skipped"),
                cle.SOURCE_STEP_NAME: cle.StepOutcome("cancelled"),
            },
        ):
            with self.subTest(bad_steps=list(bad_steps)):
                res = cle.evaluate_formula_os(
                    ozzit, _split_job(bad_steps), None, raw_log=_SPOOFED_POUR_LOG
                )
                self.assertEqual(res.bottle_mode, "unknown")

    def test_split_job_source_formula_and_step_detection(self) -> None:
        """Split source-only formulae require Note built from source and fail closed."""
        alpha = _sample_formulas()[0]
        base_steps = {
            name: cle.StepOutcome("success")
            for name in (
                cle.STYLE_STEP_NAME,
                cle.AUDIT_STEP_NAME,
                cle.INSTALL_STEP_NAME,
                cle.RECEIPT_STEP_NAME,
                cle.SOURCE_STEP_NAME,
                cle.TEST_STEP_NAME,
            )
        }
        base_steps[cle.POURED_STEP_NAME] = cle.StepOutcome("skipped")
        self.assertEqual(
            cle.evaluate_formula_os(alpha, _split_job(base_steps, "alpha-cli"), None).bottle_mode,
            "source",
        )
        poured_src = {**base_steps, cle.POURED_STEP_NAME: cle.StepOutcome("success"), cle.SOURCE_STEP_NAME: cle.StepOutcome("skipped")}
        self.assertEqual(
            cle.evaluate_formula_os(alpha, _split_job(poured_src, "alpha-cli"), None).bottle_mode,
            "unknown",
        )
        cancelled_src = {**base_steps, cle.SOURCE_STEP_NAME: cle.StepOutcome("skipped")}
        self.assertEqual(
            cle.evaluate_formula_os(alpha, _split_job(cancelled_src, "alpha-cli"), None).bottle_mode,
            "unknown",
        )
        self.assertTrue(
            cle.is_split_job(_split_job({cle.RECEIPT_STEP_NAME: cle.StepOutcome("success")}, None))
        )
        self.assertTrue(
            cle.is_split_job(_split_job({cle.SOURCE_STEP_NAME: cle.StepOutcome("success")}, None))
        )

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
