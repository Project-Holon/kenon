//! Ground edits against the user's ROM. Set `KENON_ROM` to run them, and
//! `KENON_OUT` to a folder to get pictures.

use std::path::Path;
use std::sync::Arc;

use kenon_core::bridge::{Bridge, Member};
use kenon_core::code::Image;
use kenon_core::project::Project;
use kenon_core::rom::Rom;
use kenon_core::terrain::{self, Copy, Ground};
use kenon_core::{nsbmd, zonemap};

const CHUNKS: u16 = 8;
/// Accumula Town.
const TOWN: usize = 397;

fn u32_at(b: &[u8], at: usize) -> usize {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap()) as usize
}

fn model(chunk: &[u8]) -> nsbmd::Model {
    nsbmd::parse(&chunk[u32_at(chunk, 4)..]).unwrap()
}

fn same(a: &nsbmd::Model, b: &nsbmd::Model) -> usize {
    assert_eq!(a.shapes.len(), b.shapes.len());
    let mut n = 0;
    for (s, t) in a.shapes.iter().zip(&b.shapes) {
        assert_eq!(s.len(), t.len());
        for (x, y) in s.iter().zip(t) {
            assert_eq!(format!("{x:?}"), format!("{y:?}"));
            n += 1;
        }
    }
    n
}

#[test]
fn every_piece_writes_back() {
    let Some(rom) = std::env::var_os("KENON_ROM") else {
        return;
    };
    let b = Bridge::new(Rom::open(rom.as_ref()).unwrap());
    // The rule for level tiles: the first normal points up.
    let up = b
        .code()
        .filter(|c| c.game_code() == "IRBO")
        .and_then(|c| c.read(Image::Overlay(21), 0x021D_B9A0, 6));
    assert!(up.is_none_or(|n| n == [0, 0, 254, 15, 0, 0]));
    let count = b.base_archive(CHUNKS).unwrap().len();
    let mut wrong = 0;
    let (mut triangles, mut counted, mut old_size, mut new_size) = (0, 0, 0, 0);
    for index in 0..count {
        let bytes = b.member(Member { arc: CHUNKS, index }).unwrap();
        let mut g = Ground::read(&bytes).unwrap_or_else(|e| panic!("{index}: {e}"));
        let back = g.write(&bytes).unwrap();
        if back != bytes {
            let at = back.iter().zip(&bytes).position(|(a, b)| a != b);
            println!(
                "piece {index}: {} and {} bytes, first at {at:?}",
                back.len(),
                bytes.len()
            );
            wrong += 1;
        }
        let m = u32_at(&bytes, 4);
        let head = m + u32_at(&bytes, m + 16);
        let at = head + 8 + 8 + 8 + 4;
        let info = head + u32_at(&bytes, at) + 0x24;
        let half = |k: usize| u16::from_le_bytes([bytes[info + k * 2], bytes[info + k * 2 + 1]]);
        counted += ([0, 1, 2, 3].map(|k| half(k) as usize) == g.counts()) as usize;
        // Every list encoded anew: other bytes, the same triangles.
        g.encode_all();
        let again = g.write(&bytes).unwrap();
        triangles += same(&model(&bytes), &model(&again));
        old_size += bytes.len();
        new_size += again.len();
    }
    assert_eq!(wrong, 0);
    println!("{count} pieces, {triangles} triangles, header counts agree in {counted}, {old_size} -> {new_size} bytes");
}

fn open(rom: &Path, name: &str) -> (Bridge, std::path::PathBuf) {
    let root = std::env::temp_dir().join(format!("kenon-terrain-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    Project::create(&root, "Terrain", None).unwrap();
    let p = Project::open(&root).unwrap();
    let b = Bridge::new(Rom::open(rom).unwrap()).with_project(Some(Arc::new(p)));
    (b, root)
}

fn picture(b: &Bridge, zone: usize, name: &str) {
    if let Some(out) = std::env::var_os("KENON_OUT") {
        let a = b
            .serve(&format!("maprender/{zone}?px=16&buildings=0&v={name}"))
            .unwrap();
        std::fs::write(Path::new(&out).join(format!("{name}.png")), &a.bytes).unwrap();
    }
}

fn copy_of(zone: usize, r: [i32; 4], to_zone: usize, to: [i32; 2]) -> Copy {
    Copy {
        from_zone: zone,
        x: r[0],
        z: r[1],
        w: r[2],
        h: r[3],
        zone: to_zone,
        to_x: to[0],
        to_z: to[1],
        up: 0.0,
    }
}

fn check_tiles(a: &zonemap::ZoneMap, b: &zonemap::ZoneMap, c: &Copy) {
    for z in 0..c.h {
        for x in 0..c.w {
            let from = ((c.z + z) * a.width as i32 + c.x + x) as usize;
            let to = ((c.to_z + z) * b.width as i32 + c.to_x + x) as usize;
            assert_eq!(
                (a.terrain[from], a.flags[from]),
                (b.terrain[to], b.flags[to])
            );
        }
    }
}

fn all_undone(b: &Bridge, before: &[terrain::Before]) {
    terrain::restore(b, before).unwrap();
    for k in before {
        assert!(b.project().unwrap().member(CHUNKS, k.chunk).is_none());
    }
}

/// The town's flower bed copied beside the stairs, then the path painted as
/// grass. `KENON_KEEP` leaves the mod for a run of the game.
#[test]
fn copies_and_paints() {
    let Some(rom) = std::env::var_os("KENON_ROM") else {
        return;
    };
    let (b, root) = open(rom.as_ref(), "edit");
    picture(&b, TOWN, "before");
    let before = zonemap::zone_map(&b, TOWN).unwrap();
    let c = copy_of(TOWN, [8, 10, 9, 13], TOWN, [20, 14]);
    let out = terrain::copy(&b, &c).unwrap();
    println!("also {:?}, repeats {}", out.also, out.repeats);
    check_tiles(&before, &zonemap::zone_map(&b, TOWN).unwrap(), &c);
    picture(&b, TOWN, "copied");
    let tiles: Vec<_> = (0..3)
        .flat_map(|z| (0..9).map(move |x| (x + 5, z + 26)))
        .collect();
    let p = terrain::paint(&b, TOWN, (12, 13), &tiles, true).unwrap();
    println!("skipped {}", p.skipped);
    let map = zonemap::zone_map(&b, TOWN).unwrap();
    let kind = |x: usize, z: usize| (map.terrain[z * map.width + x], map.flags[z * map.width + x]);
    assert!(tiles
        .iter()
        .all(|t| kind(t.0 as usize, t.1 as usize) == kind(12, 13)));
    picture(&b, TOWN, "painted");
    if std::env::var_os("KENON_KEEP").is_some() {
        println!("mod in {}", root.display());
        return;
    }
    // Undo in turn gives the game's own files: nothing is left in the mod.
    terrain::restore(&b, &p.before).unwrap();
    all_undone(&b, &out.before);
    std::fs::remove_dir_all(root).unwrap();
}

/// The flower bed pasted one tile higher: every pasted corner of the model
/// and the planes of its tiles move up by the same way. `KENON_KEEP` leaves
/// the mod, with the winter textures all year, for a run of the game.
#[test]
fn raised_piece() {
    let Some(rom) = std::env::var_os("KENON_ROM") else {
        return;
    };
    let (b, root) = open(rom.as_ref(), "raised");
    let planes = terrain::Planes::read(&b).unwrap();
    let id = zonemap::zone_chunks(&b, TOWN).unwrap()[0].2;
    let m = Member {
        arc: CHUNKS,
        index: id,
    };
    let mut c = copy_of(TOWN, [8, 10, 9, 13], TOWN, [20, 14]);
    let level = terrain::copy(&b, &c).unwrap();
    let low = b.member(m).unwrap();
    all_undone(&b, &level.before);
    c.up = 1.0;
    let out = terrain::copy(&b, &c).unwrap();
    let high = b.member(m).unwrap();
    picture(&b, TOWN, "raised");
    let (lm, hm) = (model(&low), model(&high));
    let (mut moved, mut stayed) = (0, 0);
    for (s, t) in lm.shapes.iter().zip(&hm.shapes) {
        assert_eq!(s.len(), t.len());
        for (x, y) in s.iter().flatten().zip(t.iter().flatten()) {
            let by = (y.pos[1] - x.pos[1]) * hm.pos_scale;
            assert!((x.pos[0] - y.pos[0]).abs() < 1e-3 && (x.pos[2] - y.pos[2]).abs() < 1e-3);
            if by.abs() < 0.01 {
                stayed += 1;
            } else {
                assert!((by - 16.0).abs() < 0.01, "moved by {by}");
                moved += 1;
            }
        }
    }
    println!("corners raised {moved}, left {stayed}");
    assert!(moved > 0 && stayed > 0);
    // A tile of the pasted grass, level before and after.
    let height = |bytes: &[u8]| {
        let at = u32_at(bytes, 8) + 4 + (20 * 32 + 24) * 8;
        let half = |k: usize| u16::from_le_bytes([bytes[at + k], bytes[at + k + 1]]) as usize;
        println!("tile {} {}", half(0), half(2));
        assert_eq!(half(0) >> 2, 0);
        if half(0) & 3 == 0 {
            planes.distances()[half(2)]
        } else {
            0
        }
    };
    let by = (height(&high) - height(&low)).abs();
    println!("plane moved by {by}");
    assert!((by - 65536).abs() < 1024);
    if std::env::var_os("KENON_KEEP").is_some() {
        let t = terrain::tilesets(&b, TOWN).unwrap();
        terrain::set_tilesets(&b, TOWN, &[t.game[3]; 4]).unwrap();
        println!("mod in {}", root.display());
        return;
    }
    all_undone(&b, &out.before);
    std::fs::remove_dir_all(root).unwrap();
}

/// The texture and height on top at points of a rectangle, whichever map
/// piece draws there: some draw past their own square.
fn tops(b: &Bridge, zone: usize, x: i32, z: i32, w: i32, h: i32) -> Vec<(String, f32)> {
    tops_at(b, zone, [x, z, w, h], [0.23, 0.27])
}

fn tops_at(b: &Bridge, zone: usize, r: [i32; 4], off: [f32; 2]) -> Vec<(String, f32)> {
    let [x, z, w, h] = r;
    let mut tris = Vec::new();
    for (cx, cz, index, _) in zonemap::matrix_chunks(b, zone).unwrap() {
        let near = |c: i32, from: i32, n: i32| (c + 2) * 32 > from && (c - 1) * 32 < from + n;
        if !near(cx, x, w) || !near(cz, z, h) {
            continue;
        }
        let m = model(&b.member(Member { arc: CHUNKS, index }).unwrap());
        for d in &m.draws {
            for t in &m.shapes[d.shape] {
                let p = t.map(|v| {
                    let q = v.pos.map(|c| c * m.pos_scale / 16.0);
                    [
                        (cx * 32 + 16) as f32 + q[0],
                        q[1],
                        (cz * 32 + 16) as f32 + q[2],
                    ]
                });
                tris.push((format!("{:?}", m.materials[d.material].texture), p));
            }
        }
    }
    let mut out = Vec::new();
    for i in 0..(w * h * 4) {
        // Two by two points in each tile, off its middle and edges.
        let px = x as f32 + (i % (w * 2)) as f32 * 0.5 + off[0];
        let pz = z as f32 + (i / (w * 2)) as f32 * 0.5 + off[1];
        let mut top = (String::new(), f32::MIN);
        for (name, [a, b, c]) in &tris {
            let d = (b[0] - a[0]) * (c[2] - a[2]) - (b[2] - a[2]) * (c[0] - a[0]);
            let u = ((px - a[0]) * (c[2] - a[2]) - (pz - a[2]) * (c[0] - a[0])) / d;
            let v = ((b[0] - a[0]) * (pz - a[2]) - (b[2] - a[2]) * (px - a[0])) / d;
            if d.abs() > 1e-6 && u >= 0.0 && v >= 0.0 && u + v <= 1.0 {
                let y = a[1] + u * (b[1] - a[1]) + v * (c[1] - a[1]);
                if y > top.1 + 1e-3 {
                    top = (name.clone(), y);
                }
            }
        }
        out.push(top);
    }
    out
}

/// Many copies on maps of all kinds: into place, across piece borders and
/// between maps. Each one either works with its tiles, or is refused with
/// nothing written.
#[test]
fn copies_everywhere() {
    let Some(rom) = std::env::var_os("KENON_ROM") else {
        return;
    };
    let (b, root) = open(rom.as_ref(), "many");
    let zones = kenon_core::world::zones(&b).unwrap().clone();
    let mut refused = std::collections::BTreeMap::new();
    let mut worked = [0; 3];
    let (mut points, mut edges, mut differ) = (0, 0, 0);
    for (i, z) in zones.iter().enumerate().step_by(9) {
        let Ok(m) = zonemap::zone_map(&b, z.id) else {
            continue;
        };
        let (w, h) = (m.width as i32, m.height as i32);
        let other = zones[(i + 40) % zones.len()].id;
        let tries = [
            copy_of(z.id, [3, 4, 9, 8], z.id, [15, 13]),
            // Over a border when the map has more than one piece.
            copy_of(
                z.id,
                [w / 2 - 4, h / 2 - 4, 8, 8],
                z.id,
                [w / 2 - 9, h / 2 - 5],
            ),
            copy_of(z.id, [10, 10, 6, 6], other, [12, 9]),
        ];
        for (k, c) in tries.iter().enumerate() {
            let old = zonemap::zone_map(&b, c.zone).unwrap();
            let shown = tops(&b, c.from_zone, c.x, c.z, c.w, c.h);
            match terrain::copy(&b, c) {
                Ok(o) => {
                    worked[k] += 1;
                    if k > 0 && worked[k] % 6 == 1 {
                        let name = format!("many{k}_{}", worked[k]);
                        println!("{name}: {c:?}");
                        picture(&b, c.zone, &name);
                    }
                    let new = zonemap::zone_map(&b, c.zone).unwrap();
                    if !o.repeats {
                        check_tiles(&m, &new, c);
                        let there = tops(&b, c.zone, c.to_x, c.to_z, c.w, c.h);
                        points += there.len();
                        let far = |a: &(String, f32), b: &(String, f32)| (a.1 - b.1).abs() > 0.02;
                        let mut off: Vec<usize> = (0..there.len())
                            .filter(|&i| far(&shown[i], &there[i]))
                            .collect();
                        // On the very edge of a surface rounding decides, so
                        // such a point is looked at again right beside it.
                        edges += off.len();
                        if !off.is_empty() {
                            for d in [[0.22, 0.27], [0.24, 0.27], [0.23, 0.26], [0.23, 0.28]] {
                                let s = tops_at(&b, c.from_zone, [c.x, c.z, c.w, c.h], d);
                                off.retain(|&i| far(&s[i], &there[i]));
                            }
                        }
                        differ += off.len();
                    }
                    all_undone(&b, &o.before);
                }
                Err(e) => {
                    let e = e.to_string();
                    let short = e.split(['.', ':']).next().unwrap().to_string();
                    let short = short.split(" uses other").last().unwrap().to_string();
                    *refused.entry((k, short)).or_insert(0) += 1;
                    let new = zonemap::zone_map(&b, c.zone).unwrap();
                    assert_eq!((old.terrain, old.flags), (new.terrain, new.flags));
                }
            }
            assert!(b.project().unwrap().changes().is_empty());
        }
    }
    println!("worked pieces {worked:?}");
    println!("points on top: {points}, on an edge {edges}, value differs at {differ}");
    assert_eq!(differ, 0);
    for (k, n) in refused {
        println!("refused value {n}: {k:?}");
    }
    std::fs::remove_dir_all(root).unwrap();
}

/// The tiles of the "RD" pieces: 24 bytes each, read and written in place.
#[test]
fn tiles_with_whole_planes() {
    let Some(rom) = std::env::var_os("KENON_ROM") else {
        return;
    };
    let (b, root) = open(rom.as_ref(), "rd");
    for zone in [294, 295] {
        let old = zonemap::zone_map(&b, zone).unwrap();
        let kinds: std::collections::BTreeSet<i32> = old.terrain.iter().copied().collect();
        println!("map {zone}: tile kinds {kinds:x?}");
        let id = zonemap::zone_chunks(&b, zone).unwrap()[0].2;
        let m = Member {
            arc: CHUNKS,
            index: id,
        };
        let bytes = b.member(m).unwrap();
        assert_eq!(&bytes[..2], b"RD");
        zonemap::set_tile(&b, zone, 5, 6, 4, 1).unwrap();
        let new = zonemap::zone_map(&b, zone).unwrap();
        let at = 6 * new.width + 5;
        assert_eq!((new.terrain[at], new.flags[at]), (4, 1));
        let after = b.member(m).unwrap();
        let differ = bytes.iter().zip(&after).filter(|(a, b)| a != b).count();
        assert!(differ <= 4 && bytes.len() == after.len());
        zonemap::set_tile(&b, zone, 5, 6, old.terrain[at] as u16, old.flags[at]).unwrap();
        assert!(b.project().unwrap().changes().is_empty());
    }
    std::fs::remove_dir_all(root).unwrap();
}

/// The tile planes of every cartridge at hand, next to `KENON_ROM`.
#[test]
fn planes_of_every_cartridge() {
    let Some(rom) = std::env::var_os("KENON_ROM") else {
        return;
    };
    let first = terrain::Planes::read(&Bridge::new(Rom::open(rom.as_ref()).unwrap())).unwrap();
    let mut n = 0;
    for f in std::fs::read_dir(Path::new(&rom).parent().unwrap())
        .unwrap()
        .flatten()
    {
        if f.path().extension().is_some_and(|e| e == "nds") {
            let b = Bridge::new(Rom::open(&f.path()).unwrap());
            let p = terrain::Planes::read(&b).unwrap_or_else(|| panic!("{:?}", f.path()));
            assert_eq!(p.distances(), first.distances());
            n += 1;
        }
    }
    println!("{n} cartridges");
}

#[test]
fn texture_sets() {
    let Some(rom) = std::env::var_os("KENON_ROM") else {
        return;
    };
    let (b, root) = open(rom.as_ref(), "sets");
    let t = terrain::tilesets(&b, TOWN).unwrap();
    println!("{t:?}");
    assert_eq!(t.current, t.game);
    // Winter all year, then the game's sets again: no file is left.
    let winter = [t.game[3]; 4];
    terrain::set_tilesets(&b, TOWN, &winter).unwrap();
    assert_eq!(terrain::tilesets(&b, TOWN).unwrap().current, winter);
    picture(&b, TOWN, "winter");
    assert!(terrain::set_tilesets(&b, TOWN, &[1; 4]).is_err());
    terrain::set_tilesets(&b, TOWN, &t.game).unwrap();
    assert!(b.project().unwrap().changes().is_empty());
    std::fs::remove_dir_all(root).unwrap();
}

/// On this map a piece draws half a tile past its own square. A copy from
/// there and over there, and paint on the strip, take all of the ground.
#[test]
fn ground_past_its_square() {
    let Some(rom) = std::env::var_os("KENON_ROM") else {
        return;
    };
    const MAP: usize = 279;
    let (b, root) = open(rom.as_ref(), "past");
    let grass = tops(&b, MAP, 24, 26, 1, 1);
    let shown = tops(&b, MAP, 28, 28, 8, 8);
    let copied = terrain::copy(&b, &copy_of(MAP, [28, 28, 8, 8], MAP, [23, 27])).unwrap();
    let there = tops(&b, MAP, 23, 27, 8, 8);
    for (a, b) in shown.iter().zip(&there) {
        assert!(a.0 == b.0 && (a.1 - b.1).abs() < 0.02, "{a:?} {b:?}");
    }
    let tiles: Vec<_> = (33..39).flat_map(|x| [(x, 31), (x, 32)]).collect();
    let painted = terrain::paint(&b, MAP, (24, 26), &tiles, true).unwrap();
    assert_eq!(painted.skipped, 0);
    let now = tops(&b, MAP, 33, 31, 6, 2);
    let bare = now.iter().filter(|t| t.0 != grass[0].0).count();
    println!(
        "painted points {}, with something on them {bare}",
        now.len()
    );
    picture(&b, MAP, "past");
    if std::env::var_os("KENON_KEEP").is_some() {
        println!("mod in {}", root.display());
        return;
    }
    terrain::restore(&b, &painted.before).unwrap();
    all_undone(&b, &copied.before);
    std::fs::remove_dir_all(root).unwrap();
}
