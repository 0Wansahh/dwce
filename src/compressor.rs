//! Mesin kompresi DWCE — lapisan rendah untuk algoritma zstd.
//!
//! Phase 0: fokus pada zstd sebagai algoritma tunggal yang berfungsi.
//! Algoritma lain (brotli, lzma, lz4) dan pemilihan adaptif menyusul
//! di Phase 1/2 sesuai `docs/ARCHITECTURE.md`.

use anyhow::Result;
use std::fs::File;
use std::io::{BufReader, BufWriter, Write};
use std::path::Path;

/// Kompres file `input` ke file `output` menggunakan zstd secara streaming.
///
/// Streaming berarti file tidak dimuat penuh ke memori — aman untuk file besar
/// (misalnya 100MB) karena konsumsi memori tetap konstan.
pub fn compress_zstd(input: &Path, output: &Path, level: i32) -> Result<()> {
    let input_file = BufReader::new(File::open(input)?);
    let output_file = BufWriter::new(File::create(output)?);

    let mut encoder = zstd::stream::write::Encoder::new(output_file, level)?;
    // Salin isi input ke encoder; encoder mengompresi sambil menulis.
    let mut reader = input_file;
    std::io::copy(&mut reader, &mut encoder)?;
    // finish() menulis frame zstd penuh dan mengembalikan writer ke pemanggil.
    encoder.finish()?;

    Ok(())
}

/// Dekompres file zstd `input` ke file `output`.
pub fn decompress_zstd(input: &Path, output: &Path) -> Result<()> {
    let input_file = BufReader::new(File::open(input)?);
    let output_file = BufWriter::new(File::create(output)?);

    let mut decoder = zstd::stream::read::Decoder::new(input_file)?;
    let mut writer = output_file;
    std::io::copy(&mut decoder, &mut writer)?;
    writer.flush()?;

    Ok(())
}
