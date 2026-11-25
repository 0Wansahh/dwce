# DWCE — DWan Compression Engine

CLI kompresi file adaptif multi-algoritma, ditulis dalam **Rust**.

> **Status: Phase 1 (deteksi tipe & seleksi adaptif) selesai.** DWCE mengenali
> jenis file dan memilih algoritma secara adaptif; data yang sudah terkompresi
> dilewati agar tidak membengkak. Lihat `docs/DEVELOPMENT.md` untuk
> perkembangan dan `docs/ARCHITECTURE.md` untuk desain.

## Fitur

- **`compress`** — deteksi tipe file, lalu kompres adaptif (zstd, level 1–22)
- **`decompress`** — kembalikan file hasil kompresi
- **Adaptif** — teks/log dikompresi; data sudah terkompresi (JPEG, PNG, ZIP,
  MP4, ...) dilewati agar tidak membengkak (prinsip *no-worse-than-original*)
- **Streaming** — file tidak dimuat penuh ke memori, aman untuk file besar
- **Transparan** — selalu cetak tipe terdeteksi, ukuran asli, ukuran hasil, dan rasio

## Instalasi & Build

```bash
cargo build --release
```

Binary ada di `target/release/dwce`.

## Penggunaan

```bash
# Kompres file (output default: <input>.zst)
dwce compress file.txt

# Tentukan level kompresi (1 = cepat, 22 = maksimal)
dwce compress file.txt --level 22

# Tentukan output sendiri
dwce compress file.txt -o file.txt.dwce

# Dekompres (output default: <input> tanpa .zst)
dwce decompress file.txt.zst
```

## Contoh Hasil (Phase 0)

File log 34.3MB dikompres level 19:

```
Ukuran: 34342337 -> 4028935 bytes (rasio 8.52:1, hemat 88.3%)
```

Dekompresi diverifikasi identik byte-per-byte (`cmp` tidak menemukan perbedaan).

## Roadmap

| Phase | Isi | Status |
|-------|-----|--------|
| 0 | Fondasi: CLI + zstd | ✅ Selesai |
| 1 | Deteksi tipe file & pemilihan algoritma adaptif | ✅ Selesai |
| 2 | Format container `.dwce` (header + index + chunk) | ⏳ Berikutnya |
| 3 | Paralelisme, kamus, dedup, benchmark, dokumentasi publik | ⏳ |

## Lisensi

Proyek pribadi — lisensi ditentukan kemudian.
