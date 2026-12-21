//! Overworld sprites from PNG files (eidos/tables/overworld.txt), on the
//! real game (KENON_ROM).

use std::collections::HashSet;
use std::sync::Arc;

use kenon_core::bridge::{encode_png, Bridge};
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

/// Character 3's sheet with its colours turned around (red and blue
/// swapped), as a plain RGBA PNG.
fn recoloured(bridge: &Bridge) -> (Vec<u8>, Rgba) {
    let mut img = decode_png(&overworld::sheet(bridge, 3).unwrap()).unwrap();
    for p in img.pixels.as_chunks_mut::<4>().0 {
        p.swap(0, 2);
    }
    (encode_png(&img), img)
}

#[test]
fn a_sheet_goes_back_in_unchanged() {
    let Some((bridge, _dir)) = bridge() else {
        return;
    };
    let before = frames(&bridge, 3);
    assert!(!before.is_empty());
    // The sheet is one row of the frames.
    let sheet = overworld::sheet(&bridge, 3).unwrap();
    let img = decode_png(&sheet).unwrap();
    assert_eq!(
        (img.width, img.height),
        (before.len() * before[0].width, before[0].height)
    );

    overworld::set_sprite(&bridge, 3, &sheet).unwrap();
    let text = std::fs::read_to_string(root(&bridge).join(FILE)).unwrap();
    assert!(text.contains("0x0003 = eidos/sprites/0003.png\n"), "{text}");
    assert!(root(&bridge).join("eidos/sprites/0003.png").is_file());
    assert_eq!(frames(&bridge, 3), before);
    let me = overworld::list(&bridge)
        .unwrap()
        .into_iter()
        .find(|c| c.code == 3)
        .unwrap();
    assert!(me.replaced && me.problem.is_none() && me.kind == "game");

    overworld::restore(&bridge, 3).unwrap();
    assert!(!root(&bridge).join(FILE).exists());
    assert!(!root(&bridge).join("eidos/sprites/0003.png").exists());
}

#[test]
fn a_new_picture_shows_in_the_editor() {
    let Some((bridge, _dir)) = bridge() else {
        return;
    };
    let (png, img) = recoloured(&bridge);
    overworld::set_sprite(&bridge, 3, &png).unwrap();
    let got = frames(&bridge, 3);
    let w = got[0].width;
    // Frame 1, pixel by pixel, is the sheet's (at the DS's 5 bits).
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
}

#[test]
fn too_many_colours_are_merged() {
    let Some((bridge, _dir)) = bridge() else {
        return;
    };
    let mut img = decode_png(&overworld::sheet(&bridge, 3).unwrap()).unwrap();
    // A gradient over every drawn pixel: far more than 15 colours.
    for (i, p) in img.pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        if p[3] != 0 {
            *p = [(i * 7) as u8, (i * 3) as u8, (i * 11) as u8, 200];
        }
    }
    overworld::set_sprite(&bridge, 3, &encode_png(&img)).unwrap();
    // What kenon wrote is a sheet eidos takes as it is.
    let written = std::fs::read(root(&bridge).join("eidos/sprites/0003.png")).unwrap();
    let back = decode_png(&written).unwrap();
    let colours: HashSet<[u8; 3]> = back
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[3] != 0)
        .map(|p| [p[0], p[1], p[2]])
        .collect();
    assert!(colours.len() <= 15, "{}", colours.len());
    assert!(back
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .all(|p| p[3] == 0 || p[3] == 255));
    assert!(overworld::list(&bridge)
        .unwrap()
        .iter()
        .all(|c| c.problem.is_none()));
}

#[test]
fn a_sheet_must_hold_the_frames() {
    let Some((bridge, _dir)) = bridge() else {
        return;
    };
    let n = frames(&bridge, 3).len();
    let wrong = encode_png(&Rgba::new(32 * (n - 1), 32));
    let err = overworld::set_sprite(&bridge, 3, &wrong)
        .unwrap_err()
        .to_string();
    assert!(err.contains("frames"), "{err}");
    // A grid of the same frames works as well as one row.
    let sheet = decode_png(&overworld::sheet(&bridge, 3).unwrap()).unwrap();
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
        let before = frames(&bridge, 3);
        overworld::set_sprite(&bridge, 3, &encode_png(&grid)).unwrap();
        let after = frames(&bridge, 3);
        for (f, (a, b)) in before.iter().zip(&after).enumerate() {
            let diff = a
                .pixels
                .as_chunks::<4>()
                .0
                .iter()
                .zip(b.pixels.as_chunks::<4>().0)
                // (a see-through pixel's colour is not drawn)
                .position(|(p, q)| p != q && (p[3], q[3]) != (0, 0));
            assert!(diff.is_none(), "frame {f} pixel {diff:?} of {n}x{fw}x{fh}");
        }
    }
    // Drawn as a 3D model or by a script variable: refused.
    assert!(overworld::set_sprite(&bridge, 162, &wrong).is_err());
}

#[test]
fn characters_are_added_and_removed() {
    let Some((bridge, _dir)) = bridge() else {
        return;
    };
    let (png, _) = recoloured(&bridge);
    let code = overworld::add(&bridge, 3, &png, "Guard").unwrap();
    assert_eq!(code, 0x3000);
    let text = std::fs::read_to_string(root(&bridge).join(FILE)).unwrap();
    assert!(
        text.contains("0x3000 = eidos/sprites/3000.png like 0x0003  # Guard\n"),
        "{text}"
    );
    let me = overworld::list(&bridge)
        .unwrap()
        .into_iter()
        .find(|c| c.code == code)
        .unwrap();
    assert_eq!(
        (me.kind, me.like, me.name.as_deref()),
        ("new", Some(3), Some("Guard"))
    );
    assert_eq!(me.frames, frames(&bridge, 3).len());
    // The zone editor's list has it, drawn from its own sheet.
    let sprites = object_sprites(&bridge).unwrap();
    assert_eq!(sprites[code as usize].unwrap().frames as usize, me.frames);
    assert_ne!(frames(&bridge, code), frames(&bridge, 3));

    // A copy of a new character starts from what that one starts from.
    let second = overworld::add(&bridge, code, &png, "").unwrap();
    assert_eq!(second, 0x3001);
    assert!(std::fs::read_to_string(root(&bridge).join(FILE))
        .unwrap()
        .contains("0x3001 = eidos/sprites/3001.png like 0x0003\n"));

    overworld::rename(&bridge, code, "Night guard").unwrap();
    let me = overworld::list(&bridge).unwrap();
    assert_eq!(
        me.iter().find(|c| c.code == code).unwrap().name.as_deref(),
        Some("Night guard")
    );
    // A new character is removed, a game one restored.
    assert!(overworld::restore(&bridge, code).is_err());
    assert!(overworld::remove(&bridge, 3).is_err());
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
    assert!(!root(&bridge).join("eidos/sprites/3000.png").exists());
    // Its code is free again.
    assert_eq!(overworld::add(&bridge, 3, &png, "").unwrap(), 0x3000);
}

#[test]
fn a_line_eidos_leaves_out_is_shown() {
    let Some((bridge, _dir)) = bridge() else {
        return;
    };
    let path = root(&bridge).join(FILE);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        "0x0003 = missing.png\n0x3005 = missing.png\n0x3006 = a.png like 0x0003 # Hand\n",
    )
    .unwrap();
    bridge.invalidate();
    let list = overworld::list(&bridge).unwrap();
    let get = |code: u16| list.iter().find(|c| c.code == code).unwrap();
    assert!(get(3).problem.as_deref().unwrap().contains("missing.png"));
    assert!(!get(3).replaced);
    assert!(get(0x3005).problem.as_deref().unwrap().contains("like"));
    assert_eq!(get(0x3006).name.as_deref(), Some("Hand"));
    // The game's sprite still shows for a game code whose line is left out.
    assert!(!frames(&bridge, 3).is_empty());
}

#[test]
fn the_file_needs_eidos_0_2_14() {
    let Some((bridge, _dir)) = bridge() else {
        return;
    };
    let (png, _) = recoloured(&bridge);
    overworld::add(&bridge, 3, &png, "").unwrap();
    let features = Features::parse(include_str!("../src/features.json")).unwrap();
    let project = bridge.project().unwrap();
    assert_eq!(need(project, &features).version, Version::parse("0.2.14"));
}
