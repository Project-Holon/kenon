//! A project written as a ROM, against the user's ROM. Set `KENON_ROM` to
//! run these; without it they pass without doing anything. Set
//! `KENON_EXPORT_DIR` for the folder the 256 MB copies go to (one at a
//! time, removed at the end); else the system's temporary folder.

use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use kenon_core::battle_places::Baker;
use kenon_core::bridge::Bridge;
use kenon_core::narc::Narc;
use kenon_core::project::Project;
use kenon_core::rom::{crc16, Rom};
use kenon_core::romexport::{self, Fate, Report};
use kenon_core::rommods::Compiler;
use kenon_core::{lz, msg, newmap};

/// With the compiler for a mod's code, when KENON_ZIG names one.
fn compiled<T>(run: impl FnOnce(Option<Compiler>) -> T) -> T {
    let zig = std::env::var_os("KENON_ZIG").map(PathBuf::from);
    let cache = std::env::temp_dir().join("kenon-zig");
    run(zig.as_deref().map(|zig| Compiler { zig, cache: &cache }))
}

/// The maps battles stand on are made when KENON_BAKER names a program that
/// hands its arguments to `battle_places::run_worker` (`examples/baker.rs`),
/// and kept in KENON_PLACES.
fn export(rom: &Path, project: &Project, to: &Path) -> Result<Report, String> {
    let worker = std::env::var_os("KENON_BAKER").map(PathBuf::from);
    let cache = std::env::var_os("KENON_PLACES").map(PathBuf::from);
    let cache = cache.unwrap_or_else(|| std::env::temp_dir().join("kenon-places"));
    let baker = worker.as_deref().map(|worker| Baker {
        worker,
        cache: &cache,
        progress: &|done, all| println!("places {done} of {all}"),
    });
    compiled(|c| romexport::export(rom, project, to, c, baker))
}

fn check(rom: &Path, project: &Project) -> Result<Report, String> {
    compiled(|c| romexport::check(rom, project, c))
}

/// The tests write the same file, one after the other.
static ALONE: Mutex<()> = Mutex::new(());

fn same_bytes(a: &Path, b: &Path) -> bool {
    let (mut a, mut b) = (fs::File::open(a).unwrap(), fs::File::open(b).unwrap());
    let (mut x, mut y) = (vec![0; 1 << 20], vec![0; 1 << 20]);
    loop {
        let n = a.read(&mut x).unwrap();
        if n == 0 {
            return b.read(&mut y).unwrap() == 0;
        }
        if b.read_exact(&mut y[..n]).is_err() || x[..n] != y[..n] {
            return false;
        }
    }
}

/// Compares every file and archive member of the new ROM with the game's or
/// the expected bytes. Gives (files, members, expected ones found).
fn compare(
    old: &Rom,
    new: &Rom,
    members: &BTreeMap<(String, usize), Vec<u8>>,
) -> (usize, usize, usize) {
    let mut paths: Vec<&str> = old.paths().collect();
    paths.sort_unstable();
    let (mut files, mut all, mut mine) = (0, 0, 0);
    for path in paths {
        let (a, b) = (old.file(path).unwrap(), new.file(path).unwrap());
        files += 1;
        if !a.starts_with(b"NARC") {
            assert!(a == b, "{path}");
            continue;
        }
        let (a, b) = (Narc::parse(a).unwrap(), Narc::parse(b).unwrap());
        for i in 0..a.len().max(b.len()) {
            all += 1;
            match members.get(&(path.to_string(), i)) {
                Some(want) => {
                    assert!(b.raw(i).unwrap() == want, "{path}/{i}");
                    mine += 1;
                }
                None if i < a.len() => assert!(a.raw(i) == b.raw(i), "{path}/{i}"),
                None => assert!(b.raw(i).unwrap().is_empty(), "{path}/{i}"),
            }
        }
    }
    for n in 0..old.overlays().len() as u16 {
        assert!(old.overlay(n).unwrap() == new.overlay(n).unwrap());
    }
    assert!(old.arm9().unwrap() == new.arm9().unwrap());
    assert!(old.arm7().unwrap() == new.arm7().unwrap());
    assert!(old.banner().unwrap() == new.banner().unwrap());
    (files, all, mine)
}

fn left(r: &Report, title: &str) -> bool {
    r.notes
        .iter()
        .any(|n| n.fate == Fate::Left && n.title == title)
}

#[test]
fn a_project_becomes_a_rom() {
    let Some(rom) = std::env::var_os("KENON_ROM").map(PathBuf::from) else {
        return;
    };
    let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
    let temp = tempfile::tempdir().unwrap();
    let dir = std::env::var_os("KENON_EXPORT_DIR").map_or(temp.path().into(), PathBuf::from);
    let out = dir.join("kenon-export-test.nds");
    let project = Project::create(&temp.path().join("mod"), "Test", None).unwrap();
    let old = Rom::open(&rom).unwrap();

    // Nothing changed: the same ROM, byte for byte.
    let r = export(&rom, &project, &out).unwrap();
    assert_eq!((r.changed_files, r.notes.len()), (0, 0));
    assert!(same_bytes(&rom, &out));
    // The ROM it reads is refused as the target, and so is the mod folder.
    assert!(export(&rom, &project, &rom).is_err());
    assert!(export(&rom, &project, &project.root.join("x.nds")).is_err());

    // One changed member of the same size stays in place.
    let mut want = BTreeMap::new();
    let narc = |p: &str| Narc::parse(old.file(p).unwrap()).unwrap();
    let mut stats = narc("a/0/1/6").raw(1).unwrap().to_vec();
    stats[0] = 99;
    project.write_member(16, 1, &stats).unwrap();
    want.insert(("a/0/1/6".to_string(), 1), stats);
    let r = export(&rom, &project, &out).unwrap();
    assert_eq!((r.replaced, r.changed_files, r.moved_files), (1, 1, 0));
    assert_eq!(compare(&old, &Rom::open(&out).unwrap(), &want).2, 1);

    // Larger and added members, text lines, and parts of a mod the ROM does
    // not take yet.
    let chunks = narc("a/0/0/8");
    let mut chunk = chunks.raw(0).unwrap().to_vec();
    chunk.extend(vec![0; 0x1234]);
    project.write_member(8, 0, &chunk).unwrap();
    want.insert(("a/0/0/8".to_string(), 0), chunk);
    let past = chunks.len() + 1;
    project.write_member(8, past, b"new member").unwrap();
    want.insert(("a/0/0/8".to_string(), past), b"new member".to_vec());
    let lines = [(1, "Kenon\\nline".to_string())].into();
    project.write_msg_lines(2, 203, &lines).unwrap();
    // Japanese has no line files of its own.
    let own = kenon_core::reference::language_of(&old);
    let mine = [(2, "Own".to_string())].into();
    if own.is_some() {
        project.write_msg_lines_in(2, 203, own, &mine).unwrap();
    }
    let mine_in = own.is_some() as usize;
    let other = if own == Some("fr") { "de" } else { "fr" };
    project
        .write_msg_lines_in(2, 203, Some(other), &mine)
        .unwrap();
    let rows = [(312, vec![1])].into();
    project.write_table_rows("particles", &rows).unwrap();
    fs::write(project.root.join("odd.bin"), b"x").unwrap();
    let mut project = Project::open(&project.root).unwrap();
    project.manifest.other.push("limit.types = 17".into());
    project.manifest.other.push("code = mod.wasm".into());
    project.manifest.other.push("later = 1".into());

    let seen = check(&rom, &project).unwrap();
    let r = export(&rom, &project, &out).unwrap();
    assert_eq!(seen, r);
    assert_eq!((r.replaced, r.added, r.lines), (2, 1, 1 + mine_in));
    for title in ["Translations", "Other files", "Code", "Other mod lines"] {
        assert!(left(&r, title), "{title}");
    }
    let new = Rom::open(&out).unwrap();
    // The text bank: two lines changed, the others as they were.
    let bank = |rom: &Rom| {
        let raw = Narc::parse(rom.file("a/0/0/2").unwrap()).unwrap();
        raw.raw(203).unwrap().to_vec()
    };
    let units = |b: &[u8]| -> Vec<Vec<u16>> {
        let plain = lz::decompress_if_compressed(b).into_owned();
        let bank = msg::Bank::parse(&plain).unwrap();
        bank.messages().iter().map(|m| m.units.clone()).collect()
    };
    let (a, b) = (units(&bank(&old)), units(&bank(&new)));
    assert_eq!(a.len(), b.len());
    assert_eq!(msg::plain(&b[1], None), "Kenon\\nline");
    assert!(own.is_none() || msg::plain(&b[2], None) == "Own");
    assert!((0..a.len()).all(|i| i == 1 || (i == 2 && own.is_some()) || a[i] == b[i]));
    want.insert(("a/0/0/2".to_string(), 203), bank(&new));
    let counts = compare(&old, &new, &want);
    assert_eq!(counts.2, 4);
    println!(
        "{counts:?} files, members, the project's; {} moved",
        r.moved_files
    );
    let (h, g) = (old.header().unwrap(), new.header().unwrap());
    let at = |b: &[u8], i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap());
    println!(
        "used {:#x} to {:#x}, total {:#x} to {:#x}",
        at(&h, 0x80),
        at(&g, 0x80),
        at(&h, 0x210),
        at(&g, 0x210)
    );
    assert_eq!(crc16(&g[..0x15E]).to_le_bytes(), g[0x15E..0x160]);
    // The end of the DS part, the DSi part's place and the CRC change.
    let moved = [
        0x80..0x84,
        0x90..0x94,
        0x15E..0x160,
        0x1C0..0x1C4,
        0x1D0..0x1D4,
        0x1E8..0x1EC,
        0x210..0x214,
        0x220..0x224,
        0x228..0x22C,
    ];
    for i in 0..h.len() {
        assert!(
            h[i] == g[i] || moved.iter().any(|r| r.contains(&i)),
            "{i:#x}"
        );
    }

    // Files that go after the DS part, before the moved DSi part.
    let big = vec![0x5A; 3 << 20];
    project.write_member(8, 1, &big).unwrap();
    want.insert(("a/0/0/8".to_string(), 1), big);
    let r = export(&rom, &project, &out).unwrap();
    let new = Rom::open(&out).unwrap();
    compare(&old, &new, &want);
    let g = new.header().unwrap();
    let start = |b: &[u8]| u16::from_le_bytes([b[0x92], b[0x93]]) as usize * 0x8_0000;
    let (from, to) = (start(&h), start(&g));
    assert!(to > from && at(&g, 0x80) as usize <= to);
    assert!(r.size as usize - at(&g, 0x210) as usize <= 0x8_0000);
    // The game refuses a file from there on, and the part itself is whole.
    let (a, b) = (fs::read(&rom).unwrap(), fs::read(&out).unwrap());
    let fat = at(&g, 0x48) as usize;
    let ends = b[fat..fat + at(&g, 0x4C) as usize].as_chunks::<8>().0;
    assert!(ends.iter().all(|e| at(e, 4) as usize <= to));
    let size = at(&h, 0x210) as usize - from;
    assert!(a[from..from + size] == b[to..to + size]);
    for i in [0x1C0, 0x1D0, 0x1E8, 0x220] {
        assert_eq!(at(&g, i) - at(&h, i), (to - from) as u32, "{i:#x}");
    }
    println!("large: {} moved, {} MB", r.moved_files, r.size >> 20);
    fs::remove_file(&out).unwrap();
}

/// The type matchups go into the battle overlay, and nothing else changes.
#[test]
fn type_matchups_go_into_the_code() {
    let Some(rom) = std::env::var_os("KENON_ROM").map(PathBuf::from) else {
        return;
    };
    let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
    let temp = tempfile::tempdir().unwrap();
    let dir = std::env::var_os("KENON_EXPORT_DIR").map_or(temp.path().into(), PathBuf::from);
    let out = dir.join("kenon-export-test.nds");
    let project = Project::create(&temp.path().join("mod"), "Test", None).unwrap();
    // Water does no damage to Fire, Normal doubles against everything.
    let lines = [(0, "8 ".repeat(17)), (10, "4 4 4 4 4 4 4 4 4 0".into())].into();
    project.write_table_lines("type_chart", &lines, "").unwrap();
    let r = export(&rom, &project, &out).unwrap();
    assert_eq!((r.tables, r.changed_files, r.moved_files), (1, 1, 0));
    assert!(r.notes.is_empty(), "{:?}", r.notes);
    let (old, new) = (Rom::open(&rom).unwrap(), Rom::open(&out).unwrap());
    let mut changed = 0;
    for n in 0..old.overlays().len() as u16 {
        let (a, b) = (old.overlay(n).unwrap(), new.overlay(n).unwrap());
        assert_eq!(a.len(), b.len());
        let differ = (0..a.len()).filter(|&i| a[i] != b[i]).count();
        assert!(differ == 0 || n == 93, "overlay {n}");
        changed += differ;
    }
    println!("{changed} bytes of overlay 93 differ");
    assert!(changed > 0 && changed <= 17 + 10);
    let bridge = |rom: Rom| kenon_core::bridge::Bridge::new(rom);
    let chart = kenon_core::battle::type_chart(&bridge(new)).unwrap();
    let game = kenon_core::battle::type_chart(&bridge(old)).unwrap();
    assert_eq!(chart[0], [8; 17]);
    assert_eq!(chart[10][9], 0);
    assert!((1..17).filter(|&i| i != 10).all(|i| chart[i] == game[i]));
    fs::remove_file(&out).unwrap();
}

/// Shops, TMs, icons, healing amounts and Poke Ball numbers go into the code
/// and the item records, and kenon reads them back from the new ROM.
#[test]
fn tables_go_into_the_code() {
    use kenon_core::bridge::Bridge;
    use kenon_core::code::Image;
    use kenon_core::shops;
    let Some(rom) = std::env::var_os("KENON_ROM").map(PathBuf::from) else {
        return;
    };
    let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
    let temp = tempfile::tempdir().unwrap();
    let dir = std::env::var_os("KENON_EXPORT_DIR").map_or(temp.path().into(), PathBuf::from);
    let out = dir.join("kenon-export-test.nds");
    let project = Project::create(&temp.path().join("mod"), "Test", None).unwrap();
    let put = |name: &str, text: &str| {
        let dir = project.root.join("eidos/tables");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(format!("{name}.txt")), text).unwrap();
    };
    let old = Bridge::new(Rom::open(&rom).unwrap());
    let mut want = shops::game(&old).unwrap();

    // Shorter and equal lists stay where they are.
    put("shops", "mart.5 = 4 3 2\nmart.0 = 17 4\nbp.0 = 1:65535\n");
    let r = export(&rom, &project, &out).unwrap();
    assert_eq!((r.tables, r.changed_files, r.moved_files), (1, 1, 0));
    want.marts[5] = vec![4, 3, 2];
    want.marts[0] = vec![17, 4];
    want.prizes[0] = vec![(1, 65535)];
    assert_eq!(
        shops::game(&Bridge::new(Rom::open(&out).unwrap())).unwrap(),
        want
    );

    // A list grows by what others leave, and the lists move.
    put(
        "shops",
        "mart.5 = 4 3 2\nmart.0 = 1 2 3 4 5 6 7 8 9\nbp.1 = 5:6\nbp.2 = 5:6 7:8 9:1\n",
    );
    let mut want = shops::game(&old).unwrap();
    want.marts[5] = vec![4, 3, 2];
    want.marts[0] = (1..=9).collect();
    want.prizes[1] = vec![(5, 6)];
    want.prizes[2] = vec![(5, 6), (7, 8), (9, 1)];
    let r = export(&rom, &project, &out).unwrap();
    assert_eq!((r.tables, r.notes.len()), (1, 0));
    assert_eq!(
        shops::game(&Bridge::new(Rom::open(&out).unwrap())).unwrap(),
        want
    );
    // One list longer, no other one shorter: the most that fits.
    let most = (3..=40).take_while(|n| {
        let row: Vec<String> = (100..100 + n).map(|i: u32| i.to_string()).collect();
        put("shops", &format!("mart.0 = {}\n", row.join(" ")));
        !left(&check(&rom, &project).unwrap(), "Poké Mart stock")
    });
    println!("list 0 grows from 2 to {:?} items", most.last());

    put("shops", "mart.5 = 4 3 2\n");
    put("type_chart", "0 = 8 8\n");
    put("machine_moves", "TM01 = 33\nTM95 = 45\nHM01 = 100\n");
    put("item_icons", "17 = 2 3\n626 = 4 5\n627 = 6 7\n");
    put("icon_palette", "1 = 2\n699 = 1 0\n700 = 1\n");
    put("item_heal", "17 = hp=100\n155 = held_hp=30\n");
    let r = export(&rom, &project, &out).unwrap();
    println!("{r:#?}");
    // Overlays 21 and 93 and the item records.
    assert_eq!((r.tables, r.changed_files, r.moved_files), (6, 3, 0));
    let (a, b) = (Rom::open(&rom).unwrap(), Rom::open(&out).unwrap());
    let (x, y) = (a.arm9().unwrap(), b.arm9().unwrap());
    assert_eq!(x.len(), y.len());
    let main: Vec<usize> = (0..x.len()).filter(|&i| x[i] != y[i]).collect();
    println!(
        "{} bytes of the ARM9 differ, from {:#x} to {:#x}",
        main.len(),
        main[0],
        main[main.len() - 1]
    );
    assert!(main.len() <= 6 + 8 + 2 && main[0] > 0x4000);
    let mut battle = Vec::new();
    for n in 0..a.overlays().len() as u16 {
        let (x, y) = (a.overlay(n).unwrap(), b.overlay(n).unwrap());
        assert_eq!(x.len(), y.len());
        let differ: Vec<usize> = (0..x.len()).filter(|&i| x[i] != y[i]).collect();
        assert!(differ.is_empty() || [21, 93].contains(&n), "overlay {n}");
        if n == 93 {
            battle = differ;
        }
    }
    println!("overlay 93: {:x?}", battle);
    let new = Bridge::new(b);
    let (old, new) = (old, new);
    let code = new.code().unwrap();
    let game = old.code().unwrap();
    let (_, at) = code.table_at("machine_moves").unwrap();
    let mv = |i: u32| code.u16_at(Image::Arm9, at + i * 2).unwrap();
    // The table is in item order: TM01, HM01 after TM92, TM95 last.
    assert_eq!((mv(0), mv(92), mv(100)), (33, 100, 45));
    assert_eq!(mv(1), game.u16_at(Image::Arm9, at + 2).unwrap());
    let (_, at) = code.table_at("item_icons").unwrap();
    assert_eq!(code.u32_at(Image::Arm9, at + 17 * 4), Some(3 << 16 | 2));
    assert_eq!(code.u32_at(Image::Arm9, at + 626 * 4), Some(5 << 16 | 4));
    let (_, at) = code.table_at("icon_palette").unwrap();
    assert_eq!(code.read(Image::Arm9, at + 1, 1), Some(&[0x22][..]));
    assert_eq!(code.read(Image::Arm9, at + 699, 1), Some(&[0x01][..]));
    let heal = |i: usize| kenon_core::item_heal::get(&new, i).unwrap();
    use kenon_core::item_heal::Hp;
    assert_eq!(heal(17).hp, Some(Hp::Fixed(100)));
    assert_eq!(heal(155).held, Some(30));

    // What the game has no number for needs code of ours, and none is left out.
    put("machine_moves", "TM96 = 5\n");
    put("item_heal", "26 = hp=500\n");
    put(
        "balls",
        "3 = 3 ratio=2.5\n6 = 6 type=fire\n10 = 10 per_turn=0.5\n15 = 15 ratio=6 turns=2\n2 = 2 ratio=2.1\n4 = 4 heal=1\n",
    );
    let r = export(&rom, &project, &out).unwrap();
    assert!(
        r.notes.iter().all(|n| n.fate != Fate::Left),
        "{:#?}",
        r.notes
    );
    let (a, b) = (Rom::open(&rom).unwrap(), Rom::open(&out).unwrap());
    assert!(a.overlay(232).unwrap().len() < b.overlay(232).unwrap().len());
    fs::remove_file(&out).unwrap();
}

/// A new overworld character and a new interior, as kenon makes them.
#[test]
fn new_characters() {
    let Some(rom) = std::env::var_os("KENON_ROM").map(PathBuf::from) else {
        return;
    };
    let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
    let temp = tempfile::tempdir().unwrap();
    let dir = std::env::var_os("KENON_EXPORT_DIR").map_or(temp.path().into(), PathBuf::from);
    let out = dir.join("kenon-export-test.nds");
    let project = Project::create(&temp.path().join("mod"), "Test", None).unwrap();
    let old = Rom::open(&rom).unwrap();
    let narc = |p: &str| Narc::parse(old.file(p).unwrap()).unwrap();
    // Rows for the codes 0x3002 and 0x3000, in that order; 0x3001 is free.
    let mut table = narc("a/0/4/8").raw(0).unwrap().to_vec();
    let game = table.len();
    for code in [0x3002u16, 0x3000] {
        let mut row = table[4 + 28..4 + 56].to_vec();
        row[..2].copy_from_slice(&code.to_le_bytes());
        table.extend(row);
    }
    table[..4].copy_from_slice(&801u32.to_le_bytes());
    project.write_member(48, 0, &table).unwrap();
    let r = export(&rom, &project, &out).unwrap();
    println!("{:?}", r.notes);
    let new = Rom::open(&out).unwrap();
    let rows = Narc::parse(new.file("a/0/4/8").unwrap())
        .unwrap()
        .raw(0)
        .unwrap()
        .to_vec();
    assert_eq!(rows.len(), game + 3 * 28);
    assert!(rows[4..game] == table[4..game]);
    let code = |r: usize| u16::from_le_bytes([rows[4 + r * 28], rows[5 + r * 28]]);
    assert_eq!((code(799), code(800), code(801)), (0x3000, 10, 0x3002));
    let (x, y) = (old.arm9().unwrap(), new.arm9().unwrap());
    let differ: Vec<usize> = (0..x.len()).filter(|&i| x[i] != y[i]).collect();
    println!(
        "ARM9 from {:#x} to {:#x}",
        differ[0],
        differ[differ.len() - 1]
    );
    assert!(differ[differ.len() - 1] - differ[0] < 64);
    fs::remove_file(&out).unwrap();
}

/// A mod's C goes into the ROM once there is a compiler, and what a ROM has
/// no use for is named. An allocator with a big block of its own fits, as
/// the ROM's takes its place.
#[test]
fn a_mods_code_is_compiled() {
    let Some(rom) = std::env::var_os("KENON_ROM").map(PathBuf::from) else {
        return;
    };
    let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("mod");
    Project::create(&root, "Test", None).unwrap();
    fs::create_dir_all(root.join("src")).unwrap();
    let code = "typedef unsigned long size_t;
        static char block[1 << 20];
        static size_t used;
        void *malloc(size_t n) { used += n; return block + used - n; }
        int eidos_popup(const char *text);
        int eidos_zone(void);
        int eidos_state_store(const void *data, unsigned size);
        int eidos_mod_start(void)
        {
            char *mine = malloc(20);
            mine[0] = eidos_zone();
            eidos_popup(mine);
            return eidos_state_store(mine, 1) * 0;
        }
        void eidos_mod_stop(void) {}
        ";
    fs::write(root.join("src/mod.c"), code).unwrap();
    let project = Project::open(&root).unwrap();
    let named = |r: &Report, title: &str| {
        let note = r.notes.iter().find(|n| n.title == title);
        note.map(|n| n.detail.clone()).unwrap_or_default()
    };
    let without = romexport::check(&rom, &project, None).unwrap();
    assert!(named(&without, "Code").contains("compiler"));
    if std::env::var_os("KENON_ZIG").is_none() {
        return;
    }
    let with = check(&rom, &project).unwrap();
    assert_eq!(named(&with, "Code"), "");
    let nothing = "Calls of the mod's code that do nothing in a ROM";
    assert_eq!(named(&with, nothing), "popup");

    fs::write(root.join("src/mod.c"), "int broken(void) { return x; }").unwrap();
    let wrong = check(&rom, &project).unwrap_err();
    assert!(wrong.contains("src/mod.c, line 1"), "{wrong}");
}

/// An interior a door was given: its header, and every file the header and
/// the matrix name, are in the ROM where the game looks for them.
#[test]
fn an_added_interior_is_complete() {
    let Some(rom) = std::env::var_os("KENON_ROM").map(PathBuf::from) else {
        return;
    };
    const TOWN: usize = 397;
    const CENTER: usize = 398;
    let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
    let temp = tempfile::tempdir().unwrap();
    let dir = std::env::var_os("KENON_EXPORT_DIR").map_or(temp.path().into(), PathBuf::from);
    let out = dir.join("kenon-export-test.nds");
    let root = temp.path().join("mod");
    Project::create(&root, "Test", None).unwrap();
    let project = std::sync::Arc::new(Project::open(&root).unwrap());
    let bridge = Bridge::new(Rom::open(&rom).unwrap()).with_project(Some(project.clone()));
    let zone = newmap::own_interior(&bridge, TOWN, 0).unwrap();
    let r = export(&rom, &project, &out).unwrap();
    assert!(r.notes.iter().any(|n| n.title == "New maps"));

    let new = Rom::open(&out).unwrap();
    let narc = |p: &str| Narc::parse(new.file(p).unwrap()).unwrap();
    let half = |b: &[u8], at: usize| u16::from_le_bytes([b[at], b[at + 1]]) as usize;
    let table = narc("a/0/1/2").raw(0).unwrap().to_vec();
    assert_eq!(table.len(), (zone + 1) * 48);
    let row = |z: usize| &table[z * 48..(z + 1) * 48];
    let (mine, game) = (row(zone), row(CENTER));
    for (at, path) in [
        (0x04, "a/0/0/9"),
        (0x06, "a/0/5/7"),
        (0x08, "a/0/5/7"),
        (0x0A, "a/0/0/3"),
        (0x16, "a/1/2/5"),
    ] {
        let arc = narc(path);
        let (a, b) = (arc.raw(half(mine, at)), arc.raw(half(game, at)));
        assert!(a.is_ok() && b.is_ok(), "{path}");
        assert_ne!(half(mine, at), half(game, at), "{path}");
        if at == 0x04 {
            let (a, b) = (a.unwrap(), b.unwrap());
            assert_eq!(a[..8], b[..8]);
            let chunks = narc("a/0/0/8");
            for i in (8..8 + half(a, 4) * half(a, 6) * 4).step_by(4) {
                let id = |m: &[u8]| u32::from_le_bytes(m[i..i + 4].try_into().unwrap());
                if id(a) != u32::MAX {
                    assert!(
                        chunks.raw(id(a) as usize).unwrap() == chunks.raw(id(b) as usize).unwrap()
                    );
                }
            }
        }
    }
    fs::remove_file(&out).unwrap();
}

/// Every archive of the ROM is rebuilt from its own members to its own
/// bytes: one with a single changed byte differs in that byte alone.
#[test]
fn every_archive_rebuilds() {
    let Some(rom) = std::env::var_os("KENON_ROM").map(PathBuf::from) else {
        return;
    };
    let temp = tempfile::tempdir().unwrap();
    let old = Rom::open(&rom).unwrap();
    let project = Project::create(&temp.path().join("mod"), "Test", None).unwrap();
    let (mut archives, mut changed) = (0, 0);
    let mut paths: Vec<String> = old.paths().map(str::to_string).collect();
    paths.sort_unstable();
    for path in paths.iter().filter(|p| p.starts_with("a/")) {
        let Ok(narc) = Narc::parse(old.file(path).unwrap()) else {
            continue;
        };
        archives += 1;
        let digits: String = path.chars().filter(char::is_ascii_digit).collect();
        // The members as they are: the check rebuilds the archive and stops
        // when its bytes differ, and then nothing is changed.
        for (i, raw) in narc.iter_raw().enumerate().take(1) {
            project
                .write_member(digits.parse().unwrap(), i, raw)
                .unwrap();
            changed += 1;
        }
    }
    let r = check(&rom, &project).unwrap();
    assert_eq!((r.changed_files, r.moved_files), (0, 0));
    println!("{archives} archives rebuilt, {changed} members");
    assert!(archives > 200);
}

/// A tool, not a test: writes `KENON_PROJECT` to `KENON_EXPORT_OUT`.
#[test]
#[ignore]
fn export_a_project() {
    let var = |name: &str| PathBuf::from(std::env::var_os(name).expect("a path"));
    let project = Project::open(&var("KENON_PROJECT")).unwrap();
    // As the app does when it opens one.
    kenon_core::flipbook::repair_stills(&project).unwrap();
    let r = export(&var("KENON_ROM"), &project, &var("KENON_EXPORT_OUT")).unwrap();
    println!("{r:#?}");
}

/// A new type: its chart and files, the names in the Pokedex's search, and the
/// icon rows of new items and Pokemon.
#[test]
fn a_new_type_and_new_icons() {
    use kenon_core::code::{CodeImages, Image};
    let Some(rom) = std::env::var_os("KENON_ROM").map(PathBuf::from) else {
        return;
    };
    let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
    let temp = tempfile::tempdir().unwrap();
    let dir = std::env::var_os("KENON_EXPORT_DIR").map_or(temp.path().into(), PathBuf::from);
    let out = dir.join("kenon-export-test.nds");
    let root = temp.path().join("mod");
    Project::create(&root, "Test", None).unwrap();
    let open = || {
        let project = std::sync::Arc::new(Project::open(&root).unwrap());
        Bridge::new(Rom::open(&rom).unwrap()).with_project(Some(project))
    };
    assert_eq!(kenon_core::types::add(&open(), "Fairy", 0).unwrap(), 17);
    let mut chart = kenon_core::types::chart(&open()).unwrap();
    chart[15][17] = 0;
    chart[17][15] = 8;
    kenon_core::types::set_chart(&open(), &chart).unwrap();
    let mut manifest = fs::read_to_string(root.join("eidos_mod.txt")).unwrap();
    manifest += "limit.items = 627\nlimit.species = 700\n";
    fs::write(root.join("eidos_mod.txt"), manifest).unwrap();
    let tables = root.join("eidos/tables");
    fs::write(tables.join("item_icons.txt"), "627 = 4321 1234\n").unwrap();

    let project = Project::open(&root).unwrap();
    let r = export(&rom, &project, &out).unwrap();
    assert!(!left(&r, "New types"), "{:?}", r.notes);
    let new = std::sync::Arc::new(Rom::open(&out).unwrap());
    let code = CodeImages::from_rom(new.clone());
    let block = code.bytes(Image::Overlay(232)).unwrap();
    let holds = |b: &[u8]| block.windows(b.len()).any(|w| w == b);
    assert!(holds(&chart.concat()), "the chart");
    let icon: Vec<u8> = [4321u16, 1234]
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    assert!(holds(&icon), "item icon 627");
    let narc = Narc::parse(new.file("a/0/0/2").unwrap()).unwrap();
    let last = |bank: usize| {
        let plain = lz::decompress_if_compressed(narc.raw(bank).unwrap()).into_owned();
        let bank = msg::Bank::parse(&plain).unwrap();
        let m = bank.messages();
        (m.len(), msg::plain(&m[m.len() - 1].units, None))
    };
    if kenon_core::reference::language_of(&new).is_some() {
        assert_eq!(last(277), (257, "Fairy".into()));
    }
    fs::remove_file(&out).unwrap();
}
