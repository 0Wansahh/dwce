# DWCE — DWan Compression Engine

CLI kompresi file adaptif multi-algoritma, ditulis dalam **Rust**.

> **Status: Phase 4 (release track) selesai.** DWCE mengenali jenis file, memilih
> algoritma secara adaptif, membungkus hasilnya dalam satu container dengan
> integritas (CRC32 per chunk + SHA-256), mengompresi dan mendekompresi chunk
> secara paralel (output deterministik, byte-identik dengan serial), dan bisa
> memverifikasi container tanpa menulis file (`dwce verify`).
> Lihat `docs/DEVELOPMENT.md` untuk perkembangan dan `docs/ARCHITECTURE.md`
> untuk desain.

## Fitur

- **`compress`** — deteksi tipe file, lalu kompres adaptif (zstd, level 1–22)
- **`decompress`** — kembalikan file hasil kompresi, terverifikasi SHA-256
- **`verify`** — cek integritas container `.dwce` tanpa menulis file apa pun
- **Paralel** — kompresi & dekompresi chunk paralel (`--jobs N`, default semua
  core); output byte-identik dengan serial
- **Adaptif** — teks/log dikompresi; data sudah terkompresi (JPEG, PNG, ZIP,
  MP4, ...) disimpan mentah di dalam container (prinsip *no-worse-than-original*)
- **Format `.dwce`** — header + index + chunk + footer; mendukung campuran
  algoritma per chunk (0 = store, 1 = zstd)
- **Integritas** — CRC32 per chunk + SHA-256 seluruh data; korupsi terdeteksi
- **Streaming** — file diproses per chunk (4 MiB), memori terbatas, aman untuk
  file besar
- **Transparan** — selalu cetak tipe terdeteksi, ukuran asli, ukuran hasil, dan rasio

## Instalasi & Build

```bash
cargo build --release
```

Binary ada di `target/release/dwce`.

## Penggunaan

```bash
# Kompres file (output default: <input>.dwce)
dwce compress file.txt

# Tentukan level kompresi (1 = cepat, 22 = maksimal)
dwce compress file.txt --level 22

# Tentukan output sendiri
dwce compress file.txt -o hasil.dwce

# Paralel: tentukan jumlah thread (default: semua core)
dwce compress file.txt --jobs 8
dwce compress file.txt -j 8

# Dekompres (output default: nama file asli yang tersimpan di header)
dwce decompress file.txt.dwce

# Tentukan output sendiri
dwce decompress file.txt.dwce -o restored.txt

# Verifikasi integritas tanpa menulis file (berguna sebelum restorasi arsip)
dwce verify file.txt.dwce
dwce verify file.txt.dwce -j 8
```

## Contoh Hasil (Phase 3)

**Kompres file log 34.3MB (paralel, 8 thread):**

```
$ dwce compress dwce_test.log -j 8
Tipe terdeteksi: Text — algoritma: zstd
Ukuran: 34348909 -> 4172307 bytes (rasio 8.23:1, hemat 87.9%)
Chunk: 9
Thread: 8
Kompres berhasil: dwce_test.log -> dwce_test.log.dwce
```

**Data yang sudah terkompresi (JPEG) disimpan mentah:**

```
$ dwce compress foto.jpg
Tipe terdeteksi: Jpeg — algoritma: store
Ukuran: 524292 -> 524386 bytes (rasio 1.00:1, hemat -0.0%)   # hanya +94 byte overhead
```

Dekompresi diverifikasi identik byte-per-byte (`cmp` tidak menemukan perbedaan),
dan korupsi pada container ditolak (exit 1).

**Paralelisme terukur (200MB, 4 core):** 6.04s (`-j1`) → 3.18s (`-j4`), **1.9×
lebih cepat**, memori 96MB → 366MB (konteks zstd per thread). Hasil `-j1` dan
`-j4` **byte-identik** (`cmp`).

**Verifikasi integritas (Phase 4):**

```
$ dwce verify big.dat.dwce -j 8
Ukuran container: 1000903 bytes
Ukuran asli: 8320000 bytes
Chunk: 2
Thread: 8
Verifikasi OK ✓ (CRC32 per chunk + SHA-256 seluruh data)

$ dwce verify korup.dwce -j 8   # satu byte dibalik
Error: chunk 1 rusak (checksum tidak cocok)   # exit 1
```

Dekompresi paralel menghasilkan output **byte-identik** dengan serial
(uji `parallel_decompression_is_deterministic`: jobs=1 vs jobs=8, `cmp` sama).

## Roadmap

| Phase | Isi | Status |
|-------|-----|--------|
| 0 | Fondasi: CLI + zstd | ✅ Selesai |
| 1 | Deteksi tipe file & pemilihan algoritma adaptif | ✅ Selesai |
| 2 | Format container `.dwce` (header + index + chunk) | ✅ Selesai |
| 3 | Paralelisme chunk, benchmark, dokumentasi publik | ✅ Selesai |
| 4 | Release track: dekompresi paralel, `verify`, `--version`/help | ✅ Selesai |
| 5 | Kamus terlatih, dedup blok | ⏳ Berikutnya |

## Lisensi

Proyek pribadi — lisensi ditentukan kemudian.
