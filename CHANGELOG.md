# Changelog

All notable formula and bottle changes to this tap, newest first, in the style of [Keep a Changelog](https://keepachangelog.com/en/1.1.0/). Formula versions follow the upstream release. The tap itself carries no version number. Prebuilt bottles are published as GitHub releases named `bottles-<formula>-<version>`. Formula version tags use `<formula>-<version>` on the commit that sets the version.

## 2026-12-24

- Updated `australian-tax-calculators` to 2.3.6, `monthly-close-control-plane` to 1.9.0 and `aasb-corpus` to 0.4.4.
- Updated `solomons-sword` to 1.1.2 and `the-exchequer-tally` to 1.0.3. They build from source until bottles for these versions are available.
- Refreshed the 'Tested in CI' table in the README.

## 2026-12-19

- Updated `release-policy` to 0.16.0 and added prebuilt bottles for it on `arm64_tahoe`, `arm64_linux` and `x86_64_linux`.
- Added `aasb-corpus` 0.2.1 and its prebuilt bottles on `arm64_tahoe`, `arm64_linux` and `x86_64_linux`.
- Updated `ozzit` to 3.16.0 and added prebuilt bottles for it on `arm64_tahoe`, `arm64_linux` and `x86_64_linux`.
- Updated `monthly-close-control-plane` to 1.7.0 and added prebuilt bottles for it on `arm64_tahoe`, `arm64_linux` and `x86_64_linux`.
- Refreshed the 'Tested in CI' table in the README, and extended its check to compare each row's bottle cell with the formula's bottle block.
- Updated `australian-tax-calculators` to 2.2.0. It builds from source until bottles for this version are available.
- Updated `aus-accounting-mcp` to 0.16.0, paired with `australian-tax-calculators` 2.2.0. It builds from source until bottles for this version are available.

## 2026-12-17

- Updated `aus-accounting-mcp` to 0.15.1 with `australian-tax-calculators` 2.1.3 and refreshed 6 Python resources. The calculators build from source until matching bottles are available.

## 2026-12-12

- Updated `release-policy` to 0.12.1. It builds from source until bottles for this version are available.
- Updated `tax-radar-au` to 0.13.0.
- Updated `aus-accounting-mcp` to 0.15.0 with the matching `australian-tax-calculators` 2.1.1.
- Added prebuilt bottles for `monthly-close-control-plane` 1.6.1, `review-ready-gate` 1.3.1 and `ozzit` 3.13.0 on `arm64_tahoe`, `arm64_linux` and `x86_64_linux`.

## 2026-12-10

- Updated `monthly-close-control-plane` to 1.5.1.
- Updated `release-policy` to 0.11.0.

## 2026-12-08

- Updated `aus-accounting-mcp` to 0.14.2.
- Updated `monthly-close-control-plane` to 1.3.0.
- Updated `release-policy` to 0.10.0.
- Updated `review-ready-gate` to 1.2.1.
- Updated `tax-radar-au` to 0.12.0 and cleared the previous bottle digests until new bottles are published.

## 2026-12-06

- Updated `release-policy` to 0.9.0.
- Updated `release-policy` to 0.8.0.

## 2026-12-05

- Updated `ozzit` to 3.11.0, which provides 183 functions. The previous bottle digests are cleared until new bottles are published.

## 2026-12-04

- Updated `ozzit` to 3.10.0, which provides 181 functions. The previous bottle digests are cleared until new bottles are published.
- **Added:** `tax-radar-au` 0.11.0, which installs the `tax-radar-au` and `fadden` executables from the PaulGoodman release source.

## 2026-12-03

- Updated `aus-accounting-mcp` to 0.14.0 and its required `australian-tax-calculators` engine to 2.0.0. The engine now provides 179 worksheets.
- Updated `ozzit` to 3.9.0 and `release-policy` to 0.7.0. The `release-policy` formula records the Apache-2.0 licence in that release.

## 2026-11-29

- **Changed:** `monthly-close-control-plane`, `release-policy`, `review-ready-gate`, `solomons-sword` and `the-exchequer-tally`: each `test do` block now runs the tool's real subcommand. No formula version changed.

## 2026-11-26

- **Added:** `aus-accounting-mcp` 0.13.0, built from the PyPI source with its Python resources pinned by sha256. It accepts only the `australian-tax-calculators` version its release pins.
- **Changed:** `australian-tax-calculators` bumped from 1.3.0 to 1.4.0 to match.

## 2026-11-25

- **Added:** `solomons-sword` 1.0.0, `the-exchequer-tally` 1.0.0, `review-ready-gate` 1.1.0, `monthly-close-control-plane` 1.2.0 and `release-policy` 0.5.0.
- **Changed:** `australian-tax-calculators` bumped from 1.2.0 to 1.3.0.
- **Removed:** The bottle block for `australian-tax-calculators` 1.2.0, which the bump made stale. The `bottles-australian-tax-calculators-1.2.0` release remains published.

## 2026-11-24

- **Added:** `ozzit` 3.8.0.
- **Added:** `australian-tax-calculators` 1.2.0.
- **Added:** Bottles for `ozzit` 3.8.0 (`arm64_tahoe` and `x86_64_linux`, release `bottles-ozzit-3.8.0`) and for `australian-tax-calculators` 1.2.0 (release `bottles-australian-tax-calculators-1.2.0`).
