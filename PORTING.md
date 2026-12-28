# Tooling port record

All CI workflow helpers live in the Rust crate [`tools/ci-tools`](tools/ci-tools/Cargo.toml).

## Ported to Rust

- `verify-receipt`, `select-matrix`, `bottle-matrix`, `bump-manifest`, `select-release`, `bump-formula`, `ci-table`, `cited-run-id`, `latest-run-id`: ported from the retired `.github/scripts/` Python helpers (see [`tools/ci-tools/src/lib.rs`](tools/ci-tools/src/lib.rs) for full parity notes).

## Retained non-Rust files

- `Formula/*.rb` (Ruby, Constraint 1): Homebrew formula DSL loaded directly by `brew`.
