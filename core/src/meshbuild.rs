//! A model resource (the part of an MDL0 block that is one model) in its
//! sections, and display lists written from faces. `meshedit.rs` uses it for
//! every change that gives a model more or fewer bytes.
//!
//! ```text
//! model   u32 size, then u32 offsets of the render commands, the materials,
//!         the shapes and the blend matrices, the info up to 0x40 and the
//!         joints, in this order and without gaps (every model of the ROM)
//! info    0x18 u8 materials, 0x19 u8 shapes; 0x24 u16 vertices, polygons,
//!         triangles, quads: the sums over the lists (every model of the ROM)
//! mats    u16 offset of the texture pairings, u16 of the palette pairings,
//!         the material dictionary, the two pairing dictionaries (records:
//!         u16 offset of the material numbers, u8 count, u8 0), the numbers,
//!         padding to 4, the material records
//! ```

use std::collections::HashMap;

use crate::nsbmd::gx_words;
use crate::nsbmd_write::{dictionary, read_dictionary, Name};

fn rd16(b: &[u8], at: usize) -> Option<usize> {
    let x = b.get(at..at + 2)?;
    Some(u16::from_le_bytes([x[0], x[1]]) as usize)
}

fn rd32(b: &[u8], at: usize) -> Option<usize> {
    let x = b.get(at..at + 4)?;
    Some(u32::from_le_bytes(x.try_into().unwrap()) as usize)
}

fn wr16(b: &mut [u8], at: usize, v: usize) {
    b[at..at + 2].copy_from_slice(&(v as u16).to_le_bytes());
}

fn wr32(b: &mut [u8], at: usize, v: usize) {
    b[at..at + 4].copy_from_slice(&(v as u32).to_le_bytes());
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ShapePart {
    pub name: Name,
    /// Its record. The offset and size of the list are set on writing.
    pub head: [u8; 16],
    pub list: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Resource {
    info: Vec<u8>,
    joints: Vec<u8>,
    pub commands: Vec<u8>,
    materials: Vec<u8>,
    pub shapes: Vec<ShapePart>,
    tail: Vec<u8>,
}

impl Resource {
    /// `None` for a model that would not come out the same.
    pub fn parse(b: &[u8]) -> Option<Self> {
        let size = rd32(b, 0)?;
        let b = b.get(..size)?;
        let [sbc, mat, shp, evp] = [4, 8, 12, 16].map(|at| rd32(b, at));
        let (sbc, mat, shp, evp) = (sbc?, mat?, shp?, evp?);
        let (names, records, _) = read_dictionary(b, shp)?;
        let mut shapes = Vec::new();
        for (name, r) in names.into_iter().zip(&records) {
            let at = shp + rd32(r, 0)?;
            let list = at + rd32(b, at + 8)?;
            shapes.push(ShapePart {
                name,
                head: b.get(at..at + 16)?.try_into().ok()?,
                list: b.get(list..list + rd32(b, at + 12)?)?.to_vec(),
            });
        }
        let out = Resource {
            info: b.get(..0x40)?.to_vec(),
            joints: b.get(0x40..sbc)?.to_vec(),
            commands: b.get(sbc..mat)?.to_vec(),
            materials: b.get(mat..shp)?.to_vec(),
            shapes,
            tail: b.get(evp..)?.to_vec(),
        };
        (out.write() == b).then_some(out)
    }

    pub fn write(&self) -> Vec<u8> {
        let mut b = self.info.clone();
        b.extend(&self.joints);
        let at = b.len();
        wr32(&mut b, 4, at);
        b.extend(&self.commands);
        let at = b.len();
        wr32(&mut b, 8, at);
        b.extend(&self.materials);
        let at = b.len();
        wr32(&mut b, 12, at);
        let names: Vec<Name> = self.shapes.iter().map(|s| s.name).collect();
        let first = dictionary(&names, &vec![vec![0; 4]; names.len()]).len();
        let records: Vec<Vec<u8>> = (0..names.len())
            .map(|i| ((first + i * 16) as u32).to_le_bytes().to_vec())
            .collect();
        b.extend(dictionary(&names, &records));
        let mut list = first + names.len() * 16;
        for (i, s) in self.shapes.iter().enumerate() {
            let mut head = s.head;
            wr32(&mut head, 8, list - (first + i * 16));
            wr32(&mut head, 12, s.list.len());
            b.extend(head);
            list += s.list.len();
        }
        for s in &self.shapes {
            b.extend(&s.list);
        }
        let at = b.len();
        wr32(&mut b, 16, at);
        b.extend(&self.tail);
        let at = b.len();
        wr32(&mut b, 0, at);
        b
    }

    pub fn materials(&self) -> Option<Materials> {
        Materials::parse(&self.materials)
    }

    pub fn set_materials(&mut self, m: &Materials) {
        self.materials = m.write();
        self.info[0x18] = m.names.len() as u8;
    }

    /// Sets the counts of the info to what the lists hold.
    pub fn count(&mut self) -> Result<(), String> {
        let mut n = [0usize; 4];
        for s in &self.shapes {
            for (mode, len) in runs(&s.list)? {
                let (t, q) = match mode {
                    0 => (len / 3, 0),
                    1 => (0, len / 4),
                    2 => (len.saturating_sub(2), 0),
                    _ => (0, (len / 2).saturating_sub(1)),
                };
                for (a, b) in n.iter_mut().zip([len, t + q, t, q]) {
                    *a += b;
                }
            }
        }
        if n[0] > 0xFFFF {
            return Err("the model has more vertices than its file can count".into());
        }
        for (i, v) in n.into_iter().enumerate() {
            wr16(&mut self.info, 0x24 + i * 2, v);
        }
        self.info[0x19] = self.shapes.len() as u8;
        Ok(())
    }

    /// Takes a shape out, and the render command that draws it.
    pub fn remove_shape(&mut self, shape: usize) -> Option<()> {
        let mut cmds = split(&self.commands)?;
        cmds.retain(|c| !(c[0] & 0x1F == 5 && c[1] as usize == shape));
        for c in &mut cmds {
            if c[0] & 0x1F == 5 && c[1] as usize > shape {
                c[1] -= 1;
            }
        }
        self.commands = join(&cmds);
        self.shapes.remove(shape);
        Some(())
    }

    /// Draws a new shape with a new material right after shape `host`, at
    /// the joint `host` hangs on.
    pub fn draw_after(&mut self, host: usize, material: usize, shape: usize) -> Option<()> {
        let cmds = split(&self.commands)?;
        let mut out = Vec::new();
        let (mut last, mut done) = (None, false);
        for c in cmds {
            let is_host = c[0] & 0x1F == 5 && c[1] as usize == host;
            if c[0] & 0x1F == 4 {
                last = Some(c.clone());
            }
            out.push(c);
            if is_host && !done {
                done = true;
                out.push(vec![4, material as u8]);
                out.push(vec![5, shape as u8]);
                out.push(last.clone()?);
            }
        }
        self.commands = join(&out);
        done.then_some(())
    }
}

/// The render commands one by one, up to the one that ends them. `None`
/// when one is not known.
pub(crate) fn split(b: &[u8]) -> Option<Vec<Vec<u8>>> {
    let mut out = Vec::new();
    let mut at = 0;
    loop {
        let cmd = *b.get(at)?;
        let extra = (cmd >> 5 & 1) as usize + (cmd >> 6 & 1) as usize;
        let len = match cmd & 0x1F {
            0x00 | 0x01 | 0x0B => 0,
            0x02 | 0x0C | 0x0D => 2,
            0x03..=0x05 => 1,
            0x06 => 3 + extra,
            0x07 | 0x08 => 1 + extra,
            0x09 => 2 + 3 * *b.get(at + 2)? as usize,
            0x0A => 8,
            _ => return None,
        };
        out.push(b.get(at..at + 1 + len)?.to_vec());
        at += 1 + len;
        if cmd & 0x1F == 1 {
            // Only padding may follow.
            return b[at..].iter().all(|&x| x == 0).then_some(out);
        }
    }
}

fn join(cmds: &[Vec<u8>]) -> Vec<u8> {
    let mut b = cmds.concat();
    b.resize(b.len().next_multiple_of(4), 0);
    b
}

/// The primitives of a list: kind and number of vertices.
fn runs(list: &[u8]) -> Result<Vec<(u32, usize)>, String> {
    let mut out: Vec<(u32, usize)> = Vec::new();
    let mut at = 0;
    while at < list.len() {
        let head = list.get(at..at + 4).ok_or("the display list is cut off")?;
        at += 4;
        for &op in head {
            match op {
                0x40 => out.push((rd32(list, at).unwrap_or(0) as u32 & 3, 0)),
                0x23..=0x28 => {
                    if let Some(r) = out.last_mut() {
                        r.1 += 1;
                    }
                }
                _ => {}
            }
            at += gx_words(op).ok_or_else(|| format!("unknown command {op:02X}"))? * 4;
        }
    }
    Ok(out)
}

/// A texture or a palette, and the materials that use it.
pub(crate) type Pairing = (Name, Vec<u8>);

/// The material block.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Materials {
    pub names: Vec<Name>,
    pub records: Vec<Vec<u8>>,
    pub textures: Vec<Pairing>,
    pub palettes: Vec<Pairing>,
}

impl Materials {
    fn parse(b: &[u8]) -> Option<Self> {
        let (names, at, _) = read_dictionary(b, 4)?;
        let records = at
            .iter()
            .map(|r| {
                let at = rd32(r, 0)?;
                Some(b.get(at..at + rd16(b, at + 2)?)?.to_vec())
            })
            .collect::<Option<_>>()?;
        let pairs = |at: usize| -> Option<Vec<Pairing>> {
            let (names, records, _) = read_dictionary(b, at)?;
            names
                .into_iter()
                .zip(records)
                .map(|(n, r)| {
                    let at = rd16(&r, 0)?;
                    Some((n, b.get(at..at + r[2] as usize)?.to_vec()))
                })
                .collect()
        };
        let out = Materials {
            names,
            records,
            textures: pairs(rd16(b, 0)?)?,
            palettes: pairs(rd16(b, 2)?)?,
        };
        (out.write() == b).then_some(out)
    }

    fn write(&self) -> Vec<u8> {
        let size = |n: usize| 8 + (n + 1) * 4 + 4 + n * 20;
        let tex = 4 + size(self.names.len());
        let pal = tex + size(self.textures.len());
        let first = pal + size(self.palettes.len());
        let mut numbers = Vec::new();
        let dicts = [&self.textures, &self.palettes].map(|list| {
            let mut records = Vec::new();
            for (_, ids) in list {
                let mut r = vec![0, 0, ids.len() as u8, 0];
                wr16(&mut r, 0, first + numbers.len());
                records.push(r);
                numbers.extend(ids);
            }
            dictionary(&list.iter().map(|l| l.0).collect::<Vec<_>>(), &records)
        });
        numbers.resize((first + numbers.len()).next_multiple_of(4) - first, 0u8);
        let mut at = first + numbers.len();
        let mut offsets = Vec::new();
        for r in &self.records {
            offsets.push((at as u32).to_le_bytes().to_vec());
            at += r.len();
        }
        let mut b = vec![0; 4];
        wr16(&mut b, 0, tex);
        wr16(&mut b, 2, pal);
        b.extend(dictionary(&self.names, &offsets));
        b.extend(dicts.concat());
        b.extend(numbers);
        b.extend(self.records.concat());
        b
    }

    /// The texture and the palette of a material.
    pub fn pair(&self, material: usize) -> Option<(Name, Option<Name>)> {
        let of = |list: &[Pairing]| {
            let hit = list.iter().find(|(_, m)| m.contains(&(material as u8)));
            hit.map(|h| h.0)
        };
        Some((of(&self.textures)?, of(&self.palettes)))
    }

    /// Gives a material another texture and palette.
    pub fn set_pair(&mut self, material: usize, texture: Name, palette: Option<Name>) {
        let sets = [
            (&mut self.textures, Some(texture)),
            (&mut self.palettes, palette),
        ];
        for (list, name) in sets {
            for (_, ids) in list.iter_mut() {
                ids.retain(|&m| m as usize != material);
            }
            if let Some(name) = name {
                match list.iter_mut().find(|(n, _)| *n == name) {
                    Some((_, ids)) => ids.push(material as u8),
                    None => list.push((name, vec![material as u8])),
                }
            }
            list.retain(|(_, ids)| !ids.is_empty());
        }
    }
}

/// A vertex with everything a list says about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Corner {
    pub pos: [i16; 3],
    /// None: the list has no texture coordinates.
    pub uv: Option<[i16; 2]>,
    pub color: Option<u16>,
    pub normal: Option<[i16; 3]>,
    /// The normal came after the colour, so light gives the colour.
    pub lit: bool,
}

/// The faces of a primitive run, vertices in drawing order. A strip of
/// quads crosses over: 0 1 3 2.
pub(crate) fn faces(mode: u32, run: &[u32]) -> Vec<Vec<u32>> {
    match mode {
        0 => run.as_chunks::<3>().0.iter().map(|f| f.to_vec()).collect(),
        1 => run.as_chunks::<4>().0.iter().map(|f| f.to_vec()).collect(),
        2 => (2..run.len())
            .map(|i| match i % 2 {
                0 => vec![run[i - 2], run[i - 1], run[i]],
                _ => vec![run[i - 1], run[i - 2], run[i]],
            })
            .collect(),
        _ => (3..run.len())
            .step_by(2)
            .map(|i| vec![run[i - 3], run[i - 2], run[i], run[i - 1]])
            .collect(),
    }
}

/// Puts faces (3 or 4 vertices) into strips where they share edges with
/// equal corners, the rest into one run of triangles and one of quads.
fn strips(faces: &[&Vec<u32>], corners: &[Corner]) -> Vec<(u32, Vec<u32>)> {
    // Equal corners count as one.
    let mut first: HashMap<Corner, u32> = HashMap::new();
    let same: Vec<Vec<u32>> = faces
        .iter()
        .map(|f| {
            f.iter()
                .map(|&v| *first.entry(corners[v as usize]).or_insert(v))
                .collect()
        })
        .collect();
    // The faces along each directed edge.
    let mut along: HashMap<(usize, u32, u32), Vec<usize>> = HashMap::new();
    for (i, f) in same.iter().enumerate() {
        for k in 0..f.len() {
            let edge = (f.len(), f[k], f[(k + 1) % f.len()]);
            along.entry(edge).or_default().push(i);
        }
    }
    let mut used = vec![false; faces.len()];
    let mut out = Vec::new();
    let mut single: [Vec<u32>; 2] = Default::default();
    for seed in 0..same.len() {
        if used[seed] {
            continue;
        }
        let n = same[seed].len();
        let mut best: (Vec<u32>, Vec<usize>) = Default::default();
        for turn in 0..n {
            let f: Vec<u32> = (0..n).map(|k| same[seed][(turn + k) % n]).collect();
            let mut run = if n == 3 {
                f
            } else {
                vec![f[0], f[1], f[3], f[2]]
            };
            let mut taken = vec![seed];
            loop {
                let l = run.len();
                // The edge the next face of the strip goes through.
                let (a, b) = if n == 3 && l % 2 == 1 {
                    (run[l - 1], run[l - 2])
                } else {
                    (run[l - 2], run[l - 1])
                };
                let free = |&&i: &&usize| !used[i] && !taken.contains(&i);
                let Some(&next) = along.get(&(n, a, b)).and_then(|l| l.iter().find(free)) else {
                    break;
                };
                let g = &same[next];
                let k = (0..n)
                    .find(|&k| g[k] == a && g[(k + 1) % n] == b)
                    .unwrap_or(0);
                if n == 4 {
                    run.push(g[(k + 3) % 4]);
                }
                run.push(g[(k + 2) % n]);
                taken.push(next);
            }
            if taken.len() > best.1.len() {
                best = (run, taken);
            }
        }
        for &i in &best.1 {
            used[i] = true;
        }
        if best.1.len() > 1 {
            out.push((n as u32 - 1, best.0));
        } else {
            single[n - 3].extend(&same[seed]);
        }
    }
    let [tris, quads] = single;
    if !tris.is_empty() {
        out.push((0, tris));
    }
    if !quads.is_empty() {
        out.push((1, quads));
    }
    out
}

/// A list that draws `want`. Runs of the old list whose faces are all still
/// wanted stay as they are, the other faces are put into runs again.
pub(crate) fn list(old: &[(u32, Vec<u32>)], want: &[Vec<u32>], corners: &[Corner]) -> Vec<u8> {
    let mut left: HashMap<&[u32], usize> = HashMap::new();
    for f in want {
        *left.entry(f).or_default() += 1;
    }
    let mut runs = Vec::new();
    for (mode, run) in old {
        let of = faces(*mode, run);
        let mut kept = Vec::new();
        for f in &of {
            if let Some(n) = left.get_mut(f.as_slice()).filter(|n| **n > 0) {
                *n -= 1;
                kept.push(f);
            }
        }
        if kept.len() == of.len() {
            if !of.is_empty() {
                runs.push((*mode, run.clone()));
            }
        } else {
            runs.extend(strips(&kept, corners));
        }
    }
    let mut rest = Vec::new();
    for f in want {
        if let Some(n) = left.get_mut(f.as_slice()).filter(|n| **n > 0) {
            *n -= 1;
            rest.push(f);
        }
    }
    runs.extend(strips(&rest, corners));

    let mut ops: Vec<(u8, Vec<u32>)> = Vec::new();
    let (mut uv, mut color, mut normal, mut lit) = (None, None, None, None);
    let mut at: Option<[i16; 3]> = None;
    let two = |a: i16, b: i16| a as u16 as u32 | (b as u16 as u32) << 16;
    for (mode, run) in &runs {
        ops.push((0x40, vec![*mode]));
        for &v in run {
            let c = corners[v as usize];
            if c.uv.is_some() && c.uv != uv {
                let t = c.uv.unwrap_or_default();
                ops.push((0x22, vec![two(t[0], t[1])]));
                uv = c.uv;
            }
            // The last of the two decides the colour.
            let mut paint = c.color.is_some() && c.color != color;
            let mut shine = c.normal.is_some() && c.normal != normal;
            if c.lit {
                shine |= c.normal.is_some() && (paint || lit != Some(true));
            } else {
                paint |= c.color.is_some() && (shine || lit != Some(false));
            }
            let paint = paint.then(|| (0x20, vec![c.color.unwrap_or(0) as u32]));
            let shine = shine.then(|| {
                let n = c.normal.unwrap_or_default().map(|v| v as u32 & 0x3FF);
                (0x21, vec![n[0] | n[1] << 10 | n[2] << 20])
            });
            let both = if c.lit {
                [paint, shine]
            } else {
                [shine, paint]
            };
            ops.extend(both.into_iter().flatten());
            (color, normal, lit) = (c.color, c.normal, Some(c.lit));
            ops.push(crate::meshedit::vertex(at, c.pos));
            at = Some(c.pos);
        }
        ops.push((0x41, Vec::new()));
    }
    pack(&ops)
}

/// Commands four to a word, their arguments behind.
pub(crate) fn pack(ops: &[(u8, Vec<u32>)]) -> Vec<u8> {
    let mut out = Vec::new();
    for four in ops.chunks(4) {
        let mut head = [0u8; 4];
        for (h, (op, _)) in head.iter_mut().zip(four) {
            *h = *op;
        }
        out.extend(head);
        for v in four.iter().flat_map(|(_, a)| a) {
            out.extend(v.to_le_bytes());
        }
    }
    out
}
