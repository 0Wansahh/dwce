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

/// Dedup blok: file berisi beberapa salinan chunk yang sama persis harus
/// menghasilkan referensi dedup dan roundtrip identik.
#[test]
fn dedup_chunks_roundtrip() {
    let dir = tempdir().unwrap();
    let input = dir.path().join("repeat.bin");
    // 2 × 4MiB blocks of 0x42 first (at chunk boundaries), then
    // 5 × 1MiB varying blocks. The 0x42 blocks are at chunk 0 and 1
    // so dedup can detect them as identical.
    let big_block = vec![0x42u8; dwce::container::CHUNK_SIZE];
    let mut data = Vec::new();
    data.extend_from_slice(&big_block); // chunk 0: 0x42
    data.extend_from_slice(&big_block); // chunk 1: 0x42 (identical to chunk 0)
    // 5 × 1MiB varying content (different chunk keys than 0x42)
    let block = (0..1_000_000u32)
        .map(|i| (i % 251) as u8)
        .collect::<Vec<u8>>();
    for _ in 0..5 {
        data.extend_from_slice(&block);
    }
    std::fs::write(&input, &data).unwrap();

    let container = dir.path().join("repeat.bin.dwce");
    let report =
        dwce::container::compress_file(&input, &container, dwce::selector::Algorithm::Zstd, 19, 4)
            .unwrap();
    assert!(report.chunk_count > 1, "harus ada lebih dari 1 chunk");
    // Dedup harus menghemat ukuran: compressed_size harus lebih kecil
    // dari original_size karena chunk 0 dan 1 identik 0x42.
    assert!(
        report.compressed_size < report.original_size,
        "dedup harus menghemat ukuran: original={}, compressed={}",
        report.original_size,
        report.compressed_size
    );

    let out = dwce::container::decompress_file(&container, None, 4).unwrap();
    assert_eq!(
        std::fs::read(&out).unwrap(),
        data,
        "roundtrip dedup harus identik"
    );
    dwce::container::verify_file(&container, 4).unwrap();
}
