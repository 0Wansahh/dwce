//! Kompresi & dekompresi folder ke/from container .dwce.
//!
//! Format internal: semua isi folder dikemas sebagai satu stream `tar` (POSIX
//! ustar) yang berisi header + data setiap file. Stream ini kemudian di-hash
//! SHA-256 dan dikompres oleh pipeline DWCE biasa.
//!
//! Layout tar (standar POSIX ustar):
//!   [header 512B][data][pad][header 512B][data][pad] ... [EOF 2×512B NUL]

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use crc32fast;
use walkdir::WalkDir;

use crate::container;

/// Ukuran blok tar standar.
const TAR_BLOCK: usize = 512;

/// Satu entri file dari dalam folder.
#[derive(Debug, Clone)]
pub struct DirFile {
    /// Relative path terhadap root folder.
    pub relative_path: String,
    /// Ukuran asli file (tanpa padding tar).
    pub original_size: u64,
    /// CRC32 dari konten asli.
    pub crc: u32,
    /// Offset blok header tar dalam stream.
    pub offset: u64,
    /// Panjang seluruh entri (header + data + padding).
    pub data_len: u64,
}

/// Hasil kompresi folder.
#[derive(Debug)]
pub struct DirReport {
    pub total_files: usize,
    pub total_original_size: u64,
    pub container_size: u64,
    pub files: Vec<DirFile>,
}

// ──────────────────────────────────────────────
// Kompresi
// ──────────────────────────────────────────────

/// Kompres sebuah folder menjadi satu container `.dwce`.
///
/// Pipeline:
/// 1. Walk folder secara rekursif → kumpulkan file & metadata.
/// 2. Bangun stream tar lengkap di memori.
/// 3. Kompres stream tar via `container::compress_file`.
pub fn compress_dir(
    root: &Path,
    out_container: &Path,
    level: i32,
    jobs: usize,
) -> Result<DirReport> {
    let entries = collect_entries(root)?;
    if entries.is_empty() {
        bail!("folder kosong, tidak ada file untuk dikompres");
    }

    // Ukuran stream tar total: header + data + padding per file, + EOF.
    let tar_total = compute_tar_total_len(&entries);
    let mut tar_buf = Vec::with_capacity(tar_total);
    let mut files = Vec::with_capacity(entries.len());

    for entry in &entries {
        let rel = &entry.relative_path;
        let raw_data = fs::read(&entry.path)?;
        let crc = crc32fast::hash(&raw_data);

        // Header tar (512 byte).
        let mut header = [0u8; TAR_BLOCK];
        write_tar_header(&mut header, rel, raw_data.len() as u64, b'0');

        // Offset header dalam stream (dipakai parser saat ekstraksi).
        let offset = tar_buf.len() as u64;

        tar_buf.extend_from_slice(&header);
        tar_buf.extend_from_slice(&raw_data);
        // Padding data sampai kelipatan 512.
        let pad = (TAR_BLOCK - (raw_data.len() % TAR_BLOCK)) % TAR_BLOCK;
        if pad > 0 {
            tar_buf.extend_from_slice(&vec![0u8; pad]);
        }

        files.push(DirFile {
            relative_path: rel.to_owned(),
            original_size: raw_data.len() as u64,
            crc,
            offset,
            data_len: (TAR_BLOCK + raw_data.len() + pad) as u64,
        });
    }

    // EOF marker: dua blok 512 byte NUL.
    tar_buf.extend_from_slice(&[0u8; TAR_BLOCK * 2]);

    let total_size = entries.iter().map(|e| e.original_size).sum::<u64>();

    // Simpan stream tar ke file sementara, lalu kompres via pipeline normal.
    let tmp = out_container.with_extension("tmp.tar");
    fs::write(&tmp, &tar_buf).context("gagal menulis sementara stream tar")?;

    let report = container::compress_file(
        &tmp,
        out_container,
        crate::selector::Algorithm::Zstd,
        level,
        jobs,
    )
    .context("gagal mengompres stream tar ke container")?;

    fs::remove_file(&tmp).ok();

    println!(
        "Folder {} berisi {} file, total {} bytes",
        root.display(),
        entries.len(),
        format_size(total_size)
    );

    Ok(DirReport {
        total_files: entries.len(),
        total_original_size: total_size,
        container_size: report.compressed_size,
        files,
    })
}

/// Format ukuran byte menjadi string yang mudah dibaca (B/KB/MB/GB).
pub fn format_size(bytes: u64) -> String {
    const UNITS: &[&str] = &["B", "KB", "MB", "GB"];
    if bytes == 0 {
        return "0 B".to_string();
    }
    let i = (bytes as f64).log10() / 3.0;
    let idx = (i as usize).min(UNITS.len() - 1);
    let scaled = bytes as f64 / 1024_f64.powi(idx as i32);
    format!("{:.1} {}", scaled, UNITS[idx])
}

/// Kumpulkan semua file regular secara rekursif dari `root`.
fn collect_entries(root: &Path) -> Result<Vec<FileEntry>> {
    let mut result = Vec::new();
    for entry in WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let relative = path
            .strip_prefix(root)
            .unwrap_or(path)
            .to_string_lossy()
            .into_owned();
        let meta = fs::metadata(path)?;
        result.push(FileEntry {
            path: path.to_path_buf(),
            relative_path: relative,
            original_size: meta.len(),
        });
    }
    result.sort_by_key(|e| e.relative_path.clone());
    Ok(result)
}

struct FileEntry {
    path: PathBuf,
    relative_path: String,
    original_size: u64,
}

fn compute_tar_total_len(entries: &[FileEntry]) -> usize {
    let mut total = 0usize;
    for e in entries {
        total += TAR_BLOCK;
        total += e.original_size as usize;
        total += (TAR_BLOCK - (e.original_size as usize % TAR_BLOCK)) % TAR_BLOCK;
    }
    total + TAR_BLOCK * 2 // EOF
}

/// Tulis satu blok header tar POSIX ustar (512 byte).
///
/// Field (offset, ukuran):
///   name     0..100    path relatif
///   mode     100..108  "0000644\0"
///   uid      108..116  "0000000\0"
///   gid      116..124  "0000000\0"
///   size     124..136  octal 11 digit + NUL
///   mtime    136..148  octal 11 digit + NUL
///   chksum   148..156  octal 6 digit + NUL + spasi (dihitung terakhir)
///   typeflag 156       '0' = regular file
///   magic    257..262  "ustar\0"
///   version  263..265  "00"
fn write_tar_header(header: &mut [u8; TAR_BLOCK], name: &str, size: u64, typeflag: u8) {
    // name
    let name_bytes = name.as_bytes();
    let name_len = name_bytes.len().min(100);
    header[..name_len].copy_from_slice(&name_bytes[..name_len]);
    // mode
    header[100..108].copy_from_slice(b"0000644\0");
    // uid
    header[108..116].copy_from_slice(b"0000000\0");
    // gid
    header[116..124].copy_from_slice(b"0000000\0");
    // size
    let size_octal = format!("{:0>11o}\0", size);
    header[124..136].copy_from_slice(size_octal.as_bytes());
    // mtime (0 = sekarang)
    let mtime_octal = format!("{:0>11o}\0", 0u64);
    header[136..148].copy_from_slice(mtime_octal.as_bytes());
    // chksum placeholder
    header[148..156].copy_from_slice(b"        ");
    // typeflag
    header[156] = typeflag;
    // magic
    header[257..262].copy_from_slice(b"ustar");
    // version
    header[263..265].copy_from_slice(b"00");
    // Hitung checksum (jumlah seluruh byte, dengan chksum dianggap spasi).
    let checksum: u32 = header.iter().map(|&b| b as u32).sum();
    let checksum_str = format!("{:06o}\0 ", checksum);
    header[148..156].copy_from_slice(checksum_str.as_bytes());
}

/// Baca string (NUL-terminated) dari slice pada rentang `[start, start+len)`.
fn read_field_string(header: &[u8], start: usize, len: usize) -> String {
    let end = (start + len).min(header.len());
    let bytes = &header[start..end];
    let nul = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..nul]).into_owned()
}

/// Baca angka octal dari slice pada rentang `[start, start+len)`.
fn read_field_octal(header: &[u8], start: usize, len: usize) -> u64 {
    let end = (start + len).min(header.len());
    let bytes = &header[start..end];
    let text: String = bytes
        .iter()
        .copied()
        .take_while(|&b| b != 0 && b != b' ')
        .map(|b| b as char)
        .collect();
    u64::from_str_radix(&text, 8).unwrap_or(0)
}

// ──────────────────────────────────────────────
// Dekompresi
// ──────────────────────────────────────────────

/// Dekompres container `.dwce` yang dihasilkan dari folder ke `output_dir`.
///
/// Pipeline:
/// 1. Decompress container → raw tar stream bytes (via `container::decompress_file`).
/// 2. Parse header tar untuk menemukan posisi tiap file.
/// 3. Extract setiap file sesuai metadata ke output_dir.
pub fn decompress_dir(input: &Path, output_dir: &Path, jobs: usize) -> Result<DirReport> {
    // Step 1: dekompres container ke file sementara (tar stream mentah).
    let tmp = output_dir
        .parent()
        .map(|p| p.join(".dwce_tmp.tar"))
        .unwrap_or_else(|| PathBuf::from(".dwce_tmp.tar"));
    let restored = container::decompress_file(input, Some(&tmp), jobs)
        .context("gagal dekompresi container")?;

    let raw = fs::read(&restored).context("gagal membaca hasil dekompresi")?;
    fs::remove_file(&restored).ok();

    // Step 2: parse stream tar untuk menemukan semua file.
    let files = parse_tar_manifest(&raw)?;
    if files.is_empty() {
        bail!("stream tar kosong atau tidak valid");
    }

    // Step 3: ekstrak ke output_dir.
    extract_tar_stream(&raw, &files, output_dir)?;

    let total_size: u64 = files.iter().map(|f| f.original_size).sum();
    Ok(DirReport {
        total_files: files.len(),
        total_original_size: total_size,
        container_size: input.metadata().map(|m| m.len()).unwrap_or(0),
        files,
    })
}

/// Parse stream tar mentah → daftar file dengan offset & ukuran.
fn parse_tar_manifest(raw: &[u8]) -> Result<Vec<DirFile>> {
    let mut files = Vec::new();
    let mut pos = 0usize;

    while pos + TAR_BLOCK <= raw.len() {
        let header = &raw[pos..pos + TAR_BLOCK];

        // EOF: blok semua NUL.
        if header.iter().all(|&b| b == 0) {
            break;
        }

        let name = read_field_string(header, 0, 100);
        let size = read_field_octal(header, 124, 12);
        let typeflag = header[156];

        if name.is_empty() || typeflag == b'x' || typeflag == b'g' {
            // Extended header (PAX) — lewati saja.
            let pad = (TAR_BLOCK - (size as usize % TAR_BLOCK)) % TAR_BLOCK;
            pos += TAR_BLOCK + size as usize + pad;
            continue;
        }

        let pad = (TAR_BLOCK - (size as usize % TAR_BLOCK)) % TAR_BLOCK;
        let entry_total = TAR_BLOCK + size as usize + pad;

        // Untuk regular file ('0' atau 0/NUL) simpan metadata.
        if typeflag == b'0' || typeflag == 0 {
            files.push(DirFile {
                relative_path: name,
                original_size: size,
                crc: 0,
                offset: pos as u64,
                data_len: entry_total as u64,
            });
        }

        pos += entry_total;
    }

    Ok(files)
}

/// Extract semua file dari stream tar ke output_dir.
fn extract_tar_stream(raw: &[u8], files: &[DirFile], output_dir: &Path) -> Result<()> {
    for file in files {
        let target = output_dir.join(&file.relative_path);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).context(format!(
                "gagal membuat direktori parent: {}",
                parent.display()
            ))?;
        }

        let start = file.offset as usize;
        // Data dimulai 512 byte setelah awal blok header.
        let data_start = start + TAR_BLOCK;
        let data_len = file.original_size as usize;
        if data_start + data_len > raw.len() {
            bail!(
                "offset {}+{} melampaui batas stream ({})",
                data_start,
                data_len,
                raw.len()
            );
        }
        let data = &raw[data_start..data_start + data_len];

        let mut f = File::create(&target)
            .with_context(|| format!("gagal membuat file: {}", target.display()))?;
        f.write_all(data)
            .with_context(|| format!("gagal menulis file: {}", target.display()))?;
    }
    Ok(())
}
