//! The code tables of a ROM hack as the mod's own tables.
//!
//! A hack changes lists that sit in the game's code: what each TM teaches,
//! the item icons, the type chart. A mod carries those as eidos tables, so
//! every list kenon can read from a cartridge (`addresses.json`) is read
//! from the clean ROM and from the hack, and the entries that differ are
//! written the way kenon's own pages write them. Nothing here knows a hack:
//! only where the game keeps its lists.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use eidos_mod::modcode;

use crate::bridge::{Bridge, Error, Member};
use crate::code::{CodeImages, Image};
use crate::codenames;
use crate::pair::Pair;
use crate::type_pictures::{self, TypeLook};
use crate::{finds, handlers, machines, species_add, trainer_music, types};

/// The code a step took care of, by image and address.
pub type Covered = Vec<(Image, Range<u32>)>;

/// What was written, in words, and the code it accounts for.
#[derive(Debug, Default)]
pub struct Carried {
    pub done: Vec<String>,
    /// How many types the hack has, when it adds some.
    pub types: Option<usize>,
    pub covered: Covered,
}

/// Writes the hack's code tables into `mine`'s project. `mine` reads the
/// clean game through the new project, `hack` is the hacked ROM alone.
pub fn carry(mine: &Bridge, hack: &Bridge) -> Result<Carried, Error> {
    let mut out = Carried::default();
    let (Some(old), Some(new)) = (mine.code(), hack.code()) else {
        return Ok(out);
    };
    machine_moves(mine, old, new, &mut out)?;
    item_icons(mine, old, new, &mut out)?;
    icon_palettes(mine, old, new, &mut out)?;
    type_chart(mine, hack, old, new, &mut out)?;
    move_effects(mine, old, new, &mut out)?;
    trainer_songs(mine, old, new, &mut out)?;
    found_items(mine, old, new, &mut out)?;
    for spot in &SPOTS {
        rule(mine, old, new, spot, &mut out)?;
    }
    Ok(out)
}

/// A number or a check in the game's code that a rule can set as well: what
/// the hack made of it, read from its own code.
struct Spot {
    /// The function (`addresses.json`) and its length in bytes.
    function: &'static str,
    len: usize,
    /// The rule's file name and its event.
    name: &'static str,
    event: &'static str,
    /// How the report names it.
    label: &'static str,
    /// The rule's lines, when the change is one this spot stands for. It gets
    /// the clean function and the hack's.
    read: fn(&[u16], &[u16]) -> Option<String>,
    /// The move whose battle events the rule answers, with its line in
    /// move_handlers.txt.
    line: Option<(usize, &'static str)>,
}

const TRIPLE_KICK: usize = 167;

const SPOTS: [Spot; 4] = [
    Spot {
        function: "fn_shiny_check",
        len: 40,
        name: "shiny_odds",
        event: "mon.shiny",
        label: "Shiny odds",
        read: |old, new| {
            // `cmp r0, #8`: shiny when the value is below it
            let at = only_change(old, new)?;
            (old[at] == 0x2808 && new[at] & 0xFF00 == 0x2800)
                .then(|| format!("    do set event.threshold {}\n", new[at] & 0xFF))
        },
        line: None,
    },
    Spot {
        function: "fn_personality_roll",
        len: 200,
        name: "no_shiny_locks",
        event: "mon.create",
        label: "No shiny locks",
        read: |old, new| {
            // `eors r4, r0` turns a shiny roll of a locked Pokemon around
            let at = only_change(old, new)?;
            (old[at] == 0x4044 && does_nothing(new[at])).then(|| {
                "    when event.shiny_mode == 0\n    do set event.shiny_mode 2\n".to_string()
            })
        },
        line: None,
    },
    Spot {
        function: "fn_hm_check",
        len: 40,
        name: "forget_hms",
        event: "move.forget",
        label: "HM moves can be forgotten",
        read: |_, new| always_zero(new).then(|| "    do set event.allowed 1\n".to_string()),
        line: None,
    },
    Spot {
        function: "fn_triple_kick",
        len: 34,
        name: "triple_kick",
        event: "battle.code",
        label: "Triple Kick power",
        read: |old, new| {
            // `movs r1, #10`: the power of the first hit, twice and three
            // times that for the next ones. The rule scales it (4096 is 1).
            let at = only_change(old, new)?;
            let power = u32::from(new[at] & 0xFF);
            let ratio = 4096 * power / 10;
            (old[at] == 0x210A && new[at] & 0xFF00 == 0x2100 && ratio * 10 == 4096 * power).then(
                || {
                    format!(
                        "    when event.id == {TRIPLE_KICK} && event.kind == 0\n    when battle_value[3] == event.owner\n    do set battle_ratio[49] {ratio}\n"
                    )
                },
            )
        },
        line: Some((TRIPLE_KICK, "167 + code power_ratio")),
    },
];

/// The one halfword that differs, or `None`.
fn only_change(old: &[u16], new: &[u16]) -> Option<usize> {
    let mut at = (0..old.len()).filter(|&i| old[i] != new[i]);
    let first = at.next()?;
    at.next().is_none().then_some(first)
}

/// `mov r8, r8` or `movs r0, r0`: what hacks write over an instruction.
fn does_nothing(op: u16) -> bool {
    matches!(op, 0x46C0 | 0x0000)
}

/// Whether two versions of a function differ only in the number of types:
/// `cmp`, `movs` with 17 that became `n`, a test for "is 17" that became "is
/// `n` or more", the row length of the chart (x * 16 + x that became a
/// multiplication) and the chart's address. eidos does all of that itself
/// for a mod with more types.
fn only_type_count(old: &[u16], new: &[u16], n: u16, charts: [u32; 2]) -> bool {
    let game = types::GAME_TYPES as u16;
    let is_chart = |i: usize| {
        let word = |c: &[u16]| Some(u32::from(*c.get(i)?) | u32::from(*c.get(i + 1)?) << 16);
        word(old) == Some(charts[0]) && word(new) == Some(charts[1])
    };
    let mut any = false;
    let mut i = 0;
    while i < old.len() {
        let (a, b) = (old[i], new[i]);
        if a == b {
            // (the two addresses may share their upper half)
            i += 1;
            continue;
        }
        any = true;
        if is_chart(i) {
            i += 2;
            continue;
        }
        let number = a & 0xE0FF == 0x2000 | game && b == a - game + n;
        // beq becomes bge, bne becomes blt, to the same place
        let branch = matches!((a >> 8, b >> 8), (0xD0, 0xDA) | (0xD1, 0xDB)) && a as u8 == b as u8;
        if number || branch {
            i += 1;
            continue;
        }
        // lsls rd, rs, #4; adds rd, rs, rd: movs rd, #n; muls rd, rs
        let pair = || {
            let (a2, b2) = (*old.get(i + 1)?, *new.get(i + 1)?);
            let (rd, rs) = (a & 7, a >> 3 & 7);
            let (r1, r2) = (a2 >> 3 & 7, a2 >> 6 & 7);
            (a & 0xFFC0 == 0x0100
                && a2 & 0xFE07 == 0x1800 | rd
                && (r1, r2) == (rs, rd)
                && b == 0x2000 | rd << 8 | n
                && b2 == 0x4340 | rs << 3 | rd)
                .then_some(())
        };
        if pair().is_none() {
            return false;
        }
        i += 2;
    }
    any
}

/// The functions of a changed part that only count the types.
pub fn type_checks(
    old: &CodeImages,
    new: &CodeImages,
    image: Image,
    ranges: &[(u32, u32)],
    n: usize,
) -> Covered {
    let region = match image {
        Image::Arm9 => "arm9".to_string(),
        Image::Overlay(o) => codenames::overlay_region(o),
    };
    let Some((_, chart)) = old.table_at("type_chart") else {
        return Vec::new();
    };
    let there = hacked_chart(old, new).map_or(chart, |c| c.1);
    let mut out = Vec::new();
    for &(s, e) in ranges {
        for (f, start) in codenames::functions_in(old.game_code(), &region, s, e) {
            let len = f.size as usize;
            let (Some(a), Some(b)) = (old.read(image, start, len), new.read(image, start, len))
            else {
                continue;
            };
            if only_type_count(&halves(a), &halves(b), n as u16, [chart, there]) {
                out.push((image, start..start + f.size));
            }
        }
    }
    out
}

/// What a part of the game's code is about, in players' words, by how the
/// decompilation's names start. The first that fits counts.
const AREAS: [(&str, &str); 36] = [
    ("HAND_WAZA", "Move effects"),
    ("gWazaHandler", "Move effects"),
    ("HAND_TOKUSEI", "Ability effects"),
    ("gAbilityHandler", "Ability effects"),
    ("HAND_ITEM", "Held item effects"),
    ("gItemHandler", "Held item effects"),
    ("BTLV", "Battle screen"),
    ("sBtlv", "Battle screen"),
    ("BTL", "Battle"),
    ("gBtl", "Battle"),
    ("sPickup", "Pickup items"),
    ("HIDDEN_HOLLOW", "Hidden Grottoes"),
    ("FIELD_EVENT_CHECK_Hollow", "Hidden Grottoes"),
    ("EFFECT_ENCOUNT", "Shaking grass, dust clouds and shadows"),
    ("sRareItemIds", "Shaking grass, dust clouds and shadows"),
    ("FIELD_ENCOUNT", "Wild encounters"),
    ("ENCEFF", "Battle intros"),
    ("gTpokeDataTrainerClass", "Trainer classes"),
    ("gTpokeData", "Trainers"),
    ("TPOKE", "Trainers"),
    ("POKE_TOOL", "Pokémon"),
    ("POKE", "Pokémon"),
    ("_PokeTypePltOffset", "Type icons"),
    ("P_STA", "Summary screen"),
    ("BOX2", "PC boxes"),
    ("HALL_OF_FAME", "Hall of Fame"),
    ("gHallOfFame", "Hall of Fame"),
    ("ITEMMENU", "Bag"),
    ("SHOP", "Shops"),
    ("ZUKAN", "Pokédex"),
    ("SCRCMD", "Scripts"),
    ("FIELD", "Overworld"),
    ("FLD", "Overworld"),
    ("SVC_", "Start-up code"),
    ("MIi_", "Start-up code"),
    ("_start", "Start-up code"),
];

/// Whether a change likely does nothing a player misses: the start-up code
/// (hack tools store the game's code unpacked), and for a hack with more types
/// the screens that make room for a type's icon, which eidos does itself.
pub fn is_minor(area: &str, more_types: bool) -> bool {
    const SCREENS: [&str; 5] = [
        "Summary screen",
        "PC boxes",
        "Hall of Fame",
        "Battle screen",
        "Type icons",
    ];
    area == "Start-up code" || more_types && SCREENS.contains(&area)
}

/// What a function's name is about.
pub fn area_of(name: &str) -> &'static str {
    AREAS
        .iter()
        .find(|(start, _)| name.starts_with(start))
        .map_or("Other code", |(_, label)| label)
}

/// The changed names of a part, grouped by what they are about.
pub fn areas(names: &[String]) -> Vec<(String, Vec<String>)> {
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    for name in names {
        let label = area_of(name);
        match out.iter_mut().find(|(l, _)| l == label) {
            Some((_, list)) => list.push(name.clone()),
            None => out.push((label.to_string(), vec![name.clone()])),
        }
    }
    out
}

/// Where a `bl` or `blx` at `at` goes.
fn call_target(at: u32, a: u16, b: u16) -> Option<u32> {
    if a & 0xF800 != 0xF000 || b & 0xC000 != 0xC000 || b & 0x1000 == 0 && b & 1 == 1 {
        return None;
    }
    let (s, j1, j2) = (a >> 10 & 1, b >> 13 & 1, b >> 11 & 1);
    let offset = u32::from(s) << 24
        | u32::from(!(j1 ^ s) & 1) << 23
        | u32::from(!(j2 ^ s) & 1) << 22
        | u32::from(a & 0x3FF) << 12
        | u32::from(b & 0x7FF) << 1;
    // (25 bits with a sign)
    let offset = ((offset << 7) as i32 >> 7) as u32;
    Some(at.wrapping_add(4).wrapping_add(offset))
}

/// The calls a hack's version of a changed function makes that the game's
/// does not: where they go.
pub fn new_calls(
    old: &CodeImages,
    new: &CodeImages,
    image: Image,
    ranges: &[(u32, u32)],
) -> Vec<(u32, &'static str)> {
    let region = match image {
        Image::Arm9 => "arm9".to_string(),
        Image::Overlay(o) => codenames::overlay_region(o),
    };
    let mut out = Vec::new();
    for &(s, e) in ranges {
        for (f, start) in codenames::functions_in(old.game_code(), &region, s, e) {
            if !f.thumb {
                continue;
            }
            let len = f.size as usize;
            let (Some(a), Some(b)) = (old.read(image, start, len), new.read(image, start, len))
            else {
                continue;
            };
            let (a, b) = (halves(a), halves(b));
            for i in 0..b.len().saturating_sub(1) {
                let to = call_target(start + i as u32 * 2, b[i], b[i + 1]);
                if let Some(to) = to.filter(|_| a[i..i + 2] != b[i..i + 2]) {
                    out.push((to, f.name.as_str()));
                }
            }
        }
    }
    out
}

/// A function that only returns 0.
fn always_zero(code: &[u16]) -> bool {
    let mut ops = code.iter().skip_while(|&&op| does_nothing(op));
    (ops.next(), ops.next()) == (Some(&0x2000), Some(&0x4770))
}

fn halves(bytes: &[u8]) -> Vec<u16> {
    bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| u16::from_le_bytes(*b))
        .collect()
}

/// Writes a spot's rule when the hack changed it in the way it stands for.
fn rule(
    mine: &Bridge,
    old: &CodeImages,
    new: &CodeImages,
    spot: &Spot,
    out: &mut Carried,
) -> Result<(), Error> {
    let Some((image, at)) = old.table_at(spot.function) else {
        return Ok(());
    };
    let (Some(a), Some(b)) = (old.read(image, at, spot.len), new.read(image, at, spot.len)) else {
        return Ok(());
    };
    if a == b {
        return Ok(());
    }
    let Some(body) = (spot.read)(&halves(a), &halves(b)) else {
        return Ok(());
    };
    let root = &project(mine)?.root;
    let io = |e: std::io::Error| Error::Missing(e.to_string());
    let path = modcode::new_rule(root, spot.name, spot.event).map_err(io)?;
    let text = format!(
        "language {}\nrule {} on {}\n{body}",
        modcode::RULE_LANGUAGE,
        spot.name,
        spot.event
    );
    modcode::write_rule(root, &path, &text).map_err(io)?;
    if let Some((id, line)) = spot.line {
        handlers::set_line(project(mine)?, "move", id, line).map_err(Error::Missing)?;
    }
    out.covered.push((image, at..at + spot.len as u32));
    out.done.push(format!("Rule: {}", spot.label));
    Ok(())
}

/// Pickup, the spots on the way and Hidden Grottoes (crate::finds).
fn found_items(
    mine: &Bridge,
    old: &CodeImages,
    new: &CodeImages,
    out: &mut Carried,
) -> Result<(), Error> {
    let pair = mine.pair();
    let (was, _) = finds::of_code(old, pair);
    let (is, from) = finds::of_code(new, pair);
    if was == is {
        return Ok(());
    }
    for (label, changed) in [
        (
            "Pickup items",
            (&was.pickup_common, &was.pickup_rare) != (&is.pickup_common, &is.pickup_rare),
        ),
        (
            "Shaking grass, dust clouds and shadows",
            (was.spot_steps, was.spot_chance) != (is.spot_steps, is.spot_chance)
                || [
                    &was.dust,
                    &was.dust_rare,
                    &was.dust_last,
                    &was.shadow,
                    &was.shadow_rare,
                ] != [
                    &is.dust,
                    &is.dust_rare,
                    &is.dust_last,
                    &is.shadow,
                    &is.shadow_rare,
                ],
        ),
        (
            "Hidden Grottoes",
            (was.grotto_steps, was.grotto_chance, &was.grottoes)
                != (is.grotto_steps, is.grotto_chance, &is.grottoes),
        ),
    ] {
        if changed {
            out.done.push(label.into());
        }
    }
    finds::write(mine, &finds::from_hack(is, &was))?;
    out.covered.extend(from);
    Ok(())
}

/// The battle song of each trainer class, as the hack's own code picks it,
/// for every trainer of a class that has another one.
fn trainer_songs(
    mine: &Bridge,
    old: &CodeImages,
    new: &CodeImages,
    out: &mut Carried,
) -> Result<(), Error> {
    let pair = mine.pair();
    let (Some(was), Some(is)) = (
        trainer_music::songs_by_code(old, pair),
        trainer_music::songs_by_code(new, pair),
    ) else {
        return Ok(());
    };
    if was.songs == is.songs {
        return Ok(());
    }
    let done = trainer_music::set_by_class(mine, &is.songs)?;
    if done == 0 {
        return Ok(());
    }
    out.done.push(format!("Battle music: {done} trainers"));
    // How a battle opens has no setting: a hack that changes that too stays
    // on the list.
    if was.effects == is.effects {
        out.covered.extend(is.from);
        // Code the songs moved out of the way of, and never reach now.
        if let Some((image, at)) = old.table_at("fn_trainer_song") {
            out.covered.push((image, at..at + 148));
        }
    }
    Ok(())
}

/// The moves' coded effects: rows of {u16 move, u16 0, u32 what gives its
/// handlers}. A hack gives a move another move's effect by giving it that
/// move's function, or takes its effect away by dropping its row.
fn move_effects(
    mine: &Bridge,
    old: &CodeImages,
    new: &CodeImages,
    out: &mut Carried,
) -> Result<(), Error> {
    let Some((image, at)) = old.table_at("move_handlers") else {
        return Ok(());
    };
    let Some(end) = old
        .bytes(image)
        .ok()
        .zip(old.address(image))
        .map(|(b, a)| a + b.len() as u32)
    else {
        return Ok(());
    };
    let row = |code: &CodeImages, i: u32| {
        let id = code.u32_at(image, at + i * 8)?;
        Some((id as usize, code.u32_at(image, at + i * 8 + 4)?))
    };
    // The list ends where a row is no longer a move and a function.
    let rows = (0..)
        .take_while(|&i| {
            row(old, i).is_some_and(|(id, f)| id > 0 && id < 0x1_0000 && f & 1 == 1 && f < end)
        })
        .count() as u32;
    let list = |code: &CodeImages| -> BTreeMap<usize, u32> {
        (0..rows)
            .filter_map(|i| row(code, i))
            .filter(|&(id, f)| id != 0 && f != 0)
            .collect()
    };
    let (a, b) = (list(old), list(new));
    if a == b {
        return Ok(());
    }
    let p = project(mine)?;
    let params = handlers::params("move", None).map_err(Error::Missing)?;
    let (mut done, mut unknown) = (0, false);
    for id in a.keys().chain(b.keys()).copied().collect::<BTreeSet<_>>() {
        let (was, is) = (a.get(&id), b.get(&id));
        if was == is {
            continue;
        }
        let base = match is {
            None => Some(handlers::NO_MOVE_EFFECT),
            Some(f) => a.iter().find(|(_, g)| *g == f).map(|(m, _)| *m),
        };
        let Some(base) = base else {
            unknown = true;
            continue;
        };
        let part = handlers::Part {
            base,
            keys: BTreeMap::new(),
        };
        match handlers::set(p, "move", &params, id, Some(vec![part])) {
            Ok(()) => done += 1,
            Err(_) => unknown = true,
        }
    }
    if done > 0 {
        mine.invalidate();
        out.done.push(format!("Move effects: {done}"));
    }
    if !unknown {
        out.covered.push((image, at..at + rows * 8));
    }
    Ok(())
}

/// A table's bytes in both games, when they differ.
fn changed<'a>(
    old: &'a CodeImages,
    new: &'a CodeImages,
    name: &str,
    len: usize,
    out: &mut Carried,
) -> Option<(&'a [u8], &'a [u8])> {
    let (image, at) = old.table_at(name)?;
    let (a, b) = (old.read(image, at, len)?, new.read(image, at, len)?);
    if a == b {
        return None;
    }
    out.covered.push((image, at..at + len as u32));
    Some((a, b))
}

fn project(mine: &Bridge) -> Result<&crate::project::Project, Error> {
    mine.project()
        .map(|p| p.as_ref())
        .ok_or_else(|| Error::BadPath("no project is open".into()))
}

fn machine_moves(
    mine: &Bridge,
    old: &CodeImages,
    new: &CodeImages,
    out: &mut Carried,
) -> Result<(), Error> {
    let Some((a, b)) = changed(old, new, "machine_moves", machines::COUNT * 2, out) else {
        return Ok(());
    };
    let rows: BTreeMap<usize, usize> = (0..machines::COUNT)
        .filter_map(|i| {
            let at = machines::table_index(i) * 2;
            let word = |t: &[u8]| u16::from_le_bytes([t[at], t[at + 1]]) as usize;
            (word(a) != word(b)).then(|| (i, word(b)))
        })
        .collect();
    machines::write_moves(project(mine)?, &rows)?;
    out.done.push(format!("TM and HM moves: {}", rows.len()));
    Ok(())
}

fn item_icons(
    mine: &Bridge,
    old: &CodeImages,
    new: &CodeImages,
    out: &mut Carried,
) -> Result<(), Error> {
    let count = match mine.pair() {
        Pair::First => 627,
        Pair::Second => 639,
    };
    let Some((a, b)) = changed(old, new, "item_icons", count * 4, out) else {
        return Ok(());
    };
    let p = project(mine)?;
    let mut rows = p.table_rows("item_icons");
    let before = rows.len();
    for (i, (a, b)) in a.chunks(4).zip(b.chunks(4)).enumerate() {
        if a != b {
            let half = |k: usize| u32::from(u16::from_le_bytes([b[k], b[k + 1]]));
            rows.insert(i, vec![half(0), half(2)]);
        }
    }
    p.write_table_rows("item_icons", &rows)
        .map_err(|e| Error::Missing(e.to_string()))?;
    out.done
        .push(format!("Item icons: {}", rows.len() - before));
    Ok(())
}

fn icon_palettes(
    mine: &Bridge,
    old: &CodeImages,
    new: &CodeImages,
    out: &mut Carried,
) -> Result<(), Error> {
    let count = match mine.pair() {
        Pair::First => 712,
        Pair::Second => 756,
    };
    let Some((a, b)) = changed(old, new, "icon_palette", count, out) else {
        return Ok(());
    };
    let p = project(mine)?;
    let mut rows = p.table_rows("icon_palette");
    let before = rows.len();
    for (i, (a, b)) in a.iter().zip(b).enumerate() {
        if a != b {
            rows.insert(i, species_add::palette_row(*b));
        }
    }
    p.write_table_rows("icon_palette", &rows)
        .map_err(|e| Error::Missing(e.to_string()))?;
    out.done
        .push(format!("Pokémon icon palettes: {}", rows.len() - before));
    Ok(())
}

/// How many types the hack has and where its chart is, as its own code says:
/// each place that names the chart's address in the clean game names the
/// hack's chart there, and the comparison with the number of types before it
/// (`cmp r0, #17`, BTL_CALC_GetTypeAffinity) holds the hack's number.
fn hacked_chart(old: &CodeImages, new: &CodeImages) -> Option<(usize, u32)> {
    let (image, chart) = old.table_at("type_chart")?;
    let (base, code) = (old.address(image)?, old.bytes(image).ok()?);
    const FAR: u32 = 0x80;
    let mut found: Option<(usize, u32)> = None;
    for at in (0..code.len() / 4).map(|i| base + i as u32 * 4) {
        if old.u32_at(image, at) != Some(chart) {
            continue;
        }
        let there = new.u32_at(image, at)?;
        let count = (1..FAR / 2)
            .map(|k| at - k * 2)
            .find(|&x| {
                old.u16_at(image, x)
                    .is_some_and(|v| v & 0xF8FF == 0x2800 | types::GAME_TYPES as u16)
            })
            .and_then(|x| new.u16_at(image, x))
            .filter(|v| v & 0xF800 == 0x2800)
            .map(|v| (v & 0xFF) as usize)?;
        match found {
            Some(f) if f != (count, there) => return None,
            _ => found = Some((count, there)),
        }
    }
    found
}

fn type_chart(
    mine: &Bridge,
    hack: &Bridge,
    old: &CodeImages,
    new: &CodeImages,
    out: &mut Carried,
) -> Result<(), Error> {
    let Some((image, at)) = old.table_at("type_chart") else {
        return Ok(());
    };
    let Some((n, there)) = hacked_chart(old, new) else {
        return Ok(());
    };
    if !(types::GAME_TYPES..=types::CEILING + 1).contains(&n) {
        return Ok(());
    }
    let Some(bytes) = new
        .read(image, there, n * n)
        .or_else(|| new.read(Image::Arm9, there, n * n))
    else {
        return Ok(());
    };
    let chart: Vec<Vec<u8>> = bytes.chunks(n).map(<[u8]>::to_vec).collect();
    if chart.iter().flatten().any(|v| !types::VALUES.contains(v)) {
        return Ok(());
    }
    let p = project(mine)?;
    if n > types::GAME_TYPES {
        out.types = Some(n);
        types::set_limit(p, Some(n - 1))?;
        mine.invalidate();
    }
    if chart == types::chart(mine)? {
        return Ok(());
    }
    types::set_chart(mine, &chart)?;
    out.done.push("Type chart".into());
    out.covered.push((image, there..there + (n * n) as u32));
    out.covered.push((
        image,
        at..at + (types::GAME_TYPES * types::GAME_TYPES) as u32,
    ));
    if let Some((image, at)) = old
        .table_at("type_palette")
        .filter(|_| n > types::GAME_TYPES)
    {
        out.covered.push((image, at..at + 18));
    }
    let names = crate::tables::enum_values(hack, "type")?;
    let bank = mine.pair().text_bank(types::NAMES);
    for t in types::GAME_TYPES..n {
        let icon = type_pictures::icon_in(hack, type_pictures::GAME_ICON + t).ok();
        let mut name = names.get(t).cloned().unwrap_or_default();
        if name.trim().is_empty() {
            // Some hacks only draw the name.
            let word = match &icon {
                Some(i) => type_pictures::read_word(mine, i)?,
                None => None,
            };
            name = word.map_or_else(
                || format!("Type {}", t + 1),
                |w| w[..1].to_string() + &w[1..].to_lowercase(),
            );
            let mut lines = p.msg_lines(2, bank);
            lines.insert(t, name.clone());
            p.write_msg_lines(2, bank, &lines)
                .map_err(|e| Error::Missing(e.to_string()))?;
        }
        if let Some(icon) = icon {
            added_type(mine, hack, new, t, &name, &icon)?;
        }
        out.done.push(format!("Type: {name}"));
    }
    Ok(())
}

/// An added type's pictures: the game's own rule puts type `t`'s icon at
/// member 0x22 + t, and its palette row in the table `type_palette`.
fn added_type(
    mine: &Bridge,
    hack: &Bridge,
    new: &CodeImages,
    t: usize,
    name: &str,
    icon: &type_pictures::Icon,
) -> Result<(), Error> {
    let p = project(mine)?;
    let row = new
        .table("type_palette", 18)
        .and_then(|b| b.get(t).copied())
        .unwrap_or(0) as usize;
    let palette = hack.member(Member {
        arc: type_pictures::ICONS,
        index: type_pictures::GAME_ICON - 1,
    })?;
    let palette =
        crate::nclr::Palette::parse(&palette).map_err(|e| Error::Format(e.to_string()))?;
    let mut colors = [0u16; 16];
    for (i, c) in colors.iter_mut().enumerate() {
        *c = palette.colors.get(row * 16 + i).copied().unwrap_or(0);
    }
    // eidos draws an added type's icon with two colours of its own, the body
    // and its border: the two that most of the icon is painted with.
    let mut uses: Vec<(usize, usize)> = (1..=13)
        .map(|i| (icon.iter().filter(|&&v| v as usize == i).count(), i))
        .collect();
    uses.sort_unstable_by(|a, b| b.cmp(a));
    let (body, border) = (colors[uses[0].1], colors[uses[1].1]);
    let mut rows = type_pictures::all(p);
    let taken: Vec<String> = rows.values().filter_map(|l| l.name.clone()).collect();
    rows.insert(
        t,
        TypeLook {
            name: Some(type_pictures::key_word(name, &taken)),
            icon: type_pictures::GAME_ICON + t,
            colors: vec![type_pictures::hex(body), type_pictures::hex(border)],
            label: None,
            button: type_pictures::button_ramp(body),
            hof: type_pictures::HOF[0],
            color: type_pictures::hex(body),
            plate: None,
            drive: None,
        },
    );
    type_pictures::write_rows(p, &rows)?;
    mine.invalidate();
    type_pictures::import_icon(mine, t, &type_pictures::rgba(icon, &colors))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spots_read_only_what_they_stand_for() {
        let shiny = SPOTS[0].read;
        assert_eq!(
            shiny(&[1, 0x2808, 2], &[1, 0x2880, 2]).as_deref(),
            Some("    do set event.threshold 128\n")
        );
        // another change beside it: not this spot's
        assert_eq!(shiny(&[1, 0x2808, 2], &[9, 0x2880, 2]), None);
        assert!((SPOTS[1].read)(&[0x4044], &[0x46C0]).is_some());
        assert!((SPOTS[1].read)(&[0x4044], &[0x4040]).is_none());
        assert!((SPOTS[3].read)(&[0x210A], &[0x2114])
            .unwrap()
            .contains("battle_ratio[49] 8192"));
        // 11 is no exact multiple
        assert!((SPOTS[3].read)(&[0x210A], &[0x210B]).is_none());
        assert!(always_zero(&[0, 0, 0x46C0, 0x2000, 0x4770, 7]));
        assert!(!always_zero(&[0x2001, 0x4770]));
    }

    #[test]
    fn names_by_area() {
        let names = [
            "sPickupRareItems",
            "HAND_WAZA_X",
            "sPickupCommonItems",
            "abc",
        ];
        let groups = areas(&names.map(String::from));
        let labels: Vec<&str> = groups.iter().map(|(l, _)| l.as_str()).collect();
        assert_eq!(labels, ["Pickup items", "Move effects", "Other code"]);
        assert_eq!(groups[0].1.len(), 2);
    }

    #[test]
    fn where_a_call_goes() {
        // Volt White 2's box code: 021cf574 f6c4 fb3c, bl 02093bf0
        let to = |at: u32, target: u32| {
            let o = target.wrapping_sub(at + 4);
            let s = (o >> 24 & 1) as u16;
            let j = |bit: u32| !(((o >> bit & 1) as u16) ^ s) & 1;
            let a = 0xF000 | s << 10 | (o >> 12 & 0x3FF) as u16;
            let b = 0xD000 | j(23) << 13 | j(22) << 11 | (o >> 1 & 0x7FF) as u16;
            call_target(at, a, b)
        };
        for (at, target) in [(0x021C_F574, 0x0209_3BF0), (0x0200_4000, 0x0200_5000)] {
            assert_eq!(to(at, target), Some(target));
        }
        assert_eq!(call_target(0, 0x4700, 0xF800), None);
    }

    #[test]
    fn a_type_more_in_a_function() {
        let charts = [0x021D_7540, 0x0219_9780];
        // cmp r0, #17; beq; lsls r2, r0, #4; adds r2, r0, r2; the chart
        let old = [0x2811, 0xD001, 0x0102, 0x1882, 0x7540, 0x021D];
        let new = [0x2812, 0xDA01, 0x2212, 0x4342, 0x9780, 0x0219];
        assert!(only_type_count(&old, &new, 18, charts));
        let mut other = new;
        other[1] = 0xDA02;
        assert!(!only_type_count(&old, &other, 18, charts));
        assert!(!only_type_count(&old, &old, 18, charts));
    }

    #[test]
    fn every_cartridge_has_the_spots() {
        for code in ["IRBO", "IRAO", "IRBJ", "IREO", "IRDO", "IRDS"] {
            for spot in &SPOTS {
                assert!(
                    crate::addresses::lookup(code, spot.function).is_some(),
                    "{code} {}",
                    spot.function
                );
            }
        }
    }
}
