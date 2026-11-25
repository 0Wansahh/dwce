# Log Perkembangan DWCE

Dokumen ini mencatat perkembangan project secara transparan: apa yang sudah
dibangun, bukti bahwa ia bekerja, dan apa yang dikerjakan berikutnya.
Diperbarui setiap ada perubahan.

## Ringkasan Status

- **Phase aktif:** Phase 1 (deteksi tipe & seleksi adaptif) — **selesai** ✅
- **Phase berikutnya:** Phase 2 (format container `.dwce` + chunk)
- **Kualitas:** build bersih, 9 test lolos (4 unit + 5 integrasi), `cargo clippy` bersih
- **Hasil nyata:** 34.3MB log → 4.0MB (rasio **8.52:1**, hemat 88.3%)
- **Perilaku adaptif:** JPEG/ZIP terdeteksi & kompresi dilewati (tidak membengkak) ✅

---

## Phase 0 — Fondasi (Selesai)

### Tujuan
Proyek Cargo berdiri, CLI dengan subcommand `compress`/`decompress`, satu
algoritma (zstd) yang benar-benar berfungsi.

### Yang Dibangun

| File | Peran |
|------|-------|
| `Cargo.toml` | dependensi: `clap` (CLI), `zstd`, `anyhow` (error), `tempfile` (test) |
| `src/main.rs` | entry point tipis — hanya memanggil library |
| `src/lib.rs` | definisi CLI (`clap` derive) + logika dispatch + laporan rasio |
| `src/compressor.rs` | kompres/dekompres zstd streaming (memori konstan) |
| `tests/roundtrip.rs` | 2 test integrasi: teks & biner, roundtrip harus identik |
| `README.md` | ringkasan project + cara pakai |
| `docs/ARCHITECTURE.md` | desain sistem (4 lapisan, format `.dwce`, roadmap) |
| `docs/DEVELOPMENT.md` | dokumen ini |

### Keputusan Desain

- **Streaming** (`BufReader`/`BufWriter` + `io::copy`): file besar tidak dimuat
  penuh ke memori — ini yang membuat target file 100MB+ aman.
- **Output Phase 0 masih raw zstd (`.zst`)**, bukan `.dwce`. Format container
  baru datang di Phase 2 — tidak membuat struktur file fiktif lebih dulu.
- **Error via `anyhow`**: pesan error berantai, mudah dilacak.
- **Modul detector/selector/container belum dibuat** karena belum ada
  fungsinya — menghindari *dead code*. Struktur finalnya sudah dicatat di
  `ARCHITECTURE.md`.

### Verifikasi (Bukti Nyata)

**1. Test otomatis** — `cargo test`:

```
running 2 tests
test compress_decompress_roundtrip_text ... ok
test compress_decompress_roundtrip_binary ... ok
test result: ok. 2 passed; 0 failed
```

**2. Uji CLI end-to-end** dengan file log 34.3MB (level 19):

```
$ dwce compress /tmp/dwce_test.log
Ukuran: 34342337 -> 4028935 bytes (rasio 8.52:1, hemat 88.3%)
Kompres berhasil: /tmp/dwce_test.log -> /tmp/dwce_test.log.zst

$ dwce decompress /tmp/dwce_test.log.zst
Dekompres berhasil: /tmp/dwce_test.log.zst -> /tmp/dwce_test_restored.log

$ cmp /tmp/dwce_test.log /tmp/dwce_test_restored.log
# tidak ada output → file IDENTIK byte-per-byte ✓
```

### Catatan Jujur soal Rasio 10:1

Rasio 8.52:1 di atas dicapai pada data log sintetis (34MB). Target iklan 10:1
hanya tercapai konsisten pada data yang lebih repetitif (log asli, kode,
teks). Untuk data biner arbitrer, rasio mendekati 1:1 — ini batas informasi,
bukan kekurangan implementasi. Lihat `ARCHITECTURE.md` § "Prinsip Penting"
(no-worse-than-original).

---

## Phase 1 — Deteksi Tipe & Seleksi Adaptif (Selesai)

### Tujuan
DWCE mengenali jenis file (teks, gambar, arsip, biner) dan memilih algoritma
secara adaptif. Data yang sudah terkompresi tidak dibuang waktunya
(prinsip *no-worse-than-original*).

### Yang Dibangun

| File | Peran |
|------|-------|
| `src/detector.rs` | deteksi jenis file via magic bytes + heuristic teks |
| `src/selector.rs` | matriks pemilihan algoritma per tipe (`Zstd` / `Store`) |
| `tests/detection.rs` | 3 test integrasi perilaku adaptif via binary |
| `src/lib.rs` | alur kompresi: detect → select → compress/skip |

### Perilaku Adaptif

| Jenis file terdeteksi | Algoritma | Hasil |
|-----------------------|-----------|-------|
| Teks / kode / log | `Zstd` | dikompresi (rasio bagus) |
| Biner arbitrer | `Zstd` | dikompresi |
| JPEG / PNG / GIF / ZIP / GZIP / BZIP2 / XZ / MP4 | `Store` | **dilewati**, tanpa output, file asli tidak diubah |

### Verifikasi (Bukti Nyata)

**1. Test otomatis — 9 test lolos** (4 unit + 5 integrasi):

```
running 4 tests (unit: detector + selector)  ... ok
running 3 tests (tests/detection.rs)          ... ok
running 2 tests (tests/roundtrip.rs)          ... ok
```

**2. Uji CLI end-to-end — perilaku adaptif:**

```
$ dwce compress foto.jpg
Tipe terdeteksi: Jpeg — data sudah terkompresi.
Kompresi dilewati (prinsip no-worse-than-original); tidak ada output dibuat.

$ dwce compress arsip.zip
Tipe terdeteksi: Zip — data sudah terkompresi.
Kompresi dilewati (prinsip no-worse-than-original); tidak ada output dibuat.

$ dwce compress dwce_test.log
Ukuran: 34342337 -> 4028935 bytes (rasio 8.52:1, hemat 88.3%)
Kompres berhasil (zstd, level 19): dwce_test.log -> dwce_test.log.zst
```

### Keputusan Desain

- **Store tidak membuat output** — kalau data sudah terkompresi, DWCE
  melapor dan berhenti, tidak menyalin atau mengubah apa pun. Lebih jujur
  daripada membuat salinan yang tidak bisa didekompres.
- **Detector baca sampel 4KB**, bukan seluruh file — murah dan cukup untuk
  magic bytes + heuristic teks.
- **Deteksi dipisah** menjadi `detect(path)` dan `detect_bytes(sample)`
  supaya logika deteksi bisa diuji tanpa file di disk.

---

## Backlog / Phase Berikutnya

### Phase 2 — Format Container `.dwce`

- [ ] `container.rs`: header + index + chunks + footer
- [ ] Campur algoritma dalam satu file
- [ ] Checksum & hash SHA-256 untuk integritas
- [ ] Integrasi `Store` sebagai chunk di dalam container (bukan skip)

### Phase 3 — Perfoma & Publikasi

- [ ] Paralelisme chunk (`rayon`)
- [ ] Kamus terlatih untuk file kecil
- [ ] Dedup blok duplikat
- [ ] Benchmark + angka rasio nyata di README
- [ ] Dokumentasi publik, semver, rilis binary

---

## Riwayat

| Tanggal | Perubahan |
|---------|-----------|
| 2026-11-25 | Phase 0 selesai: fondasi CLI + zstd, test lolos, rasio 8.52:1 terverifikasi |
| 2026-11-25 | Phase 1 selesai: deteksi tipe & seleksi adaptif, JPEG/ZIP dilewati, 9 test lolos |
