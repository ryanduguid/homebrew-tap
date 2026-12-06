//! The HTTPS transport, ported from `test_https_safe.py`.

mod common;

use ci_tools::{
    Error,
    https::{
        self, Client, MAX_REDIRECTS, REQUEST_TIMEOUT, Reply, STEP_TIMEOUT, Transport, check_url,
        client_config, is_public_ip, public_only, read_response,
    },
};
use common::*;
use std::{cell::RefCell, collections::VecDeque, io, net::SocketAddr, process::Command};
use ureq::{
    Body,
    http::Response,
    unversioned::resolver::{DefaultResolver, Resolver},
};

/// A request: URL and headers.
type Request = (String, Vec<(&'static str, String)>);

const TOKEN: &str = "Bearer secret-token";

/// A transport that answers from a queue and records each request.
#[derive(Default)]
pub struct Fake {
    replies: RefCell<VecDeque<Result<Reply, Error>>>,
    seen: RefCell<Vec<Request>>,
}

impl Fake {
    fn new(replies: Vec<Result<Reply, Error>>) -> Self {
        Self {
            replies: RefCell::new(replies.into()),
            ..Self::default()
        }
    }

    fn urls(&self) -> Vec<String> {
        self.seen
            .borrow()
            .iter()
            .map(|(url, _)| url.clone())
            .collect()
    }

    fn authorised(&self) -> Vec<bool> {
        let seen = self.seen.borrow();
        seen.iter()
            .map(|(_, headers)| {
                headers
                    .iter()
                    .any(|(name, value)| *name == "Authorization" && value == TOKEN)
            })
            .collect()
    }
}

impl Transport for Fake {
    fn get(&self, url: &str, headers: &[(&'static str, String)]) -> Result<Reply, Error> {
        self.seen
            .borrow_mut()
            .push((url.to_owned(), headers.to_vec()));
        self.replies
            .borrow_mut()
            .pop_front()
            .expect("a staged reply")
    }
}

fn reply(status: u16, location: Option<&str>) -> Result<Reply, Error> {
    let headers = location.map(|loc| ("location".to_owned(), loc.to_owned()));
    Ok(Reply {
        status,
        body: b"ok".to_vec(),
        headers: headers.into_iter().collect(),
    })
}

fn auth() -> Vec<(&'static str, String)> {
    vec![("Accept", "*/*".into()), ("Authorization", TOKEN.into())]
}

fn get(fake: &Fake, url: &str) -> Result<Reply, Error> {
    https::get(fake, url, &auth(), "api.github.com")
}

#[test]
fn valid_urls_give_host_and_target() {
    for (url, host, target) in [
        (
            "https://api.github.com/repos/a/b?x=1",
            "api.github.com",
            "/repos/a/b?x=1",
        ),
        ("https://example.com:443", "example.com", "/"),
        ("https://Example.COM.:0443/p#frag", "example.com", "/p"),
        ("https://example.com?x=1", "example.com", "/?x=1"),
        ("https://my_host.example.com/", "my_host.example.com", "/"),
    ] {
        assert_eq!(
            check_url(url),
            Ok((host.to_owned(), target.to_owned())),
            "{url}"
        );
    }
}

#[test]
fn bad_schemes_credentials_ports_and_characters_are_refused() {
    for (url, start) in [
        ("http://example.com/a", "Refusing non-HTTPS URL"),
        ("HTTPS://example.com/a", "Refusing non-HTTPS URL"),
        ("ftp://example.com/a", "Refusing non-HTTPS URL"),
        ("", "Invalid control character"),
        ("https:///missing-host", "Refusing local host"),
        (
            "https://user@example.com/a",
            "Refusing URL with credentials",
        ),
        (
            "https://user:pass@example.com/a",
            "Refusing URL with credentials",
        ),
        ("https://example.com:/path", "Empty port delimiter"),
        ("https://example.com:", "Empty port delimiter"),
        ("https://example.com:8443/path", "Refusing non-443 port"),
        ("https://example.com:abc/path", "Invalid port"),
        ("https://example.com/a\r\nb", "Invalid control character"),
        ("https://example.com/a b", "Invalid control character"),
        ("https://example.com/\x00", "Invalid control character"),
        ("https://example.com/\x7f", "Invalid control character"),
        ("https://example.com/\u{a0}", "Invalid control character"),
        (
            "https://exa%6dple.com/",
            "Refusing host with other characters",
        ),
        ("https://例え.jp/", "Refusing host with other characters"),
    ] {
        let message = failure(check_url(url));
        assert!(message.starts_with(start), "{url}: {message}");
    }
}

#[test]
fn local_hosts_and_ip_literals_are_refused() {
    for url in [
        "https://localhost/x",
        "https://LOCALHOST./x",
        "https://svc.local/x",
        "https://svc.local./x",
        "https://svc.localhost/x",
        "https://svc.internal/x",
    ] {
        assert!(
            failure(check_url(url)).starts_with("Refusing local host"),
            "{url}"
        );
    }
    for url in [
        "https://[::1]/x",
        "https://[::1]:/path",
        "https://[2001:4860:4860::8888]/x",
        "https://[::ffff:127.0.0.1]:443/x",
        "https://127.0.0.1/x",
        "https://127.0.0.1./x",
        "https://2130706433/x",
        "https://127.1/x",
        "https://0177.0.0.1/x",
        "https://0x7f000001/x",
        "https://0X7F.1/x",
        "https://93.184.216.34/x",
        "https://999.1.1.1/x",
        "https://foo.123/x",
    ] {
        assert!(
            failure(check_url(url)).starts_with("Refusing IP literal"),
            "{url}"
        );
    }
}

#[test]
fn only_global_unicast_addresses_are_public() {
    for ip in [
        "93.184.216.34",
        "8.8.8.8",
        "2606:2800:220:1:248:1893:25c8:1946",
        "::ffff:93.184.216.34",
    ] {
        assert!(is_public_ip(ip.parse().expect("IP")), "{ip}");
    }
    for ip in [
        "0.0.0.0",
        "10.0.0.1",
        "100.64.0.1",
        "127.0.0.1",
        "169.254.169.254",
        "172.16.0.1",
        "172.31.255.255",
        "192.0.0.1",
        "192.0.2.1",
        "192.88.99.1",
        "192.168.1.1",
        "198.18.0.1",
        "198.51.100.1",
        "203.0.113.1",
        "224.0.0.1",
        "240.0.0.1",
        "255.255.255.255",
        "::",
        "::1",
        "::ffff:127.0.0.1",
        "::ffff:10.0.0.1",
        "fe80::1",
        "fc00::1",
        "ff02::1",
        "2001:db8::1",
        "2001:0:4136:e378::1",
        "2002:7f00:1::1",
        "64:ff9b::7f00:1",
        "4000::1",
    ] {
        assert!(!is_public_ip(ip.parse().expect("IP")), "{ip}");
    }
}

#[test]
fn resolved_addresses_must_all_be_public() {
    let addrs = |list: &[&str]| {
        let mut addrs = DefaultResolver::default().empty();
        for addr in list {
            addrs.push(addr.parse::<SocketAddr>().expect("address"));
        }
        addrs
    };
    let good = [
        "93.184.216.34:443",
        "[2606:2800:220:1:248:1893:25c8:1946]:443",
    ];
    assert_eq!(&*public_only(addrs(&good)).expect("public"), &*addrs(&good));
    for bad in [
        &["127.0.0.1:443"][..],
        &["93.184.216.34:443", "10.0.0.1:443"],
    ] {
        let error = public_only(addrs(bad)).expect_err("refused").to_string();
        assert!(error.contains("Refusing non-public resolved IP"), "{error}");
    }
}

const PROXY_TEST: &str = "the_client_uses_no_proxy_when_the_environment_names_one";

/// ureq reads `ALL_PROXY`, `HTTPS_PROXY` and `HTTP_PROXY` by default, so this
/// runs itself again in a child process with all 3 set.
#[test]
fn the_client_uses_no_proxy_when_the_environment_names_one() {
    if std::env::var_os("CI_TOOLS_PROXY_CHILD").is_some() {
        assert!(client_config().proxy().is_none());
        return;
    }
    let proxy = "http://proxy.invalid:3128";
    let child = Command::new(std::env::current_exe().expect("test binary"))
        .args(["--exact", PROXY_TEST, "--test-threads=1"])
        .env("CI_TOOLS_PROXY_CHILD", "1")
        .env("ALL_PROXY", proxy)
        .env("HTTPS_PROXY", proxy)
        .env("HTTP_PROXY", proxy)
        .output()
        .expect("child runs");
    let stdout = String::from_utf8_lossy(&child.stdout);
    assert!(child.status.success(), "{stdout}");
    assert!(stdout.contains("1 passed"), "{stdout}");
}

#[test]
fn the_client_follows_no_redirect_and_times_out() {
    let config = client_config();
    assert_eq!(config.max_redirects(), 0);
    assert!(config.https_only());
    assert!(!config.http_status_as_error());
    let timeouts = config.timeouts();
    assert_eq!(timeouts.global, Some(REQUEST_TIMEOUT));
    assert_eq!(timeouts.resolve, Some(STEP_TIMEOUT));
    assert_eq!(timeouts.connect, Some(STEP_TIMEOUT));
    assert_eq!(config.timeout_per_read(), Some(STEP_TIMEOUT));
    assert_eq!(config.timeout_per_write(), Some(STEP_TIMEOUT));
}

#[test]
fn the_client_refuses_local_addresses_and_plain_http_without_logging_the_token() {
    let client = Client::default();
    for (url, needle) in [
        ("https://localhost/x", "Refusing non-public resolved IP"),
        (
            "https://127.0.0.1/x",
            "Refusing non-public resolved IP 127.0.0.1",
        ),
        (
            "http://93.184.216.34/x",
            "HTTPS request failed for http://93.184.216.34/x",
        ),
    ] {
        let message = failure(client.get(url, &auth()));
        assert!(message.contains(needle), "{url}: {message}");
        assert!(!message.contains("secret"), "{message}");
    }
}

struct Broken;

impl io::Read for Broken {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        Err(io::Error::other("connection reset"))
    }
}

#[test]
fn responses_are_read_with_a_size_cap() {
    let response = Response::builder()
        .status(200)
        .header("X-Test", "1")
        .header("x-test", "2")
        .header("Location", "/next")
        .body(Body::builder().data(b"12345678".to_vec()))
        .expect("response");
    let read = read_response(Ok(response), 8, "u").expect("read");
    assert_eq!((read.status, read.body.as_slice()), (200, &b"12345678"[..]));
    assert_eq!(read.headers.len(), 2);
    assert_eq!(read.headers["location"], "/next");
    assert!(["1", "2"].contains(&read.headers["x-test"].as_str()));

    let big = Response::new(Body::builder().data(b"123456789".to_vec()));
    assert_eq!(
        failure(read_response(Ok(big), 8, "u")),
        "Response exceeded 8 bytes for u"
    );
    let broken = Response::new(Body::builder().reader(Broken));
    let message = failure(read_response(Ok(broken), 8, "u"));
    assert!(
        message.starts_with("HTTPS request failed for u: "),
        "{message}"
    );
}

#[test]
fn redirects_are_checked_and_cross_host_ones_drop_the_token() {
    let fake = Fake::new(vec![
        reply(302, Some("/v2/data")),
        reply(301, Some("//api.github.com/v3")),
        reply(307, Some("https://cdn.example.com/v4")),
        reply(200, Some("https://ignored.example.com/")),
    ]);
    let got = get(&fake, "https://api.github.com/v1").expect("reply");
    assert_eq!((got.status, got.body), (200, b"ok".to_vec()));
    assert_eq!(
        fake.urls(),
        [
            "https://api.github.com/v1",
            "https://api.github.com/v2/data",
            "https://api.github.com/v3",
            "https://cdn.example.com/v4"
        ]
    );
    assert_eq!(fake.authorised(), [true, true, true, false]);
    let seen = fake.seen.borrow();
    assert!(seen[3].1.iter().any(|(name, _)| *name == "Accept"));
}

#[test]
fn the_first_host_must_be_the_allowed_one() {
    let fake = Fake::new(vec![]);
    assert_eq!(
        failure(get(&fake, "https://example.com/x")),
        "Refusing host other than api.github.com: https://example.com/x"
    );
    assert!(failure(get(&fake, "http://api.github.com/x")).starts_with("Refusing non-HTTPS"));
    assert!(fake.urls().is_empty());
}

#[test]
fn bad_redirects_loops_and_transport_errors_fail_closed() {
    let bad_locations = [
        "http://insecure.example/x",
        "https://user@example.com/x",
        "https://example.com:8443/x",
        "https://example.com:abc/x",
        "https://localhost/x",
        "https://localhost./x",
        "https://svc.internal/x",
        "https://foo.local./x",
        "https://127.0.0.1/x",
        "https://127.0.0.1./x",
        "https://[::1]/x",
        "HTTPS://api.github.com/x",
        "javascript:alert(1)",
        "next/page",
        "?page=2",
    ];
    for location in bad_locations {
        let fake = Fake::new(vec![reply(302, Some(location))]);
        let message = failure(get(&fake, "https://api.github.com/x"));
        assert!(
            message.starts_with("Refusing") || message.starts_with("Invalid port"),
            "{location}: {message}"
        );
        assert_eq!(fake.urls().len(), 1);
    }
    for location in [None, Some("")] {
        let fake = Fake::new(vec![reply(302, location)]);
        assert_eq!(
            failure(get(&fake, "https://api.github.com/fail")),
            "Redirect 302 missing Location for https://api.github.com/fail"
        );
    }
    let fake = Fake::new(
        (0..=MAX_REDIRECTS)
            .map(|_| reply(308, Some("/loop")))
            .collect(),
    );
    assert_eq!(
        failure(get(&fake, "https://api.github.com/loop")),
        "Exceeded maximum redirects fetching https://api.github.com/loop"
    );
    assert_eq!(fake.urls().len(), MAX_REDIRECTS + 1);
    let fake = Fake::new(vec![Err(Error::Failed("boom".into()))]);
    assert_eq!(failure(get(&fake, "https://api.github.com/x")), "boom");
}
