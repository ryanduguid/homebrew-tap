//! Bottle build matrix selection with explicit and language-based exclusions.

use crate::{Error, py};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

/// Formulae that cannot be bottled (for example, Python virtualenv formulae).
pub const NON_BOTTLEABLE: [&str; 1] = ["aus-accounting-mcp"];

/// Runners that build prebuilt bottles, in matrix order.
pub const BOTTLE_OSES: [&str; 3] = ["macos-latest", "ubuntu-latest", "ubuntu-24.04-arm"];

const PYTHON_VIRTUALENV_MARKER: &str = "Language::Python::Virtualenv";

/// Returns a non-bottleable explanation when `name` or its Ruby source cannot be bottled.
pub fn non_bottleable_reason(name: &str, text: &str) -> Option<&'static str> {
    if NON_BOTTLEABLE.contains(&name) {
        return Some("explicitly listed in NON_BOTTLEABLE");
    }
    if text.contains(PYTHON_VIRTUALENV_MARKER) {
        return Some("contains Language::Python::Virtualenv");
    }
    None
}

/// Whether `text` already declares a `bottle do` block.
pub fn has_bottle_block(text: &str) -> bool {
    text.lines().any(|line| line.trim() == "bottle do")
}

fn ruby_files(formula_dir: &Path) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = fs::read_dir(formula_dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("rb"))
        .collect();
    paths.sort();
    paths
}

fn is_valid_formula_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

/// Resolve `input` (`"all"` or one formula name) against `formula_dir`.
pub fn resolve(formula_dir: &Path, input: &str) -> Result<(String, Vec<String>), Error> {
    let inp = input.trim();
    let mut available = BTreeMap::new();
    for path in ruby_files(formula_dir) {
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .expect("filtered .rb file has UTF-8 stem")
            .to_owned();
        available.insert(stem, py::read_text(&path)?);
    }

    if inp == "all" {
        let selected = available
            .iter()
            .filter(|(name, text)| {
                non_bottleable_reason(name, text).is_none() && !has_bottle_block(text)
            })
            .map(|(name, _)| name.clone())
            .collect();
        return Ok(("all".to_owned(), selected));
    }

    if is_valid_formula_name(inp)
        && let Some(text) = available.get(inp)
    {
        if let Some(reason) = non_bottleable_reason(inp, text) {
            return Err(Error::Failed(format!(
                "formula '{inp}' is not bottleable: {reason}"
            )));
        }
        return Ok((inp.to_owned(), vec![inp.to_owned()]));
    }

    let names: Vec<&str> = available.keys().map(String::as_str).collect();
    Err(Error::Failed(format!(
        "unknown formula '{inp}'; expected 'all' or one of: {}",
        names.join(" ")
    )))
}

/// Format `GITHUB_OUTPUT` lines for `bottles.yml`'s `resolve` job.
pub fn outputs(formula_arg: &str, formulae: &[String]) -> String {
    let items: Vec<String> = formulae
        .iter()
        .flat_map(|formula| {
            BOTTLE_OSES.iter().map(move |os| {
                format!(
                    "{{\"formula\":{},\"os\":{}}}",
                    py::json_str(formula),
                    py::json_str(os)
                )
            })
        })
        .collect();
    format!(
        "matrix={{\"include\":[{}]}}\nhas_work={}\nformula_arg={}\nformulae={}\n",
        items.join(","),
        !formulae.is_empty(),
        formula_arg,
        formulae.join(" ")
    )
}
