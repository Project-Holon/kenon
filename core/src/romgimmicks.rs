//! Mega Evolution, Z-Moves, Dynamax and Terastallization for an exported ROM.
//!
//! The code for them is eidos's own (core/rom/gimmicks.c). Here the project's
//! tables ([`crate::gimmicks`]) go in as eidos has them in memory, with what
//! the game says for them (`rom_gimmicks.json`, tools/rom-gimmicks.c).

use std::fs;
use std::sync::OnceLock;

use serde::Deserialize;

use crate::bridge::Bridge;
use crate::code::Image;
use crate::project::Project;
use crate::romcode::{left, Code, Word};
use crate::romdex::TEXTS;
use crate::romeffects::Message;
use crate::{catalog, gimmicks, move_anims, romblock, trainer_mons};

/// The tables, and what the export calls their lines.
const TABLES: [(&str, &str); 4] = [
    ("mega", "Mega Evolution"),
    ("z_moves", "Z-Moves"),
    ("max_moves", "Max Moves"),
    ("tera", "Terastallization"),
];
const VARIABLES: [(&str, &str); 4] = [
    ("g_megas", "g_megas+4"),
    ("g_zs", "g_zs+4"),
    ("g_maxes", "g_maxes+4"),
    ("g_teras", "g_teras+4"),
];
/// `struct Gimmicks` of core/rom/gimmicks.c.
const STATE: usize = 4888;
const ANY_FORM: u16 = 0xFFFF;
const LAST_MOVE: u16 = 559;
/// eidos's rows of the battle's text file: line, first row, and the wording
/// (the player's own, a wild one's, a foe's) of each.
const BATTLE: usize = 14;
const ROWS: [(usize, usize, &[usize]); 5] = [
    (0, 2100, &[0, 0, 0, 1, 1, 2, 2]),
    (1, 2110, &[0, 1, 2]),
    (2, 2113, &[0, 1, 2]),
    (3, 2116, &[0, 1, 2]),
    (4, 2119, &[0, 1, 2]),
];
/// The text file of the party screen, and where the items' lines start.
const PARTY: usize = 157;
const ITEM_LINES: usize = 400;
const TYPE_NAMES: usize = 199;

#[derive(Deserialize)]
struct Lines {
    /// By language: each of eidos's battle lines three times.
    battle: [Vec<String>; 5],
    items: [Vec<String>; 5],
    icons: Vec<Icon>,
}

/// The button on the move menu, `struct Icon` of core/rom/gimmicks.c.
#[derive(Deserialize)]
struct Icon {
    tiles: Vec<u8>,
    on: Vec<u16>,
    off: Vec<u16>,
}

fn lines() -> &'static Lines {
    static L: OnceLock<Lines> = OnceLock::new();
    L.get_or_init(|| serde_json::from_str(include_str!("rom_gimmicks.json")).expect("rom_gimmicks"))
}

/// eidos's order of the languages.
fn column(language: &str) -> usize {
    let all = ["fr", "it", "de", "es"];
    all.iter().position(|l| *l == language).map_or(0, |i| i + 1)
}

/// `Line` of eidos's sdk/battle_gimmick.c.
#[derive(Debug, Default, Clone, PartialEq)]
struct Line {
    species: u16,
    form: u16,
    by: u8,
    ty: u8,
    /// gmax, target, item, move, zmove, power, anim, anim_end, size
    rest: [u16; 9],
}

const KEYS: [&str; 9] = [
    "gmax", "form", "item", "move", "zmove", "power", "anim", "anim_end", "size",
];
const TARGET: usize = 1;
const MOVE: usize = 3;
const POWER: usize = 5;
const ANIM: usize = 6;

impl Line {
    fn bytes(&self) -> Vec<u8> {
        let mut out = [self.species, self.form].map(u16::to_le_bytes).concat();
        out.extend([self.by, self.ty]);
        out.extend(self.rest.map(u16::to_le_bytes).as_flattened());
        out
    }
}

fn number(text: &str, last: u32) -> Option<u16> {
    let hex = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X"));
    let n = match hex {
        Some(h) => u32::from_str_radix(h, 16).ok()?,
        None => text.parse().ok()?,
    };
    (n <= last).then_some(n as u16)
}

/// A line as eidos reads it, None for one it leaves out.
fn parse(table: &str, line: &str) -> Option<Line> {
    let (head, rest) = line.split_once('=')?;
    let head: Vec<&str> = head.split_whitespace().collect();
    let mut out = Line {
        form: ANY_FORM,
        ..Line::default()
    };
    let status = table == "z_moves" && head[..].first() == Some(&"status");
    match head[..] {
        ["status", id] if status => {
            out.by = 3;
            out.rest[MOVE] = number(id, 0xFFFF).filter(|&n| n > 0)?;
            out.rest[POWER] = 1;
        }
        ["guard"] if table == "max_moves" => out.by = 2,
        ["type", id] if matches!(table, "z_moves" | "max_moves") => {
            out.by = 1;
            out.ty = number(id, 255)? as u8;
        }
        [id] => {
            let (species, form) = match id.split_once('.') {
                Some((s, f)) => (s, number(f, 255)?),
                None => (id, ANY_FORM),
            };
            out.species = number(species, 0xFFFF).filter(|&n| n > 0)?;
            out.form = form;
        }
        _ => return None,
    }
    let mut keys = Vec::new();
    for word in rest.split_whitespace() {
        let (key, text) = word.split_once('=')?;
        keys.push(key);
        if status {
            match key {
                "effect" => out.rest[TARGET] = number(text, 8)?,
                "stat" => out.ty = number(text, 7)? as u8,
                "stages" => out.rest[POWER] = number(text, 3)?,
                _ => return None,
            }
            continue;
        }
        if key == "type" {
            out.ty = number(text, 255)? as u8;
            continue;
        }
        let last = match key {
            "form" | "gmax" => 255,
            "power" => 999,
            "anim" | "anim_end" => 0x7FFF,
            "size" => 16384,
            _ => 0xFFFF,
        };
        out.rest[KEYS.iter().position(|k| *k == key)?] = number(text, last)?;
    }
    if status {
        let raises = out.rest[TARGET] == 1;
        return (!raises || (out.ty > 0 && out.rest[POWER] > 0)).then_some(out);
    }
    let has = |key: &str| keys.contains(&key);
    let only = |allowed: &[&str]| keys.iter().all(|k| allowed.contains(k));
    let set = |key: &str| has(key) && KEYS.iter().zip(out.rest).any(|(k, v)| *k == key && v > 0);
    let good = match table {
        "mega" => {
            only(&["form", "item", "move", "anim"]) && has("form") && has("item") != has("move")
        }
        "z_moves" => {
            only(&["item", "move", "zmove", "power", "anim"])
                && set("item")
                && set("zmove")
                && has("move") == (out.by == 0)
        }
        "max_moves" if out.by == 0 => {
            only(&["move", "gmax", "type", "anim", "anim_end", "size"])
                && set("move")
                && has("gmax")
                && has("type")
        }
        "max_moves" => only(&["move"]) && set("move"),
        _ => only(&["type", "anim"]) && has("type"),
    };
    good.then_some(out)
}

/// `anim <move>`, `anim_end <move>` and `size <4096ths>`: a table's own.
fn look(table: &str, line: &str) -> Option<(usize, u16)> {
    let mut words = line.split_whitespace();
    let (name, text, None) = (words.next()?, words.next()?, words.next()) else {
        return None;
    };
    let which = ["anim", "anim_end", "size"]
        .iter()
        .position(|w| *w == name)?;
    let last = if which == 2 { 16384 } else { 0x7FFF };
    let value = number(text, last).filter(|&n| n > 0)?;
    (which == 0 || table == "max_moves").then_some((which, value))
}

fn text(project: &Project, table: &str) -> Option<String> {
    fs::read_to_string(project.root.join(format!("eidos/tables/{table}.txt"))).ok()
}

/// Whether the project has any of it.
pub(crate) fn on(project: &Project) -> bool {
    let body = |l: &str| !l.split('#').next().unwrap_or("").trim().is_empty();
    TABLES.iter().any(|&(table, _)| {
        text(project, table).is_some_and(|t| table == "tera" || t.lines().any(body))
    }) || !project.table_lines("gimmick_items").is_empty()
}

/// Puts the tables in the block, and gives the messages for the ROM.
pub(crate) fn put(
    code: &mut Code,
    project: &Project,
    bridge: &Bridge,
    language: &str,
    notes: &mut Vec<Word>,
) -> Result<Vec<Message>, String> {
    let mut looks = [[0u16; 3]; 5];
    let mut count = [0; 4];
    let mut said = [false; 5];
    let last_move = match romblock::last(project, "moves") {
        0 => LAST_MOVE,
        n => n as u16,
    };
    for (i, (table, title)) in TABLES.into_iter().enumerate() {
        let Some(all) = text(project, table) else {
            continue;
        };
        let (mut rows, mut bad, mut still) = (Vec::new(), 0, 0);
        for line in all.lines() {
            let line = line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            if let Some((which, value)) = look(table, line) {
                looks[i + 1][which] = value;
            } else if let Some(line) = parse(table, line) {
                rows.push(line);
            } else {
                bad += 1;
            }
        }
        // An animation is a move's. eidos shows the change without one it lacks.
        let anims = rows.iter_mut().flat_map(|r| &mut r.rest[ANIM..ANIM + 2]);
        for anim in anims.chain(&mut looks[i + 1][..2]) {
            let id = *anim as usize;
            if *anim > last_move || id > 0 && !move_anims::has(project, id) {
                *anim = 0;
                still += 1;
            }
        }
        count[i] = rows.len();
        let bytes = rows.iter().flat_map(Line::bytes).collect::<Vec<u8>>();
        let at = code.room.put(&bytes);
        let engine = &mut code.room.engine;
        engine.points.push((VARIABLES[i].0, at));
        let n = (rows.len() as u32).to_le_bytes().to_vec();
        engine.values.push((VARIABLES[i].1, n));
        code.holds(Image::Overlay(93), table);
        if table == "tera" {
            let on = 1u32.to_le_bytes().to_vec();
            code.room.engine.values.push(("g_tera_on", on));
        }
        if bad > 0 {
            left(
                notes,
                table,
                &format!("{title}: {bad} lines that do not read"),
                "eidos leaves them out too.",
            );
        }
        if still > 0 {
            left(
                notes,
                table,
                &format!("{title}: {still} animations"),
                "They name a move without an animation. The change shows without one.",
            );
        }
    }
    said[0] = count[0] > 0;
    said[1] = count[1] > 0;
    said[2] = said[1];
    said[4] = said[1];
    said[3] = count[2] > 0;
    let mut own = project.msg_lines_in(TEXTS, BATTLE, None);
    own.extend(project.msg_lines_in(TEXTS, BATTLE, Some(language)));
    let mut messages = Vec::new();
    for (line, first, wordings) in ROWS {
        for (i, wording) in wordings.iter().enumerate() {
            if said[line] && !own.contains_key(&(first + i)) {
                let text = &lines().battle[column(language)][line * 3 + wording];
                messages.push((BATTLE, first + i, units(text, "", 0)));
            }
        }
    }
    items(code, project, bridge, language, &mut messages)?;
    let mut icons = Vec::new();
    for icon in &lines().icons {
        icons.extend(&icon.tiles);
        let colors = icon.on.iter().chain(&icon.off);
        icons.extend(colors.flat_map(|c| c.to_le_bytes()));
    }
    let icons = code.room.put(&icons);
    let state = code.room.put(&[0; STATE]);
    let engine = &mut code.room.engine;
    engine
        .points
        .extend([("gimmicks", state), ("icons", icons)]);
    let looks = looks.as_flattened().iter();
    engine.values.extend([
        ("g_look", looks.flat_map(|v| v.to_le_bytes()).collect()),
        ("g_battle_line_ok", said.map(u8::from).to_vec()),
    ]);
    Ok(messages)
}

/// The items for a Pokemon's Tera type, Dynamax level and Gigantamax.
fn items(
    code: &mut Code,
    project: &Project,
    bridge: &Bridge,
    language: &str,
    messages: &mut Vec<Message>,
) -> Result<(), String> {
    let all = project.table_lines("gimmick_items");
    if all.is_empty() {
        return Ok(());
    }
    let names = catalog::text_bank(bridge, TEXTS, TYPE_NAMES).map_err(|e| e.to_string())?;
    let words = &lines().items[column(language)];
    let (mut rows, mut starts) = (Vec::new(), Vec::new());
    let mut line = ITEM_LINES;
    for &item in all.keys() {
        let effect = gimmicks::item_effect(project, item);
        if effect.is_empty() {
            continue;
        }
        let giant = match effect.gigantamax {
            None => 0,
            Some(gimmicks::Gmax::On) => 1,
            Some(gimmicks::Gmax::Off) => 2,
            Some(gimmicks::Gmax::Switch) => 3,
        };
        let levels = effect.dynamax.unwrap_or(0);
        let tera = effect
            .tera
            .map(|t| names.get(t as usize).map_or("", String::as_str));
        rows.extend((item as u16).to_le_bytes());
        rows.extend([
            u8::from(tera.is_some()),
            effect.tera.unwrap_or(0),
            levels,
            giant,
        ]);
        starts.extend((line as u16).to_le_bytes());
        for text in item_lines(words, tera, levels, giant) {
            if !text.0.is_empty() {
                messages.push((PARTY, line, units(&text.0, tera.unwrap_or(""), text.1)));
            }
            line += 1;
        }
    }
    let count = (rows.len() as u32 / 6).to_le_bytes().to_vec();
    let (rows, starts) = (code.room.put(&rows), code.room.put(&starts));
    let engine = &mut code.room.engine;
    engine
        .points
        .extend([("g_items", rows), ("itemLines", starts)]);
    engine.values.push(("g_item_count", count));
    code.holds(Image::Overlay(91), "gimmick_items");
    Ok(())
}

/// What an item says, for each thing it can do to a Pokemon: Gigantamax
/// stays, is given or taken, by how many levels Dynamax rises (the number
/// in the line), and whether the Tera type changes.
fn item_lines(words: &[String], tera: Option<&str>, levels: u8, giant: u8) -> Vec<(String, u8)> {
    let mut out = Vec::new();
    for size in 0..if giant > 0 { 3 } else { 1 } {
        for level in 0..=levels {
            for change in 0..=usize::from(tera.is_some()) {
                let level_line = &words[if level == 1 { 1 } else { 2 }];
                let parts = [
                    (change > 0).then_some(&words[0]),
                    (level > 0).then_some(level_line),
                    (size > 0).then(|| &words[2 + size]),
                ];
                let parts: Vec<&str> = parts.into_iter().flatten().map(String::as_str).collect();
                out.push((parts.join("^"), level));
            }
        }
    }
    out
}

/// A message as the game stores it: `@` the Pokemon, `&` its species, `#`
/// a type, `%` a number, `|` a new line, `^` a new page.
fn units(text: &str, ty: &str, number: u8) -> Vec<u16> {
    let mut out = Vec::new();
    for c in text.chars() {
        match c {
            '@' => out.extend([0xF000, 0x0102, 1, 0]),
            '&' => out.extend([0xF000, 0x010C, 1, 1]),
            '|' => out.push(0xFFFE),
            '^' => out.extend([0xF000, 0xBE01, 0]),
            '#' => out.extend(ty.encode_utf16()),
            '%' => out.extend(number.to_string().encode_utf16()),
            c => out.extend(c.encode_utf16(&mut [0; 2]).iter()),
        }
    }
    out
}

/// A trainer's Pokemon: its Tera type, Dynamax level and Gigantamax, and
/// what it may use, in the number a Pokemon keeps them in.
pub(crate) fn of_trainer(e: &trainer_mons::Extras) -> Option<u32> {
    let allowed = e.gimmicks.as_deref();
    let set = e.tera.is_some() || e.dynamax.is_some() || e.gigantamax.is_some();
    if !set && allowed.is_none() {
        return None;
    }
    let mut out = 0;
    if let Some(t) = e.tera {
        out |= ((t as u32 + 1) & 31) << 8;
    }
    out |= (e.dynamax.unwrap_or(0).min(10) as u32) << 13;
    out |= u32::from(e.gigantamax == Some(true)) << 17;
    for kind in allowed.unwrap_or_default() {
        let at = trainer_mons::GIMMICKS.iter().position(|k| k == kind);
        out |= at.map_or(0, |i| 1 << (18 + i));
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_read_as_eidos_reads_them() {
        let mega = parse("mega", "130 = form=1 item=640 anim=561").unwrap();
        assert_eq!((mega.species, mega.form), (130, ANY_FORM));
        assert_eq!(mega.rest, [0, 1, 640, 0, 0, 0, 561, 0, 0]);
        assert_eq!(mega.bytes().len(), 24);
        assert!(parse("mega", "130 = form=1 item=640 move=5").is_none());
        let status = parse("z_moves", "status 14 = effect=1 stat=1").unwrap();
        assert_eq!((status.by, status.ty, status.rest[POWER]), (3, 1, 1));
        assert!(parse("z_moves", "status 14 = effect=1").is_none());
        assert!(parse("z_moves", "type 9 = item=640 zmove=561").is_some());
        assert!(parse("z_moves", "type 9 = item=640 zmove=561 move=3").is_none());
        assert_eq!(parse("max_moves", "guard = move=562").unwrap().by, 2);
        assert!(parse("max_moves", "6.0 = gmax=2 move=562").is_none());
        assert_eq!(parse("tera", "25 = type=12").unwrap().ty, 12);
        assert_eq!(look("max_moves", "size 8192"), Some((2, 8192)));
        assert_eq!(look("mega", "size 8192"), None);
    }

    #[test]
    fn an_item_has_a_line_for_each_thing_it_does() {
        let words = &lines().items[0];
        let all = item_lines(words, Some("Fire"), 2, 3);
        assert_eq!(all.len(), 2 * 3 * 3);
        assert_eq!(all[0].0, "");
        assert_eq!(all[1].0, "Now @'s Tera Type|is #!");
        // Everything at once: the last way it can go.
        assert_eq!(all[17].0.matches('^').count(), 2);
        assert_eq!(item_lines(words, Some("Fire"), 0, 0).len(), 2);
        assert_eq!(units("%|", "", 10), [0x31, 0x30, 0xFFFE]);
    }
}
