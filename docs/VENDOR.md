# Vendor binaries: smartmontools and Cygwin runtime

This project does **not** compile smartmontools in. The official Windows binaries are
embedded into the release exe as byte arrays (`src/vendor_bin.rs`), extracted to a
temporary directory at first SMART use, and executed as a **separate process**
(`smartctl --json -a …` with a hard 4-second timeout). Nothing from smartmontools is
linked into this codebase; interaction is strictly at arm's length through its CLI/JSON.

## Licenses

- **smartmontools** — GNU GPL version 2 or later. Its license text ships in this
  repository as `COPYING.smartmontools`. Source code is available from the upstream
  project: <https://www.smartmontools.org> (and its GitHub mirror).
- **Cygwin runtime DLLs** (`cygwin1.dll` and friends) — GPL with the Cygwin linking
  exception; this exact composition (smartctl.exe + these DLLs) is the standard official
  smartmontools Windows distribution.
- Redistribution of these binaries inside this project preserves their original
  licenses verbatim; the MIT license of this repository applies to this repository's
  own code only.

## Pinned SHA-256 (the exact binaries this project was built and tested with, v1.1.2)

| File | SHA-256 | Size, bytes |
|---|---|---|
| smartctl.exe | 7a1d485c69c1d699e9b1bdbaa250749814d2c96166e252d8f6f005287426a4f8 | 831507 |
| cygwin1.dll | 7a7b0e88109ad8e48fffd1f6d2649f98635c50c3305acd5e456e3ccd7e912078 | 3347509 |
| cygstdc++-6.dll | 0596a54463dc1995c004dbdb1a75676a46729ea17047d34c1b02aa2355474adc | 2316819 |
| cygiconv-2.dll | ef60ac449ec718c1724bad21c9e0c9904659ada9644f3ac7ea8ad5d5b8d8140e | 1104915 |
| cygintl-8.dll | f0a4bcb595d5bea1b3172c9df95de94d602c047eaac23d71d570b96ad70299a8 | 203795 |
| cyggcc_s-seh-1.dll | 2aa1cb02f63b828c7fdbf0c23e7cc7832047184913c7d81db5d5102caef0a4eb | 142867 |

If a hash does not match, the fetch script refuses to install the file: a substituted
binary must never reach a disk-handling toolchain.

## How to obtain

Run `scripts/fetch_vendor.ps1` (PowerShell 5+):

- without arguments — verifies the hashes of whatever already lies in `vendor\`;
- with `-Url <official zip>` — downloads the official smartmontools 7.4 Windows zip
  (SourceForge mirror of smartmontools.org, e.g.
  `https://sourceforge.net/projects/smartmontools/files/smartmontools/7.4/smartmontools-7.4-1.win64.zip/download`),
  extracts `smartctl.exe` and the Cygwin DLLs into `vendor\`, then verifies the table above.

The project's own artwork lives in `vendor\` too and IS kept in git (MIT, same as the
code): `app.ico` (embedded into the exe by `build.rs` via windres), `icon.rgba`
(embedded into the GUI by `src/gui/mod.rs` via `include_bytes!`) and `icon.png`
(the source image). Only the third-party `.exe`/`.dll` files are git-ignored.
