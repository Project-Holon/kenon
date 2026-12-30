//! Adds to a copied test project a new Poke Ball, a tuned Great Ball, other
//! starters and a particle file with more room.
//! `rom_new_balls <rom.nds> <project folder> <out.nds>`.
use kenon_core::bridge::Bridge;
use kenon_core::project::Project;
use kenon_core::rom::Rom;
use kenon_core::starters::{self, Starters};
use kenon_core::{balls, content, particle_limits, romexport};
use std::path::Path;
use std::sync::Arc;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (rom, dir, out) = (Path::new(&a[0]), Path::new(&a[1]), Path::new(&a[2]));
    let open = || Some(Arc::new(Project::open(dir).unwrap()));
    let mut b = Bridge::new(Rom::open(rom).unwrap()).with_project(open());
    // A copy of the Net Ball, and the game's Great Ball.
    let new = content::add(&b, "items", 6, "Fairy Ball").unwrap();
    b = b.with_project(open());
    let keys = |k: &[(&str, &str)]| {
        k.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    };
    let line = [
        ("ratio", "255"),
        ("type", "normal"),
        ("type.2", "bug"),
        ("friendship", "222"),
        ("heal", "1"),
    ];
    balls::set(&b, new, 6, keys(&line)).unwrap();
    balls::set(&b, 3, 3, keys(&[("ratio", "200"), ("friendship", "111")])).unwrap();
    println!("item {} {:?}", new, balls::get(&b, new));
    let files = balls::get(&b, new).unwrap().particles;
    let more = particle_limits::Limits {
        emitters: 60,
        particles: 900,
    };
    particle_limits::set(b.project().unwrap(), files[0], more).unwrap();
    let species = [715, 133, 25];
    starters::set(&b, &Starters { species, level: 7 }).unwrap();
    let report = romexport::export(rom, &Project::open(dir).unwrap(), out, None, None).unwrap();
    for n in &report.notes {
        println!("{:?} {}: {} {:?}", n.fate, n.title, n.detail, n.paths);
    }
}
