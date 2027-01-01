//! Cries: which wave archive (WAVARC slot) a species or form plays, in
//! `eidos/tables/cries.txt` (eidos docs/game-tables.md):
//!
//! ```text
//! <species>[.<form>] = <WAVARC slot>
//! ```
//!
//! Slots 1..649 are the game's species' cries (slot n is species n), 650 is
//! Shaymin's Sky Forme, and 651 and up are sound effects, then the wave
//! archives a mod appends. A line can also give a wave archive's name. No line: a game species and its forms play their
//! own, a new species plays no cry (0 here), and a new species' form plays
//! its species' line, else none (eidos sdk/cries.c). The volume stays in a/1/9/4 at the slot.

use std::collections::BTreeMap;
use std::fmt;

use serde::Serialize;

use crate::bridge::Bridge;
use crate::project::Project;
use crate::sdat::Kind;
use crate::sound_files;

const FILE: &str = "eidos/tables/cries.txt";
const LAST_GAME: usize = 649;

/// A species, or one of its forms (1 and up).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct Key {
    pub species: usize,
    pub form: usize,
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.form == 0 {
            write!(f, "{}", self.species)
        } else {
            write!(f, "{}.{}", self.species, self.form)
        }
    }
}

fn parse_key(k: &str) -> Option<Key> {
    let k = k.trim();
    let (s, f) = k.split_once('.').unwrap_or((k, "0"));
    Some(Key {
        species: s.trim().parse().ok()?,
        form: f.trim().parse().ok()?,
    })
}

/// The mod's lines as they are written: a slot, or a wave archive's name.
fn rows(project: &Project) -> BTreeMap<Key, String> {
    let text = std::fs::read_to_string(project.data.join(FILE)).unwrap_or_default();
    let lines = text.lines().filter_map(|l| {
        let (k, v) = l.split('#').next()?.split_once('=')?;
        Some((parse_key(k)?, v.trim().to_owned()))
    });
    lines.collect()
}

/// The mod's lines with a slot.
pub fn all(project: &Project) -> BTreeMap<Key, u32> {
    let rows = rows(project).into_iter();
    rows.filter_map(|(k, v)| Some((k, v.parse().ok()?)))
        .collect()
}

/// The mod's lines, with the slots of the wave archives they name, and the
/// names the sound archive does not have.
pub(crate) fn found(bridge: &Bridge, project: &Project) -> (BTreeMap<Key, u32>, Vec<String>) {
    let sdat = bridge.sdat();
    let (mut found, mut missing) = (BTreeMap::new(), Vec::new());
    for (key, wave) in rows(project) {
        let named = || {
            sdat.as_ref()?
                .find(Kind::WaveArc, &sound_files::plain(&wave))
        };
        match wave.parse().ok().or_else(named) {
            Some(slot) => {
                found.insert(key, slot);
            }
            None => missing.push(wave),
        }
    }
    (found, missing)
}

fn write(project: &Project, rows: &BTreeMap<Key, String>) -> Result<(), String> {
    let path = project.data.join(FILE);
    if rows.is_empty() {
        if path.is_file() {
            std::fs::remove_file(&path).map_err(|e| e.to_string())?;
        }
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let mut text = String::from("# Written by kenon: <species>[.<form>] = <wave archive slot>.\n");
    for (k, v) in rows {
        text.push_str(&format!("{k} = {v}\n"));
    }
    eidos_mod::manifest::write_atomic(&path, text.as_bytes()).map_err(|e| e.to_string())
}

/// The slot a key plays with no line of its own.
pub fn default_for(project: &Project, key: Key) -> u32 {
    if key.species <= LAST_GAME {
        // The game's own: its form cries are its species' (Shaymin Sky aside).
        return if key.species == 492 && key.form == 1 {
            650
        } else {
            key.species as u32
        };
    }
    if key.form > 0 {
        return current(
            project,
            Key {
                species: key.species,
                form: 0,
            },
        );
    }
    0
}

/// The slot a key plays in this mod.
pub fn current(project: &Project, key: Key) -> u32 {
    all(project)
        .get(&key)
        .copied()
        .unwrap_or_else(|| default_for(project, key))
}

/// The slot a key plays, a cry the mod gives by name included.
pub fn playing(bridge: &Bridge, project: &Project, key: Key) -> u32 {
    let (found, _) = found(bridge, project);
    let base = Key { form: 0, ..key };
    found
        .get(&key)
        .or_else(|| found.get(&base).filter(|_| key.species > LAST_GAME))
        .copied()
        .unwrap_or_else(|| default_for(project, key))
}

/// Sets many keys' cries at once to what [`crate::sound_add::add_cries`]
/// gave: a slot or a wave archive's name.
pub fn set_all(project: &Project, cries: &[(Key, String)]) -> Result<(), String> {
    let mut rows = rows(project);
    rows.extend(cries.iter().cloned());
    write(project, &rows)
}

/// After the mod's name changed: the cries of its own it names by it.
pub fn renamed(project: &Project, old: &str, new: &str) -> Result<(), String> {
    let (old, new) = (sound_files::key(old), sound_files::key(new));
    let mut rows = rows(project);
    let mut changed = false;
    for v in rows.values_mut() {
        if let Some(name) = v.strip_prefix(&format!("{old}:")) {
            *v = format!("{new}:{name}");
            changed = true;
        }
    }
    if old == new || !changed {
        return Ok(());
    }
    write(project, &rows)
}

/// Sets a key's cry; None, or its default, drops the line.
pub fn set(project: &Project, key: Key, slot: Option<u32>) -> Result<(), String> {
    if slot == Some(0) {
        return Err("slot 0 is not a cry".into());
    }
    let mut rows = rows(project);
    rows.remove(&key);
    if let Some(s) = slot.filter(|&s| s != default_for(project, key)) {
        rows.insert(key, s.to_string());
    }
    write(project, &rows)
}

/// After a species is removed: its lines go, later species move down one.
pub fn remove_species(project: &Project, id: usize) -> Result<(), String> {
    let rows = rows(project)
        .into_iter()
        .filter(|(k, _)| k.species != id)
        .collect();
    write(project, &rows)
}

/// After form `form` of `species` is removed: its line goes, its later
/// forms move down one.
pub fn remove_form(project: &Project, species: usize, form: usize) -> Result<(), String> {
    let rows = rows(project)
        .into_iter()
        .filter(|(k, _)| !(k.species == species && k.form == form))
        .map(|(mut k, v)| {
            if k.species == species && k.form > form {
                k.form -= 1;
            }
            (k, v)
        })
        .collect();
    write(project, &rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys() {
        assert_eq!(
            parse_key("715"),
            Some(Key {
                species: 715,
                form: 0
            })
        );
        assert_eq!(
            parse_key(" 715.2 "),
            Some(Key {
                species: 715,
                form: 2
            })
        );
        assert_eq!(
            Key {
                species: 715,
                form: 2
            }
            .to_string(),
            "715.2"
        );
        assert!(parse_key("x").is_none());
    }
}
