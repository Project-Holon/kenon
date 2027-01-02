//! The battle terrains a mod adds beside the game port's four (eidos 0.3.2,
//! docs/game-tables.md):
//!
//! ```text
//! eidos/tables/terrains.txt      volcanic = turns=5 start=@volcanic_start affects=grounded power=fire:1.3 hurt=16 spare=fire,rock block=sleep code turn_end
//! eidos/tables/battle_text.txt   volcanic_start = The ground began to glow!
//!                                volcanic_start.de = ...
//! ```
//!
//! A terrain goes by its name, and `code` with its events comes last. A word kenon does not know stays on its line,
//! and so does a whole line it cannot read.

use std::collections::BTreeMap;
use std::fs;

use serde::{Deserialize, Serialize};

use crate::project::Project;

const TERRAINS: &str = "terrains";
const TEXTS: &str = "battle_text";

/// Its lines, by the word on the terrain's line.
const LINES: [&str; 4] = ["start", "end", "blocked", "hurts"];

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Terrain {
    pub name: String,
    /// The other words, in the file's order: `turns` and `5`.
    pub words: Vec<(String, String)>,
    /// The typed lines: start, end, blocked or hurts, then the text by language
    /// ("" for every language without its own).
    pub texts: BTreeMap<String, BTreeMap<String, String>>,
}

fn file(project: &Project, table: &str) -> String {
    fs::read_to_string(project.table_path(table)).unwrap_or_default()
}

fn split(line: &str) -> Option<(&str, &str)> {
    let (key, value) = line.split_once('=')?;
    let key = key.trim();
    (!key.is_empty() && !key.starts_with('#')).then_some((key, value.trim()))
}

fn parse(line: &str) -> Option<Terrain> {
    let (name, rest) = split(line.split('#').next()?)?;
    let mut words: Vec<(String, String)> = Vec::new();
    for w in rest.split_whitespace() {
        match (w.split_once('='), words.last_mut()) {
            // `code turn_end entry`: the rest of the line is its events.
            (_, Some((k, v))) if k == "code" => *v = format!("{v} {w}").trim().into(),
            (Some((k, v)), _) => words.push((k.into(), v.into())),
            (None, _) => words.push((w.into(), String::new())),
        }
    }
    Some(Terrain {
        name: name.into(),
        words,
        texts: BTreeMap::new(),
    })
}

fn print(t: &Terrain) -> String {
    let (code, words): (Vec<_>, Vec<_>) = t.words.iter().partition(|(k, _)| k == "code");
    let words = words
        .into_iter()
        .chain(code)
        .map(|(k, v)| match (v.is_empty(), k.as_str()) {
            (true, _) => k.clone(),
            (false, "code") => format!("{k} {v}"),
            (false, _) => format!("{k}={v}"),
        });
    format!("{} = {}", t.name, words.collect::<Vec<_>>().join(" "))
}

/// A name a file, a rule and another mod can all use.
pub fn is_name(s: &str) -> bool {
    s.len() <= 40
        && s.starts_with(|c: char| c.is_ascii_lowercase())
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// `volcanic_start.de` as the key and its language.
fn text_key(key: &str) -> (&str, &str) {
    key.split_once('.').unwrap_or((key, ""))
}

pub fn all(project: &Project) -> Vec<Terrain> {
    let texts = file(project, TEXTS);
    let texts: Vec<_> = texts.lines().filter_map(split).collect();
    let mut out: Vec<Terrain> = file(project, TERRAINS).lines().filter_map(parse).collect();
    for t in &mut out {
        for (word, value) in &t.words {
            let Some(key) = value.strip_prefix('@') else {
                continue;
            };
            let said = texts.iter().filter(|(k, _)| text_key(k).0 == key);
            let said = said.map(|(k, v)| (text_key(k).1.to_string(), v.to_string()));
            t.texts.insert(word.clone(), said.collect());
        }
    }
    out
}

fn put(project: &Project, table: &str, lines: &[String]) -> Result<(), String> {
    let path = project.table_path(table);
    if lines.iter().all(|l| l.trim().is_empty()) {
        return match fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        };
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    eidos_mod::manifest::write_atomic(&path, (lines.join("\n") + "\n").as_bytes())
        .map_err(|e| e.to_string())
}

/// Writes the mod's terrains. Comments and lines kenon cannot read stay, and
/// so do texts that belong to something else.
pub fn write(project: &Project, terrains: &[Terrain]) -> Result<(), String> {
    for (i, t) in terrains.iter().enumerate() {
        if !is_name(&t.name) {
            return Err(format!("\"{}\": use small letters, digits and _.", t.name));
        }
        if terrains[..i].iter().any(|o| o.name == t.name) {
            return Err(format!("Two terrains are named {}.", t.name));
        }
    }
    let old = all(project);
    let ours: Vec<&str> = old
        .iter()
        .flat_map(|t| t.words.iter().filter_map(|(_, v)| v.strip_prefix('@')))
        .collect();
    let text = file(project, TERRAINS);
    let mut lines: Vec<String> = text
        .lines()
        .filter(|l| parse(l).is_none())
        .map(Into::into)
        .collect();
    let text = file(project, TEXTS);
    let mut said: Vec<String> = text
        .lines()
        .filter(|l| !split(l).is_some_and(|(k, _)| ours.contains(&text_key(k).0)))
        .map(Into::into)
        .collect();
    for t in terrains {
        let mut t = t.clone();
        for word in LINES {
            let typed = t.texts.get(word).cloned().unwrap_or_default();
            let typed: Vec<_> = typed
                .iter()
                .map(|(lang, s)| (lang, s.split_whitespace().collect::<Vec<_>>().join(" ")))
                .filter(|(_, s)| !s.is_empty())
                .collect();
            let at = t.words.iter().position(|(k, _)| k == word);
            // A number there is a line of the game's own.
            let game = at.is_some_and(|i| !t.words[i].1.starts_with('@'));
            if typed.is_empty() {
                if let Some(i) = at.filter(|_| !game) {
                    t.words.remove(i);
                }
                continue;
            }
            let key = format!("{}_{word}", t.name);
            for (lang, s) in typed {
                let dot = if lang.is_empty() { "" } else { "." };
                said.push(format!("{key}{dot}{lang} = {s}"));
            }
            match at {
                Some(i) => t.words[i].1 = format!("@{key}"),
                None => t.words.push((word.into(), format!("@{key}"))),
            }
        }
        lines.push(print(&t));
    }
    put(project, TEXTS, &said)?;
    put(project, TERRAINS, &lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_terrain_and_its_texts_come_back() {
        let dir = tempfile::tempdir().unwrap();
        let p = Project::create(&dir.path().join("m"), "M", None).unwrap();
        let line =
            "volcanic = turns=5 affects=grounded power=fire:1.3,grass:0.5 new=1 code turn_end entry";
        assert_eq!(print(&parse(line).unwrap()), line);
        put(&p, TERRAINS, &["# mine".into(), line.into()]).unwrap();
        put(&p, TEXTS, &["other = Stays!".into()]).unwrap();
        let mut list = all(&p);
        let start = BTreeMap::from([
            (String::new(), "It = glows!".to_string()),
            ("de".to_string(), "Es glüht!".to_string()),
        ]);
        list[0].texts.insert("start".into(), start);
        write(&p, &list).unwrap();
        let back = all(&p);
        assert_eq!(back[0].texts, list[0].texts);
        assert!(file(&p, TERRAINS).starts_with("# mine\nvolcanic = turns=5"));
        // (its events stay last)
        assert!(file(&p, TERRAINS).contains("start=@volcanic_start code turn_end entry"));
        // Saved again, the files stay the same.
        let (a, b) = (file(&p, TERRAINS), file(&p, TEXTS));
        write(&p, &back).unwrap();
        assert_eq!((a, b), (file(&p, TERRAINS), file(&p, TEXTS)));
        // Renamed, its texts go with it. Removed, only its own lines go.
        list = back;
        list[0].name = "m_lava".into();
        write(&p, &list).unwrap();
        assert!(file(&p, TEXTS).contains("m_lava_start.de = Es glüht!"));
        assert!(!file(&p, TEXTS).contains("volcanic"));
        write(&p, &[]).unwrap();
        assert_eq!(file(&p, TERRAINS), "# mine\n");
        assert_eq!(file(&p, TEXTS), "other = Stays!\n");
        let bad = Terrain {
            name: "My terrain".into(),
            ..Terrain::default()
        };
        assert!(write(&p, &[bad]).is_err());
    }
}
