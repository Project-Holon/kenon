//! Changing the ground of a map: copying a piece of it, model and tile
//! records together, and painting tiles with a surface the map already has.
//!
//! The ground of a map is one model per 32 x 32 tile chunk (a/0/0/8). Every
//! chunk of the game stores its model the same way, in this order: header
//! and node dictionary, render commands, materials, shapes, end. This module
//! reads the materials and the shapes' display lists, changes them and
//! writes the model back. Everything in front of the render commands, the
//! chunk's tag and the sections behind the model stay byte for byte.
//!
//! ```text
//! chunk     tag, u16 section count, u32 offsets: model, sections, end
//! shape     u16 tag 0, u16 size 16, u32 flags (1 normals, 2 colours, 4
//!           texture coordinates), u32 list offset, u32 list size
//! commands  0x26 (node), 0x02, 0x0B, then a material and a shape command
//!           per surface, 0x2B, 0x01
//! counts    u16 at 0x24 of the model: vertices, polygons, triangles, quads
//! box       s16 x, y, z, w, h, d at 0x2C, fx32 scale at 0x38 and its
//!           inverse at 0x3C. The game skips a chunk whose box is off screen
//!           (aletheia ov010/field_g3d_map.c, FIELD_G3D_MAP_TestModelBox)
//! tile      u16 (bits 0-1 type, 2-15 normal), u16 distance or split record,
//!           u32 attribute (aletheia ov021/field_g3d_tile_plane.c). Type 2
//!           names an 8-byte record behind the tiles
//! ```

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde::{Deserialize, Serialize};

use crate::bridge::{Bridge, Error, Member};
use crate::code::Image;
use crate::{catalog, g3d, world, zonemap};

const CHUNKS: u16 = 8;
const GROUND_TEXTURES: u16 = 14;
const GROUND_SWAPS: u16 = 70;
const ZONE_HEADERS: u16 = 12;
const TILES: i32 = 32;
/// The smallest buffer the game loads a chunk into: the last but one word
/// of most rows of its map type table (aletheia ov021/fieldmap.c,
/// `sMapTypeTable`, copied to `blockBufferSize`).
pub const BUFFER: usize = 0x15004;
/// The DS draws at most this many polygons and vertices in a frame.
const MAX_POLYGONS: usize = 2048;
const MAX_VERTICES: usize = 6144;
/// The ground animation holds a fixed 0x80 bytes per map piece, of which two
/// per material (aletheia ov021/field_ground_anime.c, `AnmEntryInit`): 51
/// materials on the DS, 43 in eidos, whose pointers are longer. The game's
/// own maps have up to 41.
const MAX_MATERIALS: usize = 43;
const MAX_SHAPES: usize = 64;

type Name = [u8; 16];

fn bad(what: &str) -> Error {
    Error::Format(what.into())
}

fn refuse(what: impl Into<String>) -> Error {
    Error::Refused(what.into())
}

fn r16(b: &[u8], at: usize) -> Result<usize, Error> {
    b.get(at..at + 2)
        .map(|x| u16::from_le_bytes([x[0], x[1]]) as usize)
        .ok_or_else(|| bad("map piece is cut short"))
}

fn r32(b: &[u8], at: usize) -> Result<usize, Error> {
    b.get(at..at + 4)
        .map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]) as usize)
        .ok_or_else(|| bad("map piece is cut short"))
}

fn w16(b: &mut [u8], at: usize, v: usize) {
    b[at..at + 2].copy_from_slice(&(v as u16).to_le_bytes());
}

fn w32(b: &mut [u8], at: usize, v: usize) {
    b[at..at + 4].copy_from_slice(&(v as u32).to_le_bytes());
}

fn text(n: &Name) -> String {
    let end = n.iter().position(|&c| c == 0).unwrap_or(16);
    String::from_utf8_lossy(&n[..end]).into_owned()
}

// ---- name dictionaries ----

struct Dict {
    names: Vec<Name>,
    records: Vec<Vec<u8>>,
}

fn dict(b: &[u8], at: usize) -> Result<Dict, Error> {
    let count = *b.get(at + 1).ok_or_else(|| bad("name list"))? as usize;
    let size = r16(b, at + 2)?;
    let sub = at + 8 + (count + 1) * 4;
    let unit = r16(b, sub)?;
    let names_at = at + size - count * 16;
    let mut names = Vec::new();
    let mut records = Vec::new();
    for i in 0..count {
        let n = b.get(names_at + i * 16..names_at + i * 16 + 16);
        names.push(n.ok_or_else(|| bad("name list"))?.try_into().unwrap());
        let r = b.get(sub + 4 + i * unit..sub + 4 + (i + 1) * unit);
        records.push(r.ok_or_else(|| bad("name list"))?.to_vec());
    }
    Ok(Dict { names, records })
}

fn name_bit(n: &Name, bit: u8) -> usize {
    (n[(bit >> 3) as usize] >> (bit & 7) & 1) as usize
}

/// The search tree of a name dictionary: nodes of (bit, left, right, entry),
/// numbered from the top, left side first, as the game's files have them.
fn name_tree(names: &[Name]) -> Result<Vec<[u8; 4]>, Error> {
    let mut t: Vec<(u8, [usize; 2], usize)> = vec![(127, [0, 0], 0)];
    for (e, n) in names.iter().enumerate() {
        let walk = |t: &[(u8, [usize; 2], usize)], stop: Option<u8>| {
            let (mut p, mut x) = (0, t[0].1[0]);
            while t[p].0 > t[x].0 && stop.is_none_or(|s| t[x].0 > s) {
                (p, x) = (x, t[x].1[name_bit(n, t[x].0)]);
            }
            (p, x)
        };
        let near = walk(&t, None).1;
        let other = if near == 0 { [0; 16] } else { names[t[near].2] };
        let bit = (0..=127u8)
            .rev()
            .find(|&b| name_bit(n, b) != name_bit(&other, b))
            .ok_or_else(|| bad("two names in a map piece are the same"))?;
        let (p, x) = walk(&t, Some(bit));
        let i = t.len();
        let kids = if name_bit(n, bit) == 1 {
            [x, i]
        } else {
            [i, x]
        };
        t.push((bit, kids, e));
        let side = if p == 0 { 0 } else { name_bit(n, t[p].0) };
        t[p].1[side] = i;
    }
    let mut order = vec![0usize];
    let mut stack = vec![(t[0].1[0], 127u8)];
    while let Some((i, above)) = stack.pop() {
        if i != 0 && t[i].0 < above {
            order.push(i);
            stack.push((t[i].1[1], t[i].0));
            stack.push((t[i].1[0], t[i].0));
        }
    }
    let mut at = vec![0u8; t.len()];
    for (k, &i) in order.iter().enumerate() {
        at[i] = k as u8;
    }
    Ok(order
        .iter()
        .map(|&i| [t[i].0, at[t[i].1[0]], at[t[i].1[1]], t[i].2 as u8])
        .collect())
}

fn write_dict(names: &[Name], records: &[Vec<u8>], unit: usize) -> Result<Vec<u8>, Error> {
    let n = names.len();
    let size = 8 + (n + 1) * 4 + 4 + n * unit + n * 16;
    let mut o = vec![0u8, n as u8];
    let half = |o: &mut Vec<u8>, v: usize| o.extend((v as u16).to_le_bytes());
    half(&mut o, size);
    half(&mut o, 8);
    half(&mut o, 8 + (n + 1) * 4);
    for node in name_tree(names)? {
        o.extend(node);
    }
    half(&mut o, unit);
    half(&mut o, 4 + n * unit);
    records.iter().for_each(|r| o.extend(r));
    names.iter().for_each(|r| o.extend(r));
    Ok(o)
}

// ---- display lists ----

/// What shades a vertex: the colour and the normal set before it. The later
/// of the two commands is the one the DS draws with.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Shade {
    color: Option<u32>,
    normal: Option<u32>,
    /// The normal came last.
    lit: bool,
}

fn mix_bits(a: u32, b: u32, t: f64, size: u32, signed: bool) -> u32 {
    let mask = (1u32 << size) - 1;
    let get = |v: u32, k: u32| {
        let raw = v >> (k * size) & mask;
        if signed {
            ((raw << (32 - size)) as i32 >> (32 - size)) as f64
        } else {
            raw as f64
        }
    };
    (0..3).fold(0, |o, k| {
        let v = get(a, k) + (get(b, k) - get(a, k)) * t;
        o | (v.round() as i32 as u32 & mask) << (k * size)
    })
}

impl Shade {
    fn mix(&self, o: &Shade, t: f64) -> Shade {
        let f = |a: Option<u32>, b: Option<u32>, size, signed| match (a, b) {
            (Some(a), Some(b)) if a != b => Some(mix_bits(a, b, t, size, signed)),
            (a, _) => a,
        };
        Shade {
            color: f(self.color, o.color, 5, false),
            normal: f(self.normal, o.normal, 10, true),
            lit: self.lit,
        }
    }

    /// Whether a list that has set `now` can still draw this vertex: nothing
    /// takes a colour or a normal back.
    fn after(&self, now: &Shade) -> bool {
        (self.color.is_some() || now.color.is_none())
            && (self.normal.is_some() || now.normal.is_none())
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Vert {
    p: [i16; 3],
    uv: [i16; 2],
    shade: Shade,
}

/// One begin/end run: 0 triangles, 1 quads, 2 triangle strip, 3 quad strip.
#[derive(Debug, Clone, PartialEq)]
struct Run {
    mode: u32,
    v: Vec<Vert>,
}

impl Run {
    /// The polygons of the run, each in drawing order around its edge.
    fn polygons(&self) -> Vec<Vec<Vert>> {
        let v = &self.v;
        match self.mode {
            0 => v.as_chunks::<3>().0.iter().map(|f| f.to_vec()).collect(),
            1 => v.as_chunks::<4>().0.iter().map(|f| f.to_vec()).collect(),
            2 => (2..v.len())
                .map(|n| {
                    if n % 2 == 0 {
                        vec![v[n - 2], v[n - 1], v[n]]
                    } else {
                        vec![v[n - 1], v[n - 2], v[n]]
                    }
                })
                .collect(),
            _ => (3..v.len())
                .step_by(2)
                .map(|n| vec![v[n - 3], v[n - 2], v[n], v[n - 1]])
                .collect(),
        }
    }
}

fn words(op: u8) -> Option<usize> {
    Some(match op {
        0x00 | 0x41 => 0,
        0x23 => 2,
        0x20..=0x22 | 0x24..=0x28 | 0x40 => 1,
        _ => return None,
    })
}

fn read_list(dl: &[u8]) -> Result<Vec<Run>, Error> {
    let mut runs: Vec<Run> = Vec::new();
    let mut cur = Vert {
        p: [0; 3],
        uv: [0; 2],
        shade: Shade::default(),
    };
    let mut at = 0;
    while at < dl.len() {
        let cmds = r32(dl, at)?;
        at += 4;
        for k in 0..4 {
            let op = (cmds >> (k * 8)) as u8;
            let n = words(op)
                .ok_or_else(|| refuse("this map piece uses drawing commands kenon cannot edit"))?;
            let a = if n > 0 { r32(dl, at)? as u32 } else { 0 };
            let b = if n > 1 { r32(dl, at + 4)? as u32 } else { 0 };
            at += n * 4;
            let ten = |s: u32| ((a >> s << 22) as i32 >> 22) as i16;
            let (lo, hi) = (a as u16 as i16, (a >> 16) as u16 as i16);
            match op {
                0x20 => {
                    cur.shade.color = Some(a);
                    cur.shade.lit = false;
                }
                0x21 => {
                    cur.shade.normal = Some(a);
                    cur.shade.lit = true;
                }
                0x22 => cur.uv = [lo, hi],
                0x23 => cur.p = [lo, hi, b as u16 as i16],
                0x24 => cur.p = [ten(0) << 6, ten(10) << 6, ten(20) << 6],
                0x25 => cur.p = [lo, hi, cur.p[2]],
                0x26 => cur.p = [lo, cur.p[1], hi],
                0x27 => cur.p = [cur.p[0], lo, hi],
                0x28 => {
                    for (i, p) in cur.p.iter_mut().enumerate() {
                        *p = p.wrapping_add(ten(i as u32 * 10));
                    }
                }
                0x40 => runs.push(Run {
                    mode: a & 3,
                    v: Vec::new(),
                }),
                _ => {}
            }
            if (0x23..=0x28).contains(&op) {
                let run = runs.last_mut().ok_or_else(|| bad("vertex outside a run"))?;
                run.v.push(cur);
            }
        }
    }
    Ok(runs)
}

fn write_list(runs: &[Run]) -> Result<Vec<u8>, Error> {
    let mut cmds: Vec<(u8, Vec<u32>)> = Vec::new();
    let (mut uv, mut shade, mut last) = (None, Shade::default(), None::<[i16; 3]>);
    let pair = |a: i16, b: i16| vec![a as u16 as u32 | (b as u16 as u32) << 16];
    let ten = |v: [i32; 3]| vec![(0..3).fold(0u32, |a, k| a | (v[k] as u32 & 0x3FF) << (k * 10))];
    for run in runs.iter().filter(|r| !r.v.is_empty()) {
        cmds.push((0x40, vec![run.mode]));
        for (i, v) in run.v.iter().enumerate() {
            let new = v.shade;
            if new != shade {
                if !new.after(&shade) {
                    return Err(refuse("this ground mixes two kinds of shading"));
                }
                // The one that decides the shading goes last.
                let turned = new.lit != shade.lit;
                let color = new
                    .color
                    .filter(|_| new.color != shade.color || (turned && !new.lit))
                    .map(|c| (0x20, vec![c]));
                let mut normal = new
                    .normal
                    .filter(|_| new.normal != shade.normal || (turned && new.lit))
                    .map(|n| (0x21, vec![n]));
                if new.lit {
                    // A new colour alone would take the shading over.
                    if color.is_some() && normal.is_none() {
                        normal = new.normal.map(|n| (0x21, vec![n]));
                    }
                    cmds.extend(color);
                    cmds.extend(normal);
                } else {
                    let again = normal.is_some() && color.is_none();
                    cmds.extend(normal);
                    cmds.extend(color.or(new.color.filter(|_| again).map(|c| (0x20, vec![c]))));
                }
                shade = new;
            }
            if uv != Some(v.uv) {
                cmds.push((0x22, pair(v.uv[0], v.uv[1])));
                uv = Some(v.uv);
            }
            let p = v.p;
            let l = last.filter(|_| i > 0);
            let d = l.map(|l| [0, 1, 2].map(|k| p[k] as i32 - l[k] as i32));
            cmds.push(match (l, d) {
                (Some(l), _) if l[2] == p[2] => (0x25, pair(p[0], p[1])),
                (Some(l), _) if l[1] == p[1] => (0x26, pair(p[0], p[2])),
                (Some(l), _) if l[0] == p[0] => (0x27, pair(p[1], p[2])),
                (_, Some(d)) if d.iter().all(|x| (-512..512).contains(x)) => (0x28, ten(d)),
                _ if p.iter().all(|x| x & 63 == 0) => (0x24, ten(p.map(|x| x as i32 >> 6))),
                _ => {
                    let mut a = pair(p[0], p[1]);
                    a.push(p[2] as u16 as u32);
                    (0x23, a)
                }
            });
            last = Some(p);
        }
        cmds.push((0x41, Vec::new()));
    }
    let mut out = Vec::new();
    for four in cmds.chunks(4) {
        let word = |k: usize| four.get(k).map_or(0, |c| c.0);
        out.extend([word(0), word(1), word(2), word(3)]);
        for a in four.iter().flat_map(|c| &c.1) {
            out.extend(a.to_le_bytes());
        }
    }
    Ok(out)
}

// ---- polygons in world units ----

/// A vertex in the chunk's own space, 4096 per world unit.
#[derive(Debug, Clone, Copy)]
struct Point {
    p: [f64; 3],
    uv: [f64; 2],
    shade: Shade,
}

/// A rectangle of the chunk in the same units: x0, z0, x1, z1.
type Rect = [f64; 4];

/// A world unit is 4096, a tile 16 world units, the chunk's middle is 0.
fn tile_edge(t: i32) -> f64 {
    ((t - TILES / 2) * 16 * 4096) as f64
}

fn tile_rect(x: i32, z: i32, w: i32, h: i32) -> Rect {
    [x, z, x + w, z + h].map(tile_edge)
}

fn mix(a: &Point, b: &Point, t: f64) -> Point {
    let l = |a: f64, b: f64| a + (b - a) * t;
    Point {
        p: [0, 1, 2].map(|k| l(a.p[k], b.p[k])),
        uv: [0, 1].map(|k| l(a.uv[k], b.uv[k])),
        shade: a.shade.mix(&b.shade, t),
    }
}

/// The part of a polygon on the side of `at` that `sign` points to.
fn half(poly: &[Point], axis: usize, at: f64, sign: f64) -> Vec<Point> {
    let d = |v: &Point| (v.p[axis] - at) * sign;
    let mut out = Vec::new();
    for (i, a) in poly.iter().enumerate() {
        let b = &poly[(i + 1) % poly.len()];
        let (da, db) = (d(a), d(b));
        if da >= 0.0 {
            out.push(*a);
        }
        if (da > 0.0 && db < 0.0) || (da < 0.0 && db > 0.0) {
            // Always from the same end, so neighbours cut alike.
            let mut m = if da < db {
                mix(a, b, da / (da - db))
            } else {
                mix(b, a, db / (db - da))
            };
            m.p[axis] = at;
            out.push(m);
        }
    }
    out
}

fn normal(poly: &[Point]) -> [f64; 3] {
    let mut n = [0.0; 3];
    for (i, a) in poly.iter().enumerate() {
        let b = &poly[(i + 1) % poly.len()];
        n[0] += (a.p[1] - b.p[1]) * (a.p[2] + b.p[2]);
        n[1] += (a.p[2] - b.p[2]) * (a.p[0] + b.p[0]);
        n[2] += (a.p[0] - b.p[0]) * (a.p[1] + b.p[1]);
    }
    n
}

fn empty(poly: &[Point]) -> bool {
    let n = normal(poly);
    poly.len() < 3 || n.iter().all(|c| c.abs() < 1.0)
}

const EDGES: [(usize, usize, f64); 4] = [(0, 0, 1.0), (2, 1, 1.0), (0, 2, -1.0), (2, 3, -1.0)];

/// Cuts a polygon at a rectangle: the pieces outside, and the piece inside.
/// A wall exactly on an edge counts as inside when it faces out of the
/// rectangle (it closes what stands in it) or when `all_walls` is set.
fn split(poly: Vec<Point>, r: &Rect, all_walls: bool) -> (Vec<Vec<Point>>, Option<Vec<Point>>) {
    let mut outside = Vec::new();
    let mut rest = poly;
    for (axis, k, sign) in EDGES {
        if rest.iter().all(|v| v.p[axis] == r[k]) {
            if !all_walls && normal(&rest)[axis] * sign > 0.0 {
                outside.push(rest);
                return (outside, None);
            }
            continue;
        }
        let out = half(&rest, axis, r[k], -sign);
        if !empty(&out) {
            outside.push(out);
        }
        rest = half(&rest, axis, r[k], sign);
        if empty(&rest) {
            return (outside, None);
        }
    }
    (outside, Some(rest))
}

/// Whether a polygon lies in a rectangle by more than its edge.
fn reaches(p: &[Point], r: &Rect) -> bool {
    [(0, 0), (2, 1)].iter().all(|&(axis, k)| {
        let of = |f: fn(f64, f64) -> f64, from| p.iter().map(|v| v.p[axis]).fold(from, f);
        of(f64::max, f64::MIN) - r[k] > 256.0 && r[k + 2] - of(f64::min, f64::MAX) > 256.0
    })
}

// ---- the model ----

#[derive(Debug, Clone, PartialEq)]
struct Material {
    name: Name,
    record: Vec<u8>,
    texture: Option<Name>,
    palette: Option<Name>,
}

#[derive(Debug, Clone)]
struct Shape {
    name: Name,
    flags: usize,
    runs: Vec<Run>,
    /// The list as stored, until something changes it.
    raw: Option<Vec<u8>>,
}

/// A chunk's model, taken apart.
#[derive(Debug, Clone)]
pub struct Ground {
    /// Up to the render commands.
    head: Vec<u8>,
    commands: Vec<u8>,
    materials: Vec<Material>,
    textures: Vec<Name>,
    palettes: Vec<Name>,
    shapes: Vec<Shape>,
    /// (material, shape) in drawing order.
    draws: Vec<(usize, usize)>,
    /// Where the added surfaces go in the commands.
    insert: usize,
    /// World units per model unit.
    scale: i32,
    /// Why kenon cannot edit this one, though it can copy the file.
    fixed: Option<&'static str>,
    grown: Vec<[f64; 3]>,
}

/// Offset of the model in the chunk file and its length, and of the model
/// data in it.
fn model_at(chunk: &[u8]) -> Result<(usize, usize, usize), Error> {
    let at = r32(chunk, 4)?;
    let b = chunk.get(at..).ok_or_else(|| bad("map piece"))?;
    if b.get(..4) != Some(b"BMD0") || r16(b, 14)? != 1 {
        return Err(bad("map piece without a model"));
    }
    let len = r32(b, 8)?;
    let mdl = r32(b, 16)?;
    let first = dict(&b[mdl..], 8)?;
    let rec = first.records.first().ok_or_else(|| bad("map piece"))?;
    Ok((at, len, mdl + r32(rec, 0)?))
}

impl Ground {
    pub fn read(chunk: &[u8]) -> Result<Ground, Error> {
        let (at, len, inner) = model_at(chunk)?;
        let m = chunk
            .get(at + inner..at + len)
            .ok_or_else(|| bad("map piece"))?;
        let (sbc, mat, shp) = (r32(m, 4)?, r32(m, 8)?, r32(m, 12)?);
        if !(sbc < mat && mat < shp && shp < m.len()) {
            return Err(bad("map model sections"));
        }
        let mut fixed = None;
        // Nodes: a map kenon edits has one, that moves nothing.
        let nodes = dict(m, 0x40)?;
        let node = 0x40 + r32(&nodes.records[0], 0)?;
        let flags = r16(m, node)?;
        let still =
            flags & 1 != 0 || (0..3).all(|k| r32(m, node + 4 + k * 4).is_ok_and(|v| v == 0));
        if nodes.names.len() != 1 || flags & 6 != 6 || !still {
            fixed = Some("the ground of this map has moving or joined parts");
        }
        let scale = r32(m, 0x1C)?;
        if scale % 4096 != 0 || scale == 0 {
            fixed = Some("the ground of this map has a size kenon cannot edit");
        }

        let b = &m[mat..shp];
        let list = dict(b, 4)?;
        let mut materials = Vec::new();
        for (name, r) in list.names.iter().zip(&list.records) {
            let o = r32(r, 0)?;
            let size = r16(b, o + 2)?;
            materials.push(Material {
                name: *name,
                record: b.get(o..o + size).ok_or_else(|| bad("material"))?.to_vec(),
                texture: None,
                palette: None,
            });
        }
        let mut pairs = [Vec::new(), Vec::new()];
        for (k, out) in pairs.iter_mut().enumerate() {
            let d = dict(b, r16(b, k * 2)?)?;
            for (name, r) in d.names.iter().zip(&d.records) {
                for i in 0..r[2] as usize {
                    let id = *b.get(r16(r, 0)? + i).ok_or_else(|| bad("texture list"))? as usize;
                    let m = materials.get_mut(id).ok_or_else(|| bad("texture list"))?;
                    *(if k == 0 {
                        &mut m.texture
                    } else {
                        &mut m.palette
                    }) = Some(*name);
                }
            }
            *out = d.names;
        }
        let [textures, palettes] = pairs;

        let list = dict(m, shp)?;
        let mut shapes = Vec::new();
        for (name, r) in list.names.iter().zip(&list.records) {
            let a = shp + r32(r, 0)?;
            let (off, size) = (r32(m, a + 8)?, r32(m, a + 12)?);
            let raw = m
                .get(a + off..a + off + size)
                .ok_or_else(|| bad("shape"))?
                .to_vec();
            shapes.push(Shape {
                name: *name,
                flags: r32(m, a + 4)?,
                runs: read_list(&raw)?,
                raw: Some(raw),
            });
        }

        let commands = m[sbc..mat].to_vec();
        let mut draws = Vec::new();
        let (mut q, mut current, mut insert) = (0, 0, 0);
        loop {
            let c = *commands.get(q).ok_or_else(|| bad("draw commands"))?;
            let p = |k: usize| commands.get(q + k).copied().unwrap_or(0) as usize;
            q += 1 + match c & 0x1F {
                0x00 => 0,
                0x0B => {
                    if c & 0x20 != 0 {
                        insert = q;
                    }
                    0
                }
                0x01 => break,
                0x02 => 2,
                0x04 => {
                    current = p(1);
                    1
                }
                0x05 => {
                    draws.push((current, p(1)));
                    1
                }
                0x06 => 3 + (c >> 5 & 1) as usize + (c >> 6 & 1) as usize,
                0x0C => {
                    fixed = Some("the ground of this map has reflections kenon cannot edit");
                    2
                }
                0x07 | 0x08 => {
                    fixed = Some("the ground of this map has parts that turn to the camera");
                    1
                }
                _ => return Err(bad("draw commands")),
            };
        }
        if draws
            .iter()
            .any(|&(m, s)| m >= materials.len() || s >= shapes.len())
        {
            return Err(bad("draw commands"));
        }
        Ok(Ground {
            head: m[..sbc].to_vec(),
            commands,
            materials,
            textures,
            palettes,
            shapes,
            draws,
            insert,
            scale: (scale / 4096) as i32,
            fixed,
            grown: Vec::new(),
        })
    }

    fn editable(&self) -> Result<(), Error> {
        self.fixed.map_or(Ok(()), |f| Err(refuse(f)))
    }

    /// Forgets the stored lists, so that writing encodes every one anew.
    pub fn encode_all(&mut self) {
        self.shapes.iter_mut().for_each(|s| s.raw = None);
    }

    /// Vertices, polygons, triangles and quads, as the model header counts.
    pub fn counts(&self) -> [usize; 4] {
        let mut c = [0; 4];
        for r in self.shapes.iter().flat_map(|s| &s.runs) {
            let n = r.v.len();
            let (tri, quad) = match r.mode {
                0 => (n / 3, 0),
                1 => (0, n / 4),
                2 => (n.saturating_sub(2), 0),
                _ => (0, (n / 2).saturating_sub(1)),
            };
            c = [c[0] + n, c[1] + tri + quad, c[2] + tri, c[3] + quad];
        }
        c
    }

    fn write_model(&self) -> Result<Vec<u8>, Error> {
        let mut m = self.head.clone();
        let changed = self.shapes.iter().any(|s| s.raw.is_none());
        let sbc = m.len();
        m.extend(&self.commands);
        let mat = m.len();
        // Materials: three dictionaries, the id lists, the records.
        let unit = |n: usize, u: usize| 8 + (n + 1) * 4 + 4 + n * (u + 16);
        let tex_at = 4 + unit(self.materials.len(), 4);
        let pal_at = tex_at + unit(self.textures.len(), 4);
        let mut lists = Vec::new();
        let lists_at = pal_at + unit(self.palettes.len(), 4);
        let mut pairs = |names: &[Name], of: fn(&Material) -> Option<Name>| {
            names
                .iter()
                .map(|n| {
                    let ids: Vec<u8> = (0..self.materials.len())
                        .filter(|&i| of(&self.materials[i]) == Some(*n))
                        .map(|i| i as u8)
                        .collect();
                    let mut r = ((lists_at + lists.len()) as u16).to_le_bytes().to_vec();
                    r.extend([ids.len() as u8, 0]);
                    lists.extend(ids);
                    r
                })
                .collect::<Vec<_>>()
        };
        let tex = pairs(&self.textures, |m| m.texture);
        let pal = pairs(&self.palettes, |m| m.palette);
        lists.resize(lists.len().next_multiple_of(4), 0);
        let mut at = lists_at + lists.len();
        let records: Vec<Vec<u8>> = self
            .materials
            .iter()
            .map(|r| {
                let o = (at as u32).to_le_bytes().to_vec();
                at += r.record.len();
                o
            })
            .collect();
        let names: Vec<Name> = self.materials.iter().map(|r| r.name).collect();
        m.extend((tex_at as u16).to_le_bytes());
        m.extend((pal_at as u16).to_le_bytes());
        m.extend(write_dict(&names, &records, 4)?);
        m.extend(write_dict(&self.textures, &tex, 4)?);
        m.extend(write_dict(&self.palettes, &pal, 4)?);
        m.extend(lists);
        self.materials.iter().for_each(|r| m.extend(&r.record));
        // Shapes: the dictionary, the 16-byte records, the lists.
        let shp = m.len();
        let n = self.shapes.len();
        let first = unit(n, 4);
        let names: Vec<Name> = self.shapes.iter().map(|s| s.name).collect();
        let records: Vec<Vec<u8>> = (0..n)
            .map(|i| ((first + i * 16) as u32).to_le_bytes().to_vec())
            .collect();
        m.extend(write_dict(&names, &records, 4)?);
        let mut lists = Vec::new();
        for (i, s) in self.shapes.iter().enumerate() {
            let list = match &s.raw {
                Some(r) => r.clone(),
                None => write_list(&s.runs)?,
            };
            m.extend([0, 0, 16, 0]);
            m.extend((s.flags as u32).to_le_bytes());
            m.extend((((n - i) * 16 + lists.len()) as u32).to_le_bytes());
            m.extend((list.len() as u32).to_le_bytes());
            lists.extend(list);
        }
        m.extend(lists);
        let end = m.len();
        for (at, v) in [(0, end), (4, sbc), (8, mat), (12, shp), (16, end)] {
            w32(&mut m, at, v);
        }
        m[0x18] = self.materials.len() as u8;
        m[0x19] = n as u8;
        if changed {
            for (k, c) in self.counts().into_iter().enumerate() {
                w16(&mut m, 0x24 + k * 2, c);
            }
        }
        self.grow_box(&mut m)?;
        Ok(m)
    }

    /// Makes the model's box hold the added points.
    fn grow_box(&self, m: &mut [u8]) -> Result<(), Error> {
        if self.grown.is_empty() {
            return Ok(());
        }
        let mut scale = r32(m, 0x38)? as f64 / 4096.0;
        let s = |k: usize| r16(m, 0x2C + k * 2).map(|v| v as u16 as i16 as f64 * scale);
        let mut lo = [s(0)?, s(1)?, s(2)?];
        let mut hi = [lo[0] + s(3)?, lo[1] + s(4)?, lo[2] + s(5)?];
        let old = (lo, hi);
        for p in &self.grown {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        if (lo, hi) == old {
            return Ok(());
        }
        let fits = |scale: f64| {
            (0..3).all(|k| {
                (lo[k] / scale).floor() >= -32768.0
                    && ((hi[k] - lo[k]) / scale).ceil() + 1.0 <= 32767.0
            })
        };
        while !fits(scale) {
            scale *= 2.0;
        }
        for k in 0..3 {
            let from = (lo[k] / scale).floor();
            w16(m, 0x2C + k * 2, from as i16 as u16 as usize);
            let size = (hi[k] / scale - from).ceil().min(32767.0);
            w16(m, 0x32 + k * 2, size as usize);
        }
        w32(m, 0x38, (scale * 4096.0) as usize);
        w32(m, 0x3C, (4096.0 / scale) as usize);
        Ok(())
    }

    /// The chunk file with this model in it.
    pub fn write(&self, chunk: &[u8]) -> Result<Vec<u8>, Error> {
        let (at, len, inner) = model_at(chunk)?;
        let m = self.write_model()?;
        let mdl = r32(chunk, at + 16)?;
        let mut o = chunk[..at + inner].to_vec();
        o.extend(&m);
        let new_len = inner + m.len();
        w32(&mut o, at + 8, new_len);
        w32(&mut o, at + mdl + 4, new_len - mdl);
        o.extend(&chunk[at + len..]);
        shift(&mut o, at + len, new_len as i64 - len as i64)?;
        Ok(o)
    }

    fn points(&self, poly: &[Vert]) -> Vec<Point> {
        poly.iter()
            .map(|v| Point {
                p: v.p.map(|c| (c as i32 * self.scale) as f64),
                uv: v.uv.map(f64::from),
                shade: v.shade,
            })
            .collect()
    }

    fn verts(&self, poly: &[Point]) -> Result<Vec<Vert>, Error> {
        let fit = |v: f64, what: &str| {
            let v = v.round();
            if (-32768.0..=32767.0).contains(&v) {
                Ok(v as i16)
            } else {
                Err(refuse(format!("the ground does not fit there: {what}")))
            }
        };
        let s = self.scale as f64;
        poly.iter()
            .map(|v| {
                let f = |k: usize| fit(v.p[k] / s, "this map's model is too flat for its height");
                let t = |k: usize| fit(v.uv[k], "its texture repeats too often");
                Ok(Vert {
                    p: [f(0)?, f(1)?, f(2)?],
                    uv: [t(0)?, t(1)?],
                    shade: v.shade,
                })
            })
            .collect()
    }

    /// The pieces of ground in a rectangle, by material.
    fn cut(&self, r: &Rect) -> Vec<(usize, Vec<Point>)> {
        let mut out = Vec::new();
        for &(m, s) in &self.draws {
            for poly in self.shapes[s].runs.iter().flat_map(Run::polygons) {
                for t in triangles(&self.points(&poly)) {
                    if let (_, Some(p)) = split(t, r, true) {
                        out.push((m, p));
                    }
                }
            }
        }
        out
    }

    /// How far the model goes: over the piece's own square on some maps.
    fn extent(&self, chunk: &[u8]) -> Result<Rect, Error> {
        if self.fixed.is_some() {
            // Its corners are not where the list says. The box is.
            let (at, _, inner) = model_at(chunk)?;
            let m = &chunk[at + inner..];
            let scale = r32(m, 0x38)? as f64 / 4096.0;
            let s = |k: usize| r16(m, 0x2C + k * 2).map(|v| v as u16 as i16 as f64 * scale);
            let (x, z) = (s(0)?, s(2)?);
            return Ok([x, z, x + s(3)?, z + s(5)?]);
        }
        let mut r = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        for v in self.shapes.iter().flat_map(|s| &s.runs).flat_map(|r| &r.v) {
            for (k, axis) in [(0, 0), (1, 2)] {
                let c = (v.p[axis] as i32 * self.scale) as f64;
                r[k] = r[k].min(c);
                r[k + 2] = r[k + 2].max(c);
            }
        }
        Ok(r)
    }

    /// Takes away what is in a rectangle and `gone` agrees to.
    fn erase(&mut self, r: &Rect, gone: impl Fn(&[Point]) -> bool) -> Result<(), Error> {
        for s in 0..self.shapes.len() {
            let mut runs = Vec::new();
            let mut touched = false;
            for run in &self.shapes[s].runs {
                let (mut tris, mut quads, mut hit) = (Vec::new(), Vec::new(), false);
                for poly in run.polygons() {
                    let mut keep = Vec::new();
                    let mut cut = false;
                    for t in triangles(&self.points(&poly)) {
                        match split(t.clone(), r, false) {
                            (outside, Some(inside)) if gone(&inside) => {
                                cut = true;
                                keep.extend(outside);
                            }
                            _ => keep.push(t),
                        }
                    }
                    if cut {
                        hit = true;
                        for p in keep {
                            for t in triangles(&p) {
                                tris.extend(self.verts(&t)?);
                            }
                        }
                    } else if poly.len() == 4 {
                        quads.extend(poly);
                    } else {
                        tris.extend(poly);
                    }
                }
                if hit {
                    touched = true;
                    runs.push(Run { mode: 0, v: tris });
                    runs.push(Run { mode: 1, v: quads });
                } else {
                    runs.push(run.clone());
                }
            }
            if touched {
                runs.retain(|r| !r.v.is_empty());
                self.shapes[s].runs = runs;
                self.shapes[s].raw = None;
            }
        }
        Ok(())
    }

    /// The index of a material like `m`, added when this model has none.
    fn material(&mut self, m: &Material) -> Result<usize, Error> {
        let same =
            |a: &Material| a.record == m.record && a.texture == m.texture && a.palette == m.palette;
        if let Some(i) = self
            .materials
            .iter()
            .position(|a| a.name == m.name && same(a))
        {
            return Ok(i);
        }
        if self.materials.len() >= MAX_MATERIALS {
            return Err(refuse("the ground there already has the most materials"));
        }
        let mut new = m.clone();
        let mut k = 2;
        while self.materials.iter().any(|a| a.name == new.name) {
            let tail = format!("_{k}");
            let base = text(&m.name);
            let base = &base.as_bytes()[..base.len().min(15 - tail.len())];
            new.name = [0; 16];
            new.name[..base.len()].copy_from_slice(base);
            new.name[base.len()..base.len() + tail.len()].copy_from_slice(tail.as_bytes());
            k += 1;
        }
        for (name, list) in [
            (&new.texture, &mut self.textures),
            (&new.palette, &mut self.palettes),
        ] {
            if let Some(n) = name.filter(|n| !list.contains(n)) {
                list.push(n);
            }
        }
        self.materials.push(new);
        Ok(self.materials.len() - 1)
    }

    /// Adds polygons drawn with a material.
    fn add(&mut self, material: &Material, polys: &[Vec<Point>]) -> Result<(), Error> {
        let m = self.material(material)?;
        let (mut tris, mut quads) = (Vec::new(), Vec::new());
        for p in polys {
            self.grown.extend(p.iter().map(|v| v.p));
            let v = self.verts(p)?;
            if v.len() == 4 && flat(p) {
                quads.extend(v);
            } else {
                for t in triangles(p) {
                    tris.extend(self.verts(&t)?);
                }
            }
        }
        let mut flags = 4;
        for v in tris.iter().chain(&quads) {
            flags |= v.shade.normal.is_some() as usize | (v.shade.color.is_some() as usize) << 1;
        }
        let runs: Vec<Run> = [Run { mode: 0, v: tris }, Run { mode: 1, v: quads }]
            .into_iter()
            .filter(|r| !r.v.is_empty())
            .collect();
        // A surface drawn with this material takes them, when nothing else
        // draws it and its shading can go on into theirs.
        let mut drawn = self.draws.iter().filter(|d| d.0 == m).map(|d| d.1);
        let found = drawn.find(|&s| {
            let last = self.shapes[s].runs.last().and_then(|r| r.v.last());
            self.draws.iter().filter(|d| d.1 == s).count() == 1
                && last.is_some_and(|l| {
                    let all = runs.iter().flat_map(|r| &r.v);
                    all.clone().all(|v| v.shade.after(&l.shade))
                        && all
                            .clone()
                            .zip(all.skip(1))
                            .all(|(a, b)| b.shade.after(&a.shade))
                })
        });
        match found {
            Some(s) => {
                self.shapes[s].runs.extend(runs);
                self.shapes[s].flags |= flags;
                self.shapes[s].raw = None;
            }
            None => {
                if self.shapes.len() >= MAX_SHAPES {
                    return Err(refuse("the ground there already has the most surfaces"));
                }
                let s = self.shapes.len();
                let mut k = s;
                let name = loop {
                    let mut name = [0; 16];
                    let t = format!("polygon{k}");
                    name[..t.len()].copy_from_slice(t.as_bytes());
                    if self.shapes.iter().all(|s| s.name != name) {
                        break name;
                    }
                    k += 1;
                };
                self.shapes.push(Shape {
                    name,
                    flags,
                    runs,
                    raw: None,
                });
                self.draws.push((m, s));
                let mat = self
                    .commands
                    .iter()
                    .copied()
                    .find(|c| matches!(c, 0x04 | 0x24 | 0x44))
                    .unwrap_or(0x04);
                let end = self.insert;
                // Keep the padding behind the end command to whole words.
                let used = end + 2;
                let mut c = self.commands[..used.min(self.commands.len())].to_vec();
                c.splice(end..end, [mat, m as u8, 0x05, s as u8]);
                c.resize(c.len().next_multiple_of(4), 0);
                self.commands = c;
                self.insert = end + 4;
            }
        }
        Ok(())
    }
}

/// True for four points close enough to one plane to draw as a quad.
fn flat(p: &[Point]) -> bool {
    let n = normal(&p[..3]);
    let len = n.iter().map(|c| c * c).sum::<f64>().sqrt();
    let d: f64 = (0..3).map(|k| n[k] * (p[3].p[k] - p[0].p[k])).sum();
    len > 0.0 && (d / len).abs() < 64.0
}

fn triangles(p: &[Point]) -> Vec<Vec<Point>> {
    (2..p.len())
        .map(|i| vec![p[0], p[i - 1], p[i]])
        .filter(|t| p.len() == 3 || !empty(t))
        .collect()
}

/// Moves the section offsets of a chunk file at or behind `from` by `by`.
fn shift(chunk: &mut [u8], from: usize, by: i64) -> Result<(), Error> {
    let first = r32(chunk, 4)?;
    for at in (8..first).step_by(4) {
        let v = r32(chunk, at)?;
        if v >= from {
            w32(chunk, at, (v as i64 + by) as usize);
        }
    }
    Ok(())
}

// ---- tile records ----

/// The first tile of a tile grid. "GC" pieces have two: the ground and a
/// level above it, such as a bridge.
fn grid(chunk: &[u8], level: usize) -> Result<usize, Error> {
    match chunk.get(..2) {
        Some(b"WB" | b"GC") => {
            let g = r32(chunk, 8 + level * 4)?;
            if r16(chunk, g)? != 32 || r16(chunk, g + 2)? != 32 {
                return Err(refuse("this map has a tile grid of another size"));
            }
            Ok(g + 4)
        }
        _ => Err(refuse("this map has no tiles to edit")),
    }
}

fn levels(chunk: &[u8]) -> usize {
    1 + chunk.starts_with(b"GC") as usize
}

/// The planes tile records name, from the game's code (aletheia
/// ov021/field_g3d_tile_plane.c, `gTileNormalTable` and
/// `gTilePlaneDistTable`). A record keeps only their numbers.
pub struct Planes {
    normals: Vec<[i16; 3]>,
    distances: Vec<i32>,
}

/// The first four normals: where the tables start in overlay 21, which moves
/// between the cartridges.
const FIRST_NORMALS: [i16; 12] = [0, 4094, 0, -2895, 2895, 0, 0, 2895, -2895, 3407, 2271, 0];
const NORMALS: usize = 329;
const DISTANCES_AT: usize = 0x7B8;
/// The highest number a tile of the game's maps uses is one less.
const DISTANCES: usize = 1314;
/// How far a moved slope may lie off its height: a quarter of a world unit,
/// 1/64 of a tile.
const SLOPE_OFF: i64 = 1024;

impl Planes {
    pub fn read(bridge: &Bridge) -> Option<Planes> {
        let code = bridge.code()?.bytes(Image::Overlay(21)).ok()?;
        let first: Vec<u8> = FIRST_NORMALS.iter().flat_map(|v| v.to_le_bytes()).collect();
        let at = code
            .windows(first.len())
            .step_by(4)
            .position(|w| w == first)?
            * 4;
        let n = code.get(at..at + NORMALS * 6)?;
        let d = code.get(at + DISTANCES_AT..at + DISTANCES_AT + DISTANCES * 4)?;
        Some(Planes {
            normals: n
                .as_chunks::<6>()
                .0
                .iter()
                .map(|c| [0, 2, 4].map(|k| i16::from_le_bytes([c[k], c[k + 1]])))
                .collect(),
            distances: d
                .as_chunks::<4>()
                .0
                .iter()
                .map(|c| i32::from_le_bytes([c[0], c[1], c[2], c[3]]))
                .collect(),
        })
    }

    pub fn distances(&self) -> &[i32] {
        &self.distances
    }

    /// The heights the tiles of a map piece have at a point, in world units
    /// from the middle of the piece: one per level (`FIELD_G3D_MAPPER_
    /// GetTilePlane`). A tile without a plane gives none.
    pub fn heights(&self, chunk: &[u8], x: f32, z: f32) -> Vec<f32> {
        let half = TILES as f32 * 8.0;
        let (fx, fz) = ((x + half) / 16.0, (z + half) / 16.0);
        let (tx, tz) = (fx.floor(), fz.floor());
        if !(0.0..TILES as f32).contains(&tx) || !(0.0..TILES as f32).contains(&tz) {
            return Vec::new();
        }
        let at_level = |level: usize| -> Option<f32> {
            let g = grid(chunk, level).ok()?;
            let rec = chunk.get(g + (tz as usize * TILES as usize + tx as usize) * 8..)?;
            let (first, second) = (r16(rec, 0).ok()?, r16(rec, 2).ok()?);
            let (normal, distance) = match first & 3 {
                0 => (first >> 2, second),
                2 => {
                    let two = chunk.get(g + (TILES * TILES) as usize * 8 + second * 8..)?;
                    let flip = r32(rec, 4).ok()? >> 31;
                    let (u, v) = (fx - tx, fz - tz);
                    let one = if flip == 0 { u + v < 1.0 } else { u > v };
                    if one {
                        (r16(two, 0).ok()? >> 2, r16(two, 4).ok()?)
                    } else {
                        (r16(two, 2).ok()?, r16(two, 6).ok()?)
                    }
                }
                _ => return None,
            };
            let n = self.normals.get(normal)?.map(f32::from);
            let d = *self.distances.get(distance)? as f32;
            (n[1] > 0.0).then(|| -(d + n[0] * x - n[2] * z) / n[1])
        };
        (0..levels(chunk)).filter_map(at_level).collect()
    }

    /// The number of the plane `normal`, `distance` shifted by a way in raw
    /// units (4096 per world unit): the nearest the game has.
    fn moved(&self, normal: usize, distance: usize, by: [i64; 3]) -> Result<usize, Error> {
        let none = || bad("tile plane");
        let n = self.normals.get(normal).ok_or_else(none)?.map(i64::from);
        let d = *self.distances.get(distance).ok_or_else(none)? as i64;
        // The game's plane is d + nx x - nz z + ny y = 0.
        let want = d - (n[0] * by[0] - n[2] * by[2] + n[1] * by[1]) / 4096;
        if want == d {
            return Ok(distance);
        }
        let (i, off) = self
            .distances
            .iter()
            .enumerate()
            .map(|(i, &v)| (i, (v as i64 - want).abs()))
            .min_by_key(|v| v.1)
            .ok_or_else(none)?;
        if n[1] <= 0 || off * 4096 / n[1] > SLOPE_OFF {
            return Err(refuse(
                "the game has no such height for a slope or stairs there. Try a spot a tile away, or another height",
            ));
        }
        Ok(i)
    }
}

/// Copies one tile record, moved by a way in raw units.
fn copy_tile(
    planes: Option<&Planes>,
    src: &[u8],
    from: (i32, i32),
    dst: &mut Vec<u8>,
    to: (i32, i32),
    up: i64,
    level: usize,
) -> Result<(), Error> {
    let (a, b) = (grid(src, level)?, grid(dst, level)?);
    let sa = a + (from.1 * TILES + from.0) as usize * 8;
    let da = b + (to.1 * TILES + to.0) as usize * 8;
    let by = [
        (to.0 - from.0) as i64 * 65536,
        up,
        (to.1 - from.1) as i64 * 65536,
    ];
    let moved = |n: usize, d: usize| match planes {
        _ if by == [0; 3] || (n == 0 && up == 0) => Ok(d),
        Some(p) => p.moved(n, d, by),
        None => Err(refuse(
            "slopes and other heights need the game's code, and kenon has only its files",
        )),
    };
    let mut rec: [u8; 8] = src
        .get(sa..sa + 8)
        .and_then(|r| r.try_into().ok())
        .ok_or_else(|| bad("tile"))?;
    let bytes = 32 * 32 * 8;
    let first = r16(&rec, 0)?;
    match first & 3 {
        0 => {
            let d = moved(first >> 2, r16(&rec, 2)?)?;
            w16(&mut rec, 2, d);
        }
        2 => {
            // Two planes: the record behind the tiles comes along.
            let s = a + bytes + r16(&rec, 2)? * 8;
            let two = src.get(s..s + 8).ok_or_else(|| bad("tile"))?;
            let mut two = two.to_vec();
            let d = moved(r16(&two, 0)? >> 2, r16(&two, 4)?)?;
            w16(&mut two, 4, d);
            let d = moved(r16(&two, 2)?, r16(&two, 6)?)?;
            w16(&mut two, 6, d);
            let end = r32(dst, 12 + level * 4)?;
            let at = b + bytes;
            let known = (at..end).step_by(8).position(|k| dst[k..k + 8] == two[..]);
            let i = match known {
                Some(i) => i,
                None => {
                    dst.splice(end..end, two);
                    shift(dst, end, 8)?;
                    (end - at) / 8
                }
            };
            w16(&mut rec, 2, i);
        }
        // Level at height 0, whatever the numbers.
        _ if up != 0 => {
            let zero = planes.and_then(|p| p.distances.iter().position(|&d| d == 0));
            let d = moved(0, zero.unwrap_or(0))?;
            w16(&mut rec, 0, 0);
            w16(&mut rec, 2, d);
        }
        _ => {}
    }
    dst[da..da + 8].copy_from_slice(&rec);
    Ok(())
}

fn steep(n: &[f64; 3]) -> bool {
    n[1] < (n[0].abs() + n[2].abs()) * 0.5
}

// ---- edits on a map ----

/// A map piece as it was, for undo.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Before {
    pub chunk: usize,
    pub bytes: Vec<u8>,
}

/// What an edit did, or would do.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    /// Other maps that show the same map pieces and change with them.
    pub also: Vec<String>,
    /// A piece shows more than once on this map.
    pub repeats: bool,
    /// Tiles left as they are: no single surface covers them.
    pub skipped: usize,
    pub before: Vec<Before>,
}

/// A rectangle of ground to copy, in tiles of each map.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Copy {
    pub from_zone: usize,
    pub x: i32,
    pub z: i32,
    pub w: i32,
    pub h: i32,
    pub zone: usize,
    pub to_x: i32,
    pub to_z: i32,
    /// How much higher it goes, in tiles.
    #[serde(default)]
    pub up: f64,
}

fn load(bridge: &Bridge, index: usize) -> Result<Vec<u8>, Error> {
    bridge.member(Member { arc: CHUNKS, index })
}

type Cells = HashMap<(i32, i32), usize>;

fn cells(bridge: &Bridge, zone: usize) -> Result<Cells, Error> {
    Ok(zonemap::zone_chunks(bridge, zone)?
        .into_iter()
        .map(|(x, z, c)| ((x as i32, z as i32), c))
        .collect())
}

/// The pieces around the cells of a map. Some draw past their own square, so
/// what shows in a cell can come from the ones beside it.
struct Around {
    cells: Cells,
    read: HashMap<usize, (Ground, Rect)>,
}

/// A piece that reaches into a rectangle of a cell beside it.
struct Reach {
    id: usize,
    /// The rectangle in the coordinates of that piece.
    rect: Rect,
    /// From its coordinates to those of the cell.
    off: [f64; 2],
}

impl Around {
    fn new(bridge: &Bridge, zone: usize) -> Result<Self, Error> {
        Ok(Around {
            cells: zonemap::matrix_chunks(bridge, zone)?
                .into_iter()
                .map(|(x, z, c, _)| ((x, z), c))
                .collect(),
            read: HashMap::new(),
        })
    }

    fn near(&mut self, bridge: &Bridge, cell: (i32, i32), r: &Rect) -> Result<Vec<Reach>, Error> {
        let mut out = Vec::new();
        for (x, z) in (0..9).map(|i| (i % 3 - 1, i / 3 - 1)) {
            let Some(&id) = self.cells.get(&(cell.0 + x, cell.1 + z)) else {
                continue;
            };
            if (x, z) == (0, 0) {
                continue;
            }
            if let std::collections::hash_map::Entry::Vacant(e) = self.read.entry(id) {
                let bytes = load(bridge, id)?;
                let ground = Ground::read(&bytes)?;
                let extent = ground.extent(&bytes)?;
                e.insert((ground, extent));
            }
            let (ground, extent) = &self.read[&id];
            let off = [x, z].map(|c| (c * TILES) as f64 * 65536.0);
            let rect = [r[0] - off[0], r[1] - off[1], r[2] - off[0], r[3] - off[1]];
            let over =
                |k: usize| extent[k + 2] - rect[k] > 256.0 && rect[k + 2] - extent[k] > 256.0;
            if over(0) && over(1) {
                ground.editable()?;
                out.push(Reach { id, rect, off });
            }
        }
        Ok(out)
    }
}

impl Reach {
    /// What the piece draws there, in the coordinates of the cell.
    fn cut(&self, ground: &Ground) -> Vec<(Material, Vec<Point>)> {
        let mut out = Vec::new();
        for (m, mut p) in ground.cut(&self.rect) {
            if reaches(&p, &self.rect) {
                for v in &mut p {
                    v.p[0] += self.off[0];
                    v.p[2] += self.off[1];
                }
                out.push((ground.materials[m].clone(), p));
            }
        }
        out
    }
}

// ---- texture sets ----

/// The map areas: 282 records of 10 bytes, one file and not an archive. The
/// mod's version is a whole file.
pub const AREAS: &str = "a/0/1/3";
const AREA: usize = 10;

/// The area file with the mod's changes.
pub fn area_file(bridge: &Bridge) -> Result<Vec<u8>, Error> {
    match bridge.project().and_then(|p| p.file(AREAS)) {
        Some(b) => Ok(b),
        None => game_areas(bridge),
    }
}

fn game_areas(bridge: &Bridge) -> Result<Vec<u8>, Error> {
    bridge
        .source()
        .read(AREAS)
        .map_err(|e| Error::Missing(format!("{AREAS}: {e}")))
}

/// The area records of an area id: four, one per season, or one (aletheia
/// arm9/zonedata.c, `ZONEDATA_CreateAreaData`).
fn area_records(area: usize) -> Vec<usize> {
    let all = if (2..0xD2).contains(&area) {
        area..area + 4
    } else {
        area..area + 1
    };
    all.map(|a| if a < 282 { a } else { 0 }).collect()
}

/// Every zone's area id.
fn zone_areas(bridge: &Bridge) -> Result<Vec<usize>, Error> {
    let headers = bridge.member(Member {
        arc: ZONE_HEADERS,
        index: 0,
    })?;
    (0..headers.len() / 48)
        .map(|z| r16(&headers, z * 48 + 2))
        .collect()
}

#[derive(Debug, Default, Clone)]
struct Names {
    textures: BTreeSet<String>,
    palettes: BTreeSet<String>,
}

impl Names {
    fn holds(&self, o: &Names) -> bool {
        o.textures.is_subset(&self.textures) && o.palettes.is_subset(&self.palettes)
    }

    fn of(materials: &[Material]) -> Names {
        let all = |f: fn(&Material) -> Option<Name>| {
            materials.iter().filter_map(f).map(|n| text(&n)).collect()
        };
        Names {
            textures: all(|m| m.texture),
            palettes: all(|m| m.palette),
        }
    }
}

struct Set {
    names: Names,
    /// Name, width, height and format of each texture.
    textures: HashMap<String, (usize, usize, String)>,
    /// Bytes of texels and palettes.
    size: usize,
}

struct Sets<'a> {
    bridge: &'a Bridge,
    areas: Vec<u8>,
    zones: Vec<usize>,
    open: HashMap<usize, Set>,
}

impl<'a> Sets<'a> {
    fn new(bridge: &'a Bridge) -> Result<Self, Error> {
        Ok(Sets {
            bridge,
            areas: area_file(bridge)?,
            zones: zone_areas(bridge)?,
            open: HashMap::new(),
        })
    }

    /// The set of an area record.
    fn id(&self, record: usize) -> Result<usize, Error> {
        r16(&self.areas, record * AREA + 2)
    }

    /// The sets a zone's ground can be drawn with, one per season.
    fn of_zone(&self, zone: usize) -> Result<BTreeSet<usize>, Error> {
        let area = *self.zones.get(zone).ok_or_else(|| bad("map header"))?;
        area_records(area).into_iter().map(|r| self.id(r)).collect()
    }

    fn get(&mut self, set: usize) -> Result<&Set, Error> {
        if let std::collections::hash_map::Entry::Vacant(e) = self.open.entry(set) {
            let b = self.bridge.member(Member {
                arc: GROUND_TEXTURES,
                index: set,
            })?;
            let blocks = g3d::find_tex0(&b);
            let t = blocks.first().and_then(|b| g3d::Tex0::parse(b));
            let t = t.ok_or_else(|| bad("texture set"))?;
            e.insert(Set {
                names: Names {
                    textures: t.textures.iter().map(|t| t.name.clone()).collect(),
                    palettes: t.palettes.iter().map(|t| t.name.clone()).collect(),
                },
                textures: t
                    .textures
                    .iter()
                    .map(|t| {
                        let f = format!("{:?}", t.format);
                        (t.name.clone(), (t.width, t.height, f))
                    })
                    .collect(),
                size: blocks[0].len(),
            });
        }
        Ok(&self.open[&set])
    }
}

/// A texture set that fits an area.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tileset {
    pub id: usize,
    /// The map and season the game uses it for.
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tilesets {
    /// The set of each season, or one for a map without seasons.
    pub current: Vec<usize>,
    pub game: Vec<usize>,
    /// Other maps of the same area: their textures change too.
    pub also: Vec<String>,
    pub choices: Vec<Tileset>,
}

const SEASONS: [&str; 4] = ["spring", "summer", "autumn", "winter"];

/// The texture sets the ground of a zone can use: those that hold every
/// texture and palette its area's maps draw with now, and every texture
/// its animation replaces in the same size and format, in no more video
/// memory than the area's own sets take.
pub fn tilesets(bridge: &Bridge, zone: usize) -> Result<Tilesets, Error> {
    let mut sets = Sets::new(bridge)?;
    let zones = world::zones(bridge)?;
    let area = *sets.zones.get(zone).ok_or_else(|| bad("map header"))?;
    let records = area_records(area);
    let base = game_areas(bridge)?;
    let game = records
        .iter()
        .map(|r| r16(&base, r * AREA + 2))
        .collect::<Result<Vec<_>, _>>()?;
    let current = records
        .iter()
        .map(|&r| sets.id(r))
        .collect::<Result<Vec<_>, _>>()?;
    // What its maps draw with, as far as the game's own sets have it.
    let mut have = Names::default();
    let mut size = 0;
    let mut dims = HashMap::new();
    for &g in &game {
        let s = sets.get(g)?;
        have.textures.extend(s.names.textures.iter().cloned());
        have.palettes.extend(s.names.palettes.iter().cloned());
        size = size.max(s.size);
        dims.extend(s.textures.clone());
    }
    let mut also = Vec::new();
    let mut chunks = BTreeSet::new();
    for v in zonemap::views(bridge)? {
        if sets.zones.get(v.zone) != Some(&area) {
            continue;
        }
        if v.zone != zone && !also.contains(&zones[v.zone].name) {
            also.push(zones[v.zone].name.clone());
        }
        chunks.extend(v.own);
        chunks.extend(v.near);
    }
    let mut need = Names::default();
    for c in chunks {
        let n = Names::of(&Ground::read(&load(bridge, c)?)?.materials);
        need.textures
            .extend(n.textures.intersection(&have.textures).cloned());
        need.palettes
            .extend(n.palettes.intersection(&have.palettes).cloned());
    }
    // The texture animation copies its pictures over the set's in video
    // memory by name (aletheia ov021/field_ground_anime.c).
    let mut animated = BTreeSet::new();
    for r in &records {
        let id = *sets.areas.get(r * AREA + 5).ok_or_else(|| bad("area"))?;
        if id == 0xFF {
            continue;
        }
        let b = bridge.member(Member {
            arc: GROUND_SWAPS,
            index: id as usize,
        })?;
        for t in g3d::find_tex0(&b).into_iter().filter_map(g3d::Tex0::parse) {
            animated.extend(t.textures.iter().map(|t| t.name.clone()));
        }
    }
    animated.retain(|n| dims.contains_key(n));
    // Where the game uses each set.
    let mut names: BTreeMap<usize, String> = BTreeMap::new();
    for z in zones.iter().filter(|z| !z.unused && !z.added) {
        let recs = area_records(sets.zones[z.id]);
        for (i, r) in recs.iter().enumerate() {
            let name = if recs.len() == 4 {
                format!("{}, {}", z.name, SEASONS[i])
            } else {
                z.name.clone()
            };
            names.entry(r16(&base, r * AREA + 2)?).or_insert(name);
        }
    }
    let mut choices = Vec::new();
    for (id, name) in names {
        let s = sets.get(id)?;
        let fits = s.names.holds(&need)
            && s.size <= size
            && animated.iter().all(|n| s.textures.get(n) == dims.get(n));
        if fits || game.contains(&id) || current.contains(&id) {
            choices.push(Tileset { id, name });
        }
    }
    // This area's own seasons under this map's name, first.
    if game.len() == 4 {
        for c in &mut choices {
            if let Some(i) = game.iter().position(|&g| g == c.id) {
                c.name = format!("{}, {}", zones[zone].name, SEASONS[i]);
            }
        }
    }
    choices.sort_by_key(|c| !game.contains(&c.id));
    Ok(Tilesets {
        current,
        game,
        also,
        choices,
    })
}

/// The texture sets the mod changes, for the list of changes: the map and
/// season, the game's set, the mod's.
pub fn area_changes(bridge: &Bridge) -> Vec<(String, String, String)> {
    let (Ok(old), Ok(new), Ok(areas), Ok(zones)) = (
        game_areas(bridge),
        area_file(bridge),
        zone_areas(bridge),
        world::zones(bridge),
    ) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for r in 0..old.len().min(new.len()) / AREA {
        let (Ok(a), Ok(b)) = (r16(&old, r * AREA + 2), r16(&new, r * AREA + 2)) else {
            continue;
        };
        if a == b {
            continue;
        }
        let place = areas
            .iter()
            .enumerate()
            .filter(|(z, _)| zones.get(*z).is_some_and(|z| !z.unused))
            .find_map(|(z, &area)| {
                let recs = area_records(area);
                let i = recs.iter().position(|&x| x == r)?;
                Some(if recs.len() == 4 {
                    format!("{}, {}", zones[z].name, SEASONS[i])
                } else {
                    zones[z].name.clone()
                })
            })
            .unwrap_or_else(|| format!("Area {r}"));
        out.push((place, format!("set {a}"), format!("set {b}")));
    }
    out
}

/// Whether two versions of a map chunk have different ground models.
pub fn model_changed(a: &[u8], b: &[u8]) -> bool {
    let model = |c: &[u8]| {
        let (at, len, _) = model_at(c).ok()?;
        c.get(at..at + len).map(<[u8]>::to_vec)
    };
    model(a) != model(b)
}

/// Sets the texture sets of a zone's area, one per season.
pub fn set_tilesets(bridge: &Bridge, zone: usize, sets: &[usize]) -> Result<(), Error> {
    let now = tilesets(bridge, zone)?;
    if sets.len() != now.current.len() {
        return Err(refuse("give one texture set per season"));
    }
    if let Some(s) = sets
        .iter()
        .find(|s| !now.choices.iter().any(|c| c.id == **s))
    {
        return Err(refuse(format!(
            "texture set {s} does not have all the textures of this map"
        )));
    }
    let project = catalog::project_of(bridge)?;
    let mut file = area_file(bridge)?;
    for (r, s) in area_records(zone_areas(bridge)?[zone])
        .into_iter()
        .zip(sets)
    {
        r16(&file, r * AREA + 2)?;
        w16(&mut file, r * AREA + 2, *s);
    }
    let io = |e: std::io::Error| Error::Missing(format!("{AREAS}: {e}"));
    if file == game_areas(bridge)? {
        project.revert_file(AREAS).map_err(io)?;
    } else {
        let path = project.root.join(AREAS);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(io)?;
        }
        std::fs::write(path, file).map_err(io)?;
    }
    bridge.invalidate();
    Ok(())
}

struct Edit<'a> {
    bridge: &'a Bridge,
    zone: usize,
    cells: Cells,
    around: Around,
    open: BTreeMap<usize, (Vec<u8>, Ground)>,
    before: Vec<Before>,
}

impl<'a> Edit<'a> {
    fn new(bridge: &'a Bridge, zone: usize) -> Result<Self, Error> {
        Ok(Edit {
            bridge,
            zone,
            cells: cells(bridge, zone)?,
            around: Around::new(bridge, zone)?,
            open: BTreeMap::new(),
            before: Vec::new(),
        })
    }

    fn chunk(&mut self, cell: (i32, i32)) -> Result<&mut (Vec<u8>, Ground), Error> {
        let &id = self
            .cells
            .get(&cell)
            .ok_or_else(|| refuse("part of it is outside the map"))?;
        let piece = self.piece(id)?;
        grid(&piece.0, 0)?;
        Ok(piece)
    }

    fn piece(&mut self, id: usize) -> Result<&mut (Vec<u8>, Ground), Error> {
        if let std::collections::btree_map::Entry::Vacant(e) = self.open.entry(id) {
            let bytes = load(self.bridge, id)?;
            let ground = Ground::read(&bytes)?;
            ground.editable()?;
            self.before.push(Before {
                chunk: id,
                bytes: bytes.clone(),
            });
            e.insert((bytes, ground));
        }
        Ok(self.open.get_mut(&id).unwrap())
    }

    /// What shows in a rectangle of a cell, whichever piece draws it.
    fn drawn(&mut self, cell: (i32, i32), r: &Rect) -> Result<Vec<(Material, Vec<Point>)>, Error> {
        let near = self.around.near(self.bridge, cell, r)?;
        let ground = &self.chunk(cell)?.1;
        let mut out: Vec<_> = ground
            .cut(r)
            .into_iter()
            .map(|(m, p)| (ground.materials[m].clone(), p))
            .collect();
        for n in near {
            let ground = self.open.get(&n.id).map(|o| &o.1);
            out.extend(n.cut(ground.unwrap_or(&self.around.read[&n.id].0)));
        }
        Ok(out)
    }

    /// Takes away what shows in a rectangle of a cell and `gone` agrees to.
    fn clear(
        &mut self,
        cell: (i32, i32),
        r: &Rect,
        gone: impl Fn(&[Point]) -> bool,
    ) -> Result<(), Error> {
        self.chunk(cell)?.1.erase(r, &gone)?;
        for n in self.around.near(self.bridge, cell, r)? {
            let ground = self.open.get(&n.id).map(|o| &o.1);
            let there = n.cut(ground.unwrap_or(&self.around.read[&n.id].0));
            if there.iter().any(|(_, p)| gone(p)) {
                self.piece(n.id)?.1.erase(&n.rect, |p| {
                    let mut q = p.to_vec();
                    for v in &mut q {
                        v.p[0] += n.off[0];
                        v.p[2] += n.off[1];
                    }
                    reaches(p, &n.rect) && gone(&q)
                })?;
            }
        }
        Ok(())
    }

    /// Checks everything, then writes the pieces.
    fn finish(self, skipped: usize) -> Result<Outcome, Error> {
        let mut out = Outcome {
            skipped,
            ..Outcome::default()
        };
        let mut done = Vec::new();
        for (id, (bytes, ground)) in &self.open {
            let new = ground.write(bytes)?;
            let limit = BUFFER.max(bytes.len());
            if new.len() > limit {
                return Err(refuse(format!(
                    "the ground gets too large for the game: {} KB, and it takes {} KB for one map piece",
                    new.len().div_ceil(1024),
                    limit / 1024
                )));
            }
            let [v, p, ..] = ground.counts();
            if p > MAX_POLYGONS || v > MAX_VERTICES {
                return Err(refuse(format!(
                    "the ground gets too detailed: {p} polygons, and the DS draws {MAX_POLYGONS} at once"
                )));
            }
            done.push((*id, new));
        }
        // Every map that shows a changed piece must have its textures.
        let mut sets = Sets::new(self.bridge)?;
        let zones = world::zones(self.bridge)?;
        let mut names = HashMap::new();
        for (&id, (old, ground)) in &self.open {
            let known = Ground::read(old)?.materials;
            let new = Names::of(&ground.materials[known.len()..]);
            names.insert(id, (Names::of(&known), new));
        }
        for v in zonemap::views(self.bridge)? {
            let changed = |list: &[usize]| -> Vec<usize> {
                list.iter()
                    .copied()
                    .filter(|c| self.open.contains_key(c))
                    .collect()
            };
            let (own, near) = (changed(&v.own), changed(&v.near));
            if !own.is_empty() {
                note(&mut out, self.zone, &zones[v.zone], &own);
            }
            if own.is_empty() && near.is_empty() {
                continue;
            }
            for set in sets.of_zone(v.zone)? {
                let held = &sets.get(set)?.names;
                for id in own.iter().chain(&near) {
                    let (old, new) = &names[id];
                    // A map that lacks some of them already, as a few unused
                    // ones of the game, cannot get worse than it is.
                    if held.holds(new) || (v.zone != self.zone && !held.holds(old)) {
                        continue;
                    }
                    let list: Vec<String> = new
                        .textures
                        .difference(&held.textures)
                        .chain(new.palettes.difference(&held.palettes))
                        .cloned()
                        .collect();
                    return Err(refuse(format!(
                        "{} uses other textures. Missing in its texture set {set}: {}",
                        zones[v.zone].name,
                        list.join(", ")
                    )));
                }
            }
        }
        out.before = self.before;
        for (index, bytes) in done {
            catalog::write_member(self.bridge, Member { arc: CHUNKS, index }, &bytes)?;
        }
        Ok(out)
    }
}

fn note(out: &mut Outcome, here: usize, zone: &world::Zone, used: &[usize]) {
    if zone.id == here {
        let one: BTreeSet<_> = used.iter().collect();
        out.repeats = one.len() < used.len();
    } else if !out.also.contains(&zone.name) {
        out.also.push(zone.name.clone());
    }
}

/// Where else the ground in a rectangle of a map shows. Changes nothing.
pub fn shared(bridge: &Bridge, zone: usize, r: (i32, i32, i32, i32)) -> Result<Outcome, Error> {
    let near = |c: i32, from: i32, n: i32| (c + 1) * TILES > from && c * TILES < from + n;
    let mut around = Around::new(bridge, zone)?;
    let mut ids = BTreeSet::new();
    for (cell, id) in cells(bridge, zone)? {
        if !(near(cell.0, r.0, r.2) && near(cell.1, r.1, r.3)) {
            continue;
        }
        ids.insert(id);
        let clip = |c: i32, from: i32, n: i32| {
            let from = from - c * TILES;
            (from.max(0), (from + n).min(TILES))
        };
        let ((x0, x1), (z0, z1)) = (clip(cell.0, r.0, r.2), clip(cell.1, r.1, r.3));
        let rect = tile_rect(x0, z0, x1 - x0, z1 - z0);
        for n in around.near(bridge, cell, &rect).unwrap_or_default() {
            if !n.cut(&around.read[&n.id].0).is_empty() {
                ids.insert(n.id);
            }
        }
    }
    let mut out = Outcome::default();
    let zones = world::zones(bridge)?;
    for v in zonemap::views(bridge)? {
        let used: Vec<usize> = v.own.into_iter().filter(|c| ids.contains(c)).collect();
        if !used.is_empty() {
            note(&mut out, zone, &zones[v.zone], &used);
        }
    }
    Ok(out)
}

/// Copies a rectangle of ground, model and tiles together, onto a map.
pub fn copy(bridge: &Bridge, c: &Copy) -> Result<Outcome, Error> {
    if c.w < 1 || c.h < 1 || c.w > 64 || c.h > 64 {
        return Err(refuse("copy between 1 and 64 tiles each way"));
    }
    let src = cells(bridge, c.from_zone)?;
    let mut sources: HashMap<usize, (Vec<u8>, Ground)> = HashMap::new();
    let mut around = Around::new(bridge, c.from_zone)?;
    let mut edit = Edit::new(bridge, c.zone)?;
    let up = (c.up * 65536.0).round();
    let planes = Planes::read(bridge);
    // Runs of tiles that stay in one chunk on both sides.
    let runs = |from: i32, to: i32, n: i32| {
        let mut out = Vec::new();
        let mut i = 0;
        while i < n {
            let left = (TILES - (from + i).rem_euclid(TILES))
                .min(TILES - (to + i).rem_euclid(TILES))
                .min(n - i);
            out.push((i, left));
            i += left;
        }
        out
    };
    struct Part {
        cell: (i32, i32),
        rect: Rect,
        polys: Vec<(Material, Vec<Point>)>,
    }
    let mut parts = Vec::new();
    for (j, h) in runs(c.z, c.to_z, c.h) {
        for (i, w) in runs(c.x, c.to_x, c.w) {
            let (sx, sz, dx, dz) = (c.x + i, c.z + j, c.to_x + i, c.to_z + j);
            let from_cell = (sx.div_euclid(TILES), sz.div_euclid(TILES));
            let &id = src
                .get(&from_cell)
                .ok_or_else(|| refuse("part of the copied ground is outside the map"))?;
            if let std::collections::hash_map::Entry::Vacant(e) = sources.entry(id) {
                let bytes = load(bridge, id)?;
                let ground = Ground::read(&bytes)?;
                ground.editable()?;
                e.insert((bytes, ground));
            }
            let (bytes, ground) = &sources[&id];
            let (sx, sz) = (sx.rem_euclid(TILES), sz.rem_euclid(TILES));
            let (lx, lz) = (dx.rem_euclid(TILES), dz.rem_euclid(TILES));
            let cell = (dx.div_euclid(TILES), dz.div_euclid(TILES));
            let from = tile_rect(sx, sz, w, h);
            let mut polys: Vec<_> = ground
                .cut(&from)
                .into_iter()
                .map(|(m, p)| (ground.materials[m].clone(), p))
                .collect();
            for n in around.near(bridge, from_cell, &from)? {
                polys.extend(n.cut(&around.read[&n.id].0));
            }
            let shift = [(lx - sx) as f64 * 65536.0, up, (lz - sz) as f64 * 65536.0];
            let target = edit.chunk(cell)?;
            if levels(bytes) != levels(&target.0) {
                return Err(refuse(
                    "one of the two maps has a second level of tiles, such as a bridge, and the other has not",
                ));
            }
            for tz in 0..h {
                for tx in 0..w {
                    for level in 0..levels(bytes) {
                        copy_tile(
                            planes.as_ref(),
                            bytes,
                            (sx + tx, sz + tz),
                            &mut target.0,
                            (lx + tx, lz + tz),
                            up as i64,
                            level,
                        )?;
                    }
                }
            }
            parts.push(Part {
                cell,
                rect: tile_rect(lx, lz, w, h),
                polys: polys
                    .into_iter()
                    .map(|(m, mut p)| {
                        for v in &mut p {
                            v.p = [0, 1, 2].map(|k| v.p[k] + shift[k]);
                        }
                        (m, p)
                    })
                    .collect(),
            });
        }
    }
    for p in &parts {
        edit.clear(p.cell, &p.rect, |_| true)?;
    }
    for p in parts {
        let ground = &mut edit.chunk(p.cell)?.1;
        // Walls on the edge that the ground there keeps are not doubled.
        let kept: Vec<Vec<[i64; 3]>> = ground
            .cut(&p.rect)
            .iter()
            .map(|(_, q)| corners(q))
            .collect();
        let mut by: Vec<(Material, Vec<Vec<Point>>)> = Vec::new();
        for (m, q) in p.polys {
            if kept.contains(&corners(&q)) {
                continue;
            }
            match by.iter_mut().find(|b| b.0 == m) {
                Some(b) => b.1.push(q),
                None => by.push((m, vec![q])),
            }
        }
        for (m, polys) in by {
            ground.add(&m, &polys)?;
        }
    }
    edit.finish(0)
}

fn corners(p: &[Point]) -> Vec<[i64; 3]> {
    let mut c: Vec<_> = p.iter().map(|v| v.p.map(|k| k.round() as i64)).collect();
    c.sort();
    c
}

/// The highest plane that covers a whole tile: `y = a x + b z + c`, and its
/// pieces.
type Plane = [f64; 3];
/// A piece's number and its outline.
type Piece = (usize, Vec<Point>);

fn surface(polys: &[Piece]) -> Option<(Plane, Vec<&Piece>)> {
    let mut planes: Vec<(Plane, f64, Vec<&Piece>)> = Vec::new();
    for part in polys {
        let n = normal(&part.1);
        if n[1] <= 0.0 || steep(&n) {
            continue;
        }
        let (a, b) = (-n[0] / n[1], -n[2] / n[1]);
        let v = part.1[0].p;
        let pl = [a, b, v[1] - a * v[0] - b * v[2]];
        let near = |q: &Plane| {
            part.1
                .iter()
                .all(|v| (q[0] * v.p[0] + q[1] * v.p[2] + q[2] - v.p[1]).abs() < 256.0)
        };
        match planes.iter_mut().find(|p| near(&p.0)) {
            Some(p) => {
                p.1 += n[1] / 2.0;
                p.2.push(part);
            }
            None => planes.push((pl, n[1] / 2.0, vec![part])),
        }
    }
    let tile = 65536.0 * 65536.0;
    planes.retain(|p| p.1 >= tile * 0.99);
    let mid = |p: &Plane, v: [f64; 3]| p[0] * v[0] + p[1] * v[2] + p[2];
    planes
        .into_iter()
        .max_by(|a, b| {
            let v = a.2[0].1[0].p;
            mid(&a.0, v).total_cmp(&mid(&b.0, v))
        })
        .map(|p| (p.0, p.2))
}

/// The polygons with their places in the list.
fn numbered(list: &[(Material, Vec<Point>)]) -> Vec<(usize, Vec<Point>)> {
    let p = list.iter().map(|(_, p)| p.clone());
    p.enumerate().collect()
}

/// Paints tiles with the surface of another tile of the map, and with its
/// terrain and flags when `kind_too` is set.
pub fn paint(
    bridge: &Bridge,
    zone: usize,
    sample: (i32, i32),
    tiles: &[(i32, i32)],
    kind_too: bool,
) -> Result<Outcome, Error> {
    let split_at = |t: (i32, i32)| {
        (
            (t.0.div_euclid(TILES), t.1.div_euclid(TILES)),
            (t.0.rem_euclid(TILES), t.1.rem_euclid(TILES)),
        )
    };
    let mut edit = Edit::new(bridge, zone)?;
    let (cell, at) = split_at(sample);
    let &id = edit
        .cells
        .get(&cell)
        .ok_or_else(|| refuse("pick a tile on the map"))?;
    let bytes = load(bridge, id)?;
    let attr = r32(
        &bytes,
        grid(&bytes, 0)? + (at.1 * TILES + at.0) as usize * 8 + 4,
    )?;
    let kind = kind_too.then_some((attr as u16, (attr >> 16) as u16 & 0x7FFF));
    let ground = Ground::read(&bytes)?;
    ground.editable()?;
    let rect = tile_rect(at.0, at.1, 1, 1);
    let mut shown: Vec<_> = ground
        .cut(&rect)
        .into_iter()
        .map(|(m, p)| (ground.materials[m].clone(), p))
        .collect();
    for n in edit.around.near(bridge, cell, &rect)? {
        shown.extend(n.cut(&edit.around.read[&n.id].0));
    }
    let polys = numbered(&shown);
    let none = || refuse("that tile has no single surface to paint with");
    let (_, parts) = surface(&polys).ok_or_else(none)?;
    let best = parts
        .iter()
        .max_by(|a, b| normal(&a.1)[1].total_cmp(&normal(&b.1)[1]))
        .ok_or_else(none)?;
    let material = shown[best.0].0.clone();
    // Texture coordinates as a flat map of the ground: uv = m (x, z, 1),
    // from the three points that lie furthest apart.
    let t = triangles(&best.1)
        .into_iter()
        .max_by(|a, b| normal(a)[1].total_cmp(&normal(b)[1]))
        .ok_or_else(none)?;
    let [p, q, r] = [t[0], t[1], t[2]];
    let (ax, az) = (q.p[0] - p.p[0], q.p[2] - p.p[2]);
    let (bx, bz) = (r.p[0] - p.p[0], r.p[2] - p.p[2]);
    let det = ax * bz - az * bx;
    if det == 0.0 {
        return Err(none());
    }
    // From here on in tiles of the whole map, so chunks line up.
    let base = |c: (i32, i32)| {
        [
            (c.0 * TILES + TILES / 2) as f64 * 65536.0,
            (c.1 * TILES + TILES / 2) as f64 * 65536.0,
        ]
    };
    let origin = base(cell);
    let map = [0, 1].map(|k| {
        let (da, db) = (q.uv[k] - p.uv[k], r.uv[k] - p.uv[k]);
        let gx = (da * bz - db * az) / det;
        let gz = (ax * db - bx * da) / det;
        let c = p.uv[k] - gx * (p.p[0] + origin[0]) - gz * (p.p[2] + origin[1]);
        [gx, gz, c]
    });
    // One shade for the whole surface: the sample's, halfway across it.
    let shade = p.shade.mix(&q.shade, 0.5).mix(&r.shade, 1.0 / 3.0);
    let size = [r16(&material.record, 0x20)?, r16(&material.record, 0x22)?];

    let mut skipped = 0;
    let mut writes = Vec::new();
    for &tile in tiles.iter().collect::<BTreeSet<_>>() {
        let (cell, at) = split_at(tile);
        if !edit.cells.contains_key(&cell) {
            continue;
        }
        let rect = tile_rect(at.0, at.1, 1, 1);
        let polys = numbered(&edit.drawn(cell, &rect)?);
        let Some((plane, _)) = surface(&polys) else {
            skipped += 1;
            continue;
        };
        let height = |x: f64, z: f64| plane[0] * x + plane[1] * z + plane[2];
        // What lies on the surface goes with it: up to two world units.
        edit.clear(cell, &rect, |p| {
            let n = normal(p);
            n[1] > 0.0
                && !steep(&n)
                && p.iter()
                    .all(|v| (v.p[1] - height(v.p[0], v.p[2])).abs() <= 2.0 * 4096.0)
        })?;
        let origin = base(cell);
        let [x0, z0, x1, z1] = rect;
        let mut quad: Vec<Point> = [(x0, z0), (x0, z1), (x1, z1), (x1, z0)]
            .iter()
            .map(|&(x, z)| Point {
                p: [x, height(x, z), z],
                uv: map.map(|m| m[0] * (x + origin[0]) + m[1] * (z + origin[1]) + m[2]),
                shade,
            })
            .collect();
        for (k, side) in size.iter().enumerate() {
            // Two whole textures (16 units a texel) change nothing, also
            // when it is mirrored.
            let step = (side * 32) as f64;
            if step > 0.0 {
                let off = (quad[0].uv[k] / step).round() * step;
                quad.iter_mut().for_each(|v| v.uv[k] -= off);
            }
        }
        edit.chunk(cell)?.1.add(&material, &[quad])?;
        if let Some((terrain, flags)) = kind {
            writes.push((tile.0 as usize, tile.1 as usize, terrain, flags));
        }
    }
    if edit.open.is_empty() || skipped == tiles.len() {
        return Err(refuse("no single surface covers these tiles"));
    }
    let out = edit.finish(skipped)?;
    if !writes.is_empty() {
        zonemap::write_tiles(bridge, zone, &writes)?;
    }
    Ok(out)
}

/// Puts map pieces back as they were.
pub fn restore(bridge: &Bridge, before: &[Before]) -> Result<(), Error> {
    for b in before {
        Ground::read(&b.bytes)?;
        let m = Member {
            arc: CHUNKS,
            index: b.chunk,
        };
        catalog::write_member(bridge, m, &b.bytes)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rom::Rom;

    /// The surface of each material: its area and the sum of its normals.
    fn areas(g: &Ground) -> BTreeMap<String, [f64; 4]> {
        let mut out: BTreeMap<String, [f64; 4]> = BTreeMap::new();
        let all = [
            f64::MIN / 4.0,
            f64::MIN / 4.0,
            f64::MAX / 4.0,
            f64::MAX / 4.0,
        ];
        for (m, p) in g.cut(&all) {
            let n = normal(&p).map(|c| c / 8192.0 / 4096.0);
            let a = out.entry(text(&g.materials[m].name)).or_default();
            a[0] += (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            (0..3).for_each(|k| a[k + 1] += n[k]);
        }
        out
    }

    /// Cutting a piece out of every map and putting it back in the same
    /// place leaves the same surfaces.
    #[test]
    fn a_piece_put_back_changes_nothing() {
        let Some(rom) = std::env::var_os("KENON_ROM") else {
            return;
        };
        let b = Bridge::new(Rom::open(rom.as_ref()).unwrap());
        let (mut done, mut worst, mut bigger) = (0, 0.0f64, 0);
        for index in 0..b.base_archive(CHUNKS).unwrap().len() {
            let bytes = load(&b, index).unwrap();
            let mut g = Ground::read(&bytes).unwrap();
            if g.editable().is_err() {
                continue;
            }
            let before = areas(&g);
            let rect = tile_rect(5, 7, 11, 9);
            let parts = g.cut(&rect);
            g.erase(&rect, |_| true).unwrap();
            let kept: Vec<_> = g.cut(&rect).iter().map(|(_, q)| corners(q)).collect();
            let materials = g.materials.clone();
            for (m, p) in parts {
                if !kept.contains(&corners(&p)) {
                    g.add(&materials[m], &[p]).unwrap();
                }
            }
            assert_eq!(g.materials, materials, "piece {index}");
            let new = g.write(&bytes).unwrap();
            bigger = bigger.max(new.len().saturating_sub(bytes.len()));
            let after = areas(&Ground::read(&new).unwrap());
            for (name, a) in &before {
                let c = after.get(name).copied().unwrap_or_default();
                for k in 0..4 {
                    let off = (a[k] - c[k]).abs() / a[0].max(256.0);
                    if off > 0.01 {
                        println!("piece {index} {name}: {a:?} {c:?}");
                    }
                    worst = worst.max(off);
                }
            }
            done += 1;
        }
        println!("{done} pieces, worst difference {worst:.5}, at most {bigger} bytes larger");
        assert!(worst < 0.01);
    }
}
