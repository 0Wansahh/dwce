# Arsitektur DWCE

Dokumen ini menjelaskan desain sistem dan menjadi acuan pengembangan.
Setiap fase mengimplementasikan bagian dari desain ini — lihat `DEVELOPMENT.md`
untuk progres nyata.

## Gambaran Umum

DWCE adalah *adaptive compression pipeline*: ia mengenali jenis file, memilih
algoritma yang paling cocok, lalu mengompresi secara paralel per bagian dan
membungkusnya dalam satu format container.

```
┌─ 1. DETECTOR ────────────────┐
│ Baca magic bytes + heuristic  │  → teks? code? jpeg? png? mp4? zip? biner?
└──────────────┬───────────────┘
┌─ 2. SELECTOR ────────────────┐
│ Pilih algoritma per tipe      │  → zstd? brotli? lzma? store? (matriks)
└──────────────┬───────────────┘
┌─ 3. COMPRESSOR ──────────────┐
│ Pecah file jadi chunk,        │  → serial dulu (Phase 3: paralel rayon),
│ kompres per chunk             │    checksum per chunk
└──────────────┬───────────────┘
┌─ 4. CONTAINER ───────────────┐
│ Tulis format .dwce           │  → header + index + chunks + footer
└──────────────────────────────┘
```

## Prinsip Penting

1. **Single responsibility** — setiap lapisan melakukan satu hal dan hanya itu.
2. **No-worse-than-original** — hasil kompresi tidak pernah lebih besar dari
   aslinya. Data yang sudah terkompresi (JPEG, PNG, MP4, ZIP) *disimpan
   mentah*, bukan dibuang waktunya.
3. **Transparansi** — selalu laporkan ukuran asli, ukuran hasil, dan rasio.
4. **Integritas** — setiap file hasil menyertakan hash SHA-256 dan checksum,
   sehingga korupsi terdeteksi.

## Format Container `.dwce` (Phase 2)

```
[ HEADER ]  magic "DWCE", versi, filename, ukuran asli, hash SHA-256
[ INDEX  ]  daftar chunk → { offset, len, algo_id, ukuran_asli, checksum }
[ CHUNKS ]  blok data terkompresi (bisa campur algoritma per chunk!)
[ FOOTER ]  checksum index + ukuran total
```

Manfaat format ini:
- **Campur algoritma** dalam satu file (chunk A pakai zstd, chunk B pakai store).
- **Dekompresi parsial** — baca chunk tertentu tanpa membuka seluruh file
  (fondasi untuk *random access* di masa depan).
- **Deteksi korupsi** lewat checksum per chunk dan hash SHA-256.

> **Status:** format `.dwce` sudah diimplementasikan di `src/container.rs`
> (Phase 2). Output CLI sekarang `.dwce`, menggantikan raw `.zst` Phase 0.

### Alur Kompresi Paralel (Phase 3)

```
baca input  →  wave berisi `jobs` chunk (4 MiB / chunk, dibaca berurutan)
                    │
                    ▼  par_iter() — 1 chunk per thread
              [zstd | store] per chunk  →  (data, len, len_asli, algo, crc)
                    │
                    ▼  ditulis BERURUTAN (urutan asli dipertahankan)
              index dipatch + hash di-finalisasi  →  file .dwce
```

- **Deterministik**: hasil `--jobs N` **byte-identik** dengan `--jobs 1`
  (terverifikasi dengan `cmp`). Tidak ada non-determinisme.
- **Wave**: baca `jobs` chunk sekaligus, paralelkan, tulis berurutan. Memori
  = O(jobs × CHUNK_SIZE + output), wajar untuk kompresi paralel.
- **Memori per thread**: tiap thread punya konteks zstd sendiri, jadi RSS naik
  seiring `--jobs` (200MB: 96MB → 366MB di 4 thread). Ini trade-off kecepatan
  vs memori yang disengaja; `--jobs` bisa dibatasi.
- **Dekompresi tetap serial** (zstd decode cepat, biasanya terikat I/O) — kandidat
  Phase 4 jika terbukti bottleneck.

## Struktur Modul yang Direncanakan

```
src/
├── main.rs           # entry point (tipis, hanya memanggil library)
├── lib.rs            # root library + definisi CLI + alur
├── detector.rs       # deteksi tipe file (magic bytes + heuristic) ✅
├── selector.rs       # pemilihan algoritma adaptif (matriks) ✅
└── container.rs      # format .dwce: header + index + chunks + footer ✅
```

> Semua modul sudah diimplementasikan. `detector` dan `selector` berasal dari
> Phase 1; `container` dari Phase 2 (menggantikan `compressor.rs` Phase 0 yang
> menghasilkan `.zst` mentah). Tidak ada file kosong / *dead code*.

## Kandidat Algoritma

| Algoritma | Kekuatan | Cocok Untuk |
|-----------|----------|-------------|
| zstd      | cepat + rasio bagus (default) | umum, teks, log |
| brotli    | rasio terbaik untuk teks | HTML, JSON, teks |
| lzma/xz   | rasio maksimal | arsip, data dingin |
| lz4       | sangat cepat | data yang butuh akses cepat |
| store     | tanpa kompresi | data sudah terkompresi |

## Roadmap

| Phase | Isi | Status |
|-------|-----|--------|
| 0 | Fondasi: CLI + zstd | ✅ Selesai |
| 1 | Deteksi tipe & seleksi adaptif | ✅ Selesai |
| 2 | Format container `.dwce` + chunk | ✅ Selesai |
| 3 | Paralelisme, kamus, dedup, benchmark, dokumentasi publik | ⏳ Berikutnya |
