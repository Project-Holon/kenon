//! Builds the places' scene code (`scene/`, C), which the ROM export runs.

use std::path::{Path, PathBuf};

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for path in entries.flatten().map(|e| e.path()) {
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "c") {
            out.push(path);
        }
    }
}

/// A number for all the code that makes a place: finished ones are kept
/// (`src/battle_places.rs`), and made again when it changes.
fn code_sum(scene: &Path) -> u64 {
    let mut files = vec![
        PathBuf::from("src/battle_places.rs"),
        PathBuf::from("src/maprender.rs"),
        PathBuf::from("src/maprender/battle.rs"),
        PathBuf::from("src/nsbmd_write.rs"),
    ];
    let mut dirs = vec![scene.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for path in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = path.path();
            if path.is_dir() {
                dirs.push(path);
            } else {
                files.push(path);
            }
        }
    }
    files.sort();
    let mut sum = 0xcbf2_9ce4_8422_2325u64;
    for path in files {
        println!("cargo::rerun-if-changed={}", path.display());
        let bytes = std::fs::read(&path).unwrap_or_default();
        // (Git may write the ends of lines another way on another computer.)
        for b in bytes.into_iter().filter(|&b| b != b'\r') {
            sum = (sum ^ b as u64).wrapping_mul(0x100_0000_01b3);
        }
    }
    sum
}

fn main() {
    let scene = Path::new("scene");
    let mut files = Vec::new();
    sources(scene, &mut files);
    files.sort();
    let mut build = cc::Build::new();
    build
        .files(files)
        .std("c11")
        .warnings(false)
        // Debug code takes ten times as long for the same bytes.
        .opt_level(2)
        .define("_CRT_SECURE_NO_WARNINGS", None);
    for dir in [
        "src/sdk",
        "gen",
        "src/engine",
        "src/engine/g3d",
        "src/engine/world",
        "src/engine/world/map",
        "src/engine/world/remade",
        "src/engine/world/remade/rock",
    ] {
        build.include(scene.join(dir));
    }
    build.compile("kenon-scene");
    println!("cargo::rustc-env=KENON_PLACES_CODE={:x}", code_sum(scene));
    println!("cargo::rerun-if-changed=scene");
}
