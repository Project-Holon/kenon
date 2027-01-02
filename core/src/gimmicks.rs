//! Battle gimmicks (eidos docs/battle-gimmicks.md, "Layer B"): the tables
//! that make Mega Evolution, Z-Moves, Dynamax and Terastallization work for
//! the Pokemon, items and moves a mod names. eidos ships none of them.
//!
//! ```text
//! eidos/tables/mega.txt        <species>[.<form>] = form=<form> item=<item> | move=<move>
//! eidos/tables/z_moves.txt     type <type> = item=<item> zmove=<move> [power=<n>]
//!                              <species>[.<form>] = item=<item> move=<move> zmove=<move> [power=<n>]
//!                              status <move> = [effect=<0..8>] [stat=<1..7>] [stages=<1..3>]
//! eidos/tables/max_moves.txt   type <type> = move=<move>
//!                              guard = move=<move>
//!                              <species>[.<form>] = gmax=<form> type=<type> move=<move>
//! eidos/tables/tera.txt        <species>[.<form>] = type=<type>   (the file turns Tera on)
//! ```
//!
//! Every value is a number. A line kenon cannot read is kept as it is.
//!
//! A `status` line sets the Z-Power effect of a status move run as a
//! Z-Move (eidos has the later games' effects for the game's own moves):
//! 0 none, 1 `stat` rises `stages` (1 by default), 2 every battle stat
//! rises one stage, 3 critical-hit ratio +2, 4 lowered stats reset, 5 full
//! HP, 6 the replacement's HP restored, 7 centre of attention, 8 Curse
//! (full HP for a Ghost type, else Attack +1). Stat 1 Attack, 2 Defense,
//! 3 Sp. Atk, 4 Sp. Def, 5 Speed, 6 accuracy, 7 evasiveness.
//!
//! Items that change a Pokemon's gimmick values when used on it:
//!
//! ```text
//! eidos/tables/gimmick_items.txt   <item> = [tera=<type>] [dynamax=<1..10>] [gigantamax=on|off|switch] [ability=switch|hidden]
//! ```
//!
//! `dynamax` raises the Dynamax level by that much (10 at most).

use std::collections::BTreeMap;
use std::fs;

use serde::{Deserialize, Serialize};

use crate::project::Project;

/// The four tables, by the name the app passes.
pub const KINDS: [&str; 4] = ["mega", "z", "max", "tera"];

fn file_of(kind: &str) -> Result<&'static str, String> {
    Ok(match kind {
        "mega" => "eidos/tables/mega.txt",
        "z" => "eidos/tables/z_moves.txt",
        "max" => "eidos/tables/max_moves.txt",
        "tera" => "eidos/tables/tera.txt",
        _ => return Err(format!("{kind} is not a gimmick table")),
    })
}

/// What a line is about.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum By {
    #[default]
    Species,
    /// `type <type> = ...` (z_moves, max_moves).
    Type,
    /// `guard = ...` (max_moves: Max Guard).
    Guard,
    /// `status <move> = ...` (z_moves: a status move's Z-Power effect).
    Status,
}

/// The Z-Power effect that raises one stat, and the highest effect.
const Z_BOOST: u8 = 1;
const Z_LAST: u8 = 8;

/// One line of a gimmick table. None is a key the line does not give.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Row {
    pub by: By,
    /// The species of a species line.
    pub species: u16,
    /// The form of a species line; None is any form.
    pub form: Option<u8>,
    /// The type of a type line, or the `type=` key.
    #[serde(rename = "type")]
    pub ty: Option<u8>,
    /// mega: the form it becomes (`form=`).
    pub target: Option<u8>,
    pub item: Option<u16>,
    #[serde(rename = "move")]
    pub mv: Option<u16>,
    pub zmove: Option<u16>,
    pub power: Option<u16>,
    /// max: the Gigantamax form.
    pub gmax: Option<u8>,
    /// z status line: the Z-Power effect, the stat and its stages.
    pub effect: Option<u8>,
    pub stat: Option<u8>,
    pub stages: Option<u8>,
}

/// A table as the mod has it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Table {
    pub rows: Vec<Row>,
    /// The file is there (for tera.txt, Terastallization is on).
    pub on: bool,
    /// Lines kenon could not read, kept as they are.
    pub kept: Vec<String>,
}

fn number(s: &str, hi: u32) -> Option<u32> {
    let s = s.trim();
    let v = match s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        Some(h) => u32::from_str_radix(h, 16).ok()?,
        None => s.parse().ok()?,
    };
    (v <= hi).then_some(v)
}

/// Reads one line as eidos does (sdk/battle_gimmick.c parse_line and the
/// kind's own checks).
fn parse(kind: &str, line: &str) -> Option<Row> {
    let body = line.split('#').next()?.trim();
    let (head, rest) = body.split_once('=')?;
    let head = head.trim();
    let mut r = Row::default();
    let types = matches!(kind, "z" | "max");
    if kind == "max" && head == "guard" {
        r.by = By::Guard;
    } else if let Some(m) = head.strip_prefix("status ").filter(|_| kind == "z") {
        r.by = By::Status;
        r.mv = Some(number(m, 0xFFFF)? as u16);
    } else if let Some(t) = head.strip_prefix("type ").filter(|_| types) {
        r.by = By::Type;
        r.ty = Some(number(t, 255)? as u8);
    } else {
        let (s, f) = match head.split_once('.') {
            Some((s, f)) => (s, Some(number(f, 255)? as u8)),
            None => (head, None),
        };
        r.species = number(s, 0xFFFF)? as u16;
        if r.species == 0 {
            return None;
        }
        r.form = f;
    }
    for word in rest.split_whitespace() {
        let (k, v) = word.split_once('=')?;
        if r.by == By::Status {
            match k {
                "effect" => r.effect = Some(number(v, Z_LAST.into())? as u8),
                "stat" => r.stat = Some(number(v, 7)? as u8),
                "stages" => r.stages = Some(number(v, 3)? as u8),
                _ => return None,
            }
            continue;
        }
        match (kind, k) {
            ("mega", "form") => r.target = Some(number(v, 255)? as u8),
            ("mega" | "z", "item") => r.item = Some(number(v, 0xFFFF)? as u16),
            ("mega" | "z" | "max", "move") => r.mv = Some(number(v, 0xFFFF)? as u16),
            ("z", "zmove") => r.zmove = Some(number(v, 0xFFFF)? as u16),
            ("z", "power") => r.power = Some(number(v, 999)? as u16),
            ("max", "gmax") => r.gmax = Some(number(v, 255)? as u8),
            ("max" | "tera", "type") => r.ty = Some(number(v, 255)? as u8),
            _ => return None,
        }
    }
    check(kind, &r).ok()?;
    Some(r)
}

/// What eidos refuses in a line, in the app's words.
pub fn check(kind: &str, r: &Row) -> Result<(), String> {
    let species_line = r.by == By::Species;
    if species_line && r.species == 0 {
        return Err("pick a Pokémon".into());
    }
    if r.by == By::Status {
        if kind != "z" {
            return Err("a Z-Power effect line belongs to the Z-Moves".into());
        }
        if r.mv.unwrap_or(0) == 0 {
            return Err("pick the status move".into());
        }
        if r.effect.is_some_and(|e| e > Z_LAST) {
            return Err(format!("the Z-Power effect is 0 to {Z_LAST}"));
        }
        if r.effect == Some(Z_BOOST)
            && (!r.stat.is_some_and(|s| (1..=7).contains(&s))
                || r.stages.is_some_and(|s| !(1..=3).contains(&s)))
        {
            return Err("pick the stat that rises, by 1 to 3 stages".into());
        }
        return Ok(());
    }
    match kind {
        "mega" => {
            if !species_line {
                return Err("a Mega Evolution line names a Pokémon".into());
            }
            if r.target.unwrap_or(0) == 0 {
                return Err("pick the form it becomes".into());
            }
            if r.item.is_some() == r.mv.is_some() {
                return Err("pick a held item or a known move".into());
            }
            if r.item == Some(0) {
                return Err("pick the Mega Stone".into());
            }
            if r.mv == Some(0) {
                return Err("pick the move".into());
            }
        }
        "z" => {
            if r.by == By::Guard {
                return Err("a Z-Move line names a type or a Pokémon".into());
            }
            if r.item.unwrap_or(0) == 0 {
                return Err("pick the Z-Crystal".into());
            }
            if r.zmove.unwrap_or(0) == 0 {
                return Err("pick the Z-Move".into());
            }
            if species_line && r.mv.unwrap_or(0) == 0 {
                return Err("pick the move it turns into the Z-Move".into());
            }
            if !species_line && r.mv.is_some() {
                return Err("a type line takes no move".into());
            }
        }
        "max" => {
            if r.mv.unwrap_or(0) == 0 {
                return Err("pick the Max Move".into());
            }
            if species_line && (r.gmax.unwrap_or(0) == 0 || r.ty.is_none()) {
                return Err(
                    "pick the Gigantamax form and the type of the Max Move it replaces".into(),
                );
            }
            if !species_line && r.gmax.is_some() {
                return Err("a type or Max Guard line takes the move alone".into());
            }
        }
        "tera" => {
            if !species_line {
                return Err("a Tera line names a Pokémon".into());
            }
            if r.ty.is_none() {
                return Err("pick the Tera type".into());
            }
        }
        _ => return Err(format!("{kind} is not a gimmick table")),
    }
    Ok(())
}

fn format(kind: &str, r: &Row) -> String {
    let head = match r.by {
        By::Guard => "guard".to_string(),
        By::Status => {
            // stat and stages mean something only when a stat rises.
            let e = r.effect.unwrap_or(0);
            let mut s = format!("status {} = effect={e}", r.mv.unwrap_or(0));
            if e == Z_BOOST {
                s += &format!(
                    " stat={} stages={}",
                    r.stat.unwrap_or(0),
                    r.stages.unwrap_or(1)
                );
            }
            return s;
        }
        By::Type => format!("type {}", r.ty.unwrap_or(0)),
        By::Species => match r.form {
            Some(f) => format!("{}.{f}", r.species),
            None => r.species.to_string(),
        },
    };
    // The keys in the order the doc gives them.
    let ty = r.ty.filter(|_| r.by == By::Species);
    let keys: Vec<(&str, Option<u32>)> = match kind {
        "mega" => vec![
            ("form", r.target.map(u32::from)),
            ("item", r.item.map(u32::from)),
            ("move", r.mv.map(u32::from)),
        ],
        "z" => vec![
            ("item", r.item.map(u32::from)),
            ("move", r.mv.map(u32::from)),
            ("zmove", r.zmove.map(u32::from)),
            ("power", r.power.map(u32::from)),
        ],
        "max" => vec![
            ("gmax", r.gmax.map(u32::from)),
            ("type", ty.map(u32::from)),
            ("move", r.mv.map(u32::from)),
        ],
        _ => vec![("type", ty.map(u32::from))],
    };
    let words: Vec<String> = keys
        .into_iter()
        .filter_map(|(k, v)| v.map(|v| format!("{k}={v}")))
        .collect();
    format!("{head} = {}", words.join(" "))
}

fn header(kind: &str) -> &'static str {
    match kind {
        "mega" => "<species>[.<form>] = form=<form> item=<item> | move=<move>",
        "z" => "type <type> = item=<item> zmove=<move> [power=<n>], <species>[.<form>] = item=<item> move=<move> zmove=<move> [power=<n>], status <move> = effect=<0..8> [stat=<1..7>] [stages=<1..3>]",
        "max" => "type <type> = move=<move>, guard = move=<move>, <species>[.<form>] = gmax=<form> type=<type> move=<move>",
        _ => "<species>[.<form>] = type=<type>",
    }
}

/// One table of the mod.
pub fn read(project: &Project, kind: &str) -> Result<Table, String> {
    let path = project.data.join(file_of(kind)?);
    let Ok(text) = fs::read_to_string(&path) else {
        return Ok(Table::default());
    };
    let mut t = Table {
        on: true,
        ..Table::default()
    };
    for line in text.lines() {
        let body = line.split('#').next().unwrap_or("").trim();
        if body.is_empty() {
            continue;
        }
        match parse(kind, line) {
            Some(r) => t.rows.push(r),
            None => t.kept.push(line.to_string()),
        }
    }
    Ok(t)
}

/// Writes one table. `on` keeps an empty tera.txt (Tera with no lines);
/// any other table with no lines is removed.
pub fn write(project: &Project, kind: &str, table: &Table) -> Result<(), String> {
    let path = project.data.join(file_of(kind)?);
    for (i, r) in table.rows.iter().enumerate() {
        check(kind, r).map_err(|e| format!("line {}: {e}", i + 1))?;
    }
    if table.rows.is_empty() && table.kept.is_empty() && !(kind == "tera" && table.on) {
        if path.is_file() {
            fs::remove_file(&path).map_err(|e| e.to_string())?;
        }
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let mut text = format!(
        "# Written by kenon: {} (eidos docs/battle-gimmicks.md).\n",
        header(kind)
    );
    for r in &table.rows {
        text.push_str(&format(kind, r));
        text.push('\n');
    }
    for line in &table.kept {
        text.push_str(line);
        text.push('\n');
    }
    eidos_mod::manifest::write_atomic(&path, text.as_bytes()).map_err(|e| e.to_string())
}

/// Puts a line of eidos's own in a table, in the place of one that says what
/// happens in the same case.
pub fn put(project: &Project, kind: &str, line: &str) -> Result<(), String> {
    let new = parse(kind, line).ok_or_else(|| format!("\"{line}\" is not a line of this table"))?;
    let mut table = read(project, kind)?;
    let case = |r: &Row| {
        let ty = (r.by == By::Type || r.gmax.is_some()).then_some(r.ty);
        let base = (r.zmove.is_some()).then_some(r.mv);
        (r.by, r.species, r.form, ty, r.item, base)
    };
    table.rows.retain(|r| case(r) != case(&new));
    table.rows.push(new);
    write(project, kind, &table)
}

/// Turns Terastallization on: the table is there, with or without lines.
pub fn tera_on(project: &Project) -> Result<(), String> {
    let mut table = read(project, "tera")?;
    if table.on {
        return Ok(());
    }
    table.on = true;
    write(project, "tera", &table)
}

/// The ability an item gives: the other of the two, or the hidden one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Other {
    Switch,
    Hidden,
}

/// Gigantamax on an item: on, off or switched.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Gmax {
    On,
    Off,
    Switch,
}

/// What an item does to a Pokemon's gimmick values when used on it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ItemEffect {
    /// Sets the Tera type.
    pub tera: Option<u8>,
    /// Raises the Dynamax level by this much (1 to 10).
    pub dynamax: Option<u8>,
    pub gigantamax: Option<Gmax>,
    /// Gives it its other ability, or its hidden one (eidos 0.3.2).
    #[serde(default)]
    pub ability: Option<Other>,
}

impl ItemEffect {
    pub fn is_empty(&self) -> bool {
        *self == ItemEffect::default()
    }
}

const ITEM_TABLE: &str = "gimmick_items";
const ITEM_HEADER: &str =
    "<item> = [tera=<type>] [dynamax=<1..10>] [gigantamax=on|off|switch] [ability=switch|hidden]";

pub(crate) fn parse_item(rest: &str) -> ItemEffect {
    let mut e = ItemEffect::default();
    for word in rest.split('#').next().unwrap_or("").split_whitespace() {
        let Some((k, v)) = word.split_once('=') else {
            continue;
        };
        match k {
            "tera" => e.tera = number(v, 255).map(|v| v as u8),
            "dynamax" => e.dynamax = number(v, 10).filter(|&v| v > 0).map(|v| v as u8),
            "gigantamax" => {
                e.gigantamax = match v {
                    "on" => Some(Gmax::On),
                    "off" => Some(Gmax::Off),
                    "switch" => Some(Gmax::Switch),
                    _ => None,
                }
            }
            "ability" => {
                e.ability = match v {
                    "switch" => Some(Other::Switch),
                    "hidden" => Some(Other::Hidden),
                    _ => None,
                }
            }
            _ => {}
        }
    }
    e
}

fn format_item(e: &ItemEffect) -> String {
    let mut out = Vec::new();
    if let Some(t) = e.tera {
        out.push(format!("tera={t}"));
    }
    if let Some(d) = e.dynamax {
        out.push(format!("dynamax={d}"));
    }
    if let Some(g) = e.gigantamax {
        out.push(
            match g {
                Gmax::On => "gigantamax=on",
                Gmax::Off => "gigantamax=off",
                Gmax::Switch => "gigantamax=switch",
            }
            .into(),
        );
    }
    if let Some(a) = e.ability {
        let word = match a {
            Other::Switch => "ability=switch",
            Other::Hidden => "ability=hidden",
        };
        out.push(word.into());
    }
    out.join(" ")
}

pub fn item_effect(project: &Project, item: usize) -> ItemEffect {
    project
        .table_lines(ITEM_TABLE)
        .get(&item)
        .map(|l| parse_item(l))
        .unwrap_or_default()
}

pub fn set_item_effect(project: &Project, item: usize, effect: &ItemEffect) -> Result<(), String> {
    if effect.dynamax.is_some_and(|d| !(1..=10).contains(&d)) {
        return Err("the Dynamax level rises by 1 to 10".into());
    }
    let mut rows = project.table_lines(ITEM_TABLE);
    rows.remove(&item);
    if !effect.is_empty() {
        rows.insert(item, format_item(effect));
    }
    project
        .write_table_lines(ITEM_TABLE, &rows, ITEM_HEADER)
        .map_err(|e| e.to_string())
}

/// The item record's field use byte, and its value "use on a Pokemon" (the
/// Bag's Use opens the party list, where eidos applies the effect).
const FIELD_USE_BYTE: usize = 10;
const FIELD_USE_ON_MON: u8 = 1;

/// Sets an item's gimmick effect. An item with an effect is made usable on
/// a party Pokemon in its record; clearing the effect leaves the record.
pub fn set_item(
    bridge: &crate::bridge::Bridge,
    item: usize,
    effect: &ItemEffect,
) -> Result<(), String> {
    let project = bridge.project().ok_or("no project is open")?;
    set_item_effect(project, item, effect)?;
    if effect.is_empty() {
        return Ok(());
    }
    let arc = crate::tables::table("items")
        .map_err(|e| e.to_string())?
        .archive;
    let at = crate::bridge::Member { arc, index: item };
    let mut rec = bridge.member(at).map_err(|e| e.to_string())?;
    if rec.len() > FIELD_USE_BYTE && rec[FIELD_USE_BYTE] != FIELD_USE_ON_MON {
        rec[FIELD_USE_BYTE] = FIELD_USE_ON_MON;
        crate::catalog::write_member(bridge, at, &rec).map_err(|e| e.to_string())?;
        bridge.invalidate();
    }
    Ok(())
}

/// After an added species, item or move is removed: lines that named it go,
/// later ids move down one. Answers whether a file changed.
pub fn removed(project: &Project, table: &str, id: usize) -> Result<bool, String> {
    let kept = |v: u16| (usize::from(v) != id).then_some(v);
    let mut changed = false;
    for kind in KINDS {
        let mut t = read(project, kind)?;
        if !t.on {
            continue;
        }
        let before = t.rows.clone();
        t.rows = t
            .rows
            .into_iter()
            .filter_map(|mut r| {
                match table {
                    "species" if r.by == By::Species => r.species = kept(r.species)?,
                    "items" => {
                        if let Some(i) = r.item {
                            r.item = Some(kept(i)?);
                        }
                    }
                    "moves" => {
                        for m in [&mut r.mv, &mut r.zmove] {
                            if let Some(v) = *m {
                                *m = Some(kept(v)?);
                            }
                        }
                    }
                    _ => {}
                }
                Some(r)
            })
            .collect();
        if t.rows != before {
            write(project, kind, &t)?;
            changed = true;
        }
    }
    if table == "items" {
        let rows = project.table_lines(ITEM_TABLE);
        if rows.contains_key(&id) {
            let left: BTreeMap<usize, String> =
                rows.into_iter().filter(|(i, _)| *i != id).collect();
            project
                .write_table_lines(ITEM_TABLE, &left, ITEM_HEADER)
                .map_err(|e| e.to_string())?;
            changed = true;
        }
    }
    Ok(changed)
}

/// After form `form` of `species` is removed: lines of that form, or that
/// turn the species into it, go; its later forms move down one.
pub fn form_removed(project: &Project, species: usize, form: usize) -> Result<bool, String> {
    let kept = |f: u8| -> Option<u8> {
        match usize::from(f).cmp(&form) {
            std::cmp::Ordering::Equal => None,
            std::cmp::Ordering::Greater => Some(f - 1),
            std::cmp::Ordering::Less => Some(f),
        }
    };
    let mut changed = false;
    for kind in KINDS {
        let mut t = read(project, kind)?;
        if !t.on {
            continue;
        }
        let before = t.rows.clone();
        t.rows = t
            .rows
            .into_iter()
            .filter_map(|mut r| {
                if r.by == By::Species && usize::from(r.species) == species {
                    for f in [&mut r.form, &mut r.target, &mut r.gmax] {
                        if let Some(v) = *f {
                            *f = Some(kept(v)?);
                        }
                    }
                }
                Some(r)
            })
            .collect();
        if t.rows != before {
            write(project, kind, &t)?;
            changed = true;
        }
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_read_as_eidos_reads_them() {
        let m = parse("mega", "6 = form=2 item=660").unwrap();
        assert_eq!(
            (m.species, m.form, m.target, m.item),
            (6, None, Some(2), Some(660))
        );
        assert_eq!(format("mega", &m), "6 = form=2 item=660");
        // One of item or move, and the form.
        assert!(parse("mega", "6 = form=2").is_none());
        assert!(parse("mega", "6 = form=2 item=1 move=2").is_none());
        assert!(parse("mega", "6 = item=1").is_none());

        let z = parse("z", "type 0x0a = item=776 zmove=640 power=180").unwrap();
        assert_eq!((z.by, z.ty, z.power), (By::Type, Some(10), Some(180)));
        assert_eq!(format("z", &z), "type 10 = item=776 zmove=640 power=180");
        assert!(parse("z", "type 10 = item=776 move=1 zmove=640").is_none());
        let zs = parse("z", "25.0 = item=800 move=85 zmove=658").unwrap();
        assert_eq!(zs.form, Some(0));
        assert_eq!(format("z", &zs), "25.0 = item=800 move=85 zmove=658");

        let st = parse("z", "status 14 = effect=4").unwrap();
        assert_eq!((st.by, st.mv, st.effect), (By::Status, Some(14), Some(4)));
        assert_eq!(format("z", &st), "status 14 = effect=4");
        let up = parse("z", "status 150 = effect=1 stat=1 stages=3").unwrap();
        assert_eq!((up.stat, up.stages), (Some(1), Some(3)));
        assert_eq!(format("z", &up), "status 150 = effect=1 stat=1 stages=3");
        // stages default to 1, as eidos reads them.
        let one = parse("z", "status 150 = effect=1 stat=5").unwrap();
        assert_eq!(format("z", &one), "status 150 = effect=1 stat=5 stages=1");
        // No effect key is effect 0.
        assert_eq!(
            format("z", &parse("z", "status 150 =").unwrap()),
            "status 150 = effect=0"
        );
        assert!(parse("z", "status 150 = effect=1").is_none());
        assert!(parse("z", "status 150 = effect=9").is_none());
        assert!(parse("z", "status 0 = effect=2").is_none());
        assert!(parse("z", "status 150 = effect=2 item=1").is_none());
        assert!(parse("max", "status 150 = effect=2").is_none());

        let g = parse("max", "guard = move=743").unwrap();
        assert_eq!(g.by, By::Guard);
        let gm = parse("max", "6 = gmax=3 type=9 move=783").unwrap();
        assert_eq!(format("max", &gm), "6 = gmax=3 type=9 move=783");
        assert!(parse("max", "type 9 = move=757 gmax=1").is_none());

        let t = parse("tera", "1017.1 = type=10").unwrap();
        assert_eq!((t.species, t.form, t.ty), (1017, Some(1), Some(10)));
        assert!(parse("tera", "type 3 = type=1").is_none());
    }

    #[test]
    fn tables_round_trip_and_keep_what_they_cannot_read() {
        let dir = tempfile::tempdir().unwrap();
        let project = Project::create(&dir.path().join("m"), "T", None).unwrap();
        assert!(!read(&project, "tera").unwrap().on);
        // An empty tera.txt is Tera on.
        let on = Table {
            on: true,
            ..Table::default()
        };
        write(&project, "tera", &on).unwrap();
        assert!(read(&project, "tera").unwrap().on);
        write(&project, "tera", &Table::default()).unwrap();
        assert!(!project.data.join("eidos/tables/tera.txt").exists());

        let path = project.data.join("eidos/tables/mega.txt");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "6 = form=2 item=660\n# a note\n6 = form=3 wing=1\n").unwrap();
        let mut t = read(&project, "mega").unwrap();
        assert_eq!(t.rows.len(), 1);
        assert_eq!(t.kept, vec!["6 = form=3 wing=1".to_string()]);
        t.rows.push(Row {
            species: 384,
            target: Some(1),
            mv: Some(620),
            ..Row::default()
        });
        write(&project, "mega", &t).unwrap();
        let again = read(&project, "mega").unwrap();
        assert_eq!(again.rows, t.rows);
        assert_eq!(again.kept, t.kept);
        // A line eidos would refuse is refused here.
        let bad = Table {
            rows: vec![Row {
                species: 6,
                ..Row::default()
            }],
            on: true,
            kept: vec![],
        };
        assert!(write(&project, "mega", &bad).is_err());
    }

    #[test]
    fn items_and_removals() {
        let dir = tempfile::tempdir().unwrap();
        let project = Project::create(&dir.path().join("m"), "T", None).unwrap();
        let shard = ItemEffect {
            tera: Some(10),
            ..ItemEffect::default()
        };
        let soup = ItemEffect {
            dynamax: Some(1),
            gigantamax: Some(Gmax::Switch),
            ..ItemEffect::default()
        };
        set_item_effect(&project, 700, &shard).unwrap();
        set_item_effect(&project, 702, &soup).unwrap();
        assert_eq!(item_effect(&project, 702), soup);
        assert!(set_item_effect(
            &project,
            703,
            &ItemEffect {
                dynamax: Some(11),
                ..ItemEffect::default()
            }
        )
        .is_err());

        let mega = Table {
            rows: vec![
                Row {
                    species: 6,
                    target: Some(2),
                    item: Some(701),
                    ..Row::default()
                },
                Row {
                    species: 6,
                    target: Some(3),
                    item: Some(702),
                    ..Row::default()
                },
            ],
            on: true,
            kept: vec![],
        };
        write(&project, "mega", &mega).unwrap();
        assert!(removed(&project, "items", 701).unwrap());
        let t = read(&project, "mega").unwrap();
        assert_eq!(t.rows.len(), 1);
        // The ones after it keep their numbers.
        assert_eq!(t.rows[0].item, Some(702));
        assert_eq!(item_effect(&project, 700), shard);
        assert!(item_effect(&project, 701).is_empty());
        assert_eq!(item_effect(&project, 702), soup);
    }
}
