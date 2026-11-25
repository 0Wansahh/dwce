# DWCE — DWan Compression Engine

CLI kompresi file adaptif multi-algoritma, ditulis dalam **Rust**.

> **Status: Phase 2 (format container `.dwce`) selesai.** DWCE mengenali jenis
> file, memilih algoritma secara adaptif, dan membungkus hasilnya dalam satu
> container dengan integritas (CRC32 per chunk + SHA-256). Lihat
> `docs/DEVELOPMENT.md` untuk perkembangan dan `docs/ARCHITECTURE.md` untuk desain.

## Fitur

- **`compress`** — deteksi tipe file, lalu kompres adaptif (zstd, level 1–22)
- **`decompress`** — kembalikan file hasil kompresi, terverifikasi SHA-256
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

# Dekompres (output default: nama file asli yang tersimpan di header)
dwce decompress file.txt.dwce

# Tentukan output sendiri
dwce decompress file.txt.dwce -o restored.txt
```

## Contoh Hasil (Phase 2)

**Kompres file log 34.3MB:**

```
$ dwce compress dwce_test.log
Tipe terdeteksi: Text — algoritma: zstd
Ukuran: 34348909 -> 4172307 bytes (rasio 8.23:1, hemat 87.9%)
Chunk: 9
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

## Roadmap

| Phase | Isi | Status |
|-------|-----|--------|
| 0 | Fondasi: CLI + zstd | ✅ Selesai |
| 1 | Deteksi tipe file & pemilihan algoritma adaptif | ✅ Selesai |
| 2 | Format container `.dwce` (header + index + chunk) | ✅ Selesai |
| 3 | Paralelisme, kamus, dedup, benchmark, dokumentasi publik | ⏳ Berikutnya |

## Lisensi

Proyek pribadi — lisensi ditentukan kemudian.
