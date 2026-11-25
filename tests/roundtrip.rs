//! Test integrasi: kompres lalu dekompres harus mengembalikan data asli.

use std::fs;
use tempfile::tempdir;

#[test]
fn compress_decompress_roundtrip_text() {
    let dir = tempdir().unwrap();
    let input = dir.path().join("data.txt");
    let compressed = dir.path().join("data.txt.zst");
    let restored = dir.path().join("restored.txt");

    // Data teks berulang — representatif untuk file log/kode.
    let content = "DWCE roundtrip test\n".repeat(10_000);
    fs::write(&input, &content).unwrap();

    dwce::compressor::compress_zstd(&input, &compressed, 19).unwrap();
    dwce::compressor::decompress_zstd(&compressed, &restored).unwrap();

    let restored_content = fs::read_to_string(&restored).unwrap();
    assert_eq!(
        content, restored_content,
        "data setelah roundtrip harus identik"
    );
}

#[test]
fn compress_decompress_roundtrip_binary() {
    let dir = tempdir().unwrap();
    let input = dir.path().join("data.bin");
    let compressed = dir.path().join("data.bin.zst");
    let restored = dir.path().join("restored.bin");

    // Data biner pseudo-acak — uji bahwa byte non-teks ikut terjaga.
    let content: Vec<u8> = (0..100_000u32)
        .map(|i| (i.wrapping_mul(2654435761) >> 13) as u8)
        .collect();
    fs::write(&input, &content).unwrap();

    dwce::compressor::compress_zstd(&input, &compressed, 19).unwrap();
    dwce::compressor::decompress_zstd(&compressed, &restored).unwrap();

    let restored_content = fs::read(&restored).unwrap();
    assert_eq!(
        content, restored_content,
        "byte biner harus identik setelah roundtrip"
    );
}
