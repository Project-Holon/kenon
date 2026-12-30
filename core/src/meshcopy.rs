//! A copy of a model as a new model of a building set, with its textures,
//! and a part of one model put into another.
//!
//! What a set stores beside a model file (aletheia `field_buildmodel.c`):
//!
//! ```text
//! 0x00 u16  id, which map objects name
//! 0x02 u16  what it is to events (1 and 2 doors, 0 nothing). Events look
//!           for the nearest one of a kind, not for an id
//! 0x04 u16  id of a second model that stands with it (a house's door), or
//!           0xFFFF. At 0x06 its place, s16 x, y, z
//! 0x10      how its animations play: u8 when, u8, u8 per group, u8 groups
//! 0x14 u32  four offsets of animation files from 0x10, or 0xFFFFFFFF. The
//!           files stand behind
//! ```
//!
//! A copy takes all of it. An id means one model within an archive, so in
//! another set of the same archive the second model keeps its id.
//!
//! A texture pattern animation (BTP0) names textures too: at 6 u8 textures,
//! u8 palettes, u16 offsets of their names, at 0xC a dictionary of tracks
//! (u16 count, u16, u16, u16 offset of u16 frame, u8 texture, u8 palette).
//!
//! Textures of its own are called `kx<id>_<name>`, as those of an import:
//! what `meshimport` does with such names (removing a model, undoing a
//! change of the set) then holds for a copy.

use serde::Serialize;

use crate::bridge::{Bridge, Error, Member};
use crate::g3d::{container_block, find_tex0, Format, Tex0};
use crate::meshbuild::Resource;
use crate::meshimport::{free_id, texture_archive, BuildingSet};
use crate::nsbmd_write::{container, dictionary, name, read_dictionary, Name, TexOut, TexSet};

/// The game keeps a model's number in a byte and takes 0x80 for none.
const MAX_MODELS: usize = 0x7F;
const NONE: u16 = 0xFFFF;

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

fn refuse<T>(why: impl Into<String>) -> Result<T, Error> {
    Err(Error::Refused(why.into()))
}

fn text(n: &Name) -> String {
    let end = n.iter().position(|&c| c == 0).unwrap_or(16);
    String::from_utf8_lossy(&n[..end]).into_owned()
}

/// A model to copy.
#[derive(Clone, Copy)]
pub struct From<'a> {
    /// Its file (BMD0).
    pub file: &'a [u8],
    /// Its record in its set. None: a model that stands still.
    pub record: Option<&'a [u8]>,
    /// The TEX0 block with its textures.
    pub textures: Option<&'a [u8]>,
}

/// How a copy takes its textures.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sharing {
    /// It stays in the set and uses the same ones.
    Same,
    /// It goes to another set: one that has the same name and picture there
    /// is used, the others are brought along.
    Match,
    /// All its own.
    Own,
}

/// A texture and its palette (none for direct colour).
type Pair = (Name, Option<Name>);

/// The textures a model has, and their block.
struct Source<'a> {
    set: Tex0<'a>,
    block: &'a [u8],
}

impl<'a> Source<'a> {
    fn texels(&self, i: usize) -> &'a [u8] {
        let range = self.set.texel_range(i);
        range.map_or(&[], |r| &self.block[r])
    }

    /// `size` bytes of a palette, filled up where the block ends.
    fn colors(&self, p: usize, size: usize) -> Vec<u8> {
        let at = self.set.palette_start(p).unwrap_or(0).min(self.block.len());
        let to = (at + size).min(self.block.len());
        let mut out = self.block[at..to].to_vec();
        out.resize(size, 0);
        out
    }
}

/// Gives the textures of a model or an animation their names in a set.
struct Bring<'a> {
    from: Option<Source<'a>>,
    set: &'a mut TexSet,
    sharing: Sharing,
    id: u16,
    known: Vec<(Pair, Pair)>,
    added: usize,
}

impl Bring<'_> {
    /// The names of a texture and palette in the target set.
    fn pair(&mut self, old: Pair) -> Result<Pair, Error> {
        if let Some((_, new)) = self.known.iter().find(|(o, _)| *o == old) {
            return Ok(*new);
        }
        let new = self.find(old)?;
        self.known.push((old, new));
        Ok(new)
    }

    fn find(&mut self, old: Pair) -> Result<Pair, Error> {
        let (tex, pal) = (text(&old.0), old.1.map(|p| text(&p)));
        // Those of an added model go when that model goes.
        let lent = tex.starts_with("kx");
        if self.sharing == Sharing::Same && !lent {
            return Ok(old);
        }
        let Some(from) = &self.from else {
            return Ok(old);
        };
        let find = |t: &Tex0| {
            Some((
                t.textures.iter().position(|x| x.name == tex)?,
                match &pal {
                    Some(p) => t.palettes.iter().position(|x| x.name == *p)?,
                    None => 0,
                },
            ))
        };
        // The game draws a name its set lacks in plain colours. So will it
        // for the copy.
        let Some((i, p)) = find(&from.set) else {
            return Ok(old);
        };
        let picture = from
            .set
            .decode_with(i, p)
            .ok_or_else(|| Error::Refused(format!("texture {tex} does not read")))?;
        let info = &from.set.textures[i];
        if self.sharing == Sharing::Match && !lent {
            let block = self.set.write();
            let there = Tex0::parse(&block);
            let same = there.as_ref().and_then(|t| {
                let (j, q) = find(t)?;
                let x = &t.textures[j];
                let alike = (x.width, x.height, x.format, x.color0)
                    == (info.width, info.height, info.format, info.color0);
                Some(alike && t.decode_with(j, q)?.pixels == picture.pixels)
            });
            if same == Some(true) {
                return Ok(old);
            }
        }
        let mut own = indexed(from, i, p, &picture.pixels, &tex)?;
        let base = tex
            .strip_prefix("kx")
            .and_then(|t| t.split_once('_'))
            .map_or(tex.as_str(), |(_, t)| t);
        let head = format!("kx{}_", self.id);
        // Sixteen bytes, three of them for the palette's ending.
        let room = 13 - head.len();
        let fresh = (0..1000)
            .map(|n| {
                let end = if n == 0 { String::new() } else { n.to_string() };
                let keep: String = base.chars().take(room - end.len().min(room)).collect();
                format!("{head}{keep}{end}")
            })
            .find(|n| !self.set.has(n) && !self.set.has(&format!("{n}_pl")))
            .ok_or_else(|| Error::Refused("the texture set is full".into()))?;
        let palette = format!("{fresh}_pl");
        own.name = fresh.clone();
        own.palette = palette.clone();
        self.set.add(&own).map_err(Error::Refused)?;
        self.added += 1;
        Ok((name(&fresh), Some(name(&palette))))
    }
}

/// A texture in a format `TexSet::add` takes, the same picture to the
/// pixel.
fn indexed(from: &Source, i: usize, p: usize, rgba: &[u8], label: &str) -> Result<TexOut, Error> {
    let t = &from.set.textures[i];
    let mut out = TexOut {
        name: String::new(),
        palette: String::new(),
        width: t.width,
        height: t.height,
        format: match t.format {
            Format::Pal4 => Format::Pal16,
            f => f,
        },
        color0: t.color0,
        pixels: Vec::new(),
        colors: Vec::new(),
    };
    let texels = from.texels(i);
    match t.format {
        Format::Pal4 => {
            out.pixels = texels
                .iter()
                .flat_map(|b| [b & 3, b >> 2 & 3, b >> 4 & 3, b >> 6])
                .collect();
        }
        Format::Pal16 => out.pixels = texels.iter().flat_map(|b| [b & 15, b >> 4]).collect(),
        Format::Pal256 | Format::A3i5 | Format::A5i3 => out.pixels = texels.to_vec(),
        _ => {
            // Each pixel's colour, when 255 and a clear one hold them all.
            out.color0 = true;
            out.colors.push(0);
            for c in rgba.as_chunks::<4>().0.iter() {
                if c[3] == 0 {
                    out.pixels.push(0);
                    continue;
                }
                let v = (0..3).fold(0, |v, k| v | (c[k] as u16 >> 3) << (k * 5));
                let at = match out.colors[1..].iter().position(|&x| x == v) {
                    Some(at) => at + 1,
                    None => {
                        out.colors.push(v);
                        out.colors.len() - 1
                    }
                };
                if at > 255 {
                    return refuse(format!(
                        "Texture {label} has more than 255 colors, which a building set cannot hold."
                    ));
                }
                out.pixels.push(at as u8);
            }
            out.format = if out.colors.len() > 16 {
                Format::Pal256
            } else {
                Format::Pal16
            };
            out.colors.resize(out.format.colors(), 0);
            return Ok(out);
        }
    }
    let count = t.format.colors();
    out.colors = from
        .colors(p, count * 2)
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    out.colors.resize(out.format.colors(), 0);
    Ok(out)
}

/// The model file under another name, with its textures as `bring` says.
fn file(old: &[u8], label: &str, bring: &mut Bring) -> Result<Vec<u8>, Error> {
    let bad = || Error::Refused("this model is laid out in a way kenon cannot copy".into());
    let mdl = container_block(old, b"MDL0").ok_or_else(bad)?;
    let (names, records, _) = read_dictionary(mdl, 8).ok_or_else(bad)?;
    let [record] = records.as_slice() else {
        return refuse("This file holds several models. Copy one from a file of its own.");
    };
    let at = rd32(record, 0).ok_or_else(bad)?;
    let mut model = mdl.get(at..).and_then(Resource::parse).ok_or_else(bad)?;
    let mut mats = model.materials().ok_or_else(bad)?;
    let was = mats.clone();
    let mut changed = false;
    for i in 0..mats.names.len() {
        if let Some(pair) = was.pair(i) {
            let new = bring.pair(pair)?;
            if new != pair {
                mats.set_pair(i, new.0, new.1);
                changed = true;
            }
        }
    }
    if changed {
        model.set_materials(&mats);
    }
    let label = if label.is_empty() {
        names[0]
    } else {
        name(label)
    };
    let head = dictionary(&[label], &[vec![0; 4]]).len() + 8;
    let mut block = b"MDL0\0\0\0\0".to_vec();
    block.extend(dictionary(
        &[label],
        &[(head as u32).to_le_bytes().to_vec()],
    ));
    block.extend(model.write());
    let end = block.len();
    wr32(&mut block, 4, end);
    let version = rd16(old, 6).ok_or_else(bad)?;
    Ok(container(b"BMD0", version, &[block]))
}

/// The record with another id, its animations naming the textures the copy
/// has.
fn record(old: &[u8], id: u16, bring: &mut Bring) -> Result<Vec<u8>, Error> {
    let bad = || Error::Refused("the model's record in its set does not read".into());
    let mut out = old.get(..0x24).ok_or_else(bad)?.to_vec();
    wr16(&mut out, 0, id as usize);
    let at: Vec<usize> = (0..4)
        .filter_map(|k| rd32(old, 0x14 + k * 4))
        .filter(|&v| v != u32::MAX as usize)
        .map(|v| v + 0x10)
        .collect();
    let first = at.iter().copied().min().unwrap_or(old.len());
    out.extend(old.get(0x24..first).ok_or_else(bad)?);
    let mut done: Vec<(usize, usize)> = Vec::new();
    // In the order they stand in, each up to the next.
    let mut order = at.clone();
    order.sort_unstable();
    order.dedup();
    for (i, &from) in order.iter().enumerate() {
        let to = order.get(i + 1).copied().unwrap_or(old.len());
        done.push((from, out.len()));
        let anim = old.get(from..to).ok_or_else(bad)?;
        out.extend(if anim.starts_with(b"BTP0") {
            pattern(anim, bring)?
        } else {
            anim.to_vec()
        });
    }
    for k in 0..4 {
        let v = rd32(old, 0x14 + k * 4).ok_or_else(bad)?;
        if let Some((_, new)) = done.iter().find(|(from, _)| *from == v.wrapping_add(0x10)) {
            wr32(&mut out, 0x14 + k * 4, new - 0x10);
        }
    }
    Ok(out)
}

/// A texture pattern animation with the copy's texture names. Each texture
/// and palette it shows together become one entry of both name lists.
fn pattern(old: &[u8], bring: &mut Bring) -> Result<Vec<u8>, Error> {
    let bad = || Error::Refused("a texture animation of the model does not read".into());
    let size = rd32(old, 8).ok_or_else(bad)?;
    let block = rd32(old, 0x10).ok_or_else(bad)?;
    if rd16(old, 0x0E) != Some(1) || size > old.len() {
        return Err(bad());
    }
    let mut out = old[..size].to_vec();
    let (_, records, _) = read_dictionary(old, block + 8).ok_or_else(bad)?;
    if records.len() != 1 {
        return Err(bad());
    }
    let anim = block + rd32(&records[0], 0).ok_or_else(bad)?;
    let count = *old.get(anim + 6).ok_or_else(bad)? as usize;
    let palettes = *old.get(anim + 7).ok_or_else(bad)? as usize;
    let names = |at: usize, n: usize| -> Option<Vec<Name>> {
        let at = anim + rd16(old, anim + at)?;
        (0..n)
            .map(|i| old.get(at + i * 16..at + i * 16 + 16)?.try_into().ok())
            .collect()
    };
    let tex = names(8, count).ok_or_else(bad)?;
    let pal = names(10, palettes).ok_or_else(bad)?;
    let (_, tracks, _) = read_dictionary(old, anim + 0x0C).ok_or_else(bad)?;
    let mut pairs: Vec<(Pair, Pair)> = Vec::new();
    for t in &tracks {
        let (n, at) = (rd16(t, 0).ok_or_else(bad)?, rd16(t, 6).ok_or_else(bad)?);
        for i in 0..n {
            let at = anim + at + i * 4 + 2;
            let [a, b] = *old.get(at..at + 2).ok_or_else(bad)? else {
                return Err(bad());
            };
            let old_pair = (
                *tex.get(a as usize).ok_or_else(bad)?,
                Some(*pal.get(b as usize).ok_or_else(bad)?),
            );
            let k = match pairs.iter().position(|(o, _)| *o == old_pair) {
                Some(k) => k,
                None => {
                    pairs.push((old_pair, bring.pair(old_pair)?));
                    pairs.len() - 1
                }
            };
            out[at] = k as u8;
            out[at + 1] = k as u8;
        }
    }
    if pairs.iter().all(|(o, n)| o == n) {
        return Ok(old.to_vec());
    }
    if pairs.len() > 0xFF {
        return Err(bad());
    }
    out[anim + 6] = pairs.len() as u8;
    out[anim + 7] = pairs.len() as u8;
    for (field, names) in [
        (8, pairs.iter().map(|p| p.1 .0).collect::<Vec<_>>()),
        (10, pairs.iter().filter_map(|p| p.1 .1).collect()),
    ] {
        let at = u16::try_from(out.len() - anim).map_err(|_| bad())?;
        wr16(&mut out, anim + field, at as usize);
        out.extend(names.concat());
    }
    let grown = out.len() - size;
    let v = rd32(old, block + 4).ok_or_else(bad)?;
    wr32(&mut out, 8, size + grown);
    wr32(&mut out, block + 4, v + grown);
    Ok(out)
}

/// The record of a model that stands still.
fn still() -> Vec<u8> {
    let mut d = vec![0, 0, 0, 0, 0xFF, 0xFF, 0, 0, 0, 0, 0, 0, 0xFF, 0xFF, 0, 0];
    d.extend([0; 4]);
    d.extend([0xFF; 16]);
    d
}

/// A set with one more model.
pub struct Grown {
    pub set: Vec<u8>,
    /// The texture member (BTX0).
    pub textures: Vec<u8>,
    /// How many textures came along.
    pub added: usize,
}

/// Adds a copy of a model behind the others of a set, as model `id`.
/// `label` empty keeps its name.
pub fn grow(
    set: &[u8],
    textures: &[u8],
    from: From,
    id: u16,
    label: &str,
    sharing: Sharing,
    beside: Option<u16>,
) -> Result<Grown, Error> {
    let old = BuildingSet::parse(set)
        .ok_or_else(|| Error::Refused("this model set does not read".into()))?;
    if old.len() >= MAX_MODELS {
        return refuse("This set is full. Remove an added model first.");
    }
    let bad = || Error::Refused("the textures of this model set do not read".into());
    let mut tex = container_block(textures, b"TEX0")
        .and_then(TexSet::parse)
        .ok_or_else(bad)?;
    let (record, file, added) = {
        let mut bring = Bring {
            from: from.textures.and_then(|block| {
                let set = Tex0::parse(block)?;
                Some(Source { set, block })
            }),
            set: &mut tex,
            sharing,
            id,
            known: Vec::new(),
            added: 0,
        };
        let file = file(from.file, label, &mut bring)?;
        let still = still();
        let mut rec = record(from.record.unwrap_or(&still), id, &mut bring)?;
        if let Some(b) = beside {
            wr16(&mut rec, 4, b as usize);
        }
        (rec, file, bring.added)
    };
    // Tag, twice the count, then where the records, the files and the end
    // are.
    let n = old.len();
    let at = |i: usize| rd32(set, 4 + i * 4).unwrap_or(0);
    let mut parts: Vec<&[u8]> = (0..2 * n).map(|i| &set[at(i)..at(i + 1)]).collect();
    parts.insert(n, &record);
    parts.push(&file);
    let mut b = set[..4].to_vec();
    b[2] = parts.len() as u8;
    let mut to = 4 + (parts.len() + 1) * 4;
    for p in &parts {
        b.extend((to as u32).to_le_bytes());
        to += p.len();
    }
    b.extend((to as u32).to_le_bytes());
    b.extend(parts.concat());
    Ok(Grown {
        set: b,
        textures: container(b"BTX0", rd16(textures, 6).unwrap_or(1), &[tex.write()]),
        added,
    })
}

/// Model `i` of a set, as `grow` takes it.
pub fn of_set<'a>(set: &'a [u8], textures: &'a [u8], i: usize) -> Option<From<'a>> {
    let n = *set.get(2)? as usize / 2;
    let part = |i: usize| set.get(rd32(set, 4 + i * 4)?..rd32(set, 8 + i * 4)?);
    (i < n).then_some(From {
        file: part(n + i)?,
        record: Some(part(i)?),
        textures: container_block(textures, b"TEX0"),
    })
}

/// The id of the model that stands with a record's own.
fn second(record: &[u8]) -> Option<u16> {
    let id = rd16(record, 4)? as u16;
    (id != NONE).then_some(id)
}

/// What became of a copy.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Copied {
    /// The id map objects use.
    pub id: u16,
    pub index: usize,
    /// Where its file starts in the member.
    pub at: usize,
    /// How many textures came along.
    pub textures: usize,
    /// The name of a second model (a door) that had to come along.
    pub beside: Option<String>,
    pub notes: Vec<String>,
}

/// Copies the model at `at` of a member into a building set as a new model.
pub fn copy(
    bridge: &Bridge,
    from: Member,
    at: usize,
    to: Member,
    label: &str,
    own: bool,
) -> Result<Copied, Error> {
    let label = label.trim();
    if label.is_empty() || label.len() > 16 || !label.bytes().all(|c| c.is_ascii_graphic()) {
        return refuse("The name needs 1 to 16 letters, digits or signs, without spaces.");
    }
    let Some(to_tex) = texture_archive(to.arc) else {
        return refuse("New models go into a building set.");
    };
    let to_tex = Member {
        arc: to_tex,
        index: to.index,
    };
    let bytes = bridge.member(from)?;
    let from_set = BuildingSet::parse(&bytes).filter(|_| texture_archive(from.arc).is_some());
    let mut own_textures = Vec::new();
    let mut second_id = None;
    let source = match (&from_set, texture_archive(from.arc)) {
        (Some(set), Some(arc)) => {
            own_textures = bridge.member(Member {
                arc,
                index: from.index,
            })?;
            let i = (0..set.len())
                .find(|&i| set.at(i) == at)
                .ok_or_else(|| Error::Missing(format!("model at {at}")))?;
            let m = of_set(&bytes, &own_textures, i)
                .ok_or_else(|| Error::Refused("this model set does not read".into()))?;
            second_id = m.record.and_then(second);
            m
        }
        _ => {
            let size = rd32(&bytes, at + 8).unwrap_or(0);
            let file = bytes
                .get(at..at + size)
                .ok_or_else(|| Error::Missing(format!("model at {at}")))?;
            From {
                file,
                record: None,
                textures: find_tex0(file).into_iter().next(),
            }
        }
    };
    let sharing = if own {
        Sharing::Own
    } else if from == to {
        Sharing::Same
    } else {
        Sharing::Match
    };
    let before = (bridge.member(to)?, bridge.member(to_tex)?);
    let none = || Error::Refused("Every model id is in use.".into());
    let mut brought = 0;
    let mut beside = None;
    let mut beside_id = None;
    let back = |e: Error| -> Error {
        let undo = crate::catalog::write_member(bridge, to_tex, &before.1)
            .and_then(|()| crate::catalog::write_member(bridge, to, &before.0));
        undo.err().unwrap_or(e)
    };
    // Its door, when the other set has none of that id.
    if let (Some(second), Some(set), false) = (second_id, &from_set, from == to) {
        let there = BuildingSet::parse(&before.0)
            .ok_or_else(|| Error::Refused("this model set does not read".into()))?;
        let has = from.arc == to.arc && (0..there.len()).any(|i| there.id(i) == second);
        let door = (0..set.len()).find(|&i| set.id(i) == second);
        if let (false, Some(i)) = (has, door) {
            // An id is one model within its archive.
            let id = if from.arc == to.arc {
                second
            } else {
                free_id(bridge)?.ok_or_else(none)?
            };
            let m = of_set(&bytes, &own_textures, i)
                .ok_or_else(|| Error::Refused("this model set does not read".into()))?;
            let g = grow(&before.0, &before.1, m, id, "", sharing, None)?;
            store(bridge, to, to_tex, &g, &before.1)?;
            brought += g.added;
            beside_id = Some(id);
            beside = crate::nsbmd::parse(set.file(i)).map(|m| m.name);
        }
    }
    let made = (|| {
        let id = free_id(bridge)?.ok_or_else(none)?;
        let (set, tex) = (bridge.member(to)?, bridge.member(to_tex)?);
        let g = grow(&set, &tex, source, id, label, sharing, beside_id)?;
        store(bridge, to, to_tex, &g, &tex)?;
        Ok((id, g))
    })();
    let (id, g) = match made {
        Ok(v) => v,
        Err(e) if beside_id.is_some() => return Err(back(e)),
        Err(e) => return Err(e),
    };
    let mut notes = Vec::new();
    for (what, size, arc) in [
        ("models", g.set.len(), to.arc),
        ("textures", g.textures.len(), to_tex.arc),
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
    let set = BuildingSet::parse(&g.set)
        .ok_or_else(|| Error::Refused("this model set does not read".into()))?;
    let index = set.len() - 1;
    Ok(Copied {
        id,
        index,
        at: set.at(index),
        textures: brought + g.added,
        beside,
        notes,
    })
}

/// A building set a model can go into.
#[derive(Debug, Clone, Serialize)]
pub struct Set {
    pub arc: u16,
    pub index: usize,
    /// The places that take their buildings from it.
    pub places: Vec<String>,
}

/// The building sets maps use, those outdoors first.
pub fn sets(bridge: &Bridge) -> Result<Vec<Set>, Error> {
    let mut out = Vec::new();
    for arc in [229, 230] {
        for (index, places) in crate::meshedit::set_places(bridge, arc)? {
            out.push(Set { arc, index, places });
        }
    }
    Ok(out)
}

/// Puts a part of a model into another one, at the place it has in its own,
/// hanging on the joint of part `host`. Returns how many textures came
/// along.
pub fn put_part(
    bridge: &Bridge,
    from: (Member, usize, usize),
    to: (Member, usize, usize),
) -> Result<usize, Error> {
    let ((from, from_at, shape), (to, at, host)) = (from, to);
    let source = bridge.member(from)?;
    let part = crate::meshedit::loose(&source, from_at, shape)?;
    let (material, pair) = crate::meshedit::material(&source, from_at, part.material)?;
    let set_of = |m: Member| {
        texture_archive(m.arc).map(|arc| Member {
            arc,
            index: m.index,
        })
    };
    // The set's textures, or the ones in the file itself.
    let own = match set_of(from) {
        Some(m) => bridge.member(m)?,
        None => source.get(from_at..).unwrap_or(&[]).to_vec(),
    };
    let target = bridge.member(to)?;
    let grafted = |pair| crate::meshedit::graft(&target, at, host, &part, material, pair);
    let Some(pair) = pair.filter(|_| from != to) else {
        crate::catalog::write_member(bridge, to, &grafted(pair)?)?;
        return Ok(0);
    };
    let (id, holder) = match set_of(to) {
        Some(m) => {
            let set = BuildingSet::parse(&target)
                .ok_or_else(|| Error::Refused("this model set does not read".into()))?;
            let i = (0..set.len()).find(|&i| set.at(i) == at);
            (i.map_or(0, |i| set.id(i)), Some(m))
        }
        None => (0, None),
    };
    let there = match holder {
        Some(m) => bridge.member(m)?,
        None => target.clone(),
    };
    let Some(mut tex) = container_block(&there, b"TEX0").and_then(TexSet::parse) else {
        return refuse("This model takes its textures from another file, so kenon cannot add one.");
    };
    let mut bring = Bring {
        from: container_block(&own, b"TEX0").and_then(|block| {
            let set = Tex0::parse(block)?;
            Some(Source { set, block })
        }),
        set: &mut tex,
        sharing: if set_of(from) == holder && holder.is_some() {
            Sharing::Same
        } else {
            Sharing::Match
        },
        id,
        known: Vec::new(),
        added: 0,
    };
    let pair = bring.pair(pair)?;
    let added = bring.added;
    let mut new = grafted(Some(pair))?;
    match holder {
        Some(m) => {
            let version = rd16(&there, 6).unwrap_or(1);
            let g = Grown {
                set: new,
                textures: container(b"BTX0", version, &[tex.write()]),
                added,
            };
            store(bridge, to, m, &g, &there)?;
        }
        None => {
            if added > 0 {
                let mdl = container_block(&new, b"MDL0").map(<[u8]>::to_vec);
                let (Some(mdl), 0, Some(2)) = (mdl, at, rd16(&new, 0x0E)) else {
                    return refuse("This file is laid out in a way kenon cannot add a texture to.");
                };
                let version = rd16(&new, 6).unwrap_or(2);
                new = container(b"BMD0", version, &[mdl, tex.write()]);
            }
            crate::catalog::write_member(bridge, to, &new)?;
        }
    }
    Ok(added)
}

/// Writes both members, or neither.
fn store(bridge: &Bridge, m: Member, tex: Member, g: &Grown, before: &[u8]) -> Result<(), Error> {
    crate::catalog::write_member(bridge, tex, &g.textures)?;
    if let Err(e) = crate::catalog::write_member(bridge, m, &g.set) {
        crate::catalog::write_member(bridge, tex, before)?;
        return Err(e);
    }
    Ok(())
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
