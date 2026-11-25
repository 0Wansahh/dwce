//! DWan Compression Engine — library inti.
//!
//! Phase 0: CLI dengan subcommand `compress` dan `decompress`,
//! memakai zstd sebagai satu-satunya algoritma yang berfungsi.

pub mod compressor;
pub mod detector;
pub mod selector;

use anyhow::Result;
use clap::{Parser, Subcommand};
use std::path::{Path, PathBuf};

/// CLI utama DWCE.
#[derive(Parser)]
#[command(
    name = "dwce",
    version,
    about = "DWan Compression Engine — kompresi file adaptif multi-algoritma"
)]
pub struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Kompres file menggunakan zstd.
    Compress {
        /// File input yang mau dikompres.
        input: PathBuf,
        /// File output. Default: nama input + ".zst".
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Level kompresi zstd (1 = cepat, 22 = maksimal). Default: 19.
        #[arg(short, long, default_value_t = 19, value_parser = clap::value_parser!(i32).range(1..=22))]
        level: i32,
    },
    /// Dekompres file zstd.
    Decompress {
        /// File input (hasil kompresi DWCE) yang mau didekompres.
        input: PathBuf,
        /// File output. Default: nama input tanpa ".zst".
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
}

impl Cli {
    /// Jalankan perintah CLI.
    pub fn run(&self) -> Result<()> {
        match &self.command {
            Commands::Compress {
                input,
                output,
                level,
            } => {
                let file_type = detector::detect(input)?;
                let algorithm = selector::select(file_type);
                match algorithm {
                    selector::Algorithm::Store => {
                        println!("Tipe terdeteksi: {:?} — data sudah terkompresi.", file_type);
                        println!(
                            "Kompresi dilewati (prinsip no-worse-than-original); tidak ada output dibuat."
                        );
                        Ok(())
                    }
                    selector::Algorithm::Zstd => {
                        let output = output
                            .clone()
                            .unwrap_or_else(|| default_compress_path(input));
                        compressor::compress_zstd(input, &output, *level)?;
                        report_sizes(input, &output);
                        println!(
                            "Kompres berhasil (zstd, level {}): {} -> {}",
                            level,
                            input.display(),
                            output.display()
                        );
                        Ok(())
                    }
                }
            }
            Commands::Decompress { input, output } => {
                let output = output
                    .clone()
                    .unwrap_or_else(|| default_decompress_path(input));
                compressor::decompress_zstd(input, &output)?;
                report_sizes(input, &output);
                println!(
                    "Dekompres berhasil: {} -> {}",
                    input.display(),
                    output.display()
                );
                Ok(())
            }
        }
    }
}

/// Path output default untuk kompresi: nama input + ".zst".
fn default_compress_path(input: &Path) -> PathBuf {
    let mut name = input.as_os_str().to_owned();
    name.push(".zst");
    PathBuf::from(name)
}

/// Path output default untuk dekompresi: hapus ekstensi ".zst" bila ada.
fn default_decompress_path(input: &Path) -> PathBuf {
    if let Some(stem) = input.to_str().and_then(|s| s.strip_suffix(".zst")) {
        PathBuf::from(stem)
    } else {
        let mut name = input.as_os_str().to_owned();
        name.push(".out");
        PathBuf::from(name)
    }
}

/// Cetak ukuran input/output dan rasio kompresi (transparansi hasil).
fn report_sizes(input: &Path, output: &Path) {
    let Ok(in_size) = std::fs::metadata(input).map(|m| m.len()) else {
        return;
    };
    let Ok(out_size) = std::fs::metadata(output).map(|m| m.len()) else {
        return;
    };
    if in_size == 0 {
        println!("Ukuran: {} -> {} bytes (input kosong)", in_size, out_size);
        return;
    }
    let ratio = in_size as f64 / out_size as f64;
    let pct = (1.0 - out_size as f64 / in_size as f64) * 100.0;
    println!(
        "Ukuran: {} -> {} bytes (rasio {:.2}:1, hemat {:.1}%)",
        in_size, out_size, ratio, pct
    );
}
