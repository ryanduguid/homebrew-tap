# Tooling port record

All CI workflow helpers live in the Rust crate [`tools/ci-tools`](tools/ci-tools/Cargo.toml).

## Ported to Rust

- `verify-receipt`, `select-matrix`, `bottle-matrix`, `bump-manifest`, `select-release`, `bump-formula`, `ci-table`, `cited-run-id`, `latest-run-id`: ported from the retired `.github/scripts/` Python helpers (see [`tools/ci-tools/src/lib.rs`](tools/ci-tools/src/lib.rs) for full parity notes).
- `formula-coverage-report` ([`tools/ci-tools/src/coverage.rs`](tools/ci-tools/src/coverage.rs), tested in [`tools/ci-tools/tests/coverage.rs`](tools/ci-tools/tests/coverage.rs)): replaces `.github/coverage/report.rb` in `.github/workflows/coverage.yml`.
  - Parity: merges every `*.lcov` shard under `--lcov-dir` across all `Formula/**/*.rb` files (sorted POSIX paths, numeric-sorted `DA:` lines, `LF:`, `LH:`, `end_of_record\n`), handling CRLF and LF shards and refusing empty formula dirs, unknown `SF:` paths, orphan `DA:` records, malformed `DA:` lines and formulae without measurements.
  - Intentional differences: skips dot-prefixed entries and non-file `*.lcov` entries, does not follow symlinked directories under `Formula/`, parses `DA:` line numbers and hit counts as `u64` with saturating addition (rather than arbitrary-precision Ruby `Integer`), reports unreadable `--formula-dir` as an I/O error and prints a structured error instead of Ruby's `KeyError` for an unknown `SF:` path.

## Retained non-Rust files

- `Formula/*.rb` (Ruby, Constraint 1): Homebrew formula DSL loaded directly by `brew`.
- `.github/coverage/run.rb` (Ruby, Constraint 1): in-process Ruby `Coverage` and `TracePoint` hook injected via `brew ruby -- -r` into each Homebrew formula process.
