//! HTTPS GET for the GitHub REST API, ported from `https_safe`.
//!
//! Each request goes only to a public address over HTTPS on port 443. The
//! first URL's host must be the allowed host; a redirect is followed (at most
//! [`MAX_REDIRECTS`]) only to a URL that passes the same checks, and the
//! `Authorization` header is dropped once the host changes. The HTTP client
//! itself follows no redirect, uses no proxy, refuses plain HTTP, connects
//! only to addresses its resolver checked, times out and caps each body at
//! [`MAX_RESPONSE_BYTES`]. No error message contains a request header.

use crate::{Error, py};
use std::{collections::HashMap, net::IpAddr, time::Duration};
use ureq::{
    Agent,
    config::Config,
    http::{Response, Uri},
    unversioned::{
        resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver},
        transport::{DefaultConnector, NextTimeout},
    },
};

pub const MAX_RESPONSE_BYTES: u64 = 32 * 1024 * 1024;
pub const MAX_REDIRECTS: usize = 3;
const REDIRECT_STATUSES: [u16; 5] = [301, 302, 303, 307, 308];
const DISALLOWED_SUFFIXES: [&str; 3] = [".localhost", ".local", ".internal"];
/// Python's socket timeout, applied to name resolution, connecting and each read and write.
pub const STEP_TIMEOUT: Duration = Duration::from_secs(30);
/// A bound on a whole request, which Python lacked.
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(300);

/// A response: status, body and headers (names lowercase; the last of a repeated name wins).
#[derive(Debug)]
pub struct Reply {
    pub status: u16,
    pub body: Vec<u8>,
    pub headers: HashMap<String, String>,
}

/// One HTTPS GET of a checked URL, following no redirect.
pub trait Transport {
    fn get(&self, url: &str, headers: &[(&'static str, String)]) -> Result<Reply, Error>;
}

fn fail<T>(message: String) -> Result<T, Error> {
    Err(Error::Failed(message))
}

/// True for a host that is an IP address or could be read as one: the last
/// label all digits or `0x` and hex digits (the forms `inet_aton` reads, and
/// names no public host has).
fn is_ip_literal(host: &str) -> bool {
    let last = host.rsplit('.').next().unwrap_or(host);
    host.parse::<IpAddr>().is_ok()
        || last.bytes().all(|b| b.is_ascii_digit())
        || last
            .strip_prefix("0x")
            .is_some_and(|hex| hex.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// The port after the host, which may only be 443.
fn check_port(port: Option<&str>, url: &str) -> Result<(), Error> {
    match port {
        Some("") => fail(format!("Empty port delimiter in URL: {url}")),
        Some(port) if !port.bytes().all(|b| b.is_ascii_digit()) => {
            fail(format!("Invalid port in URL: {url}"))
        }
        Some(port) if port.trim_start_matches('0') != "443" => {
            fail(format!("Refusing non-443 port in URL: {url}"))
        }
        _ => Ok(()),
    }
}

/// `_validate_https_host`: the lowercase host without trailing dots, which
/// must be a public DNS name.
fn check_host(host: &str, url: &str) -> Result<String, Error> {
    let host = host.to_ascii_lowercase();
    let host = host.trim_end_matches('.');
    if host.is_empty()
        || host == "localhost"
        || DISALLOWED_SUFFIXES
            .iter()
            .any(|suffix| host.ends_with(suffix))
    {
        return fail(format!("Refusing local host in URL: {url}"));
    }
    if !host
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b))
    {
        return fail(format!("Refusing host with other characters in URL: {url}"));
    }
    if is_ip_literal(host) {
        return fail(format!("Refusing IP literal host in URL: {url}"));
    }
    Ok(host.to_owned())
}

/// `validate_https_url`: the URL's lowercase host and its request target
/// (path, default `/`, and query; any fragment dropped).
pub fn check_url(url: &str) -> Result<(String, String), Error> {
    if url.is_empty()
        || url
            .chars()
            .any(|c| py::is_space(c) || c < ' ' || c == '\x7f')
    {
        return fail(format!(
            "Invalid control character or whitespace in URL: {url:?}"
        ));
    }
    let Some(rest) = url.strip_prefix("https://") else {
        return fail(format!("Refusing non-HTTPS URL: {url}"));
    };
    let rest = rest.split('#').next().unwrap_or_default();
    let (authority, target) = rest.split_at(rest.find(['/', '?']).unwrap_or(rest.len()));
    if authority.contains('@') {
        return fail(format!("Refusing URL with credentials: {url}"));
    }
    if authority.contains(['[', ']']) {
        return fail(format!("Refusing IP literal host in URL: {url}"));
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (authority, None),
    };
    check_port(port, url)?;
    let host = check_host(host, url)?;
    let target = if target.starts_with('/') {
        target.to_owned()
    } else {
        format!("/{target}")
    };
    Ok((host, target))
}

/// IPv4 networks that are not globally routable unicast: this network,
/// private, shared, loopback, link-local, IETF protocol, documentation,
/// 6to4 relay, benchmarking, multicast, reserved and broadcast.
const V4_NOT_PUBLIC: [([u8; 4], u32); 14] = [
    ([0, 0, 0, 0], 8),
    ([10, 0, 0, 0], 8),
    ([100, 64, 0, 0], 10),
    ([127, 0, 0, 0], 8),
    ([169, 254, 0, 0], 16),
    ([172, 16, 0, 0], 12),
    ([192, 0, 0, 0], 24),
    ([192, 0, 2, 0], 24),
    ([192, 88, 99, 0], 24),
    ([192, 168, 0, 0], 16),
    ([198, 18, 0, 0], 15),
    ([198, 51, 100, 0], 24),
    ([203, 0, 113, 0], 24),
    ([224, 0, 0, 0], 3),
];
/// Global unicast IPv6 is `2000::/3`, less these: the IETF protocol block
/// (Teredo and ORCHID), documentation and 6to4, which embed or route to
/// other addresses.
const V6_NOT_PUBLIC: [(u16, u16, u32); 3] =
    [(0x2001, 0, 23), (0x2001, 0x0db8, 32), (0x2002, 0, 16)];

/// `is_public_ip`: a globally routable unicast address (an IPv4-mapped IPv6
/// address is judged as its IPv4 address).
pub fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let bits = u32::from(v4);
            !V4_NOT_PUBLIC
                .iter()
                .any(|(net, len)| bits >> (32 - len) == u32::from_be_bytes(*net) >> (32 - len))
        }
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => is_public_ip(IpAddr::V4(v4)),
            None => {
                let top = u32::from(v6.segments()[0]) << 16 | u32::from(v6.segments()[1]);
                top >> 29 == 1
                    && !V6_NOT_PUBLIC.iter().any(|(first, second, len)| {
                        top >> (32 - len)
                            == (u32::from(*first) << 16 | u32::from(*second)) >> (32 - len)
                    })
            }
        },
    }
}

/// The resolved addresses, or an error when any is not public (`resolve_public_ips`).
pub fn public_only(addrs: ResolvedSocketAddrs) -> Result<ResolvedSocketAddrs, ureq::Error> {
    match addrs.iter().find(|addr| !is_public_ip(addr.ip())) {
        Some(addr) => Err(ureq::Error::Io(std::io::Error::other(format!(
            "Refusing non-public resolved IP {}",
            addr.ip()
        )))),
        None => Ok(addrs),
    }
}

/// The system resolver, refusing any name that resolves to a non-public address.
#[derive(Debug, Default)]
struct PublicResolver(DefaultResolver);

impl Resolver for PublicResolver {
    fn resolve(
        &self,
        uri: &Uri,
        config: &Config,
        timeout: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, ureq::Error> {
        self.0.resolve(uri, config, timeout).and_then(public_only)
    }
}

/// The client's settings: no redirects, no proxy, HTTPS only, statuses returned as responses.
pub fn client_config() -> Config {
    Agent::config_builder()
        .https_only(true)
        .max_redirects(0)
        .http_status_as_error(false)
        .proxy(None)
        .timeout_global(Some(REQUEST_TIMEOUT))
        .timeout_resolve(Some(STEP_TIMEOUT))
        .timeout_connect(Some(STEP_TIMEOUT))
        .timeout_per_read(Some(STEP_TIMEOUT))
        .timeout_per_write(Some(STEP_TIMEOUT))
        .build()
}

/// The outcome of a request: a response's status, headers and body, the
/// body capped at `limit` bytes, or the request's error.
pub fn read_response(
    response: Result<Response<ureq::Body>, ureq::Error>,
    limit: u64,
    url: &str,
) -> Result<Reply, Error> {
    let failed = |error: ureq::Error| match error {
        ureq::Error::BodyExceedsLimit(_) => {
            Error::Failed(format!("Response exceeded {limit} bytes for {url}"))
        }
        error => Error::Failed(format!("HTTPS request failed for {url}: {error}")),
    };
    let mut response = response.map_err(failed)?;
    let headers = response
        .headers()
        .iter()
        .map(|(name, value)| {
            let value = String::from_utf8_lossy(value.as_bytes()).into_owned();
            (name.as_str().to_owned(), value)
        })
        .collect();
    let body = response.body_mut().with_config().limit(limit).read_to_vec();
    Ok(Reply {
        status: response.status().as_u16(),
        body: body.map_err(failed)?,
        headers,
    })
}

/// The real client.
pub struct Client(Agent);

impl Default for Client {
    fn default() -> Self {
        let resolver = PublicResolver::default();
        Self(Agent::with_parts(
            client_config(),
            DefaultConnector::default(),
            resolver,
        ))
    }
}

impl Transport for Client {
    fn get(&self, url: &str, headers: &[(&'static str, String)]) -> Result<Reply, Error> {
        let request = headers
            .iter()
            .fold(self.0.get(url), |request, (name, value)| {
                request.header(*name, value)
            });
        read_response(request.call(), MAX_RESPONSE_BYTES, url)
    }
}

/// The absolute URL a redirect's `Location` names, relative to `host`. Only an
/// absolute URL or an absolute path is accepted.
fn join(host: &str, location: &str) -> Result<String, Error> {
    if location.starts_with("//") {
        return Ok(format!("https:{location}"));
    }
    if location.starts_with('/') {
        return Ok(format!("https://{host}{location}"));
    }
    if location
        .split_once(':')
        .is_some_and(|(scheme, _)| !scheme.is_empty() && !scheme.contains(['/', '?', '#']))
    {
        return Ok(location.to_owned());
    }
    fail(format!("Refusing relative redirect target: {location:?}"))
}

/// `https_get`: GET `url`, whose host must be `allowed_host`, following at
/// most [`MAX_REDIRECTS`] checked redirects.
pub fn get(
    transport: &dyn Transport,
    url: &str,
    headers: &[(&'static str, String)],
    allowed_host: &str,
) -> Result<Reply, Error> {
    let (mut host, mut target) = check_url(url)?;
    if host != allowed_host {
        return fail(format!("Refusing host other than {allowed_host}: {url}"));
    }
    let mut headers = headers.to_vec();
    for _ in 0..=MAX_REDIRECTS {
        let current = format!("https://{host}{target}");
        let reply = transport.get(&current, &headers)?;
        if !REDIRECT_STATUSES.contains(&reply.status) {
            return Ok(reply);
        }
        let Some(location) = reply.headers.get("location").filter(|loc| !loc.is_empty()) else {
            return fail(format!(
                "Redirect {} missing Location for {current}",
                reply.status
            ));
        };
        let (next_host, next_target) = check_url(&join(&host, location)?)?;
        if next_host != host {
            headers.retain(|(name, _)| !name.eq_ignore_ascii_case("authorization"));
        }
        (host, target) = (next_host, next_target);
    }
    fail(format!("Exceeded maximum redirects fetching {url}"))
}
