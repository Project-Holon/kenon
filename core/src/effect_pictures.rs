//! The battle's effect pictures: the backgrounds a move shows behind the
//! Pokemon, which a terrain can hold until it ends (eidos 0.3.1,
//! docs/battle-handlers.md, `background`).
//!
//! In a/0/9/5 each is three files: a 512x512 map (NSCR), up to 1024 tiles
//! (NCGR, 16 colours each) and the map's palettes from 8 on (NCLR). A picture
//! is named by its first file. The game's are 0, 3, ... 123; a mod's own
//! follow the archive's last file.

use serde::Serialize;

use crate::bridge::{Bridge, Error, Member};
use crate::catalog;
use crate::image::Rgba;
use crate::import::{decode_png, quantize};
use crate::nclr::{bgr555_to_rgba, rgb_to_bgr555};

const ARC: u16 = 95;
/// The game's last picture, whose files a new one is made from.
const GAME_LAST: usize = 123;
/// The picture the new files take their headers from.
const LIKE: usize = 120;
/// Where the map, the tiles and the colours start in those files.
const MAP_AT: usize = 36;
const TILES_AT: usize = 48;
const COLOURS_AT: usize = 40;
/// The palettes of that picture's colour file, and the map's first.
const PALETTES: usize = 6;
const FIRST_PALETTE: usize = 8;
/// A new picture's side: the map repeats it.
const SIDE: usize = 256;
/// The screen's height, for a picture as wide as the screen.
const SCREEN: usize = 192;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Picture {
    /// The first of its three files.
    pub id: usize,
    /// The mod's own.
    pub own: bool,
}

/// The game's pictures, then the mod's.
pub fn list(bridge: &Bridge) -> Result<Vec<Picture>, Error> {
    let game = bridge.base_archive(ARC)?.len();
    let mut out: Vec<Picture> = (0..=GAME_LAST)
        .step_by(3)
        .map(|id| Picture { id, own: false })
        .collect();
    if let Some(p) = bridge.project() {
        let files = p.members(ARC);
        let is_map = |i: usize| p.member(ARC, i).is_some_and(|b| b.starts_with(b"RCSN"));
        out.extend(
            files
                .iter()
                .copied()
                .filter(|&i| {
                    i >= game && is_map(i) && files.contains(&(i + 1)) && files.contains(&(i + 2))
                })
                .map(|id| Picture { id, own: true }),
        );
    }
    Ok(out)
}

/// The nearest pixel of `src` scaled to fill `w` x `h`, its middle kept.
fn fill(src: &Rgba, w: usize, h: usize) -> Rgba {
    let scale = (w as f64 / src.width as f64).max(h as f64 / src.height as f64);
    let (ox, oy) = (
        (src.width as f64 - w as f64 / scale) / 2.0,
        (src.height as f64 - h as f64 / scale) / 2.0,
    );
    let mut out = Rgba::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let sx = ((ox + (x as f64 + 0.5) / scale) as usize).min(src.width - 1);
            let sy = ((oy + (y as f64 + 0.5) / scale) as usize).min(src.height - 1);
            let (from, to) = ((sy * src.width + sx) * 4, (y * w + x) * 4);
            out.pixels[to..to + 4].copy_from_slice(&src.pixels[from..from + 4]);
        }
    }
    out
}

fn far(a: u16, b: u16) -> u32 {
    let (a, b) = (bgr555_to_rgba(a), bgr555_to_rgba(b));
    (0..3)
        .map(|i| (i32::from(a[i]) - i32::from(b[i])).pow(2) as u32)
        .sum()
}

/// A colour's place in a palette (1 to 15) and how far it is.
fn nearest(palette: &[u16], c: u16) -> (usize, u32) {
    palette
        .iter()
        .enumerate()
        .map(|(i, &p)| (i + 1, far(p, c)))
        .min_by_key(|&(_, d)| d)
        .unwrap_or((0, 0))
}

/// Shares the tiles out among the palettes: 15 colours each.
fn palettes(tiles: &[Vec<u16>]) -> (Vec<Vec<u16>>, Vec<usize>) {
    // By brightness first, then each tile to the palette it loses least in.
    let light = |t: &Vec<u16>| -> u32 {
        t.iter()
            .map(|&c| {
                bgr555_to_rgba(c)[..3]
                    .iter()
                    .map(|&v| u32::from(v))
                    .sum::<u32>()
            })
            .sum()
    };
    let mut order: Vec<usize> = (0..tiles.len()).collect();
    order.sort_by_key(|&i| light(&tiles[i]));
    let mut of = vec![0; tiles.len()];
    for (k, &i) in order.iter().enumerate() {
        of[i] = k * PALETTES / tiles.len().max(1);
    }
    let mut made: Vec<Vec<u16>> = Vec::new();
    for _ in 0..6 {
        made = (0..PALETTES)
            .map(|p| {
                let mut hist = std::collections::BTreeMap::new();
                for (t, _) in tiles.iter().zip(&of).filter(|(_, &o)| o == p) {
                    for &c in t {
                        *hist.entry(c).or_insert(0u32) += 1;
                    }
                }
                let list: Vec<(u16, u32)> = hist.into_iter().collect();
                quantize(&list, 15)
            })
            .collect();
        let next: Vec<usize> = tiles
            .iter()
            .map(|t| {
                (0..PALETTES)
                    .filter(|&p| !made[p].is_empty())
                    .min_by_key(|&p| t.iter().map(|&c| nearest(&made[p], c).1).sum::<u32>())
                    .unwrap_or(0)
            })
            .collect();
        if next == of {
            break;
        }
        of = next;
    }
    (made, of)
}

/// Adds a picture of the mod's own from a PNG, filled to the screen (256x192;
/// a square one to 256x256, which scrolls up without a seam). Returns its
/// number.
pub fn add(bridge: &Bridge, png: &[u8]) -> Result<usize, Error> {
    let project = bridge
        .project()
        .ok_or_else(|| Error::BadPath("no project is open".into()))?;
    let src = decode_png(png)?;
    let high = if src.width == src.height {
        SIDE
    } else {
        SCREEN
    };
    let img = fill(&src, SIDE, high);
    let wide = SIDE / 8;
    let tiles: Vec<Vec<u16>> = (0..wide * high / 8)
        .map(|t| {
            let (tx, ty) = (t % wide * 8, t / wide * 8);
            (0..64)
                .map(|p| {
                    let i = ((ty + p / 8) * SIDE + tx + p % 8) * 4;
                    let c = &img.pixels[i..i + 4];
                    // See-through parts are black: there is nothing behind.
                    if c[3] < 128 {
                        0
                    } else {
                        rgb_to_bgr555(c[0], c[1], c[2])
                    }
                })
                .collect()
        })
        .collect();
    let (made, of) = palettes(&tiles);

    let file = |k: usize| {
        bridge.game_member(Member {
            arc: ARC,
            index: LIKE + k,
        })
    };
    let (mut map, mut sheet, mut colours) = (file(0)?, file(1)?, file(2)?);
    if map.len() < MAP_AT + 8192
        || sheet.len() < TILES_AT + 32768
        || colours.len() < COLOURS_AT + PALETTES * 32
    {
        return Err(Error::Format(
            "the game's effect picture is laid out another way".into(),
        ));
    }
    sheet[TILES_AT..TILES_AT + 32768].fill(0);
    for (t, tile) in tiles.iter().enumerate() {
        for (p, &c) in tile.iter().enumerate() {
            let v = nearest(&made[of[t]], c).0 as u8;
            sheet[TILES_AT + t * 32 + p / 2] |= if p % 2 == 0 { v } else { v << 4 };
        }
    }
    for (p, list) in made.iter().enumerate() {
        for i in 0..16 {
            let c = if i == 0 {
                0
            } else {
                list.get(i - 1).copied().unwrap_or(0)
            };
            let at = COLOURS_AT + (p * 16 + i) * 2;
            colours[at..at + 2].copy_from_slice(&c.to_le_bytes());
        }
    }
    // Four blocks of 32x32 cells, all with the same picture.
    for block in 0..4 {
        for cell in 0..1024 {
            let t = cell % (wide * high / 8);
            let v = (t | (FIRST_PALETTE + of[t]) << 12) as u16;
            let at = MAP_AT + (block * 1024 + cell) * 2;
            map[at..at + 2].copy_from_slice(&v.to_le_bytes());
        }
    }

    let id = bridge
        .base_archive(ARC)?
        .len()
        .max(project.last_member(ARC).map_or(0, |l| l + 1));
    for (k, bytes) in [map, sheet, colours].iter().enumerate() {
        catalog::write_member(
            bridge,
            Member {
                arc: ARC,
                index: id + k,
            },
            bytes,
        )?;
    }
    Ok(id)
}
