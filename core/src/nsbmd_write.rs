//! Writes NSBMD models (BMD0: an MDL0 block, and a TEX0 block when the file
//! carries its own textures) and rebuilds texture sets (BTX0).
//!
//! The records follow what the game's 3D library reads (aletheia
//! `nns_g3d_sbc.c`, `nns_g3d_tex.c`, `nns_g3d_res.c`) and the values the
//! building models of the ROM hold. The layout is in the header comment of
//! `nsbmd.rs`. What that one leaves out:
//!
//! ```text
//! dictionary  n + 1 nodes of 4 bytes: the bit a node tests, the node for a
//!             clear bit, the node for a set bit, the entry. Node 0 is the
//!             root (bit 127). Numbered from the root, clear side first
//! model info  at 0x14: u8 command kind, scaling rule, texture matrix mode,
//!             nodes, materials, shapes, first free matrix slot, 0; fx32
//!             position scale and its inverse; u16 vertices, polygons,
//!             triangles, quads; the box as fx16 x, y, z, width, height,
//!             depth; fx32 box scale and its inverse
//! material    u16 0, u16 size, colors, polygon attributes and their mask,
//!             texture parameters and their mask, u16 palette base, u16
//!             flags, u16 width, u16 height, fx32 1.0 twice. The library
//!             divides by the width and height, so they are the texture's
//! shape       u16 0, u16 size, u32 what the list sets (1 normal, 2 color,
//!             4 texture coordinates), u32 list offset, u32 list size
//! TEX0        sizes in 8-byte units at 0x0C (texels) and 0x30 (palettes),
//!             the palette dictionary's offset at 0x34
//! ```

use crate::g3d::Format;
use crate::nsbmd::{Cull, Triangle, Vertex};

fn rd16(b: &[u8], at: usize) -> Option<usize> {
    b.get(at..at + 2)
        .map(|x| u16::from_le_bytes([x[0], x[1]]) as usize)
}

fn rd32(b: &[u8], at: usize) -> Option<usize> {
    b.get(at..at + 4)
        .map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]) as usize)
}

fn p16(b: &mut Vec<u8>, v: usize) {
    b.extend_from_slice(&(v as u16).to_le_bytes());
}

fn p32(b: &mut Vec<u8>, v: u32) {
    b.extend_from_slice(&v.to_le_bytes());
}

fn set32(b: &mut [u8], at: usize, v: usize) {
    b[at..at + 4].copy_from_slice(&(v as u32).to_le_bytes());
}

fn set16(b: &mut [u8], at: usize, v: usize) {
    b[at..at + 2].copy_from_slice(&(v as u16).to_le_bytes());
}

fn align(b: &mut Vec<u8>, n: usize) {
    while !b.len().is_multiple_of(n) {
        b.push(0);
    }
}

/// A resource name: up to 16 bytes, zero filled.
pub type Name = [u8; 16];

pub fn name(s: &str) -> Name {
    let mut out = [0u8; 16];
    for (o, c) in out.iter_mut().zip(s.bytes()) {
        *o = c;
    }
    out
}

fn bit(k: &Name, i: usize) -> bool {
    k[i >> 3] >> (i & 7) & 1 != 0
}

/// The search tree of a dictionary: (bit, clear side, set side, entry).
fn tree(names: &[Name]) -> Vec<[u8; 4]> {
    // bit, left, right, entry
    let mut nodes: Vec<(i32, [usize; 2], usize)> = vec![(127, [0, 0], 0)];
    let mut keys: Vec<Name> = vec![[0; 16]];
    for (entry, k) in names.iter().enumerate() {
        let descend = |nodes: &[(i32, [usize; 2], usize)], limit: i32| {
            let (mut p, mut x) = (0, nodes[0].1[0]);
            while nodes[p].0 > nodes[x].0 && nodes[x].0 > limit {
                p = x;
                x = nodes[x].1[bit(k, nodes[x].0 as usize) as usize];
            }
            (p, x)
        };
        let (_, near) = descend(&nodes, -1);
        let Some(b) = (0..128).rev().find(|&b| bit(k, b) != bit(&keys[near], b)) else {
            continue; // the name is there already
        };
        let (p, x) = descend(&nodes, b as i32);
        let i = nodes.len();
        let sides = if bit(k, b) { [x, i] } else { [i, x] };
        nodes.push((b as i32, sides, entry));
        keys.push(*k);
        let side = p != 0 && bit(k, nodes[p].0 as usize);
        nodes[p].1[side as usize] = i;
    }
    let mut order = vec![0];
    let mut stack = vec![(nodes[0].1[0], 128)];
    while let Some((i, above)) = stack.pop() {
        if nodes[i].0 >= above || i == 0 {
            continue;
        }
        order.push(i);
        stack.push((nodes[i].1[1], nodes[i].0));
        stack.push((nodes[i].1[0], nodes[i].0));
    }
    let mut place = vec![0u8; nodes.len()];
    for (new, &old) in order.iter().enumerate() {
        place[old] = new as u8;
    }
    order
        .iter()
        .map(|&o| {
            let (b, s, e) = nodes[o];
            [b as u8, place[s[0]], place[s[1]], e as u8]
        })
        .collect()
}

/// A dictionary of `names` with a record each (all the same size).
pub fn dictionary(names: &[Name], records: &[Vec<u8>]) -> Vec<u8> {
    let n = names.len();
    let entry = records.first().map_or(4, Vec::len);
    let mut b = vec![0, n as u8];
    p16(&mut b, 8 + (n + 1) * 4 + 4 + n * entry + n * 16);
    p16(&mut b, 8);
    p16(&mut b, 8 + (n + 1) * 4);
    for t in tree(names) {
        b.extend(t);
    }
    p16(&mut b, entry);
    p16(&mut b, 4 + n * entry);
    for r in records {
        b.extend(r);
    }
    for k in names {
        b.extend(k);
    }
    b
}

/// The names and records of a dictionary, and its size.
pub fn read_dictionary(b: &[u8], at: usize) -> Option<(Vec<Name>, Vec<Vec<u8>>, usize)> {
    let n = *b.get(at + 1)? as usize;
    let size = rd16(b, at + 2)?;
    let sub = at + rd16(b, at + 6)?;
    if *b.get(at)? != 0 || sub != at + 8 + (n + 1) * 4 {
        return None;
    }
    let entry = rd16(b, sub)?;
    let names = sub + rd16(b, sub + 2)?;
    let mut out = (Vec::new(), Vec::new(), size);
    for i in 0..n {
        out.0.push(
            b.get(names + i * 16..names + i * 16 + 16)?
                .try_into()
                .ok()?,
        );
        out.1.push(
            b.get(sub + 4 + i * entry..sub + 4 + (i + 1) * entry)?
                .to_vec(),
        );
    }
    Some(out)
}

/// What a material takes over from one of the game's.
#[derive(Debug, Clone)]
pub struct Keep {
    /// The start of the material's record: colors, light, polygon and
    /// texture settings.
    pub record: Vec<u8>,
    /// The game's lights color it, by the normals.
    pub lit: bool,
}

/// A material to write.
#[derive(Debug, Clone)]
pub struct MatOut {
    pub name: String,
    /// Texture and palette names, and the texture's size.
    pub texture: Option<(String, String, usize, usize)>,
    pub cull: Cull,
    /// 1 to 31 (31 is opaque).
    pub alpha: u8,
    pub repeat: [bool; 2],
    pub flip: [bool; 2],
    /// Settings taken over from a material of the game. `cull` and `alpha`
    /// are written over them.
    pub keep: Option<Keep>,
    /// The game's fog covers it (without `keep`).
    pub fog: bool,
    /// Its list starts with a texture matrix (12 numbers from the third word
    /// on), which the game can change.
    pub slides: bool,
}

/// The triangles of one material, in world units (16 to a tile). Texture
/// coordinates are in texels.
#[derive(Debug, Clone)]
pub struct ShapeOut {
    pub material: usize,
    pub triangles: Vec<Triangle>,
    /// Two triangles in a row that make a flat piece of four corners are
    /// written as one: half the polygons, a third fewer corners.
    pub quads: bool,
    /// How many triangles each of the pieces at the end of `triangles` has
    /// that the game can leave out: before each its list sets the polygon
    /// settings (command 0x29) again, and once more after the last.
    pub pieces: Vec<usize>,
    /// How many layers lie over it that the DS cannot tell from it, as it
    /// draws corners at whole pixels: it is drawn that much deeper.
    pub deep: u8,
}

/// What a layer is deeper, in 4096ths. A place a depth of `d` away gets
/// `d * d * DEEPER / 4096` farther, a pixel of level ground at any distance
/// for a camera three units and more above it.
const DEEPER: u32 = 6;

impl ShapeOut {
    /// The triangles that are always drawn, then each piece's.
    fn groups(&self) -> Vec<&[Triangle]> {
        let mut rest = &self.triangles[..];
        let (always, pieces) = rest.split_at(rest.len() - self.pieces.iter().sum::<usize>());
        rest = pieces;
        let mut out = vec![always];
        for &n in &self.pieces {
            let (one, more) = rest.split_at(n);
            out.push(one);
            rest = more;
        }
        out
    }

    /// How many polygons the DS draws for it.
    pub fn polygons(&self) -> usize {
        let (four, three) = count(self);
        four + three
    }
}

/// The corners of the four-sided piece `a` and `b` make: `a` and `b` share
/// their first corner and a side, and the piece bulges nowhere inwards.
fn quad(a: &Triangle, b: &Triangle) -> Option<[Vertex; 4]> {
    let same = |p: &Vertex, q: &Vertex| (p.pos, p.uv, p.color) == (q.pos, q.uv, q.color);
    if !same(&a[0], &b[0]) || !same(&a[2], &b[1]) {
        return None;
    }
    let q = [a[0], a[1], a[2], b[2]];
    let cross = |i: usize| {
        let [p, c, n] = [q[(i + 3) % 4].pos, q[i].pos, q[(i + 1) % 4].pos];
        let u: [f32; 3] = std::array::from_fn(|k| c[k] - p[k]);
        let v: [f32; 3] = std::array::from_fn(|k| n[k] - c[k]);
        [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ]
    };
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let n: [[f32; 3]; 4] = std::array::from_fn(cross);
    // Every corner turns the same way, within 25 degrees of one plane.
    let flat = |i: usize| dot(n[0], n[i]) > 0.9 * (dot(n[0], n[0]) * dot(n[i], n[i])).sqrt();
    (dot(n[0], n[0]) > 0.0 && (1..4).all(flat)).then_some(q)
}

/// How many four-sided pieces and other triangles a shape has.
fn count(s: &ShapeOut) -> (usize, usize) {
    s.groups()
        .into_iter()
        .map(|g| pieces(g, s.quads))
        .fold((0, 0), |n, (q, t)| (n.0 + q.len(), n.1 + t.len()))
}

/// The four-sided pieces of a run of triangles, and the other triangles.
fn pieces(mut rest: &[Triangle], quads: bool) -> (Vec<[Vertex; 4]>, Vec<Triangle>) {
    let (mut four, mut three) = (Vec::new(), Vec::new());
    while let [a, tail @ ..] = rest {
        rest = tail;
        match tail.first().filter(|_| quads).and_then(|b| quad(a, b)) {
            Some(q) => {
                four.push(q);
                rest = &tail[1..];
            }
            None => three.push(*a),
        }
    }
    (four, three)
}

/// The largest coordinate a list can hold is just under 8.
const FX_LIMIT: f32 = 32767.0 / 4096.0;

/// The smallest power of two (at least 1) that brings `reach` in range.
fn scale_for(reach: f32) -> Option<f32> {
    (0..=12)
        .map(|k| (1u32 << k) as f32)
        .find(|s| reach / s <= FX_LIMIT)
}

fn fx(v: f32) -> i32 {
    (v * 4096.0).round() as i32
}

/// Packs GX commands four to a word.
#[derive(Default)]
struct List {
    out: Vec<u8>,
    ops: Vec<u8>,
    args: Vec<u32>,
}

impl List {
    fn put(&mut self, op: u8, args: &[u32]) {
        self.ops.push(op);
        self.args.extend(args);
        if self.ops.len() == 4 {
            self.flush();
        }
    }

    fn flush(&mut self) {
        if self.ops.is_empty() {
            return;
        }
        self.ops.resize(4, 0);
        self.out.append(&mut self.ops);
        for a in self.args.drain(..) {
            self.out.extend(a.to_le_bytes());
        }
    }
}

fn pair(a: i32, b: i32) -> u32 {
    (a as i16 as u16 as u32) | (b as i16 as u16 as u32) << 16
}

/// A list of separate triangles and four-sided pieces with texture
/// coordinates, and normals or colors.
fn display_list(s: &ShapeOut, scale: f32, mat: &MatOut) -> Vec<u8> {
    let lit = mat.keep.as_ref().is_some_and(|k| k.lit);
    let mut l = List::default();
    if mat.slides {
        l.put(0x10, &[3]);
        l.put(0x17, &[0x1000, 0, 0, 0, 0x1000, 0, 0, 0, 0, 0, 0, 0]);
        l.put(0x10, &[2]);
        l.put(0, &[]);
    }
    if s.deep > 0 {
        // The game's projection with a share of the distance added to w.
        let mut m = [0u32; 16];
        for i in 0..4 {
            m[i * 5] = 0x1000;
        }
        m[11] = DEEPER * s.deep as u32;
        l.put(0x10, &[0]);
        l.put(0x11, &[]);
        l.put(0x18, &m);
        l.put(0x10, &[2]);
    }
    for (i, group) in s.groups().into_iter().enumerate() {
        if i > 0 {
            l.put(0x29, &[polygon(mat)]);
        }
        let (four, three) = pieces(group, s.quads);
        if !three.is_empty() {
            corners(&mut l, 0, three.as_flattened(), scale, lit);
        }
        if !four.is_empty() {
            corners(&mut l, 1, four.as_flattened(), scale, lit);
        }
    }
    if !s.pieces.is_empty() {
        l.put(0x29, &[polygon(mat)]);
    }
    if s.deep > 0 {
        l.put(0x10, &[0]);
        l.put(0x12, &[1]);
        l.put(0x10, &[2]);
    }
    l.flush();
    l.out
}

fn corners(l: &mut List, kind: u32, corners: &[Vertex], scale: f32, lit: bool) {
    l.put(0x40, &[kind]);
    let mut last: (Option<u32>, Option<u32>) = (None, None);
    for v in corners {
        let c = v.color.iter().enumerate().fold(0, |c, (i, x)| {
            c | ((x.clamp(0.0, 1.0) * 31.0).round() as u32) << (i * 5)
        });
        let c = if lit {
            v.normal.iter().enumerate().fold(0, |c, (i, x)| {
                let n = (x * 512.0).round().clamp(-512.0, 511.0) as i32;
                c | (n as u32 & 0x3FF) << (i * 10)
            })
        } else {
            c
        };
        if last.0 != Some(c) {
            l.put(if lit { 0x21 } else { 0x20 }, &[c]);
            last.0 = Some(c);
        }
        let uv = pair(
            (v.uv[0] * 16.0).round() as i32,
            (v.uv[1] * 16.0).round() as i32,
        );
        if last.1 != Some(uv) {
            l.put(0x22, &[uv]);
            last.1 = Some(uv);
        }
        let p = v.pos.map(|x| fx(x / scale));
        l.put(0x23, &[pair(p[0], p[1]), pair(p[2], 0)]);
    }
    l.put(0x41, &[]);
}

/// The bounds of every vertex.
pub fn bounds(shapes: &[ShapeOut]) -> ([f32; 3], [f32; 3]) {
    let mut out = ([f32::MAX; 3], [f32::MIN; 3]);
    for v in shapes.iter().flat_map(|s| s.triangles.iter().flatten()) {
        for k in 0..3 {
            out.0[k] = out.0[k].min(v.pos[k]);
            out.1[k] = out.1[k].max(v.pos[k]);
        }
    }
    out
}

/// A model resource with one node. Every shape is drawn once.
fn model(mats: &[MatOut], shapes: &[ShapeOut]) -> Result<Vec<u8>, String> {
    if mats.is_empty() || shapes.is_empty() || shapes.iter().any(|s| s.triangles.is_empty()) {
        return Err("the mesh has no triangles".into());
    }
    if mats.len() > 64 || shapes.len() > 64 {
        return Err("a model can have at most 64 materials here".into());
    }
    let (lo, hi) = bounds(shapes);
    let reach = lo.iter().chain(&hi).fold(0f32, |m, v| m.max(v.abs()));
    let size = (0..3).fold(0f32, |m, k| m.max(hi[k] - lo[k]));
    let too_big = || "the mesh is too large for the game's numbers".to_string();
    let scale = scale_for(reach).ok_or_else(too_big)?;
    // A corner is rounded down and the size up, so the box holds everything.
    let box_scale = scale_for(reach.max(size) * 1.001).ok_or_else(too_big)?;
    let (four, three) = shapes
        .iter()
        .map(count)
        .fold((0, 0), |n, m| (n.0 + m.0, n.1 + m.1));
    let points = four * 4 + three * 3;
    if points > 0xFFFF {
        return Err("the mesh has too many triangles for one model".into());
    }

    let mut b = vec![0u8; 0x14];
    b.extend([0, 0, 0, 1, mats.len() as u8, shapes.len() as u8, 0, 0]);
    p32(&mut b, fx(scale) as u32);
    p32(&mut b, fx(1.0 / scale) as u32);
    for v in [points, four + three, three, four] {
        p16(&mut b, v);
    }
    let corner = lo.map(|v| (v / box_scale * 4096.0).floor() as i32);
    for v in corner {
        p16(&mut b, v as u16 as usize);
    }
    for k in 0..3 {
        let far = (hi[k] / box_scale * 4096.0).ceil() as i32;
        p16(&mut b, (far - corner[k]) as usize);
    }
    p32(&mut b, fx(box_scale) as u32);
    p32(&mut b, fx(1.0 / box_scale) as u32);

    // One node that does not move anything.
    b.extend(dictionary(
        &[name("import")],
        &[0x28u32.to_le_bytes().to_vec()],
    ));
    b.extend([0x07, 0xF8, 0x00, 0x10]);

    // Commands: the node, then each shape with its material.
    let at = b.len();
    set32(&mut b, 4, at);
    b.extend([0x06, 0, 0, 0, 0x02, 0, 1, 0x0B]);
    for (i, s) in shapes.iter().enumerate() {
        b.extend([0x04, s.material as u8, 0x05, i as u8]);
    }
    b.extend([0x2B, 0x01]);
    align(&mut b, 4);

    let at = b.len();
    set32(&mut b, 8, at);
    b.extend(materials(mats));

    let at = b.len();
    set32(&mut b, 12, at);
    let names: Vec<Name> = (0..shapes.len())
        .map(|i| name(&format!("polygon{i}")))
        .collect();
    let lists: Vec<Vec<u8>> = shapes
        .iter()
        .map(|s| display_list(s, scale, &mats[s.material]))
        .collect();
    let first = dictionary(&names, &vec![vec![0; 4]; names.len()]).len();
    let mut records = Vec::new();
    let mut heads = Vec::new();
    let mut list_at = first + 16 * lists.len();
    for (i, l) in lists.iter().enumerate() {
        let head = first + 16 * i;
        records.push((head as u32).to_le_bytes().to_vec());
        p16(&mut heads, 0);
        p16(&mut heads, 16);
        let lit = mats[shapes[i].material]
            .keep
            .as_ref()
            .is_some_and(|k| k.lit);
        p32(&mut heads, if lit { 5 } else { 6 });
        p32(&mut heads, (list_at - head) as u32);
        p32(&mut heads, l.len() as u32);
        list_at += l.len();
    }
    b.extend(dictionary(&names, &records));
    b.extend(heads);
    for l in lists {
        b.extend(l);
    }
    let end = b.len();
    set32(&mut b, 0, end);
    set32(&mut b, 0x10, end);
    Ok(b)
}

/// A material's polygon settings.
fn polygon(m: &MatOut) -> u32 {
    let cull = match m.cull {
        Cull::Neither => 0,
        Cull::Back => 1,
        Cull::Front => 2,
        Cull::Both => 3,
    };
    match m.keep.as_ref().and_then(|k| rd32(&k.record, 0x0C)) {
        Some(v) => v as u32 & !0x001F_00C0 | cull << 6 | (m.alpha as u32) << 16,
        // (a face that goes on past the far plane is cut there, not left out)
        None => 0x1000 | (m.fog as u32) << 15 | cull << 6 | (m.alpha.clamp(1, 31) as u32) << 16,
    }
}

/// The material block: the pairings of textures and palettes with the
/// materials that use them, then the materials.
fn materials(mats: &[MatOut]) -> Vec<u8> {
    let mut pairs: [Vec<(Name, Vec<u8>)>; 2] = Default::default();
    for (i, m) in mats.iter().enumerate() {
        let Some((t, p, ..)) = &m.texture else {
            continue;
        };
        for (list, n) in pairs.iter_mut().zip([t, p]) {
            let n = name(n);
            match list.iter_mut().find(|(k, _)| *k == n) {
                Some((_, ids)) => ids.push(i as u8),
                None => list.push((n, vec![i as u8])),
            }
        }
    }
    let names: Vec<Name> = mats.iter().map(|m| name(&m.name)).collect();
    let size = |n: usize| 8 + (n + 1) * 4 + 4 + n * 20;
    let tex_at = 4 + size(mats.len());
    let pal_at = tex_at + size(pairs[0].len());
    let mut lists = Vec::new();
    let lists_at = pal_at + size(pairs[1].len());
    let dicts = pairs.map(|list| {
        let mut recs = Vec::new();
        for (_, ids) in &list {
            let mut r = Vec::new();
            p16(&mut r, lists_at + lists.len());
            r.extend([ids.len() as u8, 0]);
            recs.push(r);
            lists.extend(ids);
        }
        dictionary(&list.iter().map(|l| l.0).collect::<Vec<_>>(), &recs)
    });
    align(&mut lists, 4);
    let mat_at = lists_at + lists.len();
    let recs: Vec<Vec<u8>> = (0..mats.len())
        .map(|i| ((mat_at + i * 44) as u32).to_le_bytes().to_vec())
        .collect();
    let mut b = Vec::new();
    p16(&mut b, tex_at);
    p16(&mut b, pal_at);
    b.extend(dictionary(&names, &recs));
    for d in dicts {
        b.extend(d);
    }
    b.extend(lists);
    for m in mats {
        p16(&mut b, 0);
        p16(&mut b, 44);
        let kept = |at: usize| m.keep.as_ref().and_then(|k| rd32(&k.record, at));
        // The vertex colors are the surface's (as most buildings have it).
        p32(&mut b, kept(4).unwrap_or(0x8000) as u32);
        p32(&mut b, kept(8).unwrap_or(0) as u32);
        p32(&mut b, polygon(m));
        p32(&mut b, kept(0x10).unwrap_or(0x3F1F_F8FF) as u32);
        let wrap = [m.repeat[0], m.repeat[1], m.flip[0], m.flip[1]];
        p32(
            &mut b,
            wrap.iter().enumerate().fold(
                kept(0x14).unwrap_or(0) as u32 & !0xC00F_0000 | (m.slides as u32) << 30,
                |v, (i, &on)| v | (on as u32) << (16 + i),
            ),
        );
        p32(&mut b, kept(0x18).unwrap_or(0xFFFF_FFFF) as u32);
        p16(&mut b, 0);
        // No scale, turn or shift of the texture follows the record: the
        // coordinates have it in them.
        p16(&mut b, kept(0x1C).map_or(0x1FCE, |v| (v >> 16 | 0x0E) & !1));
        let (w, h) = m.texture.as_ref().map_or((8, 8), |t| (t.2, t.3));
        p16(&mut b, w);
        p16(&mut b, h);
        p32(&mut b, 0x1000);
        p32(&mut b, 0x1000);
    }
    b
}

/// A paletted texture: 16 or 256 colors, or few colors with steps of
/// transparency.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TexOut {
    pub name: String,
    pub palette: String,
    pub width: usize,
    pub height: usize,
    /// `Pal16`, `Pal256`, `A3i5` or `A5i3`.
    pub format: Format,
    /// Color 0 is transparent.
    pub color0: bool,
    /// One index a pixel, with the transparency above it.
    pub pixels: Vec<u8>,
    /// As many as the format has (BGR555).
    pub colors: Vec<u16>,
}

impl TexOut {
    /// The texel bytes as the DS keeps them.
    pub(crate) fn texels(&self) -> Vec<u8> {
        if self.format != Format::Pal16 {
            return self.pixels.clone();
        }
        self.pixels
            .chunks(2)
            .map(|p| p[0] & 15 | (p.get(1).unwrap_or(&0) & 15) << 4)
            .collect()
    }
}

/// The formats of a `TexOut`, by the DS's numbers.
const FORMATS: [(usize, Format); 4] = [
    (1, Format::A3i5),
    (3, Format::Pal16),
    (4, Format::Pal256),
    (6, Format::A5i3),
];

/// A TEX0 block in parts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TexSet {
    head: Vec<u8>,
    textures: (Vec<Name>, Vec<Vec<u8>>),
    palettes: (Vec<Name>, Vec<Vec<u8>>),
    texels: Vec<u8>,
    colors: Vec<u8>,
}

impl TexSet {
    pub fn empty() -> Self {
        let mut head = vec![0u8; 0x3C];
        head[..4].copy_from_slice(b"TEX0");
        head[0x0E] = 0x3C;
        head[0x1E] = 0x3C;
        TexSet {
            head,
            textures: Default::default(),
            palettes: Default::default(),
            texels: Vec::new(),
            colors: Vec::new(),
        }
    }

    /// Takes a block apart. `None` for one that would not come out the same
    /// when put together again.
    pub fn parse(b: &[u8]) -> Option<Self> {
        let size = rd32(b, 4)?;
        let b = b.get(..size)?;
        let (tn, tr, ts) = read_dictionary(b, 0x3C)?;
        if rd16(b, 0x34)? != 0x3C + ts {
            return None;
        }
        let (pn, pr, _) = read_dictionary(b, 0x3C + ts)?;
        let (tex, pal) = (rd32(b, 0x14)?, rd32(b, 0x38)?);
        let set = TexSet {
            head: b.get(..0x3C)?.to_vec(),
            textures: (tn, tr),
            palettes: (pn, pr),
            texels: b.get(tex..pal)?.to_vec(),
            colors: b.get(pal..)?.to_vec(),
        };
        (set.write() == b).then_some(set)
    }

    pub fn write(&self) -> Vec<u8> {
        let mut b = self.head.clone();
        b.extend(dictionary(&self.textures.0, &self.textures.1));
        let pal_dict = b.len();
        b.extend(dictionary(&self.palettes.0, &self.palettes.1));
        let tex = b.len();
        b.extend(&self.texels);
        let pal = b.len();
        b.extend(&self.colors);
        let end = b.len();
        set32(&mut b, 4, end);
        set16(&mut b, 0x0C, self.texels.len() / 8);
        set32(&mut b, 0x14, tex);
        set32(&mut b, 0x24, pal);
        set32(&mut b, 0x28, pal);
        set16(&mut b, 0x30, self.colors.len() / 8);
        set16(&mut b, 0x34, pal_dict);
        set32(&mut b, 0x38, pal);
        b
    }

    pub fn has(&self, n: &str) -> bool {
        let n = name(n);
        self.textures.0.contains(&n) || self.palettes.0.contains(&n)
    }

    pub fn names(&self) -> &[Name] {
        &self.textures.0
    }

    /// Texel and palette bytes.
    pub fn bytes(&self) -> (usize, usize) {
        (self.texels.len(), self.colors.len())
    }

    /// Adds a texture and its palette behind the others.
    pub fn add(&mut self, t: &TexOut) -> Result<(), String> {
        let log = |n: usize| {
            (0..8)
                .find(|k| 8usize << k == n)
                .ok_or_else(|| format!("texture {} is not 8 to 1024 pixels wide and high", t.name))
        };
        let (w, h) = (log(t.width)?, log(t.height)?);
        let format = FORMATS
            .iter()
            .find(|f| f.1 == t.format)
            .ok_or_else(|| format!("texture {} has a format kenon does not write", t.name))?
            .0;
        if self.has(&t.name) || self.has(&t.palette) {
            return Err(format!("there is already a texture called {}", t.name));
        }
        if self.textures.0.len() >= 254 || self.palettes.0.len() >= 254 {
            return Err("the texture set is full".into());
        }
        align(&mut self.texels, 8);
        // The game halves the offset of a 16 or 256 color palette.
        align(&mut self.colors, 16);
        let (at, pal) = (self.texels.len() / 8, self.colors.len() / 8);
        self.texels.extend(t.texels());
        for c in &t.colors {
            self.colors.extend(c.to_le_bytes());
        }
        if self.texels.len() / 8 > 0xFFFF || self.colors.len() / 8 > 0xFFFF {
            return Err("the textures are too large for one set".into());
        }
        let mut r = Vec::new();
        p16(&mut r, at);
        p16(
            &mut r,
            w << 4 | h << 7 | format << 10 | (t.color0 as usize) << 13,
        );
        p32(
            &mut r,
            0x8000_0000 | (t.height as u32) << 11 | t.width as u32,
        );
        self.textures.0.push(name(&t.name));
        self.textures.1.push(r);
        let mut r = Vec::new();
        p16(&mut r, pal);
        p16(&mut r, 0);
        self.palettes.0.push(name(&t.palette));
        self.palettes.1.push(r);
        Ok(())
    }

    /// The textures `add` made whose name starts with `prefix`, to add them
    /// to another set.
    pub fn taken(&self, prefix: &str) -> Vec<TexOut> {
        let text = |n: &Name| {
            let end = n.iter().position(|&c| c == 0).unwrap_or(n.len());
            String::from_utf8_lossy(&n[..end]).into_owned()
        };
        let one = |i: usize| {
            let t = text(&self.textures.0[i]);
            let palette = format!("{t}_pl");
            let j = self.palettes.0.iter().position(|n| text(n) == palette)?;
            let (r, p) = (&self.textures.1[i], &self.palettes.1[j]);
            let v = rd16(r, 2)?;
            let format = FORMATS.iter().find(|f| f.0 == v >> 10 & 7)?.1;
            let wide = format != Format::Pal16;
            let (width, height) = (8usize << (v >> 4 & 7), 8usize << (v >> 7 & 7));
            let at = rd16(r, 0)? * 8;
            let len = width * height / if wide { 1 } else { 2 };
            let data = self.texels.get(at..at + len)?;
            let pixels = if wide {
                data.to_vec()
            } else {
                data.iter().flat_map(|b| [b & 15, b >> 4]).collect()
            };
            let at = rd16(p, 0)? * 8;
            let colors = self.colors.get(at..at + format.colors() * 2)?;
            Some(TexOut {
                name: t,
                palette,
                width,
                height,
                format,
                color0: v >> 13 & 1 != 0,
                pixels,
                colors: colors
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|c| u16::from_le_bytes([c[0], c[1]]))
                    .collect(),
            })
        };
        (0..self.textures.0.len())
            .filter(|&i| self.textures.0[i].starts_with(prefix.as_bytes()))
            .filter_map(one)
            .collect()
    }

    /// Takes away the textures whose name starts with `prefix`, with their
    /// palettes and data. Only for textures `add` made: each has data of its
    /// own, in whole 16-byte steps, so the rest moves up unchanged.
    pub fn remove(&mut self, prefix: &str) {
        fn cut(dict: &mut (Vec<Name>, Vec<Vec<u8>>), data: &mut Vec<u8>, i: usize, len: usize) {
            dict.0.remove(i);
            let r = dict.1.remove(i);
            let at = rd16(&r, 0).unwrap_or(0) * 8;
            data.drain(at..(at + len).min(data.len()));
            for r in &mut dict.1 {
                let o = rd16(r, 0).unwrap_or(0);
                if o * 8 > at {
                    set16(r, 0, o - len / 8);
                }
            }
        }
        let p = prefix.as_bytes();
        while let Some(i) = self.textures.0.iter().position(|n| n.starts_with(p)) {
            let v = rd16(&self.textures.1[i], 2).unwrap_or(0);
            let format = FORMATS
                .iter()
                .find(|f| f.0 == v >> 10 & 7)
                .map_or(Format::Pal16, |f| f.1);
            let area = (8usize << (v >> 4 & 7)) * (8usize << (v >> 7 & 7));
            cut(
                &mut self.textures,
                &mut self.texels,
                i,
                if format == Format::Pal16 {
                    area / 2
                } else {
                    area
                },
            );
            if let Some(j) = self.palettes.0.iter().position(|n| n.starts_with(p)) {
                // Palettes stand in the order of their textures.
                cut(&mut self.palettes, &mut self.colors, j, format.colors() * 2);
            }
        }
    }
}

/// The file around the blocks.
pub fn container(magic: &[u8; 4], version: usize, blocks: &[Vec<u8>]) -> Vec<u8> {
    let mut b = magic.to_vec();
    p16(&mut b, 0xFEFF);
    p16(&mut b, version);
    p32(&mut b, 0);
    p16(&mut b, 16);
    p16(&mut b, blocks.len());
    let mut at = 16 + 4 * blocks.len();
    for block in blocks {
        p32(&mut b, at as u32);
        at += block.len();
    }
    for block in blocks {
        b.extend(block);
    }
    let end = b.len();
    set32(&mut b, 8, end);
    b
}

/// A BMD0 file. `textures` go inside it when given, else the model finds its
/// textures by name in the set the game gives it.
pub fn write(
    model_name: &str,
    mats: &[MatOut],
    shapes: &[ShapeOut],
    textures: Option<&TexSet>,
) -> Result<Vec<u8>, String> {
    let body = model(mats, shapes)?;
    let mut mdl = b"MDL0".to_vec();
    p32(&mut mdl, 0);
    let at = 8 + dictionary(&[name(model_name)], &[vec![0; 4]]).len();
    mdl.extend(dictionary(
        &[name(model_name)],
        &[(at as u32).to_le_bytes().to_vec()],
    ));
    mdl.extend(body);
    let end = mdl.len();
    set32(&mut mdl, 4, end);
    let mut blocks = vec![mdl];
    if let Some(t) = textures {
        blocks.push(t.write());
    }
    Ok(container(b"BMD0", 2, &blocks))
}

/// The box and position scale a model file holds: corner, size (both in
/// world units), and the polygon count.
pub fn info(data: &[u8]) -> Option<([f32; 3], [f32; 3], usize)> {
    let mdl = crate::g3d::container_block(data, b"MDL0")?;
    let (_, recs, _) = read_dictionary(mdl, 8)?;
    let m = mdl.get(rd32(recs.first()?, 0)?..)?;
    let s = rd32(m, 0x38)? as f32 / 4096.0;
    let v = |at: usize| Some(rd16(m, at)? as u16 as i16 as f32 / 4096.0 * s);
    Some((
        [v(0x2C)?, v(0x2E)?, v(0x30)?],
        [v(0x32)?, v(0x34)?, v(0x36)?],
        rd16(m, 0x26)?,
    ))
}

/// A vertex with no normal.
pub fn vertex(pos: [f32; 3], uv: [f32; 2], color: [f32; 3]) -> Vertex {
    Vertex {
        pos,
        uv,
        color,
        normal: [0.0; 3],
    }
}
