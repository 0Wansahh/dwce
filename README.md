# DWan Compression Engine (DWCE)

**A Rust CLI tool for adaptive, parallel file compression into a self-contained `.dwce` archive format.**

It detects whether a file is text or already-compressed binary data and picks the best algorithm automatically — achieving smaller archives than ZIP while guaranteeing byte-perfect round-trip decompression.

---

## Features

- **Adaptive compression** — text logs/compressible data → zstd; JPEG, PNG, MP4, ZIP etc. already-compressed data → stored raw (never worse than the original)
- **Parallel chunks** — compresses and decompresses 4 MiB chunks concurrently (`--jobs N`, defaults to all CPU cores); output is deterministic and byte-identical to sequential mode
- **Container integrity** — CRC32 per chunk + SHA-256 of the entire payload; corruption is detected instantly with no silent data loss
- **Folder support** — compress/decompress entire directories recursively with `--directory`
- **Verify mode** — check archive integrity without extracting anything (`dwce verify`)
- **Single-file archive** — one `.dwce` file contains everything: header, index, chunks, footer

---

## Build & Install

### Prerequisites

- **Rust toolchain** ≥ 1.80 ([install via rustup](https://rustup.rs/))
- No runtime dependencies required for default (zstd-native) compression

```bash
cargo --version   # must be >= 1.80
```

### Build from source

```bash
git clone https://github.com/0Wansahh/dwce.git
cd dwce

# Production build (LTO, stripped — recommended)
cargo build --release
```

The binary will be at `target/release/dwce`.

### Make it globally available

```bash
# Option A: copy binary to your PATH (requires root)
sudo cp target/release/dwce /usr/local/bin/dwce
sudo chmod +x /usr/local/bin/dwce

# Option B: install directly from source (needs network access)
cargo install --path .
```

After installation, `dwce` works from any directory in your terminal:

```bash
which dwce          # /usr/local/bin/dwce
dwce --version      # dwce 0.4.0
```

### Alternative: run from source tree

No installation needed — just prefix every call with `./`:

```bash
cargo build --release
./target/release/dwce compress --directory ./my-folder/
```

---

## Usage

### General syntax

```
dwce <COMMAND> [OPTIONS] <INPUT>
```

Commands: `compress`, `decompress`, `verify`

---

### `compress` — Compress a file or folder

```bash
# Single file (auto-detect algorithm based on content)
dwce compress report.pdf -o report.dwce

# Maximum zstd compression ratio
dwce compress -l 22 data.bin -o data.dwce

# Force xz algorithm (best ratio; requires system `xz` command installed)
dwce compress -a xz large.log -o large.dwce

# ─── Folder (recursive, Phase 5) ──────────────────────────────
# Compress an entire directory tree into one container
dwce compress --directory ./project/ -o project.dwce

# Decompress later (output name derived from filename by default)
dwce decompress --directory project.dwce
# Creates ./project/ folder in current directory
```

**Options:**

| Flag | Default | Description |
|------|---------|-------------|
| `-o, --output` | `<input>.dwce` | Output archive path |
| `-l, --level` | `19` | Zstd compression level (1 = fast, 22 = best ratio) |
| `-j, --jobs` | *all cores* | Parallel thread count |
| `-a, --algorithm` | *auto* | `zstd` (default, native), `xz` (external tool, best ratio), `store` (no compression) |
| `-d, --directory` | off | Treat input as a folder; recurse all subdirectories |

**Auto-algorithm behavior:**

| File type | Algorithm used |
|-----------|---------------|
| Text, log, CSV, JSON, XML | `zstd` |
| JPEG, PNG, GIF, MP4, PDF, ZIP, BIN | `store` (pass-through) |
| Everything else | `zstd` |

Override with `-a store` if a file gets incorrectly classified.

---

### `decompress` — Restore files from a `.dwce` archive

```bash
# Single file
dwce decompress report.dwce -o report_restored.pdf

# Folder (restores directory structure)
dwce decompress --directory project.dwce -o /home/user/restored_project/
```

**Options:**

| Flag | Description |
|------|-------------|
| `-o, --output` | Destination path (file or folder). Defaults to the original filename/folder stored in the archive header |
| `-j, --jobs` | Parallel thread count for chunk decompression |
| `-d, --directory` | Archive was created from a folder; restore as a directory tree |

---

### `verify` — Check archive integrity (no extraction needed)

```bash
# Verify single file
dwce verify report.dwce

# Parallel verification on large archives
dwce verify --jobs 8 archive.dwce
```

Checks CRC32 of every chunk and SHA-256 of the full payload. Exits `0` on success, prints errors and exits non-zero on corruption.

---

## Comparison with ZIP

A side-by-side benchmark using identical inputs (log-heavy folder, ~76 KB source):

| Tool | Archive size | MD5 match after extract |
|------|-------------|------------------------|
| `zip -r` | 6.9 KB | ✅ Yes |
| `dwce compress -d` | **4.3 KB** | ✅ Yes |

For random/uncompressible binary data both tools perform identically (~350 KB out of 350 KB source), since DWCE switches to `store` mode automatically.

**Why DWCE wins on text/log data:** zstd at level 19 (default) produces better compression ratios than DEFLATE (used by ZIP) on repetitive structured text. For already-compressed media, neither wins because both pass through unchanged.

Both produce **byte-identical** extracted content — verified with MD5 checksums across thousands of files.

---

## Container Format (`*.dwce`)

One `.dwce` file is a self-contained archive. It holds everything needed to reconstruct the original:

```
┌──────────────────────────────────────────┐
│ Header                                    │
│   Magic: "DWCE"                          │
│   Version: 1                              │
│   Original filename                       │
│   Total chunks                            │
│   Payload SHA-256                         │
├──────────────────────────────────────────┤
│ Chunk index (offset + length per chunk)    │
├──────────────────────────────────────────┤
│ Chunk data                                 │
│   Each chunk: optional zstd blob +       │
│   4-byte CRC32 trailer                    │
├──────────────────────────────────────────┤
│ Footer (redundant SHA-256 for safety)     │
└──────────────────────────────────────────┘
```

Key properties:
- **Chunked** — each 4 MiB block carries its own CRC32, enabling partial reads
- **Mixed algorithms** — some chunks zstd-compressed, others raw-stored, inside the same file
- **Seekable metadata** — index at a fixed offset lets tools skip to any chunk quickly
- **Double-hashed** — SHA-256 appears in both header and footer for tamper detection

---

## Project Structure

```
src/
  main.rs        — CLI entry point (clap derive)
  lib.rs         — Public API surface
  selector.rs    — Auto-detect: text vs. already-compressed
  detector.rs    — File-type detection (magic bytes / extension heuristic)
  container.rs   — .dwce writer/reader stream
  dir.rs         — Recursive folder packer (tar stream → .dwce)
tests/
  dir_roundtrip.rs  — Full folder compress→decompress tests
  roundtrip.rs      — Single-file compress→decompress tests
docs/
  ARCHITECTURE.md   — Technical design notes
  DEVELOPMENT.md    — Development history
```

---

## Requirements

| Dependency | Required? | Notes |
|------------|-----------|-------|
| `zstd` crate (native) | ✅ Yes | Used for default compression |
| `rayon` crate | ✅ Yes | Parallel chunk processing |
| `xz` CLI tool | ❌ Optional | Only needed if using `-a xz` |
| Cargo ≥ 1.80 | ✅ Yes | Minimum edition = 2024 |

Run `cargo build --release` once and you're done — no extra packages needed on Linux or macOS.

---

## License

MIT
