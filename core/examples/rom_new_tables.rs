//! Adds to a copied test project what single tables give a ROM: a TM, forms
//! of wild Pokemon, and every trainer's numbers and song.
//! `rom_new_tables <rom.nds> <project folder> <out.nds>`.
use kenon_core::bridge::{Bridge, Member};
use kenon_core::project::Project;
use kenon_core::rom::Rom;
use kenon_core::{machines, romexport, trainer_music};
use std::fs;
use std::path::Path;
use std::sync::Arc;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (rom, dir, out) = (Path::new(&a[0]), Path::new(&a[1]), Path::new(&a[2]));
    let project = Arc::new(Project::open(dir).unwrap());
    let mut b = Bridge::new(Rom::open(rom).unwrap()).with_project(Some(project));
    let reopen = |b: Bridge| b.with_project(Some(Arc::new(Project::open(dir).unwrap())));
    let tm = machines::add(&b, 560).unwrap();
    b = reopen(b);
    let item = machines::item_of(&b, tm).unwrap();
    println!("machine {tm} is item {item}");
    let mon = Member {
        arc: 16,
        index: 715,
    };
    let mut stats = b.member(mon).unwrap();
    stats[0x28 + tm / 8] |= 1 << (tm % 8);
    b.project().unwrap().write_member(16, 715, &stats).unwrap();
    let trainers = b.base_archive(92).unwrap().len();
    for t in 1..trainers {
        trainer_music::set(&b, t, Some(1145)).unwrap();
        if t == 1 {
            b = reopen(b);
        }
    }
    b = reopen(b);
    let line = "ivs=31,31,31,31,31,31 evs=252,0,0,252,4,0 nature=modest shiny=1 ability=hidden";
    let text: String = (1..trainers).map(|t| format!("{t}.0 = {line}\n")).collect();
    let tables = dir.join("eidos/tables");
    fs::write(tables.join("trainer_mons.txt"), text).unwrap();
    let mut forms = String::new();
    for index in 0..112 {
        let m = Member { arc: 126, index };
        let Ok(mut table) = b.member(m) else { break };
        for half in 0..table.len() / 2 {
            if half * 2 % 0xE8 >= 8 {
                let at = half * 2;
                let v = u16::from_le_bytes([table[at], table[at + 1]]);
                if [559, 610].contains(&(v & 0x7FF)) {
                    table[at..at + 2].copy_from_slice(&585u16.to_le_bytes());
                }
            }
        }
        b.project()
            .unwrap()
            .write_member(126, index, &table)
            .unwrap();
        forms += &format!("{index}.grass.* = 1\n{index}.grass.* = 2 season=winter\n");
    }
    fs::write(tables.join("wild_forms.txt"), forms).unwrap();
    let project = Project::open(dir).unwrap();
    let report = romexport::export(rom, &project, out, None, None).unwrap();
    for n in &report.notes {
        println!("{:?} {}: {}", n.fate, n.title, n.detail);
    }
}
