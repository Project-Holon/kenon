//! Makes a mod whose Pokemon in `slot` plays a GIF, front and back:
//! `gif_mod <rom> <gif> <slot> <new folder> [frames]` (only the first
//! `frames` different ones), and saves the frames it reads back as PNGs in
//! `<new folder>-frames`.

use std::sync::Arc;

use kenon_core::bridge::{encode_png, Bridge};
use kenon_core::flipbook::{apply, read, read_files, Side};
use kenon_core::project::Project;
use kenon_core::rom::Rom;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let slot: usize = a[3].parse().unwrap();
    let mut frames = read_files(&[&a[2]]).unwrap();
    if let Some(n) = a.get(5) {
        frames.dedup_by(|x, y| x.picture == y.picture);
        frames.truncate(n.parse().unwrap());
    }
    let side = Side { frames, lift: 0 };
    let name = std::path::Path::new(&a[4]).file_name().unwrap();
    let project = Project::create(a[4].as_ref(), &name.to_string_lossy(), None).unwrap();
    let bridge =
        Bridge::new(Rom::open(a[1].as_ref()).unwrap()).with_project(Some(Arc::new(project)));
    println!(
        "{:?}",
        apply(&bridge, slot, Some(&side), Some(&side)).unwrap()
    );
    let out = format!("{}-frames", a[4]);
    std::fs::create_dir_all(&out).unwrap();
    for (i, f) in read(&bridge, slot, false)
        .unwrap()
        .frames
        .iter()
        .enumerate()
    {
        std::fs::write(
            format!("{out}/{i:03}-{}.png", f.ticks),
            encode_png(&f.picture),
        )
        .unwrap();
    }
}
