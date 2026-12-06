//! Install receipt checks, ported from `ci_workflow_helpers.verify_install_receipt`.

use crate::{Error, formula, py};
use regex::Regex;
use serde_json::{Map, Value};
use std::{
    fs,
    path::{Path, PathBuf},
};

fn is_symlink(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink())
}

/// Require `path` to be a directory that is not itself a symlink.
fn real_dir<'a>(path: &'a Path, label: &str) -> Result<&'a Path, Error> {
    if is_symlink(path) || !path.is_dir() {
        return Err(Error::Failed(format!(
            "Expected non-symlink {label} directory: {}",
            path.display()
        )));
    }
    Ok(path)
}

/// A receipt value for a message.
fn shown(value: Option<&Value>) -> String {
    value.map_or_else(|| "missing".into(), Value::to_string)
}

/// Check the receipt's `source` names this tap, formula file and version.
fn check_source(source: Option<&Value>, name: &str, version: &str, tap: &str) -> Result<(), Error> {
    let source = match source {
        Some(Value::Object(source)) if source.get("tap").and_then(Value::as_str) == Some(tap) => {
            source
        }
        _ => return Err(Error::Failed(format!("Receipt tap mismatch for {name}"))),
    };
    let path = source.get("path");
    if !matches!(path, Some(Value::String(p)) if py::name(&p.replace('\\', "/")) == format!("{name}.rb"))
    {
        return Err(Error::Failed(format!(
            "Receipt source path mismatch for {name}: {}",
            shown(path)
        )));
    }
    let stable = source
        .get("versions")
        .and_then(Value::as_object)
        .and_then(|versions| versions.get("stable"))
        .and_then(Value::as_str);
    if stable != Some(version) {
        return Err(Error::Failed(format!(
            "Receipt version mismatch for {name}"
        )));
    }
    Ok(())
}

/// Verify the Cellar keg's INSTALL_RECEIPT.json and return whether a bottle was poured.
/// `cellar` is a `py::path_str` path.
pub fn verify(cellar: &str, name: &str, version: &str, tap: &str) -> Result<bool, Error> {
    formula::validate_metadata(name, version)?;
    let cellar = real_dir(Path::new(cellar), "cellar")?;
    // `Path.resolve()` is not strict, and the directory exists.
    let resolved = fs::canonicalize(cellar).unwrap_or(cellar.to_path_buf());
    let formula_dir = resolved.join(name);
    real_dir(&formula_dir, "formula")?;
    let listing_error =
        |error: std::io::Error| py::io_error(&error, &formula_dir.display().to_string());
    let mut entries = fs::read_dir(&formula_dir)
        .map_err(listing_error)?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<Result<Vec<PathBuf>, _>>()
        .map_err(listing_error)?;
    entries.sort();
    if entries.len() != 1 {
        return Err(Error::Failed(format!(
            "Expected 1 version directory under {}, found {}",
            formula_dir.display(),
            entries.len()
        )));
    }
    let ver_dir = real_dir(&entries[0], "version")?;
    let dir_name = py::name(&ver_dir.to_string_lossy()).to_owned();
    let pattern = Regex::new(&format!(r"\A{}(?:_\d+)?\z", regex::escape(version)))
        .expect("an escaped version is a valid pattern");
    if !pattern.is_match(&dir_name) {
        return Err(Error::Failed(format!(
            "Unexpected version directory {dir_name:?} for {name} {version}"
        )));
    }
    let receipt = ver_dir.join("INSTALL_RECEIPT.json");
    if is_symlink(&receipt) || !receipt.is_file() {
        return Err(Error::Failed(format!(
            "Expected non-symlink receipt file: {}",
            receipt.display()
        )));
    }
    let data: Value = serde_json::from_str(&py::read_text(&receipt)?)
        .map_err(|error| Error::Failed(format!("{}: {error}", receipt.display())))?;
    let Value::Object(data) = data else {
        return Err(Error::Failed(format!(
            "Expected JSON object in receipt: {}",
            receipt.display()
        )));
    };
    let poured = poured(&data, &receipt)?;
    check_source(data.get("source"), name, version, tap)?;
    Ok(poured)
}

fn poured(data: &Map<String, Value>, receipt: &Path) -> Result<bool, Error> {
    match data.get("poured_from_bottle") {
        Some(Value::Bool(poured)) => Ok(*poured),
        other => Err(Error::Failed(format!(
            "Invalid poured_from_bottle in {}: {}",
            receipt.display(),
            shown(other)
        ))),
    }
}
