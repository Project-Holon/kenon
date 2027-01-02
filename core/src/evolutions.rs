//! Evolutions the game's own seven rows have no place or no way for (eidos
//! `eidos/tables/evolutions.txt`, 0.3.2):
//!
//! ```text
//! <species>[.<form>] = <target>[.<form>] <trigger> [condition ...]
//! 133 = 700 level happiness=220 knows_type=fairy
//! ```
//!
//! A species may have several lines; eidos tries them in order, before the
//! game's rows.

use crate::{bridge::Bridge, project::Project, type_pictures::GAME_TYPE_WORDS};

const TABLE: &str = "evolutions";

/// The file's lines, as (species, form), (target, form), and the rest.
pub type Id = (usize, Option<usize>);

const HEADER: &str = "# <species> = <species it becomes> level|level=<n>|trade|item=<id> [condition ...] (written by kenon).";

fn word((s, f): Id) -> String {
    f.map_or(s.to_string(), |f| format!("{s}.{f}"))
}

fn id(word: &str) -> Option<Id> {
    match word.split_once('.') {
        Some((s, f)) => Some((s.parse().ok()?, Some(f.parse().ok()?))),
        None => Some((word.parse().ok()?, None)),
    }
}

/// A word that names one of the game's types, by its number in the file and
/// by its name here: eidos 0.3.2 reads the names of added types only.
fn type_word(w: &str, in_file: bool) -> String {
    let named = |(key, v): (&str, &str)| {
        if !matches!(key, "knows_type" | "party_type") {
            return None;
        }
        let v = match in_file {
            true => GAME_TYPE_WORDS.iter().position(|t| *t == v)?.to_string(),
            false => GAME_TYPE_WORDS.get(v.parse::<usize>().ok()?)?.to_string(),
        };
        Some(format!("{key}={v}"))
    };
    w.split_once('=')
        .and_then(named)
        .unwrap_or_else(|| w.to_string())
}

fn parse(line: &str) -> Option<(Id, Id, String)> {
    let (from, rest) = line.split('#').next()?.split_once('=')?;
    let mut words = rest.split_whitespace();
    Some((
        id(from.trim())?,
        id(words.next()?)?,
        words
            .map(|w| type_word(w, false))
            .collect::<Vec<_>>()
            .join(" "),
    ))
}

fn text(project: &Project) -> String {
    std::fs::read_to_string(project.table_path(TABLE)).unwrap_or_default()
}

/// The mod's lines: species, target, and when it happens.
pub fn all(project: &Project) -> Vec<(Id, Id, String)> {
    text(project).lines().filter_map(parse).collect()
}

/// What evolves into a species, by the game's rows or the mod's lines: the
/// first one, or None.
pub fn before(bridge: &Bridge, species: usize) -> Option<usize> {
    let count = bridge.member_count(crate::romtables::EVOLUTIONS).ok()?;
    let by_row = |&from: &usize| {
        from != species
            && crate::romtables::evolves_to(bridge, from)
                .iter()
                .any(|&to| usize::from(to) == species)
    };
    (1..count).find(by_row).or_else(|| {
        all(bridge.project()?)
            .into_iter()
            .find(|((from, _), (to, _), _)| *to == species && *from != species)
            .map(|((from, _), ..)| from)
    })
}

fn write(project: &Project, lines: &[String]) -> Result<(), String> {
    let path = project.table_path(TABLE);
    // A line kenon does not know (`585.1 = none`) stays as it is.
    let says = |l: &String| !l.split('#').next().unwrap_or("").trim().is_empty();
    if !lines.iter().any(says) {
        return match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        };
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let lines: Vec<String> = lines
        .iter()
        .map(|l| {
            let words: Vec<String> = l.split(' ').map(|w| type_word(w, true)).collect();
            words.join(" ")
        })
        .collect();
    eidos_mod::manifest::write_atomic(&path, (lines.join("\n") + "\n").as_bytes())
        .map_err(|e| e.to_string())
}

/// Sets when `from` evolves into `to`, each a species or one form of it; None
/// removes it. Other lines stay. A new line goes after the others: eidos
/// takes the first that holds.
pub fn set(project: &Project, from: Id, to: Id, when: Option<&str>) -> Result<(), String> {
    let mut lines: Vec<String> = text(project).lines().map(str::to_string).collect();
    if lines.is_empty() {
        lines.push(HEADER.into());
    }
    let line = when.map(|w| format!("{} = {} {w}", word(from), word(to)));
    let at = lines
        .iter()
        .position(|l| parse(l).is_some_and(|(f, t, _)| f == from && t == to));
    match (at, line) {
        (Some(i), Some(l)) => lines[i] = l,
        (Some(i), None) => {
            lines.remove(i);
        }
        (None, Some(l)) => lines.push(l),
        (None, None) => {}
    }
    write(project, &lines)
}

/// The ways eidos knows, without their values (its docs/game-tables.md).
const WAYS: [&str; 3] = ["level", "trade", "item"];
const CONDITIONS: [&str; 16] = [
    "happiness",
    "knows",
    "knows_type",
    "hold",
    "day",
    "night",
    "hour",
    "male",
    "female",
    "rain",
    "party",
    "party_type",
    "nature",
    "zone",
    "chance",
    "if",
];

/// Puts `ways` in the place of every line of `from`, in their order.
pub fn replace(project: &Project, from: Id, ways: &[(Id, String)]) -> Result<(), String> {
    for (_, when) in ways {
        let mut words = when
            .split_whitespace()
            .map(|w| w.split('=').next().unwrap_or(w));
        let fits = !when.contains(['\n', '\r', '#'])
            && words.next().is_some_and(|w| WAYS.contains(&w))
            && words.all(|w| CONDITIONS.contains(&w));
        if !fits {
            return Err(format!("\"{when}\" is not a way to evolve"));
        }
    }
    let lines: Vec<String> = text(project)
        .lines()
        .filter(|l| parse(l).is_none_or(|(f, _, _)| f != from))
        .map(str::to_string)
        .collect();
    write(project, &lines)?;
    for (to, when) in ways {
        add(project, from, *to, when)?;
    }
    Ok(())
}

fn add(project: &Project, from: Id, to: Id, when: &str) -> Result<(), String> {
    let mut lines: Vec<String> = text(project).lines().map(str::to_string).collect();
    if lines.is_empty() {
        lines.push(HEADER.into());
    }
    lines.push(format!("{} = {} {when}", word(from), word(to)));
    write(project, &lines)
}

/// After an added entry of `table` is removed: the lines that name it go.
pub fn removed(project: &Project, table: &str, id: usize) -> Result<bool, String> {
    let words: &[&str] = match table {
        "species" => &["party", "trade"],
        "moves" => &["knows"],
        "items" => &["item", "hold"],
        _ => return Ok(false),
    };
    let names = |l: &str| {
        parse(l).is_some_and(|((from, _), (to, _), when)| {
            (table == "species" && (from == id || to == id))
                || when
                    .split_whitespace()
                    .filter_map(|w| w.split_once('='))
                    .any(|(k, v)| words.contains(&k) && v.parse() == Ok(id))
        })
    };
    let old = text(project);
    if !old.lines().any(names) {
        return Ok(false);
    }
    let left: Vec<String> = old
        .lines()
        .filter(|l| !names(l))
        .map(str::to_string)
        .collect();
    write(project, &left)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ways_of_one_pokemon_in_their_order() {
        let dir = tempfile::tempdir().unwrap();
        let p = Project::create(&dir.path().join("mod"), "Test", None).unwrap();
        set(&p, (1, None), (2, None), Some("level=5")).unwrap();
        let ways = [
            (
                (765, None),
                "level happiness=160 knows_type=fairy".to_string(),
            ),
            ((196, Some(1)), "item=81 day".to_string()),
            // The same Pokemon twice, in two ways.
            ((765, None), "trade".to_string()),
        ];
        replace(&p, (133, None), &ways).unwrap();
        replace(&p, (133, None), &ways).unwrap();
        let of = |s: usize| all(&p).into_iter().filter(move |l| l.0 .0 == s);
        assert_eq!(of(1).count(), 1);
        assert_eq!(of(133).map(|l| (l.1, l.2)).collect::<Vec<_>>(), ways);
        assert!(replace(&p, (133, None), &[((1, None), "level\n5 = 6 trade".into())]).is_err());
        assert!(replace(&p, (133, None), &[((1, None), "level moon".into())]).is_err());
        replace(&p, (133, None), &[]).unwrap();
        assert_eq!(all(&p).len(), 1);
        // The game's types by number in the file, by name here.
        let dark = "level=32 party_type=dark";
        set(&p, (739, None), (740, None), Some(dark)).unwrap();
        assert!(text(&p).contains("739 = 740 level=32 party_type=16"));
        assert!(all(&p).iter().any(|l| l.2 == dark));
        // A line of a newer eidos is kept, also on its own.
        std::fs::write(p.table_path(TABLE), "585.1 = none\n").unwrap();
        replace(&p, (133, None), &ways).unwrap();
        replace(&p, (133, None), &[]).unwrap();
        assert!(text(&p).contains("585.1 = none"));
    }
}
