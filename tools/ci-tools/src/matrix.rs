//! Formula matrix selection, ported from `ci_workflow_helpers.select_formulae_to_test`.

use crate::{Error, py};
use regex::Regex;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, VecDeque},
    fs,
    path::{Path, PathBuf},
    sync::LazyLock,
};

/// The runners every selected formula is tested on, in matrix order.
pub const EXPECTED_OSES: [&str; 2] = ["ubuntu-latest", "macos-latest"];

static DEPENDS_ON_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"depends_on[\s\x1c-\x1f]+["'](?:[a-z0-9_-]+/[a-z0-9_-]+/)?([a-z0-9_-]+)["']"#)
        .expect("valid pattern")
});

/// `sorted(formula_dir.glob("*.rb"))`; a missing directory matches nothing.
fn ruby_files(formula_dir: &Path) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = fs::read_dir(formula_dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.to_string_lossy().ends_with(".rb"))
        .collect();
    paths.sort();
    paths
}

/// The extant formulae to test: every one when CI itself changed, otherwise the
/// changed ones and everything that depends on them, transitively.
pub fn select(
    formula_dir: &Path,
    changed: &[&str],
    ci_changed: bool,
) -> Result<Vec<String>, Error> {
    let mut available = BTreeMap::new();
    for path in ruby_files(formula_dir) {
        let shown = path.to_string_lossy().into_owned();
        available.insert(py::stem(&shown).to_owned(), py::read_text(&path)?);
    }
    if ci_changed {
        // Every formula is due, so finding none is a fault, not an empty change.
        if available.is_empty() {
            return Err(Error::Failed(format!(
                "no formulae found in {}",
                formula_dir.display()
            )));
        }
        return Ok(available.into_keys().collect());
    }
    let mut dependents: HashMap<&str, BTreeSet<&str>> = HashMap::new();
    for (name, text) in &available {
        for found in DEPENDS_ON_RE.captures_iter(text) {
            let dependency = found.get(1).expect("group 1 always takes part").as_str();
            dependents.entry(dependency).or_default().insert(name);
        }
    }
    let mut visited = BTreeSet::new();
    let mut queue = VecDeque::new();
    for raw in changed {
        let cleaned = py::strip(raw);
        if !cleaned.is_empty() && visited.insert(py::stem(cleaned).to_owned()) {
            queue.push_back(py::stem(cleaned).to_owned());
        }
    }
    while let Some(next) = queue.pop_front() {
        for dependent in dependents.get(next.as_str()).into_iter().flatten() {
            if visited.insert((*dependent).to_owned()) {
                queue.push_back((*dependent).to_owned());
            }
        }
    }
    Ok(available
        .into_keys()
        .filter(|name| visited.contains(name))
        .collect())
}

/// The `matrix` and `has_work` step outputs, as the Python helper wrote them.
pub fn outputs(selected: &[String]) -> String {
    let items: Vec<String> = EXPECTED_OSES
        .iter()
        .flat_map(|os| {
            selected.iter().map(move |name| {
                format!(
                    "{{\"os\": {}, \"formula\": {}}}",
                    py::json_str(os),
                    py::json_str(name)
                )
            })
        })
        .collect();
    format!(
        "matrix={{\"include\": [{}]}}\nhas_work={}\n",
        items.join(", "),
        !items.is_empty()
    )
}
