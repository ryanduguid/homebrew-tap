//! The Python behaviour the helpers reproduce, with values checked against CPython 3.12.

use ci_tools::{Error, py};
use serde_json::Value;
use std::fs;

#[test]
fn strings_split_strip_and_paths() {
    assert_eq!(py::strip("\x1c a\u{a0}\t"), "a");
    assert_eq!(
        py::splitlines("a\r\nb\rc\nd\u{2028}e\x0b\r\n"),
        ["a", "b", "c", "d", "e", ""]
    );
    assert_eq!(py::splitlines("x"), ["x"]);
    assert!(py::splitlines("").is_empty());
    assert_eq!(py::path_str("a//b/./c/"), "a/b/c");
    assert_eq!(py::path_str("//x/y"), "//x/y");
    assert_eq!(py::path_str("///x"), "/x");
    assert_eq!(py::path_str(""), ".");
    assert_eq!(py::path_str("./"), ".");
    assert_eq!(py::name("a/b.rb/"), "b.rb");
    assert_eq!(py::name("/"), "");
    for (path, stem) in [
        ("Formula/x.rb", "x"),
        (".rb", ".rb"),
        ("x.", "x."),
        ("a.b.c", "a.b"),
        ("..", ".."),
    ] {
        assert_eq!(py::stem(path), stem, "{path}");
    }
    assert!(py::isdigit("12") && !py::isdigit("") && !py::isdigit("1a"));
    assert!(py::isalnum("rc1") && !py::isalnum("") && !py::isalnum("r-c"));
}

#[test]
fn repr_matches_python() {
    assert_eq!(py::repr("a'b"), "\"a'b\"");
    assert_eq!(py::repr("a'\"b"), "'a\\'\"b'");
    assert_eq!(
        py::repr("\\\t\n\r\x00\u{85}é\u{2028}\u{f0000}"),
        "'\\\\\\t\\n\\r\\x00\\x85é\\u2028\\U000f0000'"
    );
    let cases = [
        ("null", "None"),
        ("true", "True"),
        ("false", "False"),
        ("-0", "0"),
        (
            "123456789012345678901234567890",
            "123456789012345678901234567890",
        ),
        ("1.0", "1.0"),
        ("-2.5e-7", "-2.5e-07"),
        ("1e16", "1e+16"),
        ("123.456", "123.456"),
        ("0.0001", "0.0001"),
        ("1e999", "inf"),
        ("-1e999", "-inf"),
        ("[1, \"a\", []]", "[1, 'a', []]"),
        ("{\"b\": 1, \"a\": {}}", "{'b': 1, 'a': {}}"),
    ];
    for (json, expected) in cases {
        let value: Value = serde_json::from_str(json).expect("valid JSON");
        assert_eq!(py::repr_json(&value), expected, "{json}");
    }
}

#[test]
fn json_str_matches_json_dumps() {
    assert_eq!(
        py::json_str("\"\\\n\r\t\x08\x0c\x01\x7f~é😀"),
        "\"\\\"\\\\\\n\\r\\t\\b\\f\\u0001\\u007f~\\u00e9\\ud83d\\ude00\""
    );
}

#[test]
fn file_errors_and_decoding() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let decode = |bytes: &[u8]| {
        let path = tmp.path().join("f");
        fs::write(&path, bytes).expect("write");
        match py::read_text(&path) {
            Err(Error::Io(message)) => message,
            other => panic!("expected a decode error, got {other:?}"),
        }
    };
    assert_eq!(
        decode(b"ab\xff"),
        "UnicodeDecodeError: 'utf-8' codec can't decode byte 0xff in position 2: invalid start byte"
    );
    assert_eq!(
        decode(b"\xc3("),
        "UnicodeDecodeError: 'utf-8' codec can't decode byte 0xc3 in position 0: invalid continuation byte"
    );
    assert_eq!(
        decode(b"\xe2"),
        "UnicodeDecodeError: 'utf-8' codec can't decode byte 0xe2 in position 0: unexpected end of data"
    );
    let other = std::io::Error::other("custom");
    assert_eq!(
        py::os_error(&other, "p"),
        Error::Io("OSError: [Errno 0] custom: 'p'".into())
    );
    let denied = std::io::Error::from_raw_os_error(13);
    assert_eq!(
        py::os_error(&denied, "p"),
        Error::Io("PermissionError: [Errno 13] Permission denied: 'p'".into())
    );
    let not_dir = std::io::Error::from_raw_os_error(20);
    assert_eq!(
        py::os_error(&not_dir, "p"),
        Error::Io("NotADirectoryError: [Errno 20] Not a directory: 'p'".into())
    );
}

#[test]
fn urlparse_path_matches_urllib() {
    for (url, path) in [
        ("https://h/a/b.tgz?q#f", "/a/b.tgz"),
        ("  \thttps://h/a\n/b", "/a/b"),
        ("HTTP://h/a;p/b;q", "/a;p/b"),
        ("git+ssh://h/a;b", "/a;b"),
        ("1x:/a", "1x:/a"),
        ("no-scheme/a;b", "no-scheme/a"),
        ("https://h", ""),
        ("a b:/c", "a b:/c"),
    ] {
        assert_eq!(py::urlparse_path(url), Ok(path.to_owned()), "{url}");
    }
}
