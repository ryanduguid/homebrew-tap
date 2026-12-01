"""Unit tests for .github/scripts/github_runs.py."""

from __future__ import annotations

import json
import pathlib
import tempfile
import unittest
from unittest import mock

import github_runs as gr


def make_run_payload(**overrides: object) -> dict[str, object]:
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


def make_job(
    job_id: int,
    os_key: str,
    status: str = "completed",
    conclusion: str | None = "success",
    style_conclusion: str | None = "success",
) -> dict[str, object]:
    """Build a realistic GitHub Actions job dictionary."""
    steps = []
    if style_conclusion is not None:
        steps.append({"name": "Check formula style", "conclusion": style_conclusion})
    return {
        "id": job_id,
        "run_id": 46616423566,
        "run_attempt": 1,
        "name": f"test-formulae ({os_key})",
        "status": status,
        "conclusion": conclusion,
        "labels": [os_key],
        "steps": steps,
    }


class FakeHttpsResponse:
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


class FakeHttpsConnectionFactory:
    """Callable factory simulating sequential HTTPSConnection calls."""

    def __init__(
        self, routes: dict[tuple[str, str], list[FakeHttpsResponse]]
    ) -> None:
        self.routes = {key: list(val) for key, val in routes.items()}
        self.recorded: list[tuple[str, str, dict[str, str]]] = []

    def __call__(self, host: str, timeout: int = 30) -> object:
        factory = self
        del timeout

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


def _live_success_routes() -> dict[tuple[str, str], list[FakeHttpsResponse]]:
    """Build mocked GitHub API responses for a successful live fetch."""
    run_payload = make_run_payload()
    jobs_payload = {
        "jobs": [make_job(10, "ubuntu-latest"), make_job(11, "macos-latest")]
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
            FakeHttpsResponse(200, json.dumps({"workflow_runs": [run_payload]}).encode())
        ],
        ("api.github.com", jobs_path): [
            FakeHttpsResponse(200, json.dumps(jobs_payload).encode()),
            FakeHttpsResponse(200, json.dumps(jobs_payload).encode()),
        ],
        ("api.github.com", "/repos/ryanduguid/homebrew-tap/actions/jobs/10/logs"): [
            FakeHttpsResponse(302, b"", location="https://logs.example.invalid/job10?sig=1"),
            FakeHttpsResponse(404, b"missing"),
        ],
        ("logs.example.invalid", "/job10?sig=1"): [FakeHttpsResponse(200, log_bytes)],
        ("api.github.com", "/repos/ryanduguid/homebrew-tap/actions/jobs/11/logs"): [
            FakeHttpsResponse(410, b"expired"),
            FakeHttpsResponse(404, b"missing"),
        ],
        ("api.github.com", "/repos/ryanduguid/homebrew-tap/actions/runs/46616423566"): [
            FakeHttpsResponse(200, json.dumps(run_payload).encode())
        ],
    }


def _live_error_routes() -> dict[tuple[str, str], list[FakeHttpsResponse]]:
    """Build mocked GitHub API responses covering live fetch failure branches."""
    run_payload = make_run_payload()
    jobs_payload = {"jobs": [make_job(10, "ubuntu-latest")]}
    runs_path = (
        "/repos/ryanduguid/homebrew-tap/actions/workflows/ci.yml/runs"
        "?branch=main&status=completed&per_page=10"
    )
    run_path = "/repos/ryanduguid/homebrew-tap/actions/runs/46616423566"
    return {
        ("api.github.com", runs_path): [
            FakeHttpsResponse(500, b"err"),
            FakeHttpsResponse(200, b"[]"),
            FakeHttpsResponse(200, json.dumps({"workflow_runs": []}).encode()),
        ],
        ("api.github.com", run_path): [
            FakeHttpsResponse(200, json.dumps(run_payload).encode()) for _ in range(4)
        ],
        ("api.github.com", f"{run_path}/attempts/1/jobs?per_page=100"): [
            FakeHttpsResponse(200, json.dumps(jobs_payload).encode()) for _ in range(4)
        ],
        ("api.github.com", "/repos/ryanduguid/homebrew-tap/actions/jobs/10/logs"): [
            FakeHttpsResponse(403, b"forbidden"),
            FakeHttpsResponse(502, b"bad gateway"),
            FakeHttpsResponse(302, b"", location="http://insecure.example/x"),
            FakeHttpsResponse(302, b"", location="https://api.github.com/loop"),
        ],
        ("api.github.com", "/loop"): [
            FakeHttpsResponse(302, b"", location="https://api.github.com/loop")
            for _ in range(4)
        ],
    }


class RunAndJobsTests(unittest.TestCase):
    """Tests for workflow run parsing, job validation, offline load and HTTPS fetch."""

    def test_run_info_normalization_and_validation(self) -> None:
        """Run timestamps normalize to UTC Z and invalid fields are rejected."""
        run = gr.parse_run_info(
            make_run_payload(created_at="2026-12-01T20:26:14+11:00")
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
        self.assertEqual(set(jobs), {"ubuntu-latest", "macos-latest"})
        self.assertEqual(jobs["ubuntu-latest"].style_conclusion, "success")
        self.assertIsNone(jobs["macos-latest"].style_conclusion)

        no_steps_job = make_job(3, "ubuntu-latest")
        no_steps_job["steps"] = None
        no_steps_parsed = gr.parse_jobs({"jobs": [no_steps_job]}, run)
        self.assertIsNone(no_steps_parsed["ubuntu-latest"].style_conclusion)

    def test_invalid_jobs_payloads_raise(self) -> None:
        """Mismatched run/attempt, duplicate OS and bad types raise errors."""
        run = gr.parse_run_info(make_run_payload())
        for bad in [{"jobs": "not-a-list"}, {"jobs": ["not-a-dict"]}]:
            with self.assertRaises(TypeError):
                gr.parse_jobs(bad, run)

        wrong_run = make_job(1, "ubuntu-latest")
        wrong_run["run_id"] = 123
        wrong_attempt = make_job(1, "ubuntu-latest")
        wrong_attempt["run_attempt"] = 2
        bad_id = make_job(0, "ubuntu-latest")
        for bad in [
            {"jobs": [wrong_run]},
            {"jobs": [wrong_attempt]},
            {"jobs": [make_job(1, "ubuntu-latest"), make_job(2, "ubuntu-latest")]},
            {"jobs": [bad_id]},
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
            self.assertIsNone(no_dir_logs["ubuntu-latest"])
            _, _, missing_file_logs = gr.load_offline_bundle(
                run_json, jobs_json, logs_dir
            )
            self.assertIsNone(missing_file_logs["ubuntu-latest"])
            (logs_dir / "10.log").write_text("ok\n", encoding="utf-8")
            _, _, present_logs = gr.load_offline_bundle(run_json, jobs_json, logs_dir)
            self.assertEqual(present_logs["ubuntu-latest"], "ok\n")

    def test_live_github_fetch_with_mocked_https(self) -> None:
        """Live fetcher resolves runs, redirects, auth stripping and expired logs."""
        factory = FakeHttpsConnectionFactory(_live_success_routes())
        with mock.patch("http.client.HTTPSConnection", side_effect=factory):
            run, jobs, logs = gr.fetch_live_run_bundle(
                "ryanduguid/homebrew-tap", None, "main", "secret-token"
            )
            self.assertEqual(run.run_id, 46616423566)
            self.assertEqual(set(jobs), {"ubuntu-latest", "macos-latest"})
            self.assertIsNone(logs["macos-latest"])
            redirect = next(
                item for item in factory.recorded if item[0] == "logs.example.invalid"
            )
            self.assertNotIn("Authorization", redirect[2])
            run2, _, logs2 = gr.fetch_live_run_bundle(
                "ryanduguid/homebrew-tap", 46616423566, "main", None
            )
            self.assertEqual(run2.run_id, 46616423566)
            self.assertIsNone(logs2["ubuntu-latest"])

    def test_live_fetch_error_branches(self) -> None:
        """Invalid inputs, HTTP failures, non-HTTPS redirects and loops fail closed."""
        with self.assertRaises(ValueError):
            gr.fetch_live_run_bundle("bad repo!", None, "main", None)
        with self.assertRaises(ValueError):
            gr.fetch_live_run_bundle("ryanduguid/homebrew-tap", None, "bad!", None)

        factory = FakeHttpsConnectionFactory(_live_error_routes())
        with mock.patch("http.client.HTTPSConnection", side_effect=factory):
            with self.assertRaises(RuntimeError):
                gr.fetch_live_run_bundle("ryanduguid/homebrew-tap", None, "main", None)
            with self.assertRaises(TypeError):
                gr.fetch_live_run_bundle("ryanduguid/homebrew-tap", None, "main", None)
            with self.assertRaises(RuntimeError):
                gr.fetch_live_run_bundle("ryanduguid/homebrew-tap", None, "main", None)
            for _ in range(4):
                with self.assertRaises(RuntimeError):
                    gr.fetch_live_run_bundle(
                        "ryanduguid/homebrew-tap", 46616423566, "main", None
                    )


if __name__ == "__main__":
    unittest.main()
