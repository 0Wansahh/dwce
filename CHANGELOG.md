# Changelog

Semua perubahan penting tercatat di sini, mengikuti [Keep a Changelog](https://keepachangelog.com/).
Format: [SemVer](https://semver.org/).

## [0.4.0] — 2026-11-25

### Added
- Dekompresi **paralel** per gelombang (`for_each_chunk_parallel`, `--jobs N`
  pada `decompress`) — output deterministik, byte-identik dengan serial.
- Perintah `dwce verify`: cek integritas container tanpa menulis file
  (CRC32 per chunk + SHA-256 seluruh data + konsistensi ukuran di index).
- `VerifyReport` (chunk_count, original_size, compressed_size) untuk hasil verify.
- `--version` otomatis dari `Cargo.toml` (`dwce 0.4.0`) via clap.

### Changed
- `decompress_file(input, output)` → `decompress_file(input, output, jobs)`.
- `read_container` memakai positioned read (`read_exact_at`) sehingga header,
  index, dan chunk bisa dibaca paralel tanpa seek/posisi bersama.
- Pemeriksaan struktur: total panjang asli di index harus sama dengan header
  (menangkap index yang terpotong/dirancang buruk).

### Fixed
- Tidak ada regresi: 15 test lulus (10 unit + 5 integrasi), termasuk
  `parallel_decompression_is_deterministic` dan `verify_detects_corruption`.

## [0.3.0] — 2026-11-25

### Added
- Kompresi paralel chunk dengan `rayon` (`--jobs N`, `-j`), default semua core.
- Flag CLI `--jobs` dengan helper `default_jobs()`.
- Bukti determinisme: output paralel byte-identik dengan serial (`cmp`).

### Changed
- `compress_file` kini menerima argumen `jobs` (kompresi paralel).
- `compress_chunk` mengembalikan `(data, len, len_asli, algo_id, crc)`.

### Benchmark (4 core, 200MB)
- `-j1`: 6.04s, RSS 96MB → `-j4`: 3.18s, RSS 366MB (1.9× lebih cepat).

## [0.2.0] — 2026-11-25

### Added
- Format container `.dwce`: header + index + chunk + footer.
- Deteksi korupsi: CRC32 per chunk + SHA-256 seluruh data.
- Data yang tidak terkompresi (store) dibungkus apa adanya (no-worse-than-original).
- Test unit & integrasi untuk roundtrip dan korupsi.

## [0.1.0] — 2026-11-25

### Added
- Fondasi CLI (`compress` / `decompress`) dengan zstd.
- Deteksi tipe file (magic bytes + heuristic) dan pemilihan algoritma adaptif.
