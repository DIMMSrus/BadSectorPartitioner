# BadSector Partitioner

A hard-drive surface scanner that **partitions the drive around bad sectors** — CLI + GUI written in Rust, combining the algorithms of GNU ddrescue, Victoria HDD/SSD, Partition Bad Disk and DiskGenius.

> ⚠️ **Back up first!** Writing a partition table erases the existing one. Never run it on the system drive.

**[Русская версия →](README.ru.md)**

📖 **Full user manual:** [docs/MANUAL.md](docs/MANUAL.md) · [Руководство пользователя (RU)](docs/MANUAL.ru.md)

## Download

Ready-to-run Windows build: **[Releases](../../releases)** — `BadSectorPartitioner-<version>.exe` (portable, no installer). It bundles `smartctl` and its runtime DLLs — nothing else to install.

## GUI (the recommended way)

Run as administrator (the program will show a button if rights are missing), then:

1. **Step 1. Drives** — pick a drive, check its health (S.M.A.R.T. / express diagnostics), see the layout bar.
2. **Step 2. Scan** — find bad sectors (resume from a checkpoint is automatic), watch the surface map and the list of bad regions.
3. **Step 3. Partition plan** — the layout is built automatically around the bad zones; fine-tune margin / min-size with sliders, check the GPT/MBR preview.
4. **Step 4. Apply** — tick the backup checkbox, type **YES**, press *Apply*. The program writes the table and (optionally) formats the new partitions.

The interface is available in **Russian and English** (toggle in the sidebar, remembered in `settings.json`; defaults to the OS UI language).

## Screenshots

| Step 1 — drives & S.M.A.R.T. | Step 2 — surface scan |
|---|---|
| ![Step 1](docs/screenshot_step1.png) | ![Step 2](docs/screenshot_step2.png) |
| **Step 3 — partition plan** | |
| ![Step 3](docs/screenshot_step3.png) | |


## CLI (for advanced use)

A bad-sector scanner + automatic disk partitioning **around** the damaged areas. Written in **Rust** for speed: fast chunk-sized passes, per-sector fallback only where the error is.

### 1. List drives
```bash
./badsector-partitioner list
```

### 2. S.M.A.R.T. triage (uses smartctl)
```bash
sudo ./badsector-partitioner smart --disk /dev/sdb
```
If `Pending (C5) > 0` — do a Refresh/Remap first, then scan.

### 3. Scan (safe Ignore mode)
```bash
# Linux, raw disk (root):
sudo ./badsector-partitioner scan --disk /dev/sdb --sector-size 512 --output scan.json

# Windows, raw disk (as Administrator):
badsector-partitioner.exe scan --disk \\.\PhysicalDrive1 --sector-size 512 --output scan.json

# Test on an image file (no root, good for logic checks):
./badsector-partitioner scan --disk test.img --simulate-bad "204800-204820,300000-300010" --output scan.json
```

Scan options:
- `--chunk-mib 4` — size of the fast chunk
- `--slow-ms 50` — slow-sector threshold
- `--action ignore|refresh|erase` — `refresh`/`erase` **write to the disk** (like Victoria), after a backup only!
- `--resume` — continue from where it stopped

### 4. Partition plan
```bash
./badsector-partitioner plan --scan scan.json --margin-mib 16 --min-partition-mib 100 --output plan.json
```

### 5. Apply (erases the partition table!)
```bash
# Dry run first — see the parted/diskpart scripts:
./badsector-partitioner apply --plan plan.json --disk /dev/sdb --dry-run

# For real (the drive must be unmounted!):
sudo ./badsector-partitioner apply --plan plan.json --disk /dev/sdb --yes-i-know
```

After apply, create file systems:
```bash
sudo mkfs.ext4 /dev/sdb1
sudo mkfs.ext4 /dev/sdb2
# ...
```
On Windows: Disk Management → format the partitions (do **not** "Initialize disk").

## What's inside (algorithms borrowed from modern tools)

| Tool | What is borrowed |
|---|---|
| **GNU ddrescue** | Fast pass in large blocks → trimming/scraping per sector → mapfile for resume. Every sector is tried as few times as possible so as not to finish off a dying drive. |
| **Victoria HDD/SSD** | Good / Slow / Bad surface map by response time. Actions: `Ignore` (map only), `Refresh` (rewrite the same data), `Erase` (zeros → remap into spares). |
| **Partition Bad Disk (PBD)** | The idea itself: scan → isolate bad sectors by partitioning → GPT/MBR. Saving scan results. |
| **DiskGenius** | The "create a partition over the bad area and hide it" method + scan report. |
| **smartmontools / CrystalDiskInfo** | S.M.A.R.T. triage before scanning: `05 Reallocated`, `C5 Pending`, `C6 Uncorrectable`. |
| **badblocks** | The idea of a destructive pattern test (our `Erase` mode). |

### How the scanner works
1. Reads the drive in 4 MiB chunks (configurable). Good chunks go at full speed.
2. If a chunk fails — it re-reads it sector by sector, timing each sector.
3. Classification: `Good` / `Slow` (>50 ms) / `Bad` (read error).
4. Progress is written to a checkpoint every 64 chunks — interrupt and continue with `--resume`.

### How the planner works
1. Bad sectors are grouped into ranges.
2. Each range grows by a **16 MiB margin** in both directions (neighbors degrade too).
3. Boundaries are aligned to **1 MiB** (GPT/4K standard).
4. Partitions are created only in healthy gaps. Bad zones stay **unpartitioned** — a file system will never touch them.
5. If there are >20 zones or >1000 bad sectors — an honest warning: the drive is dying, the split is temporary.

### GPT writing
A built-in writer in pure Rust (no parted/sgdisk): Protective MBR + GPT Header + 128 entries + backup copy at the end of the disk. CRC32 per the spec. Written tables are verified by re-reading before reporting success.

## Build

```bash
# Rust required: https://rustup.rs
cargo build --release
# Binary: ./target/release/badsector-partitioner
```

GUI (Linux host, Windows target):
```bash
rustup target add x86_64-pc-windows-gnu
cargo build --release --features gui --target x86_64-pc-windows-gnu
# Binary: ./target/x86_64-pc-windows-gnu/release/badsector-gui.exe
```

## Limitations (honestly)

- The timeout on a hung sector depends on the OS/driver (like all tools without SCSI PASS THROUGH). On very dying drives use ddrescue for an image.
- Windows: run as Administrator, path `\\.\PhysicalDriveX`.
- Partitioning **does not heal** the drive. If bad sectors keep growing — the drive is dying; use it for unimportant data only.
- SSDs: the method is not needed — an SSD has its own controller and TRIM. This tool is for HDDs.

## Project structure

```
src/
  main.rs       — CLI (clap)
  lib.rs        — module roots
  disk.rs       — raw access: image file / /dev/sdX / PhysicalDrive
  scanner.rs    — ddrescue+Victoria scanner
  planner.rs    — PBD/DiskGenius isolation by partitioning (RU/EN warnings)
  partition.rs  — GPT/MBR writer + parted/diskpart script generators
  smart.rs      — S.M.A.R.T. via smartctl (RU/EN attribute names by ID)
  wininfo.rs    — drives, volumes, layout bar data (partition types RU/EN)
  i18n.rs       — typed RU/EN dictionary, settings.json, OS-language detection
  vendor_bin.rs — embedded smartctl bundle (extracted next to the exe)
  gui/          — eframe/egui GUI (mod.rs screens, widgets.rs, theme.rs)
vendor/         — smartctl.exe + Cygwin DLLs (bundled), app.ico
assets/         — Inter fonts (bundled into the GUI)
```

## License & credits

Released under the **[MIT](LICENSE)** license. Bundled third-party components keep their own licenses:

Bundled third-party components:
- **smartmontools 7.4** (`smartctl.exe` + Cygwin DLLs) — GNU GPL v2+ (`GPL-2.0-or-later`), © smartmontools team. Sources: <https://www.smartmontools.org/>; license text in [COPYING.smartmontools](COPYING.smartmontools). The binaries are unmodified official builds; their pinned SHA-256 and the
  integrity check (`scripts/check_vendor.ps1`, also run in CI) are documented in
  [docs/VENDOR.md](docs/VENDOR.md).
- **Inter** fonts — SIL Open Font License 1.1, © The Inter Project Authors.
  <https://rsms.me/inter/>; license text in [assets/OFL.txt](assets/OFL.txt).

Security policy: [SECURITY.md](SECURITY.md). Change history: [CHANGELOG.md](CHANGELOG.md).

Russian version: [README.ru.md](README.ru.md)
