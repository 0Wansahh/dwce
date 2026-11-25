//! Pemilihan algoritma kompresi adaptif berdasarkan jenis file.
//!
//! Phase 1: matriks sederhana — data yang sudah terkompresi disimpan mentah
//! (`Store`), sisanya dikompresi zstd. Matriks diperluas di Phase 2+
//! (brotli untuk teks, lzma untuk arsip dingin, dst.).

use crate::detector::FileType;

/// Algoritma kompresi yang tersedia.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Algorithm {
    /// Kompresi zstd (cepat + rasio bagus, default).
    Zstd,
    /// Kompresi xz/lzma (rasio kompresi terbaik, lebih lambat).
    Xz,
    /// Tanpa kompresi — data sudah terkompresi, simpan apa adanya.
    Store,
}

impl Algorithm {
    /// Nama algoritma untuk ditampilkan ke pengguna.
    pub fn name(&self) -> &'static str {
        match self {
            Algorithm::Zstd => "zstd",
            Algorithm::Xz => "xz",
            Algorithm::Store => "store",
        }
    }
}

impl std::str::FromStr for Algorithm {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(match s.to_lowercase().as_str() {
            "zstd" => Algorithm::Zstd,
            "xz" => Algorithm::Xz,
            "store" | "" => Algorithm::Store,
            other => anyhow::bail!("algoritma tidak dikenal: {other}"),
        })
    }
}

impl std::fmt::Display for Algorithm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

/// Pilih algoritma terbaik untuk jenis file tertentu.
///
/// Logika inti *no-worse-than-original*: kalau data sudah terkompresi,
/// jangan buang waktu (dan berisiko membuat file lebih besar) — simpan mentah.
pub fn select(file_type: FileType) -> Algorithm {
    if file_type.is_already_compressed() {
        Algorithm::Store
    } else {
        Algorithm::Zstd
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detector::FileType;

    #[test]
    fn already_compressed_maps_to_store() {
        assert_eq!(select(FileType::Jpeg), Algorithm::Store);
        assert_eq!(select(FileType::Png), Algorithm::Store);
        assert_eq!(select(FileType::Zip), Algorithm::Store);
        assert_eq!(select(FileType::Mp4), Algorithm::Store);
    }

    #[test]
    fn compressible_maps_to_zstd() {
        assert_eq!(select(FileType::Text), Algorithm::Zstd);
        assert_eq!(select(FileType::Binary), Algorithm::Zstd);
        assert_eq!(select(FileType::Pdf), Algorithm::Zstd);
    }
}
