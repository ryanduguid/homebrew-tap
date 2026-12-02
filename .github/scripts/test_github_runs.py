"""Unit tests for .github/scripts/github_runs.py."""

from __future__ import annotations

import json
import pathlib
import tempfile
import unittest

import github_runs as gr


def make_run_payload(**overrides: object) -> dict[str, object]:
    """Build a realistic GitHub Actions workflow run dictionary."""
    base: dict[str, object] = {
        "id": 46616423566,
        "run_attempt": 1,
        "run_number": 37,
        "name": "Test Homebrew formulae",
        "path": ".github/workflows/ci.yml",
        "head_branch": "main",
        "head_sha": "da2d4a6d02b04b73bf559773b6724df338627c0b",
        "head_repository": {"full_name": "ryanduguid/homebrew-tap"},
        "event": "schedule",
        "status": "completed",
        "conclusion": "success",
        "created_at": "2026-12-01T09:26:14Z",
        "html_url": "https://github.com/ryanduguid/homebrew-tap/actions/runs/46616423566",
    }
    base.update(overrides)
    return base


def make_job(
    job_id: int,
    os_key: str,
    status: str = "completed",
    conclusion: str | None = "success",
    style_conclusion: str | None = "success",
    formula_name: str | None = None,
    extra_steps: list[dict[str, object]] | None = None,
) -> dict[str, object]:
    """Build a realistic GitHub Actions job dictionary."""
    steps: list[dict[str, object]] = []
    if style_conclusion is not None:
        steps.append({"name": "Check formula style", "conclusion": style_conclusion})
    if extra_steps is not None:
        steps.extend(extra_steps)
    elif formula_name is None and conclusion is not None:
        steps.append(
            {
                "name": "Audit, install and test changed or all formulae",
                "conclusion": conclusion,
            }
        )
    name = (
        f"test-formulae ({os_key}, {formula_name})"
        if formula_name is not None
        else f"test-formulae ({os_key})"
    )
    return {
        "id": job_id,
        "run_id": 46616423566,
        "run_attempt": 1,
        "name": name,
        "status": status,
        "conclusion": conclusion,
        "labels": [os_key],
        "steps": steps,
    }


class FakeHttpsResponse:
    """Minimal fake HTTPResponse object for mocked HTTPSConnection."""

    def __init__(
        self,
        status: int,
        body: bytes,
        location: str | None = None,
        headers: dict[str, str] | None = None,
    ) -> None:
        self.status = status
        self._body = body
        self._headers = dict(headers or {})
        if location is not None:
            self._headers["Location"] = location

    def read(self, amt: int | None = None) -> bytes:
        """Return buffered response bytes up to optional limit."""
        return self._body[:amt]

    def getheaders(self) -> list[tuple[str, str]]:
        """Return response headers as name/value pairs."""
        return list(self._headers.items())


class FakeHttpsConnectionFactory:
    """Callable factory simulating sequential HTTPSConnection calls."""

    def __init__(
        self, routes: dict[tuple[str, str], list[FakeHttpsResponse]]
    ) -> None:
        self.routes = {key: list(val) for key, val in routes.items()}
        self.recorded: list[tuple[str, str, dict[str, str]]] = []
        self.pinned_ips: list[tuple[str, str]] = []

    def __call__(
        self, host: str, pinned_ip: str = "", port: int = 443, timeout: int = 30
    ) -> object:
        factory = self
        del port, timeout
        self.pinned_ips.append((host, pinned_ip))

        class _Conn:
            def __init__(self) -> None:
                self._next = FakeHttpsResponse(0, b"")

            def request(
                self,
                method: str,
                path: str,
                headers: dict[str, str] | None = None,
            ) -> None:
                """Record request and stage mocked response."""
                del method
                factory.recorded.append((host, path, dict(headers or {})))
                self._next = factory.routes[(host, path)].pop(0)

            def getresponse(self) -> FakeHttpsResponse:
                """Return staged response."""
                return self._next

            def close(self) -> None:
                """Close mocked connection."""
                return

        return _Conn()


class RunAndJobsTests(unittest.TestCase):
    """Tests for workflow run parsing, job validation and offline loading."""

    def test_run_info_normalization_and_validation(self) -> None:
        """Run timestamps normalize to UTC Z, fallback and reject invalid fields."""
        run = gr.parse_run_info(
            make_run_payload(created_at="2026-12-01T20:26:14+11:00")
        )
        self.assertEqual(run.created_at, "2026-12-01T09:26:14Z")

        fallback = gr.parse_run_info(
            make_run_payload(created_at=None, run_started_at="2026-12-01T09:26:14Z")
        )
        self.assertEqual(fallback.created_at, "2026-12-01T09:26:14Z")

        for override in [
            {"id": "bad"},
            {"id": True},
            {"run_attempt": 0},
            {"run_attempt": True},
            {"run_number": -1},
            {"run_number": False},
            {"created_at": ""},
            {"created_at": "2026-12-01T09:26:14"},
        ]:
            with self.assertRaises(ValueError):
                gr.parse_run_info(make_run_payload(**override))

    def test_jobs_binding_and_validation(self) -> None:
        """Jobs bind strictly to run_id and run_attempt and resolve OS fallback."""
        run = gr.parse_run_info(make_run_payload())
        ubuntu_job = make_job(1, "ubuntu-latest")
        ubuntu_job.pop("run_attempt")
        ubuntu_job["steps"] = [
            {"name": "Checkout", "conclusion": "success"},
            {"name": "Check formula style", "conclusion": "success"},
        ]
        macos_job = make_job(2, "macos-latest")
        macos_job["labels"] = None
        macos_job["steps"] = [{"name": "Checkout", "conclusion": "success"}]
        payload = {
            "jobs": [
                {"id": 999, "run_id": run.run_id, "name": "unrelated", "labels": []},
                ubuntu_job,
                macos_job,
            ]
        }
        jobs = gr.parse_jobs(payload, run)
        self.assertEqual(
            set(jobs), {("ubuntu-latest", None), ("macos-latest", None)}
        )
        self.assertEqual(jobs[("ubuntu-latest", None)].style_conclusion, "success")
        self.assertIsNone(jobs[("macos-latest", None)].style_conclusion)

        no_steps_job = make_job(3, "ubuntu-latest")
        no_steps_job["steps"] = None
        no_steps_parsed = gr.parse_jobs({"jobs": [no_steps_job]}, run)
        self.assertIsNone(no_steps_parsed[("ubuntu-latest", None)].style_conclusion)

    def test_split_matrix_jobs_and_aggregator_skip(self) -> None:
        """Split formula jobs parse cleanly whilst aggregators and mismatched labels skip."""
        run = gr.parse_run_info(make_run_payload())
        agg = make_job(
            10,
            "ubuntu-latest",
            extra_steps=[{"name": "Verify OS formula matrix", "conclusion": "success"}],
        )
        wrong_label = make_job(12, "ubuntu-latest")
        wrong_label["labels"] = ["macos-latest"]
        split = make_job(
            11,
            "ubuntu-latest",
            formula_name="ozzit",
            extra_steps=[
                {"name": "Audit formula", "conclusion": "success"},
                "ignored-non-dict",  # type: ignore[list-item]
                {"name": "", "conclusion": "success"},
                {
                    "name": "Install formula",
                    "conclusion": "success",
                    "started_at": "2026-12-01T09:26:20Z",
                },
                {"name": "Test formula", "conclusion": "success"},
            ],
        )
        jobs = gr.parse_jobs({"jobs": [agg, wrong_label, split]}, run)
        self.assertEqual(list(jobs), [("ubuntu-latest", "ozzit")])
        self.assertEqual(
            jobs[("ubuntu-latest", "ozzit")].steps["Test formula"].conclusion, "success"
        )

    def test_provenance_validation_rejects_mismatches(self) -> None:
        """validate_run_provenance rejects wrong workflow, event, branch, repo or URL."""
        run = gr.parse_run_info(make_run_payload())
        gr.validate_run_provenance(
            run, "ryanduguid/homebrew-tap", "main", expected_run_id=46616423566
        )
        for field, value in [
            ("id", 99999),
            ("name", "Wrong workflow"),
            ("path", ".github/workflows/evil.yml"),
            ("event", "pull_request"),
            ("head_branch", "evil"),
            ("head_sha", "not-a-sha"),
            ("head_sha", "A" * 40),
            ("head_repository", {"full_name": "attacker/homebrew-tap"}),
            ("html_url", "https://github.com/attacker/homebrew-tap/actions/runs/46616423566"),
        ]:
            bad_run = gr.parse_run_info(make_run_payload(**{field: value}))
            with self.subTest(field=field), self.assertRaises(ValueError):
                gr.validate_run_provenance(
                    bad_run, "ryanduguid/homebrew-tap", "main", expected_run_id=46616423566
                )

    def test_invalid_jobs_payloads_raise(self) -> None:
        """Mismatched run/attempt, duplicate OS, booleans and bad types raise errors."""
        run = gr.parse_run_info(make_run_payload())
        for bad in [{"jobs": "not-a-list"}, {"jobs": ["not-a-dict"]}]:
            with self.assertRaises(TypeError):
                gr.parse_jobs(bad, run)

        wrong_run = make_job(1, "ubuntu-latest")
        wrong_run["run_id"] = 123
        wrong_attempt = make_job(1, "ubuntu-latest")
        wrong_attempt["run_attempt"] = 2
        for bad in [
            {"jobs": [wrong_run]},
            {"jobs": [wrong_attempt]},
            {"jobs": [make_job(1, "ubuntu-latest"), make_job(2, "ubuntu-latest")]},
            {"jobs": [make_job(0, "ubuntu-latest")]},
            {"jobs": [make_job(True, "ubuntu-latest")]},
        ]:
            with self.assertRaises(ValueError):
                gr.parse_jobs(bad, run)

    def test_load_offline_bundle(self) -> None:
        """Offline loader reads run/jobs JSON and handles absent/missing logs."""
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            run_json = root / "run.json"
            jobs_json = root / "jobs.json"
            logs_dir = root / "logs"
            logs_dir.mkdir()
            run_json.write_text(json.dumps(make_run_payload()), encoding="utf-8")
            jobs_json.write_text(
                json.dumps({"jobs": [make_job(10, "ubuntu-latest")]}),
                encoding="utf-8",
            )
            _, _, no_dir_logs = gr.load_offline_bundle(run_json, jobs_json, None)
            self.assertIsNone(no_dir_logs[("ubuntu-latest", None)])
            _, _, missing_file_logs = gr.load_offline_bundle(
                run_json, jobs_json, logs_dir
            )
            self.assertIsNone(missing_file_logs[("ubuntu-latest", None)])
            (logs_dir / "10.log").write_text("ok\n", encoding="utf-8")
            _, _, present_logs = gr.load_offline_bundle(run_json, jobs_json, logs_dir)
            self.assertEqual(present_logs[("ubuntu-latest", None)], "ok\n")


if __name__ == "__main__":
    unittest.main()
