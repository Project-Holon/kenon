//! Brings a mesh made in a 3D program (.glb, or .obj with its .mtl and PNG
//! textures) into the game as a building or prop model.
//!
//! The models of the maps sit in sets, one per area (a/2/2/9 outdoors,
//! a/2/3/0 indoors). Such a member starts with "AB" and a u8 of twice the
//! model count, then a u32 offset per definition, per model file, and the
//! end. The game (aletheia `ov021/field_buildmodel.c`) gives each model its
//! textures by name from the member of the same number in a/1/7/7 or
//! a/1/7/6, never from the model's own file, so an import writes both. A set
//! holds up to 127 models, so one can be added behind the game's own.
//!
//! A definition holds u16 the model's id (below 400), u16 what it is (0
//! scenery, 1 and 2 doors, more are single things of events), then at 0x10
//! u8 how its animations run (0 none, 1 always, 2 when an event plays them, 3
//! by the time of day) and at 0x14 the offsets of up to four, -1 for none.
//! Animations move the parts and materials of the model they were made for.
//! An import has parts of its own, so it stands still: scenery loses its
//! animations, and a model that events play is not replaced.
//!
//! For the rest of kenon:
//! - `targets`: the models of a set and what is known of them
//! - `free_id`, `add_model`: a model file with its textures as a new model
//! - `import`, `preview`: a mesh file as a new model or over one
//! - `remove`: takes an added model and its textures away
//! - `texture_archive`, `BuildingSet`: the two members of a set
//! - `meshexport::export`, `meshexport::save`: a model as a .glb
//!
//! Axes: the game's are those of glTF, y up and the front towards +z, with
//! triangles wound counter-clockwise. One tile is 16 world units.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::bridge::{Bridge, Error, Member};
use crate::g3d::Format;
use crate::image::Rgba;
use crate::meshexport::{self, Origin, Source, SourceMaterial};
use crate::nclr::{bgr555_to_rgba, rgb_to_bgr555};
use crate::nsbmd::{self, Cull, Triangle};
use crate::nsbmd_write::{self as writer, Keep, MatOut, ShapeOut, TexOut, TexSet};

pub const TILE: f32 = 16.0;
/// Triangles the DS can draw in one frame.
pub const FRAME_TRIANGLES: usize = 2048;
const MAX_ID: u16 = 0x190;
const MAX_MODELS: usize = 0x7F;

fn no<T>(s: impl Into<String>) -> Result<T, Error> {
    Err(Error::Refused(s.into()))
}

fn rd16(b: &[u8], at: usize) -> Option<u16> {
    b.get(at..at + 2).map(|x| u16::from_le_bytes([x[0], x[1]]))
}

fn rd32(b: &[u8], at: usize) -> Option<u32> {
    b.get(at..at + 4)
        .map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]))
}

/// A mesh as read from a file: file units, texture coordinates 0 to 1 with
/// v downwards.
#[derive(Debug, Clone, Default)]
pub struct Mesh {
    pub materials: Vec<MeshMaterial>,
    /// Triangles with the material they use.
    pub parts: Vec<(usize, Vec<Triangle>)>,
    pub notes: Vec<String>,
    /// The game's model it was exported from.
    pub from: Option<Origin>,
}

#[derive(Debug, Clone)]
pub struct MeshMaterial {
    pub name: String,
    pub image: Option<Rgba>,
    /// Multiplies the texture and the vertex colors (as shown on screen).
    pub color: [f32; 3],
    pub alpha: f32,
    pub both_sides: bool,
    pub repeat: [bool; 2],
    pub flip: [bool; 2],
    /// What the import leaves out of it.
    pub notes: Vec<String>,
}

impl MeshMaterial {
    fn plain(name: &str) -> Self {
        MeshMaterial {
            name: name.into(),
            image: None,
            color: [1.0; 3],
            alpha: 1.0,
            both_sides: false,
            repeat: [true; 2],
            flip: [false; 2],
            notes: Vec::new(),
        }
    }

    fn no_maps(&mut self) {
        self.notes.push(format!(
            "Of the pictures of {}, only the base color is used.",
            self.name
        ));
    }
}

/// Reads a .glb or .obj file. An .obj's materials and pictures are read from
/// beside it.
pub fn read(path: &Path) -> Result<Mesh, Error> {
    let open = |p: &Path| {
        std::fs::read(p).map_err(|e| {
            let n = p.file_name().unwrap_or_default().to_string_lossy();
            Error::Refused(format!("could not read {n}: {e}"))
        })
    };
    let bytes = open(path)?;
    let ext = path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    match ext.as_str() {
        "glb" => read_glb(&bytes),
        "obj" => {
            let dir = path.parent().unwrap_or(Path::new("."));
            read_obj(&String::from_utf8_lossy(&bytes), &|name| {
                open(&dir.join(name.replace('\\', "/")))
            })
        }
        _ => no("choose a .glb or .obj file"),
    }
}

/// A linear color value as shown on screen.
fn srgb(v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    if v <= 0.0031308 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

type Mat4 = [[f32; 4]; 4];

/// `a` after `b`, columns first as glTF stores them.
fn mul(a: &Mat4, b: &Mat4) -> Mat4 {
    let mut o = [[0.0; 4]; 4];
    for (c, col) in o.iter_mut().enumerate() {
        for (r, v) in col.iter_mut().enumerate() {
            *v = (0..4).map(|k| a[k][r] * b[c][k]).sum();
        }
    }
    o
}

struct Glb<'a> {
    json: Value,
    bin: &'a [u8],
}

fn num(v: &Value, key: &str) -> Option<usize> {
    v.get(key)?.as_u64().map(|n| n as usize)
}

fn floats<const N: usize>(v: Option<&Value>, default: [f32; N]) -> [f32; N] {
    let mut out = default;
    if let Some(list) = v.and_then(Value::as_array) {
        for (o, x) in out.iter_mut().zip(list) {
            *o = x.as_f64().unwrap_or(0.0) as f32;
        }
    }
    out
}

impl<'a> Glb<'a> {
    fn item(&self, list: &str, i: usize) -> Result<&Value, Error> {
        self.json
            .get(list)
            .and_then(|l| l.get(i))
            .ok_or_else(|| Error::Refused(format!("the file names {list} {i}, which it lacks")))
    }

    fn view(&self, i: usize) -> Result<(&'a [u8], usize), Error> {
        let v = self.item("bufferViews", i)?;
        if num(v, "buffer").unwrap_or(0) != 0 {
            return no("the file keeps data outside itself. Export it as one .glb");
        }
        let at = num(v, "byteOffset").unwrap_or(0);
        let len = num(v, "byteLength").unwrap_or(0);
        let data = at
            .checked_add(len)
            .and_then(|end| self.bin.get(at..end))
            .ok_or_else(|| Error::Refused("the file is cut short".into()))?;
        Ok((data, num(v, "byteStride").unwrap_or(0)))
    }

    /// An accessor's values, `N` to an element (missing ones are 1).
    fn values<const N: usize>(&self, i: usize) -> Result<Vec<[f32; N]>, Error> {
        let a = self.item("accessors", i)?;
        if a.get("sparse").is_some() {
            return no("the file uses sparse data, which is not supported");
        }
        let n = match a.get("type").and_then(Value::as_str) {
            Some("SCALAR") => 1,
            Some("VEC2") => 2,
            Some("VEC3") => 3,
            Some("VEC4") => 4,
            _ => return no("the file holds data of an unknown kind"),
        };
        let kind = num(a, "componentType").unwrap_or(0);
        let norm = a.get("normalized").and_then(Value::as_bool) == Some(true);
        let (width, top) = match kind {
            5120 => (1, 127.0),
            5121 => (1, 255.0),
            5122 => (2, 32767.0),
            5123 => (2, 65535.0),
            5125 => (4, 1.0),
            5126 => (4, 1.0),
            _ => return no("the file holds data of an unknown kind"),
        };
        let Some(view) = num(a, "bufferView") else {
            return no("the mesh data is compressed. Export it without compression");
        };
        let (data, stride) = self.view(view)?;
        let stride = if stride == 0 { width * n } else { stride };
        let start = num(a, "byteOffset").unwrap_or(0);
        let count = num(a, "count").unwrap_or(0);
        if count > data.len() {
            return no("the file is cut short");
        }
        let mut out = Vec::with_capacity(count);
        for e in 0..count {
            let mut v = [1.0; N];
            for (k, o) in v.iter_mut().enumerate().take(n) {
                let at = start + e * stride + k * width;
                let b = data
                    .get(at..at + width)
                    .ok_or_else(|| Error::Refused("the file is cut short".into()))?;
                let raw = match kind {
                    5120 => b[0] as i8 as f32,
                    5121 => b[0] as f32,
                    5122 => i16::from_le_bytes([b[0], b[1]]) as f32,
                    5123 => u16::from_le_bytes([b[0], b[1]]) as f32,
                    5125 => u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32,
                    _ => f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
                };
                *o = if norm { (raw / top).max(-1.0) } else { raw };
                if !o.is_finite() {
                    return no("the mesh has a point that is not a number");
                }
            }
            out.push(v);
        }
        Ok(out)
    }

    fn material(&self, m: &Value, i: usize) -> Result<MeshMaterial, Error> {
        let name = m.get("name").and_then(Value::as_str);
        let mut out = MeshMaterial::plain(name.unwrap_or(&format!("material {}", i + 1)));
        out.both_sides = m.get("doubleSided").and_then(Value::as_bool) == Some(true);
        let pbr = m.get("pbrMetallicRoughness");
        let c = floats(pbr.and_then(|p| p.get("baseColorFactor")), [1.0f32; 4]);
        out.color = [srgb(c[0]), srgb(c[1]), srgb(c[2])];
        if ["normalTexture", "emissiveTexture", "occlusionTexture"]
            .iter()
            .any(|k| m.get(k).is_some())
            || pbr.is_some_and(|p| p.get("metallicRoughnessTexture").is_some())
        {
            out.no_maps();
        }
        let mode = m.get("alphaMode").and_then(Value::as_str);
        if mode == Some("BLEND") {
            out.alpha = c[3];
        }
        let Some(tex) = pbr.and_then(|p| p.get("baseColorTexture")) else {
            return Ok(out);
        };
        if num(tex, "texCoord").unwrap_or(0) != 0 {
            return no(format!("{} uses a second UV map. Use the first", out.name));
        }
        if tex
            .get("extensions")
            .is_some_and(|x| x.get("KHR_texture_transform").is_some())
        {
            return no(format!(
                "{} moves, turns or scales its texture. Do that in the UV map instead",
                out.name
            ));
        }
        let t = self.item("textures", num(tex, "index").unwrap_or(0))?;
        if let Some(s) = num(t, "sampler") {
            let s = self.item("samplers", s)?;
            for (k, key) in ["wrapS", "wrapT"].iter().enumerate() {
                let wrap = num(s, key).unwrap_or(10497);
                out.repeat[k] = wrap != 33071;
                out.flip[k] = wrap == 33648;
            }
        }
        let Some(source) = num(t, "source") else {
            return no(format!("the picture of {} is not a PNG", out.name));
        };
        let img = self.item("images", source)?;
        let Some(view) = num(img, "bufferView") else {
            return no("the pictures are outside the file. Export it as one .glb");
        };
        let (png, _) = self.view(view)?;
        let mut img = picture(png, &out.name)?;
        // The file says what the picture's opacity means.
        let solid = |a: u8| match mode {
            Some("BLEND") => None,
            Some("MASK") => {
                let cut = m.get("alphaCutoff").and_then(Value::as_f64).unwrap_or(0.5);
                Some(a as f64 / 255.0 * c[3] as f64 >= cut)
            }
            _ => Some(true),
        };
        let mut ignored = false;
        for p in img.pixels.as_chunks_mut::<4>().0.iter_mut() {
            if let Some(solid) = solid(p[3]) {
                ignored |= mode != Some("MASK") && p[3] < 255;
                p[3] = if solid { 255 } else { 0 };
            }
        }
        if ignored {
            out.notes.push(format!(
                "The texture of {} has transparent pixels, but its material is opaque. They become solid.",
                out.name
            ));
        }
        out.image = Some(img);
        Ok(out)
    }

    /// Adds the meshes under a node.
    fn node(&self, i: usize, above: &Mat4, depth: usize, mesh: &mut Mesh) -> Result<(), Error> {
        if depth > 64 {
            return no("the file's objects are nested in a loop");
        }
        let n = self.item("nodes", i)?;
        if mesh.from.is_none() {
            let name = n.get("name").and_then(Value::as_str);
            mesh.from = name.and_then(Origin::read);
        }
        let local = if let Some(m) = n.get("matrix") {
            let v = floats(Some(m), [0.0f32; 16]);
            std::array::from_fn(|c| std::array::from_fn(|r| v[c * 4 + r]))
        } else {
            let t = floats(n.get("translation"), [0.0f32; 3]);
            let [x, y, z, w] = floats(n.get("rotation"), [0.0f32, 0.0, 0.0, 1.0]);
            let s = floats(n.get("scale"), [1.0f32; 3]);
            let r = [
                [
                    1.0 - 2.0 * (y * y + z * z),
                    2.0 * (x * y + z * w),
                    2.0 * (x * z - y * w),
                ],
                [
                    2.0 * (x * y - z * w),
                    1.0 - 2.0 * (x * x + z * z),
                    2.0 * (y * z + x * w),
                ],
                [
                    2.0 * (x * z + y * w),
                    2.0 * (y * z - x * w),
                    1.0 - 2.0 * (x * x + y * y),
                ],
            ];
            let col = |k: usize| [r[k][0] * s[k], r[k][1] * s[k], r[k][2] * s[k], 0.0];
            [col(0), col(1), col(2), [t[0], t[1], t[2], 1.0]]
        };
        let world = mul(above, &local);
        if n.get("skin").is_some() {
            mesh.notes
                .push("The mesh has bones. It is taken as it stands without them.".into());
        }
        if let Some(m) = num(n, "mesh") {
            let prims = self.item("meshes", m)?.get("primitives");
            for p in prims.and_then(Value::as_array).into_iter().flatten() {
                self.primitive(p, &world, mesh)?;
            }
        }
        for c in n
            .get("children")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            self.node(c.as_u64().unwrap_or(0) as usize, &world, depth + 1, mesh)?;
        }
        Ok(())
    }

    fn primitive(&self, p: &Value, world: &Mat4, mesh: &mut Mesh) -> Result<(), Error> {
        if p.get("targets").is_some() {
            mesh.notes
                .push("The mesh has shape keys. It is taken as it stands without them.".into());
        }
        let mode = num(p, "mode").unwrap_or(4);
        if !(4..=6).contains(&mode) {
            mesh.notes
                .push("Loose points and lines are left out.".into());
            return Ok(());
        }
        let attr = |k: &str| p.get("attributes").and_then(|a| num(a, k));
        let Some(pos) = attr("POSITION") else {
            return Ok(());
        };
        let pos = self.values::<3>(pos)?;
        let uv = match attr("TEXCOORD_0") {
            Some(i) => self.values::<2>(i)?,
            None => Vec::new(),
        };
        let normal = match attr("NORMAL") {
            Some(i) => self.values::<3>(i)?,
            None => Vec::new(),
        };
        let color = match attr("COLOR_0") {
            Some(i) => self.values::<3>(i)?,
            None => Vec::new(),
        };
        let index: Vec<usize> = match num(p, "indices") {
            Some(i) => self.indices(i)?,
            None => (0..pos.len()).collect(),
        };
        let m = world;
        // A mirrored object turns its triangles inside out.
        let mirrored = m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
            - m[1][0] * (m[0][1] * m[2][2] - m[0][2] * m[2][1])
            + m[2][0] * (m[0][1] * m[1][2] - m[0][2] * m[1][1])
            < 0.0;
        // Normals turn with the inverse transposed: up to a factor, what each
        // pair of the other two axes spans.
        let cross = |a: [f32; 4], b: [f32; 4]| {
            [
                a[1] * b[2] - a[2] * b[1],
                a[2] * b[0] - a[0] * b[2],
                a[0] * b[1] - a[1] * b[0],
            ]
        };
        let turn = [
            cross(world[1], world[2]),
            cross(world[2], world[0]),
            cross(world[0], world[1]),
        ];
        let vertex = |i: usize| {
            let q = *pos.get(i)?;
            let at = std::array::from_fn(|r| {
                q[0] * world[0][r] + q[1] * world[1][r] + q[2] * world[2][r] + world[3][r]
            });
            let mut v = writer::vertex(
                at,
                uv.get(i).copied().unwrap_or_default(),
                color.get(i).map_or([1.0; 3], |c| c.map(srgb)),
            );
            if let Some(n) = normal.get(i) {
                let n: [f32; 3] =
                    std::array::from_fn(|r| (0..3).map(|c| n[c] * turn[c][r]).sum::<f32>());
                let len = n.iter().map(|x| x * x).sum::<f32>().sqrt();
                if len > 0.0 {
                    v.normal = n.map(|x| if mirrored { -x } else { x } / len);
                }
            }
            Some(v)
        };
        let faces: Vec<[usize; 3]> = match mode {
            4 => index
                .as_chunks::<3>()
                .0
                .iter()
                .map(|t| [t[0], t[1], t[2]])
                .collect(),
            5 => index
                .windows(3)
                .enumerate()
                .map(|(i, t)| {
                    if i % 2 == 0 {
                        [t[0], t[1], t[2]]
                    } else {
                        [t[1], t[0], t[2]]
                    }
                })
                .collect(),
            _ => (2..index.len())
                .map(|i| [index[0], index[i - 1], index[i]])
                .collect(),
        };
        let mut tris = Vec::with_capacity(faces.len());
        for mut f in faces {
            if mirrored {
                f.swap(1, 2);
            }
            let (Some(a), Some(b), Some(c)) = (vertex(f[0]), vertex(f[1]), vertex(f[2])) else {
                return no("a triangle names a point the mesh does not have");
            };
            tris.push([a, b, c]);
        }
        // Without a material: one plain white at the end of the list.
        let last = mesh.materials.len() - 1;
        let material = num(p, "material").unwrap_or(last);
        if material > last {
            return no("the mesh names a material the file lacks");
        }
        mesh.parts.push((material, tris));
        Ok(())
    }

    fn indices(&self, i: usize) -> Result<Vec<usize>, Error> {
        // u32 indices past 2^24 would not fit a float, far above any limit
        // here: such a mesh is refused for its triangles.
        Ok(self
            .values::<1>(i)?
            .into_iter()
            .map(|v| v[0] as usize)
            .collect())
    }
}

fn picture(bytes: &[u8], of: &str) -> Result<Rgba, Error> {
    if !bytes.starts_with(b"\x89PNG") {
        return no(format!(
            "the picture of {of} is not a PNG. Export with PNG textures"
        ));
    }
    crate::import::decode_png(bytes)
}

/// Reads a binary glTF 2.0 file.
pub fn read_glb(b: &[u8]) -> Result<Mesh, Error> {
    if b.get(..4) != Some(b"glTF") || rd32(b, 4) != Some(2) {
        return no("not a binary glTF 2.0 file");
    }
    let (mut at, mut json, mut bin) = (12usize, None, &[][..]);
    while let (Some(len), Some(kind)) = (rd32(b, at), rd32(b, at + 4)) {
        let Some(data) = b.get(at + 8..(at + 8).saturating_add(len as usize)) else {
            return no("the file is cut short");
        };
        match kind {
            0x4E4F_534A => json = Some(data),
            0x004E_4942 if bin.is_empty() => bin = data,
            _ => {}
        }
        at += 8 + len as usize;
    }
    let json: Value = serde_json::from_slice(json.unwrap_or_default())
        .map_err(|e| Error::Refused(format!("the file's description does not read: {e}")))?;
    if let Some(need) = json.get("extensionsRequired").and_then(Value::as_array) {
        if let Some(x) = need.iter().filter_map(Value::as_str).next() {
            return no(format!(
                "the file needs {x}, which is not supported. Export it without compression"
            ));
        }
    }
    let glb = Glb { json, bin };
    let mut mesh = Mesh::default();
    let list = glb.json.get("materials").and_then(Value::as_array);
    for (i, m) in list.into_iter().flatten().enumerate() {
        mesh.materials.push(glb.material(m, i)?);
    }
    mesh.materials.push(MeshMaterial::plain("plain"));
    if glb.json.get("animations").is_some() {
        mesh.notes
            .push("The file has animations. The import stands still.".into());
    }
    let scene = num(&glb.json, "scene").unwrap_or(0);
    let mut id = [[0.0; 4]; 4];
    for (k, c) in id.iter_mut().enumerate() {
        c[k] = 1.0;
    }
    for n in glb
        .item("scenes", scene)?
        .get("nodes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        glb.node(n.as_u64().unwrap_or(0) as usize, &id, 0, &mut mesh)?;
    }
    finish(mesh)
}

fn finish(mut mesh: Mesh) -> Result<Mesh, Error> {
    mesh.notes.sort();
    mesh.notes.dedup();
    mesh.parts.retain(|p| !p.1.is_empty());
    if mesh.parts.is_empty() {
        return no("the file has no triangles");
    }
    Ok(mesh)
}

type Load<'a> = &'a dyn Fn(&str) -> Result<Vec<u8>, Error>;

/// Reads a Wavefront OBJ. `load` gives the files it names.
pub fn read_obj(text: &str, load: Load) -> Result<Mesh, Error> {
    let mut mesh = Mesh::default();
    let mut by_name: BTreeMap<String, usize> = BTreeMap::new();
    let (mut pos, mut uvs, mut normals) = (Vec::new(), Vec::new(), Vec::new());
    let mut faces: BTreeMap<usize, Vec<Triangle>> = BTreeMap::new();
    let mut current = None;
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        let (key, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let rest = rest.trim();
        let bad = || Error::Refused(format!("line {} of the .obj does not read", n + 1));
        let list = || -> Result<Vec<f32>, Error> {
            rest.split_whitespace()
                .map(|v| v.parse().ok().filter(|v: &f32| v.is_finite()))
                .collect::<Option<_>>()
                .ok_or_else(bad)
        };
        match key {
            "v" => {
                let v = list()?;
                if v.len() < 3 {
                    return Err(bad());
                }
                let c = if v.len() >= 6 {
                    [v[3], v[4], v[5]]
                } else {
                    [1.0; 3]
                };
                pos.push(([v[0], v[1], v[2]], c));
            }
            "vt" => {
                let v = list()?;
                // OBJ counts v upwards.
                uvs.push([
                    *v.first().ok_or_else(bad)?,
                    1.0 - v.get(1).copied().unwrap_or(0.0),
                ]);
            }
            "vn" => {
                let v = list()?;
                normals.push([0, 1, 2].map(|k| v.get(k).copied().unwrap_or(0.0)));
            }
            "mtllib" => read_mtl(
                &String::from_utf8_lossy(&load(rest)?),
                load,
                &mut mesh,
                &mut by_name,
            )?,
            "usemtl" => {
                current = Some(*by_name.entry(rest.into()).or_insert_with(|| {
                    mesh.notes
                        .push(format!("Material {rest} is not in the .mtl file."));
                    mesh.materials.push(MeshMaterial::plain(rest));
                    mesh.materials.len() - 1
                }));
            }
            "f" => {
                let mut run = Vec::new();
                for corner in rest.split_whitespace() {
                    let mut it = corner.split('/');
                    let mut pick = |len: usize| -> Result<Option<usize>, Error> {
                        let Some(s) = it.next().filter(|s| !s.is_empty()) else {
                            return Ok(None);
                        };
                        let i: i64 = s.parse().map_err(|_| bad())?;
                        let i = if i < 0 { len as i64 + i } else { i - 1 };
                        if (0..len as i64).contains(&i) {
                            Ok(Some(i as usize))
                        } else {
                            Err(bad())
                        }
                    };
                    let p = pos[pick(pos.len())?.ok_or_else(bad)?];
                    let uv = pick(uvs.len())?.map_or([0.0; 2], |i| uvs[i]);
                    let mut v = writer::vertex(p.0, uv, p.1);
                    if let Some(i) = pick(normals.len())? {
                        let n: [f32; 3] = normals[i];
                        let len = n.iter().map(|x| x * x).sum::<f32>().sqrt();
                        if len > 0.0 {
                            v.normal = n.map(|x| x / len);
                        }
                    }
                    run.push(v);
                }
                let m = *current.get_or_insert_with(|| {
                    mesh.materials.push(MeshMaterial::plain("plain"));
                    mesh.materials.len() - 1
                });
                let out = faces.entry(m).or_default();
                for i in 2..run.len() {
                    out.push([run[0], run[i - 1], run[i]]);
                }
            }
            _ => {}
        }
    }
    mesh.parts = faces.into_iter().collect();
    finish(mesh)
}

fn read_mtl(
    text: &str,
    load: Load,
    mesh: &mut Mesh,
    by_name: &mut BTreeMap<String, usize>,
) -> Result<(), Error> {
    let first = mesh.materials.len();
    // Blender writes linear colors here and names itself in the first line.
    // Others write them as shown on screen.
    let linear = text.starts_with("# Blender");
    for line in text.lines() {
        let line = line.trim();
        let (key, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let rest = rest.trim();
        if key == "newmtl" {
            by_name.insert(rest.into(), mesh.materials.len());
            mesh.materials.push(MeshMaterial::plain(rest));
            continue;
        }
        if mesh.materials.len() == first {
            continue;
        }
        let m = mesh.materials.last_mut().unwrap();
        let v: Vec<f32> = rest
            .split_whitespace()
            .filter_map(|x| x.parse().ok())
            .collect();
        match key {
            "Kd" if v.len() >= 3 => {
                m.color = [v[0], v[1], v[2]];
                if linear {
                    m.color = m.color.map(srgb);
                }
            }
            "d" if !v.is_empty() => m.alpha = v[0],
            "Tr" if !v.is_empty() => m.alpha = 1.0 - v[0],
            "map_Kd" => {
                // Options come first ("-s 1 1 1 wood.png").
                let file = if rest.starts_with('-') {
                    // Repeats of 1 and moves of 0 change nothing.
                    let mut plain = true;
                    let mut option = "";
                    for w in rest.split_whitespace() {
                        match w.parse::<f32>() {
                            Ok(v) if option == "-s" => plain &= v == 1.0,
                            Ok(v) if option == "-o" => plain &= v == 0.0,
                            Err(_) if w.starts_with('-') => {
                                option = w;
                                plain &= w == "-s" || w == "-o";
                            }
                            _ => {}
                        }
                    }
                    if !plain {
                        m.notes.push(format!(
                            "The .mtl file has options for the texture of {}. They are left out.",
                            m.name
                        ));
                    }
                    rest.rsplit(char::is_whitespace).next().unwrap_or(rest)
                } else {
                    rest
                };
                m.image = Some(picture(&load(file)?, &m.name)?);
                // The picture gives the color. Programs write any Kd here.
                m.color = [1.0; 3];
            }
            "map_d" => m.notes.push(format!(
                "The opacity picture of {} is left out. Put the opacity in the texture.",
                m.name
            )),
            k if (k.starts_with("map_") || k.eq_ignore_ascii_case("bump") || k == "norm")
                && m.notes.is_empty() =>
            {
                m.no_maps()
            }
            _ => {}
        }
    }
    Ok(())
}

/// How a mesh is brought in.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Options {
    /// Tiles per file unit.
    pub scale: f32,
    /// Textures are made smaller until no side is longer.
    pub max_texture: usize,
    /// Colors per texture: 16 or 256.
    pub colors: usize,
    /// Every face shows from behind too, whatever the file says.
    pub both_sides: bool,
    /// A material that has the name of one of the model the file was made
    /// from takes its settings.
    pub keep: bool,
    /// Flat pieces of four corners are written as one polygon.
    pub quads: bool,
    /// The most triangles, or polygons with `quads`.
    pub most: usize,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            scale: 1.0,
            max_texture: 128,
            colors: 16,
            both_sides: false,
            keep: true,
            quads: false,
            most: FRAME_TRIANGLES,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextureReport {
    pub name: String,
    pub width: usize,
    pub height: usize,
    pub from_width: usize,
    pub from_height: usize,
    /// The colors it has, and had before they were brought down to fit.
    pub colors: usize,
    pub from_colors: usize,
}

/// A mesh in the game's terms, ready to write.
#[derive(Debug, Clone)]
pub struct Converted {
    pub mats: Vec<MatOut>,
    pub shapes: Vec<ShapeOut>,
    pub textures: Vec<TexOut>,
    pub reports: Vec<TextureReport>,
    pub notes: Vec<String>,
    /// Reasons it cannot be used as it is.
    pub problems: Vec<String>,
}

/// The nearest size the DS has for a texture side.
pub(crate) fn side(n: usize, max: usize) -> usize {
    let max = max.clamp(8, 1024);
    let up = n.max(1).next_power_of_two();
    // Halfway between two sizes goes up.
    let near = if up > n && n * 4 < up * 3 { up / 2 } else { up };
    near.clamp(8, max)
}

/// The picture at another size: each new pixel is the mean of the pixels
/// under it, colors weighted by opacity.
pub(crate) fn resize(img: &Rgba, w: usize, h: usize) -> Rgba {
    if (img.width, img.height) == (w, h) {
        return img.clone();
    }
    let mut out = Rgba::new(w, h);
    let span = |i: usize, to: usize, from: usize| {
        let a = i * from / to;
        a..((i + 1) * from / to).max(a + 1)
    };
    for y in 0..h {
        for x in 0..w {
            let (mut c, mut a, mut n) = ([0u64; 3], 0u64, 0u64);
            for sy in span(y, h, img.height) {
                for sx in span(x, w, img.width) {
                    let p = &img.pixels[(sy * img.width + sx) * 4..][..4];
                    for k in 0..3 {
                        c[k] += p[k] as u64 * p[3] as u64;
                    }
                    a += p[3] as u64;
                    n += 1;
                }
            }
            let px = &mut out.pixels[(y * w + x) * 4..][..4];
            for k in 0..3 {
                px[k] = (c[k] + a / 2).checked_div(a).unwrap_or(0) as u8;
            }
            px[3] = (a / n) as u8;
        }
    }
    out
}

/// A picture as a paletted texture, and the colors it has and had. Pixels
/// under half opacity are clear.
pub(crate) fn texture(img: &Rgba, name: String, colors: usize) -> (TexOut, usize, usize) {
    let mut hist: BTreeMap<u16, u32> = BTreeMap::new();
    let mut clear = false;
    for p in img.pixels.as_chunks::<4>().0.iter() {
        if p[3] < 128 {
            clear = true;
        } else {
            *hist.entry(rgb_to_bgr555(p[0], p[1], p[2])).or_default() += 1;
        }
    }
    let size = if colors > 16 && hist.len() + clear as usize > 16 {
        256
    } else {
        16
    };
    let hist: Vec<(u16, u32)> = hist.into_iter().collect();
    let mut pal = crate::import::quantize(&hist, size - clear as usize);
    let (now, was) = (pal.len(), hist.len());
    if clear {
        pal.insert(0, 0);
    }
    let first = clear as usize;
    let rgb: Vec<[u8; 4]> = pal.iter().map(|&c| bgr555_to_rgba(c)).collect();
    let mut near: BTreeMap<u16, u8> = BTreeMap::new();
    for &(c, _) in &hist {
        let q = bgr555_to_rgba(c);
        let d = |i: &usize| -> i32 {
            (0..3)
                .map(|k| (rgb[*i][k] as i32 - q[k] as i32).pow(2))
                .sum()
        };
        near.insert(c, (first..pal.len()).min_by_key(d).unwrap_or(0) as u8);
    }
    let pixels = img
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| {
            if p[3] < 128 {
                0
            } else {
                near[&rgb_to_bgr555(p[0], p[1], p[2])]
            }
        })
        .collect();
    pal.resize(size, 0);
    let out = TexOut {
        palette: format!("{name}_pl"),
        name,
        width: img.width,
        height: img.height,
        format: if size > 16 {
            Format::Pal256
        } else {
            Format::Pal16
        },
        color0: clear,
        pixels,
        colors: pal,
    };
    (out, now, was)
}

/// What becomes of a picture's half-transparent pixels, which the formats
/// written here do not have. `img` is the picture at the size it gets.
fn half_clear(name: &str, img: &Rgba) -> Option<String> {
    let of = |r: std::ops::RangeInclusive<u8>| {
        img.pixels
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| r.contains(&p[3]))
            .count()
    };
    let (clear, solid) = (of(1..=127), of(128..=254));
    let end = match (clear, solid) {
        (0, 0) => return None,
        (_, 0) => "They become fully transparent.".into(),
        (0, _) => "They become solid.".into(),
        _ => format!("{clear} become fully transparent and {solid} become solid."),
    };
    Some(format!(
        "The texture of {name} has {} half-transparent pixels. {end}",
        clear + solid
    ))
}

/// Turns a mesh into the game's terms. Its textures are called `prefix` and
/// a number.
pub fn convert(mesh: &Mesh, opt: &Options, prefix: &str) -> Converted {
    convert_like(mesh, opt, prefix, None)
}

/// The game's model a mesh comes from.
struct Like {
    source: Source,
    /// Its place in the set the mesh goes to, when it is there.
    here: Option<usize>,
}

/// A material of the same name. Blender puts ".001" behind a name it already
/// has.
fn like_material<'a>(source: &'a Source, name: &str) -> Option<&'a SourceMaterial> {
    let find = |n: &str| source.materials.iter().find(|m| m.name == n);
    find(name).or_else(|| {
        let (head, tail) = name.rsplit_once('.')?;
        let number = tail.len() == 3 && tail.bytes().all(|c| c.is_ascii_digit());
        number.then(|| find(head)).flatten()
    })
}

/// The same picture, whatever the color of its clear pixels.
fn same_picture(a: &Rgba, b: &Rgba) -> bool {
    (a.width, a.height) == (b.width, b.height)
        && a.pixels
            .as_chunks::<4>()
            .0
            .iter()
            .zip(b.pixels.as_chunks::<4>().0.iter())
            .all(|(a, b)| a == b || a[3] == 0 && b[3] == 0)
}

/// A name for the file: at most 16 plain letters, not used yet.
fn material_name(name: &str, index: usize, used: &[MatOut]) -> String {
    let mut n: String = name
        .chars()
        .map(|c| if c.is_ascii_graphic() { c } else { '_' })
        .take(16)
        .collect();
    if n.is_empty() {
        n = format!("mat{index:02}");
    }
    while used.iter().any(|m| m.name == n) {
        n.truncate(11);
        n = format!("{n}_{index:02}");
        if used.iter().any(|m| m.name == n) {
            n = format!("mat{index:02}{}", used.len());
        }
    }
    n
}

fn convert_like(mesh: &Mesh, opt: &Options, prefix: &str, like: Option<&Like>) -> Converted {
    let mut out = Converted {
        mats: Vec::new(),
        shapes: Vec::new(),
        textures: Vec::new(),
        reports: Vec::new(),
        notes: mesh.notes.clone(),
        problems: Vec::new(),
    };
    if !(opt.scale.is_finite() && opt.scale > 0.0) {
        out.problems.push("The scale must be above 0.".into());
        return out;
    }
    let k = opt.scale * TILE;
    let mut parts: BTreeMap<usize, Vec<Triangle>> = BTreeMap::new();
    for (m, t) in &mesh.parts {
        parts.entry(*m).or_default().extend(t);
    }
    let (mut flat, mut far) = (0, false);
    let mut kept = 0;
    for (m, tris) in parts {
        let src = &mesh.materials[m];
        let index = out.mats.len();
        let mut tex = None;
        out.notes.extend(src.notes.iter().cloned());
        let own = like.and_then(|l| like_material(&l.source, &src.name));
        kept += own.is_some() as usize;
        let known = own
            .filter(|_| like.is_some_and(|l| l.here.is_some()))
            .and_then(|o| {
                let same = same_picture(src.image.as_ref()?, o.image.as_ref()?);
                let (t, p) = o.texture.as_ref()?;
                // Those of another import go when it goes.
                (same && !t.starts_with("kx")).then_some((t, p.as_ref()?))
            });
        if let (Some((t, p)), Some(img)) = (known, &src.image) {
            tex = Some((t.clone(), p.clone(), img.width, img.height));
        } else if let Some(img) = &src.image {
            let (w, h) = (
                side(img.width, opt.max_texture),
                side(img.height, opt.max_texture),
            );
            let small = resize(img, w, h);
            // Making a picture smaller blurs the edge of a cut-out. Only what
            // the picture itself has is worth a word.
            if img
                .pixels
                .as_chunks::<4>()
                .0
                .iter()
                .any(|p| (1..255).contains(&p[3]))
            {
                out.notes.extend(half_clear(&src.name, &small));
            }
            let (mut t, colors, from_colors) = texture(
                &small,
                format!("{prefix}{}", out.textures.len()),
                opt.colors,
            );
            // Two materials with one picture share it.
            if let Some(same) = out.textures.iter().find(|o| {
                (&o.pixels, &o.colors, o.width, o.color0)
                    == (&t.pixels, &t.colors, t.width, t.color0)
            }) {
                t = same.clone();
            } else {
                out.reports.push(TextureReport {
                    name: src.name.clone(),
                    width: w,
                    height: h,
                    from_width: img.width,
                    from_height: img.height,
                    colors,
                    from_colors,
                });
                out.textures.push(t.clone());
            }
            tex = Some((t.name, t.palette, w, h));
        }
        let (w, h) = tex.as_ref().map_or((8, 8), |t| (t.2, t.3));
        let mut done = Vec::new();
        let (needs, mut bare) = (own.is_some_and(|o| o.lit), false);
        for mut t in tris {
            for v in &mut t {
                v.pos = v.pos.map(|x| x * k);
                for c in 0..3 {
                    v.color[c] *= src.color[c];
                }
            }
            // The two edges in the 4.12 steps of the smallest scale: a
            // triangle with no area draws nothing.
            let e = |a: usize| -> [f32; 3] { std::array::from_fn(|i| t[a].pos[i] - t[0].pos[i]) };
            let (a, b) = (e(1), e(2));
            let n = [
                a[1] * b[2] - a[2] * b[1],
                a[2] * b[0] - a[0] * b[2],
                a[0] * b[1] - a[1] * b[0],
            ];
            if n.iter().map(|x| x * x).sum::<f32>() == 0.0 {
                flat += 1;
                continue;
            }
            // Lit surfaces need normals: without one, the face's own.
            if needs && t.iter().any(|v| v.normal == [0.0; 3]) {
                bare = true;
                let len = n.iter().map(|x| x * x).sum::<f32>().sqrt();
                for v in &mut t {
                    if v.normal == [0.0; 3] {
                        v.normal = n.map(|x| x / len);
                    }
                }
            }
            for (axis, size) in [w as f32, h as f32].into_iter().enumerate() {
                // Whole repeats do not show: bring the triangle near 0.
                let step = if src.flip[axis] { 2.0 } else { 1.0 };
                let (lo, hi) = t.iter().fold((f32::MAX, f32::MIN), |(l, g), v| {
                    (l.min(v.uv[axis]), g.max(v.uv[axis]))
                });
                let shift = if src.repeat[axis] {
                    ((lo + hi) / 2.0 / step).floor() * step
                } else {
                    0.0
                };
                for v in &mut t {
                    v.uv[axis] = (v.uv[axis] - shift) * size;
                    if tex.is_none() {
                        v.uv[axis] = 0.0;
                    }
                    far |= v.uv[axis].abs() * 16.0 > 32767.0;
                }
            }
            done.push(t);
        }
        if done.is_empty() {
            continue;
        }
        if bare {
            out.notes.push(format!(
                "{} has no normals in the file. Its faces are lit flat.",
                src.name
            ));
        }
        let mut alpha = (src.alpha.clamp(0.0, 1.0) * 31.0).round() as u8;
        let mut cull = if src.both_sides {
            Cull::Both
        } else {
            Cull::Front
        };
        let keep = own.map(|o| {
            let mut record = o.record.clone();
            alpha = record[0x0E] & 31;
            cull = match record[0x0C] >> 6 & 3 {
                0 => Cull::Neither,
                3 => Cull::Both,
                // The export turns faces that show from behind.
                _ => Cull::Front,
            };
            // Under lights the file's color is the light color.
            if o.lit && record[0x1E] & 0x40 != 0 && src.color != [1.0; 3] {
                let c = src.color.iter().enumerate().fold(0, |c, (i, x)| {
                    c | ((x.clamp(0.0, 1.0) * 31.0).round() as u16) << (i * 5)
                });
                let c = c | u16::from_le_bytes([record[4], record[5]]) & 0x8000;
                record[4..6].copy_from_slice(&c.to_le_bytes());
            }
            Keep { record, lit: o.lit }
        });
        if opt.both_sides {
            cull = Cull::Both;
        }
        // How the texture repeats is the file's, unless it says the same in
        // fewer words, or has no texture to say it with.
        let (mut repeat, mut flip) = (src.repeat, src.flip);
        if let Some(o) = own {
            let bits = o.record[0x16];
            let (r, f) = (
                [bits & 1 != 0, bits & 2 != 0],
                [bits & 4 != 0, bits & 8 != 0],
            );
            if src.image.is_none() || repeat == r && flip == [r[0] && f[0], r[1] && f[1]] {
                (repeat, flip) = (r, f);
            }
        }
        if alpha == 0 && keep.is_none() {
            out.notes.push(format!(
                "Material {} is fully transparent and is left out.",
                src.name
            ));
            continue;
        }
        out.mats.push(MatOut {
            name: material_name(own.map_or(&src.name, |o| &o.name), index, &out.mats),
            texture: tex,
            cull,
            alpha,
            repeat,
            flip,
            keep,
            fog: true,
            slides: false,
        });
        out.shapes.push(ShapeOut {
            material: index,
            triangles: done,
            quads: opt.quads,
            pieces: Vec::new(),
            deep: 0,
        });
    }
    if let Some(l) = like.filter(|_| kept > 0) {
        let what = if kept == 1 {
            "material keeps"
        } else {
            "materials keep"
        };
        out.notes.push(format!(
            "{kept} {what} the transparency, culling and lighting of {}.",
            l.source.name
        ));
    }
    if flat > 0 {
        out.notes
            .push(format!("{flat} triangles without an area are left out."));
    }
    if far {
        out.problems
            .push("A texture repeats too often on one triangle. Split the triangle.".into());
    }
    if out.shapes.is_empty() {
        out.problems
            .push("Nothing of the mesh is left to draw.".into());
    }
    let n: usize = out.shapes.iter().map(ShapeOut::polygons).sum();
    if n > opt.most {
        let kind = if opt.quads { "polygons" } else { "triangles" };
        out.problems.push(format!(
            "The mesh has {n} {kind}. The DS draws at most {} in a frame, for the whole map.",
            opt.most
        ));
    }
    out
}

/// A member of a building set archive in its sections.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildingSet {
    head: [u8; 4],
    defs: Vec<Vec<u8>>,
    files: Vec<Vec<u8>>,
}

impl BuildingSet {
    /// `None` for a member that would not come out the same.
    pub fn parse(b: &[u8]) -> Option<Self> {
        let n = *b.get(2)? as usize / 2;
        if b.get(..2)? != b"AB" || n == 0 {
            return None;
        }
        let mut parts = Vec::new();
        for i in 0..2 * n {
            let (from, to) = (rd32(b, 4 + i * 4)?, rd32(b, 8 + i * 4)?);
            parts.push(b.get(from as usize..to as usize)?.to_vec());
        }
        let files = parts.split_off(n);
        let set = BuildingSet {
            head: b[..4].try_into().ok()?,
            defs: parts,
            files,
        };
        (set.write() == b).then_some(set)
    }

    pub fn write(&self) -> Vec<u8> {
        let mut b = self.head.to_vec();
        b[2] = (self.defs.len() * 2) as u8;
        let mut at = 4 + (self.defs.len() * 2 + 1) * 4;
        for s in self.defs.iter().chain(&self.files) {
            b.extend((at as u32).to_le_bytes());
            at += s.len();
        }
        b.extend((at as u32).to_le_bytes());
        for s in self.defs.iter().chain(&self.files) {
            b.extend(s);
        }
        b
    }

    pub fn len(&self) -> usize {
        self.defs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.defs.is_empty()
    }

    pub fn id(&self, i: usize) -> u16 {
        rd16(&self.defs[i], 0).unwrap_or(0)
    }

    pub fn file(&self, i: usize) -> &[u8] {
        &self.files[i]
    }

    /// Where a model's file starts in the member.
    pub fn at(&self, i: usize) -> usize {
        let before = self.defs.iter().chain(&self.files[..i]);
        4 + (self.defs.len() * 2 + 1) * 4 + before.map(Vec::len).sum::<usize>()
    }

    /// The definition names an animation file.
    pub fn animated(&self, i: usize) -> bool {
        (0..4).any(|k| rd32(&self.defs[i], 0x14 + k * 4).is_some_and(|v| v != u32::MAX))
    }

    /// The model the game puts beside this one wherever it stands (a house's
    /// door): u16 id at 4 of the definition, -1 for none, then its place, s16
    /// x, y, z (aletheia `FIELD_BUILDMODEL_GetPlacementPosition`).
    fn beside(&self, i: usize) -> Option<u16> {
        rd16(&self.defs[i], 4).filter(|&id| id != u16::MAX)
    }

    /// An event plays the model's animations, or looks for the model by what
    /// it is.
    fn played(&self, i: usize) -> bool {
        let d = &self.defs[i];
        self.animated(i) && (rd16(d, 2) != Some(0) || !matches!(d[0x10], 1 | 3))
    }

    /// Takes a definition's animations away, as the game has it for a model
    /// that stands still.
    fn stop(&mut self, i: usize) {
        let d = &mut self.defs[i];
        d.truncate(0x10);
        d.extend([0; 4]);
        d.extend([0xFF; 16]);
    }

    /// Adds a model that stands still.
    fn add(&mut self, id: u16, file: Vec<u8>) {
        let mut d = id.to_le_bytes().to_vec();
        d.extend([0, 0, 0xFF, 0xFF, 0, 0, 0, 0, 0, 0, 0xFF, 0xFF, 0, 0]);
        self.defs.push(d);
        self.stop(self.defs.len() - 1);
        self.files.push(file);
    }
}

/// The texture archive that goes with a building set archive.
pub fn texture_archive(arc: u16) -> Option<u16> {
    match arc {
        230 => Some(177),
        229 => Some(176),
        _ => None,
    }
}

/// A model a member holds, which an import can take the place of.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Target {
    pub index: usize,
    /// Where its file starts in the member.
    pub at: usize,
    /// The id map objects use. None for a file with one model.
    pub id: Option<u16>,
    pub name: String,
    /// Triangles and quads, as the file counts them, and triangles in all.
    pub polygons: usize,
    pub triangles: usize,
    /// East-west, height, north-south, in tiles.
    pub size: [f32; 3],
    /// Why it cannot be replaced.
    pub blocked: Option<String>,
    /// It moves by itself, and an import in its place does not.
    pub moves: bool,
    /// The model the game puts beside it, such as a door.
    pub beside: Option<String>,
    /// The mod added it, so it can be removed.
    pub added: bool,
    /// The places of this set that have it on their map.
    pub placed: Vec<String>,
    /// For one the mod added: places with another set that show a map part
    /// it stands on. The game draws a stand-in there.
    pub missing: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Targets {
    pub models: Vec<Target>,
    /// A model can be added beside the others.
    pub can_add: bool,
    /// The places that take their buildings from this set.
    pub places: Vec<String>,
}

/// What a member is.
enum Kind {
    Set(BuildingSet, TexSet),
    /// One model file that carries its own textures.
    Single(Vec<u8>),
}

fn tex_block(b: &[u8]) -> Option<TexSet> {
    crate::g3d::container_block(b, b"TEX0").and_then(TexSet::parse)
}

fn kind(bridge: &Bridge, m: Member) -> Result<Kind, Error> {
    let bytes = bridge.member(m)?;
    if let Some(arc) = texture_archive(m.arc) {
        let set = BuildingSet::parse(&bytes)
            .ok_or_else(|| Error::Refused("this model set does not read".into()))?;
        let tex = bridge.member(Member {
            arc,
            index: m.index,
        })?;
        let tex = tex_block(&tex)
            .ok_or_else(|| Error::Refused("the textures of this model set do not read".into()))?;
        return Ok(Kind::Set(set, tex));
    }
    if bytes.starts_with(b"BMD0") {
        if crate::g3d::container_block(&bytes, b"TEX0").is_none() {
            return no(
                "this model takes its textures from another file, which an import cannot change",
            );
        }
        return Ok(Kind::Single(bytes));
    }
    no("an import works on building sets and on files with one model")
}

fn target(index: usize, at: usize, id: Option<u16>, file: &[u8]) -> Target {
    let model = nsbmd::parse(file);
    let (size, polygons) = writer::info(file).map_or(([0.0; 3], 0), |i| (i.1, i.2));
    let triangles = model
        .as_ref()
        .map_or(0, |m| m.draws.iter().map(|d| m.shapes[d.shape].len()).sum());
    let parts = model.as_ref().map_or(0, |m| m.nodes.len());
    Target {
        index,
        at,
        id,
        name: model.map(|m| m.name).unwrap_or_default(),
        polygons,
        triangles,
        size: size.map(|v| v / TILE),
        moves: false,
        beside: None,
        added: false,
        placed: Vec::new(),
        missing: Vec::new(),
        blocked: if id.is_none() && parts > 1 {
            Some(format!(
                "It has {parts} parts that animations can move, and an import has one."
            ))
        } else {
            None
        },
    }
}

/// Model `i` of a set.
fn set_target(set: &BuildingSet, i: usize) -> Target {
    let mut t = target(i, set.at(i), Some(set.id(i)), set.file(i));
    if set.played(i) {
        t.blocked = Some("Events of the game play its animations.".into());
    } else {
        t.moves = set.animated(i);
    }
    t
}

/// The models of a member.
pub fn targets(bridge: &Bridge, m: Member) -> Result<Targets, Error> {
    Ok(match kind(bridge, m)? {
        Kind::Set(set, _) => {
            let maps = Maps::new(bridge)?;
            let own = game_models(bridge, m);
            let mut models: Vec<Target> = (0..set.len()).map(|i| set_target(&set, i)).collect();
            for (i, t) in models.iter_mut().enumerate() {
                let id = set.id(i);
                let with: Vec<u16> = (0..set.len())
                    .filter(|&k| k == i || set.beside(k) == Some(id))
                    .map(|k| set.id(k))
                    .collect();
                t.placed = maps.names(|z| z.set == m && with.iter().any(|&w| maps.on(w, &z.own)));
                t.beside = beside_name(&set, i);
                if i >= own {
                    t.added = true;
                    t.missing =
                        maps.names(|z| z.set != m && (maps.on(id, &z.own) || maps.on(id, &z.near)));
                }
            }
            Targets {
                models,
                can_add: set.len() < MAX_MODELS && free_id(bridge)?.is_some(),
                places: maps.names(|z| z.set == m),
            }
        }
        Kind::Single(b) => Targets {
            models: vec![target(0, 0, None, &b)],
            can_add: false,
            places: Vec::new(),
        },
    })
}

/// The name of the model the game puts beside model `i`.
fn beside_name(set: &BuildingSet, i: usize) -> Option<String> {
    let id = set.beside(i)?;
    let k = (0..set.len()).find(|&k| set.id(k) == id)?;
    nsbmd::parse(set.file(k)).map(|x| x.name)
}

/// How many models the game's own set has. The mod's stand behind them.
fn game_models(bridge: &Bridge, m: Member) -> usize {
    bridge
        .game_member(m)
        .ok()
        .and_then(|b| BuildingSet::parse(&b))
        .map_or(usize::MAX, |s| s.len())
}

/// A map in use: its place, the building set it takes, the map parts of its
/// own and those of its neighbours it shows.
struct MapUse {
    place: String,
    set: Member,
    own: Vec<usize>,
    near: Vec<usize>,
}

/// Which map shows which building.
struct Maps {
    zones: Vec<MapUse>,
    /// The map parts (members of archive 8) each model id stands on.
    placed: Arc<BTreeMap<u16, BTreeSet<usize>>>,
}

impl Maps {
    /// Zone header (48 bytes) u16 at 2: the area. Area record (10 bytes)
    /// byte 6: outdoors, which picks the archive. The member comes from the
    /// area number (aletheia `FIELD_BUILDMODEL_GetArchiveMemberIndex`).
    fn new(bridge: &Bridge) -> Result<Self, Error> {
        let headers = bridge.member(Member { arc: 12, index: 0 })?;
        let areas = crate::terrain::area_file(bridge)?;
        let names = crate::world::zones(bridge)?;
        let count = [
            bridge.base_archive(229)?.len(),
            bridge.base_archive(230)?.len(),
        ];
        let mut zones = Vec::new();
        for v in crate::zonemap::views(bridge)? {
            let (Some(area), Some(zone)) = (
                rd16(&headers, v.zone * 48 + 2).map(usize::from),
                names.get(v.zone),
            ) else {
                continue;
            };
            let indoors = areas.get(area * 10 + 6).is_none_or(|&b| b == 0);
            let index = match area {
                0xD2.. => area - 0xD2,
                2.. => (area - 2) / 4,
                _ => 0,
            };
            let known = index < count[indoors as usize];
            zones.push(MapUse {
                place: zone.place.clone(),
                set: Member {
                    arc: 229 + indoors as u16,
                    index: if known { index } else { 0 },
                },
                own: v.own,
                near: v.near,
            });
        }
        Ok(Maps {
            zones,
            placed: placed(bridge)?,
        })
    }

    /// A model stands on one of these map parts.
    fn on(&self, id: u16, parts: &[usize]) -> bool {
        self.placed
            .get(&id)
            .is_some_and(|p| parts.iter().any(|c| p.contains(c)))
    }

    /// The places of the maps `pick` takes, each once.
    fn names(&self, pick: impl Fn(&MapUse) -> bool) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for z in self.zones.iter().filter(|z| pick(z)) {
            if !out.contains(&z.place) {
                out.push(z.place.clone());
            }
        }
        out
    }

    /// Where a model stands, whatever set the map takes. A map part no map
    /// uses counts too.
    fn stands(&self, id: u16) -> Vec<String> {
        let mut out = self.names(|z| self.on(id, &z.own));
        for c in self.placed.get(&id).into_iter().flatten() {
            if !self.zones.iter().any(|z| z.own.contains(c)) {
                out.push(format!("unused map chunk {c}"));
            }
        }
        out
    }
}

/// The map parts each model id stands on.
fn placed(bridge: &Bridge) -> Result<Arc<BTreeMap<u16, BTreeSet<usize>>>, Error> {
    bridge.cached("meshimport placed", || {
        let mut out: BTreeMap<u16, BTreeSet<usize>> = BTreeMap::new();
        for index in 0..bridge.base_archive(8)?.len() {
            let b = bridge.member(Member { arc: 8, index })?;
            let Some(n) = rd16(&b, 2).map(usize::from).filter(|&n| n > 0) else {
                continue;
            };
            let Some(start) = rd32(&b, 4 + (n - 1) * 4).map(|v| v as usize) else {
                continue;
            };
            for i in 0..rd32(&b, start).unwrap_or(0) as usize {
                match rd16(&b, start + 4 + i * 16 + 14) {
                    Some(id) => out.entry(id.swap_bytes()).or_default().insert(index),
                    None => break,
                };
            }
        }
        Ok(out)
    })
}

/// The highest id no building set and no map object uses. The game shows a
/// stand-in for an id a set lacks, so one that a map already names is not
/// free.
pub fn free_id(bridge: &Bridge) -> Result<Option<u16>, Error> {
    let mut used = vec![false; MAX_ID as usize];
    let mut mark = |id: u16| {
        if let Some(u) = used.get_mut(id as usize) {
            *u = true;
        }
    };
    for arc in [229, 230] {
        for index in 0..bridge.base_archive(arc)?.len() {
            let set = BuildingSet::parse(&bridge.member(Member { arc, index })?);
            for i in 0..set.as_ref().map_or(0, BuildingSet::len) {
                mark(set.as_ref().unwrap().id(i));
            }
        }
    }
    for &id in placed(bridge)?.keys() {
        mark(id);
    }
    Ok(used.iter().rposition(|u| !u).map(|i| i as u16))
}

/// What the panel shows before the import.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    /// East-west, height, north-south, in tiles.
    pub size: [f32; 3],
    pub triangles: usize,
    pub materials: usize,
    pub textures: Vec<TextureReport>,
    pub texture_bytes: usize,
    pub notes: Vec<String>,
    pub problems: Vec<String>,
    /// The game's model whose materials it can keep the settings of.
    pub like: Option<String>,
}

fn preview_of(c: &Converted) -> Preview {
    let (lo, hi) = writer::bounds(&c.shapes);
    Preview {
        size: std::array::from_fn(|k| {
            if c.shapes.is_empty() {
                0.0
            } else {
                (hi[k] - lo[k]) / TILE
            }
        }),
        triangles: c.shapes.iter().map(|s| s.triangles.len()).sum(),
        materials: c.mats.len(),
        textures: c.reports.clone(),
        texture_bytes: c
            .textures
            .iter()
            .map(|t| t.pixels.len() / if t.colors.len() > 16 { 1 } else { 2 } + t.colors.len() * 2)
            .sum(),
        notes: c.notes.clone(),
        problems: c.problems.clone(),
        like: None,
    }
}

/// The model a mesh comes from: the one its file names, else the one it
/// takes the place of. Only when a material has the same name.
fn like(bridge: &Bridge, m: Member, replace: Option<usize>, mesh: &Mesh) -> Option<Like> {
    let named = mesh.from.as_ref().and_then(|o| {
        let b = bridge.member(o.member).ok()?;
        let name = |at: usize| nsbmd::parse(b.get(at..)?).map(|x| x.name);
        let parts = crate::meshedit::parts(&b);
        // A model of the mod may have moved up since.
        let at = parts.get(o.index).copied();
        at.filter(|&at| name(at).as_ref() == Some(&o.name))
            .or_else(|| {
                let mut p = parts.into_iter();
                p.find(|&at| name(at).as_ref() == Some(&o.name))
            })
            .map(|at| (o.member, at))
    });
    let (from, at) = named.or_else(|| {
        let b = bridge.member(m).ok()?;
        Some((m, *crate::meshedit::parts(&b).get(replace?)?))
    })?;
    let source = meshexport::source(bridge, from, at).ok()?;
    mesh.parts
        .iter()
        .any(|p| like_material(&source, &mesh.materials[p.0].name).is_some())
        .then_some(Like {
            source,
            here: (from == m && texture_archive(m.arc).is_some())
                .then(|| {
                    crate::meshedit::parts(&bridge.member(m).ok()?)
                        .iter()
                        .position(|&p| p == at)
                })
                .flatten(),
        })
}

/// Turns a mesh into the game's terms for a member, over model `replace` or
/// as a new one. Also gives the game's model whose materials it can keep the
/// settings of.
pub fn convert_for(
    bridge: &Bridge,
    m: Member,
    replace: Option<usize>,
    mesh: &Mesh,
    opt: &Options,
    prefix: &str,
) -> (Converted, Option<LikeModel>) {
    let like = like(bridge, m, replace, mesh);
    let mut c = convert_like(mesh, opt, prefix, like.as_ref().filter(|_| opt.keep));
    if let Some(l) = &like {
        c.notes.extend(l.source.losses.iter().cloned());
    }
    let like = like.map(|l| LikeModel {
        name: l.source.name,
        index: l.here,
    });
    if let (
        None,
        Some(LikeModel {
            name,
            index: Some(i),
        }),
    ) = (replace, &like)
    {
        if let Ok(Kind::Set(set, _)) = kind(bridge, m) {
            if let Some(b) = beside_name(&set, *i) {
                c.notes.push(format!(
                    "The game attaches {b} to it, as it does to {name}."
                ));
            }
        }
    }
    (c, like)
}

/// The game's model a mesh comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LikeModel {
    pub name: String,
    /// Its place in the set the mesh goes to, when it is there.
    pub index: Option<usize>,
}

/// Reads a mesh file and says how it would come in, over model `replace` of
/// a member or as a new one.
pub fn preview(
    bridge: &Bridge,
    m: Member,
    replace: Option<usize>,
    path: &Path,
    opt: &Options,
) -> Result<Preview, Error> {
    let (c, like) = convert_for(bridge, m, replace, &read(path)?, opt, "kx");
    let mut p = preview_of(&c);
    p.like = like.map(|l| l.name);
    if p.problems.is_empty() {
        if let Err(e) = writer::write("import", &c.mats, &c.shapes, None) {
            p.problems.push(e);
        }
    }
    Ok(p)
}

/// The size of the largest member of an archive in the game.
fn largest(bridge: &Bridge, arc: u16) -> Result<usize, Error> {
    let game = bridge.game();
    let mut top = 0;
    for index in 0..game.base_archive(arc)?.len() {
        top = top.max(game.game_member(Member { arc, index })?.len());
    }
    Ok(top)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Imported {
    /// The model's id for map objects.
    pub id: Option<u16>,
    pub index: usize,
    #[serde(flatten)]
    pub preview: Preview,
}

/// Writes a set and its textures together. Says when they are larger than
/// any of the game's.
fn store(
    bridge: &Bridge,
    m: Member,
    set: &BuildingSet,
    tex: &TexSet,
) -> Result<Vec<String>, Error> {
    let arc = texture_archive(m.arc).unwrap();
    let tex_member = Member {
        arc,
        index: m.index,
    };
    let (models, textures) = (set.write(), texture_container(tex));
    let mut notes = Vec::new();
    // The console's memory is not measured here. The largest set the game
    // ships is known to fit.
    for (what, size, arc) in [
        ("models", models.len(), m.arc),
        ("textures", textures.len(), arc),
    ] {
        let top = largest(bridge, arc)?;
        if size > top {
            notes.push(format!(
                "The set's {what} now take {} KB. The game's largest set takes {} KB, so a DS may run out of memory.",
                size.div_ceil(1024),
                top.div_ceil(1024)
            ));
        }
    }
    let before = bridge.member(tex_member)?;
    crate::catalog::write_member(bridge, tex_member, &textures)?;
    if let Err(e) = crate::catalog::write_member(bridge, m, &models) {
        crate::catalog::write_member(bridge, tex_member, &before)?;
        return Err(e);
    }
    Ok(notes)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Added {
    /// The model's id for map objects.
    pub id: u16,
    pub index: usize,
    pub notes: Vec<String>,
}

/// Adds a model file (BMD0) behind the others of a set, as model `id` from
/// `free_id`. The set already has the textures the file names, or `textures`
/// brings them, called `kx<id>_` and a number: `remove` takes away what has
/// that name. `like` is a model of the set the file is a copy of: the new
/// one keeps its animations, unless events play them.
pub fn add_model(
    bridge: &Bridge,
    m: Member,
    id: u16,
    file: Vec<u8>,
    textures: &[TexOut],
    like: Option<usize>,
) -> Result<Added, Error> {
    let Kind::Set(mut set, mut tex) = kind(bridge, m)? else {
        return no("this file holds one model, so none can be added");
    };
    if set.len() >= MAX_MODELS {
        return no("this set is full");
    }
    if id >= MAX_ID || (0..set.len()).any(|i| set.id(i) == id) {
        return no(format!("model id {id} is in use"));
    }
    let model =
        nsbmd::parse(&file).ok_or_else(|| Error::Refused("the model does not read".into()))?;
    let prefix = format!("kx{id}_");
    for t in textures {
        if !t.name.starts_with(&prefix) {
            return no(format!("texture {} is not called {prefix}", t.name));
        }
        tex.add(t).map_err(Error::Refused)?;
    }
    for t in model.materials.iter().filter_map(|x| x.texture.as_ref()) {
        if !tex.has(t) {
            return no(format!("the set has no texture {t}"));
        }
    }
    set.add(id, file);
    let index = set.len() - 1;
    if let Some(i) = like.filter(|&i| i < index && !set.played(i)) {
        set.defs[index] = set.defs[i].clone();
        set.defs[index][..2].copy_from_slice(&id.to_le_bytes());
    }
    let notes = store(bridge, m, &set, &tex)?;
    Ok(Added { id, index, notes })
}

/// Imports a mesh over model `replace` of a member, or beside the others.
pub fn import(
    bridge: &Bridge,
    m: Member,
    replace: Option<usize>,
    path: &Path,
    opt: &Options,
) -> Result<Imported, Error> {
    let mesh = read(path)?;
    let refuse = |c: &Converted| match c.problems.first() {
        Some(p) => no(p.clone()),
        None => Ok(()),
    };
    match kind(bridge, m)? {
        Kind::Single(old) => {
            let Some(0) = replace else {
                return no("this file holds one model, so none can be added");
            };
            let t = target(0, 0, None, &old);
            if let Some(why) = t.blocked {
                return no(why);
            }
            let (c, _) = convert_for(bridge, m, replace, &mesh, opt, "kx");
            refuse(&c)?;
            let mut set = TexSet::empty();
            for t in &c.textures {
                set.add(t).map_err(Error::Refused)?;
            }
            let file =
                writer::write(&t.name, &c.mats, &c.shapes, Some(&set)).map_err(Error::Refused)?;
            crate::catalog::write_member(bridge, m, &file)?;
            Ok(Imported {
                id: None,
                index: 0,
                preview: preview_of(&c),
            })
        }
        Kind::Set(mut set, mut tex) => {
            let (id, model_name) = match replace {
                Some(i) if i < set.len() => {
                    let t = set_target(&set, i);
                    if let Some(why) = t.blocked {
                        return no(why);
                    }
                    (set.id(i), t.name)
                }
                Some(i) => return no(format!("this set has no model {i}")),
                None => {
                    if set.len() >= MAX_MODELS {
                        return no("this set is full");
                    }
                    let Some(id) = free_id(bridge)? else {
                        return no("every model id is in use");
                    };
                    (id, format!("import{id}"))
                }
            };
            let prefix = format!("kx{id}_");
            let (mut c, like) = convert_for(bridge, m, replace, &mesh, opt, &prefix);
            refuse(&c)?;
            // An earlier import of this model leaves its textures.
            tex.remove(&prefix);
            for t in &c.textures {
                tex.add(t).map_err(Error::Refused)?;
            }
            let file =
                writer::write(&model_name, &c.mats, &c.shapes, None).map_err(Error::Refused)?;
            let index = match replace {
                Some(i) => {
                    set.files[i] = file;
                    if set.animated(i) {
                        set.stop(i);
                    }
                    i
                }
                None => {
                    set.add(id, file);
                    let last = set.len() - 1;
                    if let Some(i) = like.and_then(|l| l.index) {
                        let door: [u8; 8] = set.defs[i][4..12].try_into().unwrap();
                        set.defs[last][4..12].copy_from_slice(&door);
                    }
                    last
                }
            };
            c.notes.extend(store(bridge, m, &set, &tex)?);
            Ok(Imported {
                id: Some(id),
                index,
                preview: preview_of(&c),
            })
        }
    }
}

fn texture_container(tex: &TexSet) -> Vec<u8> {
    writer::container(b"BTX0", 1, &[tex.write()])
}

fn not_placed(maps: &Maps, ids: &[u16]) -> Result<(), Error> {
    for &id in ids {
        let at = maps.stands(id);
        if !at.is_empty() {
            return no(format!(
                "Model {id} is still placed in {}. Remove it from the map first.",
                at.join(", ")
            ));
        }
    }
    Ok(())
}

/// Takes a model an import added out of its set, with its textures.
pub fn remove(bridge: &Bridge, m: Member, index: usize) -> Result<(), Error> {
    let Kind::Set(mut set, mut tex) = kind(bridge, m)? else {
        return no("this file holds one model");
    };
    if index >= set.len() || index < game_models(bridge, m) {
        return no("only a model the mod added can be removed");
    }
    let id = set.id(index);
    not_placed(&Maps::new(bridge)?, &[id])?;
    set.defs.remove(index);
    set.files.remove(index);
    tex.remove(&format!("kx{id}_"));
    let before = bridge.member(m)?;
    crate::catalog::write_member(bridge, m, &set.write())?;
    let tex_member = Member {
        arc: texture_archive(m.arc).unwrap(),
        index: m.index,
    };
    if let Err(e) = crate::catalog::write_member(bridge, tex_member, &texture_container(&tex)) {
        crate::catalog::write_member(bridge, m, &before)?;
        return Err(e);
    }
    Ok(())
}

/// Undoes the mod's change of a building set or of its textures without
/// leaving one that lacks the other. False when there is nothing to look
/// after, and the member can simply go.
///
/// The game draws a model whose texture is missing in plain colors, and a
/// stand-in for an id the set lacks.
pub(crate) fn revert(bridge: &Bridge, m: Member) -> Result<bool, Error> {
    let models = match m.arc {
        229 | 230 => m,
        176 => Member { arc: 229, ..m },
        177 => Member { arc: 230, ..m },
        _ => return Ok(false),
    };
    if bridge
        .project()
        .is_none_or(|p| p.member(m.arc, m.index).is_none())
    {
        return Ok(false);
    }
    // One that does not read is only fit to go.
    let Ok(Kind::Set(set, mut tex)) = kind(bridge, models) else {
        return Ok(false);
    };
    let textures = Member {
        arc: texture_archive(models.arc).unwrap(),
        index: m.index,
    };
    if m == models {
        let own = game_models(bridge, m).min(set.len());
        let ids: Vec<u16> = (own..set.len()).map(|i| set.id(i)).collect();
        if !ids.is_empty() {
            not_placed(&Maps::new(bridge)?, &ids)?;
        }
        if tex.taken("kx").is_empty() {
            return Ok(false);
        }
        tex.remove("kx");
        let before = bridge.member(m)?;
        crate::catalog::drop_override(bridge, m)?;
        if let Err(e) = crate::catalog::write_member(bridge, textures, &texture_container(&tex)) {
            crate::catalog::write_member(bridge, m, &before)?;
            return Err(e);
        }
        return Ok(true);
    }
    let used: BTreeSet<String> = (0..set.len())
        .filter_map(|i| nsbmd::parse(set.file(i)))
        .flat_map(|x| x.materials)
        .filter_map(|x| x.texture)
        .collect();
    let mut keep = tex.taken("kx");
    keep.retain(|t| used.contains(&t.name));
    if keep.is_empty() {
        return Ok(false);
    }
    let game = bridge.game_member(textures)?;
    let Some(mut new) = tex_block(&game) else {
        return Ok(false);
    };
    for t in &keep {
        new.add(t).map_err(Error::Refused)?;
    }
    let new = texture_container(&new);
    if new == bridge.member(textures)? {
        return no(
            "These textures belong to imported models. Undo the change of the model set, and they go with it.",
        );
    }
    crate::catalog::write_member(bridge, textures, &new)?;
    Ok(true)
}
