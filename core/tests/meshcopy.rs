//! Copies of building models against the user's ROM. Set `KENON_ROM` to run
//! it.

use std::path::Path;
use std::sync::Arc;

use kenon_core::bridge::{Bridge, Member};
use kenon_core::g3d::{container_block, Tex0};
use kenon_core::meshcopy::{self, Sharing};
use kenon_core::meshedit;
use kenon_core::meshimport::{self, BuildingSet};
use kenon_core::nsbmd;
use kenon_core::nsbmd_write::read_dictionary;
use kenon_core::project::Project;
use kenon_core::rom::Rom;

fn rom() -> Option<Rom> {
    let path = std::env::var_os("KENON_ROM")?;
    Some(Rom::open(path.as_ref() as &Path).unwrap())
}

fn rd16(b: &[u8], at: usize) -> usize {
    u16::from_le_bytes([b[at], b[at + 1]]) as usize
}
fn rd32(b: &[u8], at: usize) -> usize {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap()) as usize
}

/// The parts of a set: records, then files.
fn parts(set: &[u8]) -> Vec<&[u8]> {
    (0..set[2] as usize)
        .map(|i| &set[rd32(set, 4 + i * 4)..rd32(set, 8 + i * 4)])
        .collect()
}

/// The picture a name pair gives in a set. None when it has none.
fn picture(t: &Tex0, tex: &str, pal: &str) -> Option<Vec<u8>> {
    let i = t.textures.iter().position(|x| x.name == tex)?;
    let p = t.palettes.iter().position(|x| x.name == pal)?;
    Some(t.decode_with(i, p)?.pixels)
}

fn text(n: &[u8]) -> String {
    let end = n.iter().position(|&c| c == 0).unwrap_or(n.len());
    String::from_utf8_lossy(&n[..end]).into_owned()
}

/// Texture and palette of each material of a file.
fn pairs(file: &[u8]) -> Vec<(usize, String, String)> {
    let mdl = container_block(file, b"MDL0").unwrap();
    let (_, r, _) = read_dictionary(mdl, 8).unwrap();
    let m = &mdl[rd32(&r[0], 0)..];
    let b = &m[rd32(m, 8)..];
    let of = |at: usize| {
        let (n, r, _) = read_dictionary(b, at).unwrap();
        let mut out = Vec::new();
        for (n, r) in n.iter().zip(r) {
            for &id in &b[rd16(&r, 0)..rd16(&r, 0) + r[2] as usize] {
                out.push((id as usize, text(n)));
            }
        }
        out
    };
    let pal = of(rd16(b, 2));
    let mut out: Vec<_> = of(rd16(b, 0))
        .into_iter()
        .filter_map(|(id, t)| {
            let p = pal.iter().find(|(i, _)| *i == id)?;
            Some((id, t, p.1.clone()))
        })
        .collect();
    out.sort();
    out
}

/// Every texture and palette the pattern animations of a record show, in
/// order.
fn shown(record: &[u8]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for k in 0..4 {
        let v = rd32(record, 0x14 + k * 4);
        if v == u32::MAX as usize {
            continue;
        }
        let f = &record[0x10 + v..];
        if !f.starts_with(b"BTP0") {
            continue;
        }
        let block = rd32(f, 0x10);
        let (_, r, _) = read_dictionary(f, block + 8).unwrap();
        let a = &f[block + rd32(&r[0], 0)..];
        let name = |field: usize, i: u8| {
            let at = rd16(a, field) + i as usize * 16;
            text(&a[at..at + 16])
        };
        for t in read_dictionary(a, 0x0C).unwrap().1 {
            for i in 0..rd16(&t, 0) {
                let at = rd16(&t, 6) + i * 4;
                assert!(a[at + 2] < a[6] && a[at + 3] < a[7]);
                out.push((name(8, a[at + 2]), name(10, a[at + 3])));
            }
        }
    }
    out
}

/// What must hold for a copy: the set's own models and textures as they
/// were, and the copy drawing what its original draws.
fn check(what: &str, set: &[u8], tex: &[u8], from: meshcopy::From, g: &meshcopy::Grown) {
    let (old, new) = (parts(set), parts(&g.set));
    let n = old.len() / 2;
    assert!(BuildingSet::parse(&g.set).is_some(), "{what}");
    assert_eq!(new.len(), old.len() + 2, "{what}");
    assert!(
        old[..n] == new[..n] && old[n..] == new[n + 1..2 * n + 1],
        "{what}: others"
    );
    let (record, file) = (new[n], new[2 * n + 1]);
    assert_eq!(rd16(record, 0), 0x18F, "{what}: id");

    // The set's textures: records, texels and palettes.
    let (a, b) = (
        container_block(tex, b"TEX0").unwrap(),
        container_block(&g.textures, b"TEX0").unwrap(),
    );
    let (na, ra, sa) = read_dictionary(a, 0x3C).unwrap();
    let (nb, rb, sb) = read_dictionary(b, 0x3C).unwrap();
    let (pa, qa, _) = read_dictionary(a, 0x3C + sa).unwrap();
    let (pb, qb, _) = read_dictionary(b, 0x3C + sb).unwrap();
    assert_eq!(nb.len(), na.len() + g.added, "{what}");
    assert_eq!(pb.len(), pa.len() + g.added, "{what}");
    assert!(
        nb.starts_with(&na) && rb.starts_with(&ra),
        "{what}: textures"
    );
    assert!(
        pb.starts_with(&pa) && qb.starts_with(&qa),
        "{what}: palettes"
    );
    let texels = |b: &[u8]| b[rd32(b, 0x14)..rd32(b, 0x38)].to_vec();
    let colors = |b: &[u8]| b[rd32(b, 0x38)..].to_vec();
    assert!(texels(b).starts_with(&texels(a)), "{what}: texels");
    assert!(colors(b).starts_with(&colors(a)), "{what}: colors");

    // The copy: the same model but for names, the same pictures.
    let source = from.textures.and_then(Tex0::parse).unwrap();
    let target = Tex0::parse(b).unwrap();
    let mut was = nsbmd::parse(from.file).unwrap();
    let mut now = nsbmd::parse(file).unwrap();
    assert_eq!(now.name, "copy", "{what}");
    now.name = was.name.clone();
    for m in was.materials.iter_mut().chain(&mut now.materials) {
        m.texture = None;
        m.palette = None;
    }
    let (x, y) = (format!("{was:?}"), format!("{now:?}"));
    let at = x.bytes().zip(y.bytes()).position(|(a, b)| a != b);
    let at = at.unwrap_or(0).saturating_sub(80);
    let near = |s: &str| s[at..(at + 160).min(s.len())].to_string();
    assert!(x == y, "{what}: other model\n{}\n{}", near(&x), near(&y));
    let (p, q) = (pairs(from.file), pairs(file));
    assert_eq!(p.len(), q.len(), "{what}");
    for (x, y) in p.iter().zip(&q) {
        assert_eq!(x.0, y.0, "{what}");
        let old = picture(&source, &x.1, &x.2);
        assert!(
            old.is_none() || old == picture(&target, &y.1, &y.2),
            "{what}: {x:?} {y:?}"
        );
    }
    let old = from.record.unwrap();
    assert_eq!(record[2..0x14], old[2..0x14], "{what}: record");
    let (s, t) = (shown(old), shown(record));
    assert_eq!(s.len(), t.len(), "{what}: patterns");
    for (x, y) in s.iter().zip(&t) {
        let old = picture(&source, &x.0, &x.1);
        assert!(
            old.is_none() || old == picture(&target, &y.0, &y.1),
            "{what}: {x:?} {y:?}"
        );
    }
    // Its other animations: the same files.
    for k in 0..4 {
        let (i, j) = (rd32(old, 0x14 + k * 4), rd32(record, 0x14 + k * 4));
        assert_eq!(i == u32::MAX as usize, j == u32::MAX as usize, "{what}");
        if i != u32::MAX as usize && !old[0x10 + i..].starts_with(b"BTP0") {
            let size = rd32(old, 0x10 + i + 8);
            assert!(
                old[0x10 + i..][..size] == record[0x10 + j..][..size],
                "{what}: anim {k}"
            );
        }
    }
}

/// Every model of every set, copied within its set, with textures of its
/// own, and into another set of each archive.
#[test]
fn every_model_copies() {
    let Some(rom) = rom() else { return };
    let b = Bridge::new(rom);
    let load = |arc: u16| -> Vec<(Vec<u8>, Vec<u8>)> {
        (0..b.base_archive(arc).unwrap().len())
            .map(|index| {
                let tex = meshimport::texture_archive(arc).unwrap();
                (
                    b.member(Member { arc, index }).unwrap(),
                    b.member(Member { arc: tex, index }).unwrap(),
                )
            })
            .collect()
    };
    let sets = [load(229), load(230)];
    let (mut models, mut copies, mut added, mut refused) = (0, 0, 0, 0);
    for (k, archive) in sets.iter().enumerate() {
        for (index, (set, tex)) in archive.iter().enumerate() {
            for i in 0..set[2] as usize / 2 {
                let from = meshcopy::of_set(set, tex, i).unwrap();
                models += 1;
                let other = &archive[(index + 5) % archive.len()];
                let far = &sets[1 - k][index % sets[1 - k].len()];
                for (to, how) in [
                    ((set, tex), Sharing::Same),
                    ((set, tex), Sharing::Own),
                    ((&other.0, &other.1), Sharing::Match),
                    ((&far.0, &far.1), Sharing::Match),
                ] {
                    let what = format!("{}:{index} model {i} {how:?}", 229 + k);
                    match meshcopy::grow(to.0, to.1, from, 0x18F, "copy", how, None) {
                        Ok(g) => {
                            assert!(how != Sharing::Same || g.added == 0, "{what}");
                            check(&what, to.0, to.1, from, &g);
                            copies += 1;
                            added += g.added;
                        }
                        Err(e) => {
                            println!("{what}: {e}");
                            refused += 1;
                        }
                    }
                }
            }
        }
    }
    println!("{models} models, {copies} copies, {added} textures brought, {refused} refused");
    assert_eq!(refused, 0);
}

/// Through a project: into its own set, into another area with its door,
/// and what the import does to an added model afterwards.
#[test]
fn a_copy_in_a_project() {
    let Some(rom) = rom() else { return };
    let dir = std::env::temp_dir().join(format!("kenon-meshcopy-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    Project::create(&dir, "Copies", None).unwrap();
    let project = Arc::new(Project::open(&dir).unwrap());
    let b = Bridge::new(rom).with_project(Some(project));
    let m = Member { arc: 229, index: 0 };
    let set = |m: Member| BuildingSet::parse(&b.member(m).unwrap()).unwrap();
    let old = set(m);
    let i = (0..old.len())
        .find(|&i| nsbmd::parse(old.file(i)).unwrap().name == "pc_01")
        .unwrap();
    assert!(meshcopy::copy(&b, m, old.at(i), m, "", false).is_err());
    assert!(meshcopy::copy(&b, m, old.at(i), m, "a name", false).is_err());

    let c = meshcopy::copy(&b, m, old.at(i), m, "my_center", false).unwrap();
    assert_eq!(
        (c.index, c.textures, c.beside.clone()),
        (old.len(), 0, None)
    );
    let new = set(m);
    assert_eq!((new.at(c.index), new.id(c.index)), (c.at, c.id));
    assert_eq!(nsbmd::parse(new.file(c.index)).unwrap().name, "my_center");
    assert_eq!(new.file(i), old.file(i));

    let own = meshcopy::copy(&b, m, new.at(i), m, "own_center", true).unwrap();
    assert!(own.textures > 0 && own.id != c.id);
    // A copy of a copy never leans on the first copy's textures.
    let again = meshcopy::copy(&b, m, own.at, m, "third", false).unwrap();
    assert_eq!(again.textures, own.textures);

    // Indoors: another archive, so the door has to come along.
    let to = Member { arc: 230, index: 3 };
    let there = set(to).len();
    let far = meshcopy::copy(&b, m, set(m).at(i), to, "indoors", false).unwrap();
    println!("into another area: {far:?}");
    let grown = set(to);
    assert_eq!(grown.len(), there + 1 + far.beside.is_some() as usize);

    // The import's own tools see them as added models.
    let t = meshimport::targets(&b, to).unwrap();
    assert!(t.models[far.index].added);
    for k in (there..grown.len()).rev() {
        meshimport::remove(&b, to, k).unwrap();
    }
    assert_eq!(set(to).len(), there);
    let block = b.member(Member { arc: 177, index: 3 }).unwrap();
    let t = Tex0::parse(container_block(&block, b"TEX0").unwrap()).unwrap();
    println!(
        "left behind: {:?}",
        t.textures
            .iter()
            .filter(|t| t.name.starts_with('k'))
            .map(|t| &t.name)
            .collect::<Vec<_>>()
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Parts of models put into others: it draws where it was, nothing else
/// changes, and its picture came along.
#[test]
fn parts_go_into_other_models() {
    let Some(rom) = rom() else { return };
    let dir = std::env::temp_dir().join(format!("kenon-meshpart-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    Project::create(&dir, "Parts", None).unwrap();
    let project = Arc::new(Project::open(&dir).unwrap());
    let b = Bridge::new(rom).with_project(Some(project));
    let (home, inside) = (Member { arc: 229, index: 0 }, Member { arc: 230, index: 3 });
    let lone = Member { arc: 122, index: 0 };
    let start = |m: Member, k: usize| meshedit::parts(&b.member(m).unwrap())[k];
    let count = |m: Member| meshedit::parts(&b.member(m).unwrap()).len();
    let (mut done, mut refused) = (0, Vec::new());
    for k in 0..count(home) {
        for (to, j) in [
            (home, (k + 1) % count(home)),
            (inside, k % count(inside)),
            (lone, 0),
        ] {
            let (a, z) = (start(home, k), start(to, j));
            let what = format!("model {k} into {}:{} {j}", to.arc, to.index);
            let (old_from, old_to) = (b.member(home).unwrap(), b.member(to).unwrap());
            let from = meshedit::open(&b, home, a).unwrap();
            let was = meshedit::open(&b, to, z).unwrap();
            // One that only turns to the camera holds nothing and gives nothing.
            let flat = |v: &meshedit::ModelView| v.draws.iter().position(|d| d.billboard.is_none());
            let (Some(host), Some(d)) = (flat(&was), flat(&from)) else {
                continue;
            };
            let host = was.draws[host].shape;
            let shape = from.draws[d].shape;
            match meshcopy::put_part(&b, (home, a, shape), (to, z, host)) {
                Ok(_) => {}
                Err(e) => {
                    refused.push(format!("{what}: {e}"));
                    continue;
                }
            }
            let new = b.member(to).unwrap();
            let z = start(to, j);
            let mut got = meshedit::corners(&new, z).unwrap();
            let before = meshedit::corners(&old_to, z).unwrap();
            let view = meshedit::open(&b, to, z).unwrap();
            let last = view.shapes.len() - 1;
            assert_eq!(last, was.shapes.len(), "{what}");
            let i = view.draws.iter().position(|d| d.shape == last).unwrap();
            let mut part = got.remove(i);
            assert_eq!(got, before, "{what}: the others");
            let mut want = meshedit::corners(&old_from, a).unwrap().remove(d);
            // The strips may start faces elsewhere.
            let order = |p: &[f32; 3], q: &[f32; 3]| p.partial_cmp(q).unwrap();
            assert_eq!(part.len(), want.len(), "{what}");
            let middle = |c: &[[f32; 3]]| -> [f32; 3] {
                std::array::from_fn(|k| c.iter().map(|p| p[k]).sum::<f32>() / c.len() as f32)
            };
            let (p, q) = (middle(&part), middle(&want));
            let near = |p: &[f32; 3], q: &[f32; 3]| (0..3).all(|k| (p[k] - q[k]).abs() < 0.02);
            part.sort_by(order);
            want.sort_by(order);
            assert!(near(&part[0], &want[0]) && near(part.last().unwrap(), want.last().unwrap()));
            assert!(
                (0..3).all(|k| (p[k] - q[k]).abs() < 0.5),
                "{what}: {p:?} {q:?}"
            );
            // The picture of its material.
            let look = |v: &meshedit::ModelView, m: usize| {
                let t = v.materials[m].texture.as_ref()?;
                Some(b.serve(&t.path).unwrap().bytes.to_vec())
            };
            assert!(
                look(&from, from.draws[d].material) == look(&view, view.draws[i].material),
                "{what}: picture"
            );
            let need = meshedit::bounds(&new, z).unwrap();
            let hold = meshedit::culling_box(&new, z).unwrap();
            assert!(
                (0..3).all(|k| hold[1][k] >= need[1][k] - 0.05),
                "{what}: box"
            );
            // Faces of the new part can change like any other's.
            assert!(!view.shapes[last].bends, "{what}");
            done += 1;
        }
    }
    println!("{done} parts moved, {} refused {refused:?}", refused.len());
    assert!(done > 50);
    std::fs::remove_dir_all(&dir).unwrap();
}
