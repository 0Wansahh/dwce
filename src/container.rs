//! Format container `.dwce` — header + index + chunks + footer.
//!
//! Semua integer disimpan **little-endian**. Tata letak:
//!
//! ```text
//! [ HEADER ]  magic "DWCE" + versi + ukuran_asli + jumlah_chunk
//!              + panjang_nama + hash SHA-256 + nama_file
//! [ INDEX  ]  jumlah_chunk × 32 byte:
//!              offset u64 | len_terkompresi u64 | len_asli u64
//!              crc32 u32 | algo_id u8 | pad 3
//! [ CHUNKS ]  data per chunk (urutan sama dengan index; setiap chunk
//!              boleh pakai algoritma berbeda: 0=store, 1=zstd)
//! [ FOOTER ]  crc32 index u32 + magic "DWCE"
//! ```
//!
//! Algoritma: chunk data asli dibaca sekaligus (maks `CHUNK_SIZE` byte),
//! dikompres per chunk, dan disimpan dengan offset masing-masing di index.
//! Hash SHA-256 dari **seluruh data asli** ada di header dan diverifikasi
//! saat dekompresi — satu bit rusak pun terdeteksi.

use anyhow::{Context, Result, bail};
use rayon::prelude::*;
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use crate::selector::Algorithm;

const MAGIC: &[u8; 4] = b"DWCE";
const VERSION: u8 = 1;
const MAGIC_TAIL: &[u8; 4] = b"DWCE";
/// Bagian header yang berukuran tetap (sebelum nama file).
const HEADER_FIXED: usize = 54;
/// Ukuran satu entri index.
const INDEX_ENTRY: usize = 32;
/// Ukuran footer (crc32 index + magic tail).
const FOOTER: usize = 8;
/// Identitas algoritma per chunk.
const ALGO_STORE: u8 = 0;
const ALGO_ZSTD: u8 = 1;
const ALGO_XZ: u8 = 2;
/// Ukuran chunk (4 MiB) — keseimbangan antara rasio dan paralelisme.
pub const CHUNK_SIZE: usize = 4 * 1024 * 1024;

/// Baca `buf.len()` byte dari `offset` (positioned read).
/// Tidak mengubah posisi file — aman dipanggil paralel dari banyak thread,
/// sehingga dekompresi chunk bisa dijalankan bersamaan tanpa seek.
#[cfg(unix)]
fn read_exact_at(file: &File, buf: &mut [u8], offset: u64) -> std::io::Result<()> {
    use std::os::unix::fs::FileExt;
    file.read_exact_at(buf, offset)
}

/// Versi Windows: `seek_read` tidak punya `read_exact_at`, jadi loop manual.
#[cfg(windows)]
fn read_exact_at(file: &File, buf: &mut [u8], offset: u64) -> std::io::Result<()> {
    use std::os::windows::fs::FileExt;
    let mut read = 0;
    while read < buf.len() {
        let n = file.seek_read(&mut buf[read..], offset + read as u64)?;
        if n == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "EOF saat positioned read",
            ));
        }
        read += n;
    }
    Ok(())
}

/// Hasil kompresi, dipakai CLI untuk menampilkan rasio & ringkasan.
pub struct CompressReport {
    pub original_size: u64,
    pub compressed_size: u64,
    pub chunk_count: u32,
    /// Jumlah chunk yang disimpan mentah (store) karena tidak terkompresi.
    pub stored_chunks: u32,
}

/// Kompres `input` menjadi container `.dwce` di `output`.
///
/// `algorithm` dipilih oleh selector (per file). Setiap chunk tetap menyimpan
/// `algo_id` sendiri, sehingga format mendukung pencampuran algoritma; dan
/// jika sebuah chunk zstd ternyata lebih besar dari aslinya, chunk itu
/// disimpan mentah (prinsip *no-worse-than-original* di level chunk).
///
/// Kompresi **paralel per gelombang** (`jobs` thread): chunk dibaca dalam
/// gelombang (`jobs` chunk per gelombang), dikompres paralel, lalu ditulis
/// berurutan. Urutan byte identik dengan kompresi serial — hanya lebih cepat.
/// Memori terbatas ke `jobs × CHUNK_SIZE`.
pub fn compress_file(
    input: &Path,
    output: &Path,
    algorithm: Algorithm,
    level: i32,
    jobs: usize,
) -> Result<CompressReport> {
    let original_size = std::fs::metadata(input)?.len();
    let chunk_count = if original_size == 0 {
        0
    } else {
        original_size.div_ceil(CHUNK_SIZE as u64) as u32
    };

    let filename = input
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let filename_bytes = filename.as_bytes();
    let header_size = HEADER_FIXED + filename_bytes.len();
    let index_size = chunk_count as usize * INDEX_ENTRY;
    let data_start = (header_size + index_size) as u64;

    let mut out = BufWriter::new(File::create(output)?);

    // Header placeholder (hash diisi nanti setelah semua chunk dibaca).
    let mut header = vec![0u8; header_size];
    header[0..4].copy_from_slice(MAGIC);
    header[4] = VERSION;
    header[8..16].copy_from_slice(&original_size.to_le_bytes());
    header[16..20].copy_from_slice(&chunk_count.to_le_bytes());
    header[20..22].copy_from_slice(&(filename_bytes.len() as u16).to_le_bytes());
    header[54..].copy_from_slice(filename_bytes);
    out.write_all(&header)?;

    // Index placeholder (diisi nanti setelah offset chunk diketahui).
    out.write_all(&vec![0u8; index_size])?;

    // Kompresi paralel: gelombang `jobs` chunk, dikompres di thread pool,
    // ditulis berurutan agar hasil identik dengan serial.
    let jobs = jobs.max(1);
    let wave = jobs; // satu chunk per thread per gelombang
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(jobs)
        .build()
        .context("gagal membuat thread pool")?;

    let reader = BufReader::new(File::open(input)?);
    let index = Vec::with_capacity(chunk_count as usize * INDEX_ENTRY);
    let hasher = Sha256::new();
    let offset = data_start;
    let stored_chunks: u32 = 0;

    let (mut out, hasher, index, stored_chunks, offset) = pool.install(|| {
        let mut reader = reader;
        let mut out = out;
        let mut hasher = hasher;
        let mut index = index;
        let mut offset = offset;
        let mut stored_chunks = stored_chunks;
        let mut buf = vec![0u8; CHUNK_SIZE];

        loop {
            // Baca sampai `wave` chunk (atau habis).
            let mut batch: Vec<Vec<u8>> = Vec::with_capacity(wave);
            while batch.len() < wave {
                let n = reader.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
                batch.push(buf[..n].to_vec());
            }
            if batch.is_empty() {
                break;
            }

            // Kompres semua chunk dalam gelombang ini secara paralel,
            // hasilnya tetap dalam urutan asli (rayon menjaga urutan).
            let results: Vec<(Vec<u8>, u64, u64, u8, u32)> = batch
                .par_iter()
                .map(|chunk| compress_chunk(chunk, algorithm, level))
                .collect::<Result<_>>()?;

            for (compressed_data, compressed_len, uncompressed_len, algo_id, crc) in results {
                out.write_all(&compressed_data)?;

                let mut entry = [0u8; INDEX_ENTRY];
                entry[0..8].copy_from_slice(&offset.to_le_bytes());
                entry[8..16].copy_from_slice(&compressed_len.to_le_bytes());
                entry[16..24].copy_from_slice(&uncompressed_len.to_le_bytes());
                entry[24..28].copy_from_slice(&crc.to_le_bytes());
                entry[28] = algo_id;
                index.extend_from_slice(&entry);

                if algo_id == ALGO_STORE {
                    stored_chunks += 1;
                }
                offset += compressed_len;
            }
        }
        Ok::<_, anyhow::Error>((out, hasher, index, stored_chunks, offset))
    })?;

    // Patch hash di header + tulis index yang sebenarnya.
    let hash = hasher.finalize();
    out.seek(SeekFrom::Start(22))?;
    out.write_all(&hash)?;
    out.seek(SeekFrom::Start(
        (HEADER_FIXED + filename_bytes.len()) as u64,
    ))?;
    out.write_all(&index)?;

    // Footer: crc32 index + magic tail.
    out.seek(SeekFrom::End(0))?;
    let index_crc = crc32fast::hash(&index);
    let mut footer = [0u8; FOOTER];
    footer[0..4].copy_from_slice(&index_crc.to_le_bytes());
    footer[4..8].copy_from_slice(MAGIC_TAIL);
    out.write_all(&footer)?;
    out.flush()?;

    Ok(CompressReport {
        original_size,
        compressed_size: offset, // posisi terakhir data chunk = ukuran sebelum footer
        chunk_count,
        stored_chunks,
    })
}

/// Kompres satu chunk dengan algoritma yang dipilih.
///
/// Mengembalikan `(data_terkompresi, len_terkompresi, len_asli, algo_id, crc32_asli)`.
/// Untuk `Zstd`, kalau hasilnya lebih besar dari aslinya, simpan mentah.
fn compress_chunk(
    chunk: &[u8],
    algorithm: Algorithm,
    level: i32,
) -> Result<(Vec<u8>, u64, u64, u8, u32)> {
    let uncompressed_len = chunk.len() as u64;
    let crc = crc32fast::hash(chunk);
    match algorithm {
        Algorithm::Store => Ok((
            chunk.to_vec(),
            uncompressed_len,
            uncompressed_len,
            ALGO_STORE,
            crc,
        )),
        Algorithm::Zstd => {
            let compressed =
                zstd::stream::encode_all(chunk, level).context("gagal kompres chunk zstd")?;
            let len = compressed.len() as u64;
            if len >= uncompressed_len {
                // Tidak membengsak: simpan mentah.
                Ok((
                    chunk.to_vec(),
                    uncompressed_len,
                    uncompressed_len,
                    ALGO_STORE,
                    crc,
                ))
            } else {
                Ok((compressed, len, uncompressed_len, ALGO_ZSTD, crc))
            }
        }
        Algorithm::Xz => {
            // Gunakan command-line `xz` untuk kompresi.
            // Baca chunk dari stdin, tulis hasil terkompresi ke stdout.
            use std::process::{Command, Stdio};
            let mut child = Command::new("xz")
                .args(["-", "-"]) // baca dari stdin, tulis ke stdout
                .arg(format!("-{}", level.clamp(0, 9))) // level 0-9
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .context("gagal menjalankan perintah xz")?;
            if let Some(mut stdin) = child.stdin.take() {
                use std::io::Write;
                stdin
                    .write_all(chunk)
                    .context("gagal menulis chunk ke stdin xz")?;
            }
            let output = child.wait_with_output().context("gagal menunggu xz")?;
            if !output.status.success() {
                return Err(anyhow::anyhow!(
                    "gagal kompresi xz: {}",
                    String::from_utf8_lossy(&output.stderr)
                ));
            }
            let compressed = output.stdout;
            let len = compressed.len() as u64;
            if len >= uncompressed_len {
                // Tidak membengsak: simpan mentah.
                Ok((
                    chunk.to_vec(),
                    uncompressed_len,
                    uncompressed_len,
                    ALGO_STORE,
                    crc,
                ))
            } else {
                Ok((compressed, len, uncompressed_len, ALGO_XZ, crc))
            }
        }
    }
}

/// Metadata container hasil parsing header + index + footer.
struct ContainerInfo {
    original_size: u64,
    chunk_count: u32,
    filename: String,
    expected_hash: [u8; 32],
    index: Vec<u8>,
}

/// Baca & validasi header, index, dan footer dari container `.dwce`.
///
/// Memakai positioned read (`read_exact_at`) sehingga tidak mengubah posisi
/// file dan aman dibaca paralel. Memverifikasi: magic, versi, checksum index,
/// dan konsistensi total panjang asli di index vs header.
fn read_container(file: &File) -> Result<ContainerInfo> {
    let file_size = file.metadata()?.len();
    if file_size < (HEADER_FIXED as u64 + FOOTER as u64) {
        bail!("file terlalu kecil untuk jadi container .dwce");
    }

    let mut header = vec![0u8; HEADER_FIXED];
    read_exact_at(file, &mut header, 0)?;
    if &header[0..4] != MAGIC {
        bail!("bukan file DWCE (magic tidak cocok)");
    }
    if header[4] != VERSION {
        bail!("versi DWCE tidak didukung: {}", header[4]);
    }
    let original_size = u64::from_le_bytes(header[8..16].try_into()?);
    let chunk_count = u32::from_le_bytes(header[16..20].try_into()?);
    let filename_len = u16::from_le_bytes(header[20..22].try_into()?);
    let expected_hash: [u8; 32] = header[22..54].try_into()?;

    let mut filename_buf = vec![0u8; filename_len as usize];
    read_exact_at(file, &mut filename_buf, HEADER_FIXED as u64)?;
    let filename = String::from_utf8_lossy(&filename_buf).into_owned();

    let index_size = chunk_count as usize * INDEX_ENTRY;
    let mut index = vec![0u8; index_size];
    read_exact_at(
        file,
        &mut index,
        (HEADER_FIXED + filename_len as usize) as u64,
    )?;

    let mut footer = [0u8; FOOTER];
    read_exact_at(file, &mut footer, file_size - FOOTER as u64)?;
    if &footer[4..8] != MAGIC_TAIL {
        bail!("footer DWCE tidak valid");
    }
    let expected_index_crc = u32::from_le_bytes(footer[0..4].try_into()?);
    if crc32fast::hash(&index) != expected_index_crc {
        bail!("index rusak (checksum tidak cocok)");
    }

    // Konsistensi struktural: total panjang asli di index harus sama dengan
    // yang di header. Menangkap index yang sengaja/tidak sengaja dipotong.
    let mut total_uncompressed: u64 = 0;
    for i in 0..chunk_count as usize {
        let e = &index[i * INDEX_ENTRY..(i + 1) * INDEX_ENTRY];
        total_uncompressed += u64::from_le_bytes(e[16..24].try_into()?);
    }
    if total_uncompressed != original_size {
        bail!("ukuran asli di index tidak cocok dengan header");
    }

    Ok(ContainerInfo {
        original_size,
        chunk_count,
        filename,
        expected_hash,
        index,
    })
}

/// Baca satu entry index, dekompres, dan verifikasi panjang + CRC32 chunk.
fn read_chunk_data(file: &File, entry: &[u8], chunk: usize) -> Result<Vec<u8>> {
    let offset = u64::from_le_bytes(entry[0..8].try_into()?);
    let compressed_len = u64::from_le_bytes(entry[8..16].try_into()?);
    let uncompressed_len = u64::from_le_bytes(entry[16..24].try_into()?);
    let crc = u32::from_le_bytes(entry[24..28].try_into()?);
    let algo_id = entry[28];

    let mut compressed = vec![0u8; compressed_len as usize];
    read_exact_at(file, &mut compressed, offset)?;

    let data = match algo_id {
        ALGO_STORE => compressed,
        ALGO_ZSTD => zstd::stream::decode_all(&compressed[..])
            .with_context(|| format!("gagal dekompres chunk {chunk}"))?,
        ALGO_XZ => {
            // Gunakan command-line `xz` untuk dekompresi
            use std::process::{Command, Stdio};
            let mut child = Command::new("xz")
                .args(["-d", "-c"]) // dekompress, tulis ke stdout
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .with_context(|| "gagal menjalankan perintah xz".to_string())?;
            if let Some(mut stdin) = child.stdin.take() {
                use std::io::Write;
                stdin
                    .write_all(&compressed)
                    .context("gagal menulis stdin xz")?;
            }
            let output = child.wait_with_output().context("gagal tunggu xz")?;
            if !output.status.success() {
                return Err(anyhow::anyhow!(
                    "gagal dekompresi xz chunk {}: {}",
                    chunk,
                    String::from_utf8_lossy(&output.stderr)
                ));
            }
            output.stdout
        }
        other => bail!("algoritma chunk tidak dikenal: {other}"),
    };
    if data.len() as u64 != uncompressed_len {
        bail!(
            "panjang chunk {chunk} tidak cocok ({} != {uncompressed_len})",
            data.len()
        );
    }
    if crc32fast::hash(&data) != crc {
        bail!("chunk {chunk} rusak (checksum tidak cocok)");
    }
    Ok(data)
}

/// Proses semua chunk secara **paralel per gelombang** (`jobs` chunk per
/// gelombang), dipanggil berurutan lewat `f` dalam urutan asli.
///
/// Output selalu deterministik (urutan chunk dipertahankan), dan memori
/// terbatas ke `jobs × CHUNK_SIZE` — aman untuk container besar.
fn for_each_chunk_parallel(
    file: &File,
    info: &ContainerInfo,
    jobs: usize,
    mut f: impl FnMut(&[u8]) -> Result<()> + Send,
) -> Result<()> {
    let jobs = jobs.max(1);
    if info.chunk_count == 0 {
        return Ok(());
    }
    let entries: Vec<&[u8]> = (0..info.chunk_count as usize)
        .map(|i| &info.index[i * INDEX_ENTRY..(i + 1) * INDEX_ENTRY])
        .collect();

    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(jobs)
        .build()
        .context("gagal membuat thread pool")?;
    pool.install(|| {
        for (start, wave) in entries.chunks(jobs).enumerate() {
            let start = start * jobs;
            let results: Vec<Result<Vec<u8>>> = wave
                .par_iter()
                .enumerate()
                .map(|(j, e)| read_chunk_data(file, e, start + j))
                .collect();
            for r in results {
                let data = r?;
                f(&data)?;
            }
        }
        Ok::<_, anyhow::Error>(())
    })
}

/// Dekompres container `.dwce` ke `output`. Kalau `output` `None`, pakai nama
/// file asli yang tersimpan di header (di direktori input).
///
/// Chunk didekompres **paralel** (`jobs` thread) lalu ditulis berurutan —
/// output byte-identik dengan dekompresi serial. Verifikasi: magic & versi,
/// crc32 index, crc32 tiap chunk, panjang, dan SHA-256 seluruh data asli.
/// Mengembalikan path output yang sebenarnya dipakai.
pub fn decompress_file(input: &Path, output: Option<&Path>, jobs: usize) -> Result<PathBuf> {
    let file = File::open(input)?;
    let info = read_container(&file)?;

    let out_path = match output {
        Some(p) => p.to_path_buf(),
        None => {
            let name = if info.filename.is_empty() {
                input
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "output.bin".into())
            } else {
                info.filename.clone()
            };
            input.with_file_name(name)
        }
    };

    let mut hasher = Sha256::new();
    let mut out = BufWriter::new(File::create(&out_path)?);
    for_each_chunk_parallel(&file, &info, jobs, |data| {
        hasher.update(data);
        out.write_all(data)?;
        Ok(())
    })?;
    out.flush()?;

    let actual_hash: [u8; 32] = hasher.finalize().into();
    if actual_hash != info.expected_hash {
        bail!("integritas gagal: hash SHA-256 tidak cocok");
    }
    if info.original_size != std::fs::metadata(&out_path)?.len() {
        bail!("ukuran hasil tidak cocok dengan header");
    }

    Ok(out_path)
}

/// Kompres buffer in-memory menjadi container `.dwce`.
///
/// Versi streaming: tidak memerlukan file input di disk. Cocok untuk
/// pipeline yang menghasilkan data langsung di memori (mis. stream tar
/// dari folder) agar tidak perlu menulis file sementara ke storage.
pub fn compress_bytes(
    data: &[u8],
    output: &Path,
    filename: &str,
    algorithm: Algorithm,
    level: i32,
    jobs: usize,
) -> Result<CompressReport> {
    let original_size = data.len() as u64;
    let chunk_count = if original_size == 0 {
        0
    } else {
        original_size.div_ceil(CHUNK_SIZE as u64) as u32
    };

    let filename_bytes = filename.as_bytes();
    let header_size = HEADER_FIXED + filename_bytes.len();
    let index_size = chunk_count as usize * INDEX_ENTRY;
    let data_start = (header_size + index_size) as u64;

    let mut out = BufWriter::new(File::create(output)?);

    let mut header = vec![0u8; header_size];
    header[0..4].copy_from_slice(MAGIC);
    header[4] = VERSION;
    header[8..16].copy_from_slice(&original_size.to_le_bytes());
    header[16..20].copy_from_slice(&chunk_count.to_le_bytes());
    header[20..22].copy_from_slice(&(filename_bytes.len() as u16).to_le_bytes());
    header[54..].copy_from_slice(filename_bytes);
    out.write_all(&header)?;

    out.write_all(&vec![0u8; index_size])?;

    let jobs = jobs.max(1);
    let wave = jobs;
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(jobs)
        .build()
        .context("gagal membuat thread pool")?;

    let reader = std::io::Cursor::new(data);
    let index = Vec::with_capacity(chunk_count as usize * INDEX_ENTRY);
    let hasher = Sha256::new();
    let offset = data_start;
    let stored_chunks: u32 = 0;

    let (mut out, hasher, index, stored_chunks, offset) = pool.install(|| {
        let mut reader = reader;
        let mut out = out;
        let mut hasher = hasher;
        let mut index = index;
        let mut offset = offset;
        let mut stored_chunks = stored_chunks;
        let mut buf = vec![0u8; CHUNK_SIZE];

        loop {
            let mut batch: Vec<Vec<u8>> = Vec::with_capacity(wave);
            while batch.len() < wave {
                let n = reader.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
                batch.push(buf[..n].to_vec());
            }
            if batch.is_empty() {
                break;
            }

            let results: Vec<(Vec<u8>, u64, u64, u8, u32)> = batch
                .par_iter()
                .map(|chunk| compress_chunk(chunk, algorithm, level))
                .collect::<Result<_>>()?;

            for (compressed_data, compressed_len, uncompressed_len, algo_id, crc) in results {
                out.write_all(&compressed_data)?;

                let mut entry = [0u8; INDEX_ENTRY];
                entry[0..8].copy_from_slice(&offset.to_le_bytes());
                entry[8..16].copy_from_slice(&compressed_len.to_le_bytes());
                entry[16..24].copy_from_slice(&uncompressed_len.to_le_bytes());
                entry[24..28].copy_from_slice(&crc.to_le_bytes());
                entry[28] = algo_id;
                index.extend_from_slice(&entry);

                if algo_id == ALGO_STORE {
                    stored_chunks += 1;
                }
                offset += compressed_len;
            }
        }
        Ok::<_, anyhow::Error>((out, hasher, index, stored_chunks, offset))
    })?;

    let hash = hasher.finalize();
    out.seek(SeekFrom::Start(22))?;
    out.write_all(&hash)?;
    out.seek(SeekFrom::Start(
        (HEADER_FIXED + filename_bytes.len()) as u64,
    ))?;
    out.write_all(&index)?;

    out.seek(SeekFrom::End(0))?;
    let index_crc = crc32fast::hash(&index);
    let mut footer = [0u8; FOOTER];
    footer[0..4].copy_from_slice(&index_crc.to_le_bytes());
    footer[4..8].copy_from_slice(MAGIC_TAIL);
    out.write_all(&footer)?;
    out.flush()?;

    Ok(CompressReport {
        original_size,
        compressed_size: offset,
        chunk_count,
        stored_chunks,
    })
}

/// Dekompres container `.dwce` dan kembalikan seluruh data in-memory.
///
/// Tidak menulis file sementara ke disk — data di-return langsung sebagai
/// `Vec<u8>`. Cocok untuk pipeline yang butuh data mentah tanpa I/O disk.
pub fn decompress_to_bytes(input: &Path, jobs: usize) -> Result<Vec<u8>> {
    let file = File::open(input)?;
    let info = read_container(&file)?;

    let mut data: Vec<u8> = Vec::with_capacity(info.original_size as usize);
    let mut hasher = Sha256::new();
    for_each_chunk_parallel(&file, &info, jobs, |chunk| {
        hasher.update(chunk);
        data.extend_from_slice(chunk);
        Ok(())
    })?;

    let actual_hash: [u8; 32] = hasher.finalize().into();
    if actual_hash != info.expected_hash {
        bail!("integritas gagal: hash SHA-256 tidak cocok");
    }
    if data.len() as u64 != info.original_size {
        bail!("ukuran hasil tidak cocok dengan header");
    }

    Ok(data)
}

/// Hasil verifikasi integritas container.
pub struct VerifyReport {
    pub chunk_count: u32,
    pub original_size: u64,
    pub compressed_size: u64,
}

/// Verifikasi integritas container `.dwce` **tanpa menulis file apa pun**.
///
/// Membaca & memvalidasi header/index/footer, lalu mendekompres setiap chunk
/// (paralel, `jobs` thread) memeriksa CRC32 per chunk dan SHA-256 seluruh data
/// asli. Cocok untuk pengecekan arsip sebelum restorasi. Error jika rusak.
pub fn verify_file(input: &Path, jobs: usize) -> Result<VerifyReport> {
    let file = File::open(input)?;
    let compressed_size = file.metadata()?.len();
    let info = read_container(&file)?;

    let mut hasher = Sha256::new();
    for_each_chunk_parallel(&file, &info, jobs, |data| {
        hasher.update(data);
        Ok(())
    })?;

    let actual_hash: [u8; 32] = hasher.finalize().into();
    if actual_hash != info.expected_hash {
        bail!("integritas gagal: hash SHA-256 tidak cocok");
    }

    Ok(VerifyReport {
        chunk_count: info.chunk_count,
        original_size: info.original_size,
        compressed_size,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    /// Roundtrip zstd pada data teks besar (lebih dari satu chunk).
    #[test]
    fn roundtrip_text_multichunk() {
        let dir = tempdir().unwrap();
        let input = dir.path().join("big.txt");
        let data = "halo dunia ini isi file yang berulang\n".repeat(300_000);
        std::fs::write(&input, &data).unwrap();

        let container = dir.path().join("big.txt.dwce");
        let report = compress_file(&input, &container, Algorithm::Zstd, 19, 4).unwrap();
        assert!(report.chunk_count > 1, "harus lebih dari satu chunk");
        assert!(report.compressed_size < report.original_size);

        let out = decompress_file(&container, None, 4).unwrap();
        assert_eq!(std::fs::read(&out).unwrap(), data.as_bytes());
        assert_eq!(out.file_name().unwrap(), "big.txt");
    }

    /// Roundtrip store: data yang sudah terkompresi disimpan mentah, identik.
    #[test]
    fn roundtrip_store_already_compressed() {
        let dir = tempdir().unwrap();
        let input = dir.path().join("photo.jpg");
        let mut data = vec![0xFF, 0xD8, 0xFF, 0xE0];
        data.extend_from_slice(&[0xAB; 5000]);
        std::fs::write(&input, &data).unwrap();

        let container = dir.path().join("photo.jpg.dwce");
        let report = compress_file(&input, &container, Algorithm::Store, 19, 4).unwrap();
        assert_eq!(report.stored_chunks, report.chunk_count);

        let out = decompress_file(&container, None, 4).unwrap();
        assert_eq!(std::fs::read(&out).unwrap(), data);
    }

    /// Korupsi satu byte pada container harus ditolak saat dekompresi.
    #[test]
    fn corruption_is_detected() {
        let dir = tempdir().unwrap();
        let input = dir.path().join("data.txt");
        std::fs::write(&input, "isi penting yang tidak boleh rusak\n".repeat(1000)).unwrap();
        let container = dir.path().join("data.txt.dwce");
        compress_file(&input, &container, Algorithm::Zstd, 19, 4).unwrap();

        // Korupsi byte di tengah data chunk.
        let mut bytes = std::fs::read(&container).unwrap();
        let mid = bytes.len() / 2;
        bytes[mid] ^= 0xFF;
        std::fs::write(&container, &bytes).unwrap();

        let result = decompress_file(&container, Some(&dir.path().join("out.txt")), 4);
        assert!(result.is_err(), "korupsi harus terdeteksi");
    }

    /// `verify_file` harus lulus pada container utuh dan melaporkan ukuran yang
    /// benar — tanpa menulis file output apa pun.
    #[test]
    fn verify_ok_on_intact() {
        let dir = tempdir().unwrap();
        let input = dir.path().join("payload.bin");
        let data = vec![0x5A; 2_000_000];
        std::fs::write(&input, &data).unwrap();

        let container = dir.path().join("payload.bin.dwce");
        let report = compress_file(&input, &container, Algorithm::Zstd, 19, 4).unwrap();

        let v = verify_file(&container, 4).unwrap();
        assert_eq!(v.chunk_count, report.chunk_count);
        assert_eq!(v.original_size, data.len() as u64);
        assert_eq!(
            v.compressed_size,
            std::fs::metadata(&container).unwrap().len()
        );
    }

    /// `verify_file` harus menolak container yang rusak (byte chunk dibalik).
    #[test]
    fn verify_detects_corruption() {
        let dir = tempdir().unwrap();
        let input = dir.path().join("data.txt");
        std::fs::write(&input, "isi penting yang tidak boleh rusak\n".repeat(1000)).unwrap();
        let container = dir.path().join("data.txt.dwce");
        compress_file(&input, &container, Algorithm::Zstd, 19, 4).unwrap();

        let mut bytes = std::fs::read(&container).unwrap();
        let mid = bytes.len() / 2;
        bytes[mid] ^= 0xFF;
        std::fs::write(&container, &bytes).unwrap();

        assert!(
            verify_file(&container, 4).is_err(),
            "korupsi harus terdeteksi"
        );
    }

    /// Dekompresi paralel (jobs=8) harus menghasilkan output **byte-identik**
    /// dengan dekompresi serial (jobs=1) — determinisme wajib untuk alat arsip.
    #[test]
    fn parallel_decompression_is_deterministic() {
        let dir = tempdir().unwrap();
        let input = dir.path().join("blob.bin");
        // Data campuran (kompresibel + tidak) lebih dari 2 chunk.
        let mut data = Vec::new();
        for i in 0..300_000u32 {
            if i % 3 == 0 {
                data.extend_from_slice(&i.to_le_bytes());
            } else {
                data.extend_from_slice(&[0x41; 8]);
            }
        }
        std::fs::write(&input, &data).unwrap();

        let container = dir.path().join("blob.bin.dwce");
        compress_file(&input, &container, Algorithm::Zstd, 19, 4).unwrap();

        let serial = decompress_file(&container, Some(&dir.path().join("serial.bin")), 1).unwrap();
        let parallel =
            decompress_file(&container, Some(&dir.path().join("parallel.bin")), 8).unwrap();

        assert_eq!(
            std::fs::read(&serial).unwrap(),
            std::fs::read(&parallel).unwrap(),
            "output paralel harus identik dengan serial"
        );
        assert_eq!(std::fs::read(&parallel).unwrap(), data);
    }
}
