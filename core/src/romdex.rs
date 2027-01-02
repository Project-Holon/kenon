//! The Pokedex's files for an exported ROM with new species.
//!
//! The search's archive (a/0/9/8) of the game:
//!
//! ```text
//! 0      the form chain: by dex record, the record of the next form, 0 at the end
//! 1      the letter group of a name (A 0), by species
//! 2      the body shape, by dex record
//! 4..9   species in National order, by name, and with their forms (above the
//!        species' 10 bits) tallest, shortest, heaviest and lightest first
//! ```
//!
//! A dex record is a species, or from 651 to 726 a form. The texts of heights,
//! weights and form names have a line for each. A new species is 715 or more,
//! where the game has 12 of those forms: they move behind the new ones here,
//! so the game's own code finds a new species' lines at its number.
//!
//! The game cannot read its lists with more species than its 10 bits hold,
//! or its screens more than 649, so ours are files of their own, which our
//! code reads (core/rom/dexlist.c has their numbers).

use std::collections::{BTreeMap, BTreeSet};

use crate::bridge::{Bridge, Member};
use crate::cries::Key;
use crate::msg;
use crate::project::Project;
use crate::species_add::{self, Layout, FIRST_NEW, LAST_GAME};
use crate::{catalog, dex_search, regional_dex};

pub(crate) const SEARCH: u16 = 98;
const AREAS: u16 = 178;
const STATS: u16 = 16; // and the Unova numbers
pub(crate) const TEXTS: u16 = 2;
const NAMES: usize = 70;
/// The game's dex records.
const RECORDS: usize = 727;
/// A letter or shape that no choice of the search is.
const NONE: u8 = 255;
/// A place file: known for no season, found nowhere.
const NOWHERE: usize = 0xF9;
/// The first of our lists.
const NATIONAL: usize = 10;

/// A species and its form.
type Entry = (usize, usize);

pub(crate) struct Dex {
    /// Files: archive, number, bytes.
    pub members: Vec<(u16, usize, Vec<u8>)>,
    /// One past the last slot the project uses.
    end: usize,
}

impl Dex {
    /// A text bank with a line per dex record, its lines in our order.
    pub fn lines(&self, bank: &[u8]) -> Result<Vec<u8>, String> {
        let mut bank = msg::Bank::parse(bank).map_err(|e| e.to_string())?;
        for s in &mut bank.sections {
            let empty = msg::Message {
                units: Vec::new(),
                reserved: 0,
            };
            let have = s.messages.len();
            s.messages
                .resize(have.max(RECORDS + self.end - FIRST_NEW), empty);
            // The game's 12, then ours: ours go first.
            let moved = s.messages.split_off(FIRST_NEW);
            let (game, ours) = moved.split_at(RECORDS - FIRST_NEW);
            s.messages.extend_from_slice(&ours[..self.end - FIRST_NEW]);
            s.messages.extend_from_slice(game);
        }
        Ok(bank.build())
    }
}

/// Where a record of the game is when slots up to `end` are in use.
fn place(record: usize, end: usize) -> usize {
    if record < FIRST_NEW {
        record
    } else {
        end + record - FIRST_NEW
    }
}

fn halves(b: &[u8]) -> Vec<usize> {
    let pairs = b.as_chunks::<2>().0;
    pairs
        .iter()
        .map(|c| u16::from_le_bytes(*c) as usize)
        .collect()
}

fn bytes16(v: impl IntoIterator<Item = usize>) -> Vec<u8> {
    v.into_iter()
        .flat_map(|n| (n as u16).to_le_bytes())
        .collect()
}

fn bytes32(v: &[Entry]) -> Vec<u8> {
    v.iter()
        .flat_map(|(s, f)| ((s | f << 16) as u32).to_le_bytes())
        .collect()
}

/// The form chain in our order, with the project's forms.
fn chain(game: &[usize], layout: &Layout, end: usize) -> Vec<usize> {
    let mut out = vec![0; end + RECORDS - FIRST_NEW];
    for (r, &next) in game.iter().enumerate().take(RECORDS) {
        out[place(r, end)] = place(next, end);
    }
    for (&species, slots) in layout.forms.iter().chain(&layout.game) {
        let mut at = species;
        for &slot in slots {
            out[at] = slot;
            at = slot;
        }
        out[at] = 0;
    }
    out
}

/// Every species in National order, the project's own (`added`) last; numbers
/// it leaves free are not in it. `forms`: each with its forms behind it.
fn national(added: &BTreeSet<usize>, chain: &[usize], forms: bool) -> Vec<Entry> {
    let mut out = Vec::new();
    for s in (1..=LAST_GAME).chain(added.iter().copied()) {
        out.push((s, 0));
        let (mut at, mut form) = (chain[s], 1);
        while forms && at != 0 {
            out.push((s, form));
            at = chain[at];
            form += 1;
        }
    }
    out
}

/// A letter without its case and accent, as names are compared.
fn fold(c: char) -> char {
    match c.to_ascii_uppercase() {
        'À'..='Å' | 'à'..='å' => 'A',
        'Ç' | 'ç' => 'C',
        'È'..='Ë' | 'è'..='ë' => 'E',
        'Ì'..='Ï' | 'ì'..='ï' => 'I',
        'Ñ' | 'ñ' => 'N',
        'Ò'..='Ö' | 'ò'..='ö' => 'O',
        'Ù'..='Ü' | 'ù'..='ü' => 'U',
        c => c,
    }
}

fn folded(name: &str) -> String {
    name.chars().map(fold).collect()
}

/// The files, for species up to `last` (0: the project adds none and only
/// changes what the search says of the game's).
pub(crate) fn make(bridge: &Bridge, project: &Project, last: usize) -> Result<Dex, String> {
    let file = |arc: u16, index: usize| {
        bridge.member(Member { arc, index }).map_err(|e| {
            format!(
                "a/{}/{}/{}, file {index}: {e}",
                arc / 100,
                arc / 10 % 10,
                arc % 10
            )
        })
    };
    let layout = species_add::layout(bridge);
    let none = BTreeSet::new();
    let added = if last < FIRST_NEW {
        &none
    } else {
        &layout.species
    };
    let end = if last < FIRST_NEW {
        FIRST_NEW
    } else {
        layout.end()
    };
    let chain = chain(&halves(&file(SEARCH, 0)?), &layout, end);
    let names = catalog::text_bank(bridge, TEXTS, NAMES).map_err(|e| e.to_string())?;
    let name = |s: usize| names.get(s).map_or(String::new(), |n| folded(n));

    let mut letters = file(SEARCH, 1)?;
    letters.resize(letters.len().max(last + 1), NONE);
    for (s, letter) in letters.iter_mut().enumerate().skip(FIRST_NEW) {
        *letter = match name(s).bytes().next() {
            Some(c @ b'A'..=b'Z') => c - b'A',
            _ => NONE,
        };
    }
    let mut shapes = vec![NONE; chain.len()];
    for (r, shape) in file(SEARCH, 2)?.into_iter().enumerate().take(RECORDS) {
        shapes[place(r, end)] = shape;
    }
    let search = dex_search::all(project);
    for (species, form) in national(added, &chain, true) {
        let mut record = species;
        for _ in 0..form {
            record = chain[record];
        }
        let mine = search.get(&Key { species, form });
        if let Some(shape) = mine.and_then(|m| m.shape) {
            shapes[record] = shape;
        } else if form > 0 && record >= FIRST_NEW && record < end {
            shapes[record] = shapes[species];
        }
        if let (0, Some(letter)) = (form, mine.and_then(|m| m.letter)) {
            letters[species] = letter;
        }
    }
    let regional = regional_dex::table(&file(STATS, regional_dex::MEMBER)?, project, last);
    let mut members = vec![
        (STATS, regional_dex::MEMBER, regional),
        (SEARCH, 0, bytes16(chain.iter().copied())),
        (SEARCH, 1, letters),
        (SEARCH, 2, shapes),
    ];
    if last < FIRST_NEW {
        return Ok(Dex { members, end });
    }

    let species = national(added, &chain, false);
    let numbers = regional_dex::numbers(bridge, project);
    let mut unova: Vec<usize> = species.iter().map(|e| e.0).collect();
    members.push((SEARCH, NATIONAL, bytes16(unova.iter().copied())));
    unova.retain(|s| numbers.contains_key(s));
    unova.sort_by_key(|s| numbers[s]);
    members.push((SEARCH, NATIONAL + 1, bytes16(unova)));

    let mut by_name: Vec<Entry> = halves(&file(SEARCH, 5)?)
        .into_iter()
        .map(|v| (v & 1023, v >> 10))
        .collect();
    for &s in added {
        let mine = name(s);
        let at = by_name.iter().position(|e| name(e.0) > mine);
        by_name.insert(at.unwrap_or(by_name.len()), (s, 0));
    }
    let [heavy, light, tall, short] = sizes(&file, national(added, &chain, true))?;
    for (rule, list) in [species, by_name, heavy, light, tall, short]
        .iter()
        .enumerate()
    {
        members.push((SEARCH, NATIONAL + 2 + rule, bytes32(list)));
    }

    // Where a species lives; none said, so nowhere.
    for s in FIRST_NEW - 1..last {
        if file(AREAS, s).map_or(true, |f| f.is_empty()) {
            let mut nowhere = vec![0; NOWHERE];
            nowhere[..2].copy_from_slice(&[1, 1]);
            members.push((AREAS, s, nowhere));
        }
    }
    Ok(Dex { members, end })
}

/// The list heaviest, lightest, tallest and shortest first. Equal ones stay
/// in National order, as in the game's.
fn sizes(
    file: &impl Fn(u16, usize) -> Result<Vec<u8>, String>,
    list: Vec<Entry>,
) -> Result<[Vec<Entry>; 4], String> {
    let mut of: BTreeMap<Entry, (u16, u16)> = BTreeMap::new();
    for &(species, form) in &list {
        let record = file(STATS, species)?;
        let half = |r: &[u8], at: usize| {
            r.get(at..at + 2)
                .map_or(0, |b| u16::from_le_bytes([b[0], b[1]]))
        };
        let first = half(&record, 28) as usize;
        let count = record.get(32).copied().unwrap_or(1) as usize;
        let own = form > 0 && form < count && first > 0;
        let record = if own {
            file(STATS, first + form - 1)?
        } else {
            record
        };
        of.insert((species, form), (half(&record, 36), half(&record, 38)));
    }
    let sorted = |key: &dyn Fn((u16, u16)) -> i32| {
        let mut v = list.clone();
        v.sort_by_key(|e| key(of[e]));
        v
    };
    Ok([
        sorted(&|(_, w)| -(w as i32)),
        sorted(&|(_, w)| w as i32),
        sorted(&|(h, _)| -(h as i32)),
        sorted(&|(h, _)| h as i32),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_games_forms_move_behind_ours() {
        let mut game = vec![0; RECORDS];
        (game[492], game[720], game[641]) = (720, 721, 700);
        let layout = Layout {
            first: FIRST_NEW,
            species: [715, 716].into(),
            last: 716,
            forms: [(716, vec![717, 718])].into(),
            game: Default::default(),
        };
        let c = chain(&game, &layout, 719);
        assert_eq!(c.len(), 731);
        // 720 and 721 are now 719 + 5 and 719 + 6.
        assert_eq!((c[492], c[724], c[725], c[641]), (724, 725, 0, 700));
        assert_eq!((c[715], c[716], c[717], c[718]), (0, 717, 718, 0));
        let all = national(&layout.species, &c, true);
        assert_eq!(all.len(), 649 + 3 + 2 + 2);
        assert_eq!(all[all.len() - 3..], [(716, 0), (716, 1), (716, 2)]);
        // A number the project leaves free is not a species.
        let gap = national(&[716].into(), &c, false);
        assert_eq!(gap.len(), 650);
        assert_eq!(gap[649], (716, 0));
    }

    /// Without new species the lists are the game's own, byte for byte.
    #[test]
    fn the_lists_are_made_like_the_games() {
        let Some(rom) = std::env::var_os("KENON_ROM") else {
            return;
        };
        let bridge = Bridge::new(crate::rom::Rom::open(rom.as_ref()).unwrap());
        let file = |arc: u16, index: usize| {
            bridge
                .member(Member { arc, index })
                .map_err(|e| e.to_string())
        };
        let game = |i: usize| -> Vec<Entry> {
            let v = halves(&file(SEARCH, i).unwrap());
            v.into_iter().map(|v| (v & 1023, v >> 10)).collect()
        };
        let chain = chain(
            &halves(&file(SEARCH, 0).unwrap()),
            &Layout::default(),
            FIRST_NEW,
        );
        assert_eq!(national(&BTreeSet::new(), &chain, false), game(4));
        let list = national(&BTreeSet::new(), &chain, true);
        let made = sizes(&file, list).unwrap();
        for (mine, theirs) in made.iter().zip([8, 9, 6, 7]) {
            assert!(*mine == game(theirs), "file {theirs}");
        }
    }
}
