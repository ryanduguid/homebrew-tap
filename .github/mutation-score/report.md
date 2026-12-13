# Mutation score (formula validation)

Measured locally on 2026-12-13 UTC at [a71fc1eded2c47a801a65c217c67093bd5f11f62](https://github.com/ryanduguid/homebrew-tap/commit/a71fc1eded2c47a801a65c217c67093bd5f11f62) · [tools/ci-tools/src/formula.rs](https://github.com/ryanduguid/homebrew-tap/blob/a71fc1eded2c47a801a65c217c67093bd5f11f62/tools/ci-tools/src/formula.rs).

**59.2%** from 16 caught, 11 missed and 0 timed out. Excluded for compilation errors in the mutated source · 4.

Selected tests passed in both the clean run and the baseline · 1.

| Mutation | Outcome |
| --- | --- |
| `src/formula.rs:36:5: replace validate_metadata -> Result<(), Error> with Ok(())` | CaughtMutant |
| `src/formula.rs:36:8: delete ! in validate_metadata` | CaughtMutant |
| `src/formula.rs:39:8: delete ! in validate_metadata` | CaughtMutant |
| `src/formula.rs:49:5: replace is_dotted_version -> bool with true` | CaughtMutant |
| `src/formula.rs:49:5: replace is_dotted_version -> bool with false` | CaughtMutant |
| `src/formula.rs:50:22: replace && with \|\| in is_dotted_version` | CaughtMutant |
| `src/formula.rs:50:17: replace >= with < in is_dotted_version` | CaughtMutant |
| `src/formula.rs:55:5: replace is_prerelease_tag -> bool with true` | CaughtMutant |
| `src/formula.rs:55:5: replace is_prerelease_tag -> bool with false` | MissedMutant |
| `src/formula.rs:60:5: replace version_from_url -> Result<String, Error> with Ok(String::new())` | CaughtMutant |
| `src/formula.rs:60:5: replace version_from_url -> Result<String, Error> with Ok("xyzzy".into())` | CaughtMutant |
| `src/formula.rs:70:29: replace - with + in version_from_url` | CaughtMutant |
| `src/formula.rs:70:29: replace - with / in version_from_url` | CaughtMutant |
| `src/formula.rs:73:12: delete ! in version_from_url` | CaughtMutant |
| `src/formula.rs:76:16: replace == with != in version_from_url` | CaughtMutant |
| `src/formula.rs:79:28: replace && with \|\| in version_from_url` | CaughtMutant |
| `src/formula.rs:79:20: replace == with != in version_from_url` | CaughtMutant |
| `src/formula.rs:79:16: replace + with - in version_from_url` | MissedMutant |
| `src/formula.rs:79:16: replace + with * in version_from_url` | MissedMutant |
| `src/formula.rs:91:5: replace bottle_tags -> Vec<String> with vec![]` | MissedMutant |
| `src/formula.rs:91:5: replace bottle_tags -> Vec<String> with vec![String::new()]` | MissedMutant |
| `src/formula.rs:91:5: replace bottle_tags -> Vec<String> with vec!["xyzzy".into()]` | MissedMutant |
| `src/formula.rs:93:39: replace == with != in bottle_tags` | MissedMutant |
| `src/formula.rs:94:57: replace != with == in bottle_tags` | MissedMutant |
| `src/formula.rs:96:13: replace && with \|\| in bottle_tags` | Unviable |
| `src/formula.rs:96:16: delete ! in bottle_tags` | MissedMutant |
| `src/formula.rs:96:44: replace == with != in bottle_tags` | MissedMutant |
| `src/formula.rs:106:5: replace parse_text -> Result<Formula, Error> with Ok(Default::default())` | Unviable |
| `src/formula.rs:127:5: replace parse -> Result<Formula, Error> with Ok(Default::default())` | Unviable |
| `src/formula.rs:133:5: replace load_dir -> Result<Vec<Formula>, Error> with Ok(vec![])` | MissedMutant |
| `src/formula.rs:133:5: replace load_dir -> Result<Vec<Formula>, Error> with Ok(vec![Default::default()])` | Unviable |

Rust mutation score v1 uses 100 × caught / (caught + missed + timed out), rounded down to one decimal place. No viable mutants gives N/A. Only the named production file is in scope. No extra exclusions.

## Reproduce the measurement

Use a disposable checkout of the measured commit on Linux x86-64 with Rust 1.100.1 and cargo-mutants 27.1.0. The run used default features and offline dependencies.

~~~sh
export CARGO_PROFILE_TEST_DEBUG=0 CARGO_TERM_COLOR=never RUST_TEST_THREADS=1
cd tools/ci-tools
cargo test --locked -p ci-tools --test=formula invalid_formulas
cargo mutants --no-config --no-shuffle --package ci-tools --file src/formula.rs --cargo-arg=--locked --cargo-arg=--test=formula --cargo-test-arg=invalid_formulas --jobs 1 --timeout 90
~~~

## Updates

This is the last verified result for the scope above. To refresh it, run the manual mutation workflow on the default branch, check the evidence and submit the report and badge together for review. A failed run leaves the last verified result in place.
