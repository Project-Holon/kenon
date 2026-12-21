//! Overworld characters: sprites replaced in a/0/4/9 and characters added
//! as a/0/4/8 rows, on the real game (KENON_ROM).

use std::collections::HashSet;
use std::sync::Arc;

use kenon_core::bridge::{encode_png, Bridge, Member};
use kenon_core::image::Rgba;
use kenon_core::import::decode_png;
use kenon_core::min_eidos::{need, Features, Version};
use kenon_core::overworld::{self, FILE};
use kenon_core::project::Project;
use kenon_core::rom::Rom;
use kenon_core::zonemap::object_sprites;

fn bridge() -> Option<(Bridge, tempfile::TempDir)> {
    let path = std::env::var_os("KENON_ROM")?;
    let dir = tempfile::tempdir().unwrap();
    let project = Arc::new(Project::create(&dir.path().join("m"), "Test", None).unwrap());
    let bridge = Bridge::new(Rom::open(path.as_ref()).unwrap()).with_project(Some(project));
    Some((bridge, dir))
}

fn frames(bridge: &Bridge, code: u16) -> Vec<Rgba> {
    (0..)
        .map_while(|i| overworld::frame(bridge, code, i).unwrap())
        .collect()
}

fn root(bridge: &Bridge) -> std::path::PathBuf {
    bridge.project().unwrap().root.clone()
}

/// The table's rows: (code, draw type, sprite member).
fn rows(bridge: &Bridge) -> Vec<(u16, u8, u16)> {
    let t = bridge.member(Member { arc: 48, index: 0 }).unwrap();
    let n = u32::from_le_bytes(t[0..4].try_into().unwrap()) as usize;
    assert_eq!(n, (t.len() - 4) / 28, "the count is the row count");
    (0..n)
        .map(|r| {
            let row = &t[4 + r * 28..4 + (r + 1) * 28];
            (
                u16::from_le_bytes([row[0], row[1]]),
                row[2],
                u16::from_le_bytes([row[0x10], row[0x11]]),
            )
        })
        .collect()
}

fn mod_has_sprite(bridge: &Bridge, index: u16) -> bool {
    bridge
        .project()
        .unwrap()
        .member(49, index as usize)
        .is_some()
}

/// A drawn pixel of each frame, side by side (a see-through pixel's colour
/// is not drawn).
fn same_look(a: &[Rgba], b: &[Rgba]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(a, b)| {
            a.pixels
                .as_chunks::<4>()
                .0
                .iter()
                .zip(b.pixels.as_chunks::<4>().0)
                .all(|(p, q)| p == q || (p[3], q[3]) == (0, 0))
        })
}

/// A code's sheet with its colours turned around (red and blue swapped), as
/// a plain RGBA PNG.
fn recoloured(bridge: &Bridge, code: u16) -> (Vec<u8>, Rgba) {
    let mut img = decode_png(&overworld::sheet(bridge, code).unwrap()).unwrap();
    for p in img.pixels.as_chunks_mut::<4>().0 {
        p.swap(0, 2);
    }
    (encode_png(&img), img)
}

/// A code whose sprite file no other row shares, and one whose file is
/// shared.
fn own_and_shared(bridge: &Bridge) -> (u16, u16) {
    let all = rows(bridge);
    let users = |m: u16| all.iter().filter(|r| r.2 == m).count();
    let pick = |shared: bool| {
        all.iter()
            .find(|r| {
                r.1 == 1
                    && !overworld::is_variable(r.0)
                    && (users(r.2) > 1) == shared
                    && !frames(bridge, r.0).is_empty()
            })
            .unwrap()
            .0
    };
    (pick(false), pick(true))
}

#[test]
fn a_sheet_goes_back_in_unchanged() {
    let Some((bridge, _dir)) = bridge() else {
        return;
    };
    let (code, _) = own_and_shared(&bridge);
    let before = frames(&bridge, code);
    let member = rows(&bridge).iter().find(|r| r.0 == code).unwrap().2;
    // The sheet is one row of the frames.
    let sheet = overworld::sheet(&bridge, code).unwrap();
    let img = decode_png(&sheet).unwrap();
    assert_eq!(
        (img.width, img.height),
        (before.len() * before[0].width, before[0].height)
    );
    overworld::set_sprite(&bridge, code, &sheet).unwrap();
    assert!(same_look(&frames(&bridge, code), &before));
    // The game's own bytes back: no change kept.
    assert!(!mod_has_sprite(&bridge, member));
}

#[test]
fn a_new_picture_goes_into_the_sprite_file() {
    let Some((bridge, _dir)) = bridge() else {
        return;
    };
    let (code, _) = own_and_shared(&bridge);
    let before_rows = rows(&bridge);
    let member = before_rows.iter().find(|r| r.0 == code).unwrap().2;
    let (png, img) = recoloured(&bridge, code);
    overworld::set_sprite(&bridge, code, &png).unwrap();
    // The file itself changed; the table did not.
    assert!(mod_has_sprite(&bridge, member));
    assert_eq!(rows(&bridge), before_rows);
    assert!(!root(&bridge).join(FILE).exists());
    let got = frames(&bridge, code);
    let w = got[0].width;
    for y in 0..got[1].height {
        for x in 0..w {
            let a = &img.pixels[(y * img.width + w + x) * 4..][..4];
            let b = &got[1].pixels[(y * w + x) * 4..][..4];
            assert_eq!(a[3] >= 128, b[3] >= 128);
            if a[3] >= 128 {
                let five = |v: u8| v >> 3;
                assert_eq!(
                    [five(a[0]), five(a[1]), five(a[2])],
                    [five(b[0]), five(b[1]), five(b[2])]
                );
            }
        }
    }
    let me = overworld::list(&bridge)
        .unwrap()
        .into_iter()
        .find(|c| c.code == code)
        .unwrap();
    assert!(me.replaced && me.kind == "game");
    overworld::restore(&bridge, code).unwrap();
    assert!(!mod_has_sprite(&bridge, member));
}

#[test]
fn a_shared_sprite_file_is_split() {
    let Some((bridge, _dir)) = bridge() else {
        return;
    };
    let (_, code) = own_and_shared(&bridge);
    let before_rows = rows(&bridge);
    let member = before_rows.iter().find(|r| r.0 == code).unwrap().2;
    let others: Vec<u16> = before_rows
        .iter()
        .filter(|r| r.2 == member && r.0 != code)
        .map(|r| r.0)
        .collect();
    let their_look = frames(&bridge, others[0]);
    overworld::set_sprite(&bridge, code, &recoloured(&bridge, code).0).unwrap();
    // The code has a file of its own past the game's; the others keep theirs.
    let mine = rows(&bridge).iter().find(|r| r.0 == code).unwrap().2;
    assert!(mine as usize >= bridge.base_archive(49).unwrap().len());
    assert!(!mod_has_sprite(&bridge, member));
    assert!(same_look(&frames(&bridge, others[0]), &their_look));
    // Restored: the row points at the game's file and the added one goes.
    overworld::restore(&bridge, code).unwrap();
    assert_eq!(rows(&bridge), before_rows);
    assert!(!mod_has_sprite(&bridge, mine));
}

#[test]
fn too_many_colours_are_merged() {
    let Some((bridge, _dir)) = bridge() else {
        return;
    };
    let (code, _) = own_and_shared(&bridge);
    let mut img = decode_png(&overworld::sheet(&bridge, code).unwrap()).unwrap();
    // A gradient over every drawn pixel: far more than 15 colours.
    for (i, p) in img.pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        if p[3] != 0 {
            *p = [(i * 7) as u8, (i * 3) as u8, (i * 11) as u8, 200];
        }
    }
    overworld::set_sprite(&bridge, code, &encode_png(&img)).unwrap();
    let colours: HashSet<[u8; 4]> = frames(&bridge, code)
        .iter()
        .flat_map(|f| f.pixels.as_chunks::<4>().0.to_vec())
        .filter(|p| p[3] != 0)
        .collect();
    assert!(colours.len() <= 15, "{}", colours.len());
}

#[test]
fn a_sheet_must_hold_the_frames() {
    let Some((bridge, _dir)) = bridge() else {
        return;
    };
    let (code, _) = own_and_shared(&bridge);
    let n = frames(&bridge, code).len();
    let wrong = encode_png(&Rgba::new(32 * (n - 1), 32));
    let err = overworld::set_sprite(&bridge, code, &wrong)
        .unwrap_err()
        .to_string();
    assert!(err.contains("frames"), "{err}");
    // A grid of the same frames works as well as one row.
    let sheet = decode_png(&overworld::sheet(&bridge, code).unwrap()).unwrap();
    if n.is_multiple_of(2) {
        let (fw, fh) = (sheet.width / n, sheet.height);
        let mut grid = Rgba::new(fw * n / 2, fh * 2);
        for f in 0..n {
            let (gx, gy) = ((f % (n / 2)) * fw, (f / (n / 2)) * fh);
            for y in 0..fh {
                let from = (y * sheet.width + f * fw) * 4;
                let to = ((gy + y) * grid.width + gx) * 4;
                grid.pixels[to..to + fw * 4].copy_from_slice(&sheet.pixels[from..from + fw * 4]);
            }
        }
        let before = frames(&bridge, code);
        overworld::set_sprite(&bridge, code, &encode_png(&grid)).unwrap();
        assert!(same_look(&frames(&bridge, code), &before));
    }
    // Picked by a script variable: refused.
    assert!(overworld::set_sprite(&bridge, 162, &wrong).is_err());
}

#[test]
fn characters_are_added_and_removed() {
    let Some((bridge, _dir)) = bridge() else {
        return;
    };
    let (like, _) = own_and_shared(&bridge);
    let game_rows = rows(&bridge);
    let first_new = bridge.base_archive(49).unwrap().len() as u16;
    let (png, _) = recoloured(&bridge, like);
    let code = overworld::add(&bridge, like, &png, "Guard").unwrap();
    assert_eq!(code, 0x3000);
    // A row past the game's, a copy of the other's with its own file.
    let now = rows(&bridge);
    assert_eq!(now.len(), game_rows.len() + 1);
    let src = game_rows.iter().find(|r| r.0 == like).unwrap();
    assert_eq!(*now.last().unwrap(), (code, src.1, first_new));
    let me = overworld::list(&bridge)
        .unwrap()
        .into_iter()
        .find(|c| c.code == code)
        .unwrap();
    assert_eq!((me.kind, me.name.as_deref()), ("new", Some("Guard")));
    assert_eq!(me.frames, frames(&bridge, like).len());
    let sprites = object_sprites(&bridge).unwrap();
    assert_eq!(sprites[code as usize].unwrap().frames as usize, me.frames);
    assert!(!same_look(&frames(&bridge, code), &frames(&bridge, like)));

    // A second one, then the first goes: the second's file moves down.
    let (png2, _) = recoloured(&bridge, like);
    let second = overworld::add(&bridge, code, &png2, "").unwrap();
    assert_eq!(second, 0x3001);
    let second_look = frames(&bridge, second);

    overworld::rename(&bridge, code, "Night guard").unwrap();
    let list = overworld::list(&bridge).unwrap();
    let name = |c: u16| list.iter().find(|x| x.code == c).unwrap().name.clone();
    assert_eq!(name(code).as_deref(), Some("Night guard"));
    // Game characters can be named too.
    overworld::rename(&bridge, like, "Neighbour").unwrap();
    let list = overworld::list(&bridge).unwrap();
    assert_eq!(
        list.iter()
            .find(|x| x.code == like)
            .unwrap()
            .name
            .as_deref(),
        Some("Neighbour")
    );

    assert!(overworld::restore(&bridge, code).is_err());
    assert!(overworld::remove(&bridge, like).is_err());
    // Not while a map places it: the first person of Nuvema Town's map.
    let zone = 389;
    let map = kenon_core::zonemap::zone_map(&bridge, zone).unwrap();
    let person = map.events.iter().find(|e| e.kind == "npc").unwrap();
    let was = person
        .values
        .iter()
        .find(|v| v.key == "objCode")
        .unwrap()
        .value;
    let set = |look: i64| {
        let values = std::collections::HashMap::from([("objCode".to_string(), look)]);
        kenon_core::zonemap::save_event(&bridge, zone, "npc", person.index, &values).unwrap();
    };
    set(code as i64);
    let err = overworld::remove(&bridge, code).unwrap_err().to_string();
    assert!(err.contains(&map.zone.name), "{err}");
    set(was);
    overworld::remove(&bridge, code).unwrap();
    let now = rows(&bridge);
    assert_eq!(now.len(), game_rows.len() + 1);
    assert_eq!(*now.last().unwrap(), (second, src.1, first_new));
    assert!(!mod_has_sprite(&bridge, first_new + 1));
    assert!(same_look(&frames(&bridge, second), &second_look));
    // Its code is free again, and its name gone.
    let list = overworld::list(&bridge).unwrap();
    assert!(list.iter().all(|c| c.code != code));
    assert_eq!(overworld::add(&bridge, like, &png, "").unwrap(), code);
    let list = overworld::list(&bridge).unwrap();
    assert_eq!(list.iter().find(|c| c.code == code).unwrap().name, None);
}

#[test]
fn an_overworld_txt_line_is_shown_and_becomes_a_row() {
    let Some((bridge, _dir)) = bridge() else {
        return;
    };
    let (like, _) = own_and_shared(&bridge);
    let path = root(&bridge).join(FILE);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let sheet = root(&bridge).join("eidos/sprites/hand.png");
    std::fs::create_dir_all(sheet.parent().unwrap()).unwrap();
    std::fs::write(&sheet, overworld::sheet(&bridge, like).unwrap()).unwrap();
    std::fs::write(
        &path,
        format!(
            "0x{like:04X} = missing.png\n0x3005 = missing.png\n0x3006 = eidos/sprites/hand.png like 0x{like:04X} # Hand\n"
        ),
    )
    .unwrap();
    bridge.invalidate();
    let list = overworld::list(&bridge).unwrap();
    let get = |code: u16| list.iter().find(|c| c.code == code).unwrap();
    assert!(get(like)
        .problem
        .as_deref()
        .unwrap()
        .contains("missing.png"));
    assert!(get(0x3005).problem.as_deref().unwrap().contains("like"));
    assert_eq!(get(0x3006).name.as_deref(), Some("Hand"));
    assert!(get(0x3006).replaced);
    // The game's sprite still shows for a game code whose line is left out.
    assert!(!frames(&bridge, like).is_empty());

    // A new picture for the line's code makes it a row of its own.
    overworld::set_sprite(&bridge, 0x3006, &recoloured(&bridge, like).0).unwrap();
    assert!(rows(&bridge).iter().any(|r| r.0 == 0x3006));
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(!text.contains("0x3006"), "{text}");
    assert!(!sheet.exists());
}

#[test]
fn an_added_character_needs_eidos_0_2_14() {
    let Some((bridge, _dir)) = bridge() else {
        return;
    };
    let (like, _) = own_and_shared(&bridge);
    let (png, _) = recoloured(&bridge, like);
    overworld::add(&bridge, like, &png, "").unwrap();
    let features = Features::parse(include_str!("../src/features.json")).unwrap();
    let project = bridge.project().unwrap();
    assert_eq!(need(project, &features).version, Version::parse("0.2.14"));
}
