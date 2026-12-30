//! Editing the 3D textures (`crate::g3d`): the pixels of one texture and
//! the colors of its palette, inside the member that holds them.
//!
//! A texture keeps its size and format, so nothing in the file moves: only
//! the texels and the palette entries that differ are written.
//!
//! A pixel is the texel as stored: the color index for the 4, 16 and 256
//! color formats, the whole byte for A3I5 (index in bits 0-4, alpha in
//! bits 5-7) and A5I3 (index in bits 0-2, alpha in bits 3-7), and the
//! 16-bit color (top bit: solid) for direct color.
//!
//! A 4x4 compressed texture is shown and not saved. The game's 3D screens
//! give the format no video memory: `G3D_SYSTEM_Init` hands the texture
//! memory manager 0 bytes for it and `G3D_SYSTEM_AllocTexVramKeys` fails, so
//! none of the set's textures load (aletheia `g3d_system.c`, and seen in a
//! run). No texture of the game has that format or the direct color one.
//!
//! Which palette draws a texture is the model's choice: each material names
//! a texture and a palette (the two pairing lists of its material block).
//! [`pairs`] reads them from the models that go with a texture set. Where no
//! model is known, the choice is the one `Tex0::palette_for` makes.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::bridge::{Bridge, Error, Member};
use crate::catalog;
use crate::g3d::{container_block, find_tex0, Format, Tex0};
use crate::nclr::{bgr555_to_rgba, rgb_to_bgr555};

const MAP_CHUNKS: u16 = 8;
const MATRICES: u16 = 9;
const ZONE_HEADERS: u16 = 12;
const MAP_TEXTURES: u16 = 14;
/// Pictures the game copies over a map texture in turn (water, flowers).
const TEXTURE_SWAPS: u16 = 70;
/// Texture archive to the model archive with the same member numbers.
const BUILDINGS: [(u16, u16); 2] = [(176, 229), (177, 230)];

fn rd16(b: &[u8], at: usize) -> Option<u16> {
    b.get(at..at + 2).map(|x| u16::from_le_bytes([x[0], x[1]]))
}

fn rd32(b: &[u8], at: usize) -> Option<u32> {
    b.get(at..at + 4)
        .map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]))
}

fn bad(what: impl Into<String>) -> Error {
    Error::Format(what.into())
}

/// The texels of a texture as one value per pixel. `None` for the
/// compressed format.
pub fn unpack(format: Format, texel: &[u8]) -> Option<Vec<u16>> {
    let split = |bits: usize| {
        texel
            .iter()
            .flat_map(|&b| (0..8 / bits).map(move |k| (b >> (k * bits)) as u16 & ((1 << bits) - 1)))
            .collect()
    };
    match format {
        Format::Pal4 => Some(split(2)),
        Format::Pal16 => Some(split(4)),
        Format::Pal256 | Format::A3i5 | Format::A5i3 => {
            Some(texel.iter().map(|&b| b as u16).collect())
        }
        Format::Direct => Some(
            texel
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect(),
        ),
        Format::Compressed | Format::None => None,
    }
}

/// The reverse of [`unpack`]. `None` for the compressed format or a value
/// the format cannot hold.
pub fn pack(format: Format, pixels: &[u16]) -> Option<Vec<u8>> {
    let join = |bits: usize| -> Option<Vec<u8>> {
        if pixels.iter().any(|&p| p >> bits != 0) {
            return None;
        }
        Some(
            pixels
                .chunks(8 / bits)
                .map(|c| {
                    c.iter()
                        .enumerate()
                        .fold(0, |b, (k, &p)| b | (p as u8) << (k * bits))
                })
                .collect(),
        )
    };
    match format {
        Format::Pal4 => join(2),
        Format::Pal16 => join(4),
        Format::Pal256 | Format::A3i5 | Format::A5i3 => {
            pixels.iter().map(|&p| u8::try_from(p).ok()).collect()
        }
        Format::Direct => Some(pixels.iter().flat_map(|p| p.to_le_bytes()).collect()),
        Format::Compressed | Format::None => None,
    }
}

/// The color index of a pixel value (0 for direct color).
fn index_of(format: Format, pixel: u16) -> usize {
    match format {
        Format::A3i5 => pixel as usize & 31,
        Format::A5i3 => pixel as usize & 7,
        Format::Direct | Format::Compressed => 0,
        _ => pixel as usize,
    }
}

/// The alpha bits of A3I5 and A5I3: where they start and their highest value.
fn alpha_bits(format: Format) -> Option<(u32, u16)> {
    match format {
        Format::A3i5 => Some((5, 7)),
        Format::A5i3 => Some((3, 31)),
        _ => None,
    }
}

/// An RGBA pixel as a direct color one.
fn direct(p: &[u8]) -> u16 {
    if p[3] < 128 {
        return 0;
    }
    rgb_to_bgr555(p[0], p[1], p[2]) | 0x8000
}

fn rgb(c: u16) -> u32 {
    let [r, g, b, _] = bgr555_to_rgba(c);
    (r as u32) << 16 | (g as u32) << 8 | b as u32
}

/// (texture, palette) names each material of the BMD0 at the start of
/// `data` pairs. A material without one of the two is left out.
fn material_pairs(data: &[u8]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let Some(mdl) = container_block(data, b"MDL0") else {
        return out;
    };
    for (_, record) in dict(mdl, 8).unwrap_or_default() {
        let list = || -> Option<Vec<(String, String)>> {
            let m = mdl.get(rd32(&record, 0)? as usize..)?;
            let b = m.get(rd32(m, 8)? as usize..)?;
            // Each pairing record: u16 offset of a list of material
            // numbers, u8 how many.
            let read = |at: usize| -> Option<BTreeMap<u8, String>> {
                let mut of = BTreeMap::new();
                for (name, r) in dict(b, rd16(b, at)? as usize)? {
                    let from = rd16(&r, 0)? as usize;
                    for id in b.get(from..from + *r.get(2)? as usize)? {
                        of.insert(*id, name.clone());
                    }
                }
                Some(of)
            };
            let (textures, palettes) = (read(0)?, read(2)?);
            Some(
                textures
                    .into_iter()
                    .filter_map(|(id, t)| Some((t, palettes.get(&id)?.clone())))
                    .collect(),
            )
        };
        out.extend(list().unwrap_or_default());
    }
    out
}

/// A resource dictionary as (name, record) pairs (layout: `crate::g3d`).
fn dict(b: &[u8], off: usize) -> Option<Vec<(String, Vec<u8>)>> {
    let count = *b.get(off + 1)? as usize;
    let size = rd16(b, off + 2)? as usize;
    if b[off] != 0 || rd16(b, off + 6)? as usize != 8 + (count + 1) * 4 {
        return None;
    }
    let names = (off + size).checked_sub(count * 16)?;
    let sub = off + 8 + (count + 1) * 4;
    let entry = rd16(b, sub)? as usize;
    (0..count)
        .map(|i| {
            let raw = b.get(names + i * 16..names + i * 16 + 16)?;
            let end = raw.iter().position(|&c| c == 0).unwrap_or(16);
            let at = sub + 4 + i * entry;
            Some((
                String::from_utf8_lossy(&raw[..end]).into_owned(),
                b.get(at..at + entry)?.to_vec(),
            ))
        })
        .collect()
}

/// The BMD0 files inside a member.
fn models(data: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let mut at = 0;
    while at + 16 <= data.len() {
        if &data[at..at + 4] == b"BMD0" && rd16(data, at + 4) == Some(0xFEFF) {
            out.push(&data[at..]);
            at += (rd32(data, at + 8).unwrap_or(0) as usize).max(16);
        } else {
            at += 4;
        }
    }
    out
}

/// The map chunks drawn with each map texture set: every zone's area record
/// names the set (one per season), its matrix the chunks.
fn chunks_of_sets(bridge: &Bridge) -> Result<Arc<BTreeMap<usize, BTreeSet<usize>>>, Error> {
    bridge.cached("texture-chunks", || {
        let areas = crate::terrain::area_file(bridge)?;
        let headers = bridge.member(Member {
            arc: ZONE_HEADERS,
            index: 0,
        })?;
        let mut out: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
        let mut matrices: BTreeMap<usize, Vec<u8>> = BTreeMap::new();
        for (zone, rec) in headers.as_chunks::<48>().0.iter().enumerate() {
            let area = rd16(rec, 2).unwrap_or(0) as usize;
            let matrix = rd16(rec, 4).unwrap_or(0) as usize;
            let m = matrices.entry(matrix).or_insert_with(|| {
                bridge
                    .member(Member {
                        arc: MATRICES,
                        index: matrix,
                    })
                    .unwrap_or_default()
            });
            let size = rd16(m, 4).unwrap_or(0) as usize * rd16(m, 6).unwrap_or(0) as usize;
            let mine: Vec<usize> = (0..size)
                .filter(|i| {
                    rd16(m, 0) != Some(1) || rd32(m, 8 + (size + i) * 4) == Some(zone as u32)
                })
                .filter_map(|i| rd32(m, 8 + i * 4))
                .filter(|&c| c != u32::MAX)
                .map(|c| c as usize)
                .collect();
            let seasons = if (2..0xD2).contains(&area) { 4 } else { 1 };
            for a in area..area + seasons {
                if let Some(set) = rd16(&areas, a * 10 + 2) {
                    out.entry(set as usize).or_default().extend(&mine);
                }
            }
        }
        Ok(out)
    })
}

/// Texture name to the palette names the models draw it with.
pub type Pairs = BTreeMap<String, BTreeSet<String>>;

/// The palettes the models draw each texture of a member with, by name.
/// Empty when kenon knows no model that goes with the member.
pub fn pairs(bridge: &Bridge, m: Member) -> Result<Arc<Pairs>, Error> {
    bridge.cached(&format!("texture-pairs/{}/{}", m.arc, m.index), || {
        let mut files = vec![m];
        if m.arc == MAP_TEXTURES {
            if let Some(chunks) = chunks_of_sets(bridge)?.get(&m.index) {
                files.extend(chunks.iter().map(|&index| Member {
                    arc: MAP_CHUNKS,
                    index,
                }));
            }
        }
        if let Some((_, arc)) = BUILDINGS.iter().find(|(t, _)| *t == m.arc) {
            files.push(Member {
                arc: *arc,
                index: m.index,
            });
        }
        let mut out = Pairs::new();
        for file in files {
            let Ok(bytes) = bridge.member(file) else {
                continue;
            };
            for model in models(&bytes) {
                for (texture, palette) in material_pairs(model) {
                    out.entry(texture).or_default().insert(palette);
                }
            }
        }
        Ok(out)
    })
}

/// A palette a texture can be shown and edited with.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PaletteChoice {
    pub index: usize,
    pub name: String,
    /// 0xRRGGBB.
    pub colors: Vec<u32>,
    /// Per color, the other textures of the set whose pixels show it.
    pub users: Vec<Vec<String>>,
}

/// The palettes texture `i` is drawn with, and how that is known.
fn palettes_of(tex: &Tex0, i: usize, pairs: &Pairs) -> (Vec<usize>, &'static str) {
    let shown = tex.palette_for(i);
    let mut list: Vec<usize> = pairs
        .get(&tex.textures[i].name)
        .into_iter()
        .flatten()
        .filter_map(|n| tex.palettes.iter().position(|p| &p.name == n))
        .collect();
    if list.is_empty() {
        return match shown {
            Some((p, named)) => (vec![p], if named { "name" } else { "guess" }),
            None => (Vec::new(), "name"),
        };
    }
    // The palette the pictures of the list and the map show first.
    if let Some((p, _)) = shown {
        if let Some(at) = list.iter().position(|&x| x == p) {
            list[..=at].rotate_right(1);
        }
    }
    (list, "model")
}

/// One texture as the editor shows it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextureData {
    pub name: String,
    pub width: usize,
    pub height: usize,
    pub format: Format,
    /// Color 0 is transparent.
    pub color0: bool,
    /// One value per pixel (see the module note).
    pub pixels: Vec<u16>,
    /// The palettes the models use it with, the default one first. Empty
    /// for direct color, and without colors for a compressed texture.
    pub palettes: Vec<PaletteChoice>,
    /// Where the first palette comes from: "model", "name" or "guess".
    pub source: &'static str,
    /// Other textures of the set stored in the same bytes.
    pub same_pixels: Vec<String>,
    /// The game draws the pictures of `a/0/7/0` over its pixels.
    pub animated: bool,
    /// It differs from the game's.
    pub changed: bool,
    /// The mod added it: there is no game version to go back to.
    pub own: bool,
}

/// What the editor saves.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextureEdit {
    pub pixels: Option<Vec<u16>>,
    /// Changed palettes, each with all its colors as `TextureData` lists them.
    #[serde(default)]
    pub palettes: Vec<(usize, Vec<u32>)>,
}

/// Where a texture's bytes are in its member.
struct Place<'a> {
    tex: Tex0<'a>,
    /// Start of the TEX0 block in the member.
    base: usize,
}

fn place(bytes: &[u8], block: usize) -> Result<Place<'_>, Error> {
    let found = *find_tex0(bytes)
        .get(block)
        .ok_or_else(|| bad(format!("no texture block {block}")))?;
    Ok(Place {
        base: found.as_ptr() as usize - bytes.as_ptr() as usize,
        tex: Tex0::parse(found).ok_or_else(|| bad("the texture block does not read"))?,
    })
}

impl Place<'_> {
    fn texels(&self, i: usize) -> Result<Range<usize>, Error> {
        let r = self
            .tex
            .texel_range(i)
            .ok_or_else(|| bad(format!("no texture {i}")))?;
        Ok(self.base + r.start..self.base + r.end)
    }

    /// The pixels of texture `i`. A compressed one takes its colors from
    /// palette `p`.
    fn pixels(&self, bytes: &[u8], i: usize, p: usize) -> Result<Vec<u16>, Error> {
        let t = &self.tex.textures[i];
        if t.format == Format::Compressed {
            let img = self
                .tex
                .decode_with(i, p)
                .ok_or_else(|| bad(format!("{} does not decode", t.name)))?;
            return Ok(img
                .pixels
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| direct(p))
                .collect());
        }
        unpack(t.format, &bytes[self.texels(i)?])
            .ok_or_else(|| bad(format!("{} has no pixel format", t.name)))
    }

    /// The palette entries the pixels of texture `i` use.
    fn used(&self, bytes: &[u8], i: usize) -> Result<BTreeSet<usize>, Error> {
        let t = &self.tex.textures[i];
        if t.format == Format::Compressed {
            // Each block's index word: where its two or four colors start.
            let index = self
                .tex
                .index_range(i)
                .ok_or_else(|| bad("the texture has no index words"))?;
            return Ok(bytes[self.base + index.start..self.base + index.end]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .flat_map(|w| {
                    let at = (w & 0x3FFF) as usize * 2;
                    at..at + if w >> 14 == 2 { 4 } else { 2 }
                })
                .collect());
        }
        let pixels = self.pixels(bytes, i, 0)?;
        Ok(pixels.iter().map(|&p| index_of(t.format, p)).collect())
    }

    /// The bytes of palette `p` for a texture of `format` that uses the
    /// colors up to `top`: up to the next palette, or further when the
    /// texture itself reads on.
    fn palette(
        &self,
        bytes: &[u8],
        p: usize,
        format: Format,
        top: usize,
    ) -> Result<Range<usize>, Error> {
        let start = self
            .tex
            .palette_start(p)
            .ok_or_else(|| bad(format!("no palette {p}")))?;
        let next = (0..self.tex.palettes.len())
            .filter_map(|q| self.tex.palette_start(q))
            .filter(|&s| s > start)
            .min()
            .map_or(usize::MAX, |s| (s - start) / 2);
        let from = self.base + start;
        let room = self.end(bytes).saturating_sub(from) / 2;
        let most = match format {
            Format::Compressed => usize::MAX,
            f => f.colors(),
        };
        let n = most.min(next.max(top + 1)).min(room);
        Ok(from..from + n * 2)
    }

    /// The end of the TEX0 block.
    fn end(&self, bytes: &[u8]) -> usize {
        let size = rd32(bytes, self.base + 4).unwrap_or(0) as usize;
        if size == 0 {
            bytes.len()
        } else {
            (self.base + size).min(bytes.len())
        }
    }

    /// The color entries (byte offsets) the pixels of texture `i` show, and
    /// those of the pictures the game animates it with.
    fn shown_colors(&self, bytes: &[u8], i: usize, look: &Look) -> BTreeSet<usize> {
        let t = &self.tex.textures[i];
        let mut used = self.used(bytes, i).unwrap_or_default();
        used.extend(look.moving.get(&t.name).into_iter().flatten());
        if t.color0 && t.format != Format::Compressed && alpha_bits(t.format).is_none() {
            used.remove(&0);
        }
        palettes_of(&self.tex, i, &look.pairs)
            .0
            .into_iter()
            .filter_map(|p| self.tex.palette_start(p))
            .flat_map(|s| used.iter().map(move |u| s + u * 2))
            .collect()
    }
}

/// The palette texture `i` is shown with: the one a model draws it with,
/// else `Tex0::palette_for`'s.
pub fn palette_of(tex: &Tex0, i: usize, pairs: &Pairs) -> usize {
    palettes_of(tex, i, pairs).0.first().copied().unwrap_or(0)
}

/// `palette_of` for a texture of a member.
pub fn default_palette(bridge: &Bridge, m: Member, tex: &Tex0, i: usize) -> Result<usize, Error> {
    if i >= tex.textures.len() {
        return Err(bad(format!("no texture {i}")));
    }
    Ok(palette_of(tex, i, &*pairs(bridge, m)?))
}

/// What a member's textures are drawn with.
struct Look {
    pairs: Arc<Pairs>,
    /// The textures the game animates, with the palette entries of the
    /// pictures it copies over them.
    moving: Arc<Moving>,
}

type Moving = BTreeMap<String, BTreeSet<usize>>;

fn look(bridge: &Bridge, m: Member) -> Result<Look, Error> {
    Ok(Look {
        pairs: pairs(bridge, m)?,
        moving: moving(bridge, m)?,
    })
}

/// The animated textures of a map set: the area records that use it name a
/// member of `a/0/7/0`, which holds the pictures under the textures' names.
fn moving(bridge: &Bridge, m: Member) -> Result<Arc<Moving>, Error> {
    bridge.cached(&format!("texture-moving/{}/{}", m.arc, m.index), || {
        let mut out = Moving::new();
        if m.arc != MAP_TEXTURES {
            return Ok(out);
        }
        let swaps: BTreeSet<u8> = crate::terrain::area_file(bridge)?
            .as_chunks::<10>()
            .0
            .iter()
            .filter(|r| rd16(&r[..], 2) == Some(m.index as u16) && r[5] != 0xFF)
            .map(|r| r[5])
            .collect();
        for index in swaps {
            let bytes = bridge.member(Member {
                arc: TEXTURE_SWAPS,
                index: index as usize,
            })?;
            for block in 0..find_tex0(&bytes).len() {
                let at = place(&bytes, block)?;
                let mut used = BTreeSet::new();
                for i in 0..at.tex.textures.len() {
                    used.extend(at.used(&bytes, i)?);
                }
                for t in &at.tex.textures {
                    out.entry(t.name.clone()).or_default().extend(&used);
                }
            }
        }
        Ok(out)
    })
}

/// One texture, for the editor.
pub fn load(bridge: &Bridge, m: Member, block: usize, i: usize) -> Result<TextureData, Error> {
    let bytes = bridge.member(m)?;
    let look = look(bridge, m)?;
    let at = place(&bytes, block)?;
    let mine = at.texels(i)?;
    let t = at.tex.textures[i].clone();
    let (list, source) = palettes_of(&at.tex, i, &look.pairs);
    let pixels = at.pixels(&bytes, i, list.first().copied().unwrap_or(0))?;
    let top = at.used(&bytes, i)?.last().copied().unwrap_or(0);
    let by_index = t.format != Format::Compressed;
    let others: Vec<usize> = (0..at.tex.textures.len()).filter(|&j| j != i).collect();
    let shows: Vec<(usize, BTreeSet<usize>)> = others
        .iter()
        .map(|&j| (j, at.shown_colors(&bytes, j, &look)))
        .collect();
    let mut palettes = Vec::new();
    for &p in &list {
        // The colors of a compressed texture are not edited by index.
        let mut r = at.palette(&bytes, p, t.format, top)?;
        if !by_index {
            r.end = r.start;
        }
        palettes.push(PaletteChoice {
            index: p,
            name: at.tex.palettes[p].name.clone(),
            colors: bytes[r.clone()]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| rgb(u16::from_le_bytes([c[0], c[1]])))
                .collect(),
            users: r
                .step_by(2)
                .map(|c| {
                    shows
                        .iter()
                        .filter(|(_, s)| s.contains(&(c - at.base)))
                        .map(|&(j, _)| at.tex.textures[j].name.clone())
                        .collect()
                })
                .collect(),
        });
    }
    let same_pixels = others
        .iter()
        .filter(|&&j| {
            at.texels(j)
                .is_ok_and(|r| r.start < mine.end && mine.start < r.end)
        })
        .map(|&j| at.tex.textures[j].name.clone())
        .collect();
    let game = bridge.game_member(m).ok();
    let own = game
        .as_ref()
        .is_none_or(|g| game_twin(g, &at, block, i).is_err());
    let changed = !own && restored(bridge, m, bytes.clone(), block, i, true)? != bytes;
    let animated = look.moving.contains_key(&t.name);
    Ok(TextureData {
        name: t.name,
        width: t.width,
        height: t.height,
        format: t.format,
        color0: t.color0,
        pixels,
        palettes,
        source,
        same_pixels,
        animated,
        changed,
        own,
    })
}

/// The bytes an edit writes: (offset in the TEX0 block, new bytes).
fn patches(
    bytes: &[u8],
    at: &Place,
    i: usize,
    edit: &TextureEdit,
    pairs: &Pairs,
) -> Result<Vec<(usize, Vec<u8>)>, Error> {
    let t = &at.tex.textures[i];
    if t.format == Format::Compressed {
        return Err(Error::Refused(format!(
            "{} is a 4x4 compressed texture. The game has no video memory for that format, and a set with one does not load.",
            t.name
        )));
    }
    let old = at.pixels(bytes, i, palette_of(&at.tex, i, pairs))?;
    let mut out = Vec::new();
    let mut top = at.used(bytes, i)?.last().copied();
    if let Some(pixels) = &edit.pixels {
        if pixels.len() != old.len() {
            return Err(bad(format!(
                "{} is {}x{} pixels, got {} pixels",
                t.name,
                t.width,
                t.height,
                pixels.len()
            )));
        }
        top = top.max(pixels.iter().map(|&p| index_of(t.format, p)).max());
        let packed = pack(t.format, pixels)
            .ok_or_else(|| bad("a pixel holds a color the format does not have"))?;
        out.push((at.texels(i)?.start - at.base, packed));
    }
    for (p, colors) in &edit.palettes {
        let r = at.palette(bytes, *p, t.format, top.unwrap_or(0))?;
        if colors.len() * 2 > r.len() {
            return Err(bad(format!(
                "the palette has {} colors, got {}",
                r.len() / 2,
                colors.len()
            )));
        }
        for (k, &c) in colors.iter().enumerate() {
            let from = r.start + k * 2;
            // An unchanged color keeps its bytes, the unused top bit too.
            if rgb(u16::from_le_bytes([bytes[from], bytes[from + 1]])) != c {
                let v = rgb_to_bgr555((c >> 16) as u8, (c >> 8) as u8, c as u8);
                out.push((from - at.base, v.to_le_bytes().to_vec()));
            }
        }
    }
    Ok(out)
}

fn apply(bytes: &mut [u8], base: usize, patches: &[(usize, Vec<u8>)]) {
    for (at, new) in patches {
        bytes[base + at..base + at + new.len()].copy_from_slice(new);
    }
}

/// A member an edit writes, before and after.
struct Write {
    m: Member,
    old: Vec<u8>,
    new: Vec<u8>,
    /// The edited textures: (block, texture).
    edited: Vec<(usize, usize)>,
}

fn write(bridge: &Bridge, writes: Vec<Write>) -> Result<(), Error> {
    for w in writes {
        catalog::write_member(bridge, w.m, &w.new)?;
    }
    Ok(())
}

/// Other textures of a set that an edit changes the look of.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Effect {
    /// The member of the archive.
    pub set: usize,
    pub textures: Vec<String>,
}

fn effects(bridge: &Bridge, writes: &[Write]) -> Result<Vec<Effect>, Error> {
    let mut out = Vec::new();
    for w in writes {
        let look = look(bridge, w.m)?;
        let differ = |at: usize| w.old.get(at..at + 2) != w.new.get(at..at + 2);
        let mut textures = Vec::new();
        for b in 0..find_tex0(&w.old).len() {
            let at = place(&w.old, b)?;
            for i in (0..at.tex.textures.len()).filter(|&i| !w.edited.contains(&(b, i))) {
                let r = at.texels(i)?;
                if w.old[r.clone()] != w.new[r]
                    || at
                        .shown_colors(&w.old, i, &look)
                        .into_iter()
                        .any(|c| differ(at.base + c))
                {
                    textures.push(at.tex.textures[i].name.clone());
                }
            }
        }
        if !textures.is_empty() {
            out.push(Effect {
                set: w.m.index,
                textures,
            });
        }
    }
    Ok(out)
}

/// Saves an edit of one texture into the project. `copies` are other
/// members ([`copies`]) that get the same edit.
pub fn save(
    bridge: &Bridge,
    m: Member,
    block: usize,
    i: usize,
    edit: &TextureEdit,
    copies: &[usize],
) -> Result<(), Error> {
    write(bridge, plan_save(bridge, m, block, i, edit, copies)?)
}

/// The other textures a [`save`] would change, by set.
pub fn save_effects(
    bridge: &Bridge,
    m: Member,
    block: usize,
    i: usize,
    edit: &TextureEdit,
    copies: &[usize],
) -> Result<Vec<Effect>, Error> {
    effects(bridge, &plan_save(bridge, m, block, i, edit, copies)?)
}

fn plan_save(
    bridge: &Bridge,
    m: Member,
    block: usize,
    i: usize,
    edit: &TextureEdit,
    copies: &[usize],
) -> Result<Vec<Write>, Error> {
    let bytes = bridge.member(m)?;
    let at = place(&bytes, block)?;
    at.texels(i)?;
    let own = pairs(bridge, m)?;
    for (p, _) in &edit.palettes {
        if *p >= at.tex.palettes.len() {
            return Err(bad("no such palette"));
        }
    }
    // A copy has the same colors in every palette the edit changes.
    let mut named: Vec<usize> = edit.palettes.iter().map(|p| p.0).collect();
    if named.is_empty() {
        named.extend(palettes_of(&at.tex, i, &own).0.first());
    }
    let mut writes = Vec::new();
    for &index in copies.iter().filter(|&&index| index != m.index) {
        let other = Member { arc: m.arc, index };
        let theirs = bridge.member(other)?;
        let mut out = theirs.clone();
        let mut edited = Vec::new();
        for (b, j, found) in twins(&bytes, &at, i, &named, &theirs)? {
            let to = place(&theirs, b)?;
            let edit = TextureEdit {
                pixels: edit.pixels.clone(),
                palettes: edit
                    .palettes
                    .iter()
                    .zip(found)
                    .map(|((_, c), p)| (p, c.clone()))
                    .collect(),
            };
            let made = patches(&theirs, &to, j, &edit, &*pairs(bridge, other)?)?;
            apply(&mut out, to.base, &made);
            edited.push((b, j));
        }
        writes.push(Write {
            m: other,
            old: theirs,
            new: out,
            edited,
        });
    }
    let mut out = bytes.clone();
    apply(&mut out, at.base, &patches(&bytes, &at, i, edit, &own)?);
    writes.insert(
        0,
        Write {
            m,
            new: out,
            old: bytes,
            edited: vec![(block, i)],
        },
    );
    Ok(writes)
}

/// Entries of its palette that nothing shows, for the colors a texture
/// shares with others, here and in the sets `copies`: (shared, free). With
/// its pixels moved there its colors change alone. Sizes and models stay.
/// `pixels` are those of an edit that is not saved yet.
pub fn own_colors(
    bridge: &Bridge,
    m: Member,
    block: usize,
    i: usize,
    copies: &[usize],
    pixels: Option<&[u16]>,
) -> Result<Vec<(usize, usize)>, Error> {
    let no = |s: String| Err(Error::Refused(s));
    let data = load(bridge, m, block, i)?;
    let name = &data.name;
    if matches!(data.format, Format::Direct | Format::Compressed) || data.palettes.is_empty() {
        return no(format!("{name} has no palette to divide."));
    }
    if data.palettes.len() > 1 {
        return no(format!(
            "The game draws {name} with {} palettes, and its pixels must fit all of them.",
            data.palettes.len()
        ));
    }
    let bytes = bridge.member(m)?;
    let at = place(&bytes, block)?;
    let p = data.palettes[0].index;
    // Entries other textures show, in any of the sets.
    let mut taken: BTreeSet<usize> = BTreeSet::new();
    let mut room = data.format.colors();
    let mut look_at = |to: &Place, bytes: &[u8], look: &Look, j: usize, p: usize| {
        let Some(start) = to.tex.palette_start(p) else {
            return;
        };
        let next = (0..to.tex.palettes.len())
            .filter_map(|q| to.tex.palette_start(q))
            .filter(|&s| s > start)
            .min()
            .unwrap_or(usize::MAX)
            .min(to.end(bytes) - to.base);
        room = room.min((next - start) / 2);
        for other in (0..to.tex.textures.len()).filter(|&o| o != j) {
            let shown = to.shown_colors(bytes, other, look);
            taken.extend(shown.range(start..).map(|c| (c - start) / 2));
        }
    };
    look_at(&at, &bytes, &look(bridge, m)?, i, p);
    for &index in copies.iter().filter(|&&index| index != m.index) {
        let other = Member { arc: m.arc, index };
        let theirs = bridge.member(other)?;
        for (b, j, q) in twins(&bytes, &at, i, &[p], &theirs)? {
            look_at(&place(&theirs, b)?, &theirs, &look(bridge, other)?, j, q[0]);
        }
    }
    let first = usize::from(data.color0 && alpha_bits(data.format).is_none());
    let used: BTreeSet<usize> = pixels
        .unwrap_or(&data.pixels)
        .iter()
        .map(|&v| index_of(data.format, v))
        .collect();
    let shared: Vec<usize> = used
        .iter()
        .copied()
        .filter(|u| *u >= first && taken.contains(u))
        .collect();
    if shared.is_empty() {
        return no(format!("{name} shares no color."));
    }
    if data.animated {
        return no(format!(
            "{name} is animated: its other pictures use the same palette entries."
        ));
    }
    if !data.same_pixels.is_empty() {
        return no(format!(
            "{name} shares its pixels with {}.",
            data.same_pixels.join(", ")
        ));
    }
    let free: Vec<usize> = (first..room)
        .filter(|u| !taken.contains(u) && !used.contains(u))
        .collect();
    if free.len() < shared.len() {
        return no(format!(
            "{name} shares {} of its colors. Its palette has only {} unused.",
            shared.len(),
            free.len()
        ));
    }
    Ok(shared.into_iter().zip(free).collect())
}

/// Textures of `theirs` with the name, size, format and pixels of texture
/// `i`, in a set whose palettes of the same names as `palettes` have the
/// same colors: (block, texture, those palettes).
fn twins(
    bytes: &[u8],
    at: &Place,
    i: usize,
    palettes: &[usize],
    theirs: &[u8],
) -> Result<Vec<(usize, usize, Vec<usize>)>, Error> {
    let t = &at.tex.textures[i];
    let texels = &bytes[at.texels(i)?];
    let top = at.used(bytes, i)?.last().copied().unwrap_or(0);
    let mut out = Vec::new();
    for b in 0..find_tex0(theirs).len() {
        let to = place(theirs, b)?;
        for (j, u) in to.tex.textures.iter().enumerate() {
            if u.name != t.name
                || (u.width, u.height, u.format, u.color0)
                    != (t.width, t.height, t.format, t.color0)
                || to.texels(j).map_or(true, |r| &theirs[r] != texels)
            {
                continue;
            }
            let found: Option<Vec<usize>> = palettes
                .iter()
                .map(|&p| {
                    let name = &at.tex.palettes.get(p)?.name;
                    let q = to.tex.palettes.iter().position(|x| &x.name == name)?;
                    let mine = at.palette(bytes, p, t.format, top).ok()?;
                    let its = to.palette(theirs, q, t.format, top).ok()?;
                    (bytes[mine] == theirs[its]).then_some(q)
                })
                .collect();
            if let Some(found) = found {
                out.push((b, j, found));
            }
        }
    }
    Ok(out)
}

/// The other members of the archive that hold the same texture (same name,
/// pixels and palette): a tree or a grass tile is stored again in every map
/// set that shows it, once per season.
pub fn copies(bridge: &Bridge, m: Member, block: usize, i: usize) -> Result<Vec<usize>, Error> {
    let bytes = bridge.member(m)?;
    let at = place(&bytes, block)?;
    at.texels(i)?;
    if at.tex.textures[i].format == Format::Compressed {
        return Ok(Vec::new());
    }
    let palette = first_palette(bridge, m, &at, i)?;
    let count = bridge.base_archive(m.arc)?.len();
    let mut out = Vec::new();
    for index in (0..count).filter(|&index| index != m.index) {
        let theirs = bridge.member(Member { arc: m.arc, index })?;
        if !twins(&bytes, &at, i, &palette, &theirs)?.is_empty() {
            out.push(index);
        }
    }
    Ok(out)
}

fn first_palette(bridge: &Bridge, m: Member, at: &Place, i: usize) -> Result<Vec<usize>, Error> {
    let mut list = palettes_of(&at.tex, i, &*pairs(bridge, m)?).0;
    list.truncate(1);
    Ok(list)
}

/// Gives a texture and its palettes the game's bytes back, also in the
/// members `copies` that hold the same texture ([`copies`]). Without
/// `shared`, colors another texture shows too stay as they are.
pub fn restore(
    bridge: &Bridge,
    m: Member,
    block: usize,
    i: usize,
    copies: &[usize],
    shared: bool,
) -> Result<(), Error> {
    write(bridge, plan_restore(bridge, m, block, i, copies, shared)?)
}

/// The other textures a [`restore`] of the shared colors would change.
pub fn restore_effects(
    bridge: &Bridge,
    m: Member,
    block: usize,
    i: usize,
    copies: &[usize],
) -> Result<Vec<Effect>, Error> {
    effects(bridge, &plan_restore(bridge, m, block, i, copies, true)?)
}

fn plan_restore(
    bridge: &Bridge,
    m: Member,
    block: usize,
    i: usize,
    copies: &[usize],
    shared: bool,
) -> Result<Vec<Write>, Error> {
    let bytes = bridge.member(m)?;
    let at = place(&bytes, block)?;
    at.texels(i)?;
    let palette = first_palette(bridge, m, &at, i)?;
    let mut writes = vec![Write {
        m,
        new: restored(bridge, m, bytes.clone(), block, i, shared)?,
        old: bytes.clone(),
        edited: vec![(block, i)],
    }];
    for &index in copies.iter().filter(|&&index| index != m.index) {
        let other = Member { arc: m.arc, index };
        let old = bridge.member(other)?;
        let (mut new, mut edited) = (old.clone(), Vec::new());
        for (b, j, _) in twins(&bytes, &at, i, &palette, &old)? {
            new = restored(bridge, other, new, b, j, shared)?;
            edited.push((b, j));
        }
        writes.push(Write {
            m: other,
            old,
            new,
            edited,
        });
    }
    Ok(writes)
}

/// The game's texture that texture `i` of `at` was: found by name, as a mesh
/// import adds textures to a set and moves the others.
fn game_twin<'a>(
    game: &'a [u8],
    at: &Place,
    block: usize,
    i: usize,
) -> Result<(Place<'a>, usize), Error> {
    let t = at
        .tex
        .textures
        .get(i)
        .ok_or_else(|| bad(format!("no texture {i}")))?;
    let own = || {
        Error::Refused(format!(
            "The game has no {} in this size and format.",
            t.name
        ))
    };
    let was = place(game, block).map_err(|_| own())?;
    let j = was
        .tex
        .textures
        .iter()
        .position(|u| {
            u.name == t.name
                && (u.width, u.height, u.format, u.color0)
                    == (t.width, t.height, t.format, t.color0)
        })
        .ok_or_else(own)?;
    if t.format == Format::Compressed {
        return Err(own());
    }
    Ok((was, j))
}

/// A member with one texture and its palettes as in the game.
fn restored(
    bridge: &Bridge,
    m: Member,
    mut bytes: Vec<u8>,
    block: usize,
    i: usize,
    shared: bool,
) -> Result<Vec<u8>, Error> {
    let game = bridge.game_member(m)?;
    let look = look(bridge, m)?;
    let mut patches = Vec::new();
    let at = place(&bytes, block)?;
    let (was, j) = game_twin(&game, &at, block, i)?;
    let format = at.tex.textures[i].format;
    patches.push((at.texels(i)?.start - at.base, game[was.texels(j)?].to_vec()));
    let others: BTreeSet<usize> = if shared {
        BTreeSet::new()
    } else {
        (0..at.tex.textures.len())
            .filter(|&o| o != i)
            .flat_map(|o| at.shown_colors(&bytes, o, &look))
            .collect()
    };
    let top = |p: &Place, b: &[u8], i: usize| Ok(p.used(b, i)?.last().copied().unwrap_or(0));
    let top: usize = top(&at, &bytes, i)?.max(top(&was, &game, j)?);
    for p in palettes_of(&at.tex, i, &look.pairs).0 {
        let name = &at.tex.palettes[p].name;
        let Some(q) = was.tex.palettes.iter().position(|x| &x.name == name) else {
            continue;
        };
        let (to, from) = (
            at.palette(&bytes, p, format, top)?,
            was.palette(&game, q, format, top)?,
        );
        for (c, old) in to.step_by(2).zip(game[from].as_chunks::<2>().0.iter()) {
            let c = c - at.base;
            if !others.contains(&c) {
                patches.push((c, old.to_vec()));
            }
        }
    }
    let base = at.base;
    apply(&mut bytes, base, &patches);
    Ok(bytes)
}

/// A texture that is not the same in two versions of a member.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Differing {
    pub block: usize,
    pub index: usize,
    pub name: String,
    pub what: &'static str,
}

/// The textures of `new` that are not in `old`, or whose pixels or colors
/// differ. Textures are the same by name.
pub fn differing(old: &[u8], new: &[u8]) -> Vec<Differing> {
    let none = Look {
        pairs: Arc::default(),
        moving: Arc::default(),
    };
    let mut out = Vec::new();
    for block in 0..find_tex0(new).len() {
        let Ok(at) = place(new, block) else { continue };
        let was = place(old, block).ok();
        for (index, t) in at.tex.textures.iter().enumerate() {
            let before = was.as_ref().and_then(|w| {
                let j = w.tex.textures.iter().position(|u| u.name == t.name)?;
                Some((w, j))
            });
            let what = match before {
                None => "added",
                Some((w, j)) => {
                    let texels =
                        |p: &Place, b: &[u8], i: usize| p.texels(i).ok().map(|r| b[r].to_vec());
                    let colors = |p: &Place, b: &[u8], i: usize| -> BTreeMap<usize, Vec<u8>> {
                        let first = p
                            .tex
                            .palette_start(palette_of(&p.tex, i, &none.pairs))
                            .unwrap_or(0);
                        p.shown_colors(b, i, &none)
                            .into_iter()
                            .map(|c| {
                                (
                                    c.wrapping_sub(first),
                                    b[p.base + c..p.base + c + 2].to_vec(),
                                )
                            })
                            .collect()
                    };
                    let pixels = texels(&at, new, index) != texels(w, old, j);
                    // Other pixels may show other entries: only those both
                    // show tell whether the palette changed.
                    let (now, before) = (colors(&at, new, index), colors(w, old, j));
                    let palette = now
                        .iter()
                        .any(|(k, c)| before.get(k).is_some_and(|b| b != c));
                    match (pixels, palette) {
                        (true, true) => "pixels and colors changed",
                        (true, false) => "pixels changed",
                        (false, true) => "colors changed",
                        _ => continue,
                    }
                }
            };
            out.push(Differing {
                block,
                index,
                name: t.name.clone(),
                what,
            });
        }
    }
    out
}

/// A PNG laid over a texture, not saved yet.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextureImport {
    pub pixels: Vec<u16>,
    pub colors: Vec<u32>,
    /// Pixels whose color is not in the palette and took the nearest one.
    pub nearest: usize,
    /// The PNG was a whole number of times larger and was scaled down.
    pub scaled: bool,
}

fn distance(a: u32, b: u32) -> i32 {
    (0..3)
        .map(|k| ((a >> (k * 8) & 255) as i32 - (b >> (k * 8) & 255) as i32).pow(2))
        .sum()
}

/// Turns a PNG into pixels of a texture. With `replace` the PNG's colors
/// fill the palette first, reduced to what fits.
pub fn import(
    bridge: &Bridge,
    m: Member,
    block: usize,
    i: usize,
    palette: usize,
    png: &[u8],
    replace: bool,
) -> Result<TextureImport, Error> {
    let data = load(bridge, m, block, i)?;
    let img = crate::import::decode_png(png)?;
    let (w, h) = (data.width, data.height);
    let k = img.width / w;
    if k == 0 || (img.width, img.height) != (w * k, h * k) {
        return Err(bad(format!(
            "the PNG is {}x{} pixels and the texture is {w}x{h}",
            img.width, img.height
        )));
    }
    let src: Vec<[u8; 4]> = (0..w * h)
        .map(|n| img.get(n % w * k + k / 2, n / w * k + k / 2))
        .collect();
    let snap = |p: &[u8; 4]| rgb(rgb_to_bgr555(p[0], p[1], p[2]));
    if matches!(data.format, Format::Direct | Format::Compressed) {
        // A clear pixel over a clear one keeps the color that is stored.
        let pixels = src
            .iter()
            .zip(&data.pixels)
            .map(|(p, &old)| match direct(p) {
                0 if old & 0x8000 == 0 => old,
                c => c,
            })
            .collect();
        return Ok(TextureImport {
            pixels,
            colors: Vec::new(),
            nearest: 0,
            scaled: k > 1,
        });
    }
    let alpha = alpha_bits(data.format);
    let clear = |p: &[u8; 4]| match alpha {
        Some((_, max)) => p[3] as u32 * max as u32 + 127 < 255,
        None => p[3] < 128,
    };
    // Index 0 stays the transparent color.
    let first = usize::from(data.color0 && alpha.is_none());
    if first == 0 && alpha.is_none() {
        let n = src.iter().filter(|p| clear(p)).count();
        if n > 0 {
            return Err(bad(format!(
                "{} has no transparent color, and {n} pixels of the PNG are transparent",
                data.name
            )));
        }
    }
    let mut colors = data
        .palettes
        .iter()
        .find(|p| p.index == palette)
        .ok_or_else(|| bad(format!("no palette {palette}")))?
        .colors
        .clone();
    if colors.len() <= first {
        return Err(bad("the palette has no color to draw with"));
    }
    let before = colors.clone();
    if replace {
        let mut hist: BTreeMap<u16, u32> = BTreeMap::new();
        for p in src.iter().filter(|p| !clear(p)) {
            *hist.entry(rgb_to_bgr555(p[0], p[1], p[2])).or_insert(0) += 1;
        }
        // Colors the palette already has keep their place.
        let have = colors[first..].iter().copied().collect::<BTreeSet<u32>>();
        if !hist.keys().all(|&c| have.contains(&rgb(c))) {
            let hist: Vec<(u16, u32)> = hist.into_iter().collect();
            let made = crate::import::quantize(&hist, colors.len() - first);
            for (slot, c) in colors[first..].iter_mut().zip(made) {
                *slot = rgb(c);
            }
        }
    }
    let mut nearest = 0;
    let pixels = src
        .iter()
        .zip(&data.pixels)
        .map(|(p, &old)| {
            let c = snap(p);
            let keep = index_of(data.format, old);
            if clear(p) {
                // The color under a clear pixel does not show: keep it.
                return if alpha.is_some() { keep as u16 } else { 0 };
            }
            let index = if keep >= first && before.get(keep) == Some(&c) && colors[keep] == c {
                keep
            } else {
                (first..colors.len())
                    .min_by_key(|&n| distance(colors[n], c))
                    .unwrap_or(first)
            };
            if colors[index] != c {
                nearest += 1;
            }
            match alpha {
                Some((shift, max)) => {
                    let a = (p[3] as u32 * max as u32 + 127) / 255;
                    index as u16 | (a as u16) << shift
                }
                None => index as u16,
            }
        })
        .collect();
    Ok(TextureImport {
        pixels,
        colors,
        nearest,
        scaled: k > 1,
    })
}
