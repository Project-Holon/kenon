//! Battle sprites made of whole pictures, one per frame: from a GIF, from
//! PNG files, or drawn in kenon.
//!
//! The game's own battle sprites are parts cut from one 256x128 sheet and
//! moved about (rig.rs). Here every different frame is one cell, drawn as
//! one rectangle, and one node plays them in order. The frames are laid on
//! pages of 256x128 under each other. One page is what the game's battle
//! engine (MCSS, aletheia arm9/mcss.c) loads, so a sprite of one page is a
//! plain game file. With more pages the sheet is taller: a cell's `t`
//! counts over all pages, no frame crosses one, and eidos loads the page of
//! the frame shown (`a/0/0/4 pages` in its features list).
//!
//! The front and the back share the slot's two palettes (+18 normal, +19
//! shiny), so both sides, and both colourings, get their 15 colours
//! together. A side that is not given keeps its picture, moved to the new
//! palette.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use crate::blank_sprite::{FEET, MAX_HEIGHT, MAX_WIDTH, SPRITE_ARC, TEMPLATE};
use crate::bridge::{Bridge, Error, Member};
use crate::catalog;
use crate::image::Rgba;
use crate::import::{decode_png, quantize};
use crate::nanr::Nanr;
use crate::ncgr::Ncgr;
use crate::nclr::{bgr555_to_rgba, rgb_to_bgr555, Palette};
use crate::project::Project;
use crate::{lz, nitro, trainer_picture};

/// How long a frame shows when its file does not say, in 60ths of a second.
pub const DEFAULT_TICKS: u16 = 6;
/// The still picture's side: 96x96 for every Pokemon.
const STILL: usize = 96;
/// The game's sheet, in bytes: a taller one has more than one page.
const PAGE_BYTES: usize = MAX_WIDTH as usize * MAX_HEIGHT as usize / 2;

/// The most pages a side can have; eidos refuses more.
pub const MAX_PAGES: usize = 256;

/// One frame as shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub picture: Rgba,
    /// The same frame of the shiny colouring.
    pub shiny: Option<Rgba>,
    /// 60ths of a second.
    pub ticks: u16,
    /// Keeps a picture of its own even when another frame looks the same,
    /// so each can be drawn on (a blank or duplicated frame).
    pub own: bool,
}

/// One side of a Pokemon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Side {
    pub frames: Vec<Frame>,
    /// How far above the ground its lowest pixel sits.
    pub lift: i16,
}

/// What [`apply`] did.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Applied {
    /// Colours the pictures had, and how many the palette holds.
    pub colors: usize,
    pub kept_colors: usize,
    /// Drawn pixels left out of the still pictures, which are 96x96.
    pub still_cut: usize,
    /// The sheets have more pages than the game's own engine loads.
    pub paged: bool,
}

fn format(e: impl std::fmt::Display) -> Error {
    Error::Format(e.to_string())
}

/// The frames of picture files: a GIF gives all of its frames, a PNG one.
pub fn read_files(paths: &[impl AsRef<Path>]) -> Result<Vec<Frame>, Error> {
    let mut out = Vec::new();
    for path in paths {
        let path = path.as_ref();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let bytes =
            std::fs::read(path).map_err(|e| format(format!("could not read {name}: {e}")))?;
        let frames = if bytes.starts_with(b"GIF8") {
            decode_gif(&bytes)
        } else {
            decode_png(&bytes).map(|picture| {
                vec![Frame {
                    picture,
                    shiny: None,
                    ticks: DEFAULT_TICKS,
                    own: false,
                }]
            })
        };
        out.extend(frames.map_err(|e| match e {
            Error::Format(e) => format(format!("{name}: {e}")),
            e => e,
        })?);
    }
    Ok(out)
}

/// The frames of a GIF as a player shows them: each laid over what the
/// frames before it left. A delay under 2 hundredths of a second plays as
/// 10, as browsers do.
pub fn decode_gif(bytes: &[u8]) -> Result<Vec<Frame>, Error> {
    let bad = |e: gif::DecodingError| format(format!("not a GIF: {e}"));
    let mut options = gif::DecodeOptions::new();
    options.set_color_output(gif::ColorOutput::RGBA);
    let mut reader = options.read_info(bytes).map_err(bad)?;
    let (w, h) = (reader.width() as usize, reader.height() as usize);
    let mut canvas = Rgba::new(w, h);
    let mut out = Vec::new();
    // Times are rounded from the start, so a long GIF does not drift.
    let (mut centis, mut ticks) = (0u64, 0u64);
    while let Some(f) = reader.read_next_frame().map_err(bad)? {
        let before = (f.dispose == gif::DisposalMethod::Previous).then(|| canvas.clone());
        let (fw, fh) = (f.width as usize, f.height as usize);
        let (left, top) = (f.left as usize, f.top as usize);
        let inside = |i: usize| {
            let (x, y) = (left + i % fw, top + i / fw);
            (x < w && y < h).then_some((y * w + x) * 4)
        };
        for (i, p) in f.buffer.as_chunks::<4>().0.iter().enumerate().take(fw * fh) {
            if let (Some(at), 128..) = (inside(i), p[3]) {
                canvas.pixels[at..at + 4].copy_from_slice(p);
            }
        }
        centis += if f.delay < 2 { 10 } else { f.delay as u64 };
        let end = (centis * 60 + 50) / 100;
        out.push(Frame {
            picture: canvas.clone(),
            shiny: None,
            ticks: (end - ticks).clamp(1, u16::MAX as u64) as u16,
            own: false,
        });
        ticks = end;
        match f.dispose {
            gif::DisposalMethod::Background => {
                for at in (0..fw * fh).filter_map(inside) {
                    canvas.pixels[at..at + 4].fill(0);
                }
            }
            gif::DisposalMethod::Previous => canvas = before.unwrap(),
            _ => {}
        }
    }
    if out.is_empty() {
        return Err(format("the GIF has no frames"));
    }
    Ok(out)
}

/// The frames of one side as the slot has them now, to go on from: the
/// parts of a game sprite come out as whole pictures.
pub fn read(bridge: &Bridge, slot: usize, back: bool) -> Result<Side, Error> {
    let side = 20 * slot + if back { 9 } else { 0 };
    let play = |pal: usize| {
        let parts: Vec<String> = [side + 2, 20 * slot + pal, side + 4, side + 5, side + 6]
            .iter()
            .map(|m| format!("{SPRITE_ARC}:{m}"))
            .collect();
        bridge.rig(&parts.iter().map(String::as_str).collect::<Vec<_>>())
    };
    let (normal, shiny) = (play(18)?, play(19)?);
    let header = member(bridge, side + 8)?;
    let bottom = nitro::read_u16(&header, 10).map_err(format)? as i16;
    // Frames that look the same but come from other places of the sheet
    // were made to be drawn on one by one.
    let own = |i: usize| {
        (0..normal.frames.len())
            .any(|j| normal.frames[j] == normal.frames[i] && normal.maps[j] != normal.maps[i])
    };
    let whole = is_flipbook(bridge, side)?;
    Ok(Side {
        frames: (0..normal.frames.len())
            .map(|i| Frame {
                picture: normal.frames[i].clone(),
                shiny: Some(shiny.frames[i].clone()),
                ticks: normal.durations[i].clamp(1, u16::MAX as u32) as u16,
                own: whole && own(i),
            })
            .collect(),
        lift: FEET - bottom,
    })
}

/// Whether a side is one node of whole pictures, as [`apply`] writes it.
fn is_flipbook(bridge: &Bridge, side: usize) -> Result<bool, Error> {
    let rig = crate::rig::Nmcr::parse(&member(bridge, side + 6)?).map_err(format)?;
    Ok(rig.groups.len() == 1 && rig.groups[0].len() == 1)
}

fn member(bridge: &Bridge, index: usize) -> Result<Vec<u8>, Error> {
    bridge.member(Member {
        arc: SPRITE_ARC,
        index,
    })
}

/// A colour in both colourings, as the DS keeps it.
type Pair = (u16, u16);

/// A picture as colour pairs; None is clear.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Pic {
    width: usize,
    height: usize,
    pixels: Vec<Option<Pair>>,
}

impl Pic {
    fn of(frame: &Frame) -> Pic {
        let color = |p: &[u8]| rgb_to_bgr555(p[0], p[1], p[2]);
        let shiny = |i: usize| {
            let p = frame.shiny.as_ref()?.pixels.get(i * 4..i * 4 + 4)?;
            (p[3] >= 128).then(|| color(p))
        };
        Pic {
            width: frame.picture.width,
            height: frame.picture.height,
            pixels: frame
                .picture
                .pixels
                .as_chunks::<4>()
                .0
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    let c = color(p);
                    (p[3] >= 128).then(|| (c, shiny(i).unwrap_or(c)))
                })
                .collect(),
        }
    }

    /// The box around the drawn pixels: left, top, right, bottom.
    fn drawn(&self) -> Option<[usize; 4]> {
        let mut b: Option<[usize; 4]> = None;
        for (i, _) in self.pixels.iter().enumerate().filter(|(_, p)| p.is_some()) {
            let (x, y) = (i % self.width, i / self.width);
            let [l, t, r, d] = b.unwrap_or([x, y, x + 1, y + 1]);
            b = Some([l.min(x), t.min(y), r.max(x + 1), d.max(y + 1)]);
        }
        b
    }

    fn crop(&self, [l, t, r, b]: [usize; 4]) -> Pic {
        Pic {
            width: r - l,
            height: b - t,
            pixels: (t..b)
                .flat_map(|y| self.pixels[y * self.width + l..y * self.width + r].iter())
                .copied()
                .collect(),
        }
    }
}

fn join(a: Option<[usize; 4]>, b: Option<[usize; 4]>) -> Option<[usize; 4]> {
    match (a, b) {
        (Some(a), Some(b)) => Some([
            a[0].min(b[0]),
            a[1].min(b[1]),
            a[2].max(b[2]),
            a[3].max(b[3]),
        ]),
        _ => a.or(b),
    }
}

/// A side ready to be laid out: its different pictures, and the order and
/// time they show in.
struct Book {
    pics: Vec<Pic>,
    play: Vec<(u16, u16)>,
    width: usize,
    height: usize,
    /// The box around everything it draws.
    drawn: [usize; 4],
    lift: i16,
}

fn book(side: &Side) -> Result<Book, Error> {
    let first = side.frames.first().ok_or_else(|| format("no frames"))?;
    let size = (first.picture.width, first.picture.height);
    for (i, f) in side.frames.iter().enumerate() {
        for p in std::iter::once(&f.picture).chain(&f.shiny) {
            if (p.width, p.height) != size {
                return Err(format(format!(
                    "Frame {} is {} x {}, the first one {} x {}. All frames need one size.",
                    i + 1,
                    p.width,
                    p.height,
                    size.0,
                    size.1
                )));
            }
        }
    }
    let mut all: Vec<Pic> = side.frames.iter().map(Pic::of).collect();
    let mut drawn = all.iter().map(Pic::drawn).fold(None, join);
    let (mut width, mut height) = size;
    // A canvas past the sheet is cut to what it draws; nothing is scaled.
    if let (true, Some(b)) = (
        width > MAX_WIDTH as usize || height > MAX_HEIGHT as usize,
        drawn,
    ) {
        all = all.iter().map(|p| p.crop(b)).collect();
        (width, height) = (b[2] - b[0], b[3] - b[1]);
        drawn = Some([0, 0, width, height]);
    }
    if width == 0 || height == 0 || width > MAX_WIDTH as usize || height > MAX_HEIGHT as usize {
        return Err(format(format!(
            "The picture is {width} x {height}. The largest size is {MAX_WIDTH} x {MAX_HEIGHT}."
        )));
    }
    let mut pics = Vec::new();
    let mut seen: HashMap<Pic, u16> = HashMap::new();
    let mut play: Vec<(u16, u16)> = Vec::new();
    for (pic, f) in all.into_iter().zip(&side.frames) {
        let next = pics.len();
        let id = match seen.get(&pic) {
            Some(&id) if !f.own => id,
            _ => {
                let id = u16::try_from(next).map_err(|_| format("too many frames"))?;
                pics.push(pic.clone());
                seen.insert(pic, id);
                id
            }
        };
        let ticks = f.ticks.max(1);
        match play.last_mut() {
            Some((last, t)) if *last == id && t.checked_add(ticks).is_some() => *t += ticks,
            _ => play.push((id, ticks)),
        }
    }
    let total: u32 = play.iter().map(|p| p.1 as u32).sum();
    if total > u16::MAX as u32 || play.len() > u16::MAX as usize {
        return Err(format("The animation is longer than 18 minutes."));
    }
    Ok(Book {
        pics,
        play,
        width,
        height,
        drawn: drawn.unwrap_or([0, 0, width, height]),
        lift: side.lift,
    })
}

/// The sheets of a side that keeps its picture (still and battle, male and
/// female): member and file.
fn kept_sheets(bridge: &Bridge, side: usize) -> Result<Vec<(usize, Vec<u8>)>, Error> {
    let mut out = Vec::new();
    for m in side..side + 4 {
        let file = member(bridge, m)?;
        if !file.is_empty() {
            out.push((m, file));
        }
    }
    Ok(out)
}

/// The slot's 15 colours for all the pictures, and what each pair becomes.
struct Colors {
    normal: Vec<u16>,
    shiny: Vec<u16>,
    index: HashMap<Pair, u8>,
}

/// The new pictures come first: the side that stays only gets the slots they
/// leave free, and the nearest colour for the rest.
fn colors(weights: &BTreeMap<Pair, u32>, kept: &BTreeMap<Pair, u32>) -> Colors {
    let dist = |a: u16, b: u16| -> i32 {
        let (a, b) = (bgr555_to_rgba(a), bgr555_to_rgba(b));
        (0..3).map(|i| (a[i] as i32 - b[i] as i32).pow(2)).sum()
    };
    let mut slots: Vec<Pair> = if weights.len() <= 15 {
        weights.keys().copied().collect()
    } else {
        let mut normals: BTreeMap<u16, u32> = BTreeMap::new();
        for (&(n, _), &w) in weights {
            *normals.entry(n).or_default() += w;
        }
        let hist: Vec<(u16, u32)> = normals.into_iter().collect();
        let picked = quantize(&hist, 15);
        // Each slot's shiny colour is the one most of its pixels have.
        let mut votes: Vec<BTreeMap<u16, u32>> = vec![BTreeMap::new(); picked.len()];
        for (&(n, s), &w) in weights {
            let at = (0..picked.len())
                .min_by_key(|&i| dist(picked[i], n))
                .unwrap_or(0);
            *votes[at].entry(s).or_default() += w;
        }
        picked
            .iter()
            .zip(votes)
            .map(|(&n, v)| {
                let s = v
                    .into_iter()
                    .max_by_key(|&(c, w)| (w, std::cmp::Reverse(c)));
                (n, s.map_or(n, |s| s.0))
            })
            .collect()
    };
    while slots.len() < 15 {
        // The kept colour that is the furthest off, by its pixels.
        let off = |&(n, s): &Pair| {
            slots
                .iter()
                .map(|t| (dist(t.0, n) + dist(t.1, s)) as u64)
                .min()
                .unwrap_or(1 << 20)
        };
        let next = kept.iter().map(|(p, &w)| (off(p) * w as u64, *p)).max();
        match next {
            Some((cost, p)) if cost > 0 => slots.push(p),
            _ => break,
        }
    }
    let index = weights
        .keys()
        .chain(kept.keys())
        .map(|&(n, s)| {
            let i = (0..slots.len())
                .min_by_key(|&i| (dist(slots[i].0, n), dist(slots[i].1, s)))
                .unwrap_or(0);
            ((n, s), i as u8 + 1)
        })
        .collect();
    Colors {
        normal: slots.iter().map(|s| s.0).collect(),
        shiny: slots.iter().map(|s| s.1).collect(),
        index,
    }
}

/// Gives a slot (a Pokemon or a form) animated battle sprites. A side that
/// is None keeps its own.
pub fn apply(
    bridge: &Bridge,
    slot: usize,
    front: Option<&Side>,
    back: Option<&Side>,
) -> Result<Applied, Error> {
    if front.is_none() && back.is_none() {
        return Err(format("no frames"));
    }
    let base = 20 * slot;
    let books = [
        front.map(book).transpose()?.map(|b| (base, b)),
        back.map(book).transpose()?.map(|b| (base + 9, b)),
    ];
    let mut weights: BTreeMap<Pair, u32> = BTreeMap::new();
    for (_, b) in books.iter().flatten() {
        for p in b.pics.iter().flat_map(|p| &p.pixels).flatten() {
            *weights.entry(*p).or_default() += 1;
        }
    }
    // The side that stays, in the colours it has now.
    let mut kept_weights: BTreeMap<Pair, u32> = BTreeMap::new();
    let pal_files = [member(bridge, base + 18)?, member(bridge, base + 19)?];
    let mut pals = Vec::new();
    for f in &pal_files {
        let p = Palette::parse(f).map_err(format)?;
        if p.colors.len() < 16 {
            return Err(format("the palette has fewer than 16 colors"));
        }
        pals.push(p.colors);
    }
    let mut kept = Vec::new();
    for (i, side) in [base, base + 9].into_iter().enumerate() {
        if books[i].is_none() {
            kept.extend(kept_sheets(bridge, side)?);
        }
    }
    let old = |v: u8| (pals[0][v as usize], pals[1][v as usize]);
    for (_, file) in &kept {
        for b in Ncgr::parse(file).map_err(format)?.data {
            for v in [b & 15, b >> 4] {
                if v != 0 {
                    *kept_weights.entry(old(v)).or_default() += 1;
                }
            }
        }
    }
    let new = colors(&weights, &kept_weights);

    // Everything is made before anything is written.
    let mut out: Vec<(usize, Vec<u8>)> = Vec::new();
    for (m, file) in kept {
        let mut to = [0u8; 16];
        for (v, t) in to.iter_mut().enumerate().skip(1) {
            *t = new.index.get(&old(v as u8)).copied().unwrap_or(0);
        }
        let data: Vec<u8> = Ncgr::parse(&file)
            .map_err(format)?
            .data
            .iter()
            .map(|b| to[(b & 15) as usize] | to[(b >> 4) as usize] << 4)
            .collect();
        out.push((m, Ncgr::with_data(&file, &data).map_err(format)?));
    }
    let mut applied = Applied {
        colors: weights.len(),
        kept_colors: weights.len().min(15),
        still_cut: 0,
        paged: false,
    };
    for (side, b) in books.iter().flatten() {
        let game = |k: usize| {
            bridge.game_member(Member {
                arc: SPRITE_ARC,
                index: 20 * TEMPLATE + side - base + k,
            })
        };
        let (still, cut) = still(&game(0)?, b, &new)?;
        let (sheet, spots) = sheet(&game(2)?, b, &new)?;
        applied.still_cut += cut;
        applied.paged |= sheet.len() > PAGE_BYTES + 256;
        out.push((*side, still));
        out.push((side + 1, Vec::new()));
        out.push((side + 2, sheet));
        out.push((side + 3, Vec::new()));
        out.push((side + 4, cells(b, &spots)));
        out.push((side + 5, timeline(&game(5)?, b"RNAN", &b.play)?));
        out.push((side + 6, node(&game(6)?, b)?));
        // One entry as long as the whole loop, so both start over together
        // (the game's own sprites give it a multiple of their loop).
        let total = b.play.iter().map(|p| p.1).sum();
        out.push((side + 7, timeline(&game(7)?, b"RAMN", &[(0, total)])?));
        out.push((
            side + 8,
            header(b, &spots, floats(&member(bridge, side + 8)?)),
        ));
    }
    for (k, list) in [(18, &new.normal), (19, &new.shiny)] {
        let mut all = pals[k - 18].clone();
        all[1..=list.len()].copy_from_slice(list);
        all[list.len() + 1..16].fill(0);
        out.push((
            base + k,
            Palette::with_colors(&pal_files[k - 18], &all).map_err(format)?,
        ));
    }
    let project = catalog::project_of(bridge)?;
    for (index, bytes) in out {
        let m = Member {
            arc: SPRITE_ARC,
            index,
        };
        if !bytes.is_empty() {
            catalog::write_member(bridge, m, &bytes)?;
        } else if !member(bridge, index)?.is_empty() {
            project
                .write_member(SPRITE_ARC, index, &bytes)
                .map_err(|e| Error::Missing(e.to_string()))?;
        }
    }
    bridge.invalidate();
    Ok(applied)
}

/// A trainer's front sprite as whole frames. Its eight files are those of a
/// Pokemon's side, in the trainers' own archive: the small picture, the
/// sheet, cells, cell animation, groups, group animation, header, palette.
pub fn read_trainer(bridge: &Bridge, graphic: usize) -> Result<Side, Error> {
    let base = trainer_picture::PER * graphic;
    let parts: Vec<String> = [1, 7, 2, 3, 4]
        .iter()
        .map(|k| format!("{}:{}", trainer_picture::ARC, base + k))
        .collect();
    let rig = bridge.rig(&parts.iter().map(String::as_str).collect::<Vec<_>>())?;
    let own = |i: usize| {
        (0..rig.frames.len()).any(|j| rig.frames[j] == rig.frames[i] && rig.maps[j] != rig.maps[i])
    };
    let group = trainer_member(bridge, base + 4)?;
    let whole = crate::rig::Nmcr::parse(&group)
        .map_err(format)
        .is_ok_and(|g| g.groups.len() == 1 && g.groups[0].len() == 1);
    Ok(Side {
        frames: (0..rig.frames.len())
            .map(|i| Frame {
                picture: rig.frames[i].clone(),
                shiny: None,
                ticks: rig.durations[i].clamp(1, u16::MAX as u32) as u16,
                own: whole && own(i),
            })
            .collect(),
        lift: 0,
    })
}

fn trainer_member(bridge: &Bridge, index: usize) -> Result<Vec<u8>, Error> {
    bridge.member(Member {
        arc: trainer_picture::ARC,
        index,
    })
}

/// Gives a trainer's front sprite an animation. Its feet stay where the
/// game's trainers stand.
pub fn apply_trainer(bridge: &Bridge, graphic: usize, side: &Side) -> Result<Applied, Error> {
    let base = trainer_picture::PER * graphic;
    let b = book(side)?;
    let mut weights: BTreeMap<Pair, u32> = BTreeMap::new();
    for p in b.pics.iter().flat_map(|p| &p.pixels).flatten() {
        *weights.entry(*p).or_default() += 1;
    }
    let new = colors(&weights, &BTreeMap::new());
    let palette = trainer_member(bridge, base + 7)?;
    let mut all = Palette::parse(&palette).map_err(format)?.colors;
    if all.len() < 16 {
        return Err(format("the palette has fewer than 16 colors"));
    }
    all[1..=new.normal.len()].copy_from_slice(&new.normal);
    all[new.normal.len() + 1..16].fill(0);
    let game = |k: usize| {
        bridge.game_member(Member {
            arc: SPRITE_ARC,
            index: 20 * TEMPLATE + k,
        })
    };
    let (small, still_cut) = trainer_still(&trainer_member(bridge, base)?, &b, &new)?;
    let (sheet, spots) = sheet(&game(2)?, &b, &new)?;
    // The first trainer's one part: the middle of 80x80 above its feet.
    let stands = bridge.game_member(Member {
        arc: trainer_picture::ARC,
        index: 4,
    })?;
    let middle = crate::rig::Nmcr::parse(&stands).map_err(format)?.groups[0]
        .first()
        .ok_or_else(|| format("the game's trainer sprites are not as expected"))?
        .y;
    let feet = middle + (trainer_picture::SIDE / 2) as i16;
    let below = b.drawn[3] as i16 - (b.height / 2) as i16;
    let group = crate::blank_sprite::with_node_y(&game(6)?, feet - b.lift - below)?;
    let total = b.play.iter().map(|p| p.1).sum();
    let mut place = header(&b, &spots, 0);
    // The game's trainers give no box for the drawn part.
    place[4..12].fill(0);
    let applied = Applied {
        colors: weights.len(),
        kept_colors: weights.len().min(15),
        still_cut,
        paged: sheet.len() > PAGE_BYTES + 256,
    };
    let out = [
        sheet,
        cells(&b, &spots),
        timeline(&game(5)?, b"RNAN", &b.play)?,
        group,
        timeline(&game(7)?, b"RAMN", &[(0, total)])?,
        place,
        Palette::with_colors(&palette, &all).map_err(format)?,
        // Last: the sheet before it is already an animation's.
        small,
    ];
    for (bytes, k) in out.iter().zip([1, 2, 3, 4, 5, 6, 7, 0]) {
        let index = base + k;
        let arc = trainer_picture::ARC;
        catalog::write_member(bridge, Member { arc, index }, bytes)?;
    }
    bridge.invalidate();
    Ok(applied)
}

/// The small picture of a trainer from the first frame, its feet at the
/// bottom. Returns how many drawn pixels did not fit.
fn trainer_still(file: &[u8], b: &Book, colors: &Colors) -> Result<(Vec<u8>, usize), Error> {
    const SIDE: i32 = trainer_picture::SIDE as i32;
    let mut out = Ncgr::parse(file).map_err(format)?;
    out.data.fill(0);
    // Where the tile at a column and row is in the sheet.
    let mut tiles = HashMap::new();
    for (left, top, wide, high) in trainer_picture::PIECES {
        for row in top..top + high {
            for column in left..left + wide {
                tiles.insert((column, row), tiles.len());
            }
        }
    }
    let pic = &b.pics[b.play[0].0 as usize];
    let mut cut = 0;
    if let Some([l, _, r, bottom]) = pic.drawn() {
        let dx = (SIDE - (l + r) as i32).div_euclid(2);
        let dy = SIDE - bottom as i32;
        for (i, p) in pic.pixels.iter().enumerate() {
            let Some(p) = p else { continue };
            let (x, y) = ((i % pic.width) as i32 + dx, (i / pic.width) as i32 + dy);
            if (0..SIDE).contains(&x) && (0..SIDE).contains(&y) {
                let (x, y) = (x as usize, y as usize);
                out.set_pixel(tiles[&(x / 8, y / 8)], x % 8, y % 8, colors.index[p]);
            } else {
                cut += 1;
            }
        }
    }
    Ok((Ncgr::with_data(file, &out.data).map_err(format)?, cut))
}

/// Where the still picture's tile at a column and row is in its file: the
/// game's one cell lays the picture out as 64x64, 32x64, 64x32 and 32x32
/// pixels, one after the other.
fn still_tile(column: usize, row: usize) -> usize {
    match (column < 8, row < 8) {
        (true, true) => row * 8 + column,
        (false, true) => 64 + row * 4 + column - 8,
        (true, false) => 96 + (row - 8) * 8 + column,
        (false, false) => 128 + (row - 8) * 4 + column - 8,
    }
}

/// Writes a project's still pictures from kenon 0.2.9 again: an imported
/// animation had their tiles row by row. Only a picture that is part of its
/// battle sheet when read row by row, and is not when read as the game reads
/// it, is written. Returns how many there were.
pub fn repair_stills(project: &Project) -> std::io::Result<usize> {
    let unpacked = |index: usize| -> Option<(Option<lz::Kind>, Vec<u8>)> {
        let raw = project.member(SPRITE_ARC, index)?;
        Some(match (lz::sniff(&raw), lz::decompress(&raw)) {
            (Some((kind, _)), Ok(file)) => (Some(kind), file),
            _ => (None, raw),
        })
    };
    let mut done = 0;
    for index in project.members(SPRITE_ARC) {
        if !matches!(index % 20, 0 | 9) {
            continue;
        }
        let Some((kind, file)) = unpacked(index) else {
            continue;
        };
        let Some((_, battle)) = unpacked(index + 2) else {
            continue;
        };
        let (Ok(old), Ok(battle)) = (Ncgr::parse(&file), Ncgr::parse(&battle)) else {
            continue;
        };
        if old.tile_count() != 144 || battle.tiles_wide != 32 {
            continue;
        }
        let page = pixels(&battle, 32, 16, |x, y| y * 32 + x);
        let rows = |x: usize, y: usize| y * 12 + x;
        if !lies_on(&pixels(&old, 12, 12, rows), &page)
            || lies_on(&pixels(&old, 12, 12, still_tile), &page)
        {
            continue;
        }
        let mut new = old.clone();
        for y in 0..12 {
            for x in 0..12 {
                let tile = old.tile(rows(x, y), false, false);
                for (p, &v) in tile.iter().enumerate() {
                    new.set_pixel(still_tile(x, y), p % 8, p / 8, v);
                }
            }
        }
        let Ok(out) = Ncgr::with_data(&file, &new.data) else {
            continue;
        };
        let out = kind.map_or_else(|| out.clone(), |k| lz::compress(k, &out));
        project.write_member(SPRITE_ARC, index, &out)?;
        done += 1;
    }
    Ok(done)
}

/// A picture of `wide` x `high` tiles as rows of colour indices.
fn pixels(
    sheet: &Ncgr,
    wide: usize,
    high: usize,
    at: impl Fn(usize, usize) -> usize,
) -> Vec<Vec<u8>> {
    let mut out = vec![vec![0; wide * 8]; high * 8];
    for y in 0..high {
        for x in 0..wide {
            let tile = sheet.tile(at(x, y), false, false);
            for (p, &v) in tile.iter().enumerate() {
                out[y * 8 + p / 8][x * 8 + p % 8] = v;
            }
        }
    }
    out
}

/// Whether the drawn part of a picture lies somewhere on a page, pixel for
/// pixel.
fn lies_on(picture: &[Vec<u8>], page: &[Vec<u8>]) -> bool {
    let drawn = |row: &&Vec<u8>| row.iter().any(|&v| v != 0);
    let (Some(top), Some(bottom)) = (
        picture.iter().position(|row| drawn(&row)),
        picture.iter().rposition(|row| drawn(&row)),
    ) else {
        return false;
    };
    let columns = || (0..picture[0].len()).filter(|&x| picture.iter().any(|row| row[x] != 0));
    let (Some(left), Some(right)) = (columns().next(), columns().next_back()) else {
        return false;
    };
    let (wide, high) = (right - left + 1, bottom - top + 1);
    if high > page.len() || wide > page[0].len() {
        return false;
    }
    (0..=page.len() - high).any(|y| {
        (0..=page[0].len() - wide)
            .any(|x| (0..high).all(|r| picture[top + r][left..=right] == page[y + r][x..x + wide]))
    })
}

/// The still picture (summary, Pokedex): the first frame, centred, with
/// its feet at the bottom. What passes 96x96 is cut; returns how much.
fn still(file: &[u8], b: &Book, colors: &Colors) -> Result<(Vec<u8>, usize), Error> {
    let mut sheet = Ncgr::parse(file).map_err(format)?;
    sheet.data.fill(0);
    let pic = &b.pics[b.play[0].0 as usize];
    let mut cut = 0;
    if let Some([l, _, r, bottom]) = pic.drawn() {
        let dx = (STILL as i32 - (l + r) as i32).div_euclid(2);
        let dy = STILL as i32 - bottom as i32;
        for (i, p) in pic.pixels.iter().enumerate() {
            let Some(p) = p else { continue };
            let x = (i % pic.width) as i32 + dx;
            let y = (i / pic.width) as i32 + dy;
            if (0..STILL as i32).contains(&x) && (0..STILL as i32).contains(&y) {
                let (x, y) = (x as usize, y as usize);
                sheet.set_pixel(still_tile(x / 8, y / 8), x % 8, y % 8, colors.index[p]);
            } else {
                cut += 1;
            }
        }
    }
    Ok((Ncgr::with_data(file, &sheet.data).map_err(format)?, cut))
}

/// Where a picture lies on the sheet: x and y over all pages.
type Spot = (usize, usize);

/// The sheet: the pictures in rows on pages of 256x128. Returns where each
/// one sits.
fn sheet(file: &[u8], b: &Book, colors: &Colors) -> Result<(Vec<u8>, Vec<Spot>), Error> {
    let (wide, high) = (MAX_WIDTH as usize, MAX_HEIGHT as usize);
    let (cols, rows) = (wide / b.width, high / b.height);
    let pages = b.pics.len().div_ceil(cols * rows);
    if pages > MAX_PAGES {
        return Err(format(format!(
            "{} different frames of {} x {} are too many. The most at this size is {}.",
            b.pics.len(),
            b.width,
            b.height,
            MAX_PAGES * cols * rows
        )));
    }
    let tiles_high = (pages * high / 8) as u16;
    let mut data = vec![0u8; pages * PAGE_BYTES];
    let mut spots = Vec::new();
    for (n, pic) in b.pics.iter().enumerate() {
        let (page, n) = (n / (cols * rows), n % (cols * rows));
        let (s, t) = (n % cols * b.width, page * high + n / cols * b.height);
        spots.push((s, t));
        for (i, p) in pic.pixels.iter().enumerate() {
            let Some(p) = p else { continue };
            let at = (t + i / b.width) * wide + s + i % b.width;
            data[at / 2] |= colors.index[p] << (4 * (at % 2));
        }
    }
    let mut blocks: Vec<([u8; 4], Vec<u8>)> = Vec::new();
    for block in nitro::blocks(file, b"RGCN").map_err(format)? {
        let mut body = block.body.to_vec();
        match &block.magic {
            b"RAHC" => {
                body.truncate(24);
                if body.len() < 24 {
                    return Err(format("the sheet's header is cut short"));
                }
                body[0..2].copy_from_slice(&tiles_high.to_le_bytes());
                body[2..4].copy_from_slice(&(MAX_WIDTH / 8).to_le_bytes());
                body[16..20].copy_from_slice(&(data.len() as u32).to_le_bytes());
                body[20..24].copy_from_slice(&24u32.to_le_bytes());
                body.extend_from_slice(&data);
            }
            // Where the sheet came from in the artist's file: x, y, width,
            // height in tiles.
            b"SOPC" if body.len() >= 8 => body[6..8].copy_from_slice(&tiles_high.to_le_bytes()),
            _ => {}
        }
        blocks.push((block.magic, body));
    }
    let list: Vec<(&[u8; 4], &[u8])> = blocks.iter().map(|(m, b)| (m, b.as_slice())).collect();
    Ok((nitro::build(b"RGCN", &list), spots))
}

/// The cell bank: one cell a picture. The game draws the header's
/// rectangles; the OBJs say the same within the picture's page.
fn cells(b: &Book, spots: &[Spot]) -> Vec<u8> {
    let (w, h) = (b.width as u16, b.height as u16);
    let (left, top) = (-((w / 2) as i32), -((h / 2) as i32));
    let pieces = crate::blank_sprite::cover(w.div_ceil(8) * 8, h.div_ceil(8) * 8);
    let radius = ((w as f64 / 2.0).hypot(h as f64 / 2.0)).ceil() as u16;
    let (mut heads, mut objs) = (Vec::new(), Vec::new());
    for &(s, t) in spots {
        heads.extend_from_slice(&(pieces.len() as u16).to_le_bytes());
        heads.extend_from_slice(&((radius >> 2) & 0x3F).to_le_bytes());
        heads.extend_from_slice(&(objs.len() as u32).to_le_bytes());
        for &(x, y, pw, ph) in &pieces {
            let (shape, size) = crate::blank_sprite::shape(pw, ph);
            let tile = (t % MAX_HEIGHT as usize + y as usize) / 8 * 32 + (s + x as usize) / 8;
            let attr0 = ((top + y as i32) as u16 & 0xFF) | shape << 14;
            let attr1 = ((left + x as i32) as u16 & 0x1FF) | size << 14;
            for a in [attr0, attr1, tile as u16 & 0x3FF] {
                objs.extend_from_slice(&a.to_le_bytes());
            }
        }
    }
    crate::blank_sprite::cell_bank(spots.len() as u16, &heads, &objs)
}

/// The cell header: the size and place of what the sprite draws, and one
/// rectangle a cell, with no eye rectangle. The game holds a sprite for a
/// moment after one to three loops in battle, unless its number of stop
/// cells is 0xFF (aletheia ov094/btlv_mcss.c BTLV_MCSS_IdleAnimCallback).
fn header(b: &Book, spots: &[Spot], floats: u8) -> Vec<u8> {
    let [l, t, r, d] = b.drawn;
    let mut out = Vec::new();
    out.extend_from_slice(&(spots.len() as u32).to_le_bytes());
    out.extend_from_slice(&((r - l) as u16).to_le_bytes());
    out.extend_from_slice(&((d - t) as u16).to_le_bytes());
    let middle = ((l + r) / 2) as i16 - (b.width / 2) as i16;
    out.extend_from_slice(&middle.to_le_bytes());
    out.extend_from_slice(&(FEET - b.lift).to_le_bytes());
    let (w, h) = (b.width as i32, b.height as i32);
    for &(s, t) in spots {
        let body = [
            -(w / 2) * 256,
            (h / 2) * 256,
            w << 12,
            h << 12,
            (s as i32) << 12,
            (t as i32) << 12,
        ];
        for v in body.iter().chain(&[0; 6]) {
            out.extend_from_slice(&v.to_le_bytes());
        }
    }
    let stops = if spots.len() > 1 { 0xFF } else { 0 };
    out.extend_from_slice(&[stops, floats, 0, 0]);
    out
}

/// The byte after a cell header's number of stop cells, which battle scripts
/// read: 1 for the game's flying and floating Pokemon. It stays as it was.
fn floats(header: &[u8]) -> u8 {
    let count = nitro::read_u32(header, 0).unwrap_or(0) as usize;
    let table = count.saturating_mul(48).saturating_add(12);
    header.get(table + 1).copied().unwrap_or(0)
}

/// An animation file (cells or groups) of one looping sequence: the entry
/// each step shows and for how long. The template's other blocks (names)
/// stay.
fn timeline(file: &[u8], magic: &[u8; 4], play: &[(u16, u16)]) -> Result<Vec<u8>, Error> {
    let old = match magic {
        b"RNAN" => Nanr::parse(file),
        _ => Nanr::parse_multi(file),
    }
    .map_err(format)?;
    let seq = old
        .sequences
        .first()
        .ok_or_else(|| format("the template has no sequence"))?;
    let mut body = Vec::new();
    let n = play.len() as u16;
    body.extend_from_slice(&1u16.to_le_bytes()); // sequences
    body.extend_from_slice(&n.to_le_bytes());
    let data_at = 40 + 8 * play.len() as u32;
    for at in [24u32, 40, data_at, 0, 0] {
        body.extend_from_slice(&at.to_le_bytes());
    }
    body.extend_from_slice(&n.to_le_bytes());
    body.extend_from_slice(&0u16.to_le_bytes()); // loops from the start
                                                 // The kind's low byte is the shape of a frame's data: 0, an entry alone.
    body.extend_from_slice(&(seq.kind & !0xFF).to_le_bytes());
    body.extend_from_slice(&seq.play_mode.to_le_bytes());
    body.extend_from_slice(&0u32.to_le_bytes());
    for (i, &(_, ticks)) in play.iter().enumerate() {
        body.extend_from_slice(&(4 * i as u32).to_le_bytes());
        body.extend_from_slice(&ticks.to_le_bytes());
        body.extend_from_slice(&0xBEEFu16.to_le_bytes());
    }
    for &(entry, _) in play {
        body.extend_from_slice(&entry.to_le_bytes());
        body.extend_from_slice(&0xCCCCu16.to_le_bytes());
    }
    let blocks = nitro::blocks(file, magic).map_err(format)?;
    let list: Vec<(&[u8; 4], &[u8])> = blocks
        .iter()
        .map(|b| {
            let ours = &b.magic == b"KNBA";
            (&b.magic, if ours { &body[..] } else { b.body })
        })
        .collect();
    Ok(nitro::build(magic, &list))
}

/// The template's group file with its one node placed so the lowest drawn
/// pixel sits `lift` above the ground.
fn node(file: &[u8], b: &Book) -> Result<Vec<u8>, Error> {
    let below = b.drawn[3] as i16 - (b.height / 2) as i16;
    crate::blank_sprite::with_node_y(file, FEET - b.lift - below)
}

/// Whether a member of the battle sprites is a sheet of more than one page
/// (stored as in the mod, packed or not).
pub fn is_paged(index: usize, stored: &[u8]) -> bool {
    matches!(index % 20, 2 | 3 | 11 | 12) && is_long(stored)
}

/// Whether a stored sheet has more than one page.
pub fn is_long(stored: &[u8]) -> bool {
    let size = match lz::sniff(stored) {
        Some((_, size)) if !stored.starts_with(b"RGCN") => size,
        _ => stored.len(),
    };
    size > PAGE_BYTES + 256
}
