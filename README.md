# badsector-partitioner

[Русская версия](README.ru.md) | [License (MIT)](LICENSE) | [Changelog](CHANGELOG.md)

Bad-sector scanner + automatic disk repartitioning **around** bad zones.
Written in **Rust** for speed: fast pass in large chunks, per-sector fallback only where errors occur.
Windows GUI + CLI; Linux CLI.

> ⚠️ **Back up first!** Never run `apply` on a system disk. It rewrites the partition table.
> This tool does **not** repair a disk: it isolates bad areas so a filesystem never touches them.

## GUI (the main way to use it)

Download `badsector-gui.exe` from
[Releases](../../releases) (sources in this repo build the CLI by default; GUI is the `gui` feature).

1. Run as Administrator (the app has a button for that if rights are missing).
2. **Step 1. Disks** — pick a disk and see its health (SMART) and drive kind.
3. **Step 2. Scan** — find bad sectors (optionally with a safety margin), view the
   distribution map and the list of bad zones.
4. **Step 3. Partition plan** — the layout is built automatically around bad zones;
   two plan settings are yours (safety margin around bad zones, minimum partition
   size), and the GPT preview shows the resulting scheme.
5. **Step 4. Apply** — tick the backup checkbox, type `YES`, press Apply.
   The program writes GPT and tells you what to do next.

The three real actions: **Scan** (find bad sectors), **Plan** (compute a layout around them),
**Apply** (write GPT to the disk). Plus saving diskpart/parted scripts for re-application.
The interface switches Russian/English on the fly at every step.

## CLI (for the advanced)

```bash
# List disks
badsector-partitioner list

# SMART triage (needs smartctl from smartmontools, see docs/VENDOR.md)
badsector-partitioner smart --disk \\.\PhysicalDrive1

# Scan (safe Ignore mode; Administrator required for raw disks on Windows)
badsector-partitioner scan --disk \\.\PhysicalDrive1 --sector-size 512 --output scan.json

# Plan (16 MiB margin around every bad zone by default)
badsector-partitioner plan --scan scan.json --margin-mib 16 --output plan.json

# Apply: dry-run first, then for real (disk must be offline/unmounted!)
badsector-partitioner apply --plan plan.json --disk \\.\PhysicalDrive1 --dry-run
badsector-partitioner apply --plan plan.json --disk \\.\PhysicalDrive1 --yes-i-know
```

Scan options: `--chunk-mib 4` (fast chunk size), `--slow-ms 50` (slow-sector threshold),
`--action ignore|refresh|erase` (`refresh`/`erase` **write to the disk** — backup first!),
`--resume` (continue from the last checkpoint stored in `scan.json`).

On Linux use `sudo` and `/dev/sdb`-style paths; for a logic self-test without root:
`scan --disk test.img --simulate-bad "204800-204820,300000-300010"`.

After `apply`, create filesystems on the new partitions (Windows: Disk Management →
**Format**, not “Initialize disk”).

## How it works

**Scanner** (ideas from GNU ddrescue and Victoria HDD/SSD):
1. Reads the disk in 4 MiB chunks (configurable) at full speed.
2. A failed chunk is re-read per sector, each sector timed.
3. Classification: `Good` / `Slow` (>50 ms) / `Bad` (read error).
4. Progress is checkpointed into `scan.json` every 64 chunks — interrupt and `--resume`.

**Planner** (ideas from Partition Bad Disk and DiskGenius):
1. Bad sectors are grouped into ranges.
2. Every range grows by a **16 MiB margin** on both sides (neighbours degrade too).
3. Boundaries align to **1 MiB** (GPT/4K standard).
4. Partitions are created only in healthy gaps; bad zones stay **unpartitioned** forever.
5. More than 20 bad zones or 1000 bad sectors → honest warning: the disk is dying,
   any layout is temporary.

**GPT writer**: pure Rust (no parted/sgdisk) — Protective MBR + GPT header + 128 entries
+ backup header at the end of the disk, CRC32 per specification. `apply` also emits
ready-made diskpart/parted scripts.

**SMART triage** via external `smartctl --json -a` (smartmontools): 05 Reallocated,
C5 Pending, C6 Uncorrectable before you even start scanning.

## Building from source

```bash
# Rust: https://rustup.rs
# 0) vendor binaries are committed under vendor/ (include_bytes! at compile time);
#    verify their integrity:
powershell -ExecutionPolicy Bypass -File scripts/check_vendor.ps1
cargo build --release            # CLI
cargo build --release --features gui   # GUI (egui/eframe)
cargo test                       # unit tests
```

Windows notes: the released exe embeds the app icon via `windres`, which needs the MinGW
toolchain (`gcc-mingw-w64`); MSVC builds work too but without the embedded icon.
The GUI embeds the Inter font (SIL OFL, see `assets/OFL.txt`).
`smartctl` is **not** compiled in: it ships as separate vendored binaries committed under
`vendor/` with pinned SHA-256 (table in `docs/VENDOR.md`); `scripts/check_vendor.ps1`
verifies them, and CI does the same before every build.

## Full scenario for an old disk

1. **Image/backup**: `ddrescue /dev/sdb backup.img backup.log` (or Clonezilla/Macrium).
2. **SMART**: `smart --disk …` — check 05/C5/C6 first.
3. **Scan**: `scan --disk … --output scan.json` (Ignore mode).
4. **Plan**: `plan --scan scan.json` — read the warnings.
5. **Apply**: `--dry-run` first, then `--yes-i-know`.
6. **Format** and verify: `scan` over the new partitions — zero errors expected.

## Limitations (honestly)

- Per-sector timeouts depend on OS/driver (as with any tool without SCSI pass-through).
  For very dead disks, make an image with ddrescue first.
- Windows: Administrator rights and `\\.\PhysicalDriveX` paths required.
- Repartitioning does **not** heal a disk. If bad sectors keep growing, the disk is dying —
  keep only unimportant data on it.
- SSDs do not need this method: they have their own controller and TRIM. This tool is for HDDs.

## Project layout

```
src/
  main.rs        CLI (clap)
  disk.rs        raw access: file image / /dev/sdX / PhysicalDrive
  scanner.rs     ddrescue+Victoria-style scanner
  planner.rs     PBD/DiskGenius-style isolation by repartitioning
  partition.rs   GPT writer + parted/diskpart script generators
  smart.rs       SMART triage through external smartctl
  gui/           egui/eframe interface (RU/EN, feature "gui")
  i18n.rs        localization keys
```

## Third-party software and licenses

- **smartmontools** (`smartctl.exe`, GPL-2.0-or-later): invoked as a separate process,
  never linked; embedded into the release exe as byte arrays and extracted at runtime
  (`src/vendor_bin.rs`); the binaries themselves live in `vendor/` of this repo,
  redistributed with their COPYING — see `docs/VENDOR.md`.
- **Cygwin runtime DLLs** next to `smartctl.exe`: GPL with the Cygwin linking exception,
  standard composition of the official smartmontools Windows build.
- **Inter font** (SIL Open Font License 1.1): `assets/`, license text in `assets/OFL.txt`.
- Ideas and algorithms are attributed in the table above; all code here is original MIT.

## License

MIT © 2026 DIMMS — see [LICENSE](LICENSE).
