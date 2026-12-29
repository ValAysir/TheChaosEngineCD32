//! A number for the rules of this build: two games that play together must have the same.

use std::path::Path;

fn add(sum: &mut u64, path: &Path) {
    println!("cargo:rerun-if-changed={}", path.display());
    if path.is_dir() {
        let mut all: Vec<_> = std::fs::read_dir(path).into_iter().flatten().flatten().map(|e| e.path()).collect();
        all.sort();
        all.iter().for_each(|p| add(sum, p));
    } else if path.extension().is_some_and(|e| e == "rs") && !path.to_string_lossy().contains("tests") {
        // Windows may have other line ends.
        for b in std::fs::read(path).unwrap_or_default().into_iter().filter(|&b| b != b'\r') {
            *sum = (*sum ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
        }
    }
}

fn main() {
    let mut sum = 0xcbf2_9ce4_8422_2325;
    for source in ["../ce-data/src", "../ce-sim/src", "src/online/session.rs", "src/scene.rs"] {
        add(&mut sum, Path::new(source));
    }
    println!("cargo:rustc-env=CE_RULES={sum}");
}
