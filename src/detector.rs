//! Deteksi jenis file dari magic bytes + heuristic konten.
//!
//! Phase 1: mengenali apakah sebuah file adalah teks (sangat kompresibel),
//! data yang sudah terkompresi (JPEG, PNG, ZIP, ...), atau biner arbitrer.
//! Hasil deteksi dipakai `selector` untuk memilih algoritma terbaik.

use std::fs::File;
use std::io::Read;
use std::path::Path;

/// Jenis file yang dikenali DWCE.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileType {
    /// Teks / kode / log — sangat kompresibel.
    Text,
    /// Gambar JPEG — sudah terkompresi.
    Jpeg,
    /// Gambar PNG — sudah terkompresi.
    Png,
    /// Gambar GIF — sudah terkompresi.
    Gif,
    /// Arsip ZIP — sudah terkompresi.
    Zip,
    /// Arsip GZIP — sudah terkompresi.
    Gzip,
    /// Arsip BZIP2 — sudah terkompresi.
    Bzip2,
    /// Arsip XZ — sudah terkompresi.
    Xz,
    /// Dokumen PDF (sering sudah terkompresi di dalam).
    Pdf,
    /// Video MP4 — sudah terkompresi.
    Mp4,
    /// Biner arbitrer — kompresibilitas tidak pasti.
    Binary,
}

impl FileType {
    /// Apakah file ini sudah terkompresi sehingga tidak menguntungkan
    /// untuk dikompresi lagi (prinsip *no-worse-than-original*).
    pub fn is_already_compressed(&self) -> bool {
        matches!(
            self,
            FileType::Jpeg
                | FileType::Png
                | FileType::Gif
                | FileType::Zip
                | FileType::Gzip
                | FileType::Bzip2
                | FileType::Xz
                | FileType::Mp4
        )
    }
}

/// Jumlah byte yang dibaca untuk deteksi (cukup untuk magic bytes + heuristic teks).
const SAMPLE_SIZE: usize = 4096;

/// Deteksi jenis file dari path.
pub fn detect(path: &Path) -> std::io::Result<FileType> {
    let mut file = File::open(path)?;
    let mut sample = vec![0u8; SAMPLE_SIZE];
    let n = file.read(&mut sample)?;
    sample.truncate(n);
    Ok(detect_bytes(&sample))
}

/// Deteksi jenis file dari sampel byte (dipisah agar mudah diuji).
pub fn detect_bytes(sample: &[u8]) -> FileType {
    // 1) Magic bytes — paling andal untuk format biner.
    if sample.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return FileType::Jpeg;
    }
    if sample.starts_with(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]) {
        return FileType::Png;
    }
    if sample.starts_with(b"GIF8") {
        return FileType::Gif;
    }
    if sample.starts_with(b"PK\x03\x04")
        || sample.starts_with(b"PK\x05\x06")
        || sample.starts_with(b"PK\x07\x08")
    {
        return FileType::Zip;
    }
    if sample.starts_with(&[0x1F, 0x8B]) {
        return FileType::Gzip;
    }
    if sample.starts_with(b"BZh") {
        return FileType::Bzip2;
    }
    if sample.starts_with(&[0xFD, 0x37, 0x7A, 0x58, 0x5A, 0x00]) {
        return FileType::Xz;
    }
    if sample.starts_with(b"%PDF") {
        return FileType::Pdf;
    }
    if sample.len() >= 12 && &sample[4..8] == b"ftyp" {
        return FileType::Mp4;
    }

    // 2) Heuristic teks — kalau bukan format biner yang dikenal.
    if is_text(sample) {
        return FileType::Text;
    }

    FileType::Binary
}

/// Heuristic: apakah sampel tampak seperti teks (printable ASCII / UTF-8)?
fn is_text(sample: &[u8]) -> bool {
    if sample.is_empty() {
        return false;
    }
    // NUL byte adalah penanda kuat data biner.
    if sample.contains(&0x00) {
        return false;
    }
    let text_like = sample
        .iter()
        .filter(|&&b| {
            (0x09..=0x0D).contains(&b)   // tab, LF, CR, FF
                || (0x20..=0x7E).contains(&b) // printable ASCII
                || (0x80..=0xBF).contains(&b) // kontinuasi UTF-8
        })
        .count();
    text_like as f64 / sample.len() as f64 >= 0.9
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_known_binary_magic() {
        assert_eq!(
            detect_bytes(&[0xFF, 0xD8, 0xFF, 0xE0, 0x00]),
            FileType::Jpeg
        );
        assert_eq!(
            detect_bytes(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]),
            FileType::Png
        );
        assert_eq!(detect_bytes(b"GIF89a"), FileType::Gif);
        assert_eq!(detect_bytes(b"PK\x03\x04rest"), FileType::Zip);
        assert_eq!(detect_bytes(&[0x1F, 0x8B, 0x08]), FileType::Gzip);
        assert_eq!(detect_bytes(b"BZh9"), FileType::Bzip2);
        assert_eq!(
            detect_bytes(&[0xFD, 0x37, 0x7A, 0x58, 0x5A, 0x00]),
            FileType::Xz
        );
        assert_eq!(detect_bytes(b"%PDF-1.7"), FileType::Pdf);
        assert_eq!(
            detect_bytes(&[0, 0, 0, 0, b'f', b't', b'y', b'p', b'i', b's', b'o', b'm']),
            FileType::Mp4
        );
    }

    #[test]
    fn detects_text_and_binary() {
        assert_eq!(
            detect_bytes(b"2026-11-25 ERROR request timeout\n"),
            FileType::Text
        );
        assert_eq!(
            detect_bytes(b"fn main() { println!(\"hi\"); }"),
            FileType::Text
        );
        // Byte acak dengan NUL → biner.
        assert_eq!(
            detect_bytes(&[0x00, 0x01, 0xFF, 0x80, 0x42]),
            FileType::Binary
        );
    }
}
