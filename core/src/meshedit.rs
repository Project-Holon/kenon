//! Editing the game's NSBMD models: moving and recolouring the vertices of
//! a shape's display list, adding and removing its faces, and the colour of
//! a material.
//!
//! What an edit does not touch keeps its bytes. A vertex command keeps its
//! form when it can hold the new position (VTX_10 holds steps of 64,
//! VTX_DIFF a short way from the vertex before, VTX_XY, XZ and YZ keep one
//! coordinate from the vertex before). When one cannot, that list is packed
//! again with VTX_16 in its place, and every size and offset behind it
//! moves. A shape with other faces gets a new list (`meshbuild.rs`).
//! The culling box of the header (aletheia `NNSG3dResMdlInfo`: fx16 x, y, z,
//! width, height, depth at 0x2C and its scale at 0x38) only grows.
//!
//! Models stand alone in a member, or inside a wrapper: two tag bytes, a u16
//! count, then u32 offsets from the start (building sets a/2/2/9 and
//! a/2/3/0, map chunks).

use std::collections::hash_map::DefaultHasher;
use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};

use serde::{Deserialize, Serialize};

use crate::bridge::{Bridge, Error, Member};
use crate::g3d;
use crate::meshbuild::{self, Corner, Resource, ShapePart};
use crate::nsbmd::{self, dict, emit, gx_words, parse_nodes, Affine, Billboard, Cull};
use crate::nsbmd_write::{self, Name};

/// Building sets and the textures that go with them, member for member.
const BUILDING_SETS: [(u16, u16); 2] = [(230, 177), (229, 176)];
const OUTDOOR_SETS: u16 = 229;
/// A model grows and shrinks in steps of this, so the files and textures
/// behind it keep their alignment.
const STEP: usize = 16;

fn rd16(b: &[u8], at: usize) -> Option<u16> {
    b.get(at..at + 2).map(|x| u16::from_le_bytes([x[0], x[1]]))
}

fn rd32(b: &[u8], at: usize) -> Option<u32> {
    b.get(at..at + 4)
        .map(|x| u32::from_le_bytes(x.try_into().unwrap()))
}

fn wr32(b: &mut [u8], at: usize, v: u32) {
    b[at..at + 4].copy_from_slice(&v.to_le_bytes());
}

fn bad(text: impl Into<String>) -> Error {
    Error::Format(text.into())
}

/// Where the models of a member start.
pub fn parts(member: &[u8]) -> Vec<usize> {
    if member.get(..4) == Some(b"BMD0") {
        return vec![0];
    }
    table(member)
        .into_iter()
        .map(|(_, off)| off)
        .filter(|&off| member.get(off..off + 4) == Some(b"BMD0"))
        .collect()
}

/// The offsets of a wrapper: (where it is stored, value). Empty when the
/// member is no wrapper.
fn table(member: &[u8]) -> Vec<(usize, usize)> {
    let Some(n) = rd16(member, 2).map(usize::from) else {
        return Vec::new();
    };
    let all: Option<Vec<_>> = (0..n)
        .map(|i| rd32(member, 4 + i * 4).map(|v| (4 + i * 4, v as usize)))
        .collect();
    let Some(mut all) = all else {
        return Vec::new();
    };
    let first = all.iter().map(|&(_, v)| v).min().unwrap_or(0);
    if first < 4 + n * 4 || all.iter().any(|&(_, v)| v > member.len()) {
        return Vec::new();
    }
    // One more offset, the end of the file, when there is room for it.
    if first >= 8 + n * 4 {
        if let Some(end) = rd32(member, 4 + n * 4).filter(|&v| v as usize == member.len()) {
            all.push((4 + n * 4, end as usize));
        }
    }
    all
}

/// One command of a display list and where its words are.
struct Cmd {
    op: u8,
    at: usize,
}

/// Every command of a list. An error when it does not end where it should.
fn commands(dl: &[u8]) -> Result<Vec<Cmd>, String> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < dl.len() {
        let ops = rd32(dl, at).ok_or("the display list is cut off")?;
        at += 4;
        for op in ops.to_le_bytes() {
            let n = gx_words(op).ok_or_else(|| format!("unknown command {op:02X}"))?;
            out.push(Cmd { op, at });
            at += n * 4;
        }
    }
    if at != dl.len() {
        return Err("the display list is cut off".into());
    }
    Ok(out)
}

/// A vertex command: its position after decoding, and the state it takes.
#[derive(Clone, Copy)]
struct Point {
    pos: [i16; 3],
    uv: [i16; 2],
    /// The last COLOR command, if any came.
    color: Option<u16>,
    /// The last NORMAL command, 512 is 1.
    normal: [i16; 3],
    /// It came after the last COLOR command, so light gives the colour.
    lit: bool,
}

/// A matrix command inside a list.
#[derive(Clone, Copy)]
enum MatrixOp {
    /// Takes a matrix from the stack: the joint the next vertices hang on.
    Restore(u8),
    Scale([f32; 3]),
}

struct Walk {
    points: Vec<Point>,
    tris: Vec<[u32; 3]>,
    /// Kind and vertices of each primitive run.
    runs: Vec<(u32, Vec<u32>)>,
    matrix_ops: Vec<MatrixOp>,
    /// Per vertex: how many of `matrix_ops` came before it.
    after: Vec<usize>,
    /// Holds a matrix command that is neither.
    unknown: bool,
    normals: bool,
    uvs: bool,
}

impl Walk {
    fn faces(&self) -> Vec<Vec<u32>> {
        let runs = self.runs.iter();
        runs.flat_map(|(mode, run)| meshbuild::faces(*mode, run))
            .collect()
    }

    /// Vertices take different matrices, or ones kenon does not know.
    fn bends(&self) -> bool {
        let scale = |op: &MatrixOp| matches!(op, MatrixOp::Scale(_));
        self.unknown
            || !self.matrix_ops.iter().all(scale)
            || self.after.windows(2).any(|w| w[0] != w[1])
    }

    /// The scale commands before its vertices and the ones behind, for a
    /// list that does not bend.
    fn scales(&self) -> (Vec<u8>, Vec<u8>) {
        let (a, b) = self
            .matrix_ops
            .split_at(self.after.first().copied().unwrap_or(0));
        let words = |ops: &[MatrixOp]| {
            let each = ops.iter().filter_map(|op| match op {
                MatrixOp::Scale(by) => {
                    Some((0x1B, by.map(|v| (v * 4096.0) as i32 as u32).to_vec()))
                }
                MatrixOp::Restore(_) => None,
            });
            meshbuild::pack(&each.collect::<Vec<_>>())
        };
        (words(a), words(b))
    }

    fn corner(&self, p: &Point) -> Corner {
        Corner {
            pos: p.pos,
            uv: self.uvs.then_some(p.uv),
            color: p.color,
            normal: self.normals.then_some(p.normal),
            lit: p.lit,
        }
    }
}

fn fx(v: u32) -> f32 {
    v as i32 as f32 / 4096.0
}

fn low(v: u32) -> i16 {
    v as u16 as i16
}

fn ten(v: u32) -> i16 {
    (((v & 0x3FF) << 22) as i32 >> 22) as i16
}

/// The position a vertex command gives, after `cur`.
fn position(op: u8, a: u32, b: u32, cur: [i16; 3]) -> [i16; 3] {
    match op {
        0x23 => [low(a), low(a >> 16), low(b)],
        0x24 => [ten(a) << 6, ten(a >> 10) << 6, ten(a >> 20) << 6],
        0x25 => [low(a), low(a >> 16), cur[2]],
        0x26 => [low(a), cur[1], low(a >> 16)],
        0x27 => [cur[0], low(a), low(a >> 16)],
        _ => [
            cur[0].wrapping_add(ten(a)),
            cur[1].wrapping_add(ten(a >> 10)),
            cur[2].wrapping_add(ten(a >> 20)),
        ],
    }
}

/// The words that make vertex command `op` give `to`, or None when that
/// form cannot. Bits the hardware does not read stay as they are.
fn encode(op: u8, a: u32, b: u32, cur: [i16; 3], to: [i16; 3]) -> Option<(u32, u32)> {
    let two = |x: i16, y: i16| x as u16 as u32 | (y as u16 as u32) << 16;
    let tens = |v: [i16; 3]| {
        let f = |c: i16| c as u32 & 0x3FF;
        (a & 0xC000_0000) | f(v[0]) | f(v[1]) << 10 | f(v[2]) << 20
    };
    match op {
        0x23 => Some((two(to[0], to[1]), (b & 0xFFFF_0000) | to[2] as u16 as u32)),
        0x24 => to
            .iter()
            .all(|c| c & 63 == 0)
            .then(|| (tens(to.map(|c| c >> 6)), b)),
        0x25 => (to[2] == cur[2]).then(|| (two(to[0], to[1]), b)),
        0x26 => (to[1] == cur[1]).then(|| (two(to[0], to[2]), b)),
        0x27 => (to[0] == cur[0]).then(|| (two(to[1], to[2]), b)),
        _ => {
            let d = [0, 1, 2].map(|k| to[k] as i32 - cur[k] as i32);
            d.iter()
                .all(|v| (-512..512).contains(v))
                .then(|| (tens(d.map(|v| v as i16)), b))
        }
    }
}

/// The shortest command for a vertex at `to`, after one at `cur`.
pub(crate) fn vertex(cur: Option<[i16; 3]>, to: [i16; 3]) -> (u8, Vec<u32>) {
    let from = cur.unwrap_or_default();
    [0x28, 0x25, 0x26, 0x27, 0x24]
        .into_iter()
        .filter(|&op| cur.is_some() || op == 0x24)
        .find_map(|op| Some((op, vec![encode(op, 0, 0, from, to)?.0])))
        .unwrap_or_else(|| {
            let (a, b) = encode(0x23, 0, 0, from, to).unwrap_or_default();
            (0x23, vec![a, b])
        })
}

fn is_vertex(op: u8) -> bool {
    (0x23..=0x28).contains(&op)
}

fn walk(dl: &[u8]) -> Result<Walk, String> {
    let mut w = Walk {
        points: Vec::new(),
        tris: Vec::new(),
        runs: Vec::new(),
        matrix_ops: Vec::new(),
        after: Vec::new(),
        unknown: false,
        normals: false,
        uvs: false,
    };
    let mut cur = Point {
        pos: [0; 3],
        uv: [0; 2],
        color: None,
        normal: [0; 3],
        lit: false,
    };
    let (mut mode, mut run) = (0, Vec::new());
    for c in commands(dl)? {
        let word = |i: usize| rd32(dl, c.at + i * 4).unwrap_or(0);
        match c.op {
            0x14 => w.matrix_ops.push(MatrixOp::Restore(word(0) as u8 & 31)),
            0x1B => w
                .matrix_ops
                .push(MatrixOp::Scale([0, 1, 2].map(|i| fx(word(i))))),
            0x10..=0x1C => w.unknown = true,
            0x20 => {
                cur.color = Some(word(0) as u16 & 0x7FFF);
                cur.lit = false;
            }
            0x21 => {
                w.normals = true;
                cur.normal = [0, 10, 20].map(|s| ten(word(0) >> s));
                cur.lit = true;
            }
            0x22 => {
                w.uvs = true;
                cur.uv = [low(word(0)), low(word(0) >> 16)];
            }
            0x40 => {
                w.runs.push((mode, std::mem::take(&mut run)));
                mode = word(0) & 3;
            }
            0x41 => w.runs.push((mode, std::mem::take(&mut run))),
            op if is_vertex(op) => {
                cur.pos = position(op, word(0), word(1), cur.pos);
                run.push(w.points.len() as u32);
                w.points.push(cur);
                w.after.push(w.matrix_ops.len());
                emit(&mut w.tris, mode, &run);
            }
            _ => {}
        }
    }
    w.runs.push((mode, run));
    w.runs.retain(|(_, run)| !run.is_empty());
    Ok(w)
}

/// The list with every vertex at `want`: the same bytes with only the
/// changed words written, or packed again when a command cannot hold its
/// vertex. `force` packs again with VTX_16 everywhere.
fn write_list(dl: &[u8], want: &[Point], force: bool) -> Result<Vec<u8>, String> {
    let cmds = commands(dl)?;
    if !force {
        if let Some(out) = write_in_place(dl, &cmds, want) {
            return Ok(out);
        }
    }
    let mut ops: Vec<(u8, Vec<u32>)> = Vec::new();
    let (mut cur, mut color, mut next) = ([0i16; 3], None, 0);
    for c in &cmds {
        let n = gx_words(c.op).unwrap_or(0);
        let mut args: Vec<u32> = (0..n).filter_map(|i| rd32(dl, c.at + i * 4)).collect();
        match c.op {
            0 => continue,
            0x20 => {
                // The colour of the vertex that follows, when it has a new one.
                let to = want.get(next).and_then(|p| p.color);
                if let Some(to) = to {
                    args[0] = (args[0] & !0x7FFF) | to as u32;
                }
                color = Some(args[0] as u16 & 0x7FFF);
            }
            op if is_vertex(op) => {
                let to = want.get(next).ok_or("vertex count differs")?;
                next += 1;
                if to.color.is_some() && to.color != color {
                    color = to.color;
                    ops.push((0x20, vec![to.color.unwrap_or(0) as u32]));
                }
                let b = args.get(1).copied().unwrap_or(0);
                match encode(op, args[0], b, cur, to.pos).filter(|_| !force) {
                    Some((a, b)) => {
                        args[0] = a;
                        if n == 2 {
                            args[1] = b;
                        }
                        ops.push((op, args));
                    }
                    None => {
                        let (a, b) = encode(0x23, 0, 0, cur, to.pos).unwrap_or_default();
                        ops.push((0x23, vec![a, b]));
                    }
                }
                cur = to.pos;
                continue;
            }
            _ => {}
        }
        ops.push((c.op, args));
    }
    Ok(meshbuild::pack(&ops))
}

fn write_in_place(dl: &[u8], cmds: &[Cmd], want: &[Point]) -> Option<Vec<u8>> {
    let mut out = dl.to_vec();
    let (mut cur, mut color, mut next) = ([0i16; 3], None, 0);
    for c in cmds {
        let (a, b) = (rd32(dl, c.at).unwrap_or(0), rd32(dl, c.at + 4).unwrap_or(0));
        if c.op == 0x20 {
            let to = want
                .get(next)
                .and_then(|p| p.color)
                .unwrap_or(a as u16 & 0x7FFF);
            wr32(&mut out, c.at, (a & !0x7FFF) | to as u32);
            color = Some(to);
        } else if is_vertex(c.op) {
            let to = want.get(next)?;
            next += 1;
            if to.color.is_some() && to.color != color {
                return None;
            }
            let (na, nb) = encode(c.op, a, b, cur, to.pos)?;
            wr32(&mut out, c.at, na);
            if c.op == 0x23 {
                wr32(&mut out, c.at + 4, nb);
            }
            cur = to.pos;
        }
    }
    (next == want.len()).then_some(out)
}

/// The absolute places of a model's parts in a member.
struct Place {
    /// The MDL0 block and the model.
    mdl: usize,
    model: usize,
    /// The record of each shape.
    records: Vec<usize>,
}

fn place(b: &[u8], bmd: usize) -> Option<Place> {
    if b.get(bmd..bmd + 4)? != b"BMD0" {
        return None;
    }
    let blocks = rd16(b, bmd + 0x0E)? as usize;
    let mdl = (0..blocks).find_map(|i| {
        let at = bmd + rd32(b, bmd + 0x10 + i * 4)? as usize;
        (b.get(at..at + 4)? == b"MDL0").then_some(at)
    })?;
    let model = mdl + dict(b.get(mdl..)?, 8)?.offset(0)?;
    let shapes = model + rd32(b, model + 0x0C)? as usize;
    let d = dict(b.get(shapes..)?, 0)?;
    let records = (0..d.count)
        .map(|i| d.offset(i).map(|o| shapes + o))
        .collect::<Option<_>>()?;
    Some(Place {
        mdl,
        model,
        records,
    })
}

impl Place {
    /// Start and size of a shape's display list.
    fn list(&self, b: &[u8], shape: usize) -> Option<(usize, usize)> {
        let r = *self.records.get(shape)?;
        let (at, size) = (r + rd32(b, r + 8)? as usize, rd32(b, r + 12)? as usize);
        (at + size <= b.len()).then_some((at, size))
    }
}

/// Where a model lies in a member: its first byte and the one behind it.
fn resource(b: &[u8], bmd: usize) -> Result<(usize, Resource), Error> {
    let at = place(b, bmd).ok_or_else(|| bad("not a model"))?.model;
    let r = Resource::parse(&b[at..])
        .ok_or_else(|| bad("this model is laid out in a way kenon cannot change"))?;
    Ok((at, r))
}

/// Puts a changed model in the place of the one at `bmd`. What stands behind
/// it moves.
fn put(b: &mut Vec<u8>, bmd: usize, model: &mut Resource) -> Result<(), Error> {
    let p = place(b, bmd).ok_or_else(|| bad("not a model"))?;
    let size = rd32(b, p.model).ok_or_else(|| bad("not a model"))? as usize;
    let end = p.model + size;
    let mut new = model.write();
    // Empty commands fill the last list up to a whole step.
    let short = (size as i64 - new.len() as i64).rem_euclid(STEP as i64) as usize;
    if short > 0 {
        let last = model
            .shapes
            .last_mut()
            .ok_or_else(|| bad("a model needs at least one part"))?;
        last.list.resize(last.list.len() + short, 0);
        new = model.write();
    }
    let by = new.len() as i64 - size as i64;
    if by != 0 {
        let mut fix: Vec<(usize, u32)> = Vec::new();
        // An offset field: moves when what it names is behind the model.
        let mut offset = |field: usize, base: usize| {
            if let Some(v) = rd32(b, field) {
                if base + v as usize >= end {
                    fix.push((field, (v as i64 + by) as u32));
                }
            }
        };
        if bmd != 0 {
            for (field, _) in table(b) {
                offset(field, 0);
            }
        }
        for i in 0..rd16(b, bmd + 0x0E).unwrap_or(0) as usize {
            offset(bmd + 0x10 + i * 4, bmd);
        }
        for field in dict_fields(b, p.mdl + 8) {
            offset(field, p.mdl);
        }
        for size_field in [bmd + 8, p.mdl + 4] {
            let v = rd32(b, size_field).ok_or_else(|| bad("not a model"))?;
            fix.push((size_field, (v as i64 + by) as u32));
        }
        for (field, v) in fix {
            wr32(b, field, v);
        }
    }
    b.splice(p.model..end, new);
    Ok(())
}

/// Where a dictionary keeps its u32 records.
fn dict_fields(b: &[u8], at: usize) -> Vec<usize> {
    let count = b.get(at + 1).copied().unwrap_or(0) as usize;
    let sub = at + 8 + (count + 1) * 4;
    let entry = rd16(b, sub).unwrap_or(4) as usize;
    (0..count).map(|i| sub + 4 + i * entry).collect()
}

/// The culling box in the model's own units: low and high corner.
pub fn culling_box(b: &[u8], bmd: usize) -> Option<[[f64; 3]; 2]> {
    let m = place(b, bmd)?.model;
    let s = rd32(b, m + 0x38)? as i32 as f64 / 4096.0;
    let v = |i: usize| rd16(b, m + 0x2C + i * 2).map(|v| v as i16 as f64 / 4096.0 * s);
    let lo = [v(0)?, v(1)?, v(2)?];
    Some([lo, [lo[0] + v(3)?, lo[1] + v(4)?, lo[2] + v(5)?]])
}

/// A shape where the render commands draw it.
struct Drawn {
    shape: usize,
    material: usize,
    billboard: Option<Billboard>,
    /// The matrix before the list, then after each of its matrix commands.
    /// They take vertex positions (4096 is 1) to the model's space.
    matrices: Vec<Affine>,
}

fn scaled(m: &Affine, by: [f32; 3]) -> Affine {
    let mut out = *m;
    for (row, f) in out.r.iter_mut().zip(by) {
        *row = row.map(|v| v * f);
    }
    out
}

/// Runs the model's render commands with its parts at rest (aletheia
/// `nns_g3d_sbc.c`): the matrix stack, blended joints and the position
/// scale as the game's.
fn run(b: &[u8], p: &Place, walks: &[Walk]) -> Option<Vec<Drawn>> {
    let m = b.get(p.model..)?;
    let local = parse_nodes(m)?;
    let materials = dict(m.get(rd32(m, 8)? as usize..)?, 4)?.count;
    let (scale, unscale) = (fx(rd32(m, 0x1C)?), fx(rd32(m, 0x20)?));
    let blend = rd32(m, 0x10)? as usize;
    // The inverse rest matrix of a joint: 3 by 4 fx32, 0x54 bytes a joint.
    let inverse = |node: usize| -> Option<Affine> {
        let v = |i: usize| rd32(m, blend + node * 0x54 + i * 4).map(fx);
        let row = |i: usize| Some([v(i)?, v(i + 1)?, v(i + 2)?]);
        Some(Affine {
            r: [row(0)?, row(3)?, row(6)?],
            t: row(9)?,
        })
    };
    let mut stack = [Affine::IDENTITY; 32];
    let mut cur = Affine::IDENTITY;
    let (mut material, mut visible, mut billboard) = (0, true, None);
    let mut out = Vec::new();
    let mut at = rd32(m, 4)? as usize;
    loop {
        let cmd = *m.get(at)?;
        let arg = |k: usize| m.get(at + 1 + k).map(|&v| v as usize);
        let (store, restore) = (cmd & 0x20 != 0, cmd & 0x40 != 0);
        let extra = store as usize + restore as usize;
        let len = match cmd & 0x1F {
            0x00 => 0,
            0x01 => return Some(out),
            0x02 => {
                visible = arg(1)? & 1 != 0;
                2
            }
            0x03 => {
                cur = stack[arg(0)? & 31];
                billboard = None;
                1
            }
            0x04 => {
                material = arg(0)?;
                1
            }
            0x05 => {
                let shape = arg(0)?;
                let w = walks.get(shape)?;
                if visible {
                    let mut matrices = vec![cur];
                    for op in &w.matrix_ops {
                        cur = match *op {
                            MatrixOp::Restore(slot) => stack[slot as usize],
                            MatrixOp::Scale(by) => scaled(&cur, by),
                        };
                        matrices.push(cur);
                    }
                    if material < materials {
                        out.push(Drawn {
                            shape,
                            material,
                            billboard,
                            matrices,
                        });
                    }
                }
                1
            }
            0x06 => {
                if restore {
                    cur = stack[arg(2 + extra)? & 31];
                }
                cur = local.get(arg(0)?)?.then(&cur);
                if store {
                    stack[arg(3)? & 31] = cur;
                }
                billboard = None;
                3 + extra
            }
            op @ (0x07 | 0x08) => {
                if restore {
                    cur = stack[arg(extra)? & 31];
                }
                if store {
                    stack[arg(1)? & 31] = cur;
                }
                billboard = Some(if op == 0x07 {
                    Billboard::Full
                } else {
                    Billboard::Y
                });
                1 + extra
            }
            0x09 => {
                let count = arg(1)?;
                let mut sum = Affine {
                    r: [[0.0; 3]; 3],
                    t: [0.0; 3],
                };
                for i in 0..count {
                    let (slot, node) = (arg(2 + i * 3)? & 31, arg(3 + i * 3)?);
                    let share = arg(4 + i * 3)? as f32 / 256.0;
                    let one = inverse(node)?.then(&stack[slot]);
                    for k in 0..3 {
                        for j in 0..3 {
                            sum.r[k][j] += one.r[k][j] * share;
                        }
                        sum.t[k] += one.t[k] * share;
                    }
                }
                cur = sum;
                stack[arg(0)? & 31] = cur;
                billboard = None;
                2 + 3 * count
            }
            0x0A => 8,
            0x0B => {
                cur = scaled(&cur, [if store { unscale } else { scale }; 3]);
                0
            }
            0x0C | 0x0D => 2,
            _ => return None,
        };
        at += 1 + len;
    }
}

fn walks(b: &[u8], p: &Place) -> Result<Vec<Walk>, Error> {
    (0..p.records.len())
        .map(|i| {
            let (at, size) = p.list(b, i).ok_or_else(|| bad("no list"))?;
            walk(&b[at..at + size]).map_err(bad)
        })
        .collect()
}

/// The space the drawn model takes, its parts at rest. A part that turns to
/// the camera counts as a ball around its joint.
pub fn bounds(b: &[u8], bmd: usize) -> Option<[[f64; 3]; 2]> {
    let p = place(b, bmd)?;
    let walks = walks(b, &p).ok()?;
    let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
    for d in run(b, &p, &walks)? {
        let w = &walks[d.shape];
        for (v, &after) in w.points.iter().zip(&w.after) {
            let m = &d.matrices[after];
            let q = m.apply(v.pos.map(|c| c as f32 / 4096.0));
            let r = d
                .billboard
                .map(|_| (0..3).map(|k| (q[k] - m.t[k]).powi(2)).sum::<f32>().sqrt());
            for k in 0..3 {
                let (a, b) = r.map_or((q[k], q[k]), |r| (m.t[k] - r, m.t[k] + r));
                lo[k] = lo[k].min(a as f64);
                hi[k] = hi[k].max(b as f64);
            }
        }
    }
    (lo[0] <= hi[0]).then_some([lo, hi])
}

/// Every triangle corner of the drawn model at rest, draw by draw. For
/// tests against `nsbmd::parse`.
pub fn corners(b: &[u8], bmd: usize) -> Option<Vec<Vec<[f32; 3]>>> {
    let p = place(b, bmd)?;
    let walks = walks(b, &p).ok()?;
    let drawn = run(b, &p, &walks)?;
    Some(
        drawn
            .iter()
            .map(|d| {
                let w = &walks[d.shape];
                w.tris
                    .iter()
                    .flatten()
                    .map(|&v| {
                        let v = v as usize;
                        d.matrices[w.after[v]].apply(w.points[v].pos.map(|c| c as f32 / 4096.0))
                    })
                    .collect()
            })
            .collect(),
    )
}

/// Every face of every shape, its corners as numbers: position, texture
/// coordinates, colour, normal, and whether light gives the colour. For
/// tests.
pub fn polygons(b: &[u8], bmd: usize) -> Option<Vec<Vec<Vec<[i32; 10]>>>> {
    let walks = walks(b, &place(b, bmd)?).ok()?;
    let one = |p: &Point| {
        let color = p.color.map_or(-1, i32::from);
        let v = [
            p.pos[0],
            p.pos[1],
            p.pos[2],
            p.uv[0],
            p.uv[1],
            p.normal[0],
            p.normal[1],
            p.normal[2],
        ]
        .map(i32::from);
        [
            v[0],
            v[1],
            v[2],
            v[3],
            v[4],
            color,
            v[5],
            v[6],
            v[7],
            p.lit as i32,
        ]
    };
    let shape = |w: &Walk| {
        let faces = w.faces();
        let corners = |f: &Vec<u32>| f.iter().map(|&v| one(&w.points[v as usize])).collect();
        faces.iter().map(corners).collect()
    };
    Some(walks.iter().map(shape).collect())
}

/// Grows the culling box until it holds the model.
fn grow_box(b: &mut [u8], bmd: usize) -> Result<(), Error> {
    let fail = || bad("not a model");
    let m = place(b, bmd).ok_or_else(fail)?.model;
    let need =
        bounds(b, bmd).ok_or_else(|| bad("the model has render commands kenon does not know"))?;
    let old = culling_box(b, bmd).ok_or_else(fail)?;
    // Within the rounding of the box the game's file already has.
    let scale = rd32(b, m + 0x38).ok_or_else(fail)? as i32;
    let slack = 2.0 / 4096.0 * scale as f64 / 4096.0;
    if (0..3).all(|k| need[0][k] >= old[0][k] - slack && need[1][k] <= old[1][k] + slack) {
        return Ok(());
    }
    let mut s = scale.max(1) as i64;
    loop {
        let unit = s as f64 / 4096.0 / 4096.0;
        let lo = [0, 1, 2].map(|k| (need[0][k].min(old[0][k]) / unit).floor() as i64);
        let hi = [0, 1, 2].map(|k| (need[1][k].max(old[1][k]) / unit).ceil() as i64);
        let fits = |v: i64| (-0x8000..0x8000).contains(&v);
        if (0..3).all(|k| fits(lo[k]) && fits(hi[k]) && fits(hi[k] - lo[k])) {
            for k in 0..3 {
                let at = m + 0x2C + k * 2;
                b[at..at + 2].copy_from_slice(&(lo[k] as i16).to_le_bytes());
                let size = (hi[k] - lo[k]) as i16;
                b[at + 6..at + 8].copy_from_slice(&size.to_le_bytes());
            }
            if s != scale as i64 {
                wr32(b, m + 0x38, s as u32);
                wr32(b, m + 0x3C, ((1i64 << 24) / s) as u32);
            }
            return Ok(());
        }
        s *= 2;
        if s > i32::MAX as i64 / 2 {
            return Err(bad("the model is too large"));
        }
    }
}

/// A vertex's new position (in 1/4096 of a model unit) or colour (5 bits
/// per channel, red low).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VertexEdit {
    pub shape: usize,
    pub vertex: usize,
    pub pos: Option<[i32; 3]>,
    pub color: Option<u16>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MaterialEdit {
    pub material: usize,
    pub which: MaterialColor,
    pub color: u16,
}

/// The colours of a material: what lights add by angle (diffuse), what
/// they add everywhere (ambient), and what shows without them (emission).
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MaterialColor {
    Light,
    Shade,
    Glow,
}

/// A shape with other faces than it had.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShapeEdit {
    pub shape: usize,
    /// Its vertices. The first ones are the shape's own, in their order.
    pub vertices: Vec<NewVertex>,
    /// Three or four vertices each. None: the part goes.
    pub faces: Vec<Vec<u32>>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewVertex {
    /// The vertex of the shape it takes everything from that is not set here.
    pub from: usize,
    pub pos: [i32; 3],
    /// In texels.
    pub uv: Option<[f32; 2]>,
    pub color: Option<u16>,
    /// 512 is 1.
    pub normal: Option<[i32; 3]>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Edits {
    pub vertices: Vec<VertexEdit>,
    pub materials: Vec<MaterialEdit>,
    pub shapes: Vec<ShapeEdit>,
}

fn coordinate(v: i32) -> Result<i16, Error> {
    i16::try_from(v).map_err(|_| bad("a vertex is too far from its part's origin"))
}

/// The list of a shape with other faces.
fn rebuilt(w: &Walk, e: &ShapeEdit) -> Result<Vec<u8>, Error> {
    if w.bends() {
        return Err(bad(format!(
            "part {} bends with joints, so its faces stay as they are",
            e.shape + 1
        )));
    }
    let mut corners = Vec::new();
    for (i, v) in e.vertices.iter().enumerate() {
        let p = w.points.get(v.from).ok_or_else(|| bad("no such vertex"))?;
        if i < w.points.len() && v.from != i {
            return Err(bad("the part's own vertices come first"));
        }
        let mut c = w.corner(p);
        for (to, x) in c.pos.iter_mut().zip(v.pos) {
            *to = coordinate(x)?;
        }
        if let (Some(to), Some(uv)) = (&mut c.uv, v.uv) {
            for (to, x) in to.iter_mut().zip(uv) {
                *to = i16::try_from((x * 16.0).round() as i32)
                    .map_err(|_| bad("a texture coordinate is too large"))?;
            }
        }
        if let Some(color) = v.color {
            if c.color.is_none() || c.lit {
                return Err(bad(format!("part {} has no vertex colors", e.shape + 1)));
            }
            c.color = Some(color & 0x7FFF);
        }
        if let (Some(to), Some(n)) = (&mut c.normal, v.normal) {
            *to = n.map(|x| x.clamp(-512, 511) as i16);
        }
        corners.push(c);
    }
    let fits =
        |f: &Vec<u32>| matches!(f.len(), 3 | 4) && f.iter().all(|&v| (v as usize) < corners.len());
    if !e.faces.iter().all(fits) {
        return Err(bad("a face needs three or four vertices of its part"));
    }
    let (before, after) = w.scales();
    let new = meshbuild::list(&w.runs, &e.faces, &corners);
    Ok([before, new, after].concat())
}

/// The member with the edits made to the model that starts at `bmd`.
pub fn apply(member: &[u8], bmd: usize, edits: &Edits) -> Result<Vec<u8>, Error> {
    let mut out = member.to_vec();
    let fail = || bad("not a model");
    let p = place(member, bmd).ok_or_else(fail)?;
    let model = nsbmd::parse(&member[bmd..]).ok_or_else(fail)?;
    let mut moved = false;
    let mut lists: BTreeMap<usize, Vec<u8>> = BTreeMap::new();
    for e in &edits.shapes {
        let (at, size) = p.list(member, e.shape).ok_or_else(|| bad("no such part"))?;
        let w = walk(&member[at..at + size]).map_err(bad)?;
        lists.insert(e.shape, rebuilt(&w, e)?);
        moved = true;
    }
    for shape in 0..p.records.len() {
        let mine: Vec<&VertexEdit> = edits.vertices.iter().filter(|e| e.shape == shape).collect();
        if mine.is_empty() {
            continue;
        }
        if lists.contains_key(&shape) {
            return Err(bad("a part is changed twice"));
        }
        let (at, size) = p.list(member, shape).ok_or_else(fail)?;
        let dl = &member[at..at + size];
        let w = walk(dl).map_err(bad)?;
        if w.unknown {
            return Err(bad(format!(
                "part {} has matrix commands kenon does not know",
                shape + 1
            )));
        }
        let mut want = w.points.clone();
        for e in mine {
            let v = want
                .get_mut(e.vertex)
                .ok_or_else(|| bad("no such vertex"))?;
            if let Some(pos) = e.pos {
                for (to, c) in v.pos.iter_mut().zip(pos) {
                    *to = coordinate(c)?;
                }
                moved = true;
            }
            if let Some(c) = e.color {
                if w.normals || v.color.is_none() {
                    return Err(bad(format!("part {} has no vertex colors", shape + 1)));
                }
                v.color = Some(c & 0x7FFF);
            }
        }
        lists.insert(shape, write_list(dl, &want, false).map_err(bad)?);
    }
    if edits.vertices.iter().any(|e| e.shape >= p.records.len()) {
        return Err(bad("no such part"));
    }
    if !lists.is_empty() {
        let (_, mut r) = resource(member, bmd)?;
        for (shape, list) in lists {
            r.shapes[shape].list = list;
        }
        for e in edits.shapes.iter().rev().filter(|e| e.faces.is_empty()) {
            r.remove_shape(e.shape)
                .ok_or_else(|| bad("the model has render commands kenon does not know"))?;
        }
        r.count().map_err(bad)?;
        put(&mut out, bmd, &mut r)?;
    }
    let m = place(&out, bmd).ok_or_else(fail)?.model;
    for e in &edits.materials {
        if e.material >= model.materials.len() {
            return Err(bad("no such material"));
        }
        let base = m + rd32(&out, m + 8).ok_or_else(fail)? as usize;
        let rec = dict(&out[base..], 4)
            .and_then(|d| d.offset(e.material))
            .ok_or_else(fail)?;
        let (at, shift) = match e.which {
            MaterialColor::Light => (base + rec + 4, 0),
            MaterialColor::Shade => (base + rec + 4, 16),
            MaterialColor::Glow => (base + rec + 8, 16),
        };
        let v = rd32(&out, at).ok_or_else(fail)?;
        let color = (e.color & 0x7FFF) as u32;
        wr32(&mut out, at, (v & !(0x7FFF << shift)) | color << shift);
    }
    if moved {
        grow_box(&mut out, bmd)?;
    }
    Ok(out)
}

/// The member with every list of the model packed again with VTX_16. For
/// tests: the same model must come out.
pub fn repack(member: &[u8], bmd: usize) -> Result<Vec<u8>, Error> {
    let mut out = member.to_vec();
    let (_, mut r) = resource(member, bmd)?;
    for s in &mut r.shapes {
        let w = walk(&s.list).map_err(bad)?;
        s.list = write_list(&s.list, &w.points, true).map_err(bad)?;
    }
    put(&mut out, bmd, &mut r)?;
    Ok(out)
}

/// The member with every list that has no matrix commands put together from
/// its faces, all of them taken as new. For tests: the same faces must come
/// out.
pub fn restrip(member: &[u8], bmd: usize) -> Result<Vec<u8>, Error> {
    let mut out = member.to_vec();
    let (_, mut r) = resource(member, bmd)?;
    for s in &mut r.shapes {
        let w = walk(&s.list).map_err(bad)?;
        if w.matrix_ops.is_empty() && !w.unknown {
            let corners: Vec<Corner> = w.points.iter().map(|p| w.corner(p)).collect();
            s.list = meshbuild::list(&[], &w.faces(), &corners);
        }
    }
    r.count().map_err(bad)?;
    put(&mut out, bmd, &mut r)?;
    Ok(out)
}

/// A part of a model on its own: its vertices where the model shows them at
/// rest, in the model's space.
pub(crate) struct Loose {
    corners: Vec<(Corner, [f32; 3], [f32; 3])>,
    faces: Vec<Vec<u32>>,
    head: [u8; 16],
    pub material: usize,
}

/// Takes a part out of a model.
pub(crate) fn loose(b: &[u8], bmd: usize, shape: usize) -> Result<Loose, Error> {
    let p = place(b, bmd).ok_or_else(|| bad("not a model"))?;
    let walks = walks(b, &p)?;
    let drawn = run(b, &p, &walks)
        .ok_or_else(|| bad("the model has render commands kenon does not know"))?;
    let d = drawn
        .iter()
        .find(|d| d.shape == shape)
        .ok_or_else(|| bad("the model does not draw this part"))?;
    if d.billboard.is_some() {
        return Err(bad("a part that turns to the camera cannot be copied"));
    }
    let w = &walks[shape];
    if w.unknown {
        return Err(bad("the part has matrix commands kenon does not know"));
    }
    let (_, r) = resource(b, bmd)?;
    let corners = w.points.iter().zip(&w.after).map(|(v, &after)| {
        let m = &d.matrices[after];
        let n = Affine {
            r: m.r,
            t: [0.0; 3],
        };
        (
            w.corner(v),
            m.apply(v.pos.map(|c| c as f32 / 4096.0)),
            n.apply(v.normal.map(|c| c as f32)),
        )
    });
    Ok(Loose {
        corners: corners.collect(),
        faces: w.faces(),
        head: r.shapes[shape].head,
        material: d.material,
    })
}

fn inverse(m: &Affine) -> Option<Affine> {
    let r = m.r;
    let minor = |a: usize, b: usize, c: usize, d: usize| r[a][c] * r[b][d] - r[a][d] * r[b][c];
    let det =
        r[0][0] * minor(1, 2, 1, 2) - r[0][1] * minor(1, 2, 0, 2) + r[0][2] * minor(1, 2, 0, 1);
    if det.abs() < 1e-12 {
        return None;
    }
    let others = [[1, 2], [0, 2], [0, 1]];
    let r: [[f32; 3]; 3] = std::array::from_fn(|i| {
        std::array::from_fn(|j| {
            let ([a, b], [c, d]) = (others[j], others[i]);
            let sign = if (i + j) % 2 == 0 { 1.0 } else { -1.0 };
            sign * minor(a, b, c, d) / det
        })
    });
    let turned = Affine { r, t: [0.0; 3] };
    let t = turned.apply(m.t).map(|v| -v);
    Some(Affine { r, t })
}

/// The member with a part of another model in it, drawn right after part
/// `host` and hanging on the same joint. `material` is its name and record,
/// with the texture and palette it uses.
pub(crate) fn graft(
    member: &[u8],
    bmd: usize,
    host: usize,
    part: &Loose,
    material: (Name, Vec<u8>),
    pair: Option<(Name, Option<Name>)>,
) -> Result<Vec<u8>, Error> {
    let p = place(member, bmd).ok_or_else(|| bad("not a model"))?;
    let walks = walks(member, &p)?;
    let unknown = || bad("the model has render commands kenon does not know");
    let drawn = run(member, &p, &walks).ok_or_else(unknown)?;
    let at = drawn
        .iter()
        .find(|d| d.shape == host)
        .filter(|d| d.billboard.is_none())
        .and_then(|d| inverse(d.matrices.last()?))
        .ok_or_else(|| bad("nothing can hang on this part"))?;
    let spots: Vec<[f32; 3]> = part.corners.iter().map(|c| at.apply(c.1)).collect();
    // A list holds numbers below 8. Past that it scales itself, and back.
    let reach = spots.iter().flatten().fold(0f32, |m, v| m.max(v.abs()));
    let scale = (0..8)
        .map(|k| (1u32 << k) as f32)
        .find(|s| reach / s <= 32767.0 / 4096.0)
        .ok_or_else(|| bad("the part is too large for this model"))?;
    let turn = Affine {
        r: at.r,
        t: [0.0; 3],
    };
    let corners: Vec<Corner> = part
        .corners
        .iter()
        .zip(&spots)
        .map(|((c, _, normal), spot)| {
            let mut c = *c;
            c.pos = spot.map(|v| (v / scale * 4096.0).round() as i16);
            if let Some(n) = &mut c.normal {
                let v = turn.apply(*normal);
                let size = v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-12);
                *n = v.map(|x| ((x / size * 512.0).round() as i16).clamp(-512, 511));
            }
            c
        })
        .collect();
    let mut list = meshbuild::list(&[], &part.faces, &corners);
    if scale > 1.0 {
        let by = |v: f32| meshbuild::pack(&[(0x1B, vec![(v * 4096.0) as u32; 3])]);
        list = [by(scale), list, by(1.0 / scale)].concat();
    }

    let (_, mut r) = resource(member, bmd)?;
    let mut mats = r.materials().ok_or_else(|| bad("no materials"))?;
    if mats.names.len() >= 64 || r.shapes.len() >= 64 {
        return Err(bad("the model has no room for another part"));
    }
    let (mat, shape) = (mats.names.len(), r.shapes.len());
    let mut name = material.0;
    let mut n = 1;
    while mats.names.contains(&name) {
        // The name, cut to leave room for a number.
        let end = format!("_{n}");
        let keep = material.0.iter().position(|&c| c == 0).unwrap_or(16);
        let keep = keep.min(16 - end.len());
        name = [0; 16];
        name[..keep].copy_from_slice(&material.0[..keep]);
        name[keep..keep + end.len()].copy_from_slice(end.as_bytes());
        n += 1;
    }
    mats.names.push(name);
    mats.records.push(material.1);
    if let Some((tex, pal)) = pair {
        mats.set_pair(mat, tex, pal);
    }
    r.set_materials(&mats);
    let label = (shape..)
        .map(|i| nsbmd_write::name(&format!("polygon{i}")))
        .find(|n| r.shapes.iter().all(|s| s.name != *n))
        .unwrap_or_default();
    r.shapes.push(ShapePart {
        name: label,
        head: part.head,
        list,
    });
    r.draw_after(host, mat, shape).ok_or_else(unknown)?;
    r.count().map_err(bad)?;
    let mut out = member.to_vec();
    put(&mut out, bmd, &mut r)?;
    grow_box(&mut out, bmd)?;
    Ok(out)
}

/// Name and record of a material, and its texture and palette.
pub(crate) type MaterialPart = ((Name, Vec<u8>), Option<(Name, Option<Name>)>);

pub(crate) fn material(b: &[u8], bmd: usize, i: usize) -> Result<MaterialPart, Error> {
    let (_, r) = resource(b, bmd)?;
    let m = r.materials().ok_or_else(|| bad("no materials"))?;
    let name = *m.names.get(i).ok_or_else(|| bad("no such material"))?;
    Ok(((name, m.records[i].clone()), m.pair(i)))
}

/// The member with every vertex and colour command encoded again in its own
/// form. For tests: the same bytes must come out.
pub fn reencode(member: &[u8], bmd: usize) -> Result<Vec<u8>, Error> {
    let mut out = member.to_vec();
    let p = place(member, bmd).ok_or_else(|| bad("not a model"))?;
    for shape in 0..p.records.len() {
        let (at, size) = p.list(member, shape).ok_or_else(|| bad("no list"))?;
        let dl = &member[at..at + size];
        let w = walk(dl).map_err(bad)?;
        let new = write_in_place(dl, &commands(dl).map_err(bad)?, &w.points)
            .ok_or_else(|| bad("a command does not encode"))?;
        out[at..at + size].copy_from_slice(&new);
    }
    Ok(out)
}

/// A model of an archive.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Listed {
    pub index: usize,
    /// Where the model starts in its member.
    pub at: usize,
    pub name: String,
    pub changed: bool,
    /// The mod added it to its set.
    pub added: bool,
    /// Another value when the model or the textures of its set change.
    pub stamp: String,
}

/// The models of an archive, and for a building set (by member) the places
/// that take their buildings from it.
#[derive(Debug, Clone, Serialize)]
pub struct Listing {
    pub models: Vec<Listed>,
    pub places: BTreeMap<usize, Vec<String>>,
}

pub fn listing(bridge: &Bridge, arc: u16) -> Result<Listing, Error> {
    let places = if BUILDING_SETS.iter().any(|&(a, _)| a == arc) {
        set_places(bridge, arc)?
    } else {
        BTreeMap::new()
    };
    Ok(Listing {
        models: list(bridge, arc)?,
        places,
    })
}

/// Zone header (48 bytes) u16 at 2: the area. Area record (a/0/1/3, 10
/// bytes) byte 6: outdoors, which picks the archive. The member comes from
/// the area number (aletheia `FIELD_BUILDMODEL_GetArchiveMemberIndex`).
pub(crate) fn set_places(bridge: &Bridge, arc: u16) -> Result<BTreeMap<usize, Vec<String>>, Error> {
    let headers = bridge.member(Member { arc: 12, index: 0 })?;
    let areas = bridge
        .source()
        .read("a/0/1/3")
        .map_err(|e| Error::Missing(format!("a/0/1/3: {e}")))?;
    let count = bridge.base_archive(arc)?.len();
    let mut out: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    for z in crate::world::zones(bridge)?.iter().filter(|z| !z.unused) {
        let Some(area) = rd16(&headers, z.id * 48 + 2).map(usize::from) else {
            continue;
        };
        let outdoors = areas.get(area * 10 + 6).is_some_and(|&v| v != 0);
        if outdoors != (arc == OUTDOOR_SETS) {
            continue;
        }
        let member = match area {
            0xD2.. => area - 0xD2,
            2.. => (area - 2) / 4,
            _ => 0,
        };
        let names = out
            .entry(if member < count { member } else { 0 })
            .or_default();
        // The game writes a row of dashes for a map without a place name.
        let named = z.place.chars().any(|c| c != '－' && c != '-');
        if named && !names.contains(&z.place) {
            names.push(z.place.clone());
        }
    }
    Ok(out)
}

/// Every model in an archive.
pub fn list(bridge: &Bridge, arc: u16) -> Result<Vec<Listed>, Error> {
    let mut out = Vec::new();
    for index in 0..bridge.base_archive(arc)?.len() {
        let m = Member { arc, index };
        let Ok(bytes) = bridge.member(m) else {
            continue;
        };
        let game = match bridge.project().and_then(|p| p.member(arc, index)) {
            Some(_) => bridge.game_member(m).ok(),
            None => None,
        };
        let game_parts = game.as_deref().map(parts);
        let mut textures = DefaultHasher::new();
        if let Some(&(_, arc)) = BUILDING_SETS.iter().find(|(a, _)| *a == arc) {
            if let Ok(b) = bridge.member(Member { arc, index }) {
                b.hash(&mut textures);
            }
        }
        for (k, at) in parts(&bytes).into_iter().enumerate() {
            let name = bytes.get(at..).and_then(model_name);
            let changed = game.as_ref().is_some_and(|g| {
                let was = game_parts.as_ref().and_then(|p| p.get(k));
                was.and_then(|&w| part_bytes(g, w)) != part_bytes(&bytes, at)
            });
            out.push(Listed {
                index,
                at,
                name: name.unwrap_or_default(),
                changed,
                added: game_parts.as_ref().is_some_and(|p| k >= p.len()),
                stamp: {
                    let mut h = textures.clone();
                    part_bytes(&bytes, at).hash(&mut h);
                    format!("{:x}", h.finish())
                },
            });
        }
    }
    Ok(out)
}

fn part_bytes(b: &[u8], at: usize) -> Option<&[u8]> {
    b.get(at..at + rd32(b, at + 8)? as usize)
}

fn model_name(bmd: &[u8]) -> Option<String> {
    let mdl = g3d::container_block(bmd, b"MDL0")?;
    dict(mdl, 8)?.names.into_iter().next()
}

/// A shape as the editor draws it; lists are flat.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShapeView {
    /// x, y, z per vertex, in 1/4096 of a model unit.
    pub pos: Vec<i16>,
    /// u, v per vertex, in texels.
    pub uv: Vec<f32>,
    /// One per vertex, 5 bits per channel, red low. Empty when the shape
    /// takes its colour from its material.
    pub colors: Vec<u16>,
    /// x, y, z per vertex, 512 is 1. Empty when the shape has none: lights
    /// then leave it alone.
    pub normals: Vec<i16>,
    /// Vertex numbers, three per triangle.
    pub tris: Vec<u32>,
    /// The vertices of each face: 3, or 4 for one that takes two triangles
    /// (0 1 2 and 0 2 3).
    pub sizes: Vec<u8>,
    /// Which of its draw's matrices each vertex takes. Empty when all take
    /// the first.
    pub slots: Vec<u16>,
    /// It has matrix commands kenon does not know: not editable.
    pub locked: bool,
    /// Its faces cannot change: it bends with joints.
    pub bends: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextureView {
    /// The picture's path on the asset bridge.
    pub path: String,
    pub width: usize,
    pub height: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MaterialView {
    pub name: String,
    pub texture: Option<TextureView>,
    /// 0 to 31.
    pub alpha: u8,
    /// both, front, back or none.
    pub cull: &'static str,
    pub repeat: [bool; 2],
    pub flip: [bool; 2],
    /// Light, shade and glow colour, 5 bits per channel, red low.
    pub colors: [u16; 3],
    /// Which of them the game takes from this material.
    pub own: [bool; 3],
    /// Without lights or vertex colours, the diffuse colour fills it.
    pub fills: bool,
    /// Which of the four lights shine on it, a bit each.
    pub light_mask: u8,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DrawView {
    pub shape: usize,
    pub material: usize,
    /// Each three rows of rotation and scale, then the shift (row vectors).
    /// More than one when the part bends with joints.
    pub matrices: Vec<[f32; 12]>,
    /// full, y or none.
    pub billboard: Option<&'static str>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelView {
    pub name: String,
    pub shapes: Vec<ShapeView>,
    pub materials: Vec<MaterialView>,
    pub draws: Vec<DrawView>,
}

/// The model of a member that starts at `at`, for the editor.
pub fn open(bridge: &Bridge, m: Member, at: usize) -> Result<ModelView, Error> {
    let bytes = bridge.member(m)?;
    let fail = || bad(format!("{}:{}: not a model", m.arc, m.index));
    let p = place(&bytes, at).ok_or_else(fail)?;
    let model = nsbmd::parse(&bytes[at..]).ok_or_else(fail)?;
    let walks = walks(&bytes, &p)?;
    let drawn = run(&bytes, &p, &walks)
        .ok_or_else(|| bad("the model has render commands kenon does not know"))?;
    let mut shapes = Vec::new();
    for w in walks {
        let colored = !w.normals && w.points.iter().all(|v| v.color.is_some());
        shapes.push(ShapeView {
            pos: w.points.iter().flat_map(|v| v.pos).collect(),
            uv: w
                .points
                .iter()
                .flat_map(|v| v.uv.map(|c| c as f32 / 16.0))
                .collect(),
            colors: if colored {
                w.points.iter().filter_map(|v| v.color).collect()
            } else {
                Vec::new()
            },
            normals: if w.normals {
                w.points.iter().flat_map(|v| v.normal).collect()
            } else {
                Vec::new()
            },
            sizes: w.faces().iter().map(|f| f.len() as u8).collect(),
            tris: w.tris.iter().flatten().copied().collect(),
            bends: w.bends(),
            slots: if w.matrix_ops.is_empty() {
                Vec::new()
            } else {
                w.after.iter().map(|&k| k as u16).collect()
            },
            locked: w.unknown,
        });
    }
    // The model's own textures, else those of its building set.
    let before = g3d::find_tex0(&bytes[..at]).len();
    let own = part_bytes(&bytes, at).unwrap_or(&[]);
    let mut textures = texture_list(own, m, before);
    if let Some(&(_, arc)) = BUILDING_SETS.iter().find(|(a, _)| *a == m.arc) {
        let set = Member {
            arc,
            index: m.index,
        };
        if let Ok(b) = bridge.member(set) {
            textures.extend(texture_list(&b, set, 0));
        }
    }
    let materials = model
        .materials
        .iter()
        .map(|x| MaterialView {
            name: x.name.clone(),
            texture: x
                .texture
                .as_ref()
                .and_then(|n| textures.iter().find(|(name, _)| name == n))
                .map(|(_, t)| t.clone()),
            alpha: x.alpha,
            cull: match x.cull {
                Cull::Both => "both",
                Cull::Front => "front",
                Cull::Back => "back",
                Cull::Neither => "none",
            },
            repeat: x.repeat,
            flip: x.flip,
            colors: [x.diffuse, x.ambient, x.emission].map(|c| {
                c.iter()
                    .enumerate()
                    .map(|(k, c)| ((c * 31.0).round() as u16) << (k * 5))
                    .sum()
            }),
            own: [0x40, 0x80, 0x400].map(|bit| x.flag & bit != 0),
            fills: x.vertex_color && x.flag & 0x100 != 0,
            light_mask: x.light_mask,
        })
        .collect();
    let draws = drawn
        .iter()
        .map(|d| DrawView {
            shape: d.shape,
            material: d.material,
            matrices: d
                .matrices
                .iter()
                .map(|a| {
                    let mut m = [0.0; 12];
                    m[..9].copy_from_slice(a.r.as_flattened());
                    m[9..].copy_from_slice(&a.t);
                    m
                })
                .collect(),
            billboard: d.billboard.map(|b| match b {
                Billboard::Full => "full",
                Billboard::Y => "y",
            }),
        })
        .collect();
    Ok(ModelView {
        name: model.name,
        shapes,
        materials,
        draws,
    })
}

fn texture_list(b: &[u8], m: Member, first: usize) -> Vec<(String, TextureView)> {
    let mut out = Vec::new();
    for (k, block) in g3d::find_tex0(b).into_iter().enumerate() {
        let Some(t) = g3d::Tex0::parse(block) else {
            continue;
        };
        for (i, x) in t.textures.iter().enumerate() {
            out.push((
                x.name.clone(),
                TextureView {
                    path: format!("texture/{}:{}/{}/{i}", m.arc, m.index, first + k),
                    width: x.width,
                    height: x.height,
                },
            ));
        }
    }
    out
}

/// Saves the edits as a change of the member.
pub fn save(bridge: &Bridge, m: Member, at: usize, edits: &Edits) -> Result<(), Error> {
    let bytes = bridge.member(m)?;
    let new = apply(&bytes, at, edits)?;
    crate::catalog::write_member(bridge, m, &new)
}
