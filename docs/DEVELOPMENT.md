# Log Perkembangan DWCE

Dokumen ini mencatat perkembangan project secara transparan: apa yang sudah
dibangun, bukti bahwa ia bekerja, dan apa yang dikerjakan berikutnya.
Diperbarui setiap ada perubahan.

## Ringkasan Status

- **Phase aktif:** Phase 0 (fondasi) — **selesai** ✅
- **Phase berikutnya:** Phase 1 (deteksi tipe & seleksi adaptif)
- **Kualitas:** build bersih, `cargo test` lolos, `cargo clippy` bersih
- **Hasil nyata:** 34.3MB log → 4.0MB (rasio **8.52:1**, hemat 88.3%)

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

## Backlog / Phase Berikutnya

### Phase 1 — Deteksi Tipe & Seleksi Adaptif

- [ ] `detector.rs`: deteksi jenis file via magic bytes + heuristic konten
- [ ] `selector.rs`: matriks pemilihan algoritma per tipe
- [ ] Fallback `store` untuk data yang sudah terkompresi (jangan membengkak)
- [ ] Test: JPEG/PNG/ZIP harus disimpan mentah, bukan dikompres

### Phase 2 — Format Container `.dwce`

- [ ] `container.rs`: header + index + chunks + footer
- [ ] Campur algoritma dalam satu file
- [ ] Checksum & hash SHA-256 untuk integritas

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
