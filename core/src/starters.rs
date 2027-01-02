//! Starters: the three Pokemon the starter screen offers and the level they
//! come at.
//!
//! Two places hold them (Black and White alike):
//!
//! ```text
//! a/0/5/7 file 782, script 9   the starter scene: opcode 339 opens the
//!                              screen into work 0x8020, then per pick
//!                              opcode 40 sets work 0x8021 to the species
//!                              (Grass, Fire, Water: 495, 498, 501), and
//!                              opcode 268 gives work 0x8021 at the level
//!                              (5); opcode 87 names a starter in the text
//!                              (the pick, then the rivals' picks: nine
//!                              literals, each one of the three)
//! rules/starters.rule          the screen's own species (its sprites, the
//!                              name in the text and the cry; ov223
//!                              sPselIds), set by a rule on eidos's
//!                              starter.choices event (eidos
//!                              docs/mod-rules-language.md): species0,
//!                              species1, species2 left to right
//! ```
//!
//! The script's three sets come in pick order. The rivals keep the game's
//! choice logic: their parties follow the pick slot, not the species
//! (trainers with one party per starter). A rule on base species works
//! from eidos 0.2.6; added species (715 and up) from 0.2.10.

use serde::{Deserialize, Serialize};

use crate::bridge::{Bridge, Error, Member};
use crate::catalog;

const SCRIPT_ARCHIVE: u16 = 57;
const FILE_BW1: usize = 782;
const FILE_BW2: usize = 854;
/// Script 9 of file 782 in BW1 (index 8); script 7 of file 854 in BW2 (index 6).
const SCRIPT_BW1: usize = 8;
const SCRIPT_BW2: usize = 6;
const HEADER_END: u16 = 0xFD13;
const OP_JUMP: u16 = 30;
const OP_IF_JUMP: u16 = 31;
const OP_CALL: u16 = 4;
const OP_IF_CALL: u16 = 32;
const OP_SET: u16 = 40;
const OP_GIVE: u16 = 268;
const OP_SCREEN: u16 = 339;
/// Work holding the species the scene gives (0x8021 in BW1, 0x8025 in BW2).
const WORK_SPECIES_BW1: u16 = 0x8021;
const WORK_SPECIES_BW2: u16 = 0x8025;
/// Operands from 0x4000 up name a variable, not a literal.
const LITERAL_LIMIT: u16 = 0x4000;
/// kenon's rule file, bound in the manifest by modcode.
pub const RULE_FILE: &str = "rules/starters.rule";
pub const EVENT: &str = "starter.choices";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Starters {
    /// In pick order: left, middle, right on the screen.
    pub species: [u16; 3],
    pub level: u16,
}

/// Where the values sit in the script file: the three species operands,
/// the level operand, and the species of every name the scene shows
/// (opcode 87: u8 name slot, u16 species), byte offsets.
#[derive(Debug, PartialEq, Eq)]
struct Sites {
    species: [usize; 3],
    level: usize,
    names: Vec<usize>,
}

/// Opcode 87 puts a species' name in a text slot: "{player} chose
/// {species}!", and the rivals' picks after it.
const OP_NAME: u16 = 87;

fn rd16(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes([*b.get(at)?, *b.get(at + 1)?]))
}

fn rd32(b: &[u8], at: usize) -> Option<i32> {
    Some(i32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// Walks the starter script from its entry, following jumps and calls in
/// the file, and finds the species and level operands.
fn sites_for(b: &[u8], script_idx: usize, work_species: u16) -> Result<Sites, Error> {
    let bad = || Error::Format("the starter script is not the one kenon knows".into());
    let mut p = 0;
    let mut start = None;
    let mut n = 0;
    while rd16(b, p).ok_or_else(bad)? != HEADER_END {
        if n == script_idx {
            start = usize::try_from(p as i64 + 4 + rd32(b, p).ok_or_else(bad)? as i64).ok();
        }
        p += 4;
        n += 1;
    }
    let mut todo = vec![start.ok_or_else(bad)?];
    let mut seen = std::collections::HashSet::new();
    let (mut screen, mut species, mut level, mut names) =
        (false, Vec::new(), Vec::new(), Vec::new());
    for attempt in 0..2 {
        if attempt == 1 {
            if screen {
                break;
            }
            // In BW2, the cutscene before OP_SCREEN may use a BW2-only opcode
            // that scripts::decode does not know yet; resume from OP_SCREEN.
            let Some(st) = start else {
                break;
            };
            let Some(rel) = b[st..]
                .windows(2)
                .position(|w| w == OP_SCREEN.to_le_bytes())
            else {
                break;
            };
            todo.push(st + rel);
        }
        while let Some(mut pc) = todo.pop() {
            while seen.insert(pc) {
                let Some(insn) = crate::scripts::decode(b, pc) else {
                    break;
                };
                let word = |i: usize| rd16(b, insn.at + i);
                let target = |i: usize| {
                    rd32(b, insn.at + i).map(|d| (insn.next as i64 + d as i64) as usize)
                };
                match insn.op {
                    OP_SCREEN => screen = true,
                    OP_SET if word(0) == Some(work_species) => {
                        if word(2).is_some_and(|v| v != 0 && v < LITERAL_LIMIT) {
                            species.push(insn.at + 2);
                        }
                    }
                    OP_GIVE if word(2) == Some(work_species) => level.push(insn.at + 6),
                    OP_NAME
                        if rd16(b, insn.at + 1).is_some_and(|v| v != 0 && v < LITERAL_LIMIT) =>
                    {
                        names.push(insn.at + 1)
                    }
                    OP_JUMP | OP_CALL => {
                        todo.extend(target(0));
                        if insn.op == OP_JUMP {
                            break;
                        }
                    }
                    OP_IF_JUMP | OP_IF_CALL => todo.extend(target(1)),
                    2 | 5 | 29 => break,
                    _ => {}
                }
                pc = insn.next;
            }
        }
    }
    species.sort_unstable();
    level.sort_unstable();
    level.dedup();
    names.sort_unstable();
    names.dedup();
    if let (true, &[a, b, c], &[l]) = (screen, species.as_slice(), level.as_slice()) {
        return Ok(Sites {
            species: [a, b, c],
            level: l,
            names,
        });
    }
    // BW2's starter script has BW2-specific opcode widths between OP_SCREEN
    // and OP_GIVE, so fall back to matching the exact instruction patterns
    // after OP_SCREEN inside the starter scene.
    if work_species == WORK_SPECIES_BW2 {
        let Some(st) = start else {
            return Err(bad());
        };
        let Some(rel) = b[st..]
            .windows(2)
            .position(|w| w == OP_SCREEN.to_le_bytes())
        else {
            return Err(bad());
        };
        let scan_start = st + rel;
        let scan_end = (scan_start + 800).min(b.len());
        let set_pat = [
            OP_SET.to_le_bytes()[0],
            OP_SET.to_le_bytes()[1],
            work_species.to_le_bytes()[0],
            work_species.to_le_bytes()[1],
        ];
        let give_pat = [
            OP_GIVE.to_le_bytes()[0],
            OP_GIVE.to_le_bytes()[1],
            0x10,
            0x80,
            work_species.to_le_bytes()[0],
            work_species.to_le_bytes()[1],
        ];
        let mut sp = Vec::new();
        let mut lv = Vec::new();
        for pos in scan_start..scan_end.saturating_sub(6) {
            if b[pos..pos + 4] == set_pat {
                if let Some(v) = rd16(b, pos + 4) {
                    if v != 0 && v < LITERAL_LIMIT {
                        sp.push(pos + 4);
                    }
                }
            }
            if pos + 10 <= scan_end && b[pos..pos + 6] == give_pat {
                lv.push(pos + 8);
            }
        }
        if let (&[a, b_s, c], &[l]) = (sp.as_slice(), lv.as_slice()) {
            let picks = [
                rd16(b, a).unwrap_or(0),
                rd16(b, b_s).unwrap_or(0),
                rd16(b, c).unwrap_or(0),
            ];
            let mut nm = Vec::new();
            let name_pat = OP_NAME.to_le_bytes();
            for pos in scan_start..scan_end.saturating_sub(5) {
                if b[pos..pos + 2] == name_pat {
                    if let Some(v) = rd16(b, pos + 3) {
                        if picks.contains(&v) {
                            nm.push(pos + 3);
                        }
                    }
                }
            }
            return Ok(Sites {
                species: [a, b_s, c],
                level: l,
                names: nm,
            });
        }
    }
    Err(bad())
}

#[cfg(test)]
fn sites(b: &[u8]) -> Result<Sites, Error> {
    sites_for(b, SCRIPT_BW1, WORK_SPECIES_BW1)
}

fn pair_params(bridge: &Bridge) -> (usize, usize, u16) {
    match bridge.pair() {
        crate::pair::Pair::First => (FILE_BW1, SCRIPT_BW1, WORK_SPECIES_BW1),
        crate::pair::Pair::Second => (FILE_BW2, SCRIPT_BW2, WORK_SPECIES_BW2),
    }
}

fn read(b: &[u8], script_idx: usize, work_species: u16) -> Result<Starters, Error> {
    let s = sites_for(b, script_idx, work_species)?;
    let get = |at| rd16(b, at).unwrap_or(0);
    Ok(Starters {
        species: s.species.map(get),
        level: get(s.level),
    })
}

fn member(bridge: &Bridge) -> Member {
    let (file, _, _) = pair_params(bridge);
    Member {
        arc: SCRIPT_ARCHIVE,
        index: file,
    }
}

/// The game's starters.
pub fn game(bridge: &Bridge) -> Result<Starters, Error> {
    let (_, script_idx, work_species) = pair_params(bridge);
    read(&bridge.game_member(member(bridge))?, script_idx, work_species)
}

/// The starters in this mod.
pub fn current(bridge: &Bridge) -> Result<Starters, Error> {
    let (_, script_idx, work_species) = pair_params(bridge);
    read(&bridge.member(member(bridge))?, script_idx, work_species)
}

/// Writes the starters: the scene's script, and the screen's species for
/// eidos (no file when they are the game's).
pub fn set(bridge: &Bridge, s: &Starters) -> Result<(), Error> {
    let project = bridge
        .project()
        .ok_or_else(|| Error::BadPath("no project is open".into()))?;
    let added = crate::species_add::layout(bridge).species;
    for &sp in &s.species {
        let s = sp as usize;
        if !(1..=crate::species_add::LAST_GAME).contains(&s) && !added.contains(&s) {
            return Err(Error::BadPath(format!("{sp} is not a Pokemon")));
        }
    }
    if !(1..=100).contains(&s.level) {
        return Err(Error::BadPath("The level is 1 to 100.".into()));
    }
    let (_, script_idx, work_species) = pair_params(bridge);
    let m = member(bridge);
    let mut b = bridge.member(m)?;
    let at = sites_for(&b, script_idx, work_species)?;
    // Which pick each name stands for, from the game's own file: a name of
    // the game's n-th starter becomes the mod's n-th.
    let original = bridge.game_member(m)?;
    let theirs = sites_for(&original, script_idx, work_species)?;
    let game_species = theirs
        .species
        .map(|site| rd16(&original, site).unwrap_or(0));
    if theirs.names.len() != at.names.len() {
        return Err(Error::Format(
            "the starter script is not the one kenon knows".into(),
        ));
    }
    for (site, sp) in at.species.iter().zip(s.species) {
        b[*site..*site + 2].copy_from_slice(&sp.to_le_bytes());
    }
    b[at.level..at.level + 2].copy_from_slice(&s.level.to_le_bytes());
    for (mine, game_site) in at.names.iter().zip(&theirs.names) {
        let was = rd16(&original, *game_site).unwrap_or(0);
        if let Some(pick) = game_species.iter().position(|&g| g == was) {
            b[*mine..*mine + 2].copy_from_slice(&s.species[pick].to_le_bytes());
        }
    }
    catalog::write_member(bridge, m, &b)?;

    // The screen's species: a rule on eidos's starter.choices event, none
    // when they are the game's.
    let io = |e: std::io::Error| Error::Missing(e.to_string());
    if s.species == game(bridge)?.species {
        if project.root.join(RULE_FILE).is_file() {
            eidos_mod::modcode::delete_rule(&project.root, RULE_FILE).map_err(io)?;
        }
    } else {
        eidos_mod::modcode::write_rule(&project.root, RULE_FILE, &rule_text(&s.species))
            .map_err(io)?;
    }
    bridge.invalidate();
    Ok(())
}

/// For a trainer whose party has a Pokemon of one of the game's starter
/// lines (Cheren and Bianca), one line per such Pokemon whose slot this
/// mod gives another starter. A line is the species whose base species
/// (a/0/2/0, the game's) is the game's starter of that slot.
pub fn trainer_mismatch(bridge: &Bridge, trainer: usize) -> Result<Vec<String>, Error> {
    let (game, now) = (game(bridge)?, current(bridge)?);
    if game.species == now.species {
        return Ok(Vec::new());
    }
    let party = std::cell::RefCell::new(Vec::new());
    crate::tables::remap_member(bridge, "trainerParties", trainer, "species", &|v| {
        party.borrow_mut().push(v as usize);
        crate::tables::Remap::Keep
    })?;
    let base = |s: usize| {
        bridge
            .game_member(Member { arc: 20, index: s })
            .ok()
            .and_then(|b| rd16(&b, 0))
    };
    let names = crate::tables::bank_strings(
        bridge,
        &crate::tables::BankRef {
            archive: 2,
            bank: 70,
        },
    );
    let name = |s: usize| {
        names
            .get(s)
            .cloned()
            .unwrap_or_else(|| format!("Pokemon {s}"))
    };
    const SLOTS: [&str; 3] = ["left", "middle", "right"];
    let mut out = Vec::new();
    for s in party.into_inner() {
        let Some(slot) = base(s).and_then(|b| game.species.iter().position(|&g| g == b)) else {
            continue;
        };
        if now.species[slot] != game.species[slot] {
            out.push(format!(
                "{} does not match this mod's starters (the {} one is {}).",
                name(s),
                SLOTS[slot],
                name(now.species[slot] as usize)
            ));
        }
    }
    out.dedup();
    Ok(out)
}

/// The species kenon's starter rule sets, when the mod has it.
pub fn rule_species(project: &crate::project::Project) -> Option<[u16; 3]> {
    let text = std::fs::read_to_string(project.root.join(RULE_FILE)).ok()?;
    let mut out = [0u16; 3];
    let mut found = 0;
    for line in text.lines() {
        let words: Vec<&str> = line.split('#').next()?.split_whitespace().collect();
        if let ["do", "set", field, value] = words.as_slice() {
            let slot = field.strip_prefix("event.species")?.parse::<usize>().ok()?;
            *out.get_mut(slot)? = value.parse().ok()?;
            found += 1;
        }
    }
    (found > 0).then_some(out)
}

/// The game's three.
pub(crate) const GAME: [u16; 3] = [495, 498, 501];

/// The species of the rule file when it is the one kenon writes, unchanged.
pub(crate) fn own_rule(project: &crate::project::Project) -> Option<[u16; 3]> {
    let species = rule_species(project)?;
    let text = std::fs::read_to_string(project.root.join(RULE_FILE)).ok()?;
    let words = |t: &str| t.split_whitespace().map(String::from).collect::<Vec<_>>();
    (words(&text) == words(&rule_text(&species))).then_some(species)
}

/// The rule that shows `species` on the starter screen.
pub fn rule_text(species: &[u16; 3]) -> String {
    let [a, b, c] = species;
    format!(
        "# Written by kenon (Starters): the starter screen's species, left to right.\n\
         language 1\n\
         rule starters on {EVENT}\n    \
         do set event.species0 {a}\n    \
         do set event.species1 {b}\n    \
         do set event.species2 {c}\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file of one script: screen, three sets of 0x8021, give at level 5.
    fn script() -> Vec<u8> {
        let mut code: Vec<u8> = Vec::new();
        let mut op = |o: u16, words: &[u16]| {
            code.extend_from_slice(&o.to_le_bytes());
            for w in words {
                code.extend_from_slice(&w.to_le_bytes());
            }
        };
        op(OP_SCREEN, &[0x8020]);
        op(OP_SET, &[WORK_SPECIES_BW1, 495]);
        op(OP_SET, &[WORK_SPECIES_BW1, 498]);
        op(OP_SET, &[WORK_SPECIES_BW1, 501]);
        op(OP_GIVE, &[0x8010, WORK_SPECIES_BW1, 0, 5]);
        op(OP_SET, &[WORK_SPECIES_BW1, 0]);
        // Two names: slot 1 = Oshawott, slot 1 = Snivy (u8 slot, u16 species).
        for sp in [501u16, 495] {
            code.extend_from_slice(&OP_NAME.to_le_bytes());
            code.push(1);
            code.extend_from_slice(&sp.to_le_bytes());
        }
        code.extend_from_slice(&2u16.to_le_bytes());
        let mut b = Vec::new();
        // Nine entries, all pointing at the code; script 9 is the one read.
        let entries: i32 = 9;
        let code_at = entries * 4 + 2;
        for i in 0..entries {
            let field_end = i * 4 + 4;
            b.extend_from_slice(&(code_at - field_end).to_le_bytes());
        }
        b.extend_from_slice(&HEADER_END.to_le_bytes());
        b.extend_from_slice(&code);
        b
    }

    #[test]
    fn reads_and_finds_sites() {
        let b = script();
        let s = read(&b, SCRIPT_BW1, WORK_SPECIES_BW1).unwrap();
        assert_eq!(
            s,
            Starters {
                species: [495, 498, 501],
                level: 5
            }
        );
        let names: Vec<u16> = sites(&b)
            .unwrap()
            .names
            .iter()
            .map(|&at| rd16(&b, at).unwrap())
            .collect();
        assert_eq!(names, [501, 495]);
    }

    #[test]
    fn rule_passes_the_checker() {
        let text = rule_text(&[252, 255, 258]);
        let found = crate::modcode::check_rule_ctx(
            &text,
            Some(EVENT),
            crate::modcode::RuleContext::default(),
        );
        assert!(found.is_empty(), "{found:?}");
        assert_eq!(crate::modcode::rule_event(&text).as_deref(), Some(EVENT));
    }

    #[test]
    fn refuses_another_script() {
        let mut b = script();
        // No screen opcode: not the starter scene.
        let at = 9 * 4 + 2;
        b[at..at + 2].copy_from_slice(&0u16.to_le_bytes());
        assert!(read(&b, SCRIPT_BW1, WORK_SPECIES_BW1).is_err());
    }
}
