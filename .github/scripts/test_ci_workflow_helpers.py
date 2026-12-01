"""Unit tests for .github/scripts/ci_workflow_helpers.py."""

from __future__ import annotations

import contextlib
import io
import json
import pathlib
import runpy
import sys
import tempfile
import unittest
from unittest import mock

import ci_workflow_helpers as cwh

SCRIPT_DIR = pathlib.Path(__file__).resolve().parent


def _write_receipt_tree(
    root: pathlib.Path,
    formula: str = "ozzit",
    version: str = "3.8.0",
    dir_version: str | None = None,
    poured: object = True,
    source: object | None = None,
) -> tuple[pathlib.Path, pathlib.Path]:
    """Create a synthetic Cellar + Formula tree and return (cellar, formula_file)."""
    cellar = root / "Cellar"
    ver_dir = cellar / formula / (dir_version or version)
    ver_dir.mkdir(parents=True)
    receipt_src = (
        {
            "tap": "ryanduguid/tap",
            "path": f"/home/tap/Formula/{formula}.rb",
            "versions": {"stable": version},
        }
        if source is None
        else source
    )
    payload = {"poured_from_bottle": poured, "source": receipt_src}
    (ver_dir / "INSTALL_RECEIPT.json").write_text(json.dumps(payload), encoding="utf-8")
    fdir = root / "Formula"
    fdir.mkdir(exist_ok=True)
    ffile = fdir / f"{formula}.rb"
    ffile.write_text(
        f'class Demo < Formula\n  url "https://example.com/{formula}-{version}.tar.gz"\nend\n',
        encoding="utf-8",
    )
    return cellar, ffile


class WorkflowHelperTests(unittest.TestCase):
    """Tests for Cellar receipt identity verification and matrix selection."""

    def test_verify_receipt_valid_and_cli_outputs(self) -> None:
        """Valid poured, revision-suffixed source and Windows-path receipts succeed."""
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            cellar, ffile = _write_receipt_tree(root, dir_version="3.8.0_1", poured=True)
            out_file = root / "github_output"
            code = cwh.main(
                [
                    "verify-receipt",
                    "--cellar", str(cellar),
                    "--formula", "ozzit",
                    "--formula-file", str(ffile),
                    "--github-output", str(out_file),
                ]
            )
            self.assertEqual(code, 0)
            self.assertEqual(out_file.read_text(encoding="utf-8"), "poured=true\n")

            cellar2, ffile2 = _write_receipt_tree(
                root / "src",
                formula="alpha",
                version="1.0.0",
                poured=False,
                source={
                    "tap": "ryanduguid/tap",
                    "path": "C:\\tap\\Formula\\alpha.rb",
                    "versions": {"stable": "1.0.0"},
                },
            )
            out2 = root / "github_output_2"
            cwh.main(
                [
                    "verify-receipt",
                    "--cellar", str(cellar2),
                    "--formula", "alpha",
                    "--formula-file", str(ffile2),
                    "--github-output", str(out2),
                ]
            )
            self.assertEqual(out2.read_text(encoding="utf-8"), "poured=false\n")

    def test_verify_receipt_rejects_symlinks(self) -> None:
        """Symlinks at Cellar, formula, version or receipt level fail closed."""
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            cellar, _ = _write_receipt_tree(root)

            sym_cellar = root / "CellarLink"
            sym_cellar.symlink_to(cellar, target_is_directory=True)
            with self.assertRaises(ValueError):
                cwh.verify_install_receipt(sym_cellar, "ozzit", "3.8.0")

            sym_fdir_cellar = root / "CellarFLink"
            sym_fdir_cellar.mkdir()
            (sym_fdir_cellar / "ozzit").symlink_to(cellar / "ozzit", target_is_directory=True)
            with self.assertRaises(ValueError):
                cwh.verify_install_receipt(sym_fdir_cellar, "ozzit", "3.8.0")

            sym_ver_cellar = root / "CellarVerLink"
            (sym_ver_cellar / "ozzit").mkdir(parents=True)
            (sym_ver_cellar / "other" / "1.0.0").mkdir(parents=True)
            (sym_ver_cellar / "other" / "1.0.0" / "INSTALL_RECEIPT.json").write_text(
                '{"poured_from_bottle": true}', encoding="utf-8"
            )
            (sym_ver_cellar / "ozzit" / "3.8.0").symlink_to(
                sym_ver_cellar / "other" / "1.0.0", target_is_directory=True
            )
            with self.assertRaises(ValueError):
                cwh.verify_install_receipt(sym_ver_cellar, "ozzit", "3.8.0")

            sym_rcpt = root / "SymRcpt"
            c_sym, _ = _write_receipt_tree(sym_rcpt)
            rcpt_file = c_sym / "ozzit" / "3.8.0" / "INSTALL_RECEIPT.json"
            other_json = sym_rcpt / "other.json"
            other_json.write_text(rcpt_file.read_text(encoding="utf-8"), encoding="utf-8")
            rcpt_file.unlink()
            rcpt_file.symlink_to(other_json)
            with self.assertRaises(ValueError):
                cwh.verify_install_receipt(c_sym, "ozzit", "3.8.0")

    def test_verify_receipt_rejects_missing_and_mismatched_kegs(self) -> None:
        """Missing dirs, empty formula dirs, wrong versions and CLI formula mismatches fail."""
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            cellar, ffile = _write_receipt_tree(root)
            with self.assertRaises(ValueError):
                cwh.verify_install_receipt(root / "MissingCellar", "ozzit", "3.8.0")

            empty_cellar = root / "EmptyCellar"
            (empty_cellar / "ozzit").mkdir(parents=True)
            with self.assertRaises(ValueError):
                cwh.verify_install_receipt(empty_cellar, "ozzit", "3.8.0")

            bad_ver = root / "BadVerCellar"
            (bad_ver / "ozzit" / "3.7.0").mkdir(parents=True)
            with self.assertRaises(ValueError):
                cwh.verify_install_receipt(bad_ver, "ozzit", "3.8.0")

            with self.assertRaises(ValueError):
                cwh.main(
                    [
                        "verify-receipt",
                        "--cellar", str(cellar),
                        "--formula", "wrong-name",
                        "--formula-file", str(ffile),
                        "--github-output", str(root / "unused"),
                    ]
                )

    def test_verify_receipt_rejects_corrupt_json_and_source_claims(self) -> None:
        """Non-dict JSON, non-bool poured flag and mismatched source metadata fail."""
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            bad_json_c, _ = _write_receipt_tree(root / "listjson")
            (bad_json_c / "ozzit" / "3.8.0" / "INSTALL_RECEIPT.json").write_text(
                "[]", encoding="utf-8"
            )
            with self.assertRaises(TypeError):
                cwh.verify_install_receipt(bad_json_c, "ozzit", "3.8.0")
            c_bad_poured, _ = _write_receipt_tree(root / "bad_poured", poured="yes", source=None)
            with self.assertRaises(TypeError):
                cwh.verify_install_receipt(c_bad_poured, "ozzit", "3.8.0")

            for idx, (poured, src) in enumerate(
                [
                    (True, "not-a-dict"),
                    (True, {"tap": "homebrew/core", "path": "/x/ozzit.rb", "versions": {"stable": "3.8.0"}}),
                    (True, {"tap": "ryanduguid/tap", "path": 123, "versions": {"stable": "3.8.0"}}),
                    (True, {"tap": "ryanduguid/tap", "path": "/x/other.rb", "versions": {"stable": "3.8.0"}}),
                    (True, {"tap": "ryanduguid/tap", "path": "/x/ozzit.rb", "versions": None}),
                    (True, {"tap": "ryanduguid/tap", "path": "/x/ozzit.rb", "versions": {"stable": "3.9.0"}}),
                ]
            ):
                c_case, _ = _write_receipt_tree(root / f"c{idx}", poured=poured, source=src)
                with self.subTest(idx=idx), self.assertRaises(ValueError):
                    cwh.verify_install_receipt(c_case, "ozzit", "3.8.0")

    def test_select_formulae_handles_deletes_renames_cycles_and_cli(self) -> None:
        """Matrix selection traces deleted/renamed transitive dependents and writes outputs."""
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            fdir = root / "Formula"
            fdir.mkdir()
            (fdir / "ext-a.rb").write_text('depends_on "ryanduguid/tap/deleted-base"\ndepends_on "ext-b"\n', encoding="utf-8")
            (fdir / "ext-b.rb").write_text('depends_on "ext-a"\n', encoding="utf-8")
            (fdir / "consumer.rb").write_text('depends_on "old-name"\n', encoding="utf-8")
            (fdir / "new-name.rb").write_text('url "https://x/1.0.0.tar.gz"\n', encoding="utf-8")
            (fdir / "unrelated.rb").write_text('url "https://x/1.0.0.tar.gz"\n', encoding="utf-8")

            self.assertEqual(
                cwh.select_formulae_to_test(fdir, ["Formula/deleted-base.rb", "", "Formula/deleted-base.rb"], False),
                ["ext-a", "ext-b"],
            )
            self.assertEqual(
                cwh.select_formulae_to_test(fdir, ["Formula/old-name.rb", "Formula/new-name.rb"], False),
                ["consumer", "new-name"],
            )
            self.assertEqual(
                cwh.select_formulae_to_test(fdir, [], True),
                ["consumer", "ext-a", "ext-b", "new-name", "unrelated"],
            )

            changed = root / "changed.txt"
            changed.write_text("", encoding="utf-8")
            out_empty = root / "out_empty"
            self.assertEqual(
                cwh.main([
                    "select-matrix", "--formula-dir", str(fdir),
                    "--changed-paths-file", str(changed), "--ci-changed", "false",
                    "--github-output", str(out_empty),
                ]),
                0,
            )
            self.assertIn("has_work=false\n", out_empty.read_text(encoding="utf-8"))

            out_all = root / "out_all"
            cwh.main([
                "select-matrix", "--formula-dir", str(fdir),
                "--ci-changed", "true", "--github-output", str(out_all),
            ])
            text = out_all.read_text(encoding="utf-8")
            self.assertIn("has_work=true\n", text)
            self.assertIn('"formula": "consumer"', text)

    def test_module_main_guard(self) -> None:
        """Running ci_workflow_helpers as __main__ invokes CLI parser cleanly."""
        with mock.patch.object(sys, "argv", [str(SCRIPT_DIR / "ci_workflow_helpers.py"), "--help"]), contextlib.redirect_stdout(io.StringIO()):
            with self.assertRaises(SystemExit) as ctx:
                runpy.run_path(str(SCRIPT_DIR / "ci_workflow_helpers.py"), run_name="__main__")
            self.assertEqual(ctx.exception.code, 0)


if __name__ == "__main__":
    unittest.main()
