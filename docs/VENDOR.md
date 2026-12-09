# Vendored third-party binaries

## Policy (changed 2026-12-09, after the first CI run)

The six third-party binaries are **committed to this repository** under `vendor/`,
each byte-identical to the audited copies listed below. `scripts/check_vendor.ps1`
verifies them locally; the CI workflow verifies them before every build.

Why the binaries are in git instead of being downloaded at build time: the upstream
SourceForge folder for smartmontools 7.4 no longer hosts any win64 package (checked
2026-12-09: only win32 installers, a `.dmg` and source tarballs remain; the 7.5 folder
has the same composition). A fetch-and-verify pipeline would depend on files that do
not exist upstream, so committing the exact audited bytes is the reproducible option.

## Provenance

Official smartmontools 7.4 Windows x64 build, as reported by the binary itself:
`smartctl 7.4 2023-08-01 r5530 [x86_64-pc-cygwin-w10-2004] (cygwin-7.4-1)` —
i.e. `smartctl.exe` plus its standard Cygwin runtime DLLs, the usual composition of
an upstream Windows release.

## Pinned SHA-256

| File | SHA-256 | Bytes |
|---|---|---|
| smartctl.exe | 7a1d485c69c1d699e9b1bdbaa250749814d2c96166e252d8f6f005287426a4f8 | 831507 |
| cygwin1.dll | 7a7b0e88109ad8e48fffd1f6d2649f98635c50c3305acd5e456e3ccd7e912078 | 3347509 |
| cygstdc++-6.dll | 0596a54463dc1995c004dbdb1a75676a46729ea17047d34c1b02aa2355474adc | 2316819 |
| cygiconv-2.dll | ef60ac449ec718c1724bad21c9e0c9904659ada9644f3ac7ea8ad5d5b8d8140e | 1104915 |
| cygintl-8.dll | f0a4bcb595d5bea1b3172c9df95de94d602c047eaac23d71d570b96ad70299a8 | 203795 |
| cyggcc_s-seh-1.dll | 2aa1cb02f63b828c7fdbf0c23e7cc7832047184913c7d81db5d5102caef0a4eb | 142867 |

## How the binaries are used

`src/vendor_bin.rs` embeds `smartctl.exe` and the five Cygwin DLLs into the release exe
via `include_bytes!`; `src/smart.rs` extracts them into a temporary directory at first
SMART use and runs `smartctl --json -a` as a separate process (hard 4 s timeout). The
project never links GPL code.

## Licenses

- **smartmontools**: GPL-2.0-or-later. Full license text: `COPYING.smartmontools` at
  the repository root. Redistribution of the binaries follows GPLv2; upstream sources
  remain available from the smartmontools project.
- **Cygwin runtime DLLs**: GPL with the Cygwin linking exception.
- **Project artwork in `vendor/`** (MIT, same as the code): `app.ico` (embedded into the
  exe by `build.rs` via windres), `icon.rgba` (embedded into the GUI by
  `src/gui/mod.rs` via `include_bytes!`), `icon.png` (the source image):

| File | SHA-256 | Bytes |
|---|---|---|
| app.ico | 7e33ab4cc0e49620fbd04b34bb2049c351dae530347c9e31ad16b70531c3d18f | 117593 |
| icon.png | 83792ad6680f548f529013df5133761afde686abf447edd171d1fedc74fe2c50 | 97272 |
| icon.rgba | 1d8670a8fc544df3a6619b5c6f3bade763d139c47728da0ef23da5e3bb543c49 | 262144 |

## If a hash mismatches

The file is corrupted or substituted. Restore it from git (`git checkout -- vendor`),
re-run `scripts/check_vendor.ps1`, and do not run the tool with unverified third-party
binaries. Suspected substitution of a shipped binary is a security issue — report it
as described in `SECURITY.md`.
