//! Animated battle sprites from whole pictures, against the user's ROM. Set
//! `KENON_ROM` to run them; `KENON_GIF` adds a GIF of your own.

use std::sync::Arc;

use kenon_core::bridge::{Bridge, Member};
use kenon_core::catalog::{sheet_data, write_member, Layout};
use kenon_core::flipbook::{apply, decode_gif, is_paged, read, repair_stills, Frame, Side};
use kenon_core::image::Rgba;
use kenon_core::ncgr::Ncgr;
use kenon_core::nclr::{bgr555_to_rgba, rgb_to_bgr555};
use kenon_core::project::Project;
use kenon_core::rom::Rom;

fn bridge() -> Option<(Bridge, tempfile::TempDir)> {
    let path = std::env::var_os("KENON_ROM")?;
    let dir = tempfile::tempdir().unwrap();
    let project = Arc::new(Project::create(&dir.path().join("m"), "Test", None).unwrap());
    let bridge = Bridge::new(Rom::open(path.as_ref()).unwrap()).with_project(Some(project));
    Some((bridge, dir))
}

/// The picture in the DS's colours, clear pixels as zeros.
fn ds(p: &Rgba) -> Vec<[u8; 4]> {
    p.pixels
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| match p[3] {
            128.. => bgr555_to_rgba(rgb_to_bgr555(p[0], p[1], p[2])),
            _ => [0; 4],
        })
        .collect()
}

/// A box that walks over the picture, in colour `c`, over a fixed floor.
fn walk(n: usize, w: usize, h: usize, c: [u8; 4], shiny: Option<[u8; 4]>) -> Side {
    let draw = |i: usize, c: [u8; 4]| {
        let mut p = Rgba::new(w, h);
        for y in 0..h {
            for x in 0..w {
                let color = if y >= h - 2 {
                    [40, 40, 40, 255]
                } else if x.abs_diff(i % (w - 8)) < 8 && y > h / 2 {
                    c
                } else {
                    continue;
                };
                p.pixels[(y * w + x) * 4..][..4].copy_from_slice(&color);
            }
        }
        p
    };
    Side {
        frames: (0..n)
            .map(|i| Frame {
                picture: draw(i, c),
                shiny: shiny.map(|s| draw(i, s)),
                ticks: 5 + i as u16 % 3,
                own: false,
            })
            .collect(),
        lift: 0,
    }
}

/// The side as each 60th of a second shows it.
fn film(side: &Side, shiny: bool) -> Vec<Vec<[u8; 4]>> {
    side.frames
        .iter()
        .flat_map(|f| {
            let p = if shiny {
                f.shiny.as_ref().unwrap_or(&f.picture)
            } else {
                &f.picture
            };
            std::iter::repeat_n(ds(p), f.ticks as usize)
        })
        .collect()
}

fn same(bridge: &Bridge, slot: usize, back: bool, want: &Side) {
    let got = read(bridge, slot, back).unwrap();
    for shiny in [false, true] {
        let (a, b) = (film(&got, shiny), film(want, shiny));
        assert_eq!(a.len(), b.len(), "length");
        assert!(a == b, "a frame differs (back {back}, shiny {shiny})");
    }
    assert_eq!(got.lift, want.lift);
}

#[test]
fn frames_come_back_as_they_went_in() {
    let Some((bridge, dir)) = bridge() else {
        return;
    };
    let mut front = walk(30, 105, 96, [250, 200, 40, 255], Some([90, 60, 200, 255]));
    front.lift = 12;
    let back = walk(3, 60, 50, [20, 180, 220, 255], None);
    let done = apply(&bridge, 26, Some(&front), Some(&back)).unwrap();
    assert!(done.paged);
    assert_eq!((done.colors, done.kept_colors), (3, 3));
    same(&bridge, 26, false, &front);
    same(&bridge, 26, true, &back);
    let m = |k: usize| {
        let index = 20 * 26 + k;
        let b = bridge.member_stored(Member { arc: 4, index }).unwrap();
        is_paged(index, &b)
    };
    assert!(m(2) && !m(11) && !m(0));
    // The female pictures give way to the new ones.
    for k in [1, 3, 10, 12] {
        let index = 20 * 26 + k;
        assert!(bridge.member(Member { arc: 4, index }).unwrap().is_empty());
    }
    let project = Project::open(&dir.path().join("m")).unwrap();
    assert!(kenon_core::min_eidos::uses(&project).contains(&"a/0/0/4 pages".to_string()));
}

#[test]
fn the_other_side_keeps_its_look() {
    let Some((bridge, _dir)) = bridge() else {
        return;
    };
    let before = read(&bridge, 1, true).unwrap();
    let front = walk(2, 64, 64, [16, 16, 16, 255], None);
    let done = apply(&bridge, 1, Some(&front), None).unwrap();
    assert!(!done.paged, "two frames fit the game's sheet");
    let after = read(&bridge, 1, true).unwrap();
    assert_eq!(before.frames.len(), after.frames.len());
    if done.colors <= 15 {
        assert_eq!(before, after);
    } else {
        // The same pixels are drawn, in colours close to the old ones.
        for (a, b) in before.frames.iter().zip(&after.frames) {
            for (p, q) in ds(&a.picture).iter().zip(&ds(&b.picture)) {
                assert_eq!(p[3], q[3]);
                assert!((0..3).all(|i| p[i].abs_diff(q[i]) < 80), "{p:?} {q:?}");
            }
        }
    }
}

#[test]
fn a_new_side_keeps_its_exact_colours() {
    let Some((bridge, _dir)) = bridge() else {
        return;
    };
    // 15 colours far from Raichu's own, with a shiny colour each.
    let paint = |shiny: bool| {
        let mut p = Rgba::new(96, 96);
        for i in 0..96 * 96 {
            let c = (i % 15) as u8 * 16;
            let c = if shiny {
                [255 - c, c, 40, 255]
            } else {
                [c, 80, 255 - c, 255]
            };
            p.pixels[i * 4..i * 4 + 4].copy_from_slice(&c);
        }
        p
    };
    let front = Side {
        frames: vec![Frame {
            picture: paint(false),
            shiny: Some(paint(true)),
            ticks: 6,
            own: false,
        }],
        lift: 0,
    };
    let done = apply(&bridge, 26, Some(&front), None).unwrap();
    assert_eq!((done.colors, done.kept_colors), (15, 15));
    same(&bridge, 26, false, &front);
}

#[test]
fn a_gif_of_ones_own() {
    let (Some((bridge, _dir)), Some(gif)) = (bridge(), std::env::var_os("KENON_GIF")) else {
        return;
    };
    let front = Side {
        frames: decode_gif(&std::fs::read(gif).unwrap()).unwrap(),
        lift: 0,
    };
    let done = apply(&bridge, 26, Some(&front), Some(&front)).unwrap();
    println!("{} frames, {done:?}", front.frames.len());
    assert!(done.colors <= 15, "more colours than fit: {done:?}");
    same(&bridge, 26, false, &front);
    same(&bridge, 26, true, &front);
}

#[test]
fn frames_to_draw_on_stay_apart() {
    let Some((bridge, _dir)) = bridge() else {
        return;
    };
    let blank = Frame {
        picture: Rgba::new(96, 96),
        shiny: None,
        ticks: 6,
        own: true,
    };
    let side = Side {
        frames: vec![blank; 4],
        lift: 0,
    };
    apply(&bridge, 1, Some(&side), None).unwrap();
    let got = read(&bridge, 1, false).unwrap();
    assert_eq!(got.frames.len(), 4);
    assert!(got.frames.iter().all(|f| f.own && f.ticks == 6));
    // Saved again as it is, they still are four.
    apply(&bridge, 1, Some(&got), None).unwrap();
    assert_eq!(read(&bridge, 1, false).unwrap().frames.len(), 4);
}

#[test]
fn wrong_sizes_are_refused() {
    let Some((bridge, _dir)) = bridge() else {
        return;
    };
    let mut side = walk(2, 64, 64, [200, 0, 0, 255], None);
    side.frames[1].picture = Rgba::new(32, 32);
    assert!(apply(&bridge, 1, Some(&side), None).is_err());
    let side = walk(1, 300, 64, [200, 0, 0, 255], None);
    assert!(apply(&bridge, 1, Some(&side), None).is_err());
}

#[test]
fn the_loop_has_no_pause_and_fliers_stay_fliers() {
    let Some((bridge, _dir)) = bridge() else {
        return;
    };
    let many = walk(3, 40, 40, [200, 60, 30, 255], None);
    let one = walk(1, 40, 40, [200, 60, 30, 255], None);
    // Stop cells (0xFF: none and no pause) and the flying mark, which
    // Pidgeotto has and Raichu does not.
    let ends = |slot: usize| {
        let file = bridge.member(Member {
            arc: 4,
            index: 20 * slot + 8,
        });
        let file = file.unwrap();
        file[file.len() - 4..].to_vec()
    };
    apply(&bridge, 26, Some(&many), None).unwrap();
    assert_eq!(ends(26), [0xFF, 0, 0, 0]);
    apply(&bridge, 17, Some(&many), None).unwrap();
    assert_eq!(ends(17), [0xFF, 1, 0, 0]);
    apply(&bridge, 17, Some(&one), None).unwrap();
    assert_eq!(ends(17), [0, 1, 0, 0]);
}

/// The still picture as the game's one cell lays it out.
fn still(bridge: &Bridge, slot: usize) -> Vec<usize> {
    let m = |index| Member { arc: 4, index };
    let layout = Layout::Cells { cer: [4, 4] };
    let d = sheet_data(bridge, m(20 * slot), m(20 * slot + 18), &layout).unwrap();
    assert_eq!((d.width, d.height), (96, 96));
    d.map
        .iter()
        .map(|&at| match at {
            0.. => d.tiles[at as usize / 64][at as usize % 64] as usize,
            _ => 0,
        })
        .collect()
}

#[test]
fn the_still_picture_is_the_first_frame() {
    let Some((bridge, _dir)) = bridge() else {
        return;
    };
    // 90 x 90, so it covers all four pieces of the game's cell.
    let side = walk(4, 90, 90, [250, 80, 40, 255], None);
    apply(&bridge, 26, Some(&side), None).unwrap();
    let drawn: Vec<bool> = still(&bridge, 26).iter().map(|&v| v != 0).collect();
    let want: Vec<bool> = (0..96 * 96)
        .map(|i| {
            let (x, y) = (i % 96 - 3, i / 96 - 6);
            (0..90).contains(&x)
                && (0..90).contains(&y)
                && side.frames[0].picture.pixels[(y * 90 + x) as usize * 4 + 3] != 0
        })
        .collect();
    assert!(drawn == want);

    // kenon 0.2.9 wrote the tiles row by row: opening repairs them once.
    let project = bridge.project().unwrap().clone();
    assert_eq!(repair_stills(&project).unwrap(), 0);
    let m = Member { arc: 4, index: 520 };
    let good = bridge.member(m).unwrap();
    let sheet = Ncgr::parse(&good).unwrap();
    let mut rows = sheet.clone();
    let columns = [(0, 8), (64, 4), (96, 8), (128, 4)];
    for y in 0..12 {
        for x in 0..12 {
            let (first, wide) = columns[(x / 8) + 2 * (y / 8)];
            let tile = sheet.tile(first + y % 8 * wide + x % 8, false, false);
            for (p, &v) in tile.iter().enumerate() {
                rows.set_pixel(y * 12 + x, p % 8, p / 8, v);
            }
        }
    }
    let old = Ncgr::with_data(&good, &rows.data).unwrap();
    assert!(old != good);
    write_member(&bridge, m, &old).unwrap();
    assert_eq!(repair_stills(&project).unwrap(), 1);
    bridge.invalidate();
    assert!(bridge.member(m).unwrap() == good);
    assert_eq!(repair_stills(&project).unwrap(), 0);
}
