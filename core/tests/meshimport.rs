//! Meshes from a 3D program, brought in as map models. Set `KENON_ROM` for
//! the tests against the user's ROM.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use kenon_core::bridge::{Bridge, Member};
use kenon_core::g3d::{container_block, Format, Tex0};
use kenon_core::meshexport;
use kenon_core::meshimport::{self, BuildingSet, Options};
use kenon_core::nsbmd::{self, Triangle};
use kenon_core::nsbmd_write::{self as writer, MatOut, ShapeOut, TexOut, TexSet};
use kenon_core::project::Project;
use kenon_core::rom::Rom;

fn rom() -> Option<PathBuf> {
    std::env::var_os("KENON_ROM").map(PathBuf::from)
}

fn sets(b: &Bridge) -> Vec<(Member, Vec<u8>, Vec<u8>)> {
    let mut out = Vec::new();
    for arc in [229, 230] {
        for index in 0..b.base_archive(arc).unwrap().len() {
            let tex = Member {
                arc: meshimport::texture_archive(arc).unwrap(),
                index,
            };
            let m = Member { arc, index };
            out.push((m, b.member(m).unwrap(), b.member(tex).unwrap()));
        }
    }
    out
}

fn png(w: usize, h: usize, f: impl Fn(usize, usize) -> [u8; 4]) -> Vec<u8> {
    let mut img = kenon_core::image::Rgba::new(w, h);
    for y in 0..h {
        for x in 0..w {
            img.pixels[(y * w + x) * 4..][..4].copy_from_slice(&f(x, y));
        }
    }
    kenon_core::maprender::encode_png_fast(&img)
}

fn bricks() -> Vec<u8> {
    png(48, 64, |x, y| {
        let row = y / 8;
        if y % 8 == 0 || (x + row % 2 * 8) % 16 == 0 {
            [230, 230, 220, 255]
        } else if row < 2 {
            [40, 80, 220, 255]
        } else {
            [200, 60, 40, 255]
        }
    })
}

/// A box standing on the ground, `w` wide and deep and `h` high, as a .glb.
fn glb(w: f32, h: f32, picture: &[u8]) -> Vec<u8> {
    glb_as(w, h, picture, "OPAQUE")
}

fn glb_as(w: f32, h: f32, picture: &[u8], alpha: &str) -> Vec<u8> {
    let r = w / 2.0;
    // Four corners a side, counter-clockwise seen from outside.
    let sides: [[[f32; 3]; 4]; 5] = [
        [[-r, 0., r], [r, 0., r], [r, h, r], [-r, h, r]],
        [[r, 0., -r], [-r, 0., -r], [-r, h, -r], [r, h, -r]],
        [[r, 0., r], [r, 0., -r], [r, h, -r], [r, h, r]],
        [[-r, 0., -r], [-r, 0., r], [-r, h, r], [-r, h, -r]],
        [[-r, h, r], [r, h, r], [r, h, -r], [-r, h, -r]],
    ];
    let mut bin = Vec::new();
    for p in sides.iter().flatten().flatten() {
        bin.extend(p.to_le_bytes());
    }
    let uv_at = bin.len();
    for _ in 0..5 {
        for v in [0f32, 1., 1., 1., 1., 0., 0., 0.] {
            bin.extend(v.to_le_bytes());
        }
    }
    let index_at = bin.len();
    for s in 0..5u16 {
        for i in [0, 1, 2, 0, 2, 3] {
            bin.extend((s * 4 + i).to_le_bytes());
        }
    }
    let png_at = bin.len();
    bin.extend(picture);
    let total = bin.len();
    while bin.len() % 4 != 0 {
        bin.push(0);
    }
    let json = serde_json::json!({
        "asset": {"version": "2.0"}, "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": [{"mesh": 0}],
        "meshes": [{"primitives": [{"attributes": {"POSITION": 0, "TEXCOORD_0": 1}, "indices": 2, "material": 0}]}],
        "materials": [{"name": "Bricks", "alphaMode": alpha, "pbrMetallicRoughness": {"baseColorTexture": {"index": 0}}}],
        "textures": [{"source": 0}],
        "images": [{"bufferView": 3, "mimeType": "image/png"}],
        "buffers": [{"byteLength": total}],
        "bufferViews": [
            {"buffer": 0, "byteOffset": 0, "byteLength": uv_at},
            {"buffer": 0, "byteOffset": uv_at, "byteLength": index_at - uv_at},
            {"buffer": 0, "byteOffset": index_at, "byteLength": png_at - index_at},
            {"buffer": 0, "byteOffset": png_at, "byteLength": total - png_at}
        ],
        "accessors": [
            {"bufferView": 0, "componentType": 5126, "count": 20, "type": "VEC3"},
            {"bufferView": 1, "componentType": 5126, "count": 20, "type": "VEC2"},
            {"bufferView": 2, "componentType": 5123, "count": 30, "type": "SCALAR"}
        ]
    });
    let mut json = json.to_string().into_bytes();
    while !json.len().is_multiple_of(4) {
        json.push(b' ');
    }
    let mut out = b"glTF".to_vec();
    let size = 12 + 8 + json.len() + 8 + bin.len();
    out.extend(2u32.to_le_bytes());
    out.extend((size as u32).to_le_bytes());
    for (kind, data) in [(0x4E4F534Au32, json), (0x004E4942, bin)] {
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(kind.to_le_bytes());
        out.extend(data);
    }
    out
}

fn volume(t: &[Triangle]) -> f32 {
    t.iter()
        .map(|[a, b, c]| {
            let (a, b, c) = (a.pos, b.pos, c.pos);
            a[0] * (b[1] * c[2] - b[2] * c[1])
                + a[1] * (b[2] * c[0] - b[0] * c[2])
                + a[2] * (b[0] * c[1] - b[1] * c[0])
        })
        .sum::<f32>()
        / 6.0
}

#[test]
fn a_glb_is_written_and_read_back() {
    let mesh = meshimport::read_glb(&glb(2.0, 3.0, &bricks())).unwrap();
    let c = meshimport::convert(&mesh, &Options::default(), "kx");
    assert!(c.problems.is_empty(), "{:?}", c.problems);
    let mut set = TexSet::empty();
    for t in &c.textures {
        set.add(t).unwrap();
    }
    let file = writer::write("box", &c.mats, &c.shapes, Some(&set)).unwrap();
    let m = nsbmd::parse(&file).unwrap();
    assert_eq!((m.name.as_str(), m.shapes[0].len()), ("box", 10));
    assert_eq!(m.materials[0].texture.as_deref(), Some("kx0"));
    // Outside is outside.
    let v = volume(&m.shapes[0]) * m.pos_scale.powi(3) / 4096.0;
    assert!((v - 2.0 * 2.0 * 3.0).abs() < 0.1, "volume {v}");
    let tex = Tex0::parse(container_block(&file, b"TEX0").unwrap()).unwrap();
    assert_eq!((tex.textures[0].width, tex.textures[0].height), (64, 64));
    let img = tex.decode(0).unwrap();
    assert!(img.get(8, 4)[2] > 200 && img.get(8, 60)[0] > 150);
    let (lo, size, polygons) = writer::info(&file).unwrap();
    assert_eq!(polygons, 10);
    assert!(lo[1] <= 0.0 && size[1] >= 48.0 && size[1] < 48.1);
}

#[test]
fn an_obj_reads_the_same_way_up() {
    let obj = "mtllib a.mtl\nv 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nvt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\nusemtl m\nf 1/1 2/2 3/3 4/4\nf -4 -3 -2\n";
    let load = |n: &str| {
        Ok(match n {
            "a.mtl" => b"newmtl m\nKd 1 0 0\nmap_Kd -s 1 1 1 a.png\n".to_vec(),
            _ => bricks(),
        })
    };
    let m = meshimport::read_obj(obj, &load).unwrap();
    assert_eq!(m.parts[0].1.len(), 3);
    // The bottom left corner shows the picture's bottom left.
    assert_eq!(m.parts[0].1[0][0].uv, [0.0, 1.0]);
    assert!(meshimport::read_obj("f 1 2 3\n", &load).is_err());
}

#[test]
fn broken_files_are_refused() {
    let good = glb(1.0, 1.0, &bricks());
    for cut in (0..good.len()).step_by(37) {
        assert!(meshimport::read_glb(&good[..cut]).is_err(), "cut at {cut}");
    }
    assert!(meshimport::read_glb(&glb(1.0, 1.0, b"\xFF\xD8\xFFjpeg")).is_err());
}

#[test]
fn a_set_loses_only_the_named_textures() {
    let tex = |n: &str, colors: usize, v: u8| TexOut {
        name: n.into(),
        palette: format!("{n}_pl"),
        width: 8,
        height: 8,
        format: if colors > 16 {
            Format::Pal256
        } else {
            Format::Pal16
        },
        color0: false,
        pixels: vec![v; 64],
        colors: vec![v as u16; colors],
    };
    let mut set = TexSet::empty();
    set.add(&tex("a", 16, 1)).unwrap();
    let mut want = set.clone();
    set.add(&tex("kx1_0", 256, 2)).unwrap();
    set.add(&tex("b", 256, 3)).unwrap();
    set.add(&tex("kx1_1", 16, 4)).unwrap();
    want.add(&tex("b", 256, 3)).unwrap();
    set.remove("kx1_");
    assert!(set == want);
}

#[test]
fn half_transparent_pixels_are_told() {
    // 64 pixels of each: clear, under half, over half, solid.
    let picture = png(16, 16, |_, y| [9, 200, 9, [0, 100, 200, 255][y / 4]]);
    let notes = |mode: &str| {
        let mesh = meshimport::read_glb(&glb_as(1.0, 1.0, &picture, mode)).unwrap();
        let c = meshimport::convert(&mesh, &Options::default(), "kx");
        let clear = c.textures[0].pixels.iter().filter(|&&p| p == 0).count();
        (c.notes, c.textures[0].color0, clear)
    };
    let blend = notes("BLEND");
    assert_eq!(
        blend.0,
        ["The texture of Bricks has 128 half-transparent pixels. 64 become fully transparent and 64 become solid."]
    );
    assert_eq!((blend.1, blend.2), (true, 128));
    // The file itself draws these all or nothing.
    assert_eq!(notes("MASK"), (vec![], true, 128));
    let solid = notes("OPAQUE");
    assert!(solid.0.len() == 1 && solid.0[0].contains("They become solid"));
    assert!(!solid.1);
    let plain = meshimport::read_glb(&glb(1.0, 1.0, &bricks())).unwrap();
    assert!(meshimport::convert(&plain, &Options::default(), "kx")
        .notes
        .is_empty());
}

/// Every set, texture set and dictionary of the ROM comes out byte for byte.
#[test]
fn the_games_own_files_come_out_the_same() {
    let Some(rom) = rom() else { return };
    let b = Bridge::new(Rom::open(&rom).unwrap());
    let u32at =
        |b: &[u8], at: usize| u32::from_le_bytes(b[at..at + 4].try_into().unwrap()) as usize;
    let u16at = |b: &[u8], at: usize| u16::from_le_bytes([b[at], b[at + 1]]) as usize;
    let (mut dicts, mut models) = (0, 0);
    for (m, bytes, tex) in sets(&b) {
        let set = BuildingSet::parse(&bytes).unwrap_or_else(|| panic!("{m:?}"));
        assert_eq!(set.write(), bytes);
        let t = TexSet::parse(container_block(&tex, b"TEX0").unwrap()).unwrap();
        assert_eq!(writer::container(b"BTX0", 1, &[t.write()]), tex, "{m:?}");
        dicts += 2;
        for i in 0..set.len() {
            let mdl = container_block(set.file(i), b"MDL0").unwrap();
            let mut check = |b: &[u8], at: usize| {
                let (names, recs, size) = writer::read_dictionary(b, at).unwrap();
                assert_eq!(writer::dictionary(&names, &recs), b[at..at + size]);
                dicts += 1;
                recs
            };
            let body = &mdl[u32at(&check(mdl, 8)[0], 0)..];
            let mat = u32at(body, 8);
            check(body, 0x40);
            check(body, u32at(body, 12));
            check(body, mat + 4);
            check(body, mat + u16at(body, mat));
            check(body, mat + u16at(body, mat + 2));
            models += 1;
        }
    }
    println!("{models} models, {dicts} dictionaries");
}

/// Every building model as an imported mesh would hold it, written and read
/// again: the same triangles to the step of the numbers.
#[test]
fn the_games_models_survive_writing() {
    let Some(rom) = rom() else { return };
    let b = Bridge::new(Rom::open(&rom).unwrap());
    let (mut models, mut count, mut worst, mut worst_uv) = (0, 0, 0f32, 0f32);
    let (mut boxes, mut box_off, mut inside, mut outward) = (0, 0, 0, 0);
    for (m, bytes, tex) in sets(&b) {
        let set = BuildingSet::parse(&bytes).unwrap();
        let tex = Tex0::parse(container_block(&tex, b"TEX0").unwrap()).unwrap();
        for i in 0..set.len() {
            let model = nsbmd::parse(set.file(i)).unwrap();
            let mats: Vec<MatOut> = model
                .materials
                .iter()
                .enumerate()
                .map(|(k, x)| MatOut {
                    name: format!("mat{k}"),
                    texture: x.texture.as_ref().map(|t| {
                        let i = tex.textures.iter().find(|o| o.name == *t);
                        let (w, h) = i.map_or((8, 8), |i| (i.width, i.height));
                        (t.clone(), format!("{t}_pl"), w, h)
                    }),
                    cull: x.cull,
                    alpha: x.alpha,
                    repeat: x.repeat,
                    flip: x.flip,
                    keep: None,
                    fog: true,
                    slides: false,
                })
                .collect();
            let shapes: Vec<ShapeOut> = model
                .draws
                .iter()
                .map(|d| ShapeOut {
                    quads: false,
                    pieces: Vec::new(),
                    deep: 0,
                    material: d.material,
                    triangles: model.shapes[d.shape]
                        .iter()
                        .map(|t| {
                            t.map(|mut v| {
                                v.pos =
                                    model.nodes[d.node].apply(v.pos.map(|x| x * model.pos_scale));
                                v
                            })
                        })
                        .collect(),
                })
                .filter(|s: &ShapeOut| !s.triangles.is_empty())
                .collect();
            if shapes.is_empty() {
                continue;
            }
            let file = writer::write(&model.name, &mats, &shapes, None)
                .unwrap_or_else(|e| panic!("{m:?} {i}: {e}"));
            let back = nsbmd::parse(&file).unwrap();
            assert_eq!(back.draws.len(), shapes.len());
            for (d, s) in back.draws.iter().zip(&shapes) {
                assert_eq!(d.material, s.material);
                assert_eq!(back.shapes[d.shape].len(), s.triangles.len());
                assert_eq!(back.materials[d.material].cull, mats[d.material].cull);
                assert_eq!(
                    back.materials[d.material].texture,
                    model.materials[d.material].texture
                );
                for (a, b) in back.shapes[d.shape].iter().zip(&s.triangles) {
                    count += 1;
                    for (a, b) in a.iter().zip(b) {
                        for k in 0..3 {
                            // In steps of the written file.
                            let step = back.pos_scale / 4096.0;
                            worst = worst.max((a.pos[k] * back.pos_scale - b.pos[k]).abs() / step);
                            assert!((a.color[k] - b.color[k]).abs() < 0.001);
                        }
                        for k in 0..2 {
                            worst_uv = worst_uv.max((a.uv[k] - b.uv[k]).abs());
                        }
                    }
                }
            }
            // The game's own box against ours, for models whose parts do not
            // move (a door's box covers it open).
            let (a, b) = (
                writer::info(set.file(i)).unwrap(),
                writer::info(&file).unwrap(),
            );
            if !set.animated(i) && model.draws.iter().all(|d| d.billboard.is_none()) {
                boxes += 1;
                if (0..3).any(|k| (a.0[k] - b.0[k]).abs() > 0.1 || (a.1[k] - b.1[k]).abs() > 0.1) {
                    box_off += 1;
                    println!(
                        "{m:?} model {i} {}: the game's {a:?}, ours {b:?}",
                        model.name
                    );
                }
            }
            // Which way round the faces go: seen from outside or inside.
            let solid: Vec<Triangle> = shapes
                .iter()
                .filter(|s| mats[s.material].cull == nsbmd::Cull::Front)
                .flat_map(|s| s.triangles.clone())
                .collect();
            let v = volume(&solid);
            if v > 1.0 {
                outward += 1;
            } else if v < -1.0 {
                inside += 1;
            }
            models += 1;
        }
    }
    println!("{models} models, {count} triangles, worst {worst} steps, uv {worst_uv} texels");
    println!("box differs in {box_off} of {boxes}, faces out {outward}, in {inside}");
    assert!(worst <= 0.51 && worst_uv <= 0.04);
    assert!(outward > inside * 10);
}

fn project(rom: &Path, root: &Path) -> Bridge {
    let _ = std::fs::remove_dir_all(root);
    Project::create(root, "Mesh", None).unwrap();
    let p = Project::open(root).unwrap();
    Bridge::new(Rom::open(rom).unwrap()).with_project(Some(Arc::new(p)))
}

#[test]
fn a_mesh_takes_a_buildings_place_and_stands_beside_it() {
    let Some(rom) = rom() else { return };
    let root = std::env::temp_dir().join(format!("kenon-mesh-{}", std::process::id()));
    let b = project(&rom, &root);
    let file = root.join("box.glb");
    std::fs::write(&file, glb(3.0, 4.0, &bricks())).unwrap();
    let m = Member { arc: 230, index: 2 };
    let tex = Member { arc: 177, index: 2 };
    let (old, old_tex) = (b.member(m).unwrap(), b.member(tex).unwrap());
    let list = meshimport::targets(&b, m).unwrap();
    assert!(list.can_add);
    let opt = Options::default();
    let free = list.models.iter().find(|t| t.blocked.is_none()).unwrap();
    let done = meshimport::import(&b, m, Some(free.index), &file, &opt).unwrap();
    assert_eq!(done.id, free.id);
    let once = b.member(tex).unwrap();
    // The other models are as they were, and a second import leaves no
    // textures of the first behind.
    let (was, now) = (
        BuildingSet::parse(&old).unwrap(),
        BuildingSet::parse(&b.member(m).unwrap()).unwrap(),
    );
    for i in (0..was.len()).filter(|&i| i != free.index) {
        assert_eq!(was.file(i), now.file(i));
    }
    meshimport::import(&b, m, Some(free.index), &file, &opt).unwrap();
    assert_eq!(b.member(tex).unwrap(), once);

    let added = meshimport::import(&b, m, None, &file, &opt).unwrap();
    let list = meshimport::targets(&b, m).unwrap();
    assert_eq!(list.models.len(), was.len() + 1);
    assert_eq!(list.models.last().unwrap().id, added.id);
    assert_eq!(added.preview.triangles, 10);
    let bytes = b.member(m).unwrap();
    assert!(list
        .models
        .iter()
        .all(|t| bytes[t.at..].starts_with(b"BMD0")));
    assert!((list.models.last().unwrap().size[1] - 4.0).abs() < 0.01);
    let set = TexSet::parse(container_block(&b.member(tex).unwrap(), b"TEX0").unwrap()).unwrap();
    let before = TexSet::parse(container_block(&old_tex, b"TEX0").unwrap()).unwrap();
    assert_eq!(set.names().len(), before.names().len() + 2);
    // One that moves by itself stands still after an import.
    let moving = list.models.iter().find(|t| t.moves && t.blocked.is_none());
    if let Some(t) = moving {
        meshimport::import(&b, m, Some(t.index), &file, &opt).unwrap();
        let now = meshimport::targets(&b, m).unwrap();
        assert!(!now.models[t.index].moves && now.models[t.index].id == t.id);
        assert_eq!(now.models.len(), list.models.len());
    }
    if let Some(blocked) = list.models.iter().find(|t| t.blocked.is_some()) {
        assert!(meshimport::import(&b, m, Some(blocked.index), &file, &opt).is_err());
    }
    let _ = std::fs::remove_dir_all(&root);
}

/// Model files that carry their own textures, all over the ROM.
#[test]
fn single_models_are_replaced_with_their_textures() {
    let Some(rom) = rom() else { return };
    let root = std::env::temp_dir().join(format!("kenon-mesh1-{}", std::process::id()));
    let b = project(&rom, &root);
    let file = root.join("box.glb");
    std::fs::write(&file, glb(3.0, 4.0, &bricks())).unwrap();
    let (mut own, mut other, mut parts, mut done) = (0, 0, 0, None);
    for arc in 0..308 {
        let Ok(narc) = b.base_archive(arc) else {
            continue;
        };
        for index in 0..narc.len() {
            let m = Member { arc, index };
            let Ok(bytes) = b.member(m) else { continue };
            if !bytes.starts_with(b"BMD0") {
                continue;
            }
            if container_block(&bytes, b"TEX0").is_none() {
                other += 1;
                assert!(meshimport::targets(&b, m).is_err());
                continue;
            }
            own += 1;
            let t = meshimport::targets(&b, m).unwrap();
            assert!(!t.can_add && t.models.len() == 1);
            if t.models[0].blocked.is_some() {
                parts += 1;
            } else {
                done = done.or(Some(m));
            }
        }
    }
    println!("{own} with textures ({parts} with several parts), {other} without");
    let m = done.unwrap();
    let opt = Options::default();
    assert!(meshimport::import(&b, m, None, &file, &opt).is_err());
    meshimport::import(&b, m, Some(0), &file, &opt).unwrap();
    let bytes = b.member(m).unwrap();
    let tex = Tex0::parse(container_block(&bytes, b"TEX0").unwrap()).unwrap();
    let model = nsbmd::parse(&bytes).unwrap();
    assert_eq!(
        model.materials[0].texture.as_ref(),
        Some(&tex.textures[0].name)
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// Textures an import adds leave nothing behind when they go, in every set.
#[test]
fn added_textures_go_without_a_trace() {
    let Some(rom) = rom() else { return };
    let b = Bridge::new(Rom::open(&rom).unwrap());
    let tex = |n: &str, colors: usize| TexOut {
        name: n.into(),
        palette: format!("{n}_pl"),
        width: 16,
        height: 8,
        format: match colors {
            8 => Format::A5i3,
            16 => Format::Pal16,
            32 => Format::A3i5,
            _ => Format::Pal256,
        },
        color0: true,
        pixels: (0..128).map(|i| i as u8 % 16).collect(),
        colors: (0..colors as u16).collect(),
    };
    for (m, _, bytes) in sets(&b) {
        let mut t = TexSet::parse(container_block(&bytes, b"TEX0").unwrap()).unwrap();
        assert!(t.names().iter().all(|n| !n.starts_with(b"kx")), "{m:?}");
        let was = t.write();
        let new = [
            tex("kx1_0", 16),
            tex("kx1_1", 256),
            tex("kx1_2", 8),
            tex("kx1_3", 32),
            tex("kx1_4", 16),
        ];
        for n in &new {
            t.add(n).unwrap();
        }
        assert_eq!(t.taken("kx"), new);
        t.remove("kx");
        assert!(t.write() == was, "{m:?}");
    }
}

#[test]
fn an_added_model_goes_with_its_textures() {
    let Some(rom) = rom() else { return };
    let root = std::env::temp_dir().join(format!("kenon-mesh2-{}", std::process::id()));
    let b = project(&rom, &root);
    let file = root.join("box.glb");
    std::fs::write(&file, glb(3.0, 4.0, &bricks())).unwrap();
    let opt = Options::default();
    // Nuvema Town.
    let zone = 389;
    let m = Member { arc: 229, index: 0 };
    let tex = Member { arc: 176, index: 0 };
    let changes = || {
        let c = b.project().unwrap().changes();
        let c = c.iter().map(|c| c.path.clone());
        c.filter(|p| p.starts_with("a/")).collect::<Vec<_>>()
    };
    let list = meshimport::targets(&b, m).unwrap();
    println!("the set is used by {:?}", list.places);
    for t in &list.models {
        println!("{:?} {} stands in {:?}", t.id, t.name, t.placed);
    }
    assert!(list.places.iter().any(|p| p == "Nuvema Town"));
    assert!(list.models.iter().all(|t| !t.added));
    assert!(list.models.iter().any(|t| !t.placed.is_empty()));
    assert!(meshimport::remove(&b, m, 0).is_err());

    let add = || meshimport::import(&b, m, None, &file, &opt).unwrap();
    // Two, one removed: the other keeps its textures.
    let (one, two) = (add(), add());
    let with_two = b.member(tex).unwrap();
    meshimport::remove(&b, m, one.index).unwrap();
    let now = meshimport::targets(&b, m).unwrap();
    let left = now.models.last().unwrap();
    assert_eq!(left.id, two.id);
    assert!(left.added && left.placed.is_empty() && left.missing.is_empty());
    assert!(b.member(tex).unwrap().len() < with_two.len());

    // While it stands on a map, neither the model nor the set goes.
    let id = two.id.unwrap();
    let spot = kenon_core::props::props(&b, zone).unwrap()[0].clone();
    let (chunk, at) =
        kenon_core::props::add_prop(&b, zone, id, spot.x, spot.z, spot.y, 0.0).unwrap();
    let t = meshimport::targets(&b, m).unwrap();
    let t = t.models.last().unwrap();
    println!("placed {:?}, stand-in seen from {:?}", t.placed, t.missing);
    assert_eq!(t.placed, ["Nuvema Town"]);
    let pair = (b.member(m).unwrap(), b.member(tex).unwrap());
    for e in [
        meshimport::remove(&b, m, t.index).unwrap_err().to_string(),
        kenon_core::catalog::revert(&b, m).unwrap_err().to_string(),
    ] {
        assert!(e.contains("still placed in Nuvema Town"), "{e}");
    }
    // Its textures alone do not go either.
    let e = kenon_core::catalog::revert(&b, tex)
        .unwrap_err()
        .to_string();
    assert!(e.contains("belong to imported models"), "{e}");
    assert!(pair == (b.member(m).unwrap(), b.member(tex).unwrap()));

    // Off the map, it goes and nothing is left of it.
    kenon_core::props::remove_prop(&b, chunk, at).unwrap();
    let last = meshimport::targets(&b, m).unwrap().models.len() - 1;
    meshimport::remove(&b, m, last).unwrap();
    assert_eq!(changes(), [""; 0]);

    // Undoing the set takes the textures along.
    meshimport::import(&b, m, Some(left_free(&b, m)), &file, &opt).unwrap();
    add();
    assert_eq!(changes().len(), 2);
    kenon_core::catalog::revert(&b, m).unwrap();
    assert_eq!(changes(), [""; 0]);

    // Another change of the textures is undone on its own.
    add();
    let bytes = b.member(tex).unwrap();
    let mut set = TexSet::parse(container_block(&bytes, b"TEX0").unwrap()).unwrap();
    set.add(&TexOut {
        name: "other".into(),
        palette: "other_pl".into(),
        width: 8,
        height: 8,
        format: Format::Pal16,
        color0: false,
        pixels: vec![1; 64],
        colors: vec![7; 16],
    })
    .unwrap();
    let more = writer::container(b"BTX0", 1, &[set.write()]);
    kenon_core::catalog::write_member(&b, tex, &more).unwrap();
    kenon_core::catalog::revert(&b, tex).unwrap();
    assert!(b.member(tex).unwrap() == bytes);
    let _ = std::fs::remove_dir_all(&root);
}

fn left_free(b: &Bridge, m: Member) -> usize {
    let t = meshimport::targets(b, m).unwrap();
    t.models.iter().position(|t| t.blocked.is_none()).unwrap()
}

/// Every building model written as a .glb, read again and written for the
/// game: the same triangles, colors, materials and textures.
#[test]
fn the_games_buildings_survive_a_glb() {
    let Some(rom) = rom() else { return };
    let b = Bridge::new(Rom::open(&rom).unwrap());
    let opt = Options::default();
    let (mut models, mut count, mut lit, mut lit_and_not, mut bad_normals) = (0, 0, 0, 0, 0);
    let (mut turned, mut scaled) = (0, 0);
    let (mut worst, mut worst_uv, mut worst_normal, mut worst_place) = (0f32, 0f32, 0f32, 0f32);
    let mut losses = std::collections::BTreeMap::<String, usize>::new();
    for (m, bytes, tex) in sets(&b) {
        let set = BuildingSet::parse(&bytes).unwrap();
        let tex = TexSet::parse(container_block(&tex, b"TEX0").unwrap()).unwrap();
        for i in 0..set.len() {
            let what = format!("{m:?} {i}");
            let was = nsbmd::parse(set.file(i)).unwrap();
            let places = kenon_core::meshedit::corners(&bytes, set.at(i)).unwrap();
            if places.iter().all(|p| p.is_empty()) {
                assert!(meshexport::export(&b, m, set.at(i)).is_err());
                continue;
            }
            let shifts: Vec<_> = meshexport::source(&b, m, set.at(i))
                .unwrap()
                .materials
                .iter()
                .map(|x| x.shift)
                .collect();
            let turns = meshexport::turns(set.file(i)).unwrap();
            let (glb, lost) = meshexport::export(&b, m, set.at(i)).unwrap();
            // Vertices of one part hang on several joints: no one turn to
            // compare normals with.
            let skinned = lost.iter().any(|l| l.starts_with("Skinned"));
            for l in lost {
                *losses
                    .entry(l.split(':').next().unwrap().into())
                    .or_default() += 1;
            }
            let mesh = meshimport::read_glb(&glb).unwrap_or_else(|e| panic!("{what}: {e}"));
            let (c, like) = meshimport::convert_for(&b, m, None, &mesh, &opt, "kx");
            assert_eq!(like.unwrap().name, was.name, "{what}");
            let flat = c.notes.iter().any(|n| n.contains("without an area"));
            // No picture changed, so each is the set's own.
            let added: Vec<&str> = c.textures.iter().map(|t| t.name.as_str()).collect();
            assert!(added.is_empty(), "{what}: new textures {added:?}");
            let file = writer::write(&was.name, &c.mats, &c.shapes, None).unwrap();
            let now = nsbmd::parse(&file).unwrap();
            for n in now.materials.iter().filter_map(|x| x.texture.as_ref()) {
                assert!(tex.has(n), "{what} {n}");
            }
            // Draws of one material come together: compare by material.
            for (k, x) in now.materials.iter().enumerate() {
                let o = was
                    .materials
                    .iter()
                    .position(|o| o.name == x.name)
                    .unwrap_or_else(|| panic!("{what} {}", x.name));
                let old = &was.materials[o];
                scaled += (old.flag & 0xE != 0xE) as usize;
                assert_eq!(
                    (
                        x.alpha,
                        x.light_mask,
                        x.flag,
                        x.vertex_color,
                        x.repeat,
                        x.flip
                    ),
                    (
                        old.alpha,
                        old.light_mask,
                        (old.flag | 0xE) & !1,
                        old.vertex_color,
                        old.repeat,
                        [0, 1].map(|k| old.flip[k] && old.repeat[k])
                    ),
                    "{what} {}",
                    x.name
                );
                assert_eq!(
                    (x.diffuse, x.ambient, x.specular, x.emission),
                    (old.diffuse, old.ambient, old.specular, old.emission),
                    "{what} {}",
                    x.name
                );
                let mut want: Vec<([f32; 3], nsbmd::Vertex)> = Vec::new();
                let shift = shifts[o].unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
                for (d, p) in was.draws.iter().zip(&places).filter(|d| d.0.material == o) {
                    for (c, v) in p.iter().zip(was.shapes[d.shape].iter().flatten()) {
                        let mut v = *v;
                        let [a, b, c2, d2, e, f] = shift;
                        v.uv = [
                            a * v.uv[0] + c2 * v.uv[1] + e,
                            b * v.uv[0] + d2 * v.uv[1] + f,
                        ];
                        v.normal = turns[d.node].apply(v.normal);
                        want.push((*c, v));
                    }
                }
                // Faces that only show from behind come in turned.
                assert_eq!(
                    x.cull,
                    match old.cull {
                        nsbmd::Cull::Back => nsbmd::Cull::Front,
                        c => c,
                    }
                );
                if old.cull == nsbmd::Cull::Back {
                    want.as_chunks_mut::<3>()
                        .0
                        .iter_mut()
                        .for_each(|t| t.swap(1, 2));
                    turned += 1;
                }
                let got: Vec<nsbmd::Vertex> = now
                    .draws
                    .iter()
                    .filter(|d| d.material == k)
                    .flat_map(|d| now.shapes[d.shape].iter().flatten().copied())
                    .collect();
                let normals = want.iter().filter(|w| w.1.normal != [0.0; 3]).count();
                lit += (normals > 0) as usize;
                if normals > 0 && normals < want.len() {
                    lit_and_not += 1;
                }
                if flat {
                    continue;
                }
                assert_eq!(got.len(), want.len(), "{what} {}", x.name);
                let (w, h) = {
                    let i = c.mats[k].texture.as_ref();
                    i.map_or((8.0, 8.0), |t| (t.2 as f32, t.3 as f32))
                };
                let far = want
                    .iter()
                    .flat_map(|w| w.0)
                    .fold(0f32, |a, v| a.max(v.abs()));
                worst_place = worst_place.max(far);
                // Parts come node by node: the same order in each part.
                let mut left: Vec<_> = want.as_chunks::<3>().0.iter().collect();
                for tri in got.as_chunks::<3>().0 {
                    count += 1;
                    let off = |old: &[([f32; 3], nsbmd::Vertex)]| {
                        let pos = (0..9).map(|n| {
                            (tri[n / 3].pos[n % 3] * now.pos_scale - old[n / 3].0[n % 3]).abs()
                        });
                        pos.fold(0f32, f32::max)
                    };
                    let close = now.pos_scale / 4096.0 * 0.6;
                    // Two on one spot differ in how the picture lies on them.
                    let bend = |old: &[([f32; 3], nsbmd::Vertex)]| {
                        (0..6)
                            .map(|n| (n / 2, n % 2))
                            .map(|(v, j)| {
                                let new = tri[v].uv[j] - tri[0].uv[j];
                                (new - (old[v].1.uv[j] - old[0].1.uv[j])).abs()
                            })
                            .fold(0f32, f32::max)
                    };
                    let k = (0..left.len())
                        .filter(|&k| off(left[k]) < close)
                        .min_by(|&a, &b| bend(left[a]).total_cmp(&bend(left[b])));
                    let k = k.unwrap_or_else(|| panic!("{what}: a triangle has moved"));
                    let old = left.remove(k);
                    for (v, (p, o)) in tri.iter().zip(old) {
                        for (j, at) in p.iter().enumerate() {
                            let step = now.pos_scale / 4096.0;
                            worst = worst.max((v.pos[j] * now.pos_scale - at).abs() / step);
                            if normals == 0 && !fills(x) {
                                assert!((v.color[j] - o.color[j]).abs() < 0.001, "{what}");
                            }
                        }
                        if normals == want.len() && !skinned {
                            let len = o.normal.iter().map(|x| x * x).sum::<f32>().sqrt();
                            for j in 0..3 {
                                let d = (v.normal[j] - o.normal[j] / len).abs();
                                worst_normal = worst_normal.max(d);
                                bad_normals += (d > 0.01) as usize;
                            }
                        }
                        // Whole repeats may differ, the same for a triangle.
                        for (j, size) in [(0, w), (1, h)] {
                            let d = (v.uv[j] - o.uv[j]) - (tri[0].uv[j] - old[0].1.uv[j]);
                            worst_uv = worst_uv.max(d.abs());
                            let whole = (v.uv[j] - o.uv[j]) / size;
                            worst_uv = worst_uv.max((whole - whole.round()).abs() * size);
                        }
                    }
                }
            }
            models += 1;
        }
    }
    println!("{models} models, {count} triangles, place {worst} steps, uv {worst_uv}, normal {worst_normal} ({bad_normals}), reach {worst_place}");
    println!("{scaled} materials with a scaled texture");
    println!("{lit} materials with lights, {lit_and_not} with and without, {turned} turned; losses {losses:?}");
    assert!(worst <= 0.52 && worst_uv <= 0.04 && worst_normal < 0.01);
}

/// The material's own color fills it: the list has no color.
fn fills(m: &nsbmd::Material) -> bool {
    m.vertex_color && m.flag & 0x100 != 0
}

/// A copy of a game model as a new one, as the model editor makes it.
#[test]
fn a_game_model_is_copied_as_a_new_one() {
    let Some(rom) = rom() else { return };
    let root = std::env::temp_dir().join(format!("kenon-mesh3-{}", std::process::id()));
    let b = project(&rom, &root);
    let mut tried = 0;
    for (m, bytes, _) in sets(&b).into_iter().step_by(9) {
        let set = BuildingSet::parse(&bytes).unwrap();
        let list = meshimport::targets(&b, m).unwrap();
        for i in [
            list.models.iter().position(|t| t.moves),
            list.models.iter().position(|t| t.beside.is_some()),
            list.models.iter().position(|t| t.blocked.is_some()),
        ]
        .into_iter()
        .flatten()
        {
            let id = meshimport::free_id(&b).unwrap().unwrap();
            let file = set.file(i).to_vec();
            let done = meshimport::add_model(&b, m, id, file.clone(), &[], Some(i)).unwrap();
            assert_eq!((done.id, done.index), (id, set.len()));
            let now = meshimport::targets(&b, m).unwrap();
            let (new, old) = (&now.models[done.index], &now.models[i]);
            assert!(new.added && new.id == Some(id) && new.placed.is_empty());
            assert_eq!((new.moves, new.blocked.is_some()), (old.moves, false));
            assert_eq!(
                new.beside.is_some(),
                old.beside.is_some() && old.blocked.is_none()
            );
            // The id is taken now, and the others are as they were.
            assert!(meshimport::add_model(&b, m, id, file, &[], None).is_err());
            assert!(now.models[..set.len()]
                .iter()
                .zip(&list.models)
                .all(|(a, b)| a.id == b.id && a.name == b.name));
            meshimport::remove(&b, m, done.index).unwrap();
            assert!(b.member(m).unwrap() == bytes);
            assert!(b.project().unwrap().changes().is_empty());
            tried += 1;
        }
    }
    println!("{tried} copies");
    let _ = std::fs::remove_dir_all(&root);
}

/// Every model file of the ROM, not only the buildings, comes out as a .glb
/// that reads, with its parts where the model editor has them.
#[test]
fn every_model_exports() {
    let Some(rom) = rom() else { return };
    let b = Bridge::new(Rom::open(&rom).unwrap());
    let (mut done, mut far) = (0, 0);
    let mut refused = std::collections::BTreeMap::<String, usize>::new();
    let mut losses = std::collections::BTreeMap::<String, usize>::new();
    for arc in (0..308).filter(|a| ![229, 230].contains(a)) {
        let Ok(narc) = b.base_archive(arc) else {
            continue;
        };
        for index in 0..narc.len() {
            let m = Member { arc, index };
            let Ok(bytes) = b.member(m) else { continue };
            for at in kenon_core::meshedit::parts(&bytes) {
                let glb = match meshexport::export(&b, m, at) {
                    Ok((glb, lost)) => {
                        for l in lost {
                            let l = l.split(':').next().unwrap().to_string();
                            *losses.entry(l).or_default() += 1;
                        }
                        glb
                    }
                    Err(e) => {
                        *refused.entry(e.to_string()).or_default() += 1;
                        continue;
                    }
                };
                let mesh = meshimport::read_glb(&glb).unwrap_or_else(|e| panic!("{m:?} {at}: {e}"));
                let mut want: Vec<[f32; 3]> =
                    kenon_core::meshedit::corners(&bytes, at).unwrap().concat();
                let mut got: Vec<[f32; 3]> = mesh
                    .parts
                    .iter()
                    .flat_map(|p| p.1.iter().flatten().map(|v| v.pos.map(|x| x * 16.0)))
                    .collect();
                assert_eq!(got.len(), want.len());
                let key = |a: &[f32; 3], b: &[f32; 3]| {
                    (0..3)
                        .map(|k| ((a[k] * 8.0).round()).total_cmp(&(b[k] * 8.0).round()))
                        .find(|o| o.is_ne())
                        .unwrap_or(std::cmp::Ordering::Equal)
                };
                want.sort_by(key);
                got.sort_by(key);
                let off = want
                    .iter()
                    .zip(&got)
                    .any(|(a, b)| (0..3).any(|k| (a[k] - b[k]).abs() > 0.3));
                far += off as usize;
                done += 1;
            }
        }
    }
    println!("{done} other models, {far} with a corner elsewhere, refused {refused:?}, losses {losses:?}");
    assert!(done > 0);
}
