//! New Pokemon: a species added after the game's own, copied from one that
//! exists, in every archive a species lives in.
//!
//! Ids. The game reads a species' files at member = id, and ids 650..714
//! are taken (eggs, alternate forms, the Substitute doll: eidos
//! docs/research/limits/species-data.md, species-assets.md). New species
//! start at 715, the first id whose sprite and icon members lie past the
//! end of their archives, so nothing has to move. Ids 652..714 stay unused.
//!
//! Forms. A new species' forms take slots from 715 up too (see [`Layout`]),
//! one run of them in every archive, which the stats record's first-form
//! fields point at. Species keep their ids for good; a run of forms moves
//! only when it grows and the slot after it is taken. Slots may be unused.
//!
//! What one species is, by archive (member index for species `n`):
//!
//! | archive          | members              | what                         |
//! |------------------|----------------------|------------------------------|
//! | a/0/1/6 (16)     | n                    | stats (60 bytes)             |
//! | a/0/1/8 (18)     | n                    | level-up learnset            |
//! | a/0/1/9 (19)     | n                    | evolutions (42 bytes)        |
//! | a/1/2/3 (123)    | n                    | egg moves                    |
//! | a/0/2/0 (20)     | n                    | base species (u16)           |
//! | a/1/9/4 (194)    | n                    | cry record (4 bytes)         |
//! | a/0/0/4 (4)      | 20 n .. 20 n + 19    | battle sprites and palettes  |
//! | a/0/0/7 (7)      | 7 + 2 n, 8 + 2 n     | party icon                   |
//! | a/1/6/7 (167)    | n + 5                | footprint                    |
//!
//! Text lines (a/0/0/2): 70 name, 284 name in capitals, 281 name with its
//! article, 260 category, 235 and 236 Pokedex entry. Form name, height and
//! weight (banks 244, 245, 268) have 727 lines, the game's species then its
//! forms; a slot the mod adds is line 727 + (slot - 715), as eidos reads it
//! (DEX_BANKS).
//!
//! eidos files: `limit.species` (the last species), `icon_palette.txt` (a
//! row per slot) and `cries.txt` (crate::cries).

use std::collections::{BTreeMap, BTreeSet};

use crate::bridge::{Bridge, Error, Member};
use crate::catalog;
use crate::content::Removed;
use crate::project::{Project, LANGUAGES};
use crate::tables;

/// The first id a new species gets.
pub const FIRST_NEW: usize = 715;
/// The game's last species.
pub const LAST_GAME: usize = 649;
/// Species ids are 11 bits in wild and trainer records.
pub const CEILING: usize = 2047;
const LIMIT_KEY: &str = "limit.species";

/// The archives with one member (or block) per species: (archive, members
/// per species, first member's offset) for the given game pair.
fn archives(pair: crate::pair::Pair) -> [(u16, usize, usize); 9] {
    [
        (16, 1, 0),
        (18, 1, 0),
        (19, 1, 0),
        (123, 1, 0),
        (20, 1, 0),
        (194, 1, 0),
        (4, 20, 0),
        (7, 2, pair.first_icon()),
        (167, 1, 5),
    ]
}

const ARCHIVES: [(u16, usize, usize); 9] = [
    (16, 1, 0),
    (18, 1, 0),
    (19, 1, 0),
    (123, 1, 0),
    (20, 1, 0),
    (194, 1, 0),
    (4, 20, 0),
    (7, 2, 7),
    (167, 1, 5),
];

/// kenon's note of the game's Pokemon (or form slot) that each slot of the
/// mod was made from: `<slot> = <game slot>` lines.
pub(crate) const SOURCES: &str = "kenon_pokemon.txt";

fn sources(project: &Project) -> BTreeMap<usize, usize> {
    std::fs::read_to_string(project.data.join(SOURCES))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            let (slot, from) = l.split_once('=')?;
            Some((slot.trim().parse().ok()?, from.trim().parse().ok()?))
        })
        .collect()
}

fn write_sources(project: &Project, all: &BTreeMap<usize, usize>) -> std::io::Result<()> {
    let path = project.data.join(SOURCES);
    if all.is_empty() {
        return if path.is_file() {
            std::fs::remove_file(path)
        } else {
            Ok(())
        };
    }
    let mut text = String::from("# Written by kenon: the Pokemon each added one was made from.\n");
    for (slot, from) in all {
        text.push_str(&format!("{slot} = {from}\n"));
    }
    std::fs::write(path, text)
}

/// The game's slot that a slot goes back to: its own, or what the mod's
/// was made from.
fn game_source(project: &Project, slot: usize) -> Option<usize> {
    if slot < project.pair.first_new_species() {
        Some(slot)
    } else {
        sources(project).get(&slot).copied()
    }
}

/// Puts a member of a slot the mod adds back to the one of the Pokemon it
/// was made from. False when the member is no such slot's.
pub(crate) fn revert(bridge: &Bridge, m: Member) -> Result<bool, Error> {
    let pair = bridge.pair();
    let first_new = pair.first_new_species();
    let Some(&(arc, per, base)) = archives(pair).iter().find(|a| a.0 == m.arc) else {
        return Ok(false);
    };
    if m.index < base + first_new * per {
        return Ok(false);
    }
    let l = layout(bridge);
    let (slot, k) = ((m.index - base) / per, (m.index - base) % per);
    if !(l.species.contains(&slot) || l.form_at(slot).is_some()) {
        return Ok(false);
    }
    let project = project_of(bridge)?;
    let from = game_source(project, slot).ok_or_else(|| {
        Error::BadPath(
            "An older kenon added this Pokemon and did not note which one it was made from, \
             so kenon cannot revert it."
                .into(),
        )
    })?;
    let game = member(arc, per, base, from, k);
    let bytes = match arc {
        EVOLUTION_ARC => vec![0u8; 42],
        BASE_SPECIES_ARC => return Ok(true),
        // Its forms stay its own.
        STATS_ARC => {
            let mut record = bridge.game_member(game)?;
            let own = bridge.member(m)?;
            record[28..33].copy_from_slice(&own[28..33]);
            record
        }
        _ => bridge
            .base_archive(arc)?
            .raw(game.index)
            .map_err(|e| Error::Missing(e.to_string()))?
            .to_vec(),
    };
    project
        .write_member(arc, m.index, &bytes)
        .map_err(|e| Error::Missing(e.to_string()))?;
    if arc == ICON_ARC {
        let game = game_icon_palette(bridge, from).unwrap_or(0);
        set_icon_palette(bridge, slot, game & 0xF, game >> 4)?;
    }
    bridge.invalidate();
    Ok(true)
}

/// Text banks with one line per species, and how a new species' line is
/// made.
const TEXTS: [(usize, Line); 6] = [
    (70, Line::Name),
    (284, Line::Caps),
    (281, Line::Copy),
    (260, Line::Copy),
    (235, Line::Copy),
    (236, Line::Copy),
];

#[derive(Clone, Copy)]
enum Line {
    Name,
    Caps,
    Copy,
}

const TEXT_ARC: u16 = 2;
pub(crate) const STATS_ARC: u16 = 16;
const EVOLUTION_ARC: u16 = 19;
const BASE_SPECIES_ARC: u16 = 20;

fn project_of(bridge: &Bridge) -> Result<&std::sync::Arc<Project>, Error> {
    bridge.project().ok_or_else(|| {
        Error::BadPath("no project is open: a new Pokemon needs a mod to go in".into())
    })
}

/// The mod's slots: its species, one id each, and the run of form slots of
/// each. Form f (1 and up) of species S
/// is slot F + f - 1 in every archive, F being S's stats record's first
/// form (formStatsIndex, with formSpriteIndex equal to it: eidos's rule
/// for species past 714).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Layout {
    /// First slot id for added species on this game pair (715 BW1, 754 BW2).
    pub first: usize,
    /// The species the mod adds.
    pub species: BTreeSet<usize>,
    /// The last species the mod adds (first - 1 when none).
    pub last: usize,
    /// Each species' form slots, form 1 first.
    pub forms: BTreeMap<usize, Vec<usize>>,
    /// Game Pokemon whose form pictures the mod moved to its slots (their
    /// forms share the species' stats): species to its form slots.
    pub game: BTreeMap<usize, Vec<usize>>,
}

impl Layout {
    /// One past the highest slot in use.
    pub(crate) fn end(&self) -> usize {
        let first = self.first.max(FIRST_NEW);
        self.forms
            .values()
            .chain(self.game.values())
            .flatten()
            .map(|s| s + 1)
            .max()
            .unwrap_or(0)
            .max(self.last + 1)
            .max(first)
    }

    /// The species and form (1 and up) a form slot holds: a form of a
    /// Pokemon the mod adds, or a game Pokemon's moved form.
    pub fn form_at(&self, slot: usize) -> Option<(usize, usize)> {
        self.forms
            .iter()
            .chain(&self.game)
            .find_map(|(&s, v)| v.iter().position(|&x| x == slot).map(|i| (s, i + 1)))
    }
}

/// `limit.species` in the mod's manifest, read fresh from disk.
fn limit_of(project: &Project) -> Option<usize> {
    let fresh = Project::open(&project.root).ok()?;
    fresh.manifest.other.iter().find_map(|line| {
        let (k, v) = line.split('#').next()?.split_once('=')?;
        if k.trim() == LIMIT_KEY {
            v.trim().parse().ok()
        } else {
            None
        }
    })
}

/// Where the mod's species and forms are.
pub fn layout(bridge: &Bridge) -> Layout {
    let first_new = bridge.pair().first_new_species();
    let Some(project) = bridge.project() else {
        return Layout {
            first: first_new,
            species: BTreeSet::new(),
            last: first_new - 1,
            forms: BTreeMap::new(),
            game: BTreeMap::new(),
        };
    };
    // A species is its own base species; form slots name theirs.
    let mut species: BTreeSet<usize> = project
        .members(BASE_SPECIES_ARC)
        .into_iter()
        .filter(|&m| {
            m >= first_new
                && project
                    .member(BASE_SPECIES_ARC, m)
                    .is_some_and(|b| b.len() >= 2 && u16::from_le_bytes([b[0], b[1]]) as usize == m)
        })
        .collect();
    // Pre-0.4.2 or manually edited mods may set `limit.species` with stats
    // records present even if a/0/2/0 (base species) was not written.
    if let Some(lim) = limit_of(project).filter(|&l| l >= first_new) {
        for m in first_new..=lim {
            if project.member(STATS_ARC, m).is_some() && project.member(BASE_SPECIES_ARC, m).is_none()
            {
                species.insert(m);
            }
        }
    }
    let last = species.last().copied().unwrap_or(first_new - 1);
    let mut forms = BTreeMap::new();
    for &s in &species {
        let Ok(rec) = bridge.member(Member {
            arc: STATS_ARC,
            index: s,
        }) else {
            continue;
        };
        let n = rec.get(32).copied().unwrap_or(1) as usize;
        let stats_first = rec
            .get(28..30)
            .map_or(0, |b| u16::from_le_bytes([b[0], b[1]]) as usize);
        let sprite_first = rec
            .get(30..32)
            .map_or(0, |b| u16::from_le_bytes([b[0], b[1]]) as usize);
        let first = if stats_first >= first_new {
            stats_first
        } else {
            sprite_first
        };
        if n > 1 && first >= first_new {
            forms.insert(s, (first..first + n - 1).collect());
        }
    }
    let mut game = BTreeMap::new();
    for g in 1..=LAST_GAME {
        if project.member(STATS_ARC, g).is_none() {
            continue;
        }
        let Ok(rec) = bridge.member(Member {
            arc: STATS_ARC,
            index: g,
        }) else {
            continue;
        };
        let stats_first = u16::from_le_bytes([rec[28], rec[29]]) as usize;
        let sprite_first = u16::from_le_bytes([rec[30], rec[31]]) as usize;
        let n = rec[32] as usize;
        let first = if sprite_first >= first_new {
            sprite_first
        } else {
            stats_first
        };
        if n > 1 && first >= first_new {
            game.insert(g, (first..first + n - 1).collect());
        }
    }
    Layout {
        first: first_new,
        species,
        last,
        forms,
        game,
    }
}

/// The species ids the mod adds (715 and up), then its form slots, then
/// the slots of game Pokemon's moved forms.
pub fn added(bridge: &Bridge) -> Vec<usize> {
    let l = layout(bridge);
    let mut out: Vec<usize> = l.species.iter().copied().collect();
    out.extend(l.forms.values().flatten());
    out.extend(l.game.values().flatten());
    out
}

/// Every member of one slot, in ARCHIVES order.
type SlotData = Vec<Vec<u8>>;

/// Where an archive's members start in a SlotData.
fn pos(arc: u16) -> usize {
    let mut at = 0;
    for &(a, per, _) in &ARCHIVES {
        if a == arc {
            return at;
        }
        at += per;
    }
    unreachable!("archive {arc} is not a species archive")
}

/// A slot's members as stored, so a copy keeps the game's packing (battle
/// sprites and footprints are LZ packed, party icons raw). The records
/// this module edits (stats, evolutions, base species) are raw in the game
/// and are read unpacked.
fn read_slot(bridge: &Bridge, slot: usize) -> SlotData {
    let mut out = Vec::new();
    for &(arc, per, base) in &archives(bridge.pair()) {
        for k in 0..per {
            let m = member(arc, per, base, slot, k);
            let bytes = if matches!(arc, STATS_ARC | EVOLUTION_ARC | BASE_SPECIES_ARC) {
                bridge.member(m)
            } else {
                bridge.member_stored(m)
            };
            out.push(bytes.unwrap_or_default());
        }
    }
    out
}

/// A slot's new contents: where they come from (the slot itself when
/// unmoved, so unchanged members are not written again) and its icon
/// palette row.
struct Planned {
    kind: SlotKind,
    src: Option<usize>,
    /// The first slot of the run of forms it is in, when that is set.
    run: Option<usize>,
    /// The game's slot it was made from, when known.
    from: Option<usize>,
    data: SlotData,
    palette: Vec<u32>,
    /// Its lines in DEX_BANKS.
    dex: Vec<String>,
    /// Its lines in DEX_BANKS' files for one language (the modder's
    /// translations), per bank, by language.
    dex_lang: Vec<BTreeMap<&'static str, String>>,
}

/// What a slot holds: a species or form of the mod (every member), the
/// pictures of a game Pokemon's form (battle sprites and party icon), or
/// only the two palettes of a form that shares its species' sprite.
#[derive(Clone, Copy, PartialEq)]
enum SlotKind {
    Full,
    Pictures,
    Palettes,
}

impl SlotKind {
    fn writes(self, arc: u16, k: usize) -> bool {
        match self {
            SlotKind::Full => true,
            // A game Pokemon's moved form: its pictures, its stats record
            // (the Pokedex lists forms with records of their own) and the
            // level-up moves, which the game reads by that record's number.
            SlotKind::Pictures => [SPRITE_ARC, ICON_ARC, STATS_ARC, LEARNSET_ARC].contains(&arc),
            SlotKind::Palettes => {
                (arc == SPRITE_ARC && (k == 18 || k == 19))
                    || arc == STATS_ARC
                    || arc == LEARNSET_ARC
            }
        }
    }
}

const SPRITE_ARC: u16 = 4;
const ICON_ARC: u16 = 7;
const LEARNSET_ARC: u16 = 18;
/// The record's formSpriteShared bit (byte 0x21).
pub(crate) const SHARED: u8 = 0x80;
/// The game's form pictures: slot 652 + k for picture k (formSpriteIndex +
/// form - 1); shared-sprite forms' palettes at a/0/0/4 member 0x37AD + 2k
/// (+1 shiny) (eidos sdk/form_gfx.c).
pub(crate) const GAME_FORM_SLOTS: usize = 652;
pub(crate) const GAME_FORM_PALETTES: usize = 0x37AD;
/// Arceus: its form is its type (Multitype).
const ARCEUS: usize = 493;
/// The most forms a species has, its own included: the form count is a
/// byte at 0x20 (eidos holds forms up to 255 in play, the wild tables up
/// to 31).
pub const MAX_FORMS: usize = 256;

fn planned(bridge: &Bridge, project: &Project, slot: usize) -> Planned {
    Planned {
        kind: SlotKind::Full,
        src: Some(slot),
        run: None,
        from: game_source(project, slot),
        data: read_slot(bridge, slot),
        palette: project
            .table_rows(ICON_PALETTE)
            .get(&slot)
            .cloned()
            .unwrap_or_else(|| palette_row(icon_palette(bridge, slot))),
        dex: dex_lines(bridge, slot),
        dex_lang: dex_lang(project, slot),
    }
}

/// The Pokedex banks (form name, height, weight). eidos reads a slot the mod
/// adds at line `pair.dex_records() + (slot - pair.first_new_species())`.
pub(crate) const DEX_BANKS: [usize; 3] = [244, 245, 268];

/// A slot's line in the DEX_BANKS: a game species' own, a mod slot's past
/// the game's lines.
pub(crate) fn dex_line_for(pair: crate::pair::Pair, slot: usize) -> usize {
    let first = pair.first_new_species();
    if slot >= first {
        pair.dex_records() + slot - first
    } else {
        slot
    }
}

fn dex_lines(bridge: &Bridge, slot: usize) -> Vec<String> {
    let idx = dex_line_for(bridge.pair(), slot);
    DEX_BANKS
        .iter()
        .map(|&b| line(bridge, b, idx).unwrap_or_default())
        .collect()
}

/// Height (0.1 m) and weight (0.1 kg) in a stats record.
const HEIGHT_AT: usize = 36;
const WEIGHT_AT: usize = 38;
const HEIGHT_BANK: usize = 245;
const WEIGHT_BANK: usize = 268;

/// The Pokedex's height and weight text in a language's units, as the game
/// writes them: "0,7 m" and "6,9 kg" in fr, de, it and es (every species
/// of Black and White in those languages), "2'04\"" and "15.2 lbs." in en.
/// English heights match every species; pounds are the weight over the
/// defined pound, which reads 0.1 lb high for 7 game species (eidos makes
/// the lines of other languages the same way).
pub fn size_text(height: u16, weight: u16, lang: &str) -> (String, String) {
    if lang == "en" {
        let inches = (f64::from(height) * 10.0 / 2.54).round() as u32;
        let tenths = (f64::from(weight) / 0.453_592_37).round() as u32;
        (
            format!("{}'{:02}\"", inches / 12, inches % 12),
            format!("{}.{} lbs.", tenths / 10, tenths % 10),
        )
    } else {
        (
            format!("{},{} m", height / 10, height % 10),
            format!("{},{} kg", weight / 10, weight % 10),
        )
    }
}

/// After a stats record's height or weight changed: its Pokedex height or
/// weight line, written again in the ROM's units, and in each other
/// language's where they differ (a game species' line in that language
/// is the game's, so it would keep the old value). Only slots with a line
/// of their own (the game's species and the mod's slots; the game's form
/// records share their species'), and only from a ROM of a language eidos
/// runs.
pub fn size_changed(bridge: &Bridge, slot: usize, old: &[u8], new: &[u8]) -> Result<(), Error> {
    let crate::source::Source::Rom(rom) = bridge.source() else {
        return Ok(());
    };
    let Some(lang) = crate::reference::language_of(rom) else {
        return Ok(());
    };
    let first_new = bridge.pair().first_new_species();
    if slot == 0 || (slot > LAST_GAME && slot < first_new) || new.len() < WEIGHT_AT + 2 {
        return Ok(());
    }
    let Some(project) = bridge.project() else {
        return Ok(());
    };
    let u16_at = |b: &[u8], at: usize| b.get(at..at + 2).map(|x| u16::from_le_bytes([x[0], x[1]]));
    let (h, w) = (
        u16_at(new, HEIGHT_AT).unwrap(),
        u16_at(new, WEIGHT_AT).unwrap(),
    );
    let line = dex_line_for(bridge.pair(), slot);
    for (k, at, bank) in [(0, HEIGHT_AT, HEIGHT_BANK), (1, WEIGHT_AT, WEIGHT_BANK)] {
        if u16_at(old, at) == u16_at(new, at) {
            continue;
        }
        let pick = |l: &str| {
            let (height, weight) = size_text(h, w, l);
            if k == 0 {
                height
            } else {
                weight
            }
        };
        let plain = pick(lang);
        let mapped = project.pair.text_bank(bank);
        let mut lines = project.msg_lines(TEXT_ARC, mapped);
        lines.insert(line, plain.clone());
        write_lines(project, bank, &lines)?;
        // Every other language in its own units, where they differ.
        for &l in &LANGUAGES {
            let text = pick(l);
            let mut lines = project.msg_lines_in(TEXT_ARC, mapped, Some(l));
            if text == plain {
                lines.remove(&line);
            } else {
                lines.insert(line, text);
            }
            write_lines_in(project, bank, Some(l), &lines)?;
        }
    }
    bridge.invalidate();
    Ok(())
}

/// A slot's lines in the DEX_BANKS' files for one language.
fn dex_lang(project: &Project, slot: usize) -> Vec<BTreeMap<&'static str, String>> {
    let idx = dex_line_for(project.pair, slot);
    DEX_BANKS
        .iter()
        .map(|&b| lang_lines(project, b, idx))
        .collect()
}

/// A line of a bank's files for one language, by language.
fn lang_lines(project: &Project, bank: usize, index: usize) -> BTreeMap<&'static str, String> {
    let mapped = project.pair.text_bank(bank);
    LANGUAGES
        .iter()
        .filter_map(|&l| {
            let s = project
                .msg_lines_in(TEXT_ARC, mapped, Some(l))
                .remove(&index)?;
            Some((l, s))
        })
        .collect()
}

/// Each species the mod adds, with its forms.
type Plan = BTreeMap<usize, (Planned, Vec<Planned>)>;

/// The plan for the layout as it is: every species and its forms.
fn plan_of(bridge: &Bridge, project: &Project, l: &Layout) -> Plan {
    l.species
        .iter()
        .map(|&s| {
            let forms = l
                .forms
                .get(&s)
                .map(|v| {
                    v.iter()
                        .map(|&f| Planned {
                            run: Some(v[0]),
                            ..planned(bridge, project, f)
                        })
                        .collect()
                })
                .unwrap_or_default();
            (s, (planned(bridge, project, s), forms))
        })
        .collect()
}

/// A stats record's form fields: the first form's slot (0: none) and the
/// number of forms, the base one included.
fn set_forms(stats: &mut [u8], first: usize, count: usize) {
    if stats.len() >= 34 {
        stats[28..30].copy_from_slice(&(first as u16).to_le_bytes()); // formStatsIndex
        stats[30..32].copy_from_slice(&(first as u16).to_le_bytes()); // formSpriteIndex
        stats[32] = count as u8; // formCount
        stats[33] &= !0x80; // formSpriteShared
    }
}

/// Writes the mod's slots as `plan` lays them out: each species at its id,
/// each run of forms where it is, or in the next free slots. Fixes each
/// stats record's form fields, each base species member and the icon
/// palette rows, reverts the slots no longer used and sets
/// `limit.species`. All of `plan` is read before this.
fn apply(bridge: &Bridge, project: &Project, plan: Plan, old: &Layout) -> Result<(), Error> {
    let game = game_plan_of(bridge, project, old);
    apply_with(bridge, project, plan, game, old)
}

/// The moved form pictures of game Pokemon, as they are.
fn game_plan_of(bridge: &Bridge, project: &Project, l: &Layout) -> Vec<(usize, Vec<Planned>)> {
    l.game
        .iter()
        .map(|(&g, slots)| {
            let shared = bridge
                .member(Member {
                    arc: STATS_ARC,
                    index: g,
                })
                .is_ok_and(|r| r[33] & SHARED != 0);
            let kind = if shared {
                SlotKind::Palettes
            } else {
                SlotKind::Pictures
            };
            (
                g,
                slots
                    .iter()
                    .map(|&s| Planned {
                        kind,
                        run: Some(slots[0]),
                        ..planned(bridge, project, s)
                    })
                    .collect(),
            )
        })
        .collect()
}

fn apply_with(
    bridge: &Bridge,
    project: &Project,
    plan: Plan,
    game: Vec<(usize, Vec<Planned>)>,
    old: &Layout,
) -> Result<(), Error> {
    let io = |e: std::io::Error| Error::Missing(e.to_string());
    let last = plan.keys().last().copied();
    let mut taken: BTreeSet<usize> = plan.keys().copied().collect();
    // Runs that can stay where they are, before any that need a new place.
    let groups = || {
        plan.iter()
            .map(|(id, (_, f))| (id, f))
            .chain(game.iter().map(|(g, f)| (g, f)))
            .filter(|(_, f)| !f.is_empty())
    };
    let mut runs: BTreeMap<usize, usize> = BTreeMap::new();
    for still in [true, false] {
        for (&s, forms) in groups() {
            if still {
                let Some(first) = forms.iter().find_map(|f| f.run) else {
                    continue;
                };
                // Slots of other runs are taken too, whoever comes first.
                let free = (first..first + forms.len()).all(|x| {
                    x <= CEILING
                        && !taken.contains(&x)
                        && old.form_at(x).is_none_or(|(o, _)| o == s)
                });
                if free {
                    taken.extend(first..first + forms.len());
                    runs.insert(s, first);
                }
            } else if let std::collections::btree_map::Entry::Vacant(run) = runs.entry(s) {
                let first = crate::templates::next_free(
                    project,
                    "species",
                    taken.last().map_or(FIRST_NEW, |t| t + 1).max(FIRST_NEW),
                );
                if first + forms.len() > CEILING + 1 {
                    return Err(Error::BadPath(format!("Pokemon ids stop at {CEILING}")));
                }
                taken.extend(first..first + forms.len());
                run.insert(first);
            }
        }
    }
    let mut out: Vec<(usize, Planned)> = Vec::new();
    for (id, (mut sp, forms)) in plan {
        let first = runs.get(&id).copied().unwrap_or(0);
        set_forms(&mut sp.data[pos(STATS_ARC)], first, forms.len() + 1);
        sp.data[pos(BASE_SPECIES_ARC)] = (id as u16).to_le_bytes().to_vec();
        out.push((id, sp));
        let n = forms.len() + 1;
        for (slot, mut f) in (first..).zip(forms) {
            // A form's record as the game's are: no form slots of its own,
            // the species' form count.
            set_forms(&mut f.data[pos(STATS_ARC)], 0, n);
            f.data[pos(BASE_SPECIES_ARC)] = (id as u16).to_le_bytes().to_vec();
            out.push((slot, f));
        }
    }
    // Game Pokemon's moved form pictures follow; their record points at
    // the first (formSpriteIndex) and counts them.
    for (g, forms) in game {
        let first = runs.get(&g).copied().unwrap_or(0);
        let mut rec = bridge.member(Member {
            arc: STATS_ARC,
            index: g,
        })?;
        let n = forms.len() + 1;
        // The base record without its form fields: what a form's record
        // copies when it has none yet.
        let mut base = rec.clone();
        set_forms(&mut base, 0, n);
        // formStatsIndex and formSpriteIndex both at the first slot, as for
        // an added species (eidos lists the forms in the Pokedex).
        rec[28..30].copy_from_slice(&(first as u16).to_le_bytes());
        rec[30..32].copy_from_slice(&(first as u16).to_le_bytes());
        rec[32] = n as u8;
        project.write_member(STATS_ARC, g, &rec).map_err(io)?;
        let moves = learnset(bridge, g)?;
        for (i, mut f) in forms.into_iter().enumerate() {
            let stats = &mut f.data[pos(STATS_ARC)];
            if stats.len() < 34 {
                *stats = base.clone();
            }
            set_forms(stats, 0, n);
            let own = &mut f.data[pos(LEARNSET_ARC)];
            if own.is_empty() {
                *own = moves.clone();
            }
            let stats = &mut f.data[pos(STATS_ARC)];
            // Multitype: Arceus's form is its type.
            if g == ARCEUS {
                stats[6] = (i + 1) as u8;
                stats[7] = (i + 1) as u8;
            }
            out.push((first + i, f));
        }
    }
    let made = out.iter().filter_map(|(slot, p)| Some((*slot, p.from?)));
    write_sources(project, &made.collect()).map_err(io)?;
    let pair = bridge.pair();
    let first_new = pair.first_new_species();
    let dex_game = pair.dex_records();
    let arcs = archives(pair);
    let mut rows: BTreeMap<usize, Vec<u32>> = project
        .table_rows(ICON_PALETTE)
        .into_iter()
        .filter(|(i, _)| *i < first_new)
        .collect();
    for (slot, p) in &out {
        let same = (p.src == Some(*slot)).then(|| read_slot(bridge, *slot));
        let mut at = 0;
        for &(arc, per, base) in &arcs {
            for k in 0..per {
                let bytes = &p.data[at];
                if p.kind.writes(arc, k) && same.as_ref().is_none_or(|s| &s[at] != bytes) {
                    project
                        .write_member(arc, base + slot * per + k, bytes)
                        .map_err(io)?;
                }
                at += 1;
            }
        }
        if p.kind != SlotKind::Palettes {
            rows.insert(*slot, p.palette.clone());
        }
    }
    let used = old
        .species
        .iter()
        .chain(old.forms.values().flatten())
        .chain(old.game.values().flatten());
    for &slot in used.filter(|s| !taken.contains(s)) {
        for &(arc, per, base) in &arcs {
            for k in 0..per {
                project
                    .revert_member(arc, base + slot * per + k)
                    .map_err(io)?;
            }
        }
    }
    project.write_table_rows(ICON_PALETTE, &rows).map_err(io)?;
    // The Pokedex lines: the game's records, then one per slot in slot order.
    for (k, &bank) in DEX_BANKS.iter().enumerate() {
        let mapped = pair.text_bank(bank);
        let mut lines: BTreeMap<usize, String> = project
            .msg_lines(TEXT_ARC, mapped)
            .into_iter()
            .filter(|(i, _)| *i < dex_game)
            .collect();
        for (slot, p) in &out {
            lines.insert(
                dex_line_for(pair, *slot),
                p.dex.get(k).cloned().unwrap_or_default(),
            );
        }
        write_lines(project, bank, &lines)?;
        // The modder's translations of them move with their slot.
        for &lang in &LANGUAGES {
            let mut lines: BTreeMap<usize, String> = project
                .msg_lines_in(TEXT_ARC, mapped, Some(lang))
                .into_iter()
                .filter(|(i, _)| *i < dex_game)
                .collect();
            for (slot, p) in &out {
                if let Some(s) = p.dex_lang.get(k).and_then(|m| m.get(lang)) {
                    lines.insert(dex_line_for(pair, *slot), s.clone());
                }
            }
            write_lines_in(project, bank, Some(lang), &lines)?;
        }
    }
    set_limit(project, last)
}

fn member(arc: u16, per: usize, base: usize, id: usize, k: usize) -> Member {
    Member {
        arc,
        index: base + id * per + k,
    }
}

/// Puts blank battle sprites of `sprite`'s size into a slot's members.
fn blank_into(
    bridge: &Bridge,
    data: &mut SlotData,
    sprite: Option<(u16, u16)>,
) -> Result<(), Error> {
    let Some((w, h)) = sprite else {
        return Ok(());
    };
    for (k, bytes) in crate::blank_sprite::members(bridge, w, h)?
        .into_iter()
        .enumerate()
    {
        if let Some(bytes) = bytes {
            data[pos(SPRITE_ARC) + k] = bytes;
        }
    }
    Ok(())
}

/// Replaces the battle sprites of a slot the mod adds (a species or a
/// form) with blank ones of `width` x `height`. Its palettes stay.
pub fn blank_sprites(bridge: &Bridge, slot: usize, width: u16, height: u16) -> Result<(), Error> {
    let project = project_of(bridge)?;
    let l = layout(bridge);
    if !(l.species.contains(&slot) || l.form_at(slot).is_some()) {
        return Err(Error::BadPath(format!(
            "{slot} is not a Pokemon or form the mod adds"
        )));
    }
    for (k, bytes) in crate::blank_sprite::members(bridge, width, height)?
        .into_iter()
        .enumerate()
    {
        if let Some(bytes) = bytes {
            project
                .write_member(SPRITE_ARC, 20 * slot + k, &bytes)
                .map_err(|e| Error::Missing(e.to_string()))?;
        }
    }
    bridge.invalidate();
    Ok(())
}

/// A species to add: made from `from` (stats, moves, sprites, icon, cry,
/// Pokedex text) under `name`.
#[derive(Debug, Clone)]
pub struct New {
    /// Its id, or the next free one.
    pub id: Option<usize>,
    pub from: usize,
    pub name: String,
    /// Its battle sprites start blank at this width and height instead of
    /// copied.
    pub sprite: Option<(u16, u16)>,
}

/// Adds one species (see [`add_all`]). Returns its id.
pub fn add(
    bridge: &Bridge,
    from: usize,
    name: &str,
    sprite: Option<(u16, u16)>,
) -> Result<usize, Error> {
    let new = New {
        id: None,
        from,
        name: name.to_string(),
        sprite,
    };
    Ok(add_all(bridge, &[new])?[0])
}

/// Adds species, in order, writing the slots once. Returns their ids.
pub fn add_all(bridge: &Bridge, new: &[New]) -> Result<Vec<usize>, Error> {
    let project = project_of(bridge)?;
    let first_new = bridge.pair().first_new_species();
    let l = layout(bridge);
    let mut next = l.end();
    let mut ids = Vec::new();
    for n in new {
        let id = match n.id {
            Some(id) if id >= first_new => id,
            _ => {
                next = crate::templates::next_free(project, "species", next);
                next += 1;
                next - 1
            }
        };
        let taken = l.species.contains(&id) || l.form_at(id).is_some() || ids.contains(&id);
        if id < first_new || taken {
            return Err(Error::BadPath(format!("the number {id} is taken")));
        }
        if id > CEILING {
            return Err(Error::BadPath(format!("Pokemon ids stop at {CEILING}")));
        }
        ids.push(id);
    }
    for n in new {
        if n.name.trim().is_empty() {
            return Err(Error::BadPath("give the new Pokemon a name".into()));
        }
        if n.from == 0 || (n.from > LAST_GAME && !l.species.contains(&n.from)) {
            return Err(Error::BadPath(
                "start from a Pokemon of the game or one the mod adds".into(),
            ));
        }
    }
    let mut plan = plan_of(bridge, project, &l);
    for (n, &id) in new.iter().zip(&ids) {
        let from = n.from;
        let mut data = read_slot(bridge, from);
        data[pos(EVOLUTION_ARC)] = vec![0u8; 42];
        blank_into(bridge, &mut data, n.sprite)?;
        plan.insert(
            id,
            (
                Planned {
                    kind: SlotKind::Full,
                    src: None,
                    run: None,
                    from: game_source(project, from),
                    data,
                    palette: palette_row(icon_palette(bridge, from)),
                    // The source's height and weight; a species has no form name.
                    dex: {
                        let mut d = dex_lines(bridge, from);
                        d[0].clear();
                        d
                    },
                    dex_lang: {
                        let mut d = dex_lang(project, from);
                        d[0].clear();
                        d
                    },
                },
                Vec::new(),
            ),
        );
    }
    apply(bridge, project, plan, &l)?;
    let base = |species: usize| crate::cries::Key { species, form: 0 };
    for (n, &id) in new.iter().zip(&ids) {
        // Its cry: the source's.
        let cry = crate::cries::current(project, base(n.from));
        crate::cries::set(project, base(id), Some(cry)).map_err(Error::Missing)?;
        // Its Pokedex search shape: the source's. The letter group is left
        // to eidos, which takes the name's first letter.
        let shape = crate::dex_search::current(bridge, project, base(n.from)).shape;
        crate::dex_search::set(
            bridge,
            project,
            base(id),
            crate::dex_search::Search {
                shape,
                letter: None,
            },
        )
        .map_err(Error::Missing)?;
    }
    new_texts(bridge, project, &ids, new)?;
    bridge.invalidate();
    Ok(ids)
}

/// `text` with the name `old` made `new`, in capitals too.
fn renamed(text: String, old: &str, new: &str) -> String {
    if old.is_empty() {
        text
    } else {
        text.replace(old, new)
            .replace(&old.to_uppercase(), &new.to_uppercase())
    }
}

/// The text lines of the species `new`, at `ids`.
fn new_texts(bridge: &Bridge, project: &Project, ids: &[usize], new: &[New]) -> Result<(), Error> {
    let display: Vec<String> = new
        .iter()
        .map(|n| crate::msg::Display(&n.name.trim().encode_utf16().collect::<Vec<_>>()).to_string())
        .collect();
    let old: Vec<String> = new
        .iter()
        .map(|n| line(bridge, 70, n.from))
        .collect::<Result<_, _>>()?;
    for &(bank, kind) in &TEXTS {
        let mut lines = project.msg_lines(TEXT_ARC, bank);
        for (k, n) in new.iter().enumerate() {
            let text = match kind {
                Line::Name => display[k].clone(),
                Line::Caps => display[k].to_uppercase(),
                Line::Copy => renamed(line(bridge, bank, n.from)?, &old[k], &display[k]),
            };
            lines.insert(ids[k], text);
        }
        write_lines(project, bank, &lines)?;
        // The source's translations of a copied line, its name in that
        // language made the new one.
        if let Line::Copy = kind {
            for lang in LANGUAGES {
                let mut lines = project.msg_lines_in(TEXT_ARC, bank, Some(lang));
                let names = project.msg_lines_in(TEXT_ARC, 70, Some(lang));
                let mut any = false;
                for (k, n) in new.iter().enumerate() {
                    if let Some(source) = lines.get(&n.from).cloned() {
                        let was = names.get(&n.from).unwrap_or(&old[k]);
                        lines.insert(ids[k], renamed(source, was, &display[k]));
                        any = true;
                    }
                }
                if any {
                    write_lines_in(project, bank, Some(lang), &lines)?;
                }
            }
        }
    }
    Ok(())
}

/// The tables whose records name a species and its form.
const FORM_TABLES: [&str; 4] = [
    "encounters",
    "trainerParties",
    "battleFacilityMons",
    "trades",
];

/// Adds a form to a species the mod adds, made from `from`: a game
/// species (its base form) or any slot the mod uses (a species or a
/// form). Returns the new form's number (1 and up). The form slots after
/// it move up one. With `sprite`, its battle sprites start blank at that
/// width and height instead of copied.
pub fn add_form(
    bridge: &Bridge,
    species: usize,
    from: usize,
    sprite: Option<(u16, u16)>,
) -> Result<usize, Error> {
    let project = project_of(bridge)?;
    let l = layout(bridge);
    if !l.species.contains(&species) {
        return Err(Error::BadPath(format!(
            "{species} is not a Pokemon the mod adds"
        )));
    }
    let mod_slot = l.species.contains(&from) || l.form_at(from).is_some();
    if from == 0 || !(from <= LAST_GAME || mod_slot) {
        return Err(Error::BadPath(
            "start from a Pokemon of the game or a Pokemon or form the mod adds".into(),
        ));
    }
    if l.end() > CEILING {
        return Err(Error::BadPath(format!("Pokemon ids stop at {CEILING}")));
    }
    let mut plan = plan_of(bridge, project, &l);
    let mut data = read_slot(bridge, from);
    data[pos(EVOLUTION_ARC)] = vec![0u8; 42];
    blank_into(bridge, &mut data, sprite)?;
    let forms = &mut plan.get_mut(&species).expect("a species the mod adds").1;
    if forms.len() + 1 >= MAX_FORMS {
        return Err(Error::BadPath(format!(
            "a Pokemon has at most {MAX_FORMS} forms"
        )));
    }
    forms.push(Planned {
        kind: SlotKind::Full,
        src: None,
        run: None,
        from: game_source(project, from),
        data,
        palette: palette_row(icon_palette(bridge, from)),
        // The source's form name (empty for a species), height and weight.
        dex: dex_lines(bridge, from),
        dex_lang: dex_lang(project, from),
    });
    let form = forms.len();
    // The source's search shape, when it differs from the species' (a form
    // with no shape takes its species').
    let source = match l.form_at(from) {
        Some((s, f)) => crate::cries::Key {
            species: s,
            form: f,
        },
        None => crate::cries::Key {
            species: from,
            form: 0,
        },
    };
    let shape = crate::dex_search::current(bridge, project, source).shape;
    let own =
        crate::dex_search::current(bridge, project, crate::cries::Key { species, form: 0 }).shape;
    apply(bridge, project, plan, &l)?;
    if shape.is_some() && shape != own {
        crate::dex_search::set(
            bridge,
            project,
            crate::cries::Key { species, form },
            crate::dex_search::Search {
                shape,
                letter: None,
            },
        )
        .map_err(Error::Missing)?;
    }
    bridge.invalidate();
    Ok(form)
}

/// A game Pokemon's forms that share its stats, as the game keeps their
/// pictures, ready to move to mod slots: per form, its battle sprites and
/// party icon (or, when they share the species' sprite, its two palettes).
fn game_forms(bridge: &Bridge, g: usize) -> Result<(Vec<u8>, Vec<Planned>), Error> {
    let rec = bridge.member(Member {
        arc: STATS_ARC,
        index: g,
    })?;
    // Forms with stats of their own (Basculin, Darmanitan): their records
    // come along.
    let stats = u16::from_le_bytes([rec[28], rec[29]]) as usize;
    let (sprite, n) = (
        u16::from_le_bytes([rec[30], rec[31]]) as usize,
        rec[32] as usize,
    );
    let shared = rec[33] & SHARED != 0;
    let mut out = Vec::new();
    for f in 1..n {
        let k = sprite + f - 1;
        let own = |data: &mut SlotData| -> Result<(), Error> {
            if stats > 0 {
                let index = stats + f - 1;
                data[pos(STATS_ARC)] = bridge.member(Member {
                    arc: STATS_ARC,
                    index,
                })?;
                data[pos(LEARNSET_ARC)] = learnset(bridge, index)?;
            }
            Ok(())
        };
        let p = if shared {
            let mut data = read_slot(bridge, g);
            own(&mut data)?;
            for shiny in 0..2 {
                data[pos(SPRITE_ARC) + 18 + shiny] = bridge.member_stored(Member {
                    arc: SPRITE_ARC,
                    index: bridge.pair().game_form_palettes() + 2 * k + shiny,
                })?;
            }
            Planned {
                kind: SlotKind::Palettes,
                src: None,
                run: None,
                from: None,
                data,
                palette: Vec::new(),
                dex: game_form_dex(bridge, g, f),
                dex_lang: Vec::new(),
            }
        } else {
            let slot = bridge.pair().game_form_slots() + k;
            let mut data = read_slot(bridge, slot);
            data[pos(STATS_ARC)] = Vec::new();
            own(&mut data)?;
            Planned {
                kind: SlotKind::Pictures,
                src: None,
                run: None,
                from: Some(slot),
                data,
                palette: palette_row(icon_palette(bridge, slot)),
                dex: game_form_dex(bridge, g, f),
                dex_lang: Vec::new(),
            }
        };
        out.push(p);
    }
    Ok((rec, out))
}

/// A moved form's Pokedex lines (form name, height, weight; eidos lists
/// the forms of a species at mod slots by them): the species' height and
/// weight, and the form's name: Arceus's form f is type f, Genesect's is
/// its drive (the game's four, then those types.txt gives).
fn game_form_dex(bridge: &Bridge, g: usize, f: usize) -> Vec<String> {
    // Another Pokemon's form of the game: its own record's lines.
    if g != ARCEUS && g != 649 {
        if let Some(r) = game_form_record(bridge, g, f) {
            return dex_lines(bridge, r);
        }
    }
    let mut d = dex_lines(bridge, g);
    let name = match g {
        493 => crate::tables::enum_values(bridge, "type")
            .ok()
            .and_then(|t| t.get(f).cloned()),
        649 => {
            let drive = if (1..=4).contains(&f) {
                Some(115 + f)
            } else {
                bridge.project().and_then(|p| {
                    crate::type_pictures::all(p)
                        .values()
                        .find_map(|l| l.drive.filter(|&(_, form)| form == f).map(|(item, _)| item))
                })
            };
            drive.and_then(|i| {
                crate::tables::enum_values(bridge, "item")
                    .ok()
                    .and_then(|n| n.get(i).cloned())
            })
        }
        _ => None,
    };
    if let Some(first) = d.first_mut() {
        *first = name.unwrap_or_default();
    }
    d
}

/// The game's Pokedex record of form `f` (1 and up) of game Pokemon `g`:
/// the form chain (a/0/9/8 member 0, one u16 a record: the next form's
/// record, 0 after the last) followed `f` steps from the species. None for
/// a form the game does not have.
fn game_form_record(bridge: &Bridge, g: usize, f: usize) -> Option<usize> {
    let chain = bridge.game_member(Member { arc: 98, index: 0 }).ok()?;
    let mut r = g;
    for _ in 0..f {
        let next = u16::from_le_bytes([*chain.get(2 * r)?, *chain.get(2 * r + 1)?]) as usize;
        if next == 0 {
            return None;
        }
        r = next;
    }
    Some(r)
}

/// Adds a form to a game Pokemon with none (a Mega Evolution's form) or
/// whose forms share its stats (Arceus for an added type's plate, Genesect
/// for its drive), made from form `from` (0: the species): its stats and
/// pictures. The first time, its form pictures move to the mod's slots
/// after the mod's own forms. Returns the new form's number.
pub fn add_game_form(bridge: &Bridge, g: usize, from: usize) -> Result<usize, Error> {
    let project = project_of(bridge)?;
    if g == 0 || g > LAST_GAME {
        return Err(Error::BadPath(format!("{g} is not a Pokemon of the game")));
    }
    let l = layout(bridge);
    if l.end() > CEILING {
        return Err(Error::BadPath(format!("Pokemon ids stop at {CEILING}")));
    }
    let plan = plan_of(bridge, project, &l);
    let mut game = game_plan_of(bridge, project, &l);
    let at = match game.iter().position(|(s, _)| *s == g) {
        Some(i) => i,
        None => {
            game.push((g, game_forms(bridge, g)?.1));
            game.sort_by_key(|(s, _)| *s);
            game.iter().position(|(s, _)| *s == g).unwrap()
        }
    };
    let forms = &mut game[at].1;
    if forms.len() + 1 >= MAX_FORMS {
        return Err(Error::BadPath(format!(
            "a Pokemon has at most {MAX_FORMS} forms"
        )));
    }
    // A Pokemon with no forms yet: whole pictures of its own, unless its
    // record says its forms share its sprite.
    let kind = forms.first().map_or_else(
        || {
            let shared = bridge
                .member(Member {
                    arc: STATS_ARC,
                    index: g,
                })
                .is_ok_and(|r| r[33] & SHARED != 0);
            if shared {
                SlotKind::Palettes
            } else {
                SlotKind::Pictures
            }
        },
        |f| f.kind,
    );
    let new_form = forms.len() + 1;
    let copy = if from == 0 {
        let data = read_slot(bridge, g);
        Planned {
            kind,
            src: None,
            run: None,
            from: (kind == SlotKind::Pictures).then_some(g),
            data,
            palette: palette_row(icon_palette(bridge, g)),
            dex: game_form_dex(bridge, g, new_form),
            dex_lang: Vec::new(),
        }
    } else {
        let f = forms
            .get(from - 1)
            .ok_or_else(|| Error::BadPath(format!("Pokemon {g} has no form {from}")))?;
        Planned {
            kind,
            src: None,
            run: None,
            from: f.from,
            data: f.data.clone(),
            palette: f.palette.clone(),
            dex: game_form_dex(bridge, g, new_form),
            dex_lang: Vec::new(),
        }
    };
    forms.push(copy);
    let form = forms.len();
    apply_with(bridge, project, plan, game, &l)?;
    bridge.invalidate();
    Ok(form)
}

/// Forms to add to one Pokemon, each made from the Pokemon itself.
#[derive(Debug, Clone)]
pub struct NewForms {
    pub species: usize,
    pub count: usize,
    /// The first slot its run of forms should have, when it has none yet.
    pub first: usize,
}

/// Adds forms to Pokemon of the game and of the mod, writing the slots
/// once. Returns each one's first new form number, or why it cannot have
/// more.
pub fn add_forms(bridge: &Bridge, new: &[NewForms]) -> Result<Vec<Result<usize, Error>>, Error> {
    let project = project_of(bridge)?;
    let l = layout(bridge);
    let mut plan = plan_of(bridge, project, &l);
    let mut game: BTreeMap<usize, Vec<Planned>> =
        game_plan_of(bridge, project, &l).into_iter().collect();
    let mut out = Vec::new();
    for n in new {
        let s = n.species;
        let ours = plan.contains_key(&s);
        if !ours && !(1..=LAST_GAME).contains(&s) {
            out.push(Err(Error::BadPath(format!("there is no Pokemon {s}"))));
            continue;
        }
        if !ours && !game.contains_key(&s) {
            match game_forms(bridge, s) {
                Ok((_, forms)) => {
                    game.insert(s, forms);
                }
                Err(e) => {
                    out.push(Err(e));
                    continue;
                }
            }
        }
        let forms = if ours {
            &mut plan.get_mut(&s).expect("checked").1
        } else {
            game.get_mut(&s).expect("put in above")
        };
        if forms.len() + n.count >= MAX_FORMS {
            out.push(Err(Error::BadPath(format!(
                "a Pokemon has at most {MAX_FORMS} forms"
            ))));
            continue;
        }
        let start = forms.len() + 1;
        for k in 0..n.count {
            let mut data = read_slot(bridge, s);
            data[pos(EVOLUTION_ARC)] = vec![0u8; 42];
            forms.push(Planned {
                kind: if ours {
                    SlotKind::Full
                } else {
                    SlotKind::Pictures
                },
                src: None,
                run: None,
                from: game_source(project, s),
                data,
                palette: palette_row(icon_palette(bridge, s)),
                dex: if ours {
                    dex_lines(bridge, s)
                } else {
                    game_form_dex(bridge, s, start + k)
                },
                dex_lang: Vec::new(),
            });
        }
        if forms.iter().all(|f| f.run.is_none()) {
            forms[0].run = Some(n.first);
        }
        out.push(Ok(start));
    }
    apply_with(bridge, project, plan, game.into_iter().collect(), &l)?;
    bridge.invalidate();
    Ok(out)
}

/// The slot of form `form` (1 and up) of a species whose forms are at the
/// mod's slots.
pub fn form_slot(bridge: &Bridge, species: usize, form: usize) -> Option<usize> {
    let l = layout(bridge);
    let run = l.forms.get(&species).or_else(|| l.game.get(&species))?;
    run.get(form.checked_sub(1)?).copied()
}

/// A species' level-up moves, as stored.
fn learnset(bridge: &Bridge, species: usize) -> Result<Vec<u8>, Error> {
    bridge.member_stored(Member {
        arc: LEARNSET_ARC,
        index: species,
    })
}

/// Gives the forms added to game Pokemon their species' level-up moves when
/// they have none: kenon 0.2.5 to 0.3.0 left them out, and the game stops when
/// such a form levels up. Returns how many it gave.
pub fn fill_learnsets(bridge: &Bridge) -> Result<usize, Error> {
    let io = |e: std::io::Error| Error::Missing(e.to_string());
    let project = project_of(bridge)?;
    let mut given = 0;
    for g in 1..=LAST_GAME {
        let own = project.data.join(format!("a/0/1/6/{g}"));
        if !own.is_file() {
            continue;
        }
        let stats = bridge.member(Member {
            arc: STATS_ARC,
            index: g,
        })?;
        if stats.len() < 33 {
            continue;
        }
        let first = usize::from(u16::from_le_bytes([stats[28], stats[29]]));
        if first < FIRST_NEW {
            continue;
        }
        for slot in first..first + usize::from(stats[32]).saturating_sub(1) {
            if learnset(bridge, slot).is_ok_and(|b| !b.is_empty()) {
                continue;
            }
            project
                .write_member(LEARNSET_ARC, slot, &learnset(bridge, g)?)
                .map_err(io)?;
            given += 1;
        }
    }
    if given > 0 {
        bridge.invalidate();
    }
    Ok(given)
}

/// Writes the mod's slots again as they are laid out: for a mod made
/// before game Pokemon's moved forms had stats records of their own.
pub fn relayout(bridge: &Bridge) -> Result<(), Error> {
    let project = project_of(bridge)?;
    let l = layout(bridge);
    let plan = plan_of(bridge, project, &l);
    apply(bridge, project, plan, &l)?;
    bridge.invalidate();
    Ok(())
}

/// Removes a form the mod added to a game Pokemon (past the game's own);
/// later ones move down. With none left, its pictures go back to the
/// game's.
pub fn remove_game_form(bridge: &Bridge, g: usize, form: usize) -> Result<(), Error> {
    let project = project_of(bridge)?;
    let l = layout(bridge);
    let game_rec = bridge.game_member(Member {
        arc: STATS_ARC,
        index: g,
    })?;
    // A Pokemon with no forms may count 0.
    let game_n = (game_rec[32] as usize).max(1);
    if form < game_n {
        return Err(Error::BadPath(format!("form {form} is the game's own")));
    }
    let plan = plan_of(bridge, project, &l);
    let mut game = game_plan_of(bridge, project, &l);
    let at = game
        .iter()
        .position(|(s, _)| *s == g)
        .ok_or_else(|| Error::BadPath(format!("Pokemon {g} has no added forms")))?;
    if form > game[at].1.len() {
        return Err(Error::BadPath(format!("Pokemon {g} has no form {form}")));
    }
    remap_form_refs(bridge, project, g, form)?;
    game[at].1.remove(form - 1);
    if game[at].1.len() < game_n {
        // Back to the game's: its record's form fields as the game has them.
        game.remove(at);
        let mut rec = bridge.member(Member {
            arc: STATS_ARC,
            index: g,
        })?;
        rec[28..33].copy_from_slice(&game_rec[28..33]);
        let io = |e: std::io::Error| Error::Missing(e.to_string());
        if rec == game_rec {
            project.revert_member(STATS_ARC, g).map_err(io)?;
        } else {
            project.write_member(STATS_ARC, g, &rec).map_err(io)?;
        }
        bridge.invalidate();
    }
    apply_with(bridge, project, plan, game, &l)?;
    bridge.invalidate();
    Ok(())
}

/// Renumbers the mod's references to the forms of `species` after form
/// `form` goes (wild Pokemon and their wild_forms lines, trainer parties,
/// trades): later forms move down one, the removed one becomes form 0.
fn remap_form_refs(
    bridge: &Bridge,
    project: &Project,
    species: usize,
    form: usize,
) -> Result<Removed, Error> {
    let mut report = Removed::default();
    let map = |v: i64| -> tables::Remap {
        let v = v as usize;
        if v == form {
            tables::Remap::Drop
        } else if v > form {
            tables::Remap::To((v - 1) as i64)
        } else {
            tables::Remap::Keep
        }
    };
    // The lines first: they find their slots by the records' species.
    if crate::wild_forms::remap(bridge, species as i64, &map)? {
        report.updated.push("Wild forms".into());
    }
    for id in FORM_TABLES {
        let t = tables::table_in(bridge, id)?;
        for index in project.members(t.archive) {
            if let Some(bytes) = tables::remap_forms(bridge, id, index, species as i64, &map)? {
                catalog::write_member(
                    bridge,
                    Member {
                        arc: t.archive,
                        index,
                    },
                    &bytes,
                )?;
                report.updated.push(format!("{} {index}", t.label));
            }
        }
    }
    if crate::gimmicks::form_removed(project, species, form).map_err(Error::Missing)? {
        report.updated.push("Battle gimmicks".into());
    }
    Ok(report)
}

/// Removes form `form` (1 and up) of a species the mod adds. Its later
/// forms move down one, in the mod's records too (wild Pokemon, trainer
/// parties, trades): a record with the removed form gets the base form.
pub fn remove_form(bridge: &Bridge, species: usize, form: usize) -> Result<Removed, Error> {
    let project = project_of(bridge)?;
    let l = layout(bridge);
    let count = l.forms.get(&species).map_or(0, Vec::len);
    if !l.species.contains(&species) || form == 0 || form > count {
        return Err(Error::BadPath(format!(
            "Pokemon {species} has no form {form}"
        )));
    }
    // References first, read with the old form numbers.
    let report = remap_form_refs(bridge, project, species, form)?;
    let mut plan = plan_of(bridge, project, &l);
    if let Some((_, forms)) = plan.get_mut(&species) {
        forms.remove(form - 1);
    }
    apply(bridge, project, plan, &l)?;
    crate::cries::remove_form(project, species, form).map_err(Error::Missing)?;
    crate::followers::remove_form(project, species, form)?;
    crate::footprints::remove_form(project, species, form)?;
    crate::species_abilities::species_removed(project, species, form)?;
    crate::dex_search::remove_form(project, species, form).map_err(Error::Missing)?;
    bridge.invalidate();
    Ok(report)
}

/// The eidos table of icon palette choices (one value per species).
const ICON_PALETTE: &str = "icon_palette";

/// An icon_palette row (eidos docs/game-tables.md): "<palette> <female
/// palette>", from the game's packed byte (male low nibble, female high).
pub(crate) fn palette_row(byte: u8) -> Vec<u32> {
    vec![u32::from(byte & 0xF), u32::from(byte >> 4)]
}

/// A row's packed byte. One value is the palette of both (eidos's rule);
/// one value over 15 is a packed byte, the form kenon once wrote.
pub(crate) fn row_byte(row: &[u32]) -> u8 {
    match row {
        [m, f, ..] => ((*m & 0xF) | ((*f & 0xF) << 4)) as u8,
        [v] if *v > 15 => *v as u8,
        [v] => (*v | (*v << 4)) as u8,
        [] => 0,
    }
}

/// An icon's palettes (icon index n: species, eggs 650/651, forms from
/// 652), packed male low nibble, female high: the mod's row, else the
/// game's table.
pub fn icon_palette(bridge: &Bridge, species: usize) -> u8 {
    if let Some(b) = bridge.project().and_then(|p| {
        p.table_rows(ICON_PALETTE)
            .get(&species)
            .map(|r| row_byte(r))
    }) {
        return b;
    }
    game_icon_palette(bridge, species).unwrap_or(0)
}

/// The game's own, packed.
fn game_icon_palette(bridge: &Bridge, icon: usize) -> Option<u8> {
    let code = bridge.code()?;
    let (image, at) = code.table_at("icon_palette")?;
    code.read(image, at + icon as u32, 1).map(|b| b[0])
}

/// Sets an icon's palettes (eidos reads the row for any icon index).
/// The game's own values drop the row.
pub fn set_icon_palette(bridge: &Bridge, icon: usize, male: u8, female: u8) -> Result<(), Error> {
    let project = bridge
        .project()
        .ok_or_else(|| Error::BadPath("no project is open".into()))?;
    if male > 15 || female > 15 {
        return Err(Error::BadPath("a palette is 0 to 15".into()));
    }
    let game = game_icon_palette(bridge, icon);
    let mut rows = project.table_rows(ICON_PALETTE);
    let byte = male | (female << 4);
    if game == Some(byte) {
        rows.remove(&icon);
    } else {
        rows.insert(icon, palette_row(byte));
    }
    project
        .write_table_rows(ICON_PALETTE, &rows)
        .map_err(|e| Error::Missing(e.to_string()))?;
    bridge.invalidate();
    Ok(())
}

/// Removes a species the mod adds, with its forms. The other species keep
/// their ids. What named it names nothing (wild encounters, trainer
/// parties, evolutions, trades...).
pub fn remove(bridge: &Bridge, id: usize) -> Result<Removed, Error> {
    let project = project_of(bridge)?;
    if !layout(bridge).species.contains(&id) {
        return Err(Error::BadPath(format!(
            "{id} is not a Pokemon the mod adds"
        )));
    }
    let remap = |v: i64| {
        if v as usize == id {
            tables::Remap::Drop
        } else {
            tables::Remap::Keep
        }
    };
    let mut report = Removed::default();
    crate::templates::removed(project, "species", id)?;
    crate::species_abilities::species_removed(project, id, 0)?;
    if crate::evolutions::removed(project, "species", id).map_err(Error::Missing)? {
        report.updated.push("Evolutions".into());
    }
    // References first, read with the old ids.
    for t in &tables::schemas().tables {
        if !tables::editable(t) {
            continue;
        }
        for index in project.members(t.archive) {
            let Some(bytes) = tables::remap_member(bridge, &t.id, index, "species", &remap)? else {
                continue;
            };
            catalog::write_member(
                bridge,
                Member {
                    arc: t.archive,
                    index,
                },
                &bytes,
            )?;
            report.updated.push(format!("{} {index}", t.label));
        }
    }
    // The slots: the species' and its forms'.
    bridge.invalidate();
    let l = layout(bridge);
    let mut plan = plan_of(bridge, project, &l);
    plan.remove(&id);
    apply(bridge, project, plan, &l)?;
    crate::cries::remove_species(project, id).map_err(Error::Missing)?;
    crate::followers::remove_species(project, id)?;
    crate::footprints::remove_species(project, id)?;
    crate::regional_dex::remove_species(project, id).map_err(Error::Missing)?;
    crate::dex_search::remove_species(project, id).map_err(Error::Missing)?;
    if crate::gimmicks::removed(project, "species", id).map_err(Error::Missing)? {
        report.updated.push("Battle gimmicks".into());
    }
    // Its lines, in the plain files and the modder's translations.
    for &(bank, _) in &TEXTS {
        let mapped = project.pair.text_bank(bank);
        for lang in std::iter::once(None).chain(LANGUAGES.iter().map(|&l| Some(l))) {
            let mut lines = project.msg_lines_in(TEXT_ARC, mapped, lang);
            lines.remove(&id);
            write_lines_in(project, bank, lang, &lines)?;
        }
    }
    bridge.invalidate();
    Ok(report)
}

fn line(bridge: &Bridge, bank: usize, index: usize) -> Result<String, Error> {
    Ok(
        catalog::text_bank(bridge, TEXT_ARC, bridge.pair().text_bank(bank))?
            .get(index)
            .cloned()
            .unwrap_or_default(),
    )
}

fn write_lines(
    project: &Project,
    bank: usize,
    lines: &BTreeMap<usize, String>,
) -> Result<(), Error> {
    write_lines_in(project, bank, None, lines)
}

/// Writes a bank's line file for one language (`None`: the plain one),
/// unless it holds those lines already.
fn write_lines_in(
    project: &Project,
    bank: usize,
    lang: Option<&str>,
    lines: &BTreeMap<usize, String>,
) -> Result<(), Error> {
    let mapped = project.pair.text_bank(bank);
    if lang.is_some() && project.msg_lines_in(TEXT_ARC, mapped, lang) == *lines {
        return Ok(());
    }
    project
        .write_msg_lines_in(TEXT_ARC, mapped, lang, lines)
        .map_err(|e| Error::Missing(e.to_string()))
}

fn set_limit(project: &Project, value: Option<usize>) -> Result<(), Error> {
    let mut fresh = Project::open(&project.root).map_err(|e| Error::Missing(e.to_string()))?;
    fresh.manifest.other.retain(|line| {
        let body = line.split('#').next().unwrap_or("");
        body.split_once('=').map(|(k, _)| k.trim()) != Some(LIMIT_KEY)
    });
    if let Some(v) = value {
        fresh.manifest.other.push(format!("{LIMIT_KEY} = {v}"));
    }
    fresh.save_meta().map_err(|e| Error::Missing(e.to_string()))
}
