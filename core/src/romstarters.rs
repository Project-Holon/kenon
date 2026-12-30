//! The starter screen of an exported ROM when a project gives it other
//! Pokémon, or its own other types.
//!
//! The screen (ov223, `psel_graphic.c`) has pictures of its own in a/2/0/5:
//! for each ball the Pokémon's front sprite again, its colors, the same colors dark, and the
//! background's colors, which follow the Pokémon's type. The upper screen's
//! line names the type too (a/0/0/3 file 430). As in eidos
//! (`sdk/starter_caption.c`), the first type counts, and a line the mod
//! wrote itself changes only while it says the old type.

use std::collections::BTreeMap;

use crate::bridge::{Bridge, Member};
use crate::project::Project;
use crate::{catalog, species_add, starters, type_pictures};

/// The screen's own files.
pub(crate) const SCREEN: u16 = 205;
/// The story's text, and the screen's file there.
pub(crate) const STORY: u16 = 3;
pub(crate) const BANK: usize = 430;
const WORDS: u16 = 2;
const TYPE_NAMES: usize = 199;
const SPRITES: u16 = 4;
const SPRITE_SET: usize = 20;
/// The front picture and the normal colors in a Pokémon's set.
const FRONT: usize = 0;
const COLORS: usize = 18;
const TYPE_1: usize = 6;

/// A ball of the screen, from the left.
struct Ball {
    /// The type of the game's own starter.
    kind: usize,
    /// Files of a/2/0/5: the picture, its colors (the next one has them
    /// dark), the background's colors.
    picture: usize,
    colors: usize,
    back: usize,
    /// The line of the story's text.
    line: usize,
}

const BALLS: [Ball; 3] = [
    Ball {
        kind: 11,
        picture: 12,
        colors: 0,
        back: 9,
        line: 18,
    },
    Ball {
        kind: 9,
        picture: 13,
        colors: 2,
        back: 8,
        line: 17,
    },
    Ball {
        kind: 10,
        picture: 14,
        colors: 4,
        back: 10,
        line: 16,
    },
];
/// The background's colors while no ball is picked: gray.
const NO_BALL: usize = 7;
/// Where the background's shades are in its colors. The first and the last
/// one are the frame's.
const SHADES: std::ops::Range<usize> = 128..256;

/// Bytes of a picture: 96 by 96 dots.
const PICTURE: usize = 96 * 96 / 2;

/// The types whose name in the list is not the word in the game's sentences
/// (German, Italian).
const SENTENCE_WORDS: [(&str, &str); 2] = [("Pflanze", "Pflanzen"), ("Coleott.", "Coleottero")];

pub(crate) struct Starters {
    /// File of a/2/0/5, bytes.
    pub members: Vec<(usize, Vec<u8>)>,
    /// Lines of the story's file.
    pub lines: BTreeMap<usize, String>,
}

/// What changes on the screen. `texts` says whether the ROM's text files are
/// in the order kenon knows.
pub(crate) fn make(bridge: &Bridge, project: &Project, texts: bool) -> Result<Starters, String> {
    let words = |e: crate::bridge::Error| format!("The starter screen: {e}");
    let read = |arc, index| bridge.member(Member { arc, index }).map_err(words);
    let own = |at| project.member(SCREEN, at).is_some();
    let species = starters::own_rule(project).unwrap_or(starters::GAME);
    let mut out = Starters {
        members: Vec::new(),
        lines: BTreeMap::new(),
    };
    for (i, ball) in BALLS.iter().enumerate() {
        let id = usize::from(species[i]);
        if species[i] != starters::GAME[i] && !own(ball.picture) && !own(ball.colors) {
            let front = read(SPRITES, id * SPRITE_SET + FRONT)?;
            let colors = read(SPRITES, id * SPRITE_SET + COLORS)?;
            let mut picture = read(SCREEN, ball.picture)?;
            let mut bright = read(SCREEN, ball.colors)?;
            let mut dark = read(SCREEN, ball.colors + 1)?;
            copy(&front, &colors, &mut picture, &mut bright, &mut dark)
                .ok_or_else(|| format!("Pokémon {id}'s front sprite does not read."))?;
            out.members.push((ball.picture, picture));
            out.members.push((ball.colors, bright));
            out.members.push((ball.colors + 1, dark));
        }
        let kind = usize::from(*read(species_add::STATS_ARC, id)?.get(TYPE_1).unwrap_or(&0));
        if kind == ball.kind {
            continue;
        }
        if !own(ball.back) {
            let back = match BALLS.iter().find(|b| b.kind == kind) {
                Some(of) => read(SCREEN, of.back)?,
                None => {
                    let mut back = read(SCREEN, NO_BALL)?;
                    let color = type_pictures::color(project, kind).0;
                    let color = type_pictures::from_hex(&color).unwrap_or(0x4210);
                    shade(&mut back, color).ok_or("The starter screen's colors do not read.")?;
                    back
                }
            };
            out.members.push((ball.back, back));
        }
        if texts {
            let names = catalog::text_bank(bridge, WORDS, TYPE_NAMES).map_err(words)?;
            let lines = catalog::text_bank(bridge, STORY, BANK).map_err(words)?;
            let (was, now) = (names.get(ball.kind), names.get(kind));
            if let (Some(line), Some(was), Some(now)) = (lines.get(ball.line), was, now) {
                let (was, now) = (sentence_word(was), sentence_word(now));
                if !was.is_empty() && !now.is_empty() && line.contains(was) {
                    out.lines.insert(ball.line, line.replacen(was, now, 1));
                }
            }
        }
    }
    Ok(out)
}

fn sentence_word(name: &str) -> &str {
    let other = SENTENCE_WORDS.iter().find(|w| w.0 == name);
    other.map_or(name, |w| w.1)
}

/// The data of a file's block: from `skip` bytes after its size.
fn data_mut<'a>(file: &'a mut [u8], magic: &[u8], skip: usize) -> Option<&'a mut [u8]> {
    let at = file.windows(4).position(|w| w == magic)? + 8 + skip;
    file.get_mut(at..)
}

fn copy(
    front: &[u8],
    colors: &[u8],
    picture: &mut [u8],
    bright: &mut [u8],
    dark: &mut [u8],
) -> Option<()> {
    let (mut front, mut colors) = (front.to_vec(), colors.to_vec());
    let from = data_mut(&mut front, b"RAHC", 24)?.get(..PICTURE)?;
    data_mut(picture, b"RAHC", 24)?
        .get_mut(..PICTURE)?
        .copy_from_slice(from);
    let from = data_mut(&mut colors, b"TTLP", 16)?.get(..32)?;
    data_mut(bright, b"TTLP", 16)?
        .get_mut(..32)?
        .copy_from_slice(from);
    let dark = data_mut(dark, b"TTLP", 16)?.get_mut(..32)?;
    let dark = dark.as_chunks_mut::<2>().0.iter_mut();
    for (from, to) in from.as_chunks::<2>().0.iter().zip(dark) {
        // An eighth of each part of the color, as in the game's.
        *to = ((u16::from_le_bytes(*from) >> 3) & 0x0C63).to_le_bytes();
    }
    Some(())
}

/// Turns the gray shades into a type's: from its own color, made light
/// enough for the screen, to a pale one, as the game's three are.
fn shade(file: &mut [u8], color: u16) -> Option<()> {
    let parts = |c: u16| [c & 31, c >> 5 & 31, c >> 10 & 31].map(f32::from);
    let color = parts(color);
    let top = color.iter().fold(1.0, |a: f32, b| a.max(*b));
    let strong = color.map(|c| c * f32::max(26.0 / top, 1.0));
    let pale = strong.map(|c| c + (31.0 - c) * 0.6);
    let pack = |c: [f32; 3]| {
        let [r, g, b] = c.map(|c| c.round().clamp(0.0, 31.0) as u16);
        r | g << 5 | b << 10
    };
    let shades = data_mut(file, b"TTLP", 16)?.get_mut(SHADES.start * 2..SHADES.end * 2)?;
    let of = |shades: &[u8], i: usize| u16::from_le_bytes([shades[i * 2], shades[i * 2 + 1]]);
    let light = |c: u16| parts(c).iter().sum::<f32>();
    let last = SHADES.len() - 1;
    let (low, high) = (light(of(shades, 1)), light(of(shades, last - 1)));
    for i in 1..last {
        let at = ((light(of(shades, i)) - low) / (high - low)).clamp(0.0, 1.0);
        let c: [f32; 3] = std::array::from_fn(|k| strong[k] + (pale[k] - strong[k]) * at);
        shades[i * 2..i * 2 + 2].copy_from_slice(&pack(c).to_le_bytes());
    }
    let frame = pack(color.map(|c| c * 12.0 / top)).to_le_bytes();
    shades[..2].copy_from_slice(&frame);
    shades[last * 2..].copy_from_slice(&frame);
    Some(())
}
