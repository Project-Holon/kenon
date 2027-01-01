//! Abilities past 254, which a Pokemon's stats record has no room for (eidos
//! `eidos/tables/species_abilities.txt`, 0.3.2):
//!
//! ```text
//! <species>[.<form>] = <first> <second> <hidden>
//! ```
//!
//! A line replaces all three of the record's. kenon writes one only for a
//! Pokemon with an ability past 254; the record then holds 0 for that one.

use std::collections::BTreeMap;

use crate::bridge::{Bridge, Error, Member};
use crate::project::Project;

const TABLE: &str = "species_abilities";
/// The record's fields, in the line's order.
pub const FIELDS: [&str; 3] = ["ability1", "ability2", "hiddenAbility"];
/// The highest ability a stats record holds (255 is no ability's number).
pub const RECORD_LAST: usize = 254;
/// The highest ability number.
pub const LAST: usize = 65534;

/// A Pokemon and its form (0: the Pokemon itself).
type Key = (usize, usize);

fn parse(line: &str) -> Option<(Key, [usize; 3])> {
    let (key, rest) = line.split('#').next()?.split_once('=')?;
    let key = match key.trim().split_once('.') {
        Some((s, f)) => (s.parse().ok()?, f.parse().ok()?),
        None => (key.trim().parse().ok()?, 0),
    };
    let v: Vec<usize> = rest
        .split_whitespace()
        .map_while(|w| w.parse().ok())
        .collect();
    Some((key, v.try_into().ok()?))
}

/// The mod's lines.
pub fn all(project: &Project) -> BTreeMap<Key, [usize; 3]> {
    std::fs::read_to_string(project.table_path(TABLE))
        .unwrap_or_default()
        .lines()
        .filter_map(parse)
        .collect()
}

fn write(project: &Project, rows: &BTreeMap<Key, [usize; 3]>) -> Result<(), Error> {
    let io = |e: std::io::Error| Error::Missing(e.to_string());
    let path = project.table_path(TABLE);
    if rows.is_empty() {
        return match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(io(e)),
            _ => Ok(()),
        };
    }
    let mut text = String::from(
        "# <species>[.<form>] = <ability> <second ability> <hidden ability>, 0 for none (written by kenon).\n",
    );
    for ((s, f), [a, b, c]) in rows {
        let key = if *f == 0 {
            s.to_string()
        } else {
            format!("{s}.{f}")
        };
        text.push_str(&format!("{key} = {a} {b} {c}\n"));
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(io)?;
    }
    eidos_mod::manifest::write_atomic(&path, text.as_bytes()).map_err(io)
}

/// The Pokemon and form a stats record is of.
fn key_of(bridge: &Bridge, slot: usize) -> Option<Key> {
    use crate::species_add::{FIRST_NEW, LAST_GAME};
    if slot <= LAST_GAME {
        return Some((slot, 0));
    }
    if slot >= FIRST_NEW {
        // Its base species, and for a form its place in that one's run.
        let word = |b: &[u8], at: usize| {
            b.get(at..at + 2)
                .map(|x| usize::from(u16::from_le_bytes([x[0], x[1]])))
        };
        // (the forms of the game's own Pokemon have no such file)
        let Some(base) = bridge
            .member(Member {
                arc: 20,
                index: slot,
            })
            .ok()
            .and_then(|b| word(&b, 0))
        else {
            return crate::species_add::layout(bridge).form_at(slot);
        };
        if base == slot {
            return Some((slot, 0));
        }
        let rec = bridge
            .member(Member {
                arc: 16,
                index: base,
            })
            .ok()?;
        return Some((base, (slot + 1).checked_sub(word(&rec, 28)?)?));
    }
    // A form of the game with a record of its own.
    (1..=LAST_GAME).find_map(|s| {
        let r = bridge
            .game_member(Member { arc: 16, index: s })
            .ok()
            .filter(|r| r.len() >= 33)?;
        let first = usize::from(u16::from_le_bytes([r[28], r[29]]));
        let forms = usize::from(r[32]).saturating_sub(1);
        (first > 0 && (first..first + forms).contains(&slot)).then(|| (s, slot - first + 1))
    })
}

/// The abilities a line gives the Pokemon of a stats record.
pub fn of(bridge: &Bridge, slot: usize) -> Option<[usize; 3]> {
    let rows = all(bridge.project()?);
    if rows.is_empty() {
        return None;
    }
    rows.get(&key_of(bridge, slot)?).copied()
}

/// Sets a record's three abilities. Returns what the record itself holds.
pub fn set(bridge: &Bridge, slot: usize, v: [usize; 3]) -> Result<[usize; 3], Error> {
    let project = bridge
        .project()
        .ok_or_else(|| Error::BadPath("no project is open".into()))?;
    let mut rows = all(project);
    let high = v.iter().any(|&a| a > RECORD_LAST);
    if high || !rows.is_empty() {
        let key = key_of(bridge, slot)
            .ok_or_else(|| Error::BadPath(format!("no Pokemon has the record {slot}")))?;
        if high && v[0] == 0 {
            return Err(Error::BadPath(
                "a Pokemon's first ability cannot be none".into(),
            ));
        }
        let old = rows.remove(&key);
        if high {
            rows.insert(key, v);
        }
        if old != rows.get(&key).copied() {
            write(project, &rows)?;
        }
    }
    Ok(v.map(|a| if a > RECORD_LAST { 0 } else { a }))
}

/// After an added ability is removed: the lines that name it have none
/// there; a first ability gone is the second's place.
pub fn removed(project: &Project, id: usize) -> Result<(), Error> {
    let old = all(project);
    let mut rows = old.clone();
    for v in rows.values_mut() {
        for a in v.iter_mut().filter(|a| **a == id) {
            *a = 0;
        }
        if v[0] == 0 {
            v[0] = if v[1] > 0 { v[1] } else { v[2] };
        }
    }
    // Without an ability past 254 the record says it all.
    rows.retain(|_, v| v[0] > 0 && v.iter().any(|&a| a > RECORD_LAST));
    if rows == old {
        return Ok(());
    }
    write(project, &rows)
}

/// After a species (form 0) or a form of it is removed: its lines go, and a
/// species' later forms move down one.
pub fn species_removed(project: &Project, species: usize, form: usize) -> Result<(), Error> {
    let old = all(project);
    let rows: BTreeMap<Key, [usize; 3]> = old
        .iter()
        .filter(|(&(s, f), _)| s != species || (form > 0 && f != form))
        .map(|(&(s, f), &v)| {
            let down = usize::from(s == species && form > 0 && f > form);
            ((s, f - down), v)
        })
        .collect();
    if rows == old {
        return Ok(());
    }
    write(project, &rows)
}
