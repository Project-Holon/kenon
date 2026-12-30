//! The places of the maps the ROM's battles stand on. eidos's own scene code
//! builds each (`core/scene`); here one becomes a file of the ROM
//! (`core/rom/realmap.c`).
//!
//! ```text
//! place    LZ77: the model (NSBMD), its size a multiple of 4, then the table
//! table    u16 pictures, colors, lights, sky colors, lists,
//!          weathers; u32 where the
//!          sky's palette goes (0: no sky)
//!          u8[4][48] the light by season and half hour
//!          lights x { u8 clear r, g, b, fog low, clouds r, g, b, fog high }
//!          pictures x { u32 where it goes, size, u32[4] where it is in the
//!          store, by season }
//!          sky colors x { u8 r, g, b, a }: the clouds, over the clear color
//!          lists x { u32 at, size }: the display lists whose colors are
//!          numbers
//!          colors x lights x u16 (BGR555)
//!          the ground under the two sides: u16 color of its light x 2, then
//!          4 seasons x 2 { u8 tones[3][3], 0[3]; u32 where it goes on }
//!          weathers x { u8 the weather, shift; u16 offset; u8 density[32]: its
//!          fog; u8[4][48] its light by season and half hour }
//! store    the texels and palettes of every place, each one once
//! ```

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use super::*;
use crate::g3d::Format;
use crate::meshimport::{self, Mesh, MeshMaterial, Options};
use crate::nclr::{bgr555_to_rgba, rgb_to_bgr555};
use crate::nsbmd::Triangle;
use crate::nsbmd_write::{self as writer, TexOut};

/// Behind everything, for where no camera of the scene looks at the map.
const SKY: f32 = 160.0;
/// The longest side of a texture.
const SIDE: usize = 256;
/// The most texture memory a place takes: what the game's own heaviest scenery
/// and platforms take together, so the moves' effects keep their room.
const TEXELS: usize = 60 << 10;

/// Texels and palettes, each one once.
#[derive(Default)]
pub struct Store {
    pub data: Vec<u8>,
    known: HashMap<Vec<u8>, u32>,
}

impl Store {
    pub fn put(&mut self, bytes: &[u8]) -> u32 {
        if let Some(&at) = self.known.get(bytes) {
            return at;
        }
        let at = self.data.len() as u32;
        self.data.extend(bytes);
        self.data.resize(self.data.len().next_multiple_of(4), 0);
        self.known.insert(bytes.to_vec(), at);
        at
    }
}

struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], Error> {
        let (a, b) = self
            .0
            .split_at_checked(n)
            .ok_or_else(|| Error::Format("battle scene".into()))?;
        self.0 = b;
        Ok(a)
    }

    fn word(&mut self) -> Result<u32, Error> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
}

/// A picture over the year, and how it goes on past its edges.
#[derive(PartialEq, Eq, Hash, Clone)]
struct Picture {
    size: [usize; 2],
    edge: [bool; 4],
    year: [Vec<u8>; 4],
}

/// `struct Haze` in core/rom/realmap.c.
const HAZE: usize = 228;

/// What the byte of a triangle's visible sides holds besides
/// (core/scene/scene.c): the game leaves its piece out while the camera's
/// clearance takes it, and it is the first of its piece.
const PIECE: u8 = 128;
const PIECE_FIRST: u8 = 64;

/// A placed scene as a file of the ROM, not packed yet. `data` is what
/// `core/scene` writes.
pub fn place(data: &[u8], store: &mut Store) -> Result<Vec<u8>, Error> {
    let mut b = Bytes(data);
    if b.take(4)? != b"KBS8" {
        return Err(Error::Format("battle scene".into()));
    }
    let sky = b.word()?;
    b.take(8)?;
    // The maps repeat a texture under several names: one is enough.
    let (mut pictures, mut same): (Vec<Picture>, Vec<usize>) = Default::default();
    let mut first: HashMap<Picture, usize> = HashMap::new();
    // The most screen pixels a texel of each covers.
    let mut shows: Vec<f32> = Vec::new();
    let count = b.word()?;
    let mut sky_picture = None;
    for i in 0..count {
        let size = [b.word()? as usize, b.word()? as usize];
        let edge: [bool; 4] = std::array::from_fn(|k| b.0.get(k).is_some_and(|&x| x != 0));
        b.take(4)?;
        let most = f32::from_bits(b.word()?);
        let of = b.take(4)?;
        let n = size[0] * size[1] * 4;
        let images = (0..=of.iter().copied().max().unwrap_or(0))
            .map(|_| b.take(n))
            .collect::<Result<Vec<_>, _>>()?;
        let p = Picture {
            size,
            edge,
            year: std::array::from_fn(|s| images[of[s] as usize].to_vec()),
        };
        if i == sky {
            sky_picture = Some(pictures.len());
            same.push(pictures.len());
            pictures.push(p);
            shows.push(f32::INFINITY);
            continue;
        }
        let at = *first.entry(p).or_insert_with_key(|p| {
            pictures.push(p.clone());
            shows.push(0.0);
            pictures.len() - 1
        });
        shows[at] = shows[at].max(most);
        same.push(at);
    }
    let moves = moves(&mut b, &same)?;
    let count = b.word()? as usize;
    let mut data = b.take(count * 80)?.to_vec();
    // Two that move alike are one.
    let one: Vec<u8> = (0..moves.len())
        .map(|i| (0..i).find(|&k| moves[k] == moves[i]).unwrap_or(i) as u8 + 1)
        .collect();
    let sides: Vec<u8> = data
        .as_chunks_mut::<80>()
        .0
        .iter_mut()
        .map(|t| {
            let side = t[5] & !3;
            t[5] &= 3;
            side
        })
        .collect();
    // A surface whose picture changes has one of its own.
    let mut swaps: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for t in data.as_chunks_mut::<80>().0 {
        t[6] = (t[6] as usize).checked_sub(1).map_or(0, |m| one[m]);
        let m = t[6] as usize;
        let Some(&p) = same.get(rd(t, 0)) else {
            continue;
        };
        if m == 0 || moves.get(m - 1).is_none_or(|m| m.pictures.is_empty()) {
            continue;
        }
        let own = *swaps.entry((m - 1, p)).or_insert_with(|| {
            pictures.push(pictures[p].clone());
            shows.push(shows[p]);
            same.push(pictures.len() - 1);
            same.len() - 1
        });
        t[..4].copy_from_slice(&(own as u32).to_le_bytes());
    }
    let swaps: BTreeMap<usize, usize> = swaps.into_iter().map(|((m, _), i)| (same[i], m)).collect();
    let data = &data[..];
    let on = sheets(data, &same, &mut pictures, sky_picture);
    shows.resize(pictures.len(), 0.0);
    for (&p, part) in &on {
        shows[part.sheet] = shows[part.sheet].max(shows[p]);
    }
    let used: BTreeSet<usize> = data
        .as_chunks::<80>()
        .0
        .iter()
        .filter_map(|t| same.get(rd(t, 0)))
        .map(|p| on.get(p).map_or(*p, |part| part.sheet))
        .collect();
    let half = halves(&pictures, &used, &shows);
    let mut tris = Bytes(data);
    let lights = b.word()? as usize;
    let when = b.take(4 * 48)?;
    let (clear, clouds) = (b.take(lights * 3)?, b.take(lights * 3)?);
    let fogs = b.take(lights * 3)?;
    let lit = [b.word()?, b.word()?];
    let tones = b.take(4 * 2 * 16)?;
    let hazes = b.word()? as usize;
    let hazes = b.take(hazes * HAZE)?;
    let colors = b.word()? as usize;
    let rows = b.take(colors * lights * 3)?;
    let number = |n: u32| std::array::from_fn(|k| (n >> (5 * k) & 31) as f32 / 31.0);
    if colors >= 0x7FFF {
        return Err(Error::Refused("The place has too many colors.".into()));
    }

    let mut mesh = Mesh::default();
    let mut known: HashMap<(Option<usize>, [u8; 4]), usize> = HashMap::new();
    // The picture of each material.
    let mut shown = Vec::new();
    let mut slides: HashMap<String, usize> = HashMap::new();
    // The pieces to leave out, behind the other triangles of their material.
    let mut pieces: BTreeMap<usize, Vec<Vec<Triangle>>> = BTreeMap::new();
    for &side in &sides {
        let tex = tris.word()? as usize;
        let look = tris.take(4)?;
        let (mut picture, alpha, cull) = (same.get(tex).copied(), look[0] & 31, look[1]);
        let deep = look[0] >> 5;
        let part = picture.and_then(|p| on.get(&p).copied());
        if let Some(part) = part {
            picture = Some(part.sheet);
        }
        let slide = (look[2] as usize)
            .checked_sub(1)
            .filter(|&m| moves.get(m).is_some_and(|m| !m.slide.is_empty()));
        let key = (picture, [alpha, cull, look[2], deep]);
        let material = *known.entry(key).or_insert_with(|| {
            if let Some(m) = slide {
                slides.insert(layer(mesh.materials.len(), deep), m);
            }
            let p = picture.map(|p| &pictures[p]);
            let edge = p.map_or([false; 4], |p| p.edge);
            mesh.materials.push(MeshMaterial {
                name: layer(mesh.materials.len(), deep),
                image: p.map(|p| flat(p, picture.unwrap_or(0), half[picture.unwrap_or(0)])),
                color: [1.0; 3],
                alpha: alpha as f32 / 31.0,
                both_sides: cull == 0,
                repeat: [edge[0], edge[1]],
                flip: [edge[2], edge[3]],
                notes: Vec::new(),
            });
            mesh.parts.push((mesh.materials.len() - 1, Vec::new()));
            shown.push(picture);
            mesh.materials.len() - 1
        });
        let size = picture.map_or([8.0; 2], |p| pictures[p].size.map(|n| n as f32));
        let mut v = [writer::vertex([0.0; 3], [0.0; 2], [0.0; 3]); 3];
        for v in &mut v {
            let mut n = [0.0f32; 5];
            for n in &mut n {
                *n = f32::from_bits(tris.word()?);
            }
            if let Some(part) = part {
                for (k, n) in n[3..].iter_mut().enumerate() {
                    // A sixteenth of a texel in, or the one beside it shows.
                    *n = n.clamp(0.0625, part.size[k] as f32 - 0.0625) + part.at[k] as f32;
                }
            }
            let color = tris.word()?;
            *v = writer::vertex(
                [n[0], n[1], n[2]],
                [n[3] / size[0], n[4] / size[1]],
                number(color),
            );
        }
        // The writer knows front faces only.
        if cull == 2 {
            v.swap(1, 2);
        }
        if side & PIECE == 0 {
            mesh.parts[material].1.push(v);
            continue;
        }
        let all = pieces.entry(material).or_default();
        match all.last_mut() {
            Some(one) if side & PIECE_FIRST == 0 => one.push(v),
            _ => all.push(vec![v]),
        }
    }
    for (material, all) in &pieces {
        mesh.parts[*material].1.extend(all.iter().flatten());
    }
    // The clear color is one more.
    add_sky(&mut mesh, number(colors as u32));

    let opt = Options {
        scale: 1.0 / TILE,
        max_texture: SIDE,
        colors: 256,
        both_sides: false,
        keep: false,
        quads: true,
        // No camera sees all of it: the scene's maker counts what each holds.
        most: usize::MAX,
    };
    let mut c = meshimport::convert(&mesh, &opt, "k");
    if let Some(p) = c.problems.first() {
        return Err(Error::Refused(p.clone()));
    }
    // (a triangle without an area is left out: no piece has one)
    for s in &mut c.shapes {
        let Some(all) = pieces.get(&s.material) else {
            continue;
        };
        s.pieces = all.iter().map(Vec::len).collect();
        let last = s.triangles.iter().rev();
        if !last
            .zip(all.iter().flatten().rev())
            .all(|(a, b)| (0..3).all(|k| (0..3).all(|i| (a[k].pos[i] - b[k].pos[i]).abs() < 0.01)))
        {
            return Err(Error::Format("battle scene's pieces".into()));
        }
    }
    // A layer drawn deeper has a list of its own, and the material of the
    // others that look like it.
    let mut like: BTreeMap<_, usize> = BTreeMap::new();
    let mut mats: Vec<writer::MatOut> = Vec::new();
    for s in &mut c.shapes {
        let m = &c.mats[s.material];
        s.deep = m
            .name
            .split_once('d')
            .map_or(0, |(_, n)| n.parse().unwrap_or(0));
        let look = (
            m.texture.clone(),
            m.alpha,
            m.cull as u8,
            m.repeat,
            m.flip,
            slides.get(&m.name),
            m.name == "sky",
        );
        s.material = *like.entry(look).or_insert_with(|| {
            mats.push(m.clone());
            mats.len() - 1
        });
    }
    c.mats = mats;
    let mut set = writer::TexSet::empty();
    let mut years = Vec::new();
    let mut sky_colors = Vec::new();
    let mut films = Vec::new();
    for t in &c.textures {
        // The flat pictures' one color says which it is.
        let of = t.colors[t.pixels[0] as usize] as usize;
        let p = &pictures[of];
        let year = if Some(of) == sky_picture {
            let (year, colors) = clouds_of(p, &t.name);
            sky_colors = colors;
            year
        } else if let Some(&m) = swaps.get(&of) {
            let (year, more) = swapped(p, &moves[m], &pictures, t);
            films.push((t.name.clone(), m, more));
            year
        } else {
            over_the_year(p, t)
        };
        set.add(&year[0]).map_err(Error::Refused)?;
        years.push((year, Some(of) == sky_picture));
    }
    // The sky has the fog's color already in a weather, and none on a clear day.
    let mut mats = c.mats;
    for m in &mut mats {
        let clouds = |t: &TexOut| m.texture.as_ref().is_some_and(|x| x.0 == t.name);
        let sky = years.iter().any(|(year, sky)| *sky && clouds(&year[0]));
        m.fog = !sky && m.name != "sky";
        m.slides = slides.contains_key(&m.name);
    }
    let mut model = writer::write("field", &mats, &c.shapes, Some(&set)).map_err(Error::Refused)?;
    model.resize(model.len().next_multiple_of(4), 0);

    // The texels and palettes come out of the model into the store.
    let block = |magic: &[u8; 4]| {
        let n = u16::from_le_bytes([model[14], model[15]]) as usize;
        (0..n)
            .map(|i| rd(&model, 16 + i * 4))
            .find(|&at| &model[at..at + 4] == magic)
            .ok_or_else(|| Error::Format("battle scene".into()))
    };
    let (mdl, tex) = (block(b"MDL0")?, block(b"TEX0")?);
    let lists = lists(&model[mdl..], mdl);
    let (mut texels, mut palettes) = (tex + rd(&model, tex + 0x14), tex + rd(&model, tex + 0x38));
    let (first_texel, first_color) = (texels, palettes);
    let mut fills = Vec::new();
    let mut sky_at = 0;
    let mut texture_at = Vec::new();
    for (year, is_sky) in &years {
        texels = first_texel + (texels - first_texel).next_multiple_of(8);
        palettes = first_color + (palettes - first_color).next_multiple_of(16);
        texture_at.push(texels);
        let bytes = year[0].texels();
        let size = bytes.len();
        let from: Vec<u32> = year.iter().map(|t| store.put(&t.texels())).collect();
        debug_assert_eq!(&model[texels..texels + size], &bytes[..]);
        fills.push((texels, size, from));
        texels += size;
        let size = year[0].colors.len() * 2;
        if *is_sky {
            sky_at = palettes;
        } else {
            let from = year
                .iter()
                .map(|t| {
                    let b: Vec<u8> = t.colors.iter().flat_map(|c| c.to_le_bytes()).collect();
                    store.put(&b)
                })
                .collect();
            fills.push((palettes, size, from));
        }
        palettes += size;
    }
    let end = model.len();
    model[first_texel..end].fill(0);

    // The pieces the game leaves out (core/rom/realmap.c, struct Side): where
    // each one's polygon settings are, its middle and its face's direction.
    let mut out_of: Vec<u8> = Vec::new();
    for (s, &(list, size)) in c.shapes.iter().zip(&lists) {
        let words = settings(&model[list..list + size]);
        let mut rest = &s.triangles[s.triangles.len() - s.pieces.iter().sum::<usize>()..];
        for (&n, at) in s.pieces.iter().zip(words) {
            let (piece, more) = rest.split_at(n);
            rest = more;
            out_of.extend(((list + at) as u32).to_le_bytes());
            out_of.extend(side(piece));
        }
    }

    // What moves (core/rom/realmap.c, struct Move): the surfaces that slide,
    // then the pictures others take the place of, kept behind the model.
    let mut records: Vec<[u32; 6]> = Vec::new();
    let mut steps: Vec<u8> = Vec::new();
    for (s, &(list, _)) in c.shapes.iter().zip(&lists) {
        let m = &mats[s.material];
        let (Some(&k), Some(t)) = (slides.get(&m.name), &m.texture) else {
            continue;
        };
        let by = moves[k].slide.iter().flat_map(|by| {
            let on = |k: usize, size: usize| {
                let n = if m.repeat[k] {
                    by[k].rem_euclid(2.0)
                } else {
                    by[k]
                };
                ((n * size as f32 * 64.0).round() as i32 as i16).to_le_bytes()
            };
            [on(0, t.2), on(1, t.3)].concat()
        });
        let at = steps.len() / 4;
        steps.extend(by);
        let n = moves[k].slide.len();
        records.push([(list + 8) as u32, (at << 16 | n) as u32, 0, 0, 0, 0]);
    }
    let spots = model.len();
    for (name, k, more) in &films {
        let Some(at) = years.iter().position(|y| y.0[0].name == *name) else {
            continue;
        };
        let vram = texture_at[at] - first_texel;
        let spot = model.len() - spots;
        let size = more[0][0].texels().len();
        for picture in more {
            fills.push((
                model.len(),
                size,
                picture.iter().map(|t| store.put(&t.texels())).collect(),
            ));
            model.resize(model.len() + size, 0);
        }
        let at = steps.len();
        steps.extend(&moves[*k].order);
        steps.resize(steps.len().next_multiple_of(4), 0);
        let n = moves[*k].order.len();
        records.push([
            0,
            0,
            (moves[*k].rate << 16 | n) as u32,
            vram as u32,
            (at << 16 | size) as u32,
            spot as u32,
        ]);
    }
    let kept = model.len() - spots;
    let size = model.len() as u32;
    model[8..12].copy_from_slice(&size.to_le_bytes());
    let mut out = model;
    let put16 = |b: &mut Vec<u8>, n: usize| b.extend((n as u16).to_le_bytes());
    for n in [
        fills.len(),
        colors + 1,
        lights,
        sky_colors.len(),
        lists.len(),
        hazes.len() / HAZE,
    ] {
        put16(&mut out, n);
    }
    out.extend((sky_at as u32).to_le_bytes());
    for n in [
        records.len(),
        steps.len(),
        spots,
        kept,
        tex,
        out_of.len() / 16,
    ] {
        out.extend((n as u32).to_le_bytes());
    }
    out.extend(when);
    for ((a, b), f) in clear.chunks(3).zip(clouds.chunks(3)).zip(fogs.chunks(3)) {
        let fog = rgb_to_bgr555(f[0], f[1], f[2]).to_le_bytes();
        out.extend([a[0], a[1], a[2], fog[0], b[0], b[1], b[2], fog[1]]);
    }
    for (at, size, from) in fills {
        for n in [at as u32, size as u32].into_iter().chain(from) {
            out.extend(n.to_le_bytes());
        }
    }
    out.extend(sky_colors.as_flattened());
    for (at, size) in lists {
        out.extend((at as u32).to_le_bytes());
        out.extend((size as u32).to_le_bytes());
    }
    for c in rows.chunks(3).chain(clear.chunks(3)) {
        out.extend(rgb_to_bgr555(c[0], c[1], c[2]).to_le_bytes());
    }
    // The ground under the two sides (core/rom/realmap.c, struct Shore).
    out.resize(out.len().next_multiple_of(4), 0);
    for n in lit {
        put16(&mut out, n as usize);
    }
    out.extend(tones);
    // The weathers there (struct Haze).
    out.extend(hazes);
    for n in records.as_flattened() {
        out.extend(n.to_le_bytes());
    }
    out.extend(steps);
    out.extend(out_of);
    Ok(out)
}

/// The name of a material whose triangles are drawn `deep` layers deeper.
fn layer(number: usize, deep: u8) -> String {
    match deep {
        0 => format!("m{number}"),
        _ => format!("m{number}d{deep}"),
    }
}

/// Where a display list sets the polygon settings.
fn settings(list: &[u8]) -> Vec<usize> {
    let (mut at, mut out) = (0, Vec::new());
    while at < list.len() {
        let commands = [list[at], list[at + 1], list[at + 2], list[at + 3]];
        at += 4;
        for command in commands {
            if command == 0x29 {
                out.push(at);
            }
            at += 4 * match command {
                0x10 | 0x20..=0x22 | 0x29 | 0x40 => 1,
                0x23 => 2,
                0x12 => 1,
                0x18 => 16,
                0x17 => 12,
                _ => 0,
            };
        }
    }
    out
}

/// A piece's middle (64 to a unit) and direction (127 long), and whether it
/// lies level.
fn side(piece: &[Triangle]) -> [u8; 12] {
    let (mut middle, mut n, mut area) = ([0.0f32; 3], [0.0f32; 3], 0.0f32);
    for t in piece {
        let e = |a: usize| -> [f32; 3] { std::array::from_fn(|i| t[a].pos[i] - t[0].pos[i]) };
        let (a, b) = (e(1), e(2));
        let c = [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ];
        let l = c.iter().map(|x| x * x).sum::<f32>().sqrt();
        area += l;
        for k in 0..3 {
            n[k] += c[k];
            middle[k] += l * (t[0].pos[k] + t[1].pos[k] + t[2].pos[k]) / 3.0;
        }
    }
    let l = n.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-9);
    let mut out = [0; 12];
    for k in 0..3 {
        let m = (middle[k] / area.max(1e-9) * 64.0).round() as i16;
        out[k * 2..k * 2 + 2].copy_from_slice(&m.to_le_bytes());
        out[6 + k] = (n[k] / l * 127.0).round() as i8 as u8;
    }
    out[9] = ((n[1] / l).abs() >= 0.7) as u8;
    out
}

/// Points an unpacked place at its pictures in another store, which gets those
/// it lacks.
pub fn move_pictures(place: &mut [u8], from: &[u8], to: &mut Store) {
    let table = rd(place, 8).next_multiple_of(4);
    let half = |at: usize| u16::from_le_bytes([place[at], place[at + 1]]) as usize;
    let (pictures, lights) = (half(table), half(table + 4));
    let first = table + 40 + 4 * 48 + lights * 8;
    for picture in place[first..first + pictures * 24].as_chunks_mut::<24>().0 {
        let size = rd(picture, 4);
        for season in 0..4 {
            let at = 8 + season * 4;
            let was = rd(picture, at);
            let now = to.put(&from[was..was + size]);
            picture[at..at + 4].copy_from_slice(&now.to_le_bytes());
        }
    }
}

/// The materials the DS can hold in a model, less the clear color's.
const MATERIALS: usize = 63;

/// Where a small picture is on a sheet.
#[derive(Clone, Copy)]
struct Part {
    sheet: usize,
    at: [usize; 2],
    size: [usize; 2],
}

/// Pictures that can share a sheet: their texels, size and looks.
type Group = (usize, [usize; 2], BTreeSet<[u8; 2]>);

/// Puts small pictures of one size together on sheets when a place has more
/// materials than the DS holds. Only pictures no triangle repeats, and no more
/// colors on a sheet than its palette holds, so nothing looks different.
fn sheets(
    tris: &[u8],
    same: &[usize],
    pictures: &mut Vec<Picture>,
    sky: Option<usize>,
) -> HashMap<usize, Part> {
    let mut out = HashMap::new();
    let mut looks: BTreeMap<usize, BTreeSet<[u8; 2]>> = BTreeMap::new();
    let mut repeats = HashSet::new();
    let mut moving = HashSet::new();
    let mut plain = BTreeSet::new();
    let mut all = BTreeSet::new();
    for t in tris.as_chunks::<80>().0 {
        let Some(&p) = same.get(rd(t, 0)) else {
            plain.insert([t[4], t[5]]);
            continue;
        };
        looks.entry(p).or_default().insert([t[4], t[5]]);
        all.insert((p, t[4], t[5], t[6]));
        if t[6] != 0 {
            moving.insert(p);
        }
        for v in t[8..].as_chunks::<24>().0 {
            for k in 0..2 {
                let n = f32::from_bits(rd(v, 12 + k * 4) as u32);
                if !(-0.01..=pictures[p].size[k] as f32 + 0.01).contains(&n) {
                    repeats.insert(p);
                }
            }
        }
    }
    let mut materials = plain.len() + all.len();
    // The smallest first: they are the most, and cost the least.
    let mut groups: BTreeMap<Group, Vec<usize>> = BTreeMap::new();
    for (p, look) in looks {
        let size = pictures[p].size;
        if Some(p) != sky
            && !repeats.contains(&p)
            && !moving.contains(&p)
            && size[0].max(size[1]) * 4 <= SIDE
        {
            groups
                .entry((size[0] * size[1], size, look))
                .or_default()
                .push(p);
        }
    }
    let colors_of = |p: &Picture| -> [HashSet<[u8; 4]>; 4] {
        std::array::from_fn(|s| {
            p.year[s]
                .as_chunks::<4>()
                .0
                .iter()
                .map(|c| {
                    if c[3] < 128 {
                        [0; 4]
                    } else {
                        [c[0], c[1], c[2], 255]
                    }
                })
                .collect()
        })
    };
    for ((_, size, look), group) in groups {
        let mut left = &group[..];
        while materials > MATERIALS && left.len() > 1 {
            // As many as the palette holds, on a sheet of 2, 4, 8 or 16.
            let mut colors: [HashSet<[u8; 4]>; 4] = Default::default();
            let fit = left
                .iter()
                .take(16)
                .take_while(|&&p| {
                    for (all, new) in colors.iter_mut().zip(colors_of(&pictures[p])) {
                        all.extend(new);
                    }
                    colors.iter().all(|c| c.len() <= 255)
                })
                .count();
            if fit < 2 {
                left = &left[1..];
                continue;
            }
            let (now, rest) = left.split_at(fit);
            left = rest;
            let (wide, high) = match fit {
                2 => (2, 1),
                3..=4 => (2, 2),
                5..=8 => (4, 2),
                _ => (4, 4),
            };
            let whole = [size[0] * wide, size[1] * high];
            let mut sheet = Picture {
                size: whole,
                edge: [false; 4],
                year: std::array::from_fn(|_| vec![0; whole[0] * whole[1] * 4]),
            };
            for (i, &p) in now.iter().enumerate() {
                let at = [i % wide * size[0], i / wide * size[1]];
                for (to, from) in sheet.year.iter_mut().zip(&pictures[p].year) {
                    for (y, row) in from.chunks_exact(size[0] * 4).enumerate() {
                        let x = ((at[1] + y) * whole[0] + at[0]) * 4;
                        to[x..x + row.len()].copy_from_slice(row);
                    }
                }
                let sheet = pictures.len();
                out.insert(p, Part { sheet, at, size });
            }
            pictures.push(sheet);
            materials -= (fit - 1) * look.len();
        }
    }
    out
}

fn rd(b: &[u8], at: usize) -> usize {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]) as usize
}

/// The colors a picture gets: 16 when no season has more.
fn colors_of(p: &Picture) -> usize {
    let few = p.year.iter().all(|y| {
        let mut all = HashSet::new();
        y.as_chunks::<4>().0.iter().all(|c| {
            all.insert((c[3] >= 128).then(|| rgb_to_bgr555(c[0], c[1], c[2])));
            all.len() <= 16
        })
    });
    if few {
        16
    } else {
        256
    }
}

/// How often each picture is halved for a place to stay in its texture memory:
/// the one whose texels look smallest first.
fn halves(pictures: &[Picture], used: &BTreeSet<usize>, shows: &[f32]) -> Vec<u32> {
    let mut half = vec![0u32; pictures.len()];
    let bytes: Vec<usize> = pictures
        .iter()
        .map(|p| p.size[0] * p.size[1] / if colors_of(p) == 16 { 2 } else { 1 })
        .collect();
    let mut all: usize = used.iter().map(|&p| bytes[p]).sum();
    while all > TEXELS {
        let look = |p: usize| shows[p] * (1 << half[p]) as f32;
        let can = |p: &usize| pictures[*p].size.iter().all(|n| n >> half[*p] >= 16);
        let Some(p) = used
            .iter()
            .copied()
            .filter(|p| can(p) && shows[*p].is_finite())
            .min_by(|&a, &b| look(a).total_cmp(&look(b)))
        else {
            break;
        };
        let was = bytes[p] >> (2 * half[p]);
        half[p] += 1;
        all -= was - was / 4;
    }
    half
}

/// Stands for a picture while the mesh is converted: its size, and its number
/// as the one color, so no two are taken for one.
fn flat(p: &Picture, number: usize, half: u32) -> Rgba {
    let c = bgr555_to_rgba(number as u16);
    let mut out = Rgba::new(p.size[0] >> half, p.size[1] >> half);
    for px in out.pixels.chunks_mut(4) {
        px.copy_from_slice(&[c[0], c[1], c[2], 255]);
    }
    out
}

/// A picture in the four seasons, all in one format.
fn over_the_year(p: &Picture, like: &TexOut) -> [TexOut; 4] {
    let colors = colors_of(p);
    let mut year: [TexOut; 4] = std::array::from_fn(|s| {
        let img = Rgba {
            width: p.size[0],
            height: p.size[1],
            pixels: p.year[s].clone(),
        };
        let small = meshimport::resize(&img, like.width, like.height);
        meshimport::texture(&small, like.name.clone(), colors).0
    });
    if year.iter().any(|t| t.color0) {
        for t in year.iter_mut().filter(|t| !t.color0) {
            let used = t.pixels.iter().copied().max().unwrap_or(0);
            if used == 255 {
                // No room for the clear color: the last two are one.
                t.pixels.iter_mut().for_each(|p| *p = (*p).min(254));
            }
            t.pixels.iter_mut().for_each(|p| *p += 1);
            t.colors.insert(0, 0);
            t.colors.pop();
            if used == 15 && t.format == Format::Pal16 {
                t.format = Format::Pal256;
                // The color that fell out.
                t.colors.push(t.colors[15]);
            }
            t.color0 = true;
        }
    }
    if year.iter().any(|t| t.format == Format::Pal256) {
        for t in &mut year {
            t.format = Format::Pal256;
            t.colors.resize(256, 0);
        }
    }
    year
}

/// What moves on a surface: how far the picture is at each step, in widths and
/// heights, and the pictures that take its place.
#[derive(PartialEq)]
struct Moving {
    slide: Vec<[f32; 2]>,
    /// The first is the surface's own.
    pictures: Vec<usize>,
    order: Vec<u8>,
    rate: usize,
}

fn moves(b: &mut Bytes, same: &[usize]) -> Result<Vec<Moving>, Error> {
    let count = b.word()?;
    (0..count)
        .map(|_| {
            let (steps, frames, rate) = (b.word()?, b.word()?, b.word()? as usize);
            let slide = (0..steps)
                .map(|_| Ok([f32::from_bits(b.word()?), f32::from_bits(b.word()?)]))
                .collect::<Result<_, Error>>()?;
            let mut pictures = Vec::new();
            let mut order = Vec::new();
            for _ in 0..frames {
                let p = same.get(b.word()? as usize).copied().unwrap_or(0);
                let at = pictures.iter().position(|&o| o == p).unwrap_or_else(|| {
                    pictures.push(p);
                    pictures.len() - 1
                });
                order.push(at as u8);
            }
            Ok(Moving {
                slide,
                pictures,
                order,
                rate,
            })
        })
        .collect()
}

/// The pictures of a surface that changes them, in one format with one
/// palette: what it starts with, and each of them.
fn swapped(
    p: &Picture,
    m: &Moving,
    pictures: &[Picture],
    like: &TexOut,
) -> ([TexOut; 4], Vec<[TexOut; 4]>) {
    let all: Vec<&Picture> = std::iter::once(p)
        .chain(m.pictures.iter().map(|&i| &pictures[i]))
        .collect();
    let long = Picture {
        size: [p.size[0], p.size[1] * all.len()],
        edge: p.edge,
        year: std::array::from_fn(|s| {
            let sized = all.iter().map(|q| {
                let img = Rgba {
                    width: q.size[0],
                    height: q.size[1],
                    pixels: q.year[s].clone(),
                };
                meshimport::resize(&img, p.size[0], p.size[1]).pixels
            });
            sized.collect::<Vec<_>>().concat()
        }),
    };
    let mut tall = like.clone();
    tall.height *= all.len();
    let year = over_the_year(&long, &tall);
    let size = like.width * like.height;
    let mut parts = (0..all.len()).map(|i| {
        year.clone().map(|mut t| {
            t.height = like.height;
            t.pixels = t.pixels[i * size..(i + 1) * size].to_vec();
            t
        })
    });
    let first = parts.next().unwrap_or_else(|| year.clone());
    (first, parts.collect())
}

/// The clouds: few colors with their opacity, which the ROM puts over the
/// clear color of the hour.
fn clouds_of(p: &Picture, name: &str) -> ([TexOut; 4], Vec<[u8; 4]>) {
    let mut out: Vec<[u8; 4]> = Vec::new();
    let step = |p: &[u8]| {
        // Steps the DS's colors can show.
        let k = (p[3] as u32 * 15 + 127) / 255 * 17;
        if k == 0 {
            [0; 4]
        } else {
            [p[0] & 0xF8, p[1] & 0xF8, p[2] & 0xF8, k as u8]
        }
    };
    let mut pixels: Vec<u8> = Vec::new();
    for px in p.year[0].chunks(4) {
        let c = step(px);
        let far = |o: &[u8; 4]| -> i32 {
            (0..4)
                .map(|k| (o[k] as i32 - c[k] as i32).pow(2) * if k == 3 { 4 } else { 1 })
                .sum()
        };
        let i = match out.iter().position(|o| *o == c) {
            Some(i) => i,
            None if out.len() < 256 => {
                out.push(c);
                out.len() - 1
            }
            None => (0..out.len()).min_by_key(|&i| far(&out[i])).unwrap_or(0),
        };
        pixels.push(i as u8);
    }
    let size = if out.len() > 16 { 256 } else { 16 };
    out.resize(size, [0; 4]);
    let t = TexOut {
        name: name.into(),
        palette: format!("{name}_pl"),
        width: p.size[0],
        height: p.size[1],
        format: if size > 16 {
            Format::Pal256
        } else {
            Format::Pal16
        },
        color0: false,
        pixels,
        colors: vec![0; size],
    };
    (std::array::from_fn(|_| t.clone()), out)
}

/// The display lists of a model block, from the file's start.
fn lists(mdl: &[u8], base: usize) -> Vec<(usize, usize)> {
    let Some((_, models, _)) = writer::read_dictionary(mdl, 8) else {
        return Vec::new();
    };
    let model = rd(&models[0], 0);
    let shapes = model + rd(mdl, model + 12);
    let Some((_, records, _)) = writer::read_dictionary(mdl, shapes) else {
        return Vec::new();
    };
    records
        .iter()
        .map(|r| {
            let head = shapes + rd(r, 0);
            (base + head + rd(mdl, head + 8), rd(mdl, head + 12))
        })
        .collect()
}

/// LZ77 as the DS's own function reads it (`MI_UncompressLZ8`).
pub fn pack(data: &[u8]) -> Vec<u8> {
    const TRIES: usize = 48;
    let mut out = ((data.len() as u32) << 8 | 0x10).to_le_bytes().to_vec();
    let mut last = vec![usize::MAX; 1 << 16];
    let mut before = vec![usize::MAX; data.len()];
    let hash = |i: usize| {
        let h = data[i] as u32 | (data[i + 1] as u32) << 8 | (data[i + 2] as u32) << 16;
        (h.wrapping_mul(0x9E37_79B1) >> 16) as usize
    };
    let note = |i: usize, before: &mut Vec<usize>, last: &mut Vec<usize>| {
        if i + 2 < data.len() {
            let h = hash(i);
            before[i] = last[h];
            last[h] = i;
        }
    };
    let mut at = 0;
    while at < data.len() {
        let flag = out.len();
        out.push(0);
        for bit in 0..8 {
            if at >= data.len() {
                break;
            }
            let (mut best, mut from) = (0, 0);
            let most = (data.len() - at).min(18);
            if most >= 3 {
                let mut p = last[hash(at)];
                for _ in 0..TRIES {
                    if p == usize::MAX || at - p > 0x1000 {
                        break;
                    }
                    let n = (0..most)
                        .take_while(|&k| data[p + k] == data[at + k])
                        .count();
                    if n > best {
                        (best, from) = (n, p);
                        if n == most {
                            break;
                        }
                    }
                    p = before[p];
                }
            }
            let n = if best >= 3 {
                let back = at - from - 1;
                out[flag] |= 0x80 >> bit;
                out.extend([((best - 3) << 4 | back >> 8) as u8, back as u8]);
                best
            } else {
                out.push(data[at]);
                1
            };
            for i in at..at + n {
                note(i, &mut before, &mut last);
            }
            at += n;
        }
    }
    out.resize(out.len().next_multiple_of(4), 0);
    out
}

/// A wall of one color behind it all.
fn add_sky(mesh: &mut Mesh, sky: [f32; 3]) {
    mesh.materials.push(MeshMaterial {
        name: "sky".into(),
        image: None,
        color: [1.0; 3],
        alpha: 1.0,
        both_sides: true,
        repeat: [false; 2],
        flip: [false; 2],
        notes: Vec::new(),
    });
    let at = |x: f32, y: f32| writer::vertex([x, y, -SKY], [0.0; 2], sky);
    let (a, b) = (at(-SKY, -SKY / 2.0), at(SKY, -SKY / 2.0));
    let (c, d) = (at(SKY, SKY / 2.0), at(-SKY, SKY / 2.0));
    mesh.parts
        .push((mesh.materials.len() - 1, vec![[a, b, c], [a, c, d]]));
}
