//! What a player finds: Pickup's items, the spots that appear on the way
//! (shaking grass, ripples, dust clouds, shadows) and Hidden Grottoes.
//!
//! The game decides all of it in code. What it does is asked of the code
//! itself (crate::thumb), roll by roll, so a ROM hack is read the same way as
//! the game however it was changed. The mod's own answers are eidos tables
//! (eidos docs/game-tables.md), and a key that is left out stays the game's:
//!
//! ```text
//! eidos/tables/pickup.txt         common.3 = 288
//! eidos/tables/special_spots.txt  steps = 0, chance = 100, dust = 72 73 74
//! eidos/tables/grottoes.txt       steps = 1, chance = 100, all = 1 1 1 0 0 0 0 0 0 0 0
//! ```

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::fs;

use serde::{Deserialize, Serialize};

use crate::bridge::{Bridge, Error};
use crate::code::{CodeImages, Image};
use crate::codenames;
use crate::hackcode::Covered;
use crate::pair::Pair;
use crate::project::Project;
use crate::thumb::{self, Call};

pub const PICKUP: &str = "pickup";
pub const SPOTS: &str = "special_spots";
pub const GROTTOES: &str = "grottoes";
const COMMON: usize = 18;
const RARE: usize = 11;
pub const GROTTO_COUNT: usize = 20;
/// Three Pokemon, four items in balls and four hidden items.
pub const GROTTO_KINDS: usize = 11;

/// Everything of it; `None` is "the game's own way", which one number does
/// not say (each kind of area has its own steps and chance).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Finds {
    pub pickup_common: Vec<u32>,
    pub pickup_rare: Vec<u32>,
    /// Steps before a spot can appear.
    pub spot_steps: Option<u32>,
    /// The chance that one appears then, in percent.
    pub spot_chance: Option<u32>,
    /// Or a factor on the area's own, in percent.
    pub spot_factor: Option<u32>,
    /// Dust clouds: 85 %, 10 % and 5 %.
    pub dust: Vec<u32>,
    pub dust_rare: Vec<u32>,
    pub dust_last: Vec<u32>,
    /// Shadows on a bridge: 90 % and 10 %.
    pub shadow: Vec<u32>,
    pub shadow_rare: Vec<u32>,
    /// Empty grottoes are refilled every so many steps...
    pub grotto_steps: Option<u32>,
    /// ...with this chance each, in percent.
    pub grotto_chance: Option<u32>,
    /// How likely each of the eleven finds is: every grotto's, then single ones.
    pub grotto_all: Vec<u32>,
    pub grottoes: BTreeMap<usize, Vec<u32>>,
}

/// What the cartridge does, and the code and data that decide it.
pub fn of_code(code: &CodeImages, pair: Pair) -> (Finds, Covered) {
    let mut out = Finds::default();
    let mut from = Covered::new();
    for (name, len, list) in [
        ("pickup_common", COMMON, &mut out.pickup_common),
        ("pickup_rare", RARE, &mut out.pickup_rare),
    ] {
        if let Some((image, at)) = code.table_at(name) {
            if let Some(bytes) = code.read(image, at, len * 2) {
                *list = halves(bytes);
                from.push((image, at..at + len as u32 * 2));
            }
        }
    }
    if let Some(items) = dust(code, &mut from) {
        [out.dust_rare, out.dust, out.dust_last] = items;
    }
    if let Some(items) = shadow(code, &mut from) {
        [out.shadow, out.shadow_rare] = items;
    }
    if let Some((steps, chance)) = spots(code, &mut from) {
        (out.spot_steps, out.spot_chance) = (steps, chance);
    }
    if pair == Pair::Second {
        if let Some((steps, chance)) = refills(code, &mut from) {
            (out.grotto_steps, out.grotto_chance) = (Some(steps), Some(chance));
        }
        if let Some(each) = contents(code, &mut from) {
            (out.grotto_all, out.grottoes) = (Vec::new(), each);
        }
    }
    (out, from)
}

fn halves(bytes: &[u8]) -> Vec<u32> {
    bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| u32::from(u16::from_le_bytes(*b)))
        .collect()
}

/// A function of the game to run: its image and address, and those of the
/// functions it calls, by name.
struct Asked<'a> {
    code: &'a CodeImages,
    image: Image,
    at: u32,
}

impl<'a> Asked<'a> {
    fn new(code: &'a CodeImages, name: &str) -> Option<Self> {
        let (region, at, _) = codenames::find(code.game_code(), name)?;
        let image = match region.strip_prefix("ov") {
            Some(n) => Image::Overlay(n.parse().ok()?),
            None => Image::Arm9,
        };
        Some(Asked { code, image, at })
    }

    fn run(
        &self,
        from: &mut Covered,
        args: [u32; 4],
        memory: &[(u32, u16)],
        calls: &dyn Fn(u32, &[u32; 4]) -> Call,
    ) -> Option<u32> {
        let images = [self.image, Image::Arm9];
        let mut run = thumb::Run::new(self.code, &images);
        for &(at, value) in memory {
            run.set_u16(at, value)?;
        }
        let out = run.call(self.at, args, calls)?;
        // What it read and ran is what the answer stands for.
        from.extend(
            run.reads
                .iter()
                .chain(&run.ran)
                .map(|&(i, a, n)| (i, a..a + n)),
        );
        Some(out)
    }
}

fn address(code: &CodeImages, name: &str) -> Option<u32> {
    codenames::find(code.game_code(), name).map(|f| f.1)
}

/// The function at a call, by the name it has in the game.
fn called(code: &CodeImages, image: Image, to: u32) -> Option<&'static str> {
    let region = match image {
        Image::Arm9 => "arm9".to_string(),
        Image::Overlay(n) => codenames::overlay_region(n),
    };
    [region.as_str(), "arm9"].iter().find_map(|r| {
        codenames::function_at(code.game_code(), r, to)
            .filter(|(_, start)| *start == to)
            .map(|(f, _)| f.name.as_str())
    })
}

/// A call every function here makes: a division (u32, in ARM code).
fn division(name: Option<&str>, r: &[u32; 4]) -> Option<Call> {
    // (named after the check at its start)
    let known = ["_div_by_zero_check", "_u32_div_f", "_u32_div_not_0_f"];
    (name.is_none_or(|n| known.contains(&n)) && r[1] != 0).then(|| Call::Answer(r[0] / r[1]))
}

/// An item function's answers: for each first roll out of a thousand, what
/// the second roll can make of it.
fn rolled(
    code: &CodeImages,
    name: &str,
    args: [u32; 4],
    splits: &[u32],
    from: &mut Covered,
) -> Option<Vec<Vec<u32>>> {
    let asked = Asked::new(code, name)?;
    let random = address(code, "GFL_USE_GetRandomBelow")?;
    let mut read = Covered::new();
    let mut once = |first: u32, second: u32, below: &Cell<u32>| {
        let n = Cell::new(0);
        let item = asked.run(&mut read, args, &[], &|to, r| {
            if to == random {
                n.set(n.get() + 1);
                return Call::Answer(if n.get() == 1 {
                    first
                } else {
                    below.set(r[0]);
                    second
                });
            }
            division(called(code, asked.image, to), r).unwrap_or(Call::Run)
        })?;
        Some(item & 0xFFFF)
    };
    type Once<'a> = dyn FnMut(u32, u32, &Cell<u32>) -> Option<u32> + 'a;
    let list = |once: &mut Once, first: u32| {
        let below = Cell::new(1);
        once(first, 0, &below)?;
        (0..below.get())
            .step_by(100)
            .map(|second| once(first, second, &below))
            .collect::<Option<Vec<u32>>>()
    };
    let mut out: Vec<Vec<u32>> = Vec::new();
    let mut start = 0;
    // The parts are the ones eidos knows: another split is another function.
    for &end in splits {
        let items = list(&mut once, start)?;
        for first in [start + 1, (start + end) / 2, end - 1] {
            if list(&mut once, first)? != items {
                return None;
            }
        }
        out.push(items);
        start = end;
    }
    from.append(&mut read);
    Some(out)
}

/// What dust clouds hold: 10 %, 85 % and 5 %.
fn dust(code: &CodeImages, from: &mut Covered) -> Option<[Vec<u32>; 3]> {
    // (no area has this number: those with shards of their own are others)
    let args = [0xFFFE, 0, 0, 0];
    let lists = rolled(
        code,
        "EFFECT_ENCOUNT_PickItemKind4",
        args,
        &[100, 950, 1000],
        from,
    )?;
    lists.try_into().ok()
}

fn shadow(code: &CodeImages, from: &mut Covered) -> Option<[Vec<u32>; 2]> {
    let lists = rolled(
        code,
        "EFFECT_ENCOUNT_PickItemKind7",
        [0; 4],
        &[900, 1000],
        from,
    )?;
    lists.try_into().ok()
}

/// Whether the wait and the chance of a spot count: `None` where they do, as
/// each kind of area has its own.
fn spots(code: &CodeImages, from: &mut Covered) -> Option<(Option<u32>, Option<u32>)> {
    let asked = Asked::new(code, "EFFECT_ENCOUNT_OnPlayerStep")?;
    // The player's field work, and where its parts are in the run's memory.
    const WORK: u32 = thumb::SCRATCH;
    const RATES: u32 = WORK + 0x40;
    const GIMMICK: u32 = WORK + 0x80;
    const SPOT: u32 = WORK + 0x100;
    let memory: Vec<(u32, u16)> = [
        (0x00, 0x0300_0F00u32),
        (0x08, 0x0300_0F00),
        (0x0C, RATES),
        (0x10, SPOT),
    ]
    .iter()
    .flat_map(|&(at, v)| [(WORK + at, v as u16), (WORK + at + 2, (v >> 16) as u16)])
    // (every kind of spot lives here)
    .chain((0..8).map(|i| (RATES + i * 2, 0x0101)))
    .collect();
    let mut read = Covered::new();
    let mut appears = |waited: bool, chance: u32, roll: u32| {
        let found = Cell::new(false);
        asked.run(&mut read, [WORK, 0, 0, 0], &memory, &|to, _| {
            Call::Answer(match called(code, asked.image, to) {
                Some("EFFECT_ENCOUNT_CountStep") => u32::from(waited),
                Some("GFL_USE_GetRandomBelow") => roll,
                Some("GPOWER_ApplyExploringChance") => chance,
                Some("FIELDMAP_GetMoveKind") => 0,
                Some("GAME_DATA_GetFieldGimmick") => GIMMICK,
                Some("EFFECT_ENCOUNT_CollectCandidates") => {
                    found.set(true);
                    0
                }
                Some("EFFECT_ENCOUNT_ResetStepCount" | "EFFECT_ENCOUNT_PickSpot") => 0,
                // in range, the same area, the first badge
                _ => 1,
            })
        })?;
        Some(found.get())
    };
    // It appears when everything says yes, or this is another function.
    if !appears(true, 100, 0)? {
        return None;
    }
    let steps = appears(false, 100, 0)?.then_some(0);
    let chance = appears(true, 0, 999)?.then_some(100);
    // A chance of ten percent: rolls 0 to 99 of a thousand.
    if chance.is_none() && !(appears(true, 10, 99)? && !appears(true, 10, 100)?) {
        return None;
    }
    from.append(&mut read);
    Some((steps, chance))
}

/// How often empty grottoes are refilled, and the chance of each.
fn refills(code: &CodeImages, from: &mut Covered) -> Option<(u32, u32)> {
    let asked = Asked::new(code, "FIELD_EVENT_CHECK_HollowSet")?;
    let generate = address(code, "HIDDEN_HOLLOW_Generate")?;
    let random = address(code, "GFL_USE_GetRandom")?;
    let names = RefCell::new(BTreeMap::new());
    let mut read = Covered::new();
    let mut filled = |steps: u32, roll: u32| {
        let n = Cell::new(0);
        asked.run(&mut read, [0; 4], &[], &|to, r| {
            if to == generate {
                n.set(n.get() + 1);
                return Call::Answer(0);
            }
            if to == random {
                return Call::Answer(roll);
            }
            let name = *names
                .borrow_mut()
                .entry(to)
                .or_insert_with(|| called(code, asked.image, to));
            Call::Answer(match name {
                Some("GAME_DATA_GetStepTotal") => steps,
                // the chance without a Pass Power
                Some("PASS_POWER_ApplyGrotto") => r[0],
                Some("MET_TRAINERS_IsHollowFilled") => 0,
                _ => 1,
            })
        })?;
        Some(n.get())
    };
    let wait = (1..=1024).find(|&s| filled(s, 0).is_some_and(|n| n > 0))?;
    // Every so many steps, and not between.
    for s in [wait * 2, wait * 3] {
        if filled(s, 0)? == 0 || wait > 1 && filled(s + 1, 0)? > 0 {
            return None;
        }
    }
    let mut chance = 0;
    for roll in 0..100 {
        chance += u32::from(filled(wait, roll)? > 0);
    }
    from.append(&mut read);
    Some((wait, chance))
}

/// How likely each of the eleven finds of each grotto is.
fn contents(code: &CodeImages, from: &mut Covered) -> Option<BTreeMap<usize, Vec<u32>>> {
    let asked = Asked::new(code, "HIDDEN_HOLLOW_Generate")?;
    let random = address(code, "GFL_USE_GetRandom")?;
    let slot = address(code, "MET_TRAINERS_SetHollowSlot")?;
    let mut read = Covered::new();
    let mut out = BTreeMap::new();
    for grotto in 0..GROTTO_COUNT {
        let mut weights = vec![0; GROTTO_KINDS];
        let (mut roll, mut all) = (0, 1);
        while roll < all {
            let (n, kind, below) = (Cell::new(0), Cell::new(None), Cell::new(1));
            asked.run(&mut read, [0, grotto as u32, 0, 0], &[], &|to, r| {
                if to == random {
                    n.set(n.get() + 1);
                    // The second roll is the one for the find.
                    if n.get() == 2 {
                        below.set(r[0]);
                        return Call::Answer(roll);
                    }
                    return Call::Answer(0);
                }
                if to == slot {
                    kind.set(Some(r[2]));
                }
                // (one try: no Pass Power)
                Call::Answer(1)
            })?;
            all = below.get();
            *weights.get_mut(kind.get()? as usize)? += 1;
            roll += 1;
        }
        out.insert(grotto, weights);
    }
    from.append(&mut read);
    Some(out)
}

// The mod's tables.

fn lines(project: &Project, table: &str) -> BTreeMap<String, String> {
    fs::read_to_string(project.table_path(table))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split('#').next()?.split_once('='))
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .collect()
}

/// The mod's finds: its tables over the game's.
pub fn read(bridge: &Bridge) -> Finds {
    let mut out = game(bridge);
    let Some(project) = bridge.project() else {
        return out;
    };
    let list = |v: &str| -> Vec<u32> {
        v.split_whitespace()
            .filter_map(|w| w.parse().ok())
            .collect()
    };
    for (key, value) in lines(project, PICKUP) {
        let Some((which, n)) = key.split_once('.') else {
            continue;
        };
        let items = match which {
            "common" => &mut out.pickup_common,
            "rare" => &mut out.pickup_rare,
            _ => continue,
        };
        let at = n.parse::<usize>().ok().and_then(|n| n.checked_sub(1));
        if let (Some(slot), Ok(item)) = (at.and_then(|at| items.get_mut(at)), value.parse()) {
            *slot = item;
        }
    }
    for (key, value) in lines(project, SPOTS) {
        match key.as_str() {
            "steps" => out.spot_steps = value.parse().ok(),
            "chance" => match value.strip_prefix('x') {
                Some(f) => (out.spot_factor, out.spot_chance) = (f.parse().ok(), None),
                None => out.spot_chance = value.parse().ok(),
            },
            "dust" => out.dust = list(&value),
            "dust.rare" => out.dust_rare = list(&value),
            "dust.last" => out.dust_last = list(&value),
            "shadow" => out.shadow = list(&value),
            "shadow.rare" => out.shadow_rare = list(&value),
            _ => {}
        }
    }
    for (key, value) in lines(project, GROTTOES) {
        match key.as_str() {
            "steps" => out.grotto_steps = value.parse().ok(),
            "chance" => out.grotto_chance = value.parse().ok(),
            "all" => out.grotto_all = list(&value),
            n => {
                if let Ok(n) = n.parse() {
                    out.grottoes.insert(n, list(&value));
                }
            }
        }
    }
    out
}

/// The game's own. Empty parts are ones kenon cannot read on the cartridge.
pub fn game(bridge: &Bridge) -> Finds {
    bridge
        .code()
        .map(|c| of_code(c, bridge.pair()).0)
        .unwrap_or_default()
}

/// Writes what differs from the game's.
pub fn write(bridge: &Bridge, finds: &Finds) -> Result<(), Error> {
    let project = bridge
        .project()
        .ok_or_else(|| Error::Refused("No project is open.".into()))?;
    let was = game(bridge);
    let words = |v: &[u32]| v.iter().map(u32::to_string).collect::<Vec<_>>().join(" ");
    for items in [
        &finds.dust,
        &finds.dust_rare,
        &finds.dust_last,
        &finds.shadow,
        &finds.shadow_rare,
    ] {
        if items.len() > 64 {
            return Err(Error::Refused("A list holds up to 64 items.".into()));
        }
    }
    let mut pickup = Vec::new();
    for (name, new, old) in [
        ("common", &finds.pickup_common, &was.pickup_common),
        ("rare", &finds.pickup_rare, &was.pickup_rare),
    ] {
        for (i, (n, o)) in new.iter().zip(old).enumerate() {
            if n != o {
                pickup.push(format!("{name}.{} = {n}", i + 1));
            }
        }
    }
    let mut spots = Vec::new();
    if let Some(steps) = finds.spot_steps {
        spots.push(format!("steps = {steps}"));
    }
    if let Some(chance) = finds.spot_chance {
        spots.push(format!("chance = {}", chance.min(100)));
    } else if let Some(factor) = finds.spot_factor.filter(|&f| f != 100) {
        spots.push(format!("chance = x{factor}"));
    }
    for (key, new, old) in [
        ("dust", &finds.dust, &was.dust),
        ("dust.rare", &finds.dust_rare, &was.dust_rare),
        ("dust.last", &finds.dust_last, &was.dust_last),
        ("shadow", &finds.shadow, &was.shadow),
        ("shadow.rare", &finds.shadow_rare, &was.shadow_rare),
    ] {
        if new != old && !new.is_empty() {
            spots.push(format!("{key} = {}", words(new)));
        }
    }
    let mut grottoes = Vec::new();
    if bridge.pair() == Pair::Second {
        for (key, new, old) in [
            ("steps", finds.grotto_steps, was.grotto_steps),
            ("chance", finds.grotto_chance, was.grotto_chance),
        ] {
            if let Some(v) = new.filter(|_| new != old) {
                grottoes.push(format!("{key} = {v}"));
            }
        }
        let sound = |w: &[u32]| w.len() == GROTTO_KINDS && w.iter().any(|&v| v > 0);
        if sound(&finds.grotto_all) {
            grottoes.push(format!("all = {}", words(&finds.grotto_all)));
        }
        for (n, w) in &finds.grottoes {
            if sound(w) && was.grottoes.get(n) != Some(w) {
                grottoes.push(format!("{n} = {}", words(w)));
            }
        }
    }
    for (table, rows) in [(PICKUP, pickup), (SPOTS, spots), (GROTTOES, grottoes)] {
        let path = project.table_path(table);
        let io = |e: std::io::Error| Error::Missing(e.to_string());
        if rows.is_empty() {
            if path.is_file() {
                fs::remove_file(&path).map_err(io)?;
            }
            continue;
        }
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(io)?;
        }
        let text = format!("# Written by kenon.\n{}\n", rows.join("\n"));
        eidos_mod::manifest::write_atomic(&path, text.as_bytes()).map_err(io)?;
    }
    bridge.invalidate();
    Ok(())
}

/// A hack's finds as the mod's: one line for all grottoes when they are all
/// alike.
pub(crate) fn from_hack(mut hack: Finds, game: &Finds) -> Finds {
    let mut kinds = hack.grottoes.values();
    if let Some(first) = kinds.next().cloned() {
        if hack.grottoes != game.grottoes && kinds.all(|k| *k == first) {
            hack.grotto_all = first;
            hack.grottoes = game.grottoes.clone();
        }
    }
    hack
}
