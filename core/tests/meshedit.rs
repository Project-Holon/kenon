//! Model editing against the user's ROM. Set `KENON_ROM` to run it.

use std::path::Path;
use std::sync::Arc;

use kenon_core::bridge::{Bridge, Member};
use kenon_core::meshedit::{self, Edits, MaterialColor, MaterialEdit, VertexEdit};
use kenon_core::meshimport::{self, Options};
use kenon_core::nsbmd::{self, Model};
use kenon_core::project::Project;
use kenon_core::rom::Rom;

const ARCHIVES: u16 = 234;

fn rom() -> Option<std::ffi::OsString> {
    std::env::var_os("KENON_ROM")
}

fn same(a: &Model, b: &Model) -> bool {
    format!("{a:?}") == format!("{b:?}")
}

/// Every model of every archive: encoded again it gives the same bytes, and
/// packed again with VTX_16 it is the same model with its neighbours whole.
#[test]
fn every_model_writes_back() {
    let Some(rom) = rom() else { return };
    let b = Bridge::new(Rom::open(rom.as_ref() as &Path).unwrap());
    let (mut models, mut lists, mut verts, mut tris) = (0, 0, 0, 0);
    let (mut refused, mut locked, mut counted, mut boxed, mut spliced) = (0, 0, 0, 0, 0);
    let (mut placed, mut elsewhere) = (0, 0);
    for arc in 0..ARCHIVES {
        let Ok(a) = b.base_archive(arc) else { continue };
        for index in 0..a.len() {
            let Ok(bytes) = b.member(Member { arc, index }) else {
                continue;
            };
            let parts = meshedit::parts(&bytes);
            if arc == 229 || arc == 230 {
                assert_eq!(parts.len(), bytes[2] as usize / 2, "{arc}:{index}");
            }
            for (k, &at) in parts.iter().enumerate() {
                let what = format!("{arc}:{index} model {k}");
                let Some(old) = nsbmd::parse(&bytes[at..]) else {
                    println!("{what}: does not parse");
                    refused += 1;
                    continue;
                };
                match meshedit::reencode(&bytes, at) {
                    Ok(v) => assert!(v == bytes, "{what}: other bytes"),
                    Err(e) => {
                        println!("{what}: {e}");
                        refused += 1;
                        continue;
                    }
                }
                assert!(meshedit::apply(&bytes, at, &Edits::default()).unwrap() == bytes);
                let new = meshedit::repack(&bytes, at).unwrap();
                spliced += (new.len() != bytes.len()) as usize;
                let after = meshedit::parts(&new);
                assert_eq!(after.len(), parts.len(), "{what}");
                assert!(
                    same(&old, &nsbmd::parse(&new[after[k]..]).unwrap()),
                    "{what}: other model"
                );
                let size = |b: &[u8], at: usize| {
                    u32::from_le_bytes(b[at + 8..at + 12].try_into().unwrap()) as usize
                };
                for (j, (&p, &q)) in parts.iter().zip(&after).enumerate() {
                    if j != k {
                        assert!(
                            bytes[p..p + size(&bytes, p)] == new[q..q + size(&new, q)],
                            "{what}: neighbour {j} changed"
                        );
                    }
                }
                // The matrix walk against the reader's joints, where a list has
                // no matrix commands of its own.
                let mine = meshedit::corners(&bytes, at)
                    .unwrap_or_else(|| panic!("{what}: render commands"));
                assert_eq!(mine.len(), old.draws.len(), "{what}: draws");
                for (c, d) in mine.iter().zip(&old.draws) {
                    if old.matrix_ops[d.shape] != 0 {
                        continue;
                    }
                    let theirs = old.shapes[d.shape]
                        .iter()
                        .flatten()
                        .map(|v| old.nodes[d.node].apply(v.pos.map(|c| c * old.pos_scale)));
                    let off = c.iter().zip(theirs).any(|(a, b)| {
                        (0..3).any(|k| (a[k] - b[k]).abs() > 0.01 + b[k].abs() * 1e-4)
                    });
                    placed += 1;
                    if off {
                        elsewhere += 1;
                        if elsewhere < 12 {
                            println!("{what} {}: draw elsewhere", old.name);
                        }
                    }
                }
                let tex = |b: &[u8]| -> Vec<Vec<u8>> {
                    kenon_core::g3d::find_tex0(b)
                        .iter()
                        .map(|t| t.to_vec())
                        .collect()
                };
                assert!(tex(&bytes) == tex(&new), "{what}: textures");
                models += 1;
                lists += old.shapes.len();
                locked += old.matrix_ops.iter().filter(|&&m| m != 0).count();
                verts += old.shapes.iter().map(|s| s.len() * 3).sum::<usize>();
                tris += old.shapes.iter().map(Vec::len).sum::<usize>();
                if let (Some(have), Some(need)) = (
                    meshedit::culling_box(&bytes, at),
                    meshedit::bounds(&bytes, at),
                ) {
                    // A part that turns to the camera takes more room than
                    // the game's box gives it.
                    if old.draws.iter().any(|d| d.billboard.is_some()) {
                        continue;
                    }
                    counted += 1;
                    let ok = |e: f64| {
                        (0..3).all(|k| need[0][k] >= have[0][k] - e && need[1][k] <= have[1][k] + e)
                    };
                    boxed += ok(0.5) as usize;
                    if !ok(0.5) && counted - boxed < 40 {
                        println!("{what} {}: box {have:.1?}, model {need:.1?}", old.name);
                    }
                }
            }
        }
    }
    println!("{models} models, {lists} lists ({locked} with matrix commands), {tris} triangles, {verts} corners");
    println!("{elsewhere} of {placed} draws placed other than nsbmd::parse");
    println!("{refused} refused, {spliced} grew when packed again, {boxed} of {counted} inside their box");
    assert!(models > 400 && refused == 0);
}

/// One vertex of a building moves, is saved as a change, and goes back.
#[test]
fn a_building_vertex_moves() {
    let Some(rom) = rom() else { return };
    let root = std::env::temp_dir().join(format!("kenon-meshedit-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    Project::create(&root, "Mesh", None).unwrap();
    let project = Project::open(&root).unwrap();
    let b = Bridge::new(Rom::open(rom.as_ref() as &Path).unwrap())
        .with_project(Some(Arc::new(project)));
    let m = Member { arc: 230, index: 0 };
    let game = b.member(m).unwrap();
    let places = |arc| meshedit::listing(&b, arc).unwrap().places;
    let has = |arc, name: &str| places(arc).values().flatten().any(|p| p == name);
    assert!(has(229, "Accumula Town") && has(230, "Accumula Town"));
    assert!(has(229, "Route 1") && !has(230, "Route 1"));
    let list = meshedit::list(&b, 230).unwrap();
    let one = list.iter().find(|l| l.index == 0).unwrap().clone();
    let view = meshedit::open(&b, m, one.at).unwrap();
    let (shape, s) = view
        .shapes
        .iter()
        .enumerate()
        .find(|(_, s)| !s.locked && s.pos.len() > 30)
        .unwrap();
    // A place no short command holds: the list is packed again.
    let was = [s.pos[12], s.pos[13], s.pos[14]].map(i32::from);
    let to = [was[0] + 1001, was[1] - 777, was[2] + 3001];
    let mut edits = Edits {
        vertices: vec![VertexEdit {
            shape,
            vertex: 4,
            pos: Some(to),
            color: None,
        }],
        materials: vec![MaterialEdit {
            material: 0,
            which: MaterialColor::Shade,
            color: 0x1234,
        }],
        ..Default::default()
    };
    meshedit::save(&b, m, one.at, &edits).unwrap();
    let after = meshedit::open(&b, m, one.at).unwrap();
    for (i, (x, y)) in view.shapes.iter().zip(&after.shapes).enumerate() {
        let mut want = x.pos.clone();
        if i == shape {
            for k in 0..3 {
                want[12 + k] = to[k] as i16;
            }
        }
        assert_eq!(want, y.pos, "part {i}");
        assert_eq!((&x.uv, &x.tris, &x.colors), (&y.uv, &y.tris, &y.colors));
    }
    assert_eq!(after.materials[0].colors[1], 0x1234);
    for k in [0, 2] {
        assert_eq!(after.materials[0].colors[k], view.materials[0].colors[k]);
    }
    let changed = meshedit::list(&b, 230).unwrap();
    assert_eq!(changed.iter().filter(|l| l.changed).count(), 1);
    assert_eq!(changed.len(), list.len());

    // Far out, the culling box follows.
    edits.vertices[0].pos = Some([30000, 0, 0]);
    let far = meshedit::apply(&game, one.at, &edits).unwrap();
    let need = meshedit::bounds(&far, one.at).unwrap();
    let have = meshedit::culling_box(&far, one.at).unwrap();
    assert!((0..3).all(|k| need[0][k] >= have[0][k] - 0.01 && need[1][k] <= have[1][k] + 0.01));
    edits.vertices[0].pos = Some([40000, 0, 0]);
    assert!(meshedit::apply(&game, one.at, &edits).is_err());

    // Back to where it was: the same model again.
    edits.vertices[0].pos = Some(was);
    edits.materials[0].color = view.materials[0].colors[1];
    meshedit::save(&b, m, one.at, &edits).unwrap();
    let back = b.member(m).unwrap();
    let old = nsbmd::parse(&game[one.at..]).unwrap();
    assert!(same(&old, &nsbmd::parse(&back[one.at..]).unwrap()));
    std::fs::remove_dir_all(&root).unwrap();
}

/// The shape the editor sends its changes in.
#[test]
fn edits_read_from_the_view() {
    let e: Edits = serde_json::from_str(
        r#"{"vertices":[{"shape":1,"vertex":2,"pos":[-3,4,5]},{"shape":0,"vertex":0,"color":31}],
            "materials":[{"material":1,"which":"glow","color":7}]}"#,
    )
    .unwrap();
    assert_eq!(e.vertices[0].pos, Some([-3, 4, 5]));
    assert_eq!((e.vertices[1].pos, e.vertices[1].color), (None, Some(31)));
    assert!(matches!(e.materials[0].which, MaterialColor::Glow));
}

/// A mesh brought in from a file is listed and edited like the game's own,
/// and so are its neighbours behind it.
#[test]
fn an_imported_mesh_edits_too() {
    let Some(rom) = rom() else { return };
    let root = std::env::temp_dir().join(format!("kenon-meshedit-in-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    Project::create(&root, "Mesh", None).unwrap();
    let project = Project::open(&root).unwrap();
    let b = Bridge::new(Rom::open(rom.as_ref() as &Path).unwrap())
        .with_project(Some(Arc::new(project)));
    let m = Member { arc: 229, index: 0 };
    let file = root.join("mesh.obj");
    std::fs::write(
        &file,
        "v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nv 0 0 1\nf 1 2 3 4\nf 1 2 5\n",
    )
    .unwrap();
    let before = meshedit::list(&b, 229).unwrap();
    let opt = Options::default();
    let first = meshimport::targets(&b, m).unwrap();
    let over = first.models.iter().find(|t| t.blocked.is_none()).unwrap();
    meshimport::import(&b, m, Some(over.index), &file, &opt).unwrap();
    meshimport::import(&b, m, None, &file, &opt).unwrap();
    let after = meshedit::list(&b, 229).unwrap();
    assert_eq!(after.len(), before.len() + 1);
    let mine: Vec<_> = after.iter().filter(|l| l.index == 0).collect();
    let starts: Vec<usize> = meshimport::targets(&b, m)
        .unwrap()
        .models
        .iter()
        .map(|t| t.at)
        .collect();
    assert_eq!(mine.iter().map(|l| l.at).collect::<Vec<_>>(), starts);
    assert_eq!(mine.iter().filter(|l| l.changed).count(), 2);
    for k in [over.index, over.index + 1, mine.len() - 1] {
        let at = meshedit::list(&b, 229).unwrap()[k].at;
        let v = meshedit::open(&b, m, at).unwrap();
        let p = [0, 1, 2].map(|i| v.shapes[0].pos[i] as i32);
        let to = [p[0] + 33, p[1] + 1777, p[2] - 5];
        let edits = Edits {
            vertices: vec![VertexEdit {
                shape: 0,
                vertex: 0,
                pos: Some(to),
                color: None,
            }],
            ..Default::default()
        };
        meshedit::save(&b, m, at, &edits).unwrap();
        let now = meshedit::open(&b, m, at).unwrap();
        assert_eq!([0, 1, 2].map(|i| now.shapes[0].pos[i] as i32), to);
        assert_eq!(now.shapes[0].pos[3..], v.shapes[0].pos[3..]);
    }
    assert_eq!(meshimport::targets(&b, m).unwrap().models.len(), mine.len());
    std::fs::remove_dir_all(&root).unwrap();
}

/// Colours: one vertex of a run gets its own, the rest keep theirs.
#[test]
fn a_vertex_colour_changes_alone() {
    let Some(rom) = rom() else { return };
    let b = Bridge::new(Rom::open(rom.as_ref() as &Path).unwrap());
    let mut done = 0;
    for arc in [230, 229, 11] {
        for l in meshedit::list(&b, arc).unwrap() {
            let m = Member {
                arc,
                index: l.index,
            };
            let view = meshedit::open(&b, m, l.at).unwrap();
            let Some(shape) = view
                .shapes
                .iter()
                .position(|s| s.colors.len() > 8 && !s.locked)
            else {
                continue;
            };
            let color = view.shapes[shape].colors[5] ^ 0x1F;
            let edits = Edits {
                vertices: vec![VertexEdit {
                    shape,
                    vertex: 5,
                    pos: None,
                    color: Some(color),
                }],
                ..Default::default()
            };
            let bytes = b.member(m).unwrap();
            let new = meshedit::apply(&bytes, l.at, &edits).unwrap();
            let (x, y) = (
                nsbmd::parse(&bytes[l.at..]).unwrap(),
                nsbmd::parse(&new[l.at..]).unwrap(),
            );
            let mut want = view.shapes[shape].colors.clone();
            want[5] = color;
            let tris = &view.shapes[shape].tris;
            for (t, (p, q)) in x.shapes[shape].iter().zip(&y.shapes[shape]).enumerate() {
                for k in 0..3 {
                    let c = want[tris[t * 3 + k] as usize];
                    let c = [c & 31, c >> 5 & 31, c >> 10 & 31].map(|v| v as f32 / 31.0);
                    assert_eq!((p[k].pos, q[k].color), (q[k].pos, c));
                }
            }
            done += 1;
        }
    }
    println!("{done} models recoloured");
    assert!(done > 0);
}

type Face = Vec<[i32; 10]>;

/// Faces in no order, each from its smallest corner on. A triangle with two
/// equal corners has no area.
fn sorted(faces: &[Face]) -> Vec<Face> {
    let mut out: Vec<Face> = faces
        .iter()
        .map(|f| {
            let turn = |t: usize| -> Face { (0..f.len()).map(|k| f[(t + k) % f.len()]).collect() };
            (0..f.len()).map(turn).min().unwrap()
        })
        .collect();
    out.sort();
    out
}

fn counts(b: &[u8], bmd: usize) -> [usize; 4] {
    let mdl = kenon_core::g3d::container_block(&b[bmd..], b"MDL0").unwrap();
    let at = kenon_core::nsbmd_write::read_dictionary(mdl, 8).unwrap().1;
    let at = u32::from_le_bytes(at[0][..4].try_into().unwrap()) as usize + 0x24;
    [0, 2, 4, 6].map(|k| u16::from_le_bytes([mdl[at + k], mdl[at + k + 1]]) as usize)
}

/// Every list without matrix commands, written new from its faces: the same
/// faces with the same corners, and the counts of the header follow.
#[test]
fn every_list_from_its_faces() {
    let Some(rom) = rom() else { return };
    let b = Bridge::new(Rom::open(rom.as_ref() as &Path).unwrap());
    let (mut models, mut faces, mut was, mut now) = (0, 0, 0, 0);
    for arc in 0..ARCHIVES {
        let Ok(a) = b.base_archive(arc) else { continue };
        for index in 0..a.len() {
            let Ok(bytes) = b.member(Member { arc, index }) else {
                continue;
            };
            for (k, &at) in meshedit::parts(&bytes).iter().enumerate() {
                let what = format!("{arc}:{index} model {k}");
                let new = meshedit::restrip(&bytes, at).unwrap();
                let to = meshedit::parts(&new)[k];
                let old = meshedit::polygons(&bytes, at).unwrap();
                let got = meshedit::polygons(&new, to).unwrap();
                assert_eq!(old.len(), got.len(), "{what}");
                for (s, (x, y)) in old.iter().zip(&got).enumerate() {
                    assert!(sorted(x) == sorted(y), "{what} part {s}: other faces");
                    faces += x.len();
                }
                let (p, q) = (counts(&bytes, at), counts(&new, to));
                assert_eq!(p[1..], q[1..], "{what}: counts");
                was += p[0];
                now += q[0];
                models += 1;
            }
        }
    }
    println!("{models} models, {faces} faces, {was} vertices became {now}");
}

/// Faces deleted, doubled and joined on a building: only they change.
#[test]
fn faces_come_and_go() {
    let Some(rom) = rom() else { return };
    let b = Bridge::new(Rom::open(rom.as_ref() as &Path).unwrap());
    let m = Member { arc: 229, index: 0 };
    let bytes = b.member(m).unwrap();
    let list = meshedit::list(&b, 229).unwrap();
    let (mut models, mut parts_gone) = (0, 0);
    for l in list.iter().filter(|l| l.index == 0) {
        let view = meshedit::open(&b, m, l.at).unwrap();
        let old = meshedit::polygons(&bytes, l.at).unwrap();
        let shape = view.shapes.len() - 1;
        let s = &view.shapes[shape];
        if s.bends || s.sizes.len() < 2 {
            continue;
        }
        // The faces as the view gives them.
        let mut at = 0;
        let mut faces: Vec<Vec<u32>> = Vec::new();
        for &n in &s.sizes {
            let t = &s.tris[at..];
            faces.push(if n == 3 {
                t[..3].to_vec()
            } else {
                vec![t[0], t[1], t[2], t[5]]
            });
            at += (n as usize - 2) * 3;
        }
        assert_eq!(at, s.tris.len());
        let own = s.pos.len() / 3;
        let vertex = |from: usize, up: i32| meshedit::NewVertex {
            from,
            pos: [0, 1, 2].map(|k| s.pos[from * 3 + k] as i32 + if k == 1 { up } else { 0 }),
            uv: None,
            color: None,
            normal: None,
        };
        let mut vertices: Vec<_> = (0..own).map(|v| vertex(v, 0)).collect();
        // The first face goes, the last is there again a little higher.
        let last = faces.last().unwrap().clone();
        let mut want = old[shape][1..].to_vec();
        let mut high = old[shape].last().unwrap().clone();
        high.iter_mut().for_each(|c| c[1] += 40);
        want.push(high);
        faces.remove(0);
        faces.push((0..last.len()).map(|k| (own + k) as u32).collect());
        vertices.extend(last.iter().map(|&v| vertex(v as usize, 40)));
        let edits = Edits {
            shapes: vec![meshedit::ShapeEdit {
                shape,
                vertices,
                faces,
            }],
            ..Default::default()
        };
        let Ok(new) = meshedit::apply(&bytes, l.at, &edits) else {
            panic!("{}: refused", l.name)
        };
        let got = meshedit::polygons(&new, l.at).unwrap();
        for (i, (x, y)) in old.iter().zip(&got).enumerate() {
            let x = if i == shape { &want } else { x };
            assert!(sorted(x) == sorted(y), "{} part {i}", l.name);
        }
        // How far the model stands out of its box above: the game's own boxes
        // are rounded too, and it must not get worse than that.
        let out = |b: &[u8], k: usize| {
            meshedit::bounds(b, l.at).unwrap()[1][k] - meshedit::culling_box(b, l.at).unwrap()[1][k]
        };
        for k in 0..3 {
            let (was, is) = (out(&bytes, k), out(&new, k));
            assert!(is <= was.max(0.0) + 0.01, "{}: {is}, was {was}", l.name);
        }

        // A part without faces is gone, and the others are drawn as before.
        if view.shapes.len() > 1 {
            let edits = Edits {
                shapes: vec![meshedit::ShapeEdit {
                    shape: 0,
                    ..Default::default()
                }],
                ..Default::default()
            };
            let new = meshedit::apply(&bytes, l.at, &edits).unwrap();
            assert_eq!(meshedit::polygons(&new, l.at).unwrap(), old[1..]);
            let draws = |b: &[u8]| meshedit::corners(b, l.at).unwrap();
            let left: Vec<_> = draws(&bytes)
                .into_iter()
                .zip(&view.draws)
                .filter(|(_, d)| d.shape != 0)
                .map(|(c, _)| c)
                .collect();
            assert_eq!(draws(&new), left, "{}", l.name);
            parts_gone += 1;
        }
        models += 1;
    }
    println!("{models} models, {parts_gone} without their first part");
    assert!(models > 5 && parts_gone > 5);
}
