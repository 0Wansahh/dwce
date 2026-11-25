//! Test integrasi: kompres container lalu dekompres harus mengembalikan data asli.

use std::fs;
use tempfile::tempdir;

#[test]
fn compress_decompress_roundtrip_text() {
    let dir = tempdir().unwrap();
    let input = dir.path().join("data.txt");
    let compressed = dir.path().join("data.txt.dwce");

    // Data teks berulang — representatif untuk file log/kode.
    let content = "DWCE roundtrip test\n".repeat(10_000);
    fs::write(&input, &content).unwrap();

    dwce::container::compress_file(&input, &compressed, dwce::selector::Algorithm::Zstd, 19, 4)
        .unwrap();
    let restored = dwce::container::decompress_file(&compressed, None, 4).unwrap();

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
    let compressed = dir.path().join("data.bin.dwce");

    // Data biner pseudo-acak — uji bahwa byte non-teks ikut terjaga.
    let content: Vec<u8> = (0..100_000u32)
        .map(|i| (i.wrapping_mul(2654435761) >> 13) as u8)
        .collect();
    fs::write(&input, &content).unwrap();

    dwce::container::compress_file(&input, &compressed, dwce::selector::Algorithm::Zstd, 19, 4)
        .unwrap();
    let restored = dwce::container::decompress_file(&compressed, None, 4).unwrap();

    let restored_content = fs::read(&restored).unwrap();
    assert_eq!(
        content, restored_content,
        "byte biner harus identik setelah roundtrip"
    );
}
