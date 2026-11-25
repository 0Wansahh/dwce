# Log Perkembangan DWCE

Dokumen ini mencatat perkembangan project secara transparan: apa yang sudah
dibangun, bukti bahwa ia bekerja, dan apa yang dikerjakan berikutnya.
Diperbarui setiap ada perubahan.

## Ringkasan Status

- **Phase aktif:** Phase 4 (release track: dekompresi paralel, `verify`, versi) — **selesai** ✅
- **Phase berikutnya:** Phase 5 (kamus terlatih & dedup blok)
- **Kualitas:** build bersih, 15 test lolos (10 unit + 5 integrasi), `cargo clippy` bersih
- **Hasil nyata:** 34.3MB log → 4.17MB (rasio **8.23:1**, hemat 87.9%), `cmp` identik ✓
- **Integritas:** CRC32 per chunk + SHA-256 seluruh data, korupsi terdeteksi & ditolak ✅
- **Paralelisme:** kompresi 200MB 1.9× lebih cepat (6.04s → 3.18s, 4 core), hasil byte-identik ✅
- **Release track:** dekompresi paralel byte-identik dengan serial, `dwce verify` OK/tolak korupsi, `--version` = `dwce 0.4.0` ✅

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

## Phase 2 — Format Container `.dwce` (Selesai)

### Tujuan
DWCE punya format biner sendiri sehingga satu file hasil kompresi bisa
menyimpan metadata, banyak chunk, campuran algoritma, dan integritas.

### Tata Letak Format (little-endian)

```text
[ HEADER ]  "DWCE" + versi + ukuran_asli u64 + jumlah_chunk u32
             + panjang_nama u16 + hash SHA-256 [32] + nama_file
[ INDEX  ]  jumlah_chunk × 32 byte:
             offset u64 | len_terkompresi u64 | len_asli u64
             crc32 u32 | algo_id u8 | pad 3
[ CHUNKS ]  data per chunk (0=store, 1=zstd — bisa campur per chunk)
[ FOOTER ]  crc32 index u32 + "DWCE"
```

Dokumentasi lengkap ada di doc-comment `src/container.rs`.

### Yang Dibangun

| File | Peran |
|------|-------|
| `src/container.rs` | format `.dwce`: `compress_file` + `decompress_file` + 3 test unit |
| `src/lib.rs` | CLI memakai container; output default `.dwce` |
| `Cargo.toml` | + `sha2`, `crc32fast` |
| `tests/roundtrip.rs` | roundtrip container teks & biner (identik) |
| `tests/detection.rs` | perilaku adaptif diperbarui ke perilaku container |

### Perilaku Baru (Perubahan dari Phase 1)

- **Data sudah terkompresi → `store` di dalam container**, bukan lagi dilewati.
  Sekarang `compress foto.jpg` menghasilkan `foto.jpg.dwce` berisi byte mentah
  + metadata + integritas, dan tetap bisa didekompres.
- **Overhead container kecil** (~94 byte: header + index + footer). Untuk file
  kecil proporsinya lebih besar — itu harga yang wajar untuk integritas.
- **`no-worse-than-original` di level chunk**: kalau sebuah chunk zstd ternyata
  lebih besar dari aslinya, chunk itu disimpan mentah. File tetap tidak
  membengkak secara signifikan.
- **Output `.zst` Phase 0 disubstitusi** oleh `.dwce`. `compressor.rs` dihapus
  (format mentah sudah usang); dekompresi sekarang hanya menerima `.dwce`.

### Verifikasi (Bukti Nyata)

**1. Test otomatis — 12 test lolos** (7 unit container + 3 deteksi + 2 roundtrip).

**2. Kompres file log 34.3MB:**

```
$ dwce compress dwce_test.log
Tipe terdeteksi: Text — algoritma: zstd
Ukuran: 34348909 -> 4172307 bytes (rasio 8.23:1, hemat 87.9%)
Chunk: 9
Kompres berhasil: ... -> ...dwce

$ dwce decompress ...dwce -o restored && cmp dwce_test.log restored  # IDENTIK ✓
```

**3. Data sudah terkompresi (JPEG) disimpan mentah:**

```
$ dwce compress foto.jpg
Tipe terdeteksi: Jpeg — algoritma: store
Ukuran: 524292 -> 524386 bytes (rasio 1.00:1, hemat -0.0%)   # hanya +94 byte overhead
```

**4. Korupsi terdeteksi:**

```
$ dwce decompress korup.dwce -o out
Error: gagal dekompres chunk zstd: Data corruption detected   # exit 1
```

### Keputusan Desain

- **Index di depan, chunk menyusul**: `chunk_count` dihitung dari ukuran asli
  (`ceil(size / CHUNK_SIZE)`), jadi header & index bisa ditulis dulu, lalu
  chunk, lalu hash & index dipatch (seek balik). Satu pass atas data, memori
  terbatas ke `CHUNK_SIZE`.
- **CRC32 per chunk + SHA-256 seluruh data**: CRC cepat mendeteksi chunk mana
  rusak; SHA-256 menjamin integritas total. Dua lapis, tidak saling ganti.
- **`CHUNK_SIZE = 4 MiB`**: keseimbangan rasio vs paralelisme (Phase 3
  memakai chunk sebagai unit paralel).
- **Nama file asli disimpan di header** — dekompres tanpa `-o` mengembalikan
  nama asli (roundtrip yang rapi).

---

## Phase 3 — Paralelisme & Benchmark

### Yang Dibangun

- **Kompresi paralel chunk** (`src/container.rs`): `rayon` thread pool dengan
  `--jobs N` (default: semua core, `-j`). Data dibaca berurutan dalam **wave**
  sebesar `jobs` chunk, di-parallel-kan lewat `par_iter()`, hasil ditulis
  berurutan. Output **byte-identik** dengan serial — tidak ada non-determinisme.
- **Flag CLI** `--jobs` (`src/lib.rs`) dengan helper `default_jobs()`.
- **Test**: unit (kompres/dekompres roundtrip, store mentah, korupsi) +
  integrasi (roundtrip kecil & biner), semuanya lolos.

### Bukti Nyata (diukur di mesin ini, 4 core)

```
$ nproc
4

# Kompresi 200MB data repetitif (worst-case uji kecepatan):
$ dwce compress big.log -j1   # 6.04s, RSS 96MB
$ dwce compress big.log -j4   # 3.18s, RSS 366MB   → 1.9× lebih cepat

# Hasil paralel vs serial byte-identik:
$ cmp serial.dwce parallel.dwce && echo IDENTIK ✓
```

| Ukuran | `-j1` | `-j4` | Speedup | Memori `-j1` → `-j4` |
|--------|-------|-------|---------|----------------------|
| 200MB  | 6.04s | 3.18s | **1.9×** | 96MB → 366MB |

### Keputusan Desain & Trade-off

- **Memori naik seiring thread**: setiap thread mengalokasikan konteks zstd
  sendiri (window + working memory). Untuk level tinggi dan file besar, ini
  memang membengkak (200MB → 366MB RSS di 4 thread). Trade-off yang wajar
  untuk kecepatan; pengguna bisa membatasi dengan `--jobs`.
- **File kecil**: paralelisme tidak membantu (pool + wave overhead), tapi juga
  tidak merugikan — satu wave tetap satu pass. Default `--jobs` aman.
- **Chunk sebagai unit paralel** (`CHUNK_SIZE = 4 MiB`): jumlah chunk = ukuran
  / 4MiB. File < 4MiB praktis serial; file besar mendapat speedup nyata.
- **Kamus terlatih & dedup blok** **ditunda ke Phase 4**: kamus membutuhkan
  training set representatif + format header baru (breaking change), dan
  dedup butuh index hash blok. Menambah keduanya sekarang akan mengubah format
  `.dwce` yang baru saja stabil — lebih baik stabilkan dulu, rilis, lalu
  tambahkan fitur sebagai evolusi format.
- **Paralelisme dekompresi** belum diterapkan (dekompresi zstd sudah cepat dan
  biasanya terikat I/O); bisa jadi Phase 4 jika perlu.

---

## Phase 4 — Release Track: Dekompresi Paralel, `verify`, Versi

### Yang Dibangun

- **Dekompresi paralel per gelombang** (`src/container.rs`): helper
  `for_each_chunk_parallel` memakai **positioned read** (`read_exact_at`,
  `std::os::unix::fs::FileExt` / `seek_read` di Windows) sehingga setiap thread
  membaca chunk-nya sendiri tanpa seek/posisi bersama. Chunk diproses dalam
  gelombang sebesar `jobs`, di-parallel-kan lewat `par_iter()`, lalu ditulis
  **berurutan** — output **byte-identik** dengan dekompresi serial. Memori
  terbatas ke `jobs × CHUNK_SIZE`.
- **`read_container`** difaktorkan: validasi magic/versi/CRC index + konsistensi
  total ukuran asli di index vs header (menangkap index terpotong).
- **`dwce verify`** (`src/lib.rs` + `verify_file`): cek integritas container
  **tanpa menulis file** — CRC32 per chunk + SHA-256 seluruh data. Mengembalikan
  `VerifyReport` (chunk_count, original_size, compressed_size).
- **`--version`**: otomatis dari `Cargo.toml` via clap (`dwce 0.4.0`);
  `--help` mencantumkan `compress`/`decompress`/`verify`.
- **Versi bump** ke `0.4.0` (SemVer).

### Bukti Nyata (mesin ini)

```bash
$ dwce --version
dwce 0.4.0

# Siklus nyata 8.32MB (2 chunk), 8 thread:
$ dwce compress big2.dat -j 8
$ dwce verify big2.dat.dwce -j 8
Ukuran container: 1000903 bytes
Ukuran asli: 8320000 bytes
Chunk: 2
Verifikasi OK ✓ (CRC32 per chunk + SHA-256 seluruh data)

$ dwce decompress big2.dat.dwce -o restored2.dat -j 8
$ cmp big2.dat restored2.dat && echo IDENTIK ✓   # byte-identik

# Korupsi 1 byte ditolak verify (exit 1):
$ dwce verify korup.dwce -j 8
Error: chunk 1 rusak (checksum tidak cocok)
```

**Test:** `cargo test` → **15 lolos** (10 unit + 5 integrasi), termasuk
`parallel_decompression_is_deterministic` (jobs=1 vs jobs=8, `cmp` sama) dan
`verify_detects_corruption`.

### Keputusan Desain

- **Positioned read, bukan `seek`**: `read_exact_at` (`&File`, thread-safe)
  menghindari race posisi file antar thread — setiap chunk dibaca dari offset
  tetapnya. Tidak perlu `try_clone` (yang justru berbagi offset di Unix).
- **Wave, bukan seluruh file di memori**: dekompresi paralel tidak memuat
  container penuh; gelombang `jobs` chunk membatasi memori ke `jobs × CHUNK_SIZE`,
  mempertahankan janji *streaming* untuk file besar.
- **`verify` terpisah dari `decompress`**: verifikasi adalah operasi baca-saja
  (tidak menulis output), berguna untuk pengecekan arsip sebelum restorasi.
- **Kamus & dedup tetap ditunda**: Phase 4 fokus menstabilkan rilis; perubahan
  format untuk kamus akan jadi evolusi format tersendiri di Phase 5.

---

## Backlog / Phase Berikutnya

### Phase 5 — Kamus & Dedup

- [ ] Kamus terlatih (zstd `ZSTD_compress_usingCDict`) untuk file kecil & teks
- [ ] Dedup blok duplikat (index hash → referensi)

---

## Riwayat

| Tanggal | Perubahan |
|---------|-----------|
| 2026-11-25 | Phase 0 selesai: fondasi CLI + zstd, test lolos, rasio 8.52:1 terverifikasi |
| 2026-11-25 | Phase 1 selesai: deteksi tipe & seleksi adaptif, JPEG/ZIP dilewati, 9 test lolos |
| 2026-11-25 | Phase 2 selesai: format container `.dwce` (header+index+chunk+footer), CRC32+SHA-256, store jadi chunk, 12 test lolos |
| 2026-11-25 | Phase 3 selesai: kompresi paralel chunk (`--jobs`, rayon), 200MB 1.9× lebih cepat, output byte-identik, 12 test lolos, clippy bersih |
| 2026-11-25 | Phase 4 selesai: dekompresi paralel (positioned read, wave), `dwce verify`, `--version` 0.4.0, 15 test lolos |
