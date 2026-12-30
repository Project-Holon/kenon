//! A test project with one of each kind of new entry, and its ROM:
//! `rom_new_content <rom.nds> <project folder> <out.nds>`.
//! Every wild Pokemon is the new one. It knows the new move, has the new
//! ability and always holds the new item.
use kenon_core::bridge::{Bridge, Member};
use kenon_core::project::Project;
use kenon_core::rom::Rom;
use kenon_core::{content, handlers, move_anims, romexport, species_add};
use std::path::Path;
use std::sync::Arc;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (rom, dir, out) = (Path::new(&a[0]), Path::new(&a[1]), Path::new(&a[2]));
    let project = Arc::new(Project::create(dir, "New content", None).unwrap());
    let mut b = Bridge::new(Rom::open(rom).unwrap()).with_project(Some(project));
    let reopen = |b: Bridge| b.with_project(Some(Arc::new(Project::open(dir).unwrap())));
    let mv = content::add(&b, "moves", 85, "Storm Bolt").unwrap();
    b = reopen(b);
    let mv2 = content::add(&b, "moves", 53, "Lovethrower").unwrap();
    b = reopen(b);
    let item = content::add(&b, "items", 234, "Moss Snack").unwrap(); // Leftovers
    b = reopen(b);
    let ab = content::add(&b, "abilities", 22, "Glare").unwrap(); // Intimidate
    b = reopen(b);
    let mon = species_add::add(&b, 25, "Voltwing", None).unwrap();
    b = reopen(b);
    let mon2 = species_add::add(&b, 495, "Leaflet", None).unwrap();
    b = reopen(b);
    println!("move {mv} item {item} ability {ab} species {mon}");
    let p = Project::open(dir).unwrap();
    for (kind, id, base) in [
        ("move", mv, 85),
        ("move", mv2, 53),
        ("ability", ab, 22),
        ("item", item, 234),
    ] {
        let row = vec![handlers::Part {
            base,
            keys: Default::default(),
        }];
        let params = handlers::params(kind, None).unwrap();
        if let Err(e) = handlers::set(&p, kind, &params, id, Some(row)) {
            println!("{kind} handler: {e}");
        }
    }
    // One new move plays its base's script, the other has its own.
    move_anims::copy_script(&b, mv2, 57).unwrap();
    for mon in [mon, mon2] {
        let mut stats = b
            .member(Member {
                arc: 16,
                index: mon,
            })
            .unwrap();
        println!("items {:?} abilities {:?}", &stats[12..18], &stats[24..27]);
        for k in 0..3 {
            stats[12 + 2 * k..14 + 2 * k].copy_from_slice(&(item as u16).to_le_bytes());
            stats[24 + k] = ab as u8;
        }
        stats[8] = 255;
        p.write_member(16, mon, &stats).unwrap();
        let mut learn = Vec::new();
        for (m, l) in [(mv as u16, 1), (mv2 as u16, 1), (0xFFFF, 0xFFFFu16)] {
            learn.extend_from_slice(&m.to_le_bytes());
            learn.extend_from_slice(&l.to_le_bytes());
        }
        p.write_member(18, mon, &learn).unwrap();
    }
    for index in 0.. {
        let Ok(mut m) = b.member(Member { arc: 126, index }) else {
            break;
        };
        if m.is_empty() || m.len() % 232 != 0 {
            continue;
        }
        for season in m.as_chunks_mut::<232>().0 {
            if season[0] != 0 {
                season[0] = 60;
            }
            for (i, slot) in season[8..].as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let mon = [mon, mon2][i % 2];
                if slot[0] != 0 || slot[1] != 0 {
                    slot[..2].copy_from_slice(&(mon as u16).to_le_bytes());
                }
            }
        }
        p.write_member(126, index, &m).unwrap();
    }
    let r = romexport::export(rom, &Project::open(dir).unwrap(), out, None, None).unwrap();
    for n in &r.notes {
        println!("{:?} {}: {}", n.fate, n.title, n.detail);
    }
}
