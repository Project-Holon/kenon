//! What the Walking sprites page shows of a mod, for a look at it outside
//! the app: `followers_page <rom> <mod folder> <out dir>` writes the list,
//! the names, and every walking sprite's frames and Pokemon's icon.

use std::path::Path;
use std::sync::Arc;

use kenon_core::bridge::Bridge;
use kenon_core::followers::{list, Sex};
use kenon_core::project::Project;
use kenon_core::rom::Rom;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let [_, rom, root, out] = &args[..] else {
        eprintln!("usage: followers_page <rom> <mod folder> <out dir>");
        std::process::exit(2);
    };
    let project = Arc::new(Project::open(Path::new(root)).expect("mod"));
    let bridge = Bridge::new(Rom::open(rom.as_ref()).expect("ROM")).with_project(Some(project));
    let out = Path::new(out);
    std::fs::create_dir_all(out).unwrap();
    let save = |path: &str| {
        if let Ok(a) = bridge.serve(path) {
            let file = path.replace(['/', ':', '?', '='], "_");
            std::fs::write(out.join(file), &a.bytes).unwrap();
        }
    };
    let all = list(&bridge).unwrap();
    for f in &all.list {
        for s in &f.sprites {
            let sex = match s.sex {
                Sex::Male => 0,
                Sex::Female => 1,
                Sex::Any => 2,
            };
            for i in 0..s.frames {
                save(&format!(
                    "follower/{}/{}/{sex}/{}/{i}",
                    f.species, s.form, s.shiny as u8
                ));
            }
        }
    }
    std::fs::write(
        out.join("followers.json"),
        serde_json::to_string(&all).unwrap(),
    )
    .unwrap();
}
