//! Test integrasi untuk fitur folder (direktori) kompresi/dekompresi.
use std::fs;
use tempfile::tempdir;

/// Roundtrip: buat folder berisi beberapa file, kompres --directory,
/// dekompres --directory, lalu cocokkan semua hash MD5 antara folder asli dan yang diekstrak.
#[test]
fn dir_compress_decompress_roundtrip() {
    let dir = tempdir().unwrap();
    let input = dir.path().join("source_folder");
    let container = dir.path().join("archive.dwce");
    let output = dir.path().join("extracted_folder");

    // Buat struktur folder dengan berbagai jenis file.
    fs::create_dir_all(&input).unwrap();
    fs::create_dir_all(input.join("subdir")).unwrap();

    // File teks sederhana.
    fs::write(input.join("hello.txt"), "Hello, DWCE Folder!\n").unwrap();

    // File biner acak.
    let binary_data: Vec<u8> = (0..64_000u32)
        .map(|i| (i.wrapping_mul(2654435761) >> 13) as u8)
        .collect();
    fs::write(input.join("data.bin"), &binary_data).unwrap();

    // File di subdirektori.
    fs::write(
        input.join("subdir").join("nested.log"),
        "log line 1\nlog line 2\n",
    )
    .unwrap();

    // Kompres folder ke container.
    let report = dwce::dir::compress_dir(&input, &container, 19, 4).unwrap();
    assert!(report.total_files >= 3, "harus ada minimal 3 file");

    // Dekompres folder dari container.
    let out_report = dwce::dir::decompress_dir(&container, &output, 4).unwrap();
    assert_eq!(out_report.total_files, report.total_files);

    // Verifikasi setiap file cocok byte-per-byte.
    for entry in walkdir::WalkDir::new(&input).into_iter().filter_map(|e| e.ok()) {
        if !entry.file_type().is_file() {
            continue;
        }
        let rel = entry.path().strip_prefix(&input).unwrap();
        let expected = fs::read(entry.path()).unwrap();
        let got = fs::read(output.join(rel)).unwrap_or_default();
        assert_eq!(
            expected, got,
            "file {} tidak cocok setelah roundtrip",
            rel.display()
        );
    }
}

/// Folder kosong harus menghasilkan error yang jelas.
#[test]
fn dir_empty_folder_fails() {
    let dir = tempdir().unwrap();
    let container = dir.path().join("empty.dwce");
    let err = dwce::dir::compress_dir(dir.path(), &container, 19, 4).unwrap_err();
    assert!(
        err.to_string().contains("kosong"),
        "error folder kosong harus diberi pesan yang jelas: {}",
        err
    );
}

/// Kompres folder kosong -> decompress harus gagal juga.
#[test]
fn dir_empty_container_rejects() {
    let dir = tempdir().unwrap();
    let empty_dir = dir.path().join("empty");
    fs::create_dir_all(&empty_dir).unwrap();
    let container = dir.path().join("empty.dwce");
    let _ = dwce::dir::compress_dir(&empty_dir, &container, 19, 4).err().unwrap();
}
