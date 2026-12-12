//! The Python behaviour the helpers reproduce, with values checked against CPython 3.12.

use ci_tools::{Error, py};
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
    let path = std::path::Path::new("Formula").join("aus-accounting-mcp.rb");
    assert_eq!(py::stem(path.to_str().unwrap()), "aus-accounting-mcp");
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
fn json_str_matches_json_dumps() {
    assert_eq!(
        py::json_str("\"\\\n\r\t\x08\x0c\x01\x7f~é😀"),
        "\"\\\"\\\\\\n\\r\\t\\b\\f\\u0001\\u007f~\\u00e9\\ud83d\\ude00\""
    );
}

#[test]
fn read_text_refuses_invalid_utf8() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let path = tmp.path().join("f");
    fs::write(&path, b"ab\xff").expect("write");
    assert_eq!(
        py::read_text(&path),
        Err(Error::Failed(format!(
            "{}: invalid utf-8 sequence of 1 bytes from index 2",
            path.display()
        )))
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
