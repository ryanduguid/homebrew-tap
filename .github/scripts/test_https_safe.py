"""Unit tests for .github/scripts/https_safe.py."""

from __future__ import annotations

import http.client
import socket
import ssl
import unittest
from unittest import mock

import https_safe as hs


class _FakeRawSocket:
    """Minimal socket stand-in recording close calls."""

    def __init__(self) -> None:
        self.closed = False

    def close(self) -> None:
        self.closed = True


class _FakeHttpResponse:
    """Minimal HTTPResponse stand-in for https_get tests."""

    def __init__(
        self,
        status: int,
        chunks: list[bytes],
        headers: dict[str, str] | None = None,
    ) -> None:
        self.status = status
        self._chunks = list(chunks)
        self.headers = headers or {}

    def read(self, _size: int = -1) -> bytes:
        if self._chunks:
            return self._chunks.pop(0)
        return b""

    def getheaders(self) -> list[tuple[str, str]]:
        return list(self.headers.items())


class _FakeConn:
    """Callable HTTPS connection stand-in queuing staged responses."""

    def __init__(self, responses: list[_FakeHttpResponse]) -> None:
        self._responses = list(responses)
        self.requests: list[tuple[str, str, dict[str, str]]] = []
        self.last: tuple[str, str, int, int] = ("", "", 0, 0)

    def __call__(
        self, host: str, pinned_ip: str, port: int = 443, timeout: int = 30
    ) -> _FakeConn:
        self.last = (host, pinned_ip, port, timeout)
        return self

    def request(self, method: str, target: str, headers: dict[str, str]) -> None:
        self.requests.append((method, target, headers))

    def getresponse(self) -> _FakeHttpResponse:
        return self._responses.pop(0)

    def close(self) -> None:
        return None


class HttpsValidationTests(unittest.TestCase):
    """Tests for strict HTTPS URL, port and IP validation."""

    def test_valid_https_urls_return_host_and_target(self) -> None:
        """Valid HTTPS URLs with optional port 443 and queries normalise cleanly."""
        self.assertEqual(
            hs.validate_https_url("https://api.github.com/repos/a/b?x=1"),
            ("api.github.com", "/repos/a/b?x=1"),
        )
        self.assertEqual(
            hs.validate_https_url("https://example.com:443"),
            ("example.com", "/"),
        )

    def test_rejects_bad_scheme_userinfo_and_empty_or_invalid_ports(self) -> None:
        """HTTP, credentials, empty port colons, non-443 and non-numeric ports fail."""
        bad_urls = [
            "http://example.com/a",
            "https:///missing-host",
            "https://user@example.com/a",
            "https://user:pass@example.com/a",
            "https://example.com:/path",
            "https://example.com:",
            "https://[::1]:/path",
            "https://example.com:8443/path",
            "https://example.com:abc/path",
            "https://example.com/a\r\nb",
            "https://example.com/a b",
            "https://example.com/\x00",
        ]
        for url in bad_urls:
            with self.subTest(url=url), self.assertRaises(RuntimeError):
                hs.validate_https_url(url)

    def test_rejects_disallowed_hosts_and_ip_literals_including_shorthand(self) -> None:
        """Localhost, internal suffixes and canonical or shorthand IP literals fail."""
        bad_hosts = [
            "https://localhost/x",
            "https://localhost./x",
            "https://svc.local/x",
            "https://svc.local./x",
            "https://svc.localhost/x",
            "https://svc.internal/x",
            "https://127.0.0.1/x",
            "https://[::1]/x",
            "https://[2001:4860:4860::8888]/x",
            "https://2130706433/x",
            "https://127.1/x",
            "https://0177.0.0.1/x",
            "https://0x7f000001/x",
            "https://93.184.216.34/x",
        ]
        for url in bad_hosts:
            with self.subTest(url=url), self.assertRaises(RuntimeError):
                hs.validate_https_url(url)

    def test_is_public_ip_rejects_private_special_mapped_and_scoped(self) -> None:
        """Only globally routable unicast IPs pass is_public_ip."""
        self.assertTrue(hs.is_public_ip("93.184.216.34"))
        self.assertTrue(hs.is_public_ip("2606:2800:220:1:248:1893:25c8:1946"))
        for bad_ip in [
            "not-an-ip",
            "10.0.0.1",
            "127.0.0.1",
            "169.254.169.254",
            "224.0.0.1",
            "0.0.0.0",
            "100.64.0.1",
            "::ffff:127.0.0.1",
            "ff02::1",
            "fe80::1",
            "fe80::1%eth0",
        ]:
            with self.subTest(bad_ip=bad_ip):
                self.assertFalse(hs.is_public_ip(bad_ip))


class DnsAndPinningTests(unittest.TestCase):
    """Tests for DNS validation, socket pinning and HTTPS transport."""

    def test_resolve_public_ips_deduplicates_and_blocks_rebinding(self) -> None:
        """All resolved addresses must be public and duplicates are deduplicated."""
        rows = [
            (socket.AF_INET, socket.SOCK_STREAM, 6, "", ("93.184.216.34", 443)),
            (socket.AF_INET, socket.SOCK_STREAM, 6, "", ("93.184.216.34", 443)),
            (
                socket.AF_INET6,
                socket.SOCK_STREAM,
                6,
                "",
                ("2606:2800:220:1:248:1893:25c8:1946", 443, 0, 0),
            ),
        ]
        with mock.patch("https_safe.socket.getaddrinfo", return_value=rows):
            self.assertEqual(
                hs.resolve_public_ips("api.github.com"),
                ["93.184.216.34", "2606:2800:220:1:248:1893:25c8:1946"],
            )

        bad_cases = [
            [],
            [(socket.AF_INET, socket.SOCK_STREAM, 6, "", ("127.0.0.1", 443))],
            [
                (socket.AF_INET, socket.SOCK_STREAM, 6, "", ("93.184.216.34", 443)),
                (socket.AF_INET, socket.SOCK_STREAM, 6, "", ("10.0.0.1", 443)),
            ],
        ]
        for bad_rows in bad_cases:
            with (
                self.subTest(bad_rows=bad_rows),
                mock.patch("https_safe.socket.getaddrinfo", return_value=bad_rows),
                self.assertRaises(RuntimeError),
            ):
                hs.resolve_public_ips("api.github.com")

        with (
            mock.patch("https_safe.socket.getaddrinfo", side_effect=socket.gaierror("fail")),
            self.assertRaises(RuntimeError),
        ):
            hs.resolve_public_ips("api.github.com")

    def test_pinned_https_connection_wraps_with_sni_and_closes_on_error(self) -> None:
        """PinnedHTTPSConnection dials pinned IP, passes host as SNI and cleans up errors."""
        raw = _FakeRawSocket()
        tls_sock = object()
        conn = hs.PinnedHTTPSConnection("api.github.com", "93.184.216.34", timeout=15)
        with (
            mock.patch("https_safe.socket.create_connection", return_value=raw) as dial,
            mock.patch.object(conn._context, "wrap_socket", return_value=tls_sock) as wrap,
        ):
            conn.connect()
        dial.assert_called_once_with(("93.184.216.34", 443), 15)
        wrap.assert_called_once_with(raw, server_hostname="api.github.com")
        self.assertIs(conn.sock, tls_sock)

        raw_err = _FakeRawSocket()
        err_conn = hs.PinnedHTTPSConnection("api.github.com", "93.184.216.34")
        with (
            mock.patch("https_safe.socket.create_connection", return_value=raw_err),
            mock.patch.object(
                err_conn._context, "wrap_socket", side_effect=ssl.SSLError("bad cert")
            ),
            self.assertRaises(ssl.SSLError),
        ):
            err_conn.connect()
        self.assertTrue(raw_err.closed)

    def test_https_get_redirects_strip_auth_and_set_host(self) -> None:
        """https_get enforces safe redirects, pins Host and strips cross-host auth."""
        redirect_rel = _FakeHttpResponse(302, [], {"Location": "/v2/data"})
        redirect_cross = _FakeHttpResponse(
            302, [], {"Location": "https://cdn.example.com/v3"}
        )
        ok_resp = _FakeHttpResponse(200, [b"ok"], {"X-Test": "1"})
        factory = _FakeConn([redirect_rel, redirect_cross, ok_resp])
        with (
            mock.patch("https_safe.resolve_public_ips", return_value=["93.184.216.34"]),
            mock.patch("https_safe.PinnedHTTPSConnection", side_effect=factory),
        ):
            status, body, hdrs = hs.https_get(
                "https://api.github.com/v1",
                {"Accept": "*/*", "Authorization": "Bearer secret"},
            )
        self.assertEqual((status, body, hdrs), (200, b"ok", {"x-test": "1"}))
        self.assertEqual(factory.requests[1][1], "/v2/data")
        self.assertEqual(factory.requests[1][2]["Authorization"], "Bearer secret")
        self.assertEqual(factory.requests[1][2]["Host"], "api.github.com")
        self.assertNotIn("Authorization", factory.requests[2][2])
        self.assertEqual(factory.requests[2][2]["Host"], "cdn.example.com")

    def test_https_get_rejects_oversized_loops_missing_location_and_errors(self) -> None:
        """https_get fails closed on size overflow, redirect loops, bad 302 and IO errors."""
        oversized = _FakeHttpResponse(200, [b"x" * (hs.MAX_RESPONSE_BYTES + 1)])
        missing_loc = _FakeConn([_FakeHttpResponse(302, [], {})])
        loop_factory = _FakeConn(
            [_FakeHttpResponse(302, [], {"Location": "/loop"}) for _ in range(3)]
        )
        bad_net = _FakeConn([])
        bad_net.request = mock.Mock(  # type: ignore[method-assign]
            side_effect=http.client.HTTPException("boom")
        )
        for conn_factory, max_redirs in [
            (_FakeConn([oversized]), 3),
            (missing_loc, 3),
            (loop_factory, 1),
            (bad_net, 3),
        ]:
            with (
                self.subTest(max_redirs=max_redirs),
                mock.patch("https_safe.resolve_public_ips", return_value=["93.184.216.34"]),
                mock.patch("https_safe.PinnedHTTPSConnection", side_effect=conn_factory),
                self.assertRaises(RuntimeError),
            ):
                hs.https_get("https://api.github.com/fail", {}, max_redirects=max_redirs)


if __name__ == "__main__":
    unittest.main()
