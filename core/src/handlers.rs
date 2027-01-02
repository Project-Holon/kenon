//! What a move, ability or item does in battle, as eidos lets a mod change
//! it: `eidos/tables/{move,ability,item}_handlers.txt`, one line per id,
//! `<id> = <base id> [key=value ...]` (eidos sdk/battle_handlers.h).
//!
//! The id takes the battle code of `base` (a built-in entry: "works like"),
//! with the numbers named by the keys changed. Which keys a base takes, and
//! their built-in values, come from eidos's `handler_params.json`; a base it
//! does not list takes no keys. eidos refuses a key the base has no place
//! for, so kenon offers and writes only the listed ones.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::modcode;
use crate::project::Project;

/// The copy that came with this kenon (eidos sdk/handler_params.json); the
/// eidos a mod is played on may have a newer one.
const BUNDLED: &str = include_str!("handler_params.json");

/// eidos takes up to four bases on one line.
pub const MAX_BASES: usize = 4;
/// A move without battle code of its own (Pound): a move that works like it
/// only does its damage.
pub const NO_MOVE_EFFECT: usize = 1;
/// Abilities with no battle code of their own (Illuminate, Early Bird,
/// Gluttony, No Guard, Honey Gather, Multitype): not a base to copy.
pub const NO_ABILITY_CODE: [usize; 6] = [35, 48, 82, 99, 118, 121];

/// The handler kind of a content table.
pub fn kind_of(table: &str) -> Option<&'static str> {
    match table {
        "moves" => Some("move"),
        "items" => Some("item"),
        "abilities" => Some("ability"),
        _ => None,
    }
}

fn table_name(kind: &str) -> String {
    format!("{kind}_handlers")
}

/// The reference for one kind, and where it came from.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Params {
    /// "bundled" or the file read.
    pub source: String,
    /// The eidos version it belongs to, when the file names one.
    pub eidos: Option<String>,
    /// Each key's allowed values: a list of words, or [low, high].
    pub keys: Value,
    /// id to {"keys": {key: built-in value}, "notes": [...]}.
    pub entries: Value,
    /// Named bases and keys kenon knows and the eidos of `source` does not,
    /// with the first version that reads them.
    pub needs: BTreeMap<String, String>,
}

/// The condition a part takes unless its base is marked `no_while` or not
/// listed: it works only while the state holds. No key of the base's own.
pub const WHILE: &str = "while";
/// Keys eidos 0.3.1 reads and its handler_params.json does not list.
const LATE_KEYS: [&str; 4] = ["background", "scroll", "scroll.2", "type.2"];

fn parse(text: &str) -> Result<Value, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("handler_params.json: {e}"))?;
    if v.get("format").and_then(Value::as_u64) != Some(1) {
        return Err("handler_params.json: unknown format".into());
    }
    Ok(v)
}

/// The reference: the one at `file` when given and readable, else the
/// bundled copy. What only the bundled copy has is added, so a mod can be
/// made for an eidos that is not out yet.
pub fn params(kind: &str, file: Option<&Path>) -> Result<Params, String> {
    let (source, v) = match file.and_then(|f| std::fs::read_to_string(f).ok().map(|t| (f, t))) {
        Some((f, text)) => (f.display().to_string(), parse(&text)?),
        None => ("bundled".to_string(), parse(BUNDLED)?),
    };
    let mut out = Params {
        source,
        eidos: v.get("eidos").and_then(Value::as_str).map(str::to_string),
        keys: v.get("keys").cloned().unwrap_or(Value::Null),
        entries: v.get(kind).cloned().unwrap_or(Value::Null),
        needs: BTreeMap::new(),
    };
    let bundled = parse(BUNDLED)?;
    let features = crate::min_eidos::Features::load(None)?;
    let mut join = |to: &mut Value, from: Option<&Value>| {
        let (Some(to), Some(from)) = (to.as_object_mut(), from.and_then(Value::as_object)) else {
            return;
        };
        for (name, value) in from {
            // A named base eidos lists without all of its keys (the
            // terrains' pictures in 0.3.1).
            if let (Some(have), Some(keys)) = (
                to.get_mut(name)
                    .and_then(|e| e.get_mut("keys"))
                    .and_then(Value::as_object_mut),
                value.get("keys").and_then(Value::as_object),
            ) {
                for (k, v) in keys.iter().filter(|(k, _)| LATE_KEYS.contains(&k.as_str())) {
                    have.entry(k.clone()).or_insert_with(|| v.clone());
                }
            }
            // A game id that is not listed takes no keys in that eidos.
            if name.parse::<usize>().is_ok() || to.contains_key(name) {
                continue;
            }
            to.insert(name.clone(), value.clone());
            let feature = format!("tables/{kind}_handlers.txt {name}");
            if let Some(v) = features.0.get(&feature) {
                out.needs.insert(name.clone(), v.to_string());
            }
        }
    };
    let knows_while = out.keys.get(WHILE).is_some();
    join(&mut out.keys, bundled.get("keys"));
    join(&mut out.entries, bundled.get(kind));
    if !knows_while {
        add_marks(&mut out.entries, bundled.get(kind));
        let feature = format!("tables/{kind}_handlers.txt repeat");
        if let Some(v) = features.0.get(&feature) {
            out.needs.insert("repeat".into(), v.to_string());
        }
    }
    Ok(out)
}

/// The list of an eidos from before `while` does not say which bases take
/// it or may repeat, nor lists the ones with no keys: kenon's copy does.
fn add_marks(to: &mut Value, from: Option<&Value>) {
    let (Some(to), Some(from)) = (to.as_object_mut(), from.and_then(Value::as_object)) else {
        return;
    };
    for (name, value) in from {
        let entry = to
            .entry(name.clone())
            .or_insert_with(|| serde_json::json!({"keys": {}, "notes": []}));
        for mark in ["no_while", "repeat"] {
            if let Some(m) = value.get(mark) {
                entry[mark] = m.clone();
            }
        }
    }
}

/// Whether a base is listed with a mark set.
fn marked(params: &Params, base: usize, mark: &str) -> bool {
    params.entries[entry_key(base)][mark] == Value::Bool(true)
}

impl Params {
    /// Adds a mod's own type words to the `type` key's values (eidos lists
    /// only the game's 17).
    pub fn add_types(&mut self, words: &[String]) {
        if let Some(list) = self.keys.get_mut("type").and_then(Value::as_array_mut) {
            for w in words {
                if !list.iter().any(|v| v.as_str() == Some(w)) {
                    list.push(Value::String(w.clone()));
                }
            }
        }
    }
}

/// The `code` part of a line: the mod's own rules or code answer the battle
/// events it names, which are its key `points`.
pub const CODE: usize = 0x2_0000;
pub const POINTS: &str = "points";

/// The battle events a `code` part can name.
pub fn points() -> Vec<&'static str> {
    modcode::RULES_TABLE
        .lines()
        .filter_map(|l| l.strip_prefix("point "))
        .map(str::trim)
        .collect()
}

/// One base of a line and the numbers changed in it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Part {
    pub base: usize,
    pub keys: BTreeMap<String, String>,
}

/// One line: the bases it works like, in order (`a [keys] + b [keys]`).
pub type Row = Vec<Part>;

/// The first named bases, in their kenon numbers' order (the ones before
/// eidos named more); the rest follow by name.
const FIRST_NAMED: [&str; 5] = [
    "misty_terrain",
    "flower_shield",
    "crafty_shield",
    "fairy_lock",
    "geomancy",
];
/// The first kenon number of a named base: past the u16 ids.
pub const NAMED_FIRST: usize = 0x1_0000;

/// Battle code eidos adds that no game entry has, named in the files
/// (`pixilate`, `geomancy`): every entry of the bundled handler_params.json
/// that is a name, not an id, of every kind. kenon numbers them past every
/// game id so they never meet a real one; the files hold the name.
pub fn named_bases() -> &'static [(String, usize)] {
    static LIST: std::sync::OnceLock<Vec<(String, usize)>> = std::sync::OnceLock::new();
    LIST.get_or_init(|| {
        let v = parse(BUNDLED).unwrap_or(Value::Null);
        let mut names: Vec<String> = FIRST_NAMED.iter().map(|n| n.to_string()).collect();
        let mut rest = std::collections::BTreeSet::new();
        for kind in ["move", "ability", "item"] {
            if let Some(m) = v.get(kind).and_then(Value::as_object) {
                for k in m.keys() {
                    if k.parse::<usize>().is_err() && !names.contains(k) {
                        rest.insert(k.clone());
                    }
                }
            }
        }
        names.extend(rest);
        names
            .into_iter()
            .enumerate()
            .map(|(i, n)| (n, NAMED_FIRST + i))
            .collect()
    })
}

/// A named base's name, for a kenon number from NAMED_FIRST on.
pub fn base_name(base: usize) -> Option<&'static str> {
    named_bases()
        .iter()
        .find(|(_, id)| *id == base)
        .map(|(n, _)| n.as_str())
}

/// How a base is written and listed: its name, or its number.
pub fn entry_key(base: usize) -> String {
    base_name(base).map_or_else(|| base.to_string(), str::to_string)
}

fn parse_base(word: &str) -> Option<usize> {
    word.parse().ok().or_else(|| {
        named_bases()
            .iter()
            .find(|(n, _)| n == word)
            .map(|(_, id)| *id)
    })
}

/// A battle moment by its name, or by its number (`0x15`) when it has none.
fn is_point(known: &[&str], p: &str) -> bool {
    let hex = p.strip_prefix("0x");
    known.contains(&p) || hex.is_some_and(|n| u16::from_str_radix(n, 16).is_ok())
}

fn parse_part(text: &str) -> Option<Part> {
    let mut words = text.split_whitespace();
    if text.trim_start().starts_with("code ") {
        let (keys, points): (Vec<&str>, Vec<&str>) = words.skip(1).partition(|w| w.contains('='));
        let known = self::points();
        if points.is_empty() || !points.iter().all(|p| is_point(&known, p)) {
            return None;
        }
        let mut keys: BTreeMap<String, String> = keys
            .iter()
            .filter_map(|w| w.split_once('='))
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        keys.insert(POINTS.into(), points.join(" "));
        return Some(Part { base: CODE, keys });
    }
    let base = parse_base(words.next()?)?;
    let keys = words
        .filter_map(|w| w.split_once('='))
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    Some(Part { base, keys })
}

pub(crate) fn parse_row(line: &str) -> Option<Row> {
    let row: Option<Row> = line.split('#').next()?.split('+').map(parse_part).collect();
    row.filter(|r| !r.is_empty())
}

fn format_row(row: &Row) -> String {
    let parts: Vec<String> = row
        .iter()
        .map(|p| {
            let mut s = entry_key(p.base);
            if p.base == CODE {
                s = format!("code {}", p.keys.get(POINTS).map_or("", String::as_str));
            }
            for (k, v) in p.keys.iter().filter(|(k, _)| *k != POINTS) {
                s.push_str(&format!(" {k}={v}"));
            }
            s
        })
        .collect();
    parts.join(" + ")
}

/// The mod's rows for a kind.
pub fn rows(project: &Project, kind: &str) -> BTreeMap<usize, Row> {
    project
        .table_lines(&table_name(kind))
        .into_iter()
        .filter_map(|(id, line)| Some((id, parse_row(&line)?)))
        .collect()
}

/// The lines kenon does not edit (`code entry turn_end`, a base of a later
/// eidos), as written. They stay as they are.
pub fn own_lines(project: &Project, kind: &str) -> BTreeMap<usize, String> {
    let mut lines = project.table_lines(&table_name(kind));
    lines.retain(|_, line| parse_row(line).is_none());
    lines
}

/// Writes a line as it is, such as one with battle code.
pub(crate) fn set_line(project: &Project, kind: &str, id: usize, line: &str) -> Result<(), String> {
    let mut all = rows(project, kind);
    all.remove(&id);
    let mut lines = own_lines(project, kind);
    lines.insert(id, line.to_string());
    write_all(project, kind, &all, lines)
}

fn write(project: &Project, kind: &str, rows: &BTreeMap<usize, Row>) -> Result<(), String> {
    write_all(project, kind, rows, own_lines(project, kind))
}

fn write_all(
    project: &Project,
    kind: &str,
    rows: &BTreeMap<usize, Row>,
    mut lines: BTreeMap<usize, String>,
) -> Result<(), String> {
    lines.extend(rows.iter().map(|(id, r)| (*id, format_row(r))));
    project
        .write_table_lines(
            &table_name(kind),
            &lines,
            "<id> = <works like id> [key=value ...] (eidos battle handlers).",
        )
        .map_err(|e| e.to_string())
}

/// Checks a value against a key's allowed values; returns it in the form
/// eidos reads.
fn check_value(keys: &Value, key: &str, value: &str) -> Result<String, String> {
    let name = key.split('.').next().unwrap_or(key);
    let allowed = keys
        .get(name)
        .and_then(Value::as_array)
        .ok_or_else(|| format!("{key} is not a key eidos knows"))?;
    let bad = || format!("{value} is not allowed for {key}");
    let value = value.trim();
    match name {
        // Whole numbers in a [low, high] range (stages, chance, turns, form,
        // and any later number key).
        _ if name != "ratio" && allowed.len() == 2 && allowed.iter().all(|a| a.is_i64()) => {
            let n: i64 = value.parse().map_err(|_| bad())?;
            let (lo, hi) = (
                allowed[0].as_i64().unwrap_or(0),
                allowed[1].as_i64().unwrap_or(0),
            );
            if n < lo || n > hi || (name == "stages" && n == 0) {
                return Err(bad());
            }
            Ok(n.to_string())
        }
        "ratio" => {
            let n: f64 = value.parse().map_err(|_| bad())?;
            let (lo, hi) = (
                allowed[0].as_f64().unwrap_or(0.0),
                allowed[1].as_f64().unwrap_or(0.0),
            );
            if !(lo..=hi).contains(&n) {
                return Err(bad());
            }
            Ok(format!("{}", (n * 100.0).round() / 100.0))
        }
        "hp" => {
            let d: u32 = value
                .strip_prefix("1/")
                .and_then(|d| d.parse().ok())
                .ok_or_else(bad)?;
            if !(1..=16).contains(&d) {
                return Err(bad());
            }
            Ok(format!("1/{d}"))
        }
        _ => {
            if allowed.iter().any(|a| a.as_str() == Some(value)) {
                Ok(value.to_string())
            } else {
                Err(bad())
            }
        }
    }
}

/// The factor work slots a base's handlers use ("work" in the reference;
/// none when it does not say).
fn work(params: &Params, base: usize) -> Vec<u64> {
    slots(params, base, "work")
}

/// Whether two bases keep different things in one work slot. A slot marked
/// `work_warn` on either is only worth a warning: eidos still loads the line.
fn clash(params: &Params, a: usize, b: usize) -> bool {
    let (wa, wb) = (work(params, a), work(params, b));
    let warn = [slots(params, a, "work_warn"), slots(params, b, "work_warn")].concat();
    wa.iter().any(|s| wb.contains(s) && !warn.contains(s))
}

fn slots(params: &Params, base: usize, field: &str) -> Vec<u64> {
    params
        .entries
        .get(entry_key(base))
        .and_then(|e| e.get(field))
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_u64).collect())
        .unwrap_or_default()
}

fn same(builtin: &Value, value: &str) -> bool {
    match builtin {
        Value::String(s) => s == value,
        Value::Number(n) => n.as_f64() == value.parse::<f64>().ok(),
        // A building block's key with no default: not set.
        Value::Null => value.trim().is_empty(),
        _ => false,
    }
}

/// Sets what `id` does: works like each part's base, in order, with the
/// part's keys changed; None or an empty row is its own built-in behaviour
/// (a new entry: nothing). Keys left at the base's built-in value are not
/// written, and a base may come only once unless it is marked `repeat`.
pub fn set(
    project: &Project,
    kind: &str,
    params: &Params,
    id: usize,
    row: Option<Row>,
) -> Result<(), String> {
    if let Some(line) = own_lines(project, kind).get(&id) {
        return Err(format!("kenon does not edit this line: {line}"));
    }
    let mut all = rows(project, kind);
    let mut out: Row = Vec::new();
    let row = row.unwrap_or_default();
    if row.len() > MAX_BASES {
        return Err(format!("at most {MAX_BASES} bases on one line"));
    }
    for part in row {
        // A base whose own line joins several bases cannot be joined again
        // (eidos refuses it); the line's own id is the built-in one.
        if part.base != id && all.get(&part.base).is_some_and(|r| r.len() > 1) {
            return Err(format!("{} already works like several others", part.base));
        }
        if out.iter().any(|p| p.base == part.base) && !marked(params, part.base, "repeat") {
            return Err(format!("{} is picked twice", part.base));
        }
        // An ability works only through battle code the game registers for
        // it. These six have none: the game tests their ids elsewhere, so a
        // copy would do nothing (eidos research abilities.md: no registry
        // row, checked against the ROM).
        if kind == "ability" && part.base != id && NO_ABILITY_CODE.contains(&part.base) {
            return Err(format!(
                "ability {} has no battle code of its own to copy",
                part.base
            ));
        }
        // Bases that keep a counter in the same work slot (Slow Start's
        // turns, Flash Fire's flag) would overwrite each other.
        if let Some(p) = out.iter().find(|p| clash(params, p.base, part.base)) {
            return Err(format!("{} and {} cannot be combined", p.base, part.base));
        }
        if part.base == CODE {
            let given = part.keys.get(POINTS).cloned().unwrap_or_default();
            let known = points();
            let chosen: Vec<&str> = given.split_whitespace().collect();
            if chosen.is_empty() {
                return Err("pick when the rule runs".into());
            }
            if let Some(p) = chosen.iter().find(|p| !is_point(&known, p)) {
                return Err(format!("there is no battle event {p}"));
            }
            let mut keys = BTreeMap::from([(POINTS.to_string(), chosen.join(" "))]);
            if let Some(v) = part.keys.get(WHILE).filter(|v| !v.is_empty()) {
                keys.insert(WHILE.into(), check_value(&params.keys, WHILE, v)?);
            }
            out.push(Part { base: CODE, keys });
            continue;
        }
        let builtin = params
            .entries
            .get(entry_key(part.base))
            .and_then(|e| e.get("keys"));
        let mut keys = BTreeMap::new();
        for (k, v) in &part.keys {
            if k == WHILE {
                if v.is_empty() {
                    continue;
                }
                if params.entries.get(entry_key(part.base)).is_none()
                    || marked(params, part.base, "no_while")
                {
                    return Err(format!("{} takes no condition", entry_key(part.base)));
                }
                keys.insert(k.clone(), check_value(&params.keys, k, v)?);
                continue;
            }
            let default = builtin
                .and_then(|b| b.get(k))
                .ok_or_else(|| format!("the base takes no {k}"))?;
            let v = check_value(&params.keys, k, v)?;
            if !same(default, &v) {
                keys.insert(k.clone(), v);
            }
        }
        out.push(Part {
            base: part.base,
            keys,
        });
    }
    let own = out.len() == 1 && out[0].base == id && out[0].keys.is_empty();
    if out.is_empty() || own {
        all.remove(&id);
    } else {
        all.insert(id, out);
    }
    // A move that played its old base's animation keeps it when the new
    // base has none of its own (a named effect).
    let anim_before = (kind == "move").then(|| crate::move_anims::current(project, id));
    write(project, kind, &all)?;
    match anim_before {
        Some(before) => crate::move_anims::keep_after_handler_change(project, id, before),
        None => Ok(()),
    }
}

/// After an added type is removed: `type=` keys naming it (by its word or
/// number) go, so the base's own type applies; numbers past it move down.
pub fn remove_type_keys(project: &Project, word: Option<&str>, id: usize) -> Result<bool, String> {
    let mut changed = false;
    for kind in ["move", "ability", "item"] {
        let mut all = rows(project, kind);
        let mut touched = false;
        for row in all.values_mut() {
            for part in row.iter_mut() {
                let mut keys = BTreeMap::new();
                for (k, v) in std::mem::take(&mut part.keys) {
                    if k.split('.').next() != Some("type") {
                        keys.insert(k, v);
                        continue;
                    }
                    let n: Option<usize> = v.parse().ok();
                    if Some(v.as_str()) == word || n == Some(id) {
                        touched = true;
                    } else if let Some(n) = n.filter(|&n| n > id) {
                        touched = true;
                        keys.insert(k, (n - 1).to_string());
                    } else {
                        keys.insert(k, v);
                    }
                }
                part.keys = keys;
            }
        }
        if touched {
            write(project, kind, &all)?;
            changed = true;
        }
    }
    Ok(changed)
}

/// After an added entry is removed: its row goes and the later ids move
/// down one. Returns whether anything changed.
pub fn remove_id(project: &Project, kind: &str, id: usize) -> Result<bool, String> {
    let old = rows(project, kind);
    let own = own_lines(project, kind);
    let named = |r: &Row| r.iter().any(|p| p.base == id);
    if !(old.contains_key(&id) || own.contains_key(&id) || old.values().any(named)) {
        return Ok(false);
    }
    let own = own.into_iter().filter(|(i, _)| *i != id).collect();
    let left = old
        .into_iter()
        .filter(|(i, _)| *i != id)
        .map(|(i, mut r)| {
            r.retain(|p| p.base != id);
            (i, r)
        })
        .filter(|(_, r)| !r.is_empty())
        .collect();
    write_all(project, kind, &left, own)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_round_trip() {
        let r = parse_row("22 stat=spatk stages=-2").unwrap();
        assert_eq!(r[0].base, 22);
        assert_eq!(r[0].keys["stat"], "spatk");
        assert_eq!(format_row(&r), "22 stages=-2 stat=spatk");
        let two = parse_row("22 stat=spatk + 26").unwrap();
        assert_eq!(two.len(), 2);
        assert_eq!(two[1].base, 26);
        assert_eq!(format_row(&two), "22 stat=spatk + 26");
        assert!(parse_row("22 + x").is_none());
        // Named bases read and write by name.
        let named = parse_row("misty_terrain").unwrap();
        assert_eq!(named[0].base, NAMED_FIRST);
        assert_eq!(format_row(&named), "misty_terrain");
        assert_eq!(
            format_row(&parse_row("13 + geomancy").unwrap()),
            "13 + geomancy"
        );
    }

    #[test]
    fn an_older_eidos_still_lists_what_kenon_knows() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("handler_params.json");
        let old = r#"{"format":1,"eidos":"0.3.0","keys":{"ratio":[0.1,4.0]},"ability":{"grass_pelt":{"keys":{"ratio":1.5},"notes":[]}}}"#;
        std::fs::write(&file, old).unwrap();
        let p = params("ability", Some(&file)).unwrap();
        assert_eq!(p.needs["stat_ratio"], "0.3.1");
        assert_eq!(p.needs["while"], "0.3.1");
        assert_eq!(p.needs["repeat"], "0.3.1");
        assert!(!p.needs.contains_key("grass_pelt"));
        assert_eq!(p.entries["start_terrain"]["keys"]["terrain"], "electric");
        // Listed for its condition, with no keys that eidos would refuse.
        assert_eq!(p.entries["22"]["keys"], serde_json::json!({}));
    }

    #[test]
    fn a_shared_slot_is_refused_or_a_warning() {
        let entry = |work: Value, warn: Value| serde_json::json!({"keys": {}, "work": work, "work_warn": warn});
        let mut p = params("ability", None).unwrap();
        p.entries = serde_json::json!({
            "1": entry([0].as_slice().into(), Value::Null),
            "2": entry([0, 1].as_slice().into(), Value::Null),
            "3": entry([0].as_slice().into(), [0].as_slice().into()),
        });
        assert!(clash(&p, 1, 2));
        assert!(!clash(&p, 1, 3));
        assert!(!clash(&p, 3, 2));
    }

    #[test]
    fn a_line_with_battle_code() {
        let row = parse_row("167 + code power_ratio while=rain").unwrap();
        assert_eq!((row[0].base, row[1].base), (167, CODE));
        assert_eq!(row[1].keys[POINTS], "power_ratio");
        assert_eq!(format_row(&row), "167 + code power_ratio while=rain");
        let two = parse_row("code entry turn_end").unwrap();
        assert_eq!(format_row(&two), "code entry turn_end");
        // a moment by its number, as the templates have
        assert_eq!(format_row(&parse_row("code 0x15").unwrap()), "code 0x15");
        // no moment, or an unknown one: the line stays the user's
        assert!(parse_row("code nope").is_none());
        assert!(parse_row("code while=rain").is_none());
        let dir = tempfile::tempdir().unwrap();
        let project = Project::create(dir.path(), "test", None).unwrap();
        let p = params("ability", None).unwrap();
        set(&project, "ability", &p, 165, Some(two.clone())).unwrap();
        assert_eq!(rows(&project, "ability")[&165], two);
        let none = Part {
            base: CODE,
            keys: BTreeMap::new(),
        };
        assert!(set(&project, "ability", &p, 165, Some(vec![none])).is_err());
        for line in [
            "code 0x15 turn_end",
            "hit_type_stat type=fire type.2=water stat=speed stages=6",
        ] {
            let row = parse_row(line);
            set(&project, "ability", &p, 165, row.clone()).unwrap();
            assert_eq!(rows(&project, "ability").get(&165), row.as_ref());
        }
    }

    #[test]
    fn lines_with_code_stay() {
        let dir = tempfile::tempdir().unwrap();
        let project = Project::create(dir.path(), "test", None).unwrap();
        let p = params("ability", None).unwrap();
        let path = project.table_path("ability_handlers");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "166 = 33 + code nope turn_end\n").unwrap();
        let line = "33 + code nope turn_end";
        set(&project, "ability", &p, 165, parse_row("22")).unwrap();
        assert_eq!(own_lines(&project, "ability")[&166], line);
        // Not replaced by an edit, nor moved when another entry goes.
        assert!(set(&project, "ability", &p, 166, parse_row("22")).is_err());
        set(&project, "ability", &p, 165, None).unwrap();
        assert_eq!(own_lines(&project, "ability")[&166], line);
        assert!(!remove_id(&project, "ability", 165).unwrap());
        assert_eq!(own_lines(&project, "ability")[&166], line);
        assert!(remove_id(&project, "ability", 166).unwrap());
        assert!(own_lines(&project, "ability").is_empty());
    }

    #[test]
    fn a_part_can_have_a_condition() {
        let dir = tempfile::tempdir().unwrap();
        let project = Project::create(dir.path(), "test", None).unwrap();
        let p = params("ability", None).unwrap();
        let row = |text: &str| Some(parse_row(text).unwrap());
        let line = "stat_ratio ratio=2 stat=speed while=electric_terrain + 22 while=rain";
        set(&project, "ability", &p, 165, row(line)).unwrap();
        assert_eq!(format_row(&rows(&project, "ability")[&165]), line);
        // An entry's own effect with a condition is a change.
        set(&project, "ability", &p, 22, row("22 while=sun")).unwrap();
        assert!(rows(&project, "ability").contains_key(&22));
        assert!(set(&project, "ability", &p, 165, row("22 while=fog")).is_err());
        let twice = "stat_ratio stat=speed while=electric_terrain + stat_ratio stat=def while=grassy_terrain";
        set(&project, "ability", &p, 166, row(twice)).unwrap();
        assert!(set(
            &project,
            "ability",
            &p,
            166,
            row("5 while=sun + 5 while=rain")
        )
        .is_err());
        let mut p = p;
        p.entries["22"]["no_while"] = Value::Bool(true);
        assert!(set(&project, "ability", &p, 165, row("22 while=rain")).is_err());
        let used = crate::min_eidos::uses(&project);
        for f in ["while", "stat_ratio", "repeat"] {
            assert!(used.contains(&format!("tables/ability_handlers.txt {f}")));
        }
    }

    #[test]
    fn bundled_reference() {
        let p = params("ability", None).unwrap();
        assert_eq!(p.entries["22"]["keys"]["stat"], "atk");
        let keys = &p.keys;
        assert_eq!(check_value(keys, "stages", "-2").unwrap(), "-2");
        assert!(check_value(keys, "stages", "0").is_err());
        assert!(check_value(keys, "stages", "7").is_err());
        assert_eq!(check_value(keys, "hp", "1/2").unwrap(), "1/2");
        assert!(check_value(keys, "hp", "1/17").is_err());
        assert_eq!(check_value(keys, "ratio.2", "1.75").unwrap(), "1.75");
        assert!(check_value(keys, "stat", "hp").is_err());
    }
}
