//! Edits a script of a test project as the script editor does:
//! `rom_new_script <rom> <project>` lists the zones' own files,
//! `rom_new_script <rom> <project> <file>` prints one, and with a fourth
//! argument the text of that file becomes the script.

use kenon_core::bridge::Bridge;
use kenon_core::project::Project;
use kenon_core::rom::Rom;
use kenon_core::{scriptfiles, world, zonemap};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let project = Project::open(a[2].as_ref()).unwrap();
    let bridge = Bridge::new(Rom::open(a[1].as_ref()).unwrap()).with_project(Some(project.into()));
    let Some(file) = a.get(3) else {
        let zones = world::zones(&bridge).unwrap();
        for f in scriptfiles::list(&bridge).unwrap() {
            let places: Vec<_> = f.zones.iter().map(|&z| (z, &zones[z].place)).collect();
            println!("{} {places:?}", f.file);
        }
        return;
    };
    let file = file.parse().unwrap();
    match a.get(4) {
        Some(text) => {
            let text = std::fs::read_to_string(text).unwrap();
            scriptfiles::save(&bridge, file, &text, &[]).unwrap();
        }
        None => {
            let open = scriptfiles::open(&bridge, file).unwrap();
            println!("{}", open.text);
            for zone in open.about.zones {
                println!(
                    "// {zone}: {:?}",
                    zonemap::zone_map(&bridge, zone).unwrap().events
                );
            }
        }
    }
}
