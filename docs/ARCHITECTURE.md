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
│ Pecah file jadi chunk,        │  → paralel (rayon), checksum per chunk
│ kompres per chunk             │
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
- **Campur algoritma** dalam satu file (chunk A pakai zstd, chunk B pakai lzma).
- **Dekompresi parsial** — baca chunk tertentu tanpa membuka seluruh file
  (fondasi untuk *random access* di masa depan).
- **Deteksi korupsi** lewat checksum dan hash.

> **Catatan Phase 0:** output saat ini masih *raw zstd stream* dengan ekstensi
> `.zst`. Format container `.dwce` di atas baru diimplementasikan di Phase 2.

## Struktur Modul yang Direncanakan

```
src/
├── main.rs           # entry point (tipis, hanya memanggil library)
├── lib.rs            # root library + definisi CLI
├── compressor.rs     # lapisan algoritma (Phase 0: zstd)
├── detector.rs       # deteksi tipe file (Phase 1: magic bytes + heuristic) ✅
├── selector.rs       # pemilihan algoritma adaptif (Phase 1: matriks) ✅
└── container.rs      # format .dwce (Phase 2)
```

> `compressor.rs`, `detector.rs`, dan `selector.rs` sudah diimplementasikan.
> `container.rs` menyusul di Phase 2 — jangan dibuat sebagai file kosong
> (menghindari *dead code*).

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
| 2 | Format container `.dwce` + chunk | ⏳ Berikutnya |
| 3 | Paralelisme, kamus, dedup, benchmark, dokumentasi publik | ⏳ |
