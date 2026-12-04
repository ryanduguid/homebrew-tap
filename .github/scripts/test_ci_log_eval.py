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
        """All 9 repository formulas parse cleanly in sorted order."""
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
                "tax-radar-au",
                "the-exchequer-tally",
            ],
        )
        for item in formulas:
            self.assertRegex(item.version, r"^\d+\.\d+\.\d+$")
            self.assertLessEqual(set(item.bottles), {"arm64_linux", "arm64_tahoe", "x86_64_linux"})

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
            (root / "bottled.rb").write_text(
                'class Bottled < Formula\n'
                '  url "https://example.com/tool-3.0.0.tar.gz"\n'
                '  bottle do\n    root_url "https://example.com/bottles"\n'
                f'    sha256 cellar: :any, x86_64_linux: "{"b" * 64}"\n  end\nend\n',
                encoding="utf-8",
            )
            loaded = cle.load_formulas(root)
        by_name = {item.name: item for item in loaded}
        self.assertEqual(by_name["bottled"].bottles, ("x86_64_linux",))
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
        self.assertTrue(parsed.events["ozzit"].install_started)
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


if __name__ == "__main__":
    unittest.main()
