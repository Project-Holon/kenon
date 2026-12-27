//! Blank battle sprites: a new Pokemon's front and back pictures as one
//! still part of a chosen size, ready for a PNG, instead of a copy of
//! another Pokemon's parts.
//!
//! The game draws a battle sprite (MCSS, aletheia arm9/mcss.c) from four
//! files per side: the 256x128 texture sheet (+2), the cell bank (+4)
//! whose cells the animations (+5, +6, +7) place, and the cell header
//! (+8, "NCEC") that gives each cell the rectangle it draws: its corner
//! from the cell's origin (x right, y up, fx32 / 16), its size and where
//! it sits on the sheet (fx32). The rectangle can be any size; the cell's
//! OBJs come in 8-pixel steps, so they cover the size rounded up to 8.
//! kenon draws the rectangles too (rig.rs `Rect`), so the picture shows
//! and imports at exactly W x H.
//!
//! The animation files are the game's own slot 0 (a still 96x96 picture:
//! one cell, one node, one frame); only its node moves, so the picture
//! stands where the game's Pokemon stand. Across Black's 649 Pokemon the
//! rest pose ends 4 pixels below the origin more often than anywhere else
//! (front 101, back 102), and the header's offset says so (its y is that
//! bottom, its x the box's middle).
//!
//! The 96x96 still pictures (+0, +9) keep their size (every Pokemon's is
//! 96x96) and start clear. The female pictures (+1, +3, +10, +12) are
//! left empty, so the game shows the male ones (pokegra.c reads the
//! female member only when it is not empty).

use crate::bridge::{Bridge, Error, Member};
use crate::lz;
use crate::ncgr::Ncgr;
use crate::nitro;
use crate::project::Project;

/// The sizes the New Pokemon dialog offers before Custom.
pub const SIZES: [(u16, u16); 3] = [(64, 64), (96, 96), (128, 128)];
/// The sheet the parts are cut from: 256x128 for every Pokemon.
pub const MAX_WIDTH: u16 = 256;
pub const MAX_HEIGHT: u16 = 128;
/// Where the picture's bottom sits below the origin (see the module note).
pub(crate) const FEET: i16 = 4;

pub(crate) const SPRITE_ARC: u16 = 4;
/// The game's slot whose still sprite the blank one starts from.
pub(crate) const TEMPLATE: usize = 0;

/// The size rules: at least 1 pixel, at most the sheet.
pub fn check(width: u16, height: u16) -> Result<(), String> {
    if width == 0 || height == 0 || width > MAX_WIDTH || height > MAX_HEIGHT {
        return Err(format!("The largest size is {MAX_WIDTH} x {MAX_HEIGHT}."));
    }
    Ok(())
}

/// The 20 battle sprite members of a slot (a/0/0/4, 20 n + k) for a blank
/// sprite of `width` x `height`, packed as the game packs each one. The
/// palettes (+18, +19) are `None`: the slot keeps its own.
pub fn members(bridge: &Bridge, width: u16, height: u16) -> Result<Vec<Option<Vec<u8>>>, Error> {
    check(width, height).map_err(Error::BadPath)?;
    let game = |k: usize| {
        bridge.game_member(Member {
            arc: SPRITE_ARC,
            index: 20 * TEMPLATE + k,
        })
    };
    let base = bridge.base_archive(SPRITE_ARC)?;
    let packed = |k: usize, bytes: Vec<u8>| -> Vec<u8> {
        let raw = base.raw(20 * TEMPLATE + k).unwrap_or_default();
        match lz::sniff(raw).filter(|_| lz::decompress(raw).is_ok()) {
            Some((kind, _)) => lz::compress(kind, &bytes),
            None => bytes,
        }
    };
    let mut out = vec![None; 20];
    for side in [0, 9] {
        out[side] = Some(packed(side, clear(&game(side)?)?));
        out[side + 1] = Some(Vec::new());
        out[side + 2] = Some(packed(side + 2, clear(&game(side + 2)?)?));
        out[side + 3] = Some(Vec::new());
        out[side + 4] = Some(packed(side + 4, cells(width, height)));
        out[side + 5] = Some(packed(side + 5, game(side + 5)?));
        out[side + 6] = Some(packed(side + 6, moved_node(&game(side + 6)?, height)?));
        out[side + 7] = Some(packed(side + 7, game(side + 7)?));
        out[side + 8] = Some(packed(side + 8, header(width, height)));
    }
    Ok(out)
}

/// A sheet with every pixel clear, the same size as `file`.
fn clear(file: &[u8]) -> Result<Vec<u8>, Error> {
    let fmt = |e: nitro::Error| Error::Format(e.to_string());
    let sheet = Ncgr::parse(file).map_err(fmt)?;
    let bytes = sheet.tiles_wide as usize * sheet.tiles_high as usize * 32;
    Ncgr::with_data(file, &vec![0; bytes.max(sheet.data.len())]).map_err(fmt)
}

/// The OBJ shapes (width, height) and their shape and size codes.
const SHAPES: [(u16, u16, u16, u16); 12] = [
    (8, 8, 0, 0),
    (16, 16, 0, 1),
    (32, 32, 0, 2),
    (64, 64, 0, 3),
    (16, 8, 1, 0),
    (32, 8, 1, 1),
    (32, 16, 1, 2),
    (64, 32, 1, 3),
    (8, 16, 2, 0),
    (8, 32, 2, 1),
    (16, 32, 2, 2),
    (32, 64, 2, 3),
];

/// The shape and size codes of an OBJ [`cover`] gives.
pub(crate) fn shape(w: u16, h: u16) -> (u16, u16) {
    let s = SHAPES.iter().find(|s| s.0 == w && s.1 == h).unwrap();
    (s.2, s.3)
}

/// OBJs (x, y, width, height) covering a `w` x `h` area, each one of the
/// shapes the hardware has: powers of two from 64 down along each side,
/// a piece that has no shape split in half along its longer side.
pub(crate) fn cover(w: u16, h: u16) -> Vec<(u16, u16, u16, u16)> {
    let runs = |n: u16| {
        let mut out = Vec::new();
        let (mut at, mut left) = (0, n);
        for step in [64, 32, 16, 8] {
            while left >= step {
                out.push((at, step));
                at += step;
                left -= step;
            }
        }
        out
    };
    fn split(x: u16, y: u16, w: u16, h: u16, out: &mut Vec<(u16, u16, u16, u16)>) {
        if SHAPES.iter().any(|s| s.0 == w && s.1 == h) {
            out.push((x, y, w, h));
        } else if w > h {
            split(x, y, w / 2, h, out);
            split(x + w / 2, y, w / 2, h, out);
        } else {
            split(x, y, w, h / 2, out);
            split(x, y + h / 2, w, h / 2, out);
        }
    }
    let mut out = Vec::new();
    for &(y, ph) in &runs(h) {
        for &(x, pw) in &runs(w) {
            split(x, y, pw, ph, &mut out);
        }
    }
    out
}

/// The cell bank: one cell whose OBJs lay the sheet's top-left `w` x `h`
/// pixels (rounded up to 8) around the cell's origin, from the same corner
/// as the header's rectangle (2D mapping: tile = row * 32 + column).
fn cells(w: u16, h: u16) -> Vec<u8> {
    let (left, top) = (-((w / 2) as i32), -((h / 2) as i32));
    let mut objs = Vec::new();
    let pieces = cover(w.div_ceil(8) * 8, h.div_ceil(8) * 8);
    for &(x, y, pw, ph) in &pieces {
        let (shape, size) = shape(pw, ph);
        let attr0 = ((top + y as i32) as u16 & 0xFF) | shape << 14;
        let attr1 = ((left + x as i32) as u16 & 0x1FF) | size << 14;
        let attr2 = ((y / 8) * 32 + x / 8) & 0x3FF;
        for a in [attr0, attr1, attr2] {
            objs.extend_from_slice(&a.to_le_bytes());
        }
    }
    // The cell's bounding circle radius over 4, as the game's cells hold
    // it (slot 0's 96x96 cell: 0x11).
    let radius = ((w as f64 / 2.0).hypot(h as f64 / 2.0)).ceil() as u16;
    let mut head = Vec::new();
    head.extend_from_slice(&(pieces.len() as u16).to_le_bytes());
    head.extend_from_slice(&((radius >> 2) & 0x3F).to_le_bytes());
    head.extend_from_slice(&0u32.to_le_bytes()); // its OBJs start
    cell_bank(1, &head, &objs)
}

/// Writes a project's cell banks from kenon 0.2.6 to 0.2.8 again: they had a
/// block head of 16 bytes, with the cells where the game reads offsets.
/// Returns how many there were.
pub fn repair(project: &Project) -> std::io::Result<usize> {
    let mut done = 0;
    for index in project.members(SPRITE_ARC) {
        if !matches!(index % 20, 4 | 13) {
            continue;
        }
        let Some(raw) = project.member(SPRITE_ARC, index) else {
            continue;
        };
        let (kind, file) = match (lz::sniff(&raw), lz::decompress(&raw)) {
            (Some((kind, _)), Ok(file)) => (Some(kind), file),
            _ => (None, raw),
        };
        let Some(file) = long_head(&file) else {
            continue;
        };
        let bytes = kind.map_or_else(|| file.clone(), |k| lz::compress(k, &file));
        project.write_member(SPRITE_ARC, index, &bytes)?;
        done += 1;
    }
    Ok(done)
}

/// A one-block cell bank with a 16 byte head, with the 24 byte one.
fn long_head(file: &[u8]) -> Option<Vec<u8>> {
    let block = nitro::blocks(file, crate::ncer::MAGIC).ok()?;
    let [block] = &block[..] else { return None };
    let body = block.body;
    if &block.magic != b"KBEC" || body.get(4..8)? != 16u32.to_le_bytes() {
        return None;
    }
    let mut new = body[..16].to_vec();
    new[4..8].copy_from_slice(&24u32.to_le_bytes());
    new.extend_from_slice(&[0; 8]);
    new.extend_from_slice(&body[16..]);
    Some(nitro::build(crate::ncer::MAGIC, &[(b"KBEC", &new)]))
}

/// A cell bank file from its cells' heads and OBJs. The block's head is 24
/// bytes, as in every one of the game's: the game reads all of it, and takes
/// an offset that is not 0 for a pointer.
pub(crate) fn cell_bank(cells: u16, heads: &[u8], objs: &[u8]) -> Vec<u8> {
    let mut body = Vec::new();
    body.extend_from_slice(&cells.to_le_bytes());
    body.extend_from_slice(&0u16.to_le_bytes()); // no bounding boxes
    body.extend_from_slice(&24u32.to_le_bytes()); // cells start
    body.extend_from_slice(&4u32.to_le_bytes()); // 2D mapping
    body.extend_from_slice(&[0; 12]); // no VRAM transfer, names or extra data
    body.extend_from_slice(heads);
    body.extend_from_slice(objs);
    body.resize(body.len().next_multiple_of(4), 0);
    nitro::build(crate::ncer::MAGIC, &[(b"KBEC", &body)])
}

/// The cell header: one cell drawing the `w` x `h` rectangle at the
/// sheet's corner, centred on the cell's origin, no eye rectangle, and no
/// stop cells.
fn header(w: u16, h: u16) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&1u32.to_le_bytes());
    out.extend_from_slice(&w.to_le_bytes());
    out.extend_from_slice(&h.to_le_bytes());
    out.extend_from_slice(&0i16.to_le_bytes()); // the box's middle
    out.extend_from_slice(&FEET.to_le_bytes()); // its bottom
    let (w, h) = (w as i32, h as i32);
    let body = [-(w / 2) * 256, (h / 2) * 256, w << 12, h << 12, 0, 0];
    for v in body.iter().chain(&[0; 6]) {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&[0; 4]);
    out
}

/// The template's multi-cell file with its one node raised so the
/// picture's bottom sits `FEET` below the origin.
fn moved_node(file: &[u8], h: u16) -> Result<Vec<u8>, Error> {
    // The picture runs from h / 2 above the node to the rest below it.
    with_node_y(file, FEET - (h - h / 2) as i16)
}

/// A one-node multi-cell file with its node at height `y`.
pub(crate) fn with_node_y(file: &[u8], y: i16) -> Result<Vec<u8>, Error> {
    let fmt = |e: nitro::Error| Error::Format(e.to_string());
    let body = nitro::block_offset(file, crate::rig::MAGIC, b"KBCM").map_err(fmt)?;
    let groups = body + nitro::read_u32(file, body + 4).map_err(fmt)? as usize;
    let nodes = body + nitro::read_u32(file, body + 8).map_err(fmt)? as usize;
    let node = nodes + nitro::read_u32(file, groups + 4).map_err(fmt)? as usize;
    let mut out = file.to_vec();
    out.get_mut(node + 4..node + 6)
        .ok_or_else(|| Error::Format("multi-cell node past the file".into()))?
        .copy_from_slice(&y.to_le_bytes());
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes() {
        assert!(check(64, 64).is_ok());
        assert!(check(256, 128).is_ok());
        assert!(check(41, 42).is_ok());
        assert!(check(1, 1).is_ok());
        assert!(check(257, 64).is_err());
        assert!(check(64, 136).is_err());
        assert!(check(0, 8).is_err());
    }

    #[test]
    fn cover_is_exact() {
        for w in (8..=256).step_by(8) {
            for h in (8..=128).step_by(8) {
                let mut seen = vec![0u8; w as usize * h as usize];
                for (x, y, pw, ph) in cover(w, h) {
                    for yy in y..y + ph {
                        for xx in x..x + pw {
                            seen[yy as usize * w as usize + xx as usize] += 1;
                        }
                    }
                }
                assert!(seen.iter().all(|&n| n == 1), "{w}x{h}");
            }
        }
    }

    #[test]
    fn cell_bank_reads_back() {
        // The block's head as in the game's own files: cells at 24, then no
        // VRAM transfer, names or extra data.
        assert_eq!(&cells(96, 72)[0x1C..0x20], &24u32.to_le_bytes());
        assert_eq!(&cells(96, 72)[0x24..0x30], &[0; 12]);
        let bank = crate::ncer::Ncer::parse(&cells(96, 72)).unwrap();
        assert_eq!(bank.cells.len(), 1);
        let objs = &bank.cells[0].objs;
        let left = objs.iter().map(|o| o.x as i32).min().unwrap();
        let top = objs.iter().map(|o| o.y as i32).min().unwrap();
        let right = objs
            .iter()
            .map(|o| o.x as i32 + o.width as i32)
            .max()
            .unwrap();
        let bottom = objs
            .iter()
            .map(|o| o.y as i32 + o.height as i32)
            .max()
            .unwrap();
        assert_eq!((left, top, right, bottom), (-48, -36, 48, 36));
        for o in objs {
            let (x, y) = ((o.x as i32 + 48) as u16, (o.y as i32 + 36) as u16);
            assert_eq!(o.tile, (y / 8) * 32 + x / 8);
        }
    }

    #[test]
    fn old_cell_banks_are_written_again() {
        let dir = tempfile::tempdir().unwrap();
        let project = Project::create(dir.path(), "test", None).unwrap();
        // As 0.2.8 wrote it: no string and extra data words, cells at 16.
        let good = cells(96, 72);
        let mut body = good[0x18..].to_vec();
        body[4..8].copy_from_slice(&16u32.to_le_bytes());
        body.drain(16..24);
        let old = nitro::build(crate::ncer::MAGIC, &[(b"KBEC", &body)]);
        project.write_member(SPRITE_ARC, 14304, &old).unwrap();
        let kind = lz::sniff(&lz::compress(lz::Kind::Lz11, &old)).unwrap().0;
        let packed = lz::compress(kind, &old);
        project.write_member(SPRITE_ARC, 14313, &packed).unwrap();
        project.write_member(SPRITE_ARC, 14304 + 20, &good).unwrap();
        assert_eq!(repair(&project).unwrap(), 2);
        assert_eq!(project.member(SPRITE_ARC, 14304).unwrap(), good);
        let file = project.member(SPRITE_ARC, 14313).unwrap();
        assert_eq!(lz::decompress(&file).unwrap(), good);
        assert_eq!(repair(&project).unwrap(), 0);
    }

    #[test]
    fn header_reads_back_any_size() {
        for (w, h) in [(41u16, 42u16), (1, 1), (255, 127), (96, 96)] {
            let rects = crate::rig::parse_rects(&header(w, h)).unwrap();
            let r = rects[0][0];
            assert_eq!(rects.len(), 1);
            assert_eq!(rects[0].len(), 1, "no eye rectangle");
            assert_eq!(
                (r.width, r.height, r.s, r.t),
                (w as usize, h as usize, 0, 0)
            );
            assert_eq!((r.left, r.top), (-((w / 2) as i32), -((h / 2) as i32)));
        }
    }

    #[test]
    fn header_matches_slot_zero_layout() {
        // Slot 0's own header: 96x96, offset 0,8, body -48,48 at 0,0.
        let h = header(96, 96);
        assert_eq!(h.len(), 64);
        assert_eq!(&h[..4], &1u32.to_le_bytes());
        let word = |i: usize| i32::from_le_bytes(h[12 + 4 * i..16 + 4 * i].try_into().unwrap());
        assert_eq!(
            (word(0), word(1), word(2), word(3)),
            (-12288, 12288, 96 << 12, 96 << 12)
        );
    }
}
