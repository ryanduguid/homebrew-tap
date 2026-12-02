"""SSRF-hardened HTTPS transport with IPv4-shorthand, DNS and IP-pinning guards."""

from __future__ import annotations

import http.client
import ipaddress
import socket
from urllib.parse import ParseResult, urljoin, urlparse

MAX_RESPONSE_BYTES = 32 * 1024 * 1024
_DISALLOWED_HOST_SUFFIXES = (".localhost", ".local", ".internal")
_REDIRECT_STATUSES = frozenset({301, 302, 303, 307, 308})


def _is_ip_literal(norm_host: str) -> bool:
    """Return True for canonical IPv4/IPv6 and legacy numeric/shorthand IPv4 forms."""
    try:
        ipaddress.ip_address(norm_host)
    except ValueError:
        pass
    else:
        return True
    try:
        socket.inet_aton(norm_host)
    except OSError:
        return False
    return True


def _validate_https_host(raw_host: str | None, url: str) -> str:
    """Validate HTTPS host is non-empty, non-local and not an IP literal."""
    norm_host = (raw_host or "").lower().rstrip(".")
    if (
        not norm_host
        or norm_host == "localhost"
        or norm_host.endswith(_DISALLOWED_HOST_SUFFIXES)
    ):
        raise RuntimeError(f"Refusing local host in URL: {url}")
    if _is_ip_literal(norm_host):
        raise RuntimeError(f"Refusing IP literal host in URL: {url}")
    return norm_host


def _validate_https_port(parsed: ParseResult, url: str) -> None:
    """Reject empty port delimiters, invalid port strings and non-443 ports."""
    hostport = parsed.netloc.rsplit("@", 1)[-1]
    after_bracket = hostport.rsplit("]", 1)[-1] if "]" in hostport else hostport
    try:
        port = parsed.port
    except ValueError as exc:
        raise RuntimeError(f"Invalid port in URL: {url}") from exc
    if ":" in after_bracket and port is None:
        raise RuntimeError(f"Empty port delimiter in URL: {url}")
    if port not in (None, 443):
        raise RuntimeError(f"Refusing non-443 port in URL: {url}")


def validate_https_url(url: str) -> tuple[str, str]:
    """Validate HTTPS URL, forbidding controls, userinfo, bad ports and IP/local hosts."""
    if not url or any(ch.isspace() or ord(ch) < 32 or ord(ch) == 127 for ch in url):
        raise RuntimeError(f"Invalid control character or whitespace in URL: {url!r}")
    parsed = urlparse(url)
    if parsed.scheme != "https" or not parsed.netloc:
        raise RuntimeError(f"Refusing non-HTTPS URL: {url}")
    if parsed.username is not None or parsed.password is not None:
        raise RuntimeError(f"Refusing URL with credentials: {url}")
    _validate_https_port(parsed, url)
    norm_host = _validate_https_host(parsed.hostname, url)
    path = parsed.path or "/"
    return norm_host, f"{path}?{parsed.query}" if parsed.query else path


def is_public_ip(raw_ip: str) -> bool:
    """Return True only when raw_ip is a globally routable unicast address."""
    try:
        ip = ipaddress.ip_address(raw_ip)
    except ValueError:
        return False
    if getattr(ip, "scope_id", None):
        return False
    mapped = getattr(ip, "ipv4_mapped", None)
    if mapped is not None:
        ip = mapped
    return (
        ip.is_global
        and not ip.is_multicast
        and not ip.is_private
        and not ip.is_loopback
        and not ip.is_link_local
        and not ip.is_unspecified
        and not ip.is_reserved
    )


def resolve_public_ips(host: str, port: int = 443) -> list[str]:
    """Resolve DNS for host and fail closed if any address is non-public."""
    try:
        infos = socket.getaddrinfo(host, port, type=socket.SOCK_STREAM)
    except OSError as exc:
        raise RuntimeError(f"DNS lookup failed for {host}: {exc}") from exc
    ips: list[str] = []
    for info in infos:
        raw_ip = str(info[4][0])
        if not is_public_ip(raw_ip):
            raise RuntimeError(f"Refusing non-public resolved IP {raw_ip} for {host}")
        if raw_ip not in ips:
            ips.append(raw_ip)
    if not ips:
        raise RuntimeError(f"No IP addresses resolved for {host}")
    return ips


class PinnedHTTPSConnection(http.client.HTTPSConnection):
    """HTTPS connection pinned to a verified IP whilst verifying TLS for host."""

    def __init__(
        self, host: str, pinned_ip: str, port: int = 443, timeout: int = 30
    ) -> None:
        super().__init__(host, port=port, timeout=timeout)
        self._pinned_ip = pinned_ip

    def connect(self) -> None:
        """Open TCP socket directly to pinned_ip and verify TLS against self.host."""
        raw_sock = socket.create_connection((self._pinned_ip, self.port), self.timeout)
        try:
            self.sock = self._context.wrap_socket(raw_sock, server_hostname=self.host)
        except BaseException:
            raw_sock.close()
            raise


def https_get(
    url: str, headers: dict[str, str], max_redirects: int = 3
) -> tuple[int, bytes, dict[str, str]]:
    """Perform bounded HTTPS GET with DNS pinning, redirect checks and auth stripping."""
    current = url
    req_headers = {key: val for key, val in headers.items() if key.lower() != "host"}
    for _ in range(max_redirects + 1):
        host, path = validate_https_url(current)
        pinned_ips = resolve_public_ips(host, 443)
        conn = PinnedHTTPSConnection(host, pinned_ips[0], port=443, timeout=30)
        hop_headers = {**req_headers, "Host": host}
        try:
            conn.request("GET", path, headers=hop_headers)
            resp = conn.getresponse()
            body = resp.read(MAX_RESPONSE_BYTES + 1)
            resp_headers = {key.lower(): val for key, val in resp.getheaders()}
        except (OSError, http.client.HTTPException) as exc:
            raise RuntimeError(f"HTTPS request failed for {current}: {exc}") from exc
        finally:
            conn.close()
        if len(body) > MAX_RESPONSE_BYTES:
            raise RuntimeError(f"Response exceeded {MAX_RESPONSE_BYTES} bytes for {current}")
        location = resp_headers.get("location")
        if resp.status in _REDIRECT_STATUSES:
            if not location:
                raise RuntimeError(f"Redirect {resp.status} missing Location for {current}")
            next_url = urljoin(current, location)
            next_host, _ = validate_https_url(next_url)
            if next_host != host:
                req_headers = {
                    key: val
                    for key, val in req_headers.items()
                    if key.lower() != "authorization"
                }
            current = next_url
            continue
        return resp.status, body, resp_headers
    raise RuntimeError(f"Exceeded maximum redirects fetching {url}")
