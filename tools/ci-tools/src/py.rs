//! Python standard-library behaviour that decides the ported helpers' results
//! and outputs (CPython 3.12).

use crate::Error;
use std::{fs, io, path::Path};

/// `str.isspace()` for one character.
pub fn is_space(c: char) -> bool {
    c.is_whitespace() || ('\x1c'..='\x1f').contains(&c)
}

/// `str.strip()`.
pub fn strip(s: &str) -> &str {
    s.trim_matches(is_space)
}

/// `str.splitlines()`.
pub fn splitlines(s: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut start = 0;
    let mut chars = s.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if matches!(
            c,
            '\n' | '\r'
                | '\x0b'
                | '\x0c'
                | '\x1c'
                | '\x1d'
                | '\x1e'
                | '\u{85}'
                | '\u{2028}'
                | '\u{2029}'
        ) {
            lines.push(&s[start..i]);
            start = i + c.len_utf8();
            if c == '\r' && chars.next_if(|&(_, next)| next == '\n').is_some() {
                start += 1;
            }
        }
    }
    if start < s.len() {
        lines.push(&s[start..]);
    }
    lines
}

/// `str(pathlib.PurePosixPath(raw))`: repeated slashes and `.` parts dropped.
pub fn path_str(raw: &str) -> String {
    let root = if raw.starts_with("//") && !raw.starts_with("///") {
        "//"
    } else if raw.starts_with('/') {
        "/"
    } else {
        ""
    };
    let parts: Vec<&str> = raw
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    let joined = format!("{root}{}", parts.join("/"));
    if joined.is_empty() {
        ".".into()
    } else {
        joined
    }
}

/// The last component of a native path or a slash-separated Git path.
pub fn name(path: &str) -> &str {
    path.rsplit(std::path::is_separator)
        .find(|part| !part.is_empty() && *part != ".")
        .unwrap_or("")
}

/// The last component without its final extension.
pub fn stem(path: &str) -> &str {
    let name = name(path);
    match name.rfind('.') {
        Some(dot) if dot > 0 && dot < name.len() - 1 => &name[..dot],
        _ => name,
    }
}

/// `str.isdigit()`, near enough: Unicode numerals other than digits differ.
pub fn isdigit(s: &str) -> bool {
    !s.is_empty() && s.chars().all(char::is_numeric)
}

/// `str.isalnum()`, near enough: Unicode numerals other than digits differ.
pub fn isalnum(s: &str) -> bool {
    !s.is_empty() && s.chars().all(char::is_alphanumeric)
}

/// `json.dumps(str)` with the default `ensure_ascii=True`.
pub fn json_str(s: &str) -> String {
    let mut out = String::from('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\x08' => out.push_str("\\b"),
            '\x0c' => out.push_str("\\f"),
            ' '..='~' => out.push(c),
            c => {
                for unit in c.encode_utf16(&mut [0; 2]) {
                    out.push_str(&format!("\\u{unit:04x}"));
                }
            }
        }
    }
    out.push('"');
    out
}

/// A failed file operation on `path`.
pub fn io_error(error: &io::Error, path: &str) -> Error {
    Error::Failed(format!("{path}: {error}"))
}

/// `pathlib.Path(path).read_text(encoding="utf-8")`, universal newlines included.
pub fn read_text(path: &Path) -> Result<String, Error> {
    let shown = path.display().to_string();
    let bytes = fs::read(path).map_err(|error| io_error(&error, &shown))?;
    let text =
        String::from_utf8(bytes).map_err(|error| Error::Failed(format!("{shown}: {error}")))?;
    Ok(text.replace("\r\n", "\n").replace('\r', "\n"))
}

/// The path part of `urllib.parse.urlparse(url)`. Hosts with brackets or
/// non-ASCII characters are refused, a superset of what urllib refused.
pub fn urlparse_path(url: &str) -> Result<String, Error> {
    let url: String = url
        .trim_start_matches(|c: char| c <= ' ')
        .chars()
        .filter(|c| !matches!(c, '\t' | '\r' | '\n'))
        .collect();
    let mut rest = url.as_str();
    let mut scheme = String::new();
    if let Some(colon) = rest.find(':') {
        let candidate = &rest[..colon];
        if candidate.starts_with(|c: char| c.is_ascii_alphabetic())
            && candidate
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
        {
            scheme = candidate.to_ascii_lowercase();
            rest = &rest[colon + 1..];
        }
    }
    if let Some(after) = rest.strip_prefix("//") {
        let end = after.find(['/', '?', '#']).unwrap_or(after.len());
        let netloc = &after[..end];
        if netloc.contains(['[', ']']) || !netloc.is_ascii() {
            return Err(Error::Failed(format!("unsupported URL host: {netloc}")));
        }
        rest = &after[end..];
    }
    rest = rest.split('#').next().unwrap_or_default();
    rest = rest.split('?').next().unwrap_or_default();
    const USES_PARAMS: [&str; 16] = [
        "", "ftp", "hdl", "prospero", "http", "imap", "https", "shttp", "rtsp", "rtsps", "rtspu",
        "sip", "sips", "mms", "sftp", "tel",
    ];
    if USES_PARAMS.contains(&scheme.as_str()) {
        let from = rest.rfind('/').unwrap_or(0);
        if let Some(semi) = rest[from..].find(';') {
            rest = &rest[..from + semi];
        }
    }
    Ok(rest.to_owned())
}

/// `path.read_text(encoding="utf-8", errors="replace")`, universal newlines included.
pub fn read_text_lossy(path: &Path) -> Result<String, Error> {
    let bytes = fs::read(path).map_err(|error| io_error(&error, &path.display().to_string()))?;
    Ok(String::from_utf8_lossy(&bytes)
        .replace("\r\n", "\n")
        .replace('\r', "\n"))
}
