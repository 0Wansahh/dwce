//! DWan Compression Engine — library inti.
//!
//! Phase 1: deteksi tipe & seleksi adaptif.
//! Phase 2: format container `.dwce` (header + index + chunks + footer).
//! Phase 6: dukung kompresi folder (rekursif) via stream tar internal.

pub mod container;
pub mod detector;
pub mod dir;
pub mod selector;

use crate::dir::format_size;
use crate::selector::Algorithm;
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
    /// Kompres file/folder menjadi container .dwce (adaptif).
    Compress {
        /// File atau folder input yang mau dikompres.
        input: PathBuf,
        /// File output. Default: nama input + ".dwce".
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Level kompresi zstd (1 = cepat, 22 = maksimal). Default: 19.
        #[arg(short, long, default_value_t = 19, value_parser = clap::value_parser!(i32).range(1..=22))]
        level: i32,
        /// Jumlah thread kompresi paralel. Default: semua core.
        #[arg(short, long, default_value_t = default_jobs())]
        jobs: usize,
        /// Algoritma kompresi: zstd (cepat), xz (rasio terbaik), store (tidak dikompresi).
        /// Jika tidak diisi, DWCE akan memilih otomatis berdasarkan tipe file.
        #[arg(short, long)]
        algorithm: Option<String>,
        /// Input adalah folder: rekursif kompres semua file menjadi satu container.
        #[arg(short, long)]
        directory: bool,
    },
    /// Dekompres container .dwce.
    Decompress {
        /// File input (hasil kompresi DWCE) yang mau didekompres.
        input: PathBuf,
        /// File/output folder. Default: nama file asli yang tersimpan di header.
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Jumlah thread dekompresi paralel. Default: semua core.
        #[arg(short, long, default_value_t = default_jobs())]
        jobs: usize,
        /// Container dibuat dari folder (output sebagai folder, bukan file tunggal).
        #[arg(short, long)]
        directory: bool,
    },
    /// Verifikasi integritas container .dwce (tanpa menulis file apa pun).
    Verify {
        /// File container .dwce yang mau diverifikasi.
        input: PathBuf,
        /// Jumlah thread verifikasi paralel. Default: semua core.
        #[arg(short, long, default_value_t = default_jobs())]
        jobs: usize,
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
                jobs,
                algorithm,
                directory,
            } => {
                if *directory {
                    // Folder mode: tidak perlu deteksi tipe file tunggal.
                    let out = output
                        .clone()
                        .unwrap_or_else(|| default_compress_path(input));
                    let report = dir::compress_dir(input, &out, *level, *jobs)?;
                    println!("Thread: {}", jobs);
                    println!(
                        "Kompres berhasil: {} -> {} ({} file)",
                        input.display(),
                        out.display(),
                        report.total_files
                    );
                    return Ok(());
                }
                let file_type = detector::detect(input)?;
                let algorithm = match &algorithm {
                    Some(a) => a.parse::<Algorithm>().unwrap_or(Algorithm::Zstd),
                    None => selector::select(file_type),
                };
                let output = output
                    .clone()
                    .unwrap_or_else(|| default_compress_path(input));
                let report = container::compress_file(input, &output, algorithm, *level, *jobs)?;

                println!(
                    "Tipe terdeteksi: {:?} — algoritma: {}",
                    file_type, algorithm
                );
                report_sizes(report.original_size, report.compressed_size);
                if report.stored_chunks > 0 {
                    println!(
                        "Chunk: {} ({} disimpan mentah karena tidak terkompresi)",
                        report.chunk_count, report.stored_chunks
                    );
                } else {
                    println!("Chunk: {}", report.chunk_count);
                }
                println!("Thread: {jobs}");
                println!(
                    "Kompres berhasil: {} -> {}",
                    input.display(),
                    output.display()
                );
                Ok(())
            }
            Commands::Decompress {
                input,
                output,
                jobs,
                directory,
            } => {
                if *directory {
                    let out_dir = output
                        .clone()
                        .unwrap_or_else(|| {
                            input
                                .file_stem()
                                .map(|s| s.to_string_lossy().into_owned())
                                .unwrap_or_else(|| "extracted".to_string())
                                .into()
                        });
                    let report = dir::decompress_dir(input, &out_dir, *jobs)?;
                    println!(
                        "Dekompres berhasil: {} -> {} ({} file, {} bytes)",
                        input.display(),
                        out_dir.display(),
                        report.total_files,
                        format_size(report.total_original_size)
                    );
                    return Ok(());
                }
                let out = container::decompress_file(input, output.as_deref(), *jobs)?;
                let in_size = std::fs::metadata(input).map(|m| m.len()).unwrap_or(0);
                let out_size = std::fs::metadata(&out).map(|m| m.len()).unwrap_or(0);
                println!("Ukuran: {in_size} -> {out_size} bytes (hasil terverifikasi SHA-256 ✓)");
                println!(
                    "Dekompres berhasil: {} -> {}",
                    input.display(),
                    out.display()
                );
                Ok(())
            }
            Commands::Verify { input, jobs } => {
                let report = container::verify_file(input, *jobs)?;
                println!("Ukuran container: {} bytes", report.compressed_size);
                println!("Ukuran asli: {} bytes", report.original_size);
                println!("Chunk: {}", report.chunk_count);
                println!("Thread: {jobs}");
                println!("Verifikasi OK ✓ (CRC32 per chunk + SHA-256 seluruh data)");
                Ok(())
            }
        }
    }
}

/// Jumlah thread default: semua core logis (minimal 1).
fn default_jobs() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
}

/// Path output default untuk kompresi: nama input + ".dwce".
fn default_compress_path(input: &Path) -> PathBuf {
    let mut name = input.as_os_str().to_owned();
    name.push(".dwce");
    PathBuf::from(name)
}

/// Cetak ukuran input/output dan rasio kompresi (transparansi hasil).
fn report_sizes(in_size: u64, out_size: u64) {
    if in_size == 0 {
        println!("Ukuran: {in_size} -> {out_size} bytes (input kosong)");
        return;
    }
    let ratio = in_size as f64 / out_size as f64;
    let pct = (1.0 - out_size as f64 / in_size as f64) * 100.0;
    println!("Ukuran: {in_size} -> {out_size} bytes (rasio {ratio:.2}:1, hemat {pct:.1}%)");
}
