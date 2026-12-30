//! Writes a game model as a .glb, to change it in a 3D program and bring it
//! back with `meshimport`.
//!
//! One unit is one tile and the axes are the game's, as the import takes
//! them. The top node names the model and where it is from, so the import
//! finds the materials again. Under it stand the model's own nodes at rest,
//! with the parts drawn under each. A part that bends with several joints
//! stands under the top node, at rest.
//!
//! What a .glb has no word for stays out: animations, how parts hang on
//! joints, parts that turn to the camera, and the light settings of a
//! material (the import takes those from the game's model again).

use std::path::Path;

use serde_json::{json, Value};

use crate::bridge::{Bridge, Error, Member};
use crate::g3d::{container_block, Tex0};
use crate::image::Rgba;
use crate::meshedit::{self, ShapeView};
use crate::meshimport::{texture_archive, BuildingSet, TILE};
use crate::nsbmd::{self, Affine, Cull, TexSrt};
use crate::nsbmd_write::{read_dictionary, Name};

/// What the import and the export both need of a game model.
pub struct Source {
    pub name: String,
    pub materials: Vec<SourceMaterial>,
    /// What an import of its mesh does not have.
    pub losses: Vec<String>,
}

pub struct SourceMaterial {
    pub name: String,
    /// The first 44 bytes of its record.
    pub record: Vec<u8>,
    /// The texture and palette it names.
    pub texture: Option<(String, Option<String>)>,
    pub image: Option<Rgba>,
    /// What the material does to texture coordinates, as `TexSrt::matrix`.
    pub shift: Option<[f32; 6]>,
    /// It is drawn with normals: the game's lights color it.
    pub lit: bool,
}

/// Where a model came from: archive, member, place in the set, name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Origin {
    pub member: Member,
    pub index: usize,
    pub name: String,
}

impl Origin {
    /// The name of the top node. 3D programs keep object names.
    fn label(&self) -> String {
        let m = self.member;
        format!("{} kenon {}/{}/{}", self.name, m.arc, m.index, self.index)
    }

    pub fn read(label: &str) -> Option<Self> {
        let (name, at) = label.rsplit_once(" kenon ")?;
        // A second import into one scene gets ".001" behind its name.
        let at = at.split('.').next()?;
        let mut n = at.split('/').map(|v| v.parse::<usize>().ok());
        let mut next = || n.next().flatten();
        Some(Origin {
            member: Member {
                arc: next()?.try_into().ok()?,
                index: next()?,
            },
            index: next()?,
            name: name.into(),
        })
    }
}

fn text(n: &Name) -> String {
    let end = n.iter().position(|&c| c == 0).unwrap_or(n.len());
    String::from_utf8_lossy(&n[..end]).into_owned()
}

fn rd16(b: &[u8], at: usize) -> Option<usize> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?) as usize)
}

fn rd32(b: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?) as usize)
}

fn body(file: &[u8]) -> Option<&[u8]> {
    let mdl = container_block(file, b"MDL0")?;
    let (_, recs, _) = read_dictionary(mdl, 8)?;
    mdl.get(rd32(recs.first()?, 0)?..)
}

/// Name, record, texture and palette of each material.
type Raw = (String, Vec<u8>, Option<String>, Option<String>);

/// The matrix a material puts its texture coordinates through: flag bit 0,
/// then behind the 44 bytes scale (2 fx32), turn (sine and cosine, fx16) and
/// shift (2 fx32), each when its flag bit (1, 2, 3) is clear (aletheia
/// `NNSi_G3dFuncSbc_MAT_InternalDefault`).
fn shift(r: &[u8]) -> Option<[f32; 6]> {
    let flags = rd16(r, 0x1E)?;
    if flags & 1 == 0 {
        return None;
    }
    let mut at = 44;
    let mut srt = TexSrt::IDENTITY;
    let two = |at: usize| -> Option<[f32; 2]> {
        let v = |a: usize| rd32(r, a).map(|v| v as i32 as f32 / 4096.0);
        Some([v(at)?, v(at + 4)?])
    };
    if flags & 2 == 0 {
        srt.scale = two(at)?;
        at += 8;
    }
    if flags & 4 == 0 {
        let v = |at: usize| rd16(r, at).map(|v| v as u16 as i16 as f32 / 4096.0);
        (srt.sin, srt.cos) = (v(at)?, v(at + 2)?);
        at += 4;
    }
    if flags & 8 == 0 {
        srt.trans = two(at)?;
    }
    Some(srt.matrix(rd16(r, 0x20)? as f32, rd16(r, 0x22)? as f32))
}

fn raw_materials(file: &[u8]) -> Option<Vec<Raw>> {
    let m = body(file)?;
    let b = m.get(rd32(m, 8)?..)?;
    let (names, at, _) = read_dictionary(b, 4)?;
    let mut out: Vec<Raw> = Vec::new();
    for (n, r) in names.iter().zip(&at) {
        let r = rd32(r, 0)?;
        let size = rd16(b, r + 2)?.max(44);
        out.push((text(n), b.get(r..r + size)?.to_vec(), None, None));
    }
    for which in 0..2 {
        let (names, recs, _) = read_dictionary(b, rd16(b, which * 2)?)?;
        for (n, r) in names.iter().zip(&recs) {
            for &i in b.get(rd16(r, 0)?..)?.get(..r[2] as usize)? {
                let o = out.get_mut(i as usize)?;
                *(if which == 0 { &mut o.2 } else { &mut o.3 }) = Some(text(n));
            }
        }
    }
    Some(out)
}

/// The model file at `at` in a member, its place in a set, and the member's
/// bytes behind it.
fn file_at(b: &[u8], at: usize) -> Option<(&[u8], usize)> {
    let size = rd32(b, at + 8)?;
    let index = meshedit::parts(b).iter().position(|&p| p == at)?;
    Some((b.get(at..at + size)?, index))
}

fn lit(view: &meshedit::ModelView, material: usize) -> bool {
    let mut d = view.draws.iter().filter(|d| d.material == material);
    d.any(|d| !view.shapes[d.shape].normals.is_empty())
}

/// Reads the model at `at` of a member.
pub fn source(bridge: &Bridge, m: Member, at: usize) -> Result<Source, Error> {
    let bytes = bridge.member(m)?;
    let bad = || Error::Refused("this model does not read".into());
    let (file, index) = file_at(&bytes, at).ok_or_else(bad)?;
    let raw = raw_materials(file).ok_or_else(bad)?;
    let view = meshedit::open(bridge, m, at)?;
    let set = match texture_archive(m.arc) {
        Some(arc) => Some(bridge.member(Member {
            arc,
            index: m.index,
        })?),
        None => None,
    };
    let own = set.as_deref().unwrap_or(file);
    let tex = container_block(own, b"TEX0").and_then(Tex0::parse);
    let image = |t: &str, p: Option<&str>| -> Option<Rgba> {
        let tex = tex.as_ref()?;
        let i = tex.textures.iter().position(|x| x.name == t)?;
        match p.and_then(|p| tex.palettes.iter().position(|x| x.name == p)) {
            Some(p) => tex.decode_with(i, p),
            None => tex.decode(i),
        }
    };
    let materials: Vec<SourceMaterial> = raw
        .into_iter()
        .enumerate()
        .map(|(i, (name, record, t, p))| SourceMaterial {
            image: t.as_ref().and_then(|t| image(t, p.as_deref())),
            texture: t.map(|t| (t, p)),
            lit: lit(&view, i),
            shift: shift(&record),
            name,
            record: record[..44].to_vec(),
        })
        .collect();
    let mut losses = Vec::new();
    if set.is_some() && BuildingSet::parse(&bytes).is_some_and(|s| s.animated(index)) {
        losses.push("Animations are not included.".into());
    }
    if view.draws.iter().any(|d| d.billboard.is_some()) {
        losses.push("Billboards no longer turn to the camera.".into());
    }
    if view
        .draws
        .iter()
        .any(|d| !view.shapes[d.shape].slots.is_empty())
    {
        losses.push("Skinned parts are in their rest pose, without weights.".into());
    }
    let gone: Vec<&str> = materials
        .iter()
        .filter(|x| x.image.is_none())
        .filter_map(|x| Some(x.texture.as_ref()?.0.as_str()))
        .collect();
    if !gone.is_empty() {
        losses.push(format!("Textures not found: {}.", gone.join(", ")));
    }
    Ok(Source {
        name: view.name,
        materials,
        losses,
    })
}

/// A node of the model: name, parent, its place under the parent.
struct Joint {
    name: String,
    parent: Option<usize>,
    local: Affine,
}

/// The nodes, and each node's place in the model.
fn joints(file: &[u8], model: &nsbmd::Model) -> Option<Vec<Joint>> {
    let m = body(file)?;
    let (names, ..) = read_dictionary(m, 0x40)?;
    let local = nsbmd::parse_nodes(m)?;
    let mut out: Vec<Joint> = names
        .iter()
        .zip(local)
        .map(|(n, local)| Joint {
            name: text(n),
            parent: None,
            local,
        })
        .collect();
    let mut at = rd32(m, 4)?;
    loop {
        let cmd = *m.get(at)?;
        let len = match cmd & 0x1F {
            0x00 | 0x0B => 0,
            0x01 => break,
            0x03..=0x05 => 1,
            0x02 | 0x0C | 0x0D => 2,
            0x06 => {
                let (n, p) = (*m.get(at + 1)? as usize, *m.get(at + 2)? as usize);
                if n != p && p < out.len() {
                    out.get_mut(n)?.parent = Some(p);
                }
                3 + (cmd >> 5 & 1) as usize + (cmd >> 6 & 1) as usize
            }
            0x07 | 0x08 => 1 + (cmd >> 5 & 1) as usize + (cmd >> 6 & 1) as usize,
            0x09 => 2 + 3 * *m.get(at + 2)? as usize,
            0x0A => 8,
            _ => return None,
        };
        at += 1 + len;
    }
    // Only when the chain gives every node its place.
    let place = |mut i: usize| {
        let mut a = out[i].local;
        for _ in 0..out.len() {
            match out[i].parent {
                Some(p) => (a, i) = (a.then(&out[p].local), p),
                None => return Some(a),
            }
        }
        None
    };
    (0..out.len())
        .all(|i| place(i).is_some_and(|a| near(&a, &model.nodes[i])))
        .then_some(out)
}

/// How each node turns the normals: as the parts, without their scale. The
/// game sends that as MTX_SCALE (aletheia `NNSi_G3dSendJointSRTBasic`), which
/// leaves the lights' matrix alone.
pub fn turns(file: &[u8]) -> Option<Vec<Affine>> {
    let model = nsbmd::parse(file)?;
    let joints = joints(file, &model)?;
    let m = body(file)?;
    let (_, recs, _) = read_dictionary(m, 0x40)?;
    let mut own = Vec::new();
    for (j, r) in joints.iter().zip(&recs) {
        let mut at = 0x40 + rd32(r, 0)?;
        let flags = rd16(m, at)?;
        at += 4 + if flags & 1 == 0 { 12 } else { 0 };
        at += match (flags & 2, flags & 8) {
            (0, 0) => 16,
            (0, _) => 4,
            _ => 0,
        };
        let mut a = Affine {
            t: [0.0; 3],
            r: j.local.r,
        };
        if flags & 4 == 0 {
            for (k, row) in a.r.iter_mut().enumerate() {
                let s = rd32(m, at + k * 4)? as i32 as f32 / 4096.0;
                if s != 0.0 {
                    *row = row.map(|v| v / s);
                }
            }
        }
        own.push(a);
    }
    let mut out = Vec::new();
    for mut i in 0..joints.len() {
        let mut a = own[i];
        while let Some(p) = joints[i].parent {
            (a, i) = (a.then(&own[p]), p);
        }
        out.push(a);
    }
    Some(out)
}

/// Mirrored: triangles come out the other way round.
fn mirrored(a: &Affine) -> bool {
    let [x, y, z] = a.r;
    x[0] * (y[1] * z[2] - y[2] * z[1]) - x[1] * (y[0] * z[2] - y[2] * z[0])
        + x[2] * (y[0] * z[1] - y[1] * z[0])
        < 0.0
}

fn near(a: &Affine, b: &Affine) -> bool {
    (0..3).all(|k| {
        (a.t[k] - b.t[k]).abs() < 0.01 && (0..3).all(|j| (a.r[k][j] - b.r[k][j]).abs() < 1e-4)
    })
}

/// A color as shown on screen in glTF's linear terms.
fn linear(v: f32) -> f32 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn five(c: u16) -> [f32; 3] {
    [0, 5, 10].map(|s| (c >> s & 31) as f32 / 31.0)
}

/// The buffer of a .glb and what describes it.
#[derive(Default)]
struct Out {
    bin: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
}

impl Out {
    fn view(&mut self, data: &[u8]) -> usize {
        self.bin.resize(self.bin.len().next_multiple_of(4), 0);
        self.views
            .push(json!({"buffer": 0, "byteOffset": self.bin.len(), "byteLength": data.len()}));
        self.bin.extend(data);
        self.views.len() - 1
    }

    fn floats<const N: usize>(&mut self, list: &[[f32; N]], range: bool) -> usize {
        let data: Vec<u8> = list
            .iter()
            .flatten()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        let view = self.view(&data);
        let kind = ["SCALAR", "VEC2", "VEC3"][N - 1];
        let mut a =
            json!({"bufferView": view, "componentType": 5126, "count": list.len(), "type": kind});
        if range {
            let of = |f: fn(f32, f32) -> f32| -> Vec<f32> {
                (0..N)
                    .map(|k| list.iter().map(|v| v[k]).reduce(f).unwrap_or(0.0))
                    .collect()
            };
            a["min"] = json!(of(f32::min));
            a["max"] = json!(of(f32::max));
        }
        self.accessors.push(a);
        self.accessors.len() - 1
    }

    fn indices(&mut self, list: &[u32]) -> usize {
        let data: Vec<u8> = list.iter().flat_map(|v| v.to_le_bytes()).collect();
        let view = self.view(&data);
        self.accessors.push(json!({"bufferView": view, "componentType": 5125, "count": list.len(), "type": "SCALAR"}));
        self.accessors.len() - 1
    }
}

/// A drawn part. `turn` takes its vertices to where they stand.
#[allow(clippy::too_many_arguments)]
fn part(
    out: &mut Out,
    s: &ShapeView,
    d: &meshedit::DrawView,
    fill: [f32; 3],
    size: Option<(usize, usize)>,
    shift: [f32; 6],
    flip: bool,
    single: Option<f32>,
    turn: Option<Affine>,
) -> Value {
    let n = s.pos.len() / 3;
    let matrix = |i: usize| {
        let m = &d.matrices[s.slots.get(i).copied().unwrap_or(0) as usize];
        Affine {
            r: [0, 3, 6].map(|k| [m[k], m[k + 1], m[k + 2]]),
            t: [m[9], m[10], m[11]],
        }
    };
    let mut pos = Vec::with_capacity(n);
    let mut normals = Vec::new();
    for i in 0..n {
        let p = [0, 1, 2].map(|k| s.pos[i * 3 + k] as f32 / 4096.0);
        pos.push(
            match single {
                // Under its node: only the model's own scale.
                Some(scale) => p.map(|v| v * scale),
                None => matrix(i).apply(p),
            }
            .map(|v| v / TILE),
        );
        if !s.normals.is_empty() {
            let v = [0, 1, 2].map(|k| s.normals[i * 3 + k] as f32 / 512.0);
            let place = matrix(i).r;
            let v = turn
                .unwrap_or(Affine {
                    t: [0.0; 3],
                    r: place,
                })
                .apply(v);
            // Under a node, what the node's own turn and scale make that of
            // (a normal goes through the inverse transposed).
            let v = match single {
                Some(_) => place.map(|r| r[0] * v[0] + r[1] * v[1] + r[2] * v[2]),
                None => v,
            };
            let len = v.iter().map(|x| x * x).sum::<f32>().sqrt();
            normals.push(if len > 0.0 {
                v.map(|x| x / len)
            } else {
                [0.0, 1.0, 0.0]
            });
        }
    }
    let mut attr = json!({"POSITION": out.floats(&pos, true)});
    if !normals.is_empty() {
        attr["NORMAL"] = json!(out.floats(&normals, false));
    } else {
        let c: Vec<[f32; 3]> = (0..n)
            .map(|i| s.colors.get(i).map_or(fill, |&c| five(c)).map(linear))
            .collect();
        attr["COLOR_0"] = json!(out.floats(&c, false));
    }
    if let Some((w, h)) = size {
        let uv: Vec<[f32; 2]> =
            s.uv.as_chunks::<2>()
                .0
                .iter()
                .map(|c| {
                    let [a, b, p, q, e, f] = shift;
                    [
                        (a * c[0] + p * c[1] + e) / w as f32,
                        (b * c[0] + q * c[1] + f) / h as f32,
                    ]
                })
                .collect();
        attr["TEXCOORD_0"] = json!(out.floats(&uv, false));
    }
    let mut tris = s.tris.clone();
    if flip {
        tris.as_chunks_mut::<3>()
            .0
            .iter_mut()
            .for_each(|t| t.swap(1, 2));
    }
    json!({"attributes": attr, "indices": out.indices(&tris), "material": d.material})
}

/// The model at `at` of a member as a .glb, and what it leaves out.
pub fn export(bridge: &Bridge, m: Member, at: usize) -> Result<(Vec<u8>, Vec<String>), Error> {
    let bytes = bridge.member(m)?;
    let bad = || Error::Refused("this model does not read".into());
    let (file, index) = file_at(&bytes, at).ok_or_else(bad)?;
    let model = nsbmd::parse(file).ok_or_else(bad)?;
    let view = meshedit::open(bridge, m, at)?;
    if view.shapes.iter().any(|s| s.locked) {
        return Err(Error::Refused(
            "this model has matrix commands kenon does not know".into(),
        ));
    }
    let src = source(bridge, m, at)?;
    let mut out = Out::default();
    let (mut materials, mut images, mut samplers, mut textures) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut seen = Vec::new();
    for (i, (s, x)) in src.materials.iter().zip(&model.materials).enumerate() {
        let mut alpha = if x.alpha < 31 { "BLEND" } else { "OPAQUE" };
        let c = if s.lit && x.flag & 0x40 != 0 && !mixed(&view, i) {
            x.diffuse
        } else {
            [1.0; 3]
        }
        .map(linear);
        let mut pbr = json!({
            "baseColorFactor": [c[0], c[1], c[2], x.alpha as f32 / 31.0],
            "metallicFactor": 0.0, "roughnessFactor": 1.0,
        });
        if let (Some(img), Some((t, _))) = (&s.image, &s.texture) {
            let clear = |r: std::ops::Range<u8>| {
                img.pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|p| r.contains(&p[3]))
            };
            if clear(1..255) {
                alpha = "BLEND";
            } else if alpha == "OPAQUE" && clear(0..1) {
                alpha = "MASK";
            }
            // One picture for each texture and palette.
            let image = match seen.iter().find(|(t, _)| *t == &s.texture) {
                Some(&(_, image)) => image,
                None => {
                    let v = out.view(&crate::maprender::encode_png_fast(img));
                    images.push(json!({"bufferView": v, "mimeType": "image/png", "name": t}));
                    seen.push((&s.texture, images.len() - 1));
                    images.len() - 1
                }
            };
            let wrap = |k: usize| match (x.repeat[k], x.flip[k]) {
                (false, _) => 33071,
                (true, true) => 33648,
                (true, false) => 10497,
            };
            samplers.push(
                json!({"magFilter": 9728, "minFilter": 9728, "wrapS": wrap(0), "wrapT": wrap(1)}),
            );
            textures.push(json!({"sampler": samplers.len() - 1, "source": image}));
            pbr["baseColorTexture"] = json!({"index": textures.len() - 1});
        }
        let mut o = json!({
            "name": s.name, "pbrMetallicRoughness": pbr, "alphaMode": alpha,
            "doubleSided": matches!(x.cull, Cull::Both | Cull::Neither),
        });
        if alpha == "MASK" {
            o["alphaCutoff"] = json!(0.5);
        }
        materials.push(o);
    }

    let joints = joints(file, &model).unwrap_or_default();
    let turns = turns(file).unwrap_or_default();
    let mut meshes = Vec::new();
    let origin = Origin {
        member: m,
        index,
        name: view.name.clone(),
    };
    let mut nodes = vec![json!({"name": origin.label()})];
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); joints.len() + 1];
    for (i, j) in joints.iter().enumerate() {
        let (r, t) = (j.local.r, j.local.t.map(|v| v / TILE));
        let mut n = json!({"name": j.name});
        if !near(&j.local, &Affine::IDENTITY) {
            n["matrix"] = json!([
                r[0][0], r[0][1], r[0][2], 0.0, r[1][0], r[1][1], r[1][2], 0.0, r[2][0], r[2][1],
                r[2][2], 0.0, t[0], t[1], t[2], 1.0
            ]);
        }
        nodes.push(n);
        children[j.parent.map_or(0, |p| p + 1)].push(i + 1);
    }
    // The parts of each node, and those with a place of their own (0).
    let mut under: Vec<Vec<Value>> = vec![Vec::new(); joints.len() + 1];
    let same = model.draws.len() == view.draws.len();
    let mut free = Vec::new();
    for (k, d) in view.draws.iter().enumerate() {
        let s = &view.shapes[d.shape];
        if s.tris.is_empty() {
            continue;
        }
        let x = &model.materials[d.material];
        let fill = if view.materials[d.material].fills {
            x.diffuse
        } else {
            [1.0; 3]
        };
        let size = src.materials[d.material]
            .image
            .as_ref()
            .map(|i| (i.width, i.height));
        // The matrix is the node's place and the model's scale.
        let node = (same && !joints.is_empty() && s.slots.is_empty())
            .then_some(&model.draws[..])
            .map(|l| l[k].node)
            .filter(|&n| {
                let (a, w, p) = (&d.matrices[0], &model.nodes[n], model.pos_scale);
                (0..9).all(|i| (a[i] - w.r[i / 3][i % 3] * p).abs() < 1e-3 * p.max(1.0))
                    && (0..3).all(|i| (a[9 + i] - w.t[i]).abs() < 0.01)
            });
        let v = part(
            &mut out,
            s,
            d,
            fill,
            size,
            src.materials[d.material]
                .shift
                .unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]),
            // A viewer turns the triangles of a mirrored node, the DS does not.
            (x.cull == Cull::Back) ^ node.is_some_and(|n| mirrored(&model.nodes[n])),
            node.map(|_| model.pos_scale),
            (same && s.slots.is_empty())
                .then_some(&model.draws[..])
                .and_then(|l| turns.get(l[k].node).copied()),
        );
        match node {
            Some(n) => under[n + 1].push(v),
            None => free.push((x.name.clone(), v)),
        }
    }
    for (i, prims) in under.into_iter().enumerate() {
        if !prims.is_empty() {
            meshes.push(json!({"name": joints[i - 1].name, "primitives": prims}));
            nodes[i]["mesh"] = json!(meshes.len() - 1);
        }
    }
    for (name, prim) in free {
        meshes.push(json!({"name": name, "primitives": [prim]}));
        nodes.push(json!({"name": name, "mesh": meshes.len() - 1}));
        children[0].push(nodes.len() - 1);
    }
    if meshes.is_empty() {
        return Err(Error::Refused("this model draws nothing".into()));
    }
    for (i, c) in children.into_iter().enumerate() {
        if !c.is_empty() {
            nodes[i]["children"] = json!(c);
        }
    }

    out.bin.resize(out.bin.len().next_multiple_of(4), 0);
    let mut doc = json!({
        "asset": {"version": "2.0", "generator": "kenon"},
        "scene": 0, "scenes": [{"nodes": [0]}],
        "nodes": nodes, "meshes": meshes,
        "buffers": [{"byteLength": out.bin.len()}],
        "bufferViews": out.views, "accessors": out.accessors,
    });
    // glTF allows no empty lists.
    for (key, list) in [
        ("materials", materials),
        ("textures", textures),
        ("images", images),
        ("samplers", samplers),
    ] {
        if !list.is_empty() {
            doc[key] = json!(list);
        }
    }
    let mut text = doc.to_string().into_bytes();
    text.resize(text.len().next_multiple_of(4), b' ');
    let mut glb = b"glTF".to_vec();
    glb.extend(2u32.to_le_bytes());
    glb.extend(((28 + text.len() + out.bin.len()) as u32).to_le_bytes());
    for (kind, data) in [(0x4E4F_534Au32, &text), (0x004E_4942, &out.bin)] {
        glb.extend((data.len() as u32).to_le_bytes());
        glb.extend(kind.to_le_bytes());
        glb.extend(data);
    }
    Ok((glb, src.losses))
}

/// A material draws both with and without normals.
fn mixed(view: &meshedit::ModelView, material: usize) -> bool {
    let mut d = view.draws.iter().filter(|d| d.material == material);
    d.any(|d| view.shapes[d.shape].normals.is_empty())
}

/// Writes the model at `at` of a member to a .glb file. Returns what the
/// file leaves out.
pub fn save(bridge: &Bridge, m: Member, at: usize, path: &Path) -> Result<Vec<String>, Error> {
    let (glb, notes) = export(bridge, m, at)?;
    std::fs::write(path, glb)
        .map_err(|e| Error::Refused(format!("could not write the file: {e}")))?;
    Ok(notes)
}
