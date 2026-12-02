"""HTTP, redirect, security and run-selection tests for .github/scripts/github_runs.py."""

from __future__ import annotations

import base64
import json
import unittest
from unittest import mock

import github_runs as gr
import https_safe as hs
from test_github_runs import (
    FakeHttpsConnectionFactory,
    FakeHttpsResponse,
    make_job,
    make_run_payload,
)

_SHA_ALPHA = "1" * 40
_SHA_OZZIT = "2" * 40
_SHA_SUB = "3" * 40
_SHA_ROOT = "4" * 40
_SHA_FORMULA = "5" * 40
_ALPHA_B64 = base64.b64encode(
    b'class AlphaCli < Formula\n  url "https://example.com/alpha-cli-1.0.0.tar.gz"\nend\n'
).decode("ascii")
_OZZIT_B64 = base64.b64encode(
    (
        'class Ozzit < Formula\n  url "https://example.com/v3.8.0.tar.gz"\n'
        f'  bottle do\n    sha256 arm64_tahoe: "{"a" * 64}"\n'
        f'    sha256 x86_64_linux: "{"b" * 64}"\n  end\nend\n'
    ).encode()
).decode("ascii")


def _formula_routes(repo: str) -> dict[tuple[str, str], list[FakeHttpsResponse]]:
    """Build mocked Git Commit, Tree and Blob responses for commit-bound formula loading."""
    head_sha = "da2d4a6d02b04b73bf559773b6724df338627c0b"
    commit_body = json.dumps({"tree": {"sha": _SHA_ROOT}}).encode()
    root_tree_body = json.dumps(
        {
            "truncated": False,
            "tree": [
                {"type": "blob", "path": "README.md", "sha": _SHA_SUB},
                {"type": "blob", "path": "Formula", "sha": _SHA_SUB},
                {"type": "tree", "path": "Formula", "sha": _SHA_FORMULA},
            ],
        }
    ).encode()
    tree_body = json.dumps(
        {
            "truncated": False,
            "tree": [
                {"type": "tree", "path": "nested", "sha": _SHA_SUB},
                {"type": "blob", "path": "README.md", "sha": _SHA_SUB},
                {"type": "blob", "path": "alpha-cli.rb", "sha": _SHA_ALPHA},
                {"type": "blob", "path": "ozzit.rb", "sha": _SHA_OZZIT},
            ],
        }
    ).encode()
    alpha_blob = json.dumps({"encoding": "base64", "content": _ALPHA_B64}).encode()
    ozzit_blob = json.dumps({"encoding": "base64", "content": _OZZIT_B64}).encode()
    return {
        ("api.github.com", f"/repos/{repo}/git/commits/{head_sha}"): [
            FakeHttpsResponse(200, commit_body),
            FakeHttpsResponse(200, commit_body),
        ],
        ("api.github.com", f"/repos/{repo}/git/trees/{_SHA_ROOT}"): [
            FakeHttpsResponse(200, root_tree_body),
            FakeHttpsResponse(200, root_tree_body),
        ],
        ("api.github.com", f"/repos/{repo}/git/trees/{_SHA_FORMULA}"): [
            FakeHttpsResponse(200, tree_body),
            FakeHttpsResponse(200, tree_body),
        ],
        ("api.github.com", f"/repos/{repo}/git/blobs/{_SHA_ALPHA}"): [
            FakeHttpsResponse(200, alpha_blob),
            FakeHttpsResponse(200, alpha_blob),
        ],
        ("api.github.com", f"/repos/{repo}/git/blobs/{_SHA_OZZIT}"): [
            FakeHttpsResponse(200, ozzit_blob),
            FakeHttpsResponse(200, ozzit_blob),
        ],
    }


def _success_routes(
    repo: str = "ryanduguid/homebrew-tap",
) -> dict[tuple[str, str], list[FakeHttpsResponse]]:
    """Build mocked GitHub API responses including relative and cross-host redirects."""
    run_payload = make_run_payload(
        head_repository={"full_name": repo},
        html_url=f"https://github.com/{repo}/actions/runs/46616423566",
    )
    fork_pr = make_run_payload(
        id=99, event="pull_request", head_repository={"full_name": "other/tap"}
    )
    wrong_repo = make_run_payload(
        id=98, event="push", head_repository={"full_name": "other/tap"}
    )
    jobs_payload = {"total_count": 2, "jobs": [make_job(10, "ubuntu-latest"), make_job(11, "macos-latest")]}
    runs_path = (
        f"/repos/{repo}/actions/workflows/ci.yml/runs"
        "?branch=main&status=completed&per_page=10"
    )
    jobs_path = f"/repos/{repo}/actions/runs/46616423566/attempts/1/jobs?per_page=100"
    runs_body = json.dumps({"workflow_runs": ["bad", fork_pr, wrong_repo, run_payload]}).encode()
    return {
        ("api.github.com", runs_path): [FakeHttpsResponse(200, runs_body)],
        ("api.github.com", jobs_path): [
            FakeHttpsResponse(200, json.dumps(jobs_payload).encode()),
            FakeHttpsResponse(200, json.dumps(jobs_payload).encode()),
        ],
        ("api.github.com", f"/repos/{repo}/actions/jobs/10/logs"): [
            FakeHttpsResponse(302, b"", location="/v2/job10?sig=1"),
            FakeHttpsResponse(404, b"missing"),
        ],
        ("api.github.com", "/v2/job10?sig=1"): [
            FakeHttpsResponse(302, b"", location="https://logs.example.invalid/job10?sig=1")
        ],
        ("logs.example.invalid", "/job10?sig=1"): [
            FakeHttpsResponse(200, b"=== Auditing alpha-cli ===\n=== Testing alpha-cli ===\n")
        ],
        ("api.github.com", f"/repos/{repo}/actions/jobs/11/logs"): [
            FakeHttpsResponse(410, b"expired"),
            FakeHttpsResponse(404, b"missing"),
        ],
        ("api.github.com", f"/repos/{repo}/actions/runs/46616423566"): [
            FakeHttpsResponse(200, json.dumps(run_payload).encode())
        ],
        **_formula_routes(repo),
    }


class LiveFetchSecurityTests(unittest.TestCase):
    """Tests for GitHub live run selection, HTTPS redirect guards and HTTP errors."""

    def test_live_fetch_filters_forks_and_handles_redirects(self) -> None:
        """Fork PR runs are skipped, relative redirects keep auth, cross-host strips it."""
        factory = FakeHttpsConnectionFactory(_success_routes())
        with mock.patch(
            "https_safe.socket.getaddrinfo",
            return_value=[(2, 1, 6, "", ("93.184.216.34", 443))],
        ), mock.patch("https_safe.PinnedHTTPSConnection", side_effect=factory):
            run, jobs, logs, formulas = gr.fetch_live_run_bundle(
                "ryanduguid/homebrew-tap", None, "main", "secret-token"
            )
            self.assertEqual(run.run_id, 46616423566)
            self.assertEqual([f.name for f in formulas], ["alpha-cli", "ozzit"])
            self.assertEqual(set(jobs), {("ubuntu-latest", None), ("macos-latest", None)})
            self.assertIsNone(logs[("macos-latest", None)])
            same_host = next(item for item in factory.recorded if item[1] == "/v2/job10?sig=1")
            self.assertEqual(same_host[2].get("Authorization"), "Bearer secret-token")
            cross_host = next(
                item for item in factory.recorded if item[0] == "logs.example.invalid"
            )
            self.assertNotIn("Authorization", cross_host[2])

            run2, _, logs2, _ = gr.fetch_live_run_bundle(
                "ryanduguid/homebrew-tap", 46616423566, "main", None
            )
            self.assertEqual(run2.run_id, 46616423566)
            self.assertIsNone(logs2[("ubuntu-latest", None)])

        dot_factory = FakeHttpsConnectionFactory(_success_routes("ryanduguid/.github"))
        with mock.patch(
            "https_safe.socket.getaddrinfo",
            return_value=[(2, 1, 6, "", ("93.184.216.34", 443))],
        ), mock.patch("https_safe.PinnedHTTPSConnection", side_effect=dot_factory):
            dot_run, _, _, _ = gr.fetch_live_run_bundle("ryanduguid/.github", None, "main", None)
            self.assertEqual(dot_run.run_id, 46616423566)

    def test_invalid_repo_branch_and_run_id_rejected(self) -> None:
        """Traversal segments, invalid branches and non-positive/bool run_ids fail."""
        for bad_repo in ["bad repo!", "./tap", "../orgs", "owner/.", "owner/.."]:
            with self.assertRaises(ValueError):
                gr.fetch_live_run_bundle(bad_repo, None, "main", None)
        for bad_branch in ["bad!", "/main", "main/", "a//b", "./main", "a/../b"]:
            with self.assertRaises(ValueError):
                gr.fetch_live_run_bundle("ryanduguid/homebrew-tap", None, bad_branch, None)
        for bad_run_id in (0, -1, True):
            with self.assertRaises(ValueError):
                gr.fetch_live_run_bundle("ryanduguid/homebrew-tap", bad_run_id, "main", None)

    def test_rate_limit_fork_only_and_json_errors(self) -> None:
        """Rate limits, non-dict run payloads and fork-only lists fail closed."""
        runs_path = (
            "/repos/ryanduguid/homebrew-tap/actions/workflows/ci.yml/runs"
            "?branch=main&status=completed&per_page=10"
        )
        fork_only = {"workflow_runs": [make_run_payload(id=5, event="pull_request")]}
        routes = {
            ("api.github.com", runs_path): [
                FakeHttpsResponse(429, b"slow down"),
                FakeHttpsResponse(403, b"limit", headers={"X-RateLimit-Remaining": "0"}),
                FakeHttpsResponse(200, b"[]"),
                FakeHttpsResponse(200, b"{}"),
                FakeHttpsResponse(200, json.dumps(fork_only).encode()),
            ]
        }
        factory = FakeHttpsConnectionFactory(routes)
        with mock.patch(
            "https_safe.socket.getaddrinfo",
            return_value=[(2, 1, 6, "", ("93.184.216.34", 443))],
        ), mock.patch("https_safe.PinnedHTTPSConnection", side_effect=factory):
            with self.assertRaisesRegex(RuntimeError, "rate limit"):
                gr.fetch_live_run_bundle("ryanduguid/homebrew-tap", None, "main", None)
            with self.assertRaisesRegex(RuntimeError, "rate limit"):
                gr.fetch_live_run_bundle("ryanduguid/homebrew-tap", None, "main", None)
            with self.assertRaises(TypeError):
                gr.fetch_live_run_bundle("ryanduguid/homebrew-tap", None, "main", None)
            for _ in range(2):
                with self.assertRaisesRegex(RuntimeError, "No completed"):
                    gr.fetch_live_run_bundle("ryanduguid/homebrew-tap", None, "main", None)

    def test_blocked_redirect_targets_and_loops(self) -> None:
        """Auth errors, unsafe redirects, missing Location and loops fail closed."""
        run_bytes = json.dumps(make_run_payload()).encode()
        jobs_bytes = json.dumps({"total_count": 1, "jobs": [make_job(10, "ubuntu-latest")]}).encode()
        run_path = "/repos/ryanduguid/homebrew-tap/actions/runs/46616423566"
        bad_locations = [
            "http://insecure.example/x", "https://user@example.com/x",
            "https://example.com:8443/x", "https://example.com:abc/x",
            "https://localhost/x", "https://localhost./x",
            "https://svc.internal/x", "https://foo.local./x",
            "https://127.0.0.1/x", "https://127.0.0.1./x", "https://[::1]/x",
            "https://api.github.com/loop",
        ]
        log_responses = [
            FakeHttpsResponse(403, b"forbidden"),
            FakeHttpsResponse(502, b"bad gateway"),
            FakeHttpsResponse(302, b""),
            *[FakeHttpsResponse(302, b"", location=loc) for loc in bad_locations],
        ]
        total = len(log_responses)
        routes = {
            ("api.github.com", run_path): [FakeHttpsResponse(200, run_bytes)] * total,
            ("api.github.com", f"{run_path}/attempts/1/jobs?per_page=100"): [
                FakeHttpsResponse(200, jobs_bytes)
            ] * total,
            ("api.github.com", "/repos/ryanduguid/homebrew-tap/actions/jobs/10/logs"): (
                log_responses
            ),
            ("api.github.com", "/loop"): [
                FakeHttpsResponse(302, b"", location="https://api.github.com/loop")
            ] * 4,
        }
        factory = FakeHttpsConnectionFactory(routes)
        with mock.patch(
            "https_safe.socket.getaddrinfo",
            return_value=[(2, 1, 6, "", ("93.184.216.34", 443))],
        ), mock.patch("https_safe.PinnedHTTPSConnection", side_effect=factory):
            with self.assertRaisesRegex(RuntimeError, "Authentication required"):
                gr.fetch_live_run_bundle("ryanduguid/homebrew-tap", 46616423566, "main", None)
            for _ in range(total - 1):
                with self.assertRaises(RuntimeError):
                    gr.fetch_live_run_bundle(
                        "ryanduguid/homebrew-tap", 46616423566, "main", None
                    )

    def test_oversized_response_rejected(self) -> None:
        """Responses exceeding _MAX_RESPONSE_BYTES fail without buffering endlessly."""
        routes = {
            ("api.github.com", "/repos/ryanduguid/homebrew-tap/actions/runs/46616423566"): [
                FakeHttpsResponse(200, b"0123456789abcdef")
            ]
        }
        factory = FakeHttpsConnectionFactory(routes)
        with (
            mock.patch(
                "https_safe.socket.getaddrinfo",
                return_value=[(2, 1, 6, "", ("93.184.216.34", 443))],
            ),
            mock.patch("https_safe.PinnedHTTPSConnection", side_effect=factory),
            mock.patch.object(hs, "MAX_RESPONSE_BYTES", 8),
            self.assertRaisesRegex(RuntimeError, "Response exceeded"),
        ):
            gr.fetch_live_run_bundle("ryanduguid/homebrew-tap", 46616423566, "main", None)

    def test_live_run_id_rejects_mismatched_provenance(self) -> None:
        """Explicit --run-id rejects pull_request, wrong workflow/branch/repo or URL."""
        run_path = "/repos/ryanduguid/homebrew-tap/actions/runs/46616423566"
        for field, value in [
            ("event", "pull_request"),
            ("path", ".github/workflows/other.yml"),
            ("head_branch", "feature"),
            ("head_repository", {"full_name": "other/homebrew-tap"}),
            ("html_url", "https://github.com/other/homebrew-tap/actions/runs/46616423566"),
            ("id", 999),
        ]:
            factory = FakeHttpsConnectionFactory(
                {
                    ("api.github.com", run_path): [
                        FakeHttpsResponse(
                            200, json.dumps(make_run_payload(**{field: value})).encode()
                        )
                    ]
                }
            )
            with (
                self.subTest(field=field),
                mock.patch(
                    "https_safe.socket.getaddrinfo",
                    return_value=[(2, 1, 6, "", ("93.184.216.34", 443))],
                ),
                mock.patch("https_safe.PinnedHTTPSConnection", side_effect=factory),
                self.assertRaises(ValueError),
            ):
                gr.fetch_live_run_bundle("ryanduguid/homebrew-tap", 46616423566, "main", None)

    def test_jobs_pagination_follows_next_and_rejects_truncation(self) -> None:
        """Paginated job pages aggregate cleanly and reject bad links, totals or loops."""
        run = gr.parse_run_info(make_run_payload())
        base = "/repos/ryanduguid/homebrew-tap/actions/runs/46616423566/attempts/1/jobs"
        p1_url, p2_url = f"{base}?per_page=100", f"{base}?per_page=100&page=2"
        p1_link = f'<https://api.github.com{p2_url}>; rel="next"'
        p1_body = json.dumps({"total_count": 2, "jobs": [make_job(10, "ubuntu-latest")]}).encode()
        p2_body = json.dumps({"total_count": 2, "jobs": [make_job(11, "macos-latest")]}).encode()

        ok_factory = FakeHttpsConnectionFactory({
            ("api.github.com", p1_url): [FakeHttpsResponse(200, p1_body, headers={"Link": p1_link})],
            ("api.github.com", p2_url): [FakeHttpsResponse(200, p2_body, headers={"Link": '<https://api.github.com/prev>; rel="prev"'})],
        })
        with mock.patch("https_safe.socket.getaddrinfo", return_value=[(2, 1, 6, "", ("93.184.216.34", 443))]), mock.patch("https_safe.PinnedHTTPSConnection", side_effect=ok_factory):
            jobs = gr._fetch_all_jobs("ryanduguid/homebrew-tap", run, None)
        self.assertEqual(set(jobs), {("ubuntu-latest", None), ("macos-latest", None)})

        error_cases: list[tuple[dict[tuple[str, str], list[FakeHttpsResponse]], type[Exception]]] = [
            ({("api.github.com", p1_url): [FakeHttpsResponse(200, p1_body, headers={"Link": '<https://evil.invalid/j?p=2>; rel="next"'})]}, RuntimeError),
            ({("api.github.com", p1_url): [FakeHttpsResponse(200, p1_body, headers={"Link": p1_link})], ("api.github.com", p2_url): [FakeHttpsResponse(200, json.dumps({"total_count": 3, "jobs": []}).encode())]}, RuntimeError),
            ({("api.github.com", p1_url): [FakeHttpsResponse(200, json.dumps({"total_count": 5, "jobs": [make_job(10, "ubuntu-latest")]}).encode())]}, RuntimeError),
            ({("api.github.com", p1_url): [FakeHttpsResponse(200, json.dumps({"jobs": [make_job(10, "ubuntu-latest")]}).encode())]}, RuntimeError),
            ({("api.github.com", p1_url): [FakeHttpsResponse(200, p1_body, headers={"Link": p1_link})], ("api.github.com", p2_url): [FakeHttpsResponse(200, json.dumps({"jobs": [make_job(11, "macos-latest")]}).encode())]}, RuntimeError),
            ({("api.github.com", p1_url): [FakeHttpsResponse(200, json.dumps({"total_count": 0, "jobs": "bad"}).encode())]}, TypeError),
            ({("api.github.com", p1_url): [FakeHttpsResponse(200, p1_body, headers={"Link": p1_link})], ("api.github.com", p2_url): [FakeHttpsResponse(200, p2_body, headers={"Link": f'<https://api.github.com{p1_url}>; rel="next"'})]}, RuntimeError),
        ]
        for routes, exc_cls in error_cases:
            factory = FakeHttpsConnectionFactory(routes)
            with self.subTest(exc_cls=exc_cls), mock.patch("https_safe.socket.getaddrinfo", return_value=[(2, 1, 6, "", ("93.184.216.34", 443))]), mock.patch("https_safe.PinnedHTTPSConnection", side_effect=factory), self.assertRaises(exc_cls):
                gr._fetch_all_jobs("ryanduguid/homebrew-tap", run, None)

        p3_url = f"{base}?per_page=100&page=3"
        cap_factory = FakeHttpsConnectionFactory({
            ("api.github.com", p1_url): [FakeHttpsResponse(200, b'{"total_count": 0, "jobs": []}', headers={"Link": p1_link})],
            ("api.github.com", p2_url): [FakeHttpsResponse(200, b'{"total_count": 0, "jobs": []}', headers={"Link": f'<https://api.github.com{p3_url}>; rel="next"'})],
        })
        with mock.patch("https_safe.socket.getaddrinfo", return_value=[(2, 1, 6, "", ("93.184.216.34", 443))]), mock.patch("https_safe.PinnedHTTPSConnection", side_effect=cap_factory), mock.patch.object(gr, "_MAX_JOB_PAGES", 2), self.assertRaisesRegex(RuntimeError, "Exceeded"):
            gr._fetch_all_jobs("ryanduguid/homebrew-tap", run, None)

    def test_fetch_run_formulas_rejects_bad_commit_and_root_tree(self) -> None:
        """Commit-to-root-to-Formula resolution rejects invalid SHAs, missing dir and truncation."""
        sha = "da2d4a6d02b04b73bf559773b6724df338627c0b"
        commit_url = ("api.github.com", f"/repos/ryanduguid/homebrew-tap/git/commits/{sha}")
        root_url = ("api.github.com", f"/repos/ryanduguid/homebrew-tap/git/trees/{_SHA_ROOT}")
        ok_commit = FakeHttpsResponse(200, json.dumps({"tree": {"sha": _SHA_ROOT}}).encode())
        cases: list[tuple[dict[tuple[str, str], list[FakeHttpsResponse]], type[Exception]]] = [
            ({commit_url: [FakeHttpsResponse(200, json.dumps({}).encode())]}, ValueError),
            ({commit_url: [FakeHttpsResponse(200, json.dumps({"tree": "bad"}).encode())]}, ValueError),
            ({commit_url: [FakeHttpsResponse(200, json.dumps({"tree": {"sha": "bad"}}).encode())]}, ValueError),
            ({commit_url: [ok_commit], root_url: [FakeHttpsResponse(200, json.dumps({"tree": []}).encode())]}, RuntimeError),
            ({commit_url: [ok_commit], root_url: [FakeHttpsResponse(200, json.dumps({"truncated": None, "tree": []}).encode())]}, RuntimeError),
            ({commit_url: [ok_commit], root_url: [FakeHttpsResponse(200, json.dumps({"truncated": 0, "tree": []}).encode())]}, RuntimeError),
            ({commit_url: [ok_commit], root_url: [FakeHttpsResponse(200, json.dumps({"truncated": True, "tree": []}).encode())]}, RuntimeError),
            ({commit_url: [ok_commit], root_url: [FakeHttpsResponse(200, json.dumps({"truncated": False, "tree": "bad"}).encode())]}, TypeError),
            ({commit_url: [ok_commit], root_url: [FakeHttpsResponse(200, json.dumps({"truncated": False, "tree": ["bad", {"type": "blob", "path": "Formula", "sha": _SHA_FORMULA}]}).encode())]}, ValueError),
            ({commit_url: [ok_commit], root_url: [FakeHttpsResponse(200, json.dumps({"truncated": False, "tree": [{"type": "tree", "path": "Formula", "sha": "bad"}]}).encode())]}, ValueError),
        ]
        for routes, exc_cls in cases:
            factory = FakeHttpsConnectionFactory(routes)
            with self.subTest(exc_cls=exc_cls), mock.patch("https_safe.socket.getaddrinfo", return_value=[(2, 1, 6, "", ("93.184.216.34", 443))]), mock.patch("https_safe.PinnedHTTPSConnection", side_effect=factory), self.assertRaises(exc_cls):
                gr._fetch_run_formulas("ryanduguid/homebrew-tap", sha, None)

    def test_fetch_run_formulas_rejects_truncation_and_bad_blobs(self) -> None:
        """Commit-bound formula loading rejects truncated trees, empty sets and bad blobs."""
        sha = "da2d4a6d02b04b73bf559773b6724df338627c0b"
        commit_url = ("api.github.com", f"/repos/ryanduguid/homebrew-tap/git/commits/{sha}")
        root_url = ("api.github.com", f"/repos/ryanduguid/homebrew-tap/git/trees/{_SHA_ROOT}")
        tree_url = ("api.github.com", f"/repos/ryanduguid/homebrew-tap/git/trees/{_SHA_FORMULA}")
        blob_url = ("api.github.com", f"/repos/ryanduguid/homebrew-tap/git/blobs/{_SHA_ALPHA}")
        ok_commit = FakeHttpsResponse(200, json.dumps({"tree": {"sha": _SHA_ROOT}}).encode())
        ok_root = FakeHttpsResponse(
            200, json.dumps({"truncated": False, "tree": [{"type": "tree", "path": "Formula", "sha": _SHA_FORMULA}]}).encode()
        )
        cases: list[tuple[dict[tuple[str, str], list[FakeHttpsResponse]], type[Exception]]] = [
            ({commit_url: [ok_commit], root_url: [ok_root], tree_url: [FakeHttpsResponse(200, json.dumps({"tree": []}).encode())]}, RuntimeError),
            ({commit_url: [ok_commit], root_url: [ok_root], tree_url: [FakeHttpsResponse(200, json.dumps({"truncated": None, "tree": []}).encode())]}, RuntimeError),
            ({commit_url: [ok_commit], root_url: [ok_root], tree_url: [FakeHttpsResponse(200, json.dumps({"truncated": 0, "tree": []}).encode())]}, RuntimeError),
            ({commit_url: [ok_commit], root_url: [ok_root], tree_url: [FakeHttpsResponse(200, json.dumps({"truncated": True, "tree": []}).encode())]}, RuntimeError),
            ({commit_url: [ok_commit], root_url: [ok_root], tree_url: [FakeHttpsResponse(200, json.dumps({"truncated": False, "tree": "bad"}).encode())]}, TypeError),
            ({commit_url: [ok_commit], root_url: [ok_root], tree_url: [FakeHttpsResponse(200, json.dumps({"truncated": False, "tree": [{"type": "blob", "path": "a.rb", "sha": "bad"}]}).encode())]}, ValueError),
            ({commit_url: [ok_commit], root_url: [ok_root], tree_url: [FakeHttpsResponse(200, json.dumps({"truncated": False, "tree": [{"type": "tree", "path": "sub", "sha": _SHA_SUB}]}).encode())]}, ValueError),
            ({commit_url: [ok_commit], root_url: [ok_root], tree_url: [FakeHttpsResponse(200, json.dumps({"truncated": False, "tree": [{"type": "blob", "path": "a.rb", "sha": _SHA_ALPHA}]}).encode())], blob_url: [FakeHttpsResponse(200, json.dumps({"encoding": "utf-8", "content": "x"}).encode())]}, ValueError),
        ]
        for routes, exc_cls in cases:
            factory = FakeHttpsConnectionFactory(routes)
            with self.subTest(exc_cls=exc_cls), mock.patch("https_safe.socket.getaddrinfo", return_value=[(2, 1, 6, "", ("93.184.216.34", 443))]), mock.patch("https_safe.PinnedHTTPSConnection", side_effect=factory), self.assertRaises(exc_cls):
                gr._fetch_run_formulas("ryanduguid/homebrew-tap", sha, None)


if __name__ == "__main__":
    unittest.main()
