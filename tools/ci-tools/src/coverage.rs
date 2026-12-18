//! Merge per-process Ruby `Coverage` LCOV shards for tap formulae into one
//! complete report, replacing `.github/coverage/report.rb`.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

use crate::Error;
use crate::fail;
use crate::py;

fn collect_formulae(dir: &Path, prefix: &str, out: &mut Vec<String>) -> Result<(), Error> {
    let entries =
        fs::read_dir(dir).map_err(|error| py::io_error(&error, &dir.to_string_lossy()))?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let rel = format!("{prefix}/{name}");
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            collect_formulae(&entry.path(), &rel, out)?;
        } else if name.ends_with(".rb") {
            out.push(rel);
        }
    }
    Ok(())
}

fn parse_da(rest: &str) -> Option<(u64, u64)> {
    let (line_text, hits_text) = rest.split_once(',')?;
    if line_text.is_empty()
        || hits_text.is_empty()
        || !line_text.bytes().all(|byte| byte.is_ascii_digit())
        || !hits_text.bytes().all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    Some((line_text.parse().ok()?, hits_text.parse().ok()?))
}

fn merge_report(
    report: &Path,
    content: &str,
    coverage: &mut BTreeMap<String, BTreeMap<u64, u64>>,
) -> Result<(), Error> {
    let mut current: Option<String> = None;
    for record in content.lines() {
        if record == "end_of_record" {
            current = None;
        } else if let Some(path) = record.strip_prefix("SF:") {
            if !coverage.contains_key(path) {
                return fail(format!(
                    "Unknown formula path {path} in {}",
                    report.display()
                ));
            }
            current = Some(path.to_owned());
        } else if let Some(rest) = record.strip_prefix("DA:")
            && let Some((line, hits)) = parse_da(rest)
        {
            let Some(counts) = current.as_deref().and_then(|key| coverage.get_mut(key)) else {
                return fail(format!(
                    "Line data without a formula path in {}",
                    report.display()
                ));
            };
            let entry = counts.entry(line).or_insert(0);
            *entry = entry.saturating_add(hits);
        } else {
            return fail(format!("Invalid data in {}", report.display()));
        }
    }
    Ok(())
}

fn lcov_files(lcov_dir: &Path) -> Result<Vec<PathBuf>, Error> {
    let entries = fs::read_dir(lcov_dir)
        .map_err(|error| py::io_error(&error, &lcov_dir.to_string_lossy()))?;
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .filter(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            !name.starts_with('.') && name.ends_with(".lcov")
        })
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .collect();
    files.sort();
    Ok(files)
}

/// Merge all `*.lcov` shards in `lcov_dir` for every `*.rb` formula under `formula_dir`.
pub fn merge_lcov(formula_dir: &Path, lcov_dir: &Path) -> Result<String, Error> {
    use std::fmt::Write as _;

    let mut formulae = Vec::new();
    collect_formulae(formula_dir, "Formula", &mut formulae)?;
    if formulae.is_empty() {
        return fail("No formula source files found".into());
    }
    let mut coverage: BTreeMap<String, BTreeMap<u64, u64>> = formulae
        .into_iter()
        .map(|path| (path, BTreeMap::new()))
        .collect();
    for report in lcov_files(lcov_dir)? {
        let content = py::read_text(&report)?;
        merge_report(&report, &content, &mut coverage)?;
    }
    let missing: Vec<&str> = coverage
        .iter()
        .filter(|(_, counts)| counts.is_empty())
        .map(|(path, _)| path.as_str())
        .collect();
    if !missing.is_empty() {
        return fail(format!("No line measurements for {}", missing.join(", ")));
    }
    let mut output = String::new();
    for (path, counts) in &coverage {
        let _ = writeln!(output, "SF:{path}");
        for (line, hits) in counts {
            let _ = writeln!(output, "DA:{line},{hits}");
        }
        let hit_lines = counts.values().filter(|&&hits| hits > 0).count();
        let _ = writeln!(output, "LF:{}", counts.len());
        let _ = writeln!(output, "LH:{hit_lines}");
        output.push_str("end_of_record\n");
    }
    Ok(output)
}

/// Merge formula LCOV shards and write the combined report to `output`.
pub fn write_report(formula_dir: &Path, lcov_dir: &Path, output: &Path) -> Result<(), Error> {
    let merged = merge_lcov(formula_dir, lcov_dir)?;
    fs::write(output, merged).map_err(|error| py::io_error(&error, &output.to_string_lossy()))
}
