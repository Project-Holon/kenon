//! `rom_new_anim <rom> <project> <move>` prints a move's animation script,
//! and with a fourth argument the text of that file becomes the script.

use kenon_core::bridge::Bridge;
use kenon_core::move_anims::{script_text, set_script};
use kenon_core::project::Project;
use kenon_core::rom::Rom;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let project = Project::open(a[2].as_ref()).unwrap();
    let bridge = Bridge::new(Rom::open(a[1].as_ref()).unwrap()).with_project(Some(project.into()));
    let id = a[3].parse().unwrap();
    match a.get(4) {
        Some(text) => set_script(&bridge, id, &std::fs::read_to_string(text).unwrap()).unwrap(),
        None => println!("{}", script_text(&bridge, id).unwrap().unwrap()),
    }
}
