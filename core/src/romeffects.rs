//! Battle effects for an exported ROM that are more than another entry's:
//! with settings, several on one entry, or made by eidos, and exact healing.
//!
//! The code for them is eidos's own (core/rom/effects.c). eidos reads the
//! lines of the project as the game starts. Here they are read now, and
//! [`put`] writes what eidos would have in memory: its entries, the kinds of
//! move, the healing amounts, and which of its battle messages the ROM has.
//!
//! `rom_effects.json` (tools/rom-effects.c) has eidos's words and messages.

use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;

use serde::Deserialize;

use crate::code::Image;
use crate::item_heal::{self, Hp};
use crate::msg;
use crate::project::Project;
use crate::romcode::{left, Code, Word};
use crate::romdex::TEXTS;
use crate::romrules::Rules;
use crate::type_pictures::{self, GAME_TYPE_WORDS};
use crate::{move_kinds, romblock, romgimmicks, romtables, types};

/// The kinds of entry: the table, and the game's number for it.
const TABLES: [(&str, u32); 3] = [
    ("ability_handlers", 4),
    ("move_handlers", 0),
    ("item_handlers", 5),
];
/// The most settings eidos keeps for one effect, and effects for one entry.
const MOST_KEYS: usize = 12;
const MOST_PARTS: usize = 4;
/// Room for one effect's list of functions when several are joined. The
/// longest list of the game or eidos has 11 rows of 8 bytes.
const JOINED: usize = 16 * 8;
/// `code`: battle events that the project's rules on battle.code answer
/// (eidos `BW_BH_CODE`), at most this many.
const CODE: i32 = 0x10400;
const MOST_POINTS: usize = 24;
/// The bytes of core/rom/battlecode.c's `g_work` and `g_fields`.
const WORK: usize = 64 * 20;
const FIELDS: usize = 32 * 220;
/// `{var 0x0107 ..}`: a move's name.
const MOVE_NAME: [u16; 2] = [0xF000, 0x0107];

#[derive(Deserialize)]
struct Line {
    base: i32,
    bank: usize,
    line: usize,
    /// English, French, German, Italian, Spanish.
    text: [Option<String>; 5],
}

#[derive(Deserialize)]
struct Words {
    moves: HashMap<String, i32>,
    abilities: HashMap<String, i32>,
    keys: HashMap<String, u8>,
    /// The battle events of `code`.
    points: HashMap<String, u16>,
    words: HashMap<String, HashMap<String, i32>>,
    /// The messages of a terrain that no move started (first, past the last).
    plain: [usize; 2],
    lines: Vec<Line>,
}

fn words() -> &'static Words {
    static W: OnceLock<Words> = OnceLock::new();
    W.get_or_init(|| serde_json::from_str(include_str!("rom_effects.json")).expect("rom_effects"))
}

#[derive(Debug, Default, PartialEq)]
struct Part {
    /// The game's number, or eidos's. 0 does nothing.
    base: i32,
    /// `while`: a state of the battle, 0 for none.
    state: u8,
    /// Key, number (`stat.2`), value.
    keys: Vec<(u8, u8, i32)>,
    /// The battle events of `code`, and whether Mold Breaker skips it.
    points: Vec<u16>,
    breakable: bool,
}

struct Entry {
    kind: u32,
    id: u32,
    parts: Vec<Part>,
}

fn value(key: &str, text: &str, names: &[String]) -> Option<i32> {
    let words = &words().words;
    let number = |lo: i32, hi: i32| text.parse().ok().filter(|n| (lo..=hi).contains(n));
    match key {
        "stages" | "priority" => number(-6, 6),
        "chance" => number(0, 100),
        "accuracy" => number(1, 100),
        "turns" => number(1, 63),
        "damage" => number(1, 999),
        "power" => number(1, 255),
        "form" => number(0, 31),
        "scroll" => number(-120, 120),
        "background" if text == "none" => Some(-1),
        "background" => number(0, 65532),
        "type" => names
            .iter()
            .position(|n| n == text)
            .map(|n| n as i32)
            .or_else(|| number(0, names.len() as i32 - 1)),
        "ratio" => {
            let v: f64 = text.parse().ok().filter(|v| (0.1..=4.0).contains(v))?;
            Some((v * 4096.0 + 0.5) as i32)
        }
        "hp" => {
            let part = text.strip_prefix("1/")?.parse().ok();
            part.filter(|n| (1..=16).contains(n))
        }
        _ => words.get(key)?.get(text).copied(),
    }
}

/// A battle event by its name.
pub(crate) fn point(name: &str) -> Option<u16> {
    words().points.get(name).copied()
}

/// What follows `code`.
fn code_part<'a>(items: impl Iterator<Item = &'a str>) -> Option<Part> {
    let mut part = Part {
        base: CODE,
        ..Part::default()
    };
    for item in items {
        if let Some(state) = item.strip_prefix("while=") {
            part.state = *words().words["while"].get(state)? as u8;
        } else if item == "breakable" {
            part.breakable = true;
        } else {
            let hex = item.strip_prefix("0x").or_else(|| item.strip_prefix("0X"));
            let number = hex.and_then(|h| u16::from_str_radix(h, 16).ok());
            let id = point(item).or(number.filter(|n| (1..=0x100).contains(n)))?;
            if part.points.contains(&id) {
                return None;
            }
            part.points.push(id);
        }
    }
    (1..=MOST_POINTS)
        .contains(&part.points.len())
        .then_some(part)
}

/// An entry's effects. None for a line eidos leaves out too.
fn parts(kind: u32, line: &str, names: &[String]) -> Option<Vec<Part>> {
    let words = words();
    let mut out: Vec<Part> = Vec::new();
    for text in line.split('#').next()?.split('+') {
        let mut items = text.split_whitespace();
        let base = items.next()?;
        if base == "code" {
            if out.iter().any(|p| p.base == CODE) {
                return None;
            }
            out.push(code_part(items)?);
            continue;
        }
        let named = match kind {
            0 => words.moves.get(base),
            4 => words.abilities.get(base),
            _ => None,
        };
        let mut part = Part {
            base: match named {
                Some(&n) => n,
                None => base.parse().ok().filter(|n| (1..=0xFFFF).contains(n))?,
            },
            ..Part::default()
        };
        for item in items {
            let (key, text) = item.split_once('=')?;
            if key == "while" {
                part.state = *words.words["while"].get(text)? as u8;
                continue;
            }
            let (key, index) = match key.split_once('.') {
                Some((k, n)) => (k, n.parse().ok().filter(|n| (1..=8).contains(n))?),
                None => (key, 1),
            };
            let number = *words.keys.get(key)?;
            part.keys.push((number, index, value(key, text, names)?));
        }
        if part.keys.len() > MOST_KEYS {
            return None;
        }
        out.push(part);
    }
    (out.len() <= MOST_PARTS).then_some(out)
}

/// Whether an entry with this effect can show the message
/// (eidos `part_shows`).
fn shows(entry: &Entry, part: &Part, line: &Line) -> bool {
    let words = words();
    let plain = line.bank == 14 && (words.plain[0]..words.plain[1]).contains(&line.line);
    if entry.kind == 0 && part.base == line.base {
        return !plain;
    }
    if entry.kind != 4 || part.base != words.abilities["start_terrain"] {
        return false;
    }
    let terrain = words.keys["terrain"];
    let all = &words.words["terrain"];
    let mine = part.keys.iter().find(|k| k.0 == terrain);
    let mine = mine.map_or(all["electric"], |k| k.2);
    let name = all.iter().find(|w| *w.1 == mine).map(|w| w.0);
    name.is_some_and(|n| words.moves.get(&format!("{n}_terrain")) == Some(&line.base))
}

/// A message as the game stores it: `@` a Pokemon, `#` a type, `$` a move,
/// `|` a new line.
fn units(text: &str) -> Vec<u16> {
    let mut out = Vec::new();
    for c in text.encode_utf16() {
        let tag = |kind, argument| [0xF000, kind, 1, argument];
        match u8::try_from(c) {
            Ok(b'@') => out.extend(tag(0x0102, 0)),
            Ok(b'#') => out.extend(tag(0x0103, 1)),
            Ok(b'$') => out.extend(tag(MOVE_NAME[1], 1)),
            Ok(b'|') => out.push(0xFFFE),
            _ => out.push(c),
        }
    }
    out
}

/// The place of a language after English.
pub(crate) fn column(language: &str) -> usize {
    let all = ["fr", "de", "it", "es"];
    all.iter().position(|l| *l == language).map_or(0, |i| i + 1)
}

/// Where the engine's data is in the block, until its variables are set.
#[derive(Default)]
pub(crate) struct Engine {
    /// Variables of our code that hold an address of the block.
    pub points: Vec<(&'static str, u32)>,
    /// And those that hold these bytes.
    pub values: Vec<(&'static str, Vec<u8>)>,
}

/// A message for the ROM: text file, line, characters.
pub(crate) type Message = (usize, usize, Vec<u16>);

/// Whether the project needs eidos's code for its effects.
fn needed(project: &Project) -> bool {
    let near = project.table_lines("item_heal").into_values().any(|line| {
        let heal = item_heal::parse_line(&line);
        heal.hp.is_some_and(|hp| !hp.byte().1) || heal.held.is_some_and(|n| n > 255)
    });
    // Judgment, Techno Blast and their users ask for the items of types.
    // And the gimmicks' code goes with it.
    near || !romtables::plates(project).is_empty()
        || romgimmicks::on(project)
        || TABLES.iter().any(|t| !romblock::simple(project, t.0))
}

/// Puts the project's effects in the block. None when its lines only name
/// other entries of the game, for which the game's own list is enough
/// ([`romblock::effects`]).
pub(crate) fn put(
    code: &mut Code,
    project: &Project,
    language: &str,
    rules: &Rules,
    notes: &mut Vec<Word>,
) -> Option<Vec<Message>> {
    let kinds_of = project.table_lines("move_kinds").into_keys();
    if !needed(project) {
        if kinds_of.len() > 0 {
            left(
                notes,
                "move_kinds",
                "Kinds of move",
                "Only effects that eidos adds ask for them, and the project uses none.",
            );
        }
        return None;
    }
    let looks = type_pictures::all(project);
    let names: Vec<String> = (0..types::count_in(project))
        .map(|t| match GAME_TYPE_WORDS.get(t) {
            Some(name) => name.to_string(),
            None => looks
                .get(&t)
                .and_then(|l| l.name.clone())
                .unwrap_or_default(),
        })
        .collect();
    let mut entries = Vec::new();
    for (table, kind) in TABLES {
        let (mut own, mut bad) = (0, 0);
        let lines = project.table_lines(table);
        if !lines.is_empty() {
            code.holds(Image::Overlay(93), table);
        }
        for (id, line) in lines {
            let Some(parts) = parts(kind, &line, &names) else {
                bad += 1;
                continue;
            };
            own += usize::from(parts.iter().any(|p| p.base == CODE));
            let id = id as u32;
            entries.push(Entry { kind, id, parts });
        }
        if own > 0 && !rules.coded {
            left(
                notes,
                table,
                &format!("Effects with the project's own code: {own}"),
                "No rule on battle.code runs for them in the ROM. The other effects of these entries do.",
            );
        }
        if bad > 0 {
            left(
                notes,
                table,
                &format!("Effect lines that do not read: {bad}"),
                "Each needs a number or name of an effect, and settings eidos knows.",
            );
        }
    }
    if kinds_of.len() > 0 {
        code.holds(Image::Overlay(93), "move_kinds");
    }
    let fairy = names.iter().position(|n| n == "fairy");
    code.room.fairy = fairy.unwrap_or(0) as u32;
    let messages = messages(code, project, language, &entries);
    put_entries(code, &entries);
    let work = code.room.put(&[0; WORK]);
    code.room.engine.points.push(("g_work", work));
    if rules.fields {
        let fields = code.room.put(&vec![0; FIELDS]);
        code.room.engine.points.push(("g_fields", fields));
    }
    let mut kinds = Vec::new();
    for id in kinds_of {
        let bit = |k: &String| move_kinds::KINDS.iter().position(|n| n == k);
        let mine = move_kinds::kinds(project, id);
        let bits: u8 = mine.iter().filter_map(bit).map(|b| 1 << b).sum();
        kinds.extend([id as u16, bits as u16].map(u16::to_le_bytes).concat());
    }
    let mut heals = Vec::new();
    for (item, line) in project.table_lines("item_heal") {
        let heal = item_heal::parse_line(&line);
        let (kind, amount) = match heal.hp {
            None => (0, 0),
            Some(Hp::Fixed(n)) => (1, n),
            Some(Hp::Fraction(n)) => (2, n),
            Some(Hp::Full) => (3, 0),
        };
        let held = heal.held.unwrap_or(0);
        let row = [item as u16, kind, amount as u16, held as u16];
        heals.extend(row.map(u16::to_le_bytes).concat());
    }
    for (name, count, rows, size) in [
        ("kind_lines", "kind_count", kinds, 4),
        ("g_heals", "heal_count", heals, 8),
    ] {
        let at = code.room.put(&rows);
        code.room.engine.points.push((name, at));
        let count_bytes = ((rows.len() / size) as u32).to_le_bytes();
        code.room.engine.values.push((count, count_bytes.to_vec()));
    }
    Some(messages)
}

/// eidos's entries (tools/rom-code.py makes their lists pointers).
fn put_entries(code: &mut Code, entries: &[Entry]) {
    let room = &mut code.room;
    let mut joined = 0;
    let mut rows: Vec<[u32; 11]> = Vec::new();
    let mut lists = Vec::new();
    for e in entries {
        let mut parts: Vec<u8> = Vec::new();
        let mut keys = Vec::new();
        for p in &e.parts {
            let params: Vec<u8> = p
                .keys
                .iter()
                .flat_map(|&(key, index, value)| {
                    let value = value.to_le_bytes();
                    [[key, index, 0, 0], value].concat()
                })
                .collect();
            let points: Vec<u8> = p.points.iter().flat_map(|n| n.to_le_bytes()).collect();
            keys.push([(12, room.put(&params)), (16, room.put(&points))]);
            let last = p.points.len() as u32 | u32::from(p.breakable) << 8;
            let words = [
                p.base as u32,
                p.state as u32,
                p.keys.len() as u32,
                0,
                0,
                last,
            ];
            parts.extend(words.map(u32::to_le_bytes).concat());
        }
        let at = room.put(&parts);
        for (i, both) in keys.into_iter().enumerate() {
            for (place, to) in both {
                room.inner.push((at + i as u32 * 24 + place, to));
            }
        }
        lists.push(at);
        // As in eidos: several effects or a rule's own go through a joined list.
        if e.parts.len() > 1 || e.parts.iter().any(|p| p.base == CODE) {
            let rows = |p: &Part| JOINED.max(p.points.len() * 8);
            joined += e.parts.iter().map(rows).sum::<usize>();
        }
        let mut row = [0; 11];
        row[..4].copy_from_slice(&[e.kind, e.id, 0, e.parts.len() as u32]);
        rows.push(row);
    }
    let bytes: Vec<u8> = rows
        .as_flattened()
        .iter()
        .flat_map(|w| w.to_le_bytes())
        .collect();
    let at = room.put(&bytes);
    for (i, to) in lists.into_iter().enumerate() {
        room.inner.push((at + i as u32 * 44 + 16, to));
    }
    let buffer = room.put(&vec![0; joined]);
    let states = entries.iter().flat_map(|e| &e.parts);
    let states = states.filter(|p| p.state != 0).count() as u32;
    let engine = &mut room.engine;
    engine.points.extend([
        ("g_entries", at),
        ("joined", buffer),
        ("joined_end", buffer + joined as u32),
    ]);
    for (name, n) in [("bh_count", entries.len() as u32), ("g_conds", states)] {
        engine.values.push((name, n.to_le_bytes().to_vec()));
    }
}

/// eidos's messages that the entries can show, and what our code knows of
/// them: whether there is one, and whether it names a move. The project's
/// own line for a message stays.
fn messages(code: &mut Code, project: &Project, language: &str, entries: &[Entry]) -> Vec<Message> {
    let mut mine: BTreeMap<usize, BTreeMap<usize, String>> = BTreeMap::new();
    let lines = &words().lines;
    let mut out = Vec::new();
    let (mut there, mut named) = (vec![0u8; lines.len()], vec![0u8; lines.len()]);
    for (i, line) in lines.iter().enumerate() {
        let shown = entries
            .iter()
            .any(|e| e.parts.iter().any(|p| shows(e, p, line)));
        if !shown {
            continue;
        }
        let own = mine.entry(line.bank).or_insert_with(|| {
            let mut all = project.msg_lines_in(TEXTS, line.bank, None);
            all.extend(project.msg_lines_in(TEXTS, line.bank, Some(language)));
            all
        });
        let own = own.get(&line.line).and_then(|t| msg::parse_display(t).ok());
        let text = own.or_else(|| {
            let new = units(line.text[column(language)].as_deref()?);
            out.push((line.bank, line.line, new.clone()));
            Some(new)
        });
        if let Some(text) = text {
            there[i] = 1;
            named[i] = u8::from(text.windows(2).any(|w| w == MOVE_NAME));
        }
    }
    let values = &mut code.room.engine.values;
    values.extend([("g_named_line_ok", there), ("g_named_line_move", named)]);
    out
}

/// A text file with the messages in it.
pub(crate) fn add(bank: &[u8], messages: &[&Message]) -> Result<Vec<u8>, String> {
    let mut bank = msg::Bank::parse(bank).map_err(|e| e.to_string())?;
    let section = bank.sections.first_mut().ok_or("A text file is empty.")?;
    for (_, line, units) in messages {
        let empty = msg::Message {
            units: Vec::new(),
            reserved: 0,
        };
        let length = section.messages.len().max(line + 1);
        section.messages.resize(length, empty);
        section.messages[*line].units.clone_from(units);
    }
    Ok(bank.build())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names() -> Vec<String> {
        let mut all: Vec<String> = GAME_TYPE_WORDS.map(str::to_string).to_vec();
        all.push("fairy".into());
        all
    }

    #[test]
    fn lines_read_as_eidos_reads_them() {
        let line = "22 stat.2=atk stages=-2 while=rain + pixilate type=fairy ratio=1.3 # x";
        let parts = parts(4, line, &names()).unwrap();
        let stat = words().words["stat"]["atk"];
        assert_eq!(parts[0].base, 22);
        assert_eq!(parts[0].state, 8);
        assert_eq!(parts[0].keys, [(0, 2, stat), (1, 1, -2)]);
        assert_eq!(parts[1].base, 0x1_0100);
        assert_eq!(parts[1].keys, [(4, 1, 17), (5, 1, 5325)]);
    }

    #[test]
    fn code_has_events_and_a_wrong_line_is_no_line() {
        let line = "234 + code entry 0x76 while=rain breakable";
        let all = parts(5, line, &names()).unwrap();
        assert_eq!((all[0].base, all[1].base), (234, CODE));
        assert_eq!(all[1].points, [0x55, 0x76]);
        assert_eq!((all[1].state, all[1].breakable), (8, true));
        let twice = ["code entry + code turn_end", "code", "code entry 0x55"];
        for bad in twice {
            assert!(parts(4, bad, &names()).is_none(), "{bad}");
        }
        for bad in ["", "22 stat=speeed", "22 stages=9", "nothing", "22 + "] {
            assert!(parts(4, bad, &names()).is_none(), "{bad}");
        }
        // eidos's own effects belong to one kind.
        assert!(parts(5, "pixilate", &names()).is_none());
    }

    #[test]
    fn a_message_has_the_games_tags() {
        assert_eq!(
            units("@ a|$"),
            [0xF000, 0x0102, 1, 0, 0x20, 0x61, 0xFFFE, 0xF000, 0x0107, 1, 1]
        );
    }
}
