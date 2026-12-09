# BadSector Partitioner — User Manual

*Version 1.1.3 · Interface: English / Russian*

---

## 1. What this program is for

**BadSector Partitioner** is a utility for "rehabilitating" hard disk drives (HDDs) that show read errors caused by **bad (unreadable) sectors**.

The program does two things:

1. **Scans the drive surface** — reads the entire drive from start to end and finds every problem sector: fully unreadable ("bad") ones and suspiciously slow ("slow") ones.
2. **Partitions the drive around the found defects** — writes a new partition table (GPT or MBR) so that no partition ever lands on a bad zone. Defective areas, plus a safety margin, stay **unpartitioned**, and a file system will never touch them.

The result: the drive becomes usable again — data lives only in healthy areas and stops "vanishing" when the drive head hits a defect.

**What the program does NOT do (honestly):**
- ❌ **Does not recover data.** If a file was already written to a bad sector, it is gone. This tool prepares a drive for further use; it is not a file "resurrector".
- ❌ **Does not heal the drive physically.** Bad sectors remain — they are simply cut out of the file system's view. If the number of bad sectors keeps growing, the drive is dying: copy your data to a new one.
- ❌ **Not intended for SSDs** — solid-state drives have their own controller and block remapping; the method is unnecessary and useless there.

---

## 2. Important warnings — read before running

| ⚠️ | Explanation |
|---|---|
| **Writing the table erases the old one** | The "Apply" step fully replaces the drive's partition table. All former volumes and data become inaccessible. **Copy important files to another drive first.** |
| **Never run it on the system drive** | The drive Windows is installed on is re-imaged only by reinstalling the OS. The program warns you, but the responsibility is yours. |
| **Administrator rights are required** | The program reads and writes the disk directly, bypassing the file system. Without admin rights, scanning and writing are disabled (a "Run as admin" button will appear). |
| **Refresh/Erase modes write to the disk** | By default the scan is read-only (Ignore). "Refresh" (re-write the sector's data in place) and "Erase" (write zeros → the drive remaps the sector into spares) **modify sector contents**. Use them only after a backup. |

---

## 3. System requirements and installation

- **OS:** Windows 10 / 11, 64-bit (x86-64).
- **Rights:** administrator (for disk access).
- **Installation:** none needed. `BadSectorPartitioner-1.1.3.exe` is a portable single file: put it in any folder and run it.
  - On first start the program unpacks the bundled `smartctl` (from smartmontools 7.4) into `%LOCALAPPDATA%\BadSectorPartitioner\` — nothing to download.
- A **Linux** version builds from sources (`cargo build --release`); the CLI works with `/dev/sdX` devices and image files. A ready-made Linux GUI build is not distributed — build from source.

Program settings live next to the exe in `badsector_data/settings.json` (UI language). The language is switched by the **RU | EN** toggle in the sidebar header.

---

## 4. Quick start: step by step in the GUI

The workflow is a four-step wizard (steps in the left sidebar; you cannot skip ahead):

### Step 1 "Drives" — pick a drive and assess its health

- The list shows every physical drive: model, size, bus type (NVMe / SATA / USB), volume letters and a **layout bar** with the current partitions.
- Click **"Passport / S.M.A.R.T."** on a drive card — a window opens with details: health ("S.M.A.R.T. is fine" / warnings), the attribute table, counts of reallocated and pending sectors.
  - Red flags in S.M.A.R.T.: `05 Reallocated` or `C5 Pending` > 0 — the drive already has bad sectors; it is a candidate for scanning and defect isolation. `C6 Uncorrectable > 0` — the drive is in poor shape; copy your data first.
  - If the S.M.A.R.T. table is unavailable (some USB bridges do not pass it through), the window shows the reason; scanning is still possible.
- Double-click a drive card to proceed to the scan.

### Step 2 "Surface scan" — find every defect

- Choose **how to handle problem sectors**:
  - **Ignore** (default, safe) — read only and build the map. Nothing is written to the drive.
  - **Refresh** — re-read the problem sector and write its data back (fixes "hanging" sectors when the data is intact but the controller cached an error).
  - **Erase** — write zeros into problem sectors (the drive remaps them into spares). **The data in those sectors will be erased.**
- **Fast-pass chunk size** (default 4 MB): larger — faster; smaller — more accurate on dying drives.
- **Progress is saved automatically** (checkpoint): you can stop the scan ("Stop scanning"), close the program and resume later — the "Resume the previous scan" checkbox picks the checkpoint up.
- Result: read percentage, Bad/Slow counters, the **drive surface map** (green/orange/red squares) and scan time.

### Step 3 "Partition plan" — build the new drive geometry

The program proposes a plan on its own: bad zones are merged into regions, each grows by a **safety margin** and gets aligned; partitions are placed only in healthy gaps.

Settings (defaults are usually fine):
- **Margin around bad zones** (default 16 MB) — neighbors of a defect tend to degrade too; the margin keeps them out of partitions.
- **Min. partition size** (default 100 MB) — avoid tiny slivers between zones.
- **Table:** **GPT** (modern, no limits) or **MBR** (compatibility, up to 4 partitions, drives up to 2 TB). Defaults to the drive's current partition style.
- **After writing, format the created partitions** (enabled) — creates quick NTFS volumes with labels from the plan; drive letters are assigned automatically. If disabled — partitions stay "raw" and you format them yourself (see §5).

If there are more than 20 bad zones or more than 1000 bad sectors, the program honestly warns: **the drive is actively dying**, partitioning is only a temporary measure.

### Step 4 "Apply" — write the table (irreversible!)

The screen shows exactly what will happen: the old table is replaced, former volumes become inaccessible, partitions are formatted (if enabled).

To unlock the button:
1. Tick **"I have saved a backup of all important data on this drive"**.
2. Type **YES** (in the Russian interface — **ДА**).
3. Press "Apply".

After writing you get a summary: created partitions, sizes, format results, and the diskpart/parted scripts (saved next to the exe — you can inspect what was done). Press "Re-check S.M.A.R.T." to verify the drive with its new layout.

---

## 5. If formatting was disabled — how to format manually

1. `Win + X` → **Disk Management**.
2. The drive shows partitions **without a file system** plus a small unallocated region (that is the defect isolation — do not touch it).
3. Right-click a partition → **Format** → NTFS → a label of your choice.
4. Do **NOT** click "Initialize disk" — the drive is already initialized by the program; initializing would erase the freshly written table.

---

## 6. Command-line reference (CLI)

The CLI is the same engine without the GUI. Handy for scripts, servers and image files. Run from a terminal: `badsector-partitioner <command> [options]`.

### `list` — list drives
Shows physical drives and their paths. Windows: a drive path is `\\.\PhysicalDrive<N>`; Linux: `/dev/sdX`.

### `layout --disk <path>` — current partitioning
Partitions, volumes, letters, free space — like Disk Management.

### `smart --disk <path>` — S.M.A.R.T. triage
Health summary and key attributes (05/C5/C6) via smartctl.

### `scan` — surface scan

| Option | Default | Description |
|---|---|---|
| `--disk <path>` | — | Drive or image file. |
| `--sector-size <bytes>` | `512` | Sector size. |
| `--chunk-mib <MiB>` | `4` | Fast-pass chunk size. |
| `--slow-ms <ms>` | `50` | "Slow" sector threshold. |
| `--action ignore\|refresh\|erase` | `ignore` | Action on a find (`refresh`/`erase` write to the disk!). |
| `--output <file>` | `scan.json` | Scan report ("mapfile"). |
| `--resume` | off | Continue from the checkpoint (reads `--output`). |
| `--read-only` | off | Force read-only open. |
| `--simulate-bad "1000-1010,5000"` | — | Test-only, on an image: simulate bad LBAs. |

### `plan` — build a partition plan from a scan report

| Option | Default | Description |
|---|---|---|
| `--scan <file>` | `scan.json` | Scan report. |
| `--margin-mib <MiB>` | `16` | Margin around each bad zone. |
| `--min-partition-mib <MiB>` | `100` | Minimum partition size. |
| `--align-mib <MiB>` | `1` | Boundary alignment. |
| `--output <file>` | `plan.json` | Partition plan. |

### `apply` — write the plan to the drive (erases the table!)

| Option | Default | Description |
|---|---|---|
| `--plan <file>` | `plan.json` | Partition plan. |
| `--disk <path>` | — | Drive (must match the plan's drive). |
| `--sector-size <bytes>` | `512` | Sector size. |
| `--yes-i-know` | off | Confirmation: "I know the data will be erased". Without it nothing is written. |
| `--dry-run` | off | Show the scripts only, write nothing. |
| `--disk-number <N>` | `1` | Drive number for the diskpart script (Windows). |

Always try `--dry-run` first: it shows the generated scripts and partition boundaries without touching the drive.

---

## 7. FAQ

**Can I interrupt the scan?**
Yes. Progress is saved automatically; resume later — via the "Resume the previous scan" checkbox in the GUI, or `--resume` in the CLI.

**The drive is connected over USB — will it work?**
Yes, SATA/IDE→USB bridges usually allow reading and partitioning. But some bridges do not pass the S.M.A.R.T. table — the passport window shows the reason, while the scan stays available.

**After partitioning the drive "shrank" by a couple hundred MB — where did it go?**
That is the defect isolation with its margin: those areas are deliberately not given to any partition. GPT also always has service areas.

**Windows does not see a partition after writing.**
If formatting was disabled, the partition is "raw": format it in Disk Management (see §5). If the drive is not visible on another PC — do not re-initialize it; check Disk Management first.

**Which drive must I never process?**
The one your operating system is installed on. And any drive whose backup has not been made yet.

**How is this different from Victoria / DiskGenius?**
Nothing secret: it implements the same well-known techniques (a surface map like Victoria, defect isolation by partitioning like PBD/DiskGenius, chunked passes like ddrescue) as free, ad-free open source. The comparison table is in the README.

---

## 8. Limitations (honest)

- **The timeout on a hung sector** depends on the OS and its driver (the program does not use SCSI PASS THROUGH). On very dying drives the scan takes a while; to rescue data, image the drive with ddrescue first.
- Partitioning **does not heal** the drive: if bad sectors keep appearing, copy your data to a new drive and retire this one.
- The method targets **HDDs**; SSDs do not need it.
- Post-write formatting is a quick format, like Windows' own tools: it does not verify the surface (the scan already did).

---

## 9. License and credits

The program is released under the **MIT** license. Bundled: Inter fonts (OFL 1.1) and the unmodified `smartctl` 7.4 binary from smartmontools (GPL-2.0+); license texts are in the repository root (`LICENSE`, `COPYING.smartmontools`) and in the README.

*This manual matches the behavior of version 1.1.3.*
