//! Entry point CLI DWCE.
//!
//! Sengaja dibuat tipis — semua logika ada di library (`lib.rs`),
//! sehingga logika bisa diuji tanpa menjalankan binary.

use clap::Parser;

fn main() {
    let cli = dwce::Cli::parse();
    if let Err(err) = cli.run() {
        eprintln!("Error: {err:#}");
        std::process::exit(1);
    }
}
