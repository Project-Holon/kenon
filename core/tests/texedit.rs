//! 3D texture edits, against the user's ROM. Set `KENON_ROM` to run it.

use std::collections::BTreeMap;
use std::sync::Arc;

use kenon_core::bridge::{Bridge, Member};
use kenon_core::g3d::{find_tex0, Format, Tex0};
use kenon_core::project::Project;
use kenon_core::rom::Rom;
use kenon_core::texedit::{self, TextureEdit};
use kenon_core::{changes, maprender, narc, texsets};

fn game() -> Option<Bridge> {
    let rom = std::env::var_os("KENON_ROM")?;
    Some(Bridge::new(Rom::open(rom.as_ref()).unwrap()))
}

#[test]
fn pixels_pack_back() {
    let bytes: Vec<u8> = (0..=255).collect();
    for f in [
        Format::Pal4,
        Format::Pal16,
        Format::Pal256,
        Format::A3i5,
        Format::A5i3,
        Format::Direct,
    ] {
        let px = texedit::unpack(f, &bytes).unwrap();
        assert_eq!(texedit::pack(f, &px).unwrap(), bytes, "{f:?}");
    }
    assert_eq!(
        texedit::unpack(Format::Pal4, &[0b1110_0100]).unwrap(),
        [0, 1, 2, 3]
    );
    assert!(texedit::pack(Format::Pal4, &[4, 0, 0, 0]).is_none());
    assert!(texedit::unpack(Format::Compressed, &bytes).is_none());
}

/// Every texture of the game: its pixels taken apart and packed again are
/// the same bytes, and what the editor would draw is what `decode` draws.
#[test]
fn every_texture_packs_to_its_own_bytes() {
    let Some(b) = game() else { return };
    let mut done: BTreeMap<String, usize> = BTreeMap::new();
    let mut refused = 0;
    for arc in (0..400u16).filter(|&a| narc::archive_path(a).is_some()) {
        let Ok(archive) = b.base_archive(arc) else {
            continue;
        };
        for index in 0..archive.len() {
            let Ok(bytes) = b.member(Member { arc, index }) else {
                continue;
            };
            for block in find_tex0(&bytes) {
                let Some(tex) = Tex0::parse(block) else {
                    continue;
                };
                for (i, t) in tex.textures.iter().enumerate() {
                    let texels = &block[tex.texel_range(i).unwrap()];
                    match texedit::unpack(t.format, texels) {
                        Some(px) => {
                            assert_eq!(px.len(), t.width * t.height);
                            assert!(
                                texedit::pack(t.format, &px).unwrap() == texels,
                                "{arc}:{index} {}",
                                t.name
                            );
                            *done.entry(format!("{:?}", t.format)).or_default() += 1;
                        }
                        None => refused += 1,
                    }
                }
            }
        }
    }
    eprintln!("same bytes: {done:?}, refused {refused}");
    assert!(done.values().sum::<usize>() > 30_000 && refused == 0);
}

/// The palette the models name against the one the pictures are shown with.
#[test]
fn the_models_name_the_palette() {
    let Some(b) = game() else { return };
    for arc in [11u16, 14, 75, 176, 177] {
        let (mut same, mut other, mut several, mut unknown) = (0, 0, 0, 0);
        let mut first = String::new();
        let count = b.base_archive(arc).unwrap().len();
        for index in (0..count).step_by(if arc == 14 { 9 } else { 3 }) {
            let m = Member { arc, index };
            let bytes = b.member(m).unwrap();
            let pairs = texedit::pairs(&b, m).unwrap();
            for block in find_tex0(&bytes) {
                let tex = Tex0::parse(block).unwrap();
                for (i, t) in tex.textures.iter().enumerate() {
                    let Some(set) = pairs.get(&t.name) else {
                        unknown += 1;
                        continue;
                    };
                    several += usize::from(set.len() > 1);
                    let (p, _) = tex.palette_for(i).unwrap();
                    if set.contains(&tex.palettes[p].name) {
                        same += 1;
                    } else {
                        other += 1;
                        if first.is_empty() {
                            first = format!("{index} {} {} {set:?}", t.name, tex.palettes[p].name);
                        }
                    }
                }
            }
        }
        eprintln!("a{arc}: {same} same, {other} other ({first}), {several} with several, {unknown} in no model");
        assert!(same > other * 5);
    }
}

#[test]
fn an_edit_reaches_the_file_the_map_and_the_copies() {
    let Some(b) = game() else { return };
    let dir = std::env::temp_dir().join(format!("kenon-texedit-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let project = Project::create(&dir, "Textures", None).unwrap();
    let b = b.with_project(Some(Arc::new(project)));
    // Accumula Town's area.
    let zone = 397;
    let headers = b.member(Member { arc: 12, index: 0 }).unwrap();
    let area = u16::from_le_bytes([headers[zone * 48 + 2], headers[zone * 48 + 3]]) as usize;
    let m = Member {
        arc: 14,
        index: area,
    };
    let game = b.member(m).unwrap();
    let tex = Tex0::parse(find_tex0(&game)[0]).unwrap();
    // A full export and import of every texture gives the same pixels.
    for i in 0..tex.textures.len() {
        let data = texedit::load(&b, m, 0, i).unwrap();
        let png = b.serve(&format!("texture/14:{area}/0/{i}")).unwrap();
        for replace in [false, true] {
            let back =
                texedit::import(&b, m, 0, i, data.palettes[0].index, &png.bytes, replace).unwrap();
            assert_eq!(back.nearest, 0, "{}", data.name);
            assert!(back.pixels == data.pixels, "{}", data.name);
            assert_eq!(back.colors, data.palettes[0].colors);
        }
        // Saving it unedited changes nothing.
        let edit = TextureEdit {
            pixels: Some(data.pixels.clone()),
            palettes: vec![(data.palettes[0].index, data.palettes[0].colors.clone())],
        };
        texedit::save(&b, m, 0, i, &edit, &[]).unwrap();
        assert!(b.project().unwrap().changes().is_empty());
    }
    // Animated in the game: the sea is, the grass is not.
    let moving: Vec<String> = (0..tex.textures.len())
        .map(|i| texedit::load(&b, m, 0, i).unwrap())
        .filter(|d| d.animated)
        .map(|d| d.name)
        .collect();
    eprintln!("animated: {moving:?}");
    assert!(!moving.is_empty() && !moving.iter().any(|n| n.starts_with("grass")));
    // The map's ground: its grass.
    let before = maprender_png(&b, zone);
    let (i, data) = (0..tex.textures.len())
        .map(|i| (i, texedit::load(&b, m, 0, i).unwrap()))
        .find(|(_, d)| {
            d.name.contains("grass") || d.name.contains("ground") || d.name.contains("kusa")
        })
        .unwrap_or_else(|| (0, texedit::load(&b, m, 0, 0).unwrap()));
    let copies = texedit::copies(&b, m, 0, i).unwrap();
    eprintln!(
        "{} {:?}: {} copies, palette {:?}, shared {:?}",
        data.name,
        data.format,
        copies.len(),
        data.source,
        data.palettes[0].users
    );
    let mut colors = data.palettes[0].colors.clone();
    colors.iter_mut().skip(1).for_each(|c| *c = 0xFF00FF);
    let mut pixels = data.pixels.clone();
    pixels[0] ^= 1;
    let edit = TextureEdit {
        pixels: Some(pixels.clone()),
        palettes: vec![(data.palettes[0].index, colors.clone())],
    };
    let some: Vec<usize> = copies.iter().copied().take(3).collect();
    texedit::save(&b, m, 0, i, &edit, &some).unwrap();
    assert_eq!(b.project().unwrap().changes().len(), 1 + some.len());
    let now = b.member(m).unwrap();
    assert_eq!(now.len(), game.len());
    let after = texedit::load(&b, m, 0, i).unwrap();
    assert!(after.changed && after.pixels == pixels && after.palettes[0].colors == colors);
    // Only that texture's bytes and its palette differ.
    let base = find_tex0(&game)[0].as_ptr() as usize - game.as_ptr() as usize;
    let texels = tex.texel_range(i).unwrap();
    let pal = tex.palette_start(data.palettes[0].index).unwrap();
    for (at, _) in game
        .iter()
        .zip(&now)
        .enumerate()
        .filter(|(_, (a, b))| a != b)
    {
        let r = at - base;
        assert!(texels.contains(&r) || (pal..pal + colors.len() * 2).contains(&r));
    }
    assert!(maprender_png(&b, zone) != before, "the map shows the edit");
    // Undone, the project is empty again.
    texedit::restore(&b, m, 0, i, &some, true).unwrap();
    assert!(b.project().unwrap().changes().is_empty());
    assert!(b.member(m).unwrap() == game);
    assert!(maprender_png(&b, zone) == before);
    let _ = std::fs::remove_dir_all(&dir);
}

fn maprender_png(b: &Bridge, zone: usize) -> Vec<u8> {
    let _ = maprender::info(b, zone, 4).unwrap();
    b.serve(&format!("maprender/{zone}?px=4"))
        .unwrap()
        .bytes
        .clone()
}

/// A project of its own on the game.
fn project(name: &str) -> Option<(Bridge, std::path::PathBuf)> {
    let b = game()?;
    let dir = std::env::temp_dir().join(format!("kenon-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let project = Project::create(&dir, name, None).unwrap();
    Some((b.with_project(Some(Arc::new(project))), dir))
}

fn area_of(b: &Bridge, zone: usize) -> usize {
    let headers = b.member(Member { arc: 12, index: 0 }).unwrap();
    u16::from_le_bytes([headers[zone * 48 + 2], headers[zone * 48 + 3]]) as usize
}

/// The look of every texture of a set with the palette its models use.
fn looks(b: &Bridge, m: Member) -> BTreeMap<String, Vec<u8>> {
    let bytes = b.member(m).unwrap();
    let mut out = BTreeMap::new();
    for block in find_tex0(&bytes) {
        let tex = Tex0::parse(block).unwrap();
        for (i, t) in tex.textures.iter().enumerate() {
            let p = texedit::default_palette(b, m, &tex, i).unwrap();
            out.insert(t.name.clone(), tex.decode_with(i, p).unwrap().pixels);
        }
    }
    out
}

fn differ(a: &BTreeMap<String, Vec<u8>>, b: &BTreeMap<String, Vec<u8>>) -> Vec<String> {
    a.iter()
        .filter(|(k, v)| b[*k] != **v)
        .map(|(k, _)| k.clone())
        .collect()
}

/// A texture in the 4x4 format shows, and is not saved.
#[test]
fn a_compressed_texture_is_refused() {
    let Some((b, dir)) = project("compressed") else {
        return;
    };
    let m = Member { arc: 14, index: 2 };
    let mut file = b.member(m).unwrap();
    let block = find_tex0(&file)[0];
    let base = block.as_ptr() as usize - file.as_ptr() as usize;
    // The game ships none: the first texture's record says format 5.
    let count = block[0x3D] as usize;
    let at = base + 0x3C + 8 + (count + 1) * 4 + 4 + 2;
    let params = u16::from_le_bytes([file[at], file[at + 1]]);
    file[at..at + 2].copy_from_slice(&(params & !(7 << 10) | 5 << 10).to_le_bytes());
    kenon_core::catalog::write_member(&b, m, &file).unwrap();
    let data = texedit::load(&b, m, 0, 0).unwrap();
    assert_eq!(data.format, Format::Compressed);
    let edit = TextureEdit {
        pixels: Some(data.pixels),
        palettes: vec![],
    };
    let no = texedit::save(&b, m, 0, 0, &edit, &[]).unwrap_err();
    eprintln!("{no}");
    assert!(no.to_string().contains("compressed"));
    assert!(b.member(m).unwrap() == file);
    let _ = std::fs::remove_dir_all(&dir);
}

/// What a save and a revert say they change is what they change, here and in
/// the copies.
#[test]
fn the_side_effects_are_listed() {
    let Some((b, dir)) = project("effects") else {
        return;
    };
    let m = Member {
        arc: 14,
        index: area_of(&b, 397),
    };
    let count = Tex0::parse(find_tex0(&b.member(m).unwrap())[0])
        .unwrap()
        .textures
        .len();
    let (mut edits, mut others, mut kept) = (0, 0, 0);
    for i in 0..count {
        let d = texedit::load(&b, m, 0, i).unwrap();
        let mut copies = texedit::copies(&b, m, 0, i).unwrap();
        copies.truncate(2);
        // A new color wherever its pixels show one.
        let mut colors = d.palettes[0].colors.clone();
        colors.iter_mut().skip(1).for_each(|c| *c ^= 0xFF_00_FF);
        let edit = TextureEdit {
            pixels: None,
            palettes: vec![(d.palettes[0].index, colors)],
        };
        let sets: Vec<Member> = std::iter::once(m.index)
            .chain(copies.iter().copied())
            .map(|index| Member { arc: 14, index })
            .collect();
        let before: Vec<_> = sets.iter().map(|&s| looks(&b, s)).collect();
        let said = texedit::save_effects(&b, m, 0, i, &edit, &copies).unwrap();
        texedit::save(&b, m, 0, i, &edit, &copies).unwrap();
        let list = |said: &[texedit::Effect], set: usize| {
            let mut l = said
                .iter()
                .find(|e| e.set == set)
                .map_or(vec![], |e| e.textures.clone());
            l.sort();
            l
        };
        for (s, old) in sets.iter().zip(&before) {
            let mut real = differ(old, &looks(&b, *s));
            real.retain(|n| *n != d.name);
            assert_eq!(list(&said, s.index), real, "save {} in {}", d.name, s.index);
            others += real.len();
        }
        // Back, without the colors others show: none of them moves.
        let saved = looks(&b, m);
        let back = texedit::restore_effects(&b, m, 0, i, &copies).unwrap();
        texedit::restore(&b, m, 0, i, &copies, false).unwrap();
        let mut moved = differ(&saved, &looks(&b, m));
        moved.retain(|n| *n != d.name);
        assert!(moved.is_empty(), "{}: {moved:?}", d.name);
        kept += usize::from(!back.is_empty());
        // And with them: all as before.
        texedit::restore(&b, m, 0, i, &copies, true).unwrap();
        for (s, old) in sets.iter().zip(&before) {
            assert!(looks(&b, *s) == *old, "{}", d.name);
        }
        assert!(b.project().unwrap().changes().is_empty(), "{}", d.name);
        edits += 1;
    }
    eprintln!("{edits} edits, {others} other textures named, {kept} reverts with shared colors");
    assert!(others > 0 && kept > 0);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Colors moved to free entries: the same look, and a color change then
/// stays in the texture.
#[test]
fn a_texture_gets_its_own_colors() {
    let Some((b, dir)) = project("own-colors") else {
        return;
    };
    let mut done = 0;
    let mut no: BTreeMap<String, usize> = BTreeMap::new();
    let (mut shared, mut given) = (0, 0);
    for arc in [14u16, 176, 177] {
        for index in
            (0..b.base_archive(arc).unwrap().len()).step_by(if arc == 14 { 40 } else { 10 })
        {
            let m = Member { arc, index };
            let bytes = b.member(m).unwrap();
            for (block, tex0) in find_tex0(&bytes).into_iter().enumerate() {
                for i in 0..Tex0::parse(tex0).unwrap().textures.len() {
                    let d = texedit::load(&b, m, block, i).unwrap();
                    let moves = match texedit::own_colors(&b, m, block, i, &[], None) {
                        Ok(moves) => moves,
                        Err(e) => {
                            let why = e.to_string().replace(&d.name, "it");
                            if !why.contains("shares no color") {
                                shared += 1;
                                let digits = |c: char| c.is_ascii_digit();
                                *no.entry(why.split(digits).next().unwrap().into())
                                    .or_default() += 1;
                            }
                            continue;
                        }
                    };
                    shared += 1;
                    given += 1;
                    if given % 7 != 1 {
                        continue;
                    }
                    let mask: u16 = match d.format {
                        Format::A3i5 => 31,
                        Format::A5i3 => 7,
                        _ => 0xFFFF,
                    };
                    let to: BTreeMap<u16, u16> =
                        moves.iter().map(|&(a, b)| (a as u16, b as u16)).collect();
                    let mut colors = d.palettes[0].colors.clone();
                    moves.iter().for_each(|&(a, b)| colors[b] = colors[a]);
                    let pixels: Vec<u16> = d
                        .pixels
                        .iter()
                        .map(|v| to.get(&(v & mask)).map_or(*v, |n| v & !mask | n))
                        .collect();
                    let before = looks(&b, m);
                    let edit = |colors: Vec<u32>| TextureEdit {
                        pixels: Some(pixels.clone()),
                        palettes: vec![(d.palettes[0].index, colors)],
                    };
                    let first = edit(colors.clone());
                    assert!(texedit::save_effects(&b, m, block, i, &first, &[])
                        .unwrap()
                        .is_empty());
                    texedit::save(&b, m, block, i, &first, &[]).unwrap();
                    assert!(looks(&b, m) == before, "{arc}:{index} {}", d.name);
                    moves.iter().for_each(|&(_, b)| colors[b] ^= 0xFFFFFF);
                    texedit::save(&b, m, block, i, &edit(colors), &[]).unwrap();
                    assert_eq!(
                        differ(&before, &looks(&b, m)),
                        std::slice::from_ref(&d.name)
                    );
                    texedit::restore(&b, m, block, i, &[], true).unwrap();
                    assert!(b.project().unwrap().changes().is_empty());
                    done += 1;
                }
            }
        }
    }
    eprintln!("{shared} share colors, {given} can have their own, {done} tried, else {no:?}");
    assert!(done > 0);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The sets by place, and the change list that names them.
#[test]
fn sets_are_found_by_place() {
    let Some((b, dir)) = project("sets") else {
        return;
    };
    for arc in [11u16, 14, 70, 75, 176, 177] {
        let sets = texsets::sets(&b, arc).unwrap();
        let with = (0..b.base_archive(arc).unwrap().len())
            .filter(|&index| {
                let bytes = b.member(Member { arc, index }).unwrap();
                find_tex0(&bytes)
                    .into_iter()
                    .any(|t| Tex0::parse(t).is_some_and(|t| !t.textures.is_empty()))
            })
            .count();
        assert_eq!(sets.len(), with);
        let named = sets
            .iter()
            .filter(|s| !s.maps.is_empty() || !s.what.is_empty())
            .count();
        eprintln!("a{arc}: {} sets, {named} named", sets.len());
    }
    let index = area_of(&b, 397);
    let sets = texsets::sets(&b, 14).unwrap();
    let accumula: Vec<_> = sets
        .iter()
        .filter(|s| s.maps.iter().any(|m| m.zone == 397))
        .collect();
    assert_eq!(accumula.len(), 4);
    assert!(accumula.iter().enumerate().all(|(n, s)| {
        s.season == Some(n) && s.family == index && s.title().contains("Accumula Town")
    }));
    // An edit there is told by its place and texture.
    let m = Member { arc: 14, index };
    let mut d = texedit::load(&b, m, 0, 0).unwrap();
    d.pixels[0] ^= 1;
    let edit = TextureEdit {
        pixels: Some(d.pixels),
        palettes: vec![],
    };
    texedit::save(&b, m, 0, 0, &edit, &[]).unwrap();
    let list = changes::describe_all(&b);
    let one = &list[0];
    eprintln!("{} / {:?} / {:?}", one.title, one.lines, one.preview);
    assert!(one.title.contains("Accumula Town") && one.title.contains(&format!("set {index}")));
    assert_eq!(one.lines[0].label, d.name);
    assert_eq!(one.lines[0].new, "pixels changed");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The texture picked on the game view is the one that is drawn there.
#[test]
fn a_texture_is_picked_on_the_map() {
    let Some((b, dir)) = project("pick") else {
        return;
    };
    let (w, h) = (320, 240);
    let opts = maprender::CameraOptions {
        x: 20.0,
        z: 20.0,
        width: w,
        height: h,
        ..Default::default()
    };
    let path = format!(
        "maprender/397?view=camera&x=20&z=20&w={w}&h={h}&season=0&people=0&weather=0&fog=0"
    );
    let shot = |b: &Bridge| image(&b.serve(&path).unwrap().bytes);
    let before = shot(&b);
    let mut arcs = std::collections::BTreeSet::new();
    let mut right = 0;
    let mut spots = 0;
    for (x, y) in [
        (40, 200),
        (160, 120),
        (160, 40),
        (280, 200),
        (100, 90),
        (250, 80),
    ] {
        let hits = maprender::pick(&b, 397, &opts, x, y).unwrap();
        let Some(front) = hits.first() else { continue };
        spots += 1;
        arcs.insert(front.arc);
        let m = Member {
            arc: front.arc,
            index: front.set,
        };
        let bytes = b.member(m).unwrap();
        let tex = Tex0::parse(find_tex0(&bytes)[0]).unwrap();
        let i = tex
            .textures
            .iter()
            .position(|t| t.name == front.name)
            .unwrap();
        let d = texedit::load(&b, m, 0, i).unwrap();
        let palettes = d
            .palettes
            .iter()
            .map(|p| (p.index, vec![0xFF00FF; p.colors.len()]))
            .collect();
        let edit = TextureEdit {
            pixels: None,
            palettes,
        };
        texedit::save(&b, m, 0, i, &edit, &[]).unwrap();
        let changed = shot(&b)[(y * w + x) * 4..][..3] != before[(y * w + x) * 4..][..3];
        eprintln!("{x},{y}: {hits:?} {changed}");
        right += usize::from(changed);
        texedit::restore(&b, m, 0, i, &[], true).unwrap();
    }
    assert!(spots >= 5 && right == spots, "{right} of {spots}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The pixels of a PNG as RGBA.
fn image(png: &[u8]) -> Vec<u8> {
    kenon_core::import::decode_png(png).unwrap().pixels
}

/// Every texture kenon lists: exported and imported it has the same pixels
/// and colors, and saving that changes no byte. The big archives repeat
/// their textures, so only some of their sets.
#[test]
fn every_listed_texture_goes_out_and_in() {
    let Some(b) = game() else { return };
    let dir = std::env::temp_dir().join(format!("kenon-texall-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let project = Project::create(&dir, "All", None).unwrap();
    let b = b.with_project(Some(Arc::new(project)));
    for arc in [11u16, 14, 70, 75, 176, 177] {
        let mut n = 0;
        let step = match arc {
            14 => 60,
            176 | 177 => 20,
            _ => 1,
        };
        for index in (0..b.base_archive(arc).unwrap().len()).step_by(step) {
            let m = Member { arc, index };
            let bytes = b.member(m).unwrap();
            for (block, tex0) in find_tex0(&bytes).into_iter().enumerate() {
                let count = Tex0::parse(tex0).unwrap().textures.len();
                for i in 0..count {
                    let d = texedit::load(&b, m, block, i).unwrap();
                    let png = b
                        .serve(&format!("texture/{arc}:{index}/{block}/{i}"))
                        .unwrap();
                    let p = &d.palettes[0];
                    let got = texedit::import(&b, m, block, i, p.index, &png.bytes, false).unwrap();
                    let what = format!("{arc}:{index} {}", d.name);
                    assert!(got.nearest == 0 && got.pixels == d.pixels, "{what}");
                    let edit = TextureEdit {
                        pixels: Some(got.pixels),
                        palettes: vec![(p.index, got.colors)],
                    };
                    texedit::save(&b, m, block, i, &edit, &[]).unwrap();
                    assert!(b.project().unwrap().changes().is_empty(), "{what}");
                    n += 1;
                }
            }
        }
        eprintln!("a{arc}: {n} textures out and in");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
