<p align="center">
  <picture>
    <source media="(max-width: 600px) and (prefers-color-scheme: light)" srcset=".github/assets/banner-phone-light.svg">
    <source media="(max-width: 600px)" srcset=".github/assets/banner-phone.svg">
    <source media="(prefers-color-scheme: light)" srcset=".github/assets/banner-light.svg">
    <img src=".github/assets/banner.svg" width="100%" alt="Homebrew Tap. Homebrew formulae for Ryan Duguid's tools. Pixel art of a red and gold toolbox with tools sticking out of it beside the Homebrew Tap wordmark in slab-serif block letters.">
  </picture>
</p>

<div align="center">

[![Test Homebrew formulae](https://github.com/ryanduguid/homebrew-tap/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/ryanduguid/homebrew-tap/actions/workflows/ci.yml)
[![ci-tools coverage](https://codecov.io/gh/ryanduguid/homebrew-tap/graph/badge.svg)](https://codecov.io/gh/ryanduguid/homebrew-tap)
[![Mutation score (formula validation)](https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2Fryanduguid%2Fhomebrew-tap%2Fmain%2F.github%2Fmutation-score%2Fbadge.json)](.github/mutation-score/report.md)<br>
[![Codacy code quality](https://app.codacy.com/project/badge/Grade/901b0b01cbfd4e40a9389ff7dadd9c52)](https://app.codacy.com/gh/ryanduguid/homebrew-tap/dashboard)
[![CodeQL](https://github.com/ryanduguid/homebrew-tap/actions/workflows/codeql.yml/badge.svg?branch=main)](https://github.com/ryanduguid/homebrew-tap/actions/workflows/codeql.yml)
[![dependency status](https://deps.rs/repo/github/ryanduguid/homebrew-tap/status.svg?path=tools/ci-tools)](https://deps.rs/repo/github/ryanduguid/homebrew-tap?path=tools/ci-tools)<br>
[![SLSA build provenance](.github/assets/badges/slsa.svg)](https://github.com/ryanduguid/homebrew-tap/attestations)
[![OpenSSF Scorecard](https://raw.githubusercontent.com/ryanduguid/.github/badges/ryanduguid/homebrew-tap.svg)](https://scorecard.dev/viewer/?uri=github.com/ryanduguid/homebrew-tap)
[![OpenSSF Best Practices](https://www.bestpractices.dev/projects/17342/badge)](https://www.bestpractices.dev/projects/17342)<br>
[![licence: Apache-2.0](.github/assets/badges/licence.svg)](LICENSE)

[Install](#install) · [Available formulae](#available-formulae) · [Tested in CI](#tested-in-ci) · [Maintenance](#maintenance) · [Licence](#licence)

</div>

This Homebrew tap installs 10 open source command line tool packages on macOS and Linux, mostly for Australian accountants and developers. They cover tax and super calculations, Excel financial modelling, month-end and workpaper review, tax legislation and accounting standards search, a local accounting MCP server for AI assistants and release checks.

- **One command each:** install by full name and Homebrew trusts only that formula.
- **Tested:** CI audits and tests each formula on Ubuntu and macOS ([latest recorded run](#tested-in-ci)).
- **Checked downloads:** `ozzit` has prebuilt bottles with build provenance; the other 9 build from source against a recorded SHA-256.

## Install

```sh
brew install ryanduguid/tap/ozzit
brew install ryanduguid/tap/australian-tax-calculators
```

Since Homebrew 6.0.0, a third-party tap must be trusted before its formulae load. Installing by full name taps this repository and trusts only that formula. To install by short name instead, trust the formula first, as the [Tap Trust guide](https://docs.brew.sh/Tap-Trust) explains:

```sh
brew tap ryanduguid/tap
brew trust --formula ryanduguid/tap/ozzit
brew install ozzit
```

### Verify bottle provenance

This tap distinguishes between **attested bottles** and **source-only formulae**:

- **Attested bottles** (prebuilt binaries such as `ozzit`): Homebrew verifies the bottle's GitHub build provenance attestation through the GitHub CLI (`gh`), which requires GitHub CLI authentication. Check your active identity first with `gh auth status`; run `gh auth login` only if it reports you are not logged in to `github.com` or need a different account. Set `HOMEBREW_VERIFY_ATTESTATIONS=1` to verify during installation, or run `brew verify` afterwards:

```sh
brew install gh
gh auth status
# Run only if gh auth status reports you are not logged in to github.com:
gh auth login

HOMEBREW_VERIFY_ATTESTATIONS=1 \
  brew install ryanduguid/tap/ozzit

brew verify ryanduguid/tap/ozzit
```

- **Source-only formulae**: Homebrew builds from the upstream source archive and checks its SHA-256 digest against the checksum recorded in the formula. A matching SHA-256 confirms the downloaded bytes match the formula's recorded digest; it is not a GitHub attestation check and does not independently establish the upstream archive's publisher identity.

## When this tap fits

Use it if you already manage tools with Homebrew and want these updated the same way. The source-only formulae take longer to install because Homebrew builds them with Rust. For Windows, or to avoid a build, check the tool's source repository in the table below for release downloads.

## Available formulae

| Formula | Executable | Description | Source |
| --- | --- | --- | --- |
| `ozzit` | `ozzit` | Native Microsoft Excel LAMBDA functions for Australian financial modelling (`ozzit` CLI plus `ozzit.xlsx`, `oz.txt` and `functions.csv` under `$(brew --prefix)/share/ozzit`) | [ryanduguid/Ozzit](https://github.com/ryanduguid/Ozzit) |
| `australian-tax-calculators` | `australian-tax-calculators` | Deterministic Rust CLI covering 181 bounded Australian tax and superannuation calculation worksheets | [ryanduguid/australian-accounting](https://github.com/ryanduguid/australian-accounting/tree/main/packages/australian-tax-calculators) |
| `aus-accounting-mcp` | `aus-accounting-mcp` | Local native Rust MCP server over stdio for Australian accounting reviews, tax and super worksheets and cited retrieval from a configured Markdown folder | [ryanduguid/australian-accounting](https://github.com/ryanduguid/australian-accounting/tree/main/apps/aus-accounting-mcp) |
| `solomons-sword` | `solomons-sword` | Division 6 trust allocation, s 100A risk zoning and s 99B review CLI | [ryanduguid/australian-accounting](https://github.com/ryanduguid/australian-accounting/tree/main/packages/solomons-sword) |
| `the-exchequer-tally` | `the-exchequer-tally` | Corporate tax, franking ledger and Division 203 benchmark review CLI | [ryanduguid/australian-accounting](https://github.com/ryanduguid/australian-accounting/tree/main/packages/the-exchequer-tally) |
| `review-ready-gate` | `review-ready` | Offline workpaper completeness and tie-out controls CLI | [ryanduguid/MonthEndgame](https://github.com/ryanduguid/MonthEndgame/tree/main/packages/review-ready-gate) |
| `monthly-close-control-plane` | `close-control` | Offline monthly close controls and review evidence CLI | [ryanduguid/MonthEndgame](https://github.com/ryanduguid/MonthEndgame/tree/main/packages/monthly-close-control-plane) |
| `release-policy` | `release-policy` | Release and review policy validation and workflow initialisation CLI | [ryanduguid/release-policy](https://github.com/ryanduguid/release-policy) |
| `tax-radar-au` | `tax-radar-au`, `fadden` | Provenance-first Commonwealth tax legislation corpus builder (`fadden`) and change-review queue (`tax-radar-au`), with a fabricated sample Act under `$(brew --prefix)/share/tax-radar-au` | [ryanduguid/PaulGoodman](https://github.com/ryanduguid/PaulGoodman) |
| `aasb-corpus` | `aasb-corpus` | Offline CLI and SQLite FTS5 index for local Australian Accounting Standards (AASB) PDFs, with source hashes | [PaulGoodman/aasb-corpus](https://github.com/ryanduguid/PaulGoodman/tree/main/aasb-corpus) |

## Maintenance

The `Test Homebrew formulae` workflow runs on macOS and Linux for each pull request and push to `main` (the formulae a pull request changes, plus their dependents), and for every formula each Monday and on manual dispatch. To run the same checks locally:

```sh
brew tap ryanduguid/tap
brew trust ryanduguid/tap
brew style ryanduguid/tap
brew audit --strict --online --formula ryanduguid/tap/<formula>
brew install --build-from-source ryanduguid/tap/<formula>   # or from its bottle, where it has one
brew test ryanduguid/tap/<formula>
```

### Tested in CI

Codecov measures the Rust tools in `tools/ci-tools`. Homebrew checks each changed formula on Ubuntu and macOS.

<!-- tested-in-ci:start -->
Last verified against [`Test Homebrew formulae` run #465 (`52977393970`)](https://github.com/ryanduguid/homebrew-tap/actions/runs/52977393970) on `2026-12-31T13:58:22Z` (`main` at `11aad5b`, event `push`, result `success`).

| Formula | Version | Audit | Test | Bottle |
| --- | --- | --- | --- | --- |
| `aasb-corpus` | 0.5.0 | Pass (Ubuntu, macOS) | Pass (Ubuntu, macOS) | Source only |
| `aus-accounting-mcp` | 1.0.2 | Pass (Ubuntu, macOS) | Pass (Ubuntu, macOS) | Source only |
| `australian-tax-calculators` | 2.3.8 | Pass (Ubuntu, macOS) | Pass (Ubuntu, macOS) | Source only |
| `monthly-close-control-plane` | 2.2.0 | Pass (Ubuntu, macOS) | Pass (Ubuntu, macOS) | Source only |
| `ozzit` | 3.17.0 | Pass (Ubuntu, macOS) | Pass (Ubuntu, macOS) | `arm64_tahoe`, `arm64_linux`, `x86_64_linux` (poured in CI) |
| `release-policy` | 0.21.0 | Pass (Ubuntu, macOS) | Pass (Ubuntu, macOS) | Source only |
| `review-ready-gate` | 1.5.1 | Pass (Ubuntu, macOS) | Pass (Ubuntu, macOS) | Source only |
| `solomons-sword` | 1.1.2 | Pass (Ubuntu, macOS) | Pass (Ubuntu, macOS) | Source only |
| `tax-radar-au` | 0.19.0 | Pass (Ubuntu, macOS) | Pass (Ubuntu, macOS) | Source only |
| `the-exchequer-tally` | 1.0.4 | Pass (Ubuntu, macOS) | Pass (Ubuntu, macOS) | Source only |
<!-- tested-in-ci:end -->

On a pull request, CI compares these rows with the latest completed run on `main` and does not verify the 'Last verified' line, so a citation that is stale, untrue or names a run that does not exist passes there; on pushes to `main`, CI checks that the citation names a real run and that the table lists that run's formulae and versions, so a citation naming no real run fails on `main` after the merge. Change the line only with `ci-table --write`.

Refresh this table from the latest `Test Homebrew formulae` run (`GH_TOKEN` or `GITHUB_TOKEN` required for job logs):

```sh
(cd tools/ci-tools && cargo build --release --locked)
tools/ci-tools/target/release/ci-tools ci-table --repo ryanduguid/homebrew-tap --write
```

- Bump a formula on a new upstream release with the `Bump formula version` workflow (`schedule` runs daily for the 10 Rust CLI formulae; `workflow_dispatch` supports manual bumps). Store `TAP_PR_TOKEN` in the `tap-pr-automation` GitHub Environment restricted to `main`, rather than as an unscoped repository secret.
- Stage prebuilt macOS and Linux bottles as draft releases and open an update PR with the `Build and publish Homebrew bottles` workflow (`workflow_dispatch`); `Publish staged Homebrew bottles` publishes the draft release after the bottle block merges to `main`.
- Automated bump and bottle workflows open unsigned drafts. To meet the signed commit requirement on `main`:
  1. Verify the version, source URL and checksum against the release. Check any staged bottles.
  2. Start a branch from `main` and copy the verified changes.
  3. Compare the result with the draft. Sign the commit and open a replacement draft linking the original.
  4. Check the audit and install results before marking the replacement ready. After it merges, close the original draft.

Changes are listed in [CHANGELOG.md](CHANGELOG.md). To contribute, read the [contributing guide](https://github.com/ryanduguid/.github/blob/main/CONTRIBUTING.md); to report a vulnerability, follow the [security policy](https://github.com/ryanduguid/.github/blob/main/SECURITY.md).

## Licence

Formula definitions in this tap are licensed under the [Apache License, Version 2.0](LICENSE). Each installed formula carries the licence of its upstream release.

---

<p align="center"><sub>Hello, friend: brew tap, brew install, brew test.<br>Made in Newcastle, Australia by <a href="https://duguid.com.au/">Ryan Duguid</a>.</sub></p>
