<p align="center">
  <picture>
    <source media="(max-width: 600px) and (prefers-color-scheme: light)" srcset=".github/assets/banner-phone-light.svg">
    <source media="(max-width: 600px)" srcset=".github/assets/banner-phone.svg">
    <source media="(prefers-color-scheme: light)" srcset=".github/assets/banner-light.svg">
    <img src=".github/assets/banner.svg" width="100%" alt="Homebrew Tap. Homebrew formulae for Ryan Duguid's tools. Pixel art of a red and gold toolbox with tools sticking out of it beside the Homebrew Tap wordmark in slab-serif block letters.">
  </picture>
</p>

<div align="center">

[![Test Homebrew formulae](https://github.com/ryanduguid/homebrew-tap/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/ryanduguid/homebrew-tap/actions/workflows/ci.yml) [![CodeQL](https://github.com/ryanduguid/homebrew-tap/actions/workflows/codeql.yml/badge.svg?branch=main)](https://github.com/ryanduguid/homebrew-tap/actions/workflows/codeql.yml)

[Install](#install) · [Available formulae](#available-formulae) · [Tested in CI](#tested-in-ci) · [Maintenance](#maintenance) · [Licence](#licence)

</div>

Homebrew formulae and prebuilt bottles for tools published by Ryan Duguid.

## Install

```sh
brew tap ryanduguid/tap
brew install ozzit
brew install australian-tax-calculators
```

Or in one command:

```sh
brew install ryanduguid/tap/ozzit
```

## Available formulae

| Formula | Executable | Description | Source |
| --- | --- | --- | --- |
| `ozzit` | `ozzit` | Native Microsoft Excel LAMBDA functions for Australian financial modelling (`ozzit` CLI plus `ozzit.xlsx`, `oz.txt` and `functions.csv` under `$(brew --prefix)/share/ozzit`) | [ryanduguid/Ozzit](https://github.com/ryanduguid/Ozzit) |
| `australian-tax-calculators` | `australian-tax-calculators` | Deterministic Rust CLI covering 179 bounded Australian tax and superannuation calculation worksheets | [ryanduguid/australian-accounting](https://github.com/ryanduguid/australian-accounting/tree/main/packages/australian-tax-calculators) |
| `aus-accounting-mcp` | `aus-accounting-mcp` | Local MCP server over stdio for Australian accounting reviews, tax and super worksheets and cited retrieval from a configured Markdown folder; the worksheets run its own copy of the `australian-tax-calculators` executable, taken at install time | [ryanduguid/australian-accounting](https://github.com/ryanduguid/australian-accounting/tree/main/apps/aus-accounting-mcp) |
| `solomons-sword` | `solomons-sword` | Division 6 trust allocation, s 100A risk zoning and s 99B review CLI | [ryanduguid/australian-accounting](https://github.com/ryanduguid/australian-accounting/tree/main/packages/solomons-sword) |
| `the-exchequer-tally` | `the-exchequer-tally` | Corporate tax, franking ledger and Division 203 benchmark review CLI | [ryanduguid/australian-accounting](https://github.com/ryanduguid/australian-accounting/tree/main/packages/the-exchequer-tally) |
| `review-ready-gate` | `review-ready` | Offline workpaper completeness and tie-out controls CLI | [ryanduguid/accounting-review-pipeline](https://github.com/ryanduguid/accounting-review-pipeline/tree/main/packages/review-ready-gate) |
| `monthly-close-control-plane` | `close-control` | Offline monthly close controls and review evidence CLI | [ryanduguid/accounting-review-pipeline](https://github.com/ryanduguid/accounting-review-pipeline/tree/main/packages/monthly-close-control-plane) |
| `release-policy` | `release-policy` | Release and review policy validation and workflow initialisation CLI | [ryanduguid/release-policy](https://github.com/ryanduguid/release-policy) |
| `tax-radar-au` | `tax-radar-au`, `fadden` | Provenance-first Commonwealth tax legislation corpus builder (`fadden`) and change-review queue (`tax-radar-au`), with a fabricated sample Act under `$(brew --prefix)/share/tax-radar-au` | [ryanduguid/PaulGoodman](https://github.com/ryanduguid/PaulGoodman) |

## Maintenance

The `Test Homebrew formulae` workflow runs on macOS and Linux for each pull request and push to `main` (the formulae a pull request changes, plus their dependents), and for every formula each Monday and on manual dispatch. To run the same checks locally:

```sh
brew tap ryanduguid/tap
brew style ryanduguid/tap
brew audit --strict --online --formula ryanduguid/tap/<formula>
brew install --build-from-source ryanduguid/tap/<formula>   # or from its bottle, where it has one
brew test ryanduguid/tap/<formula>
```

### Tested in CI

<!-- tested-in-ci:start -->
Last verified against [`Test Homebrew formulae` run #116 (`47635376347`)](https://github.com/ryanduguid/homebrew-tap/actions/runs/47635376347) on `2026-12-06T09:52:02Z` (`main` at `2ec842b`, event `push`, result `success`).

| Formula | Version | Audit | Test | Bottle |
| --- | --- | --- | --- | --- |
| `aus-accounting-mcp` | 0.14.0 | Pass (Ubuntu, macOS) | Pass (Ubuntu, macOS) | Source only |
| `australian-tax-calculators` | 2.0.0 | Pass (Ubuntu, macOS) | Pass (Ubuntu, macOS) | Source only |
| `monthly-close-control-plane` | 1.2.0 | Pass (Ubuntu, macOS) | Pass (Ubuntu, macOS) | Source only |
| `ozzit` | 3.11.0 | Pass (Ubuntu, macOS) | Pass (Ubuntu, macOS) | `arm64_tahoe`, `arm64_linux`, `x86_64_linux` (poured in CI) |
| `release-policy` | 0.9.0 | Pass (Ubuntu, macOS) | Pass (Ubuntu, macOS) | Source only |
| `review-ready-gate` | 1.1.0 | Pass (Ubuntu, macOS) | Pass (Ubuntu, macOS) | Source only |
| `solomons-sword` | 1.0.0 | Pass (Ubuntu, macOS) | Pass (Ubuntu, macOS) | Source only |
| `tax-radar-au` | 0.11.0 | Pass (Ubuntu, macOS) | Pass (Ubuntu, macOS) | `arm64_tahoe`, `arm64_linux`, `x86_64_linux` (poured in CI) |
| `the-exchequer-tally` | 1.0.0 | Pass (Ubuntu, macOS) | Pass (Ubuntu, macOS) | Source only |
<!-- tested-in-ci:end -->

On a pull request, CI compares these rows with the latest completed run on `main` and does not verify the 'Last verified' line, so a citation that is stale, untrue or names a run that does not exist passes there; on pushes to `main`, CI checks that the citation names a real run and that the table lists that run's formulae and versions, so a citation naming no real run fails on `main` after the merge. Change the line only with `ci-table --write`.

Refresh this table from the latest `Test Homebrew formulae` run (`GH_TOKEN` or `GITHUB_TOKEN` required for job logs):

```sh
(cd tools/ci-tools && cargo build --release --locked)
tools/ci-tools/target/release/ci-tools ci-table --repo ryanduguid/homebrew-tap --write
```

- Bump a formula on a new upstream release with the `Bump formula version` workflow (`workflow_dispatch`).
- `aus-accounting-mcp` accepts only the `australian-tax-calculators` version its release pins (1.4.0 for 0.13.0), so bump the 2 together; CI retests a formula's dependents when it changes.
- Stage prebuilt macOS and Linux bottles as draft releases and open an update PR with the `Build and publish Homebrew bottles` workflow (`workflow_dispatch`); `Publish staged Homebrew bottles` publishes the draft release after the bottle block merges to `main`.

Changes are listed in [CHANGELOG.md](CHANGELOG.md). To contribute, read the [contributing guide](https://github.com/ryanduguid/.github/blob/main/CONTRIBUTING.md); to report a vulnerability, follow the [security policy](https://github.com/ryanduguid/.github/blob/main/SECURITY.md).

## Licence

Formula definitions in this tap are licensed under the [Apache License, Version 2.0](LICENSE). Each installed formula carries the licence of its upstream release.

---

<p align="center"><sub>Hello, friend: brew tap, brew install, brew test.<br>Made in Newcastle, Australia by <a href="https://duguid.com.au/">Ryan Duguid</a>.</sub></p>
