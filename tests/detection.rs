//! Test integrasi Phase 1: deteksi tipe & perilaku adaptif melalui binary.

use std::fs;
use std::process::Command;
use tempfile::tempdir;

/// Kompres file yang sudah terkompresi (JPEG) harus dilewati, tanpa output.
#[test]
fn compress_already_compressed_is_skipped() {
    let dir = tempdir().unwrap();
    let input = dir.path().join("photo.jpg");
    let mut content = vec![0xFF, 0xD8, 0xFF, 0xE0]; // magic bytes JPEG
    content.extend_from_slice(&[0u8; 128]);
    fs::write(&input, &content).unwrap();

    let out = Command::new(env!("CARGO_BIN_EXE_dwce"))
        .args(["compress", input.to_str().unwrap()])
        .output()
        .unwrap();

    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("sudah terkompresi"),
        "harus melaporkan bahwa data sudah terkompresi, dapat: {stdout}"
    );
    // Tidak boleh ada file output yang dibuat.
    assert!(!dir.path().join("photo.jpg.zst").exists());
}

/// Kompres file teks tetap menghasilkan output .zst.
#[test]
fn compress_text_produces_output() {
    let dir = tempdir().unwrap();
    let input = dir.path().join("log.txt");
    fs::write(&input, "ERROR request timeout\n".repeat(500)).unwrap();

    let out = Command::new(env!("CARGO_BIN_EXE_dwce"))
        .args(["compress", input.to_str().unwrap()])
        .output()
        .unwrap();

    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("Kompres berhasil"), "dapat: {stdout}");
    assert!(dir.path().join("log.txt.zst").exists());
}

/// Deteksi dari path file nyata.
#[test]
fn detect_real_files() {
    let dir = tempdir().unwrap();
    let png = dir.path().join("img.png");
    fs::write(&png, [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00]).unwrap();
    assert_eq!(
        dwce::detector::detect(&png).unwrap(),
        dwce::detector::FileType::Png
    );

    let zip = dir.path().join("arc.zip");
    fs::write(&zip, b"PK\x03\x04archive").unwrap();
    assert_eq!(
        dwce::detector::detect(&zip).unwrap(),
        dwce::detector::FileType::Zip
    );

    let text = dir.path().join("notes.txt");
    fs::write(&text, "halo dunia, ini teks biasa\n".repeat(20)).unwrap();
    assert_eq!(
        dwce::detector::detect(&text).unwrap(),
        dwce::detector::FileType::Text
    );
}
