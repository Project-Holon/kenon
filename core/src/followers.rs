//! Following Pokemon: the first Pokemon of the party walks behind the
//! player (eidos 0.3.1, `eidos/tables/followers.txt`, docs/game-tables.md):
//!
//! ```text
//! following = on
//! 501 = eidos/sprites/follow/501.png            # 6 frames of 32x32
//! 521 female = eidos/sprites/follow/521-female.png like 0x1000
//! 585 form 2 shiny = eidos/sprites/follow/585-form2-shiny.png
//! 521 = eidos/sprites/follow/521.png flies      # no footprints, no splash
//! 143 = none                                    # does not follow
//! ```
//!
//! The game has walking sprites for species 1 to 493 (a/2/1/1: species,
//! sex, form, object code). eidos looks for the mod's sprite of the form,
//! the game's of the form, then both again for form 0. A line this module
//! does not write (a comment, an object code) stays as it is.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::bridge::{Bridge, Error, Member};
use crate::image::Rgba;
use crate::overworld;
use crate::project::Project;

pub const FILE: &str = "eidos/tables/followers.txt";
/// Where kenon puts the pictures.
pub const SPRITES: &str = "eidos/sprites/follow/";
const HEADER: &str =
    "# Written by kenon: <species> [form <n>] [male|female] [shiny] = <picture.png>\n";
/// The game's list of Pokemon with a walking sprite.
const LIST_ARC: u16 = 211;
/// The template of a line with no `like` (Pikachu: 6 frames of 32x32).
const LIKE: u16 = 0x101A;
/// Templates by sheet: 6 frames of 32x32, 8 frames of 32x32 (Bulbasaur),
/// 6 frames of 64x64 (Steelix).
const TEMPLATES: [u16; 3] = [LIKE, 0x1000, 0x10EF];
const LAST_CODE: u32 = 0x3EFF;
const LAST_GAME: usize = 649;

/// Unova Pokemon with a walking sprite in Black 2 and White 2 only.
const LATER: [u16; 53] = [
    505, 507, 510, 511, 513, 515, 519, 523, 525, 527, 529, 531, 533, 535, 538, 539, 542, 545, 546,
    548, 550, 553, 556, 558, 559, 561, 564, 569, 572, 575, 578, 580, 583, 587, 588, 594, 596, 600,
    605, 607, 610, 613, 616, 618, 619, 621, 622, 624, 626, 628, 630, 631, 632,
];

fn bad(msg: impl Into<String>) -> Error {
    Error::Refused(msg.into())
}

fn io(e: std::io::Error) -> Error {
    Error::Refused(e.to_string())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sex {
    // (first, so it is listed first)
    Any,
    Male,
    Female,
}

/// Which sprite: a species' form, for one sex or either, plain or shiny.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Key {
    pub species: u16,
    pub form: u16,
    pub sex: Sex,
    pub shiny: bool,
}

impl Key {
    /// From an asset path's species, form, sex (0 male, 1 female, 2 either)
    /// and shiny.
    pub fn from_numbers(n: [usize; 4]) -> Option<Key> {
        Some(Key {
            species: n[0].try_into().ok()?,
            form: n[1].try_into().ok()?,
            sex: match n[2] {
                0 => Sex::Male,
                1 => Sex::Female,
                2 => Sex::Any,
                _ => return None,
            },
            shiny: n[3] != 0,
        })
    }

    fn words(&self, form: bool) -> String {
        let mut s = self.species.to_string();
        if form {
            s.push_str(&format!(" form {}", self.form));
        }
        match self.sex {
            Sex::Male => s.push_str(" male"),
            Sex::Female => s.push_str(" female"),
            Sex::Any => {}
        }
        if self.shiny {
            s.push_str(" shiny");
        }
        s
    }

    /// The name of its picture.
    pub fn file(&self) -> String {
        self.png()[SPRITES.len()..].to_string()
    }

    fn png(&self) -> String {
        let mut s = format!("{SPRITES}{}", self.species);
        if self.form != 0 {
            s.push_str(&format!("-form{}", self.form));
        }
        match self.sex {
            Sex::Male => s.push_str("-male"),
            Sex::Female => s.push_str("-female"),
            Sex::Any => {}
        }
        if self.shiny {
            s.push_str("-shiny");
        }
        s + ".png"
    }
}

/// How a sprite moves over the ground: one that flies makes no splash and
/// leaves no footprints. `Auto` goes by the species.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Air {
    #[default]
    Auto,
    Flies,
    Walks,
}

impl Air {
    fn word(self) -> Option<&'static str> {
        match self {
            Air::Auto => None,
            Air::Flies => Some("flies"),
            Air::Walks => Some("walks"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Value {
    Picture { png: String, like: u16, air: Air },
    Code(u16, Air),
    Nobody,
}

impl Value {
    fn air(&self) -> Air {
        match self {
            Value::Picture { air, .. } | Value::Code(_, air) => *air,
            Value::Nobody => Air::Auto,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Line {
    Following(bool),
    Sprite {
        key: Key,
        /// `form` is written: with `none`, the line is for that form alone.
        form: bool,
        value: Value,
    },
}

const AFTER: &str = "after the picture: `like <object code>`, `flies` or `walks`";

fn number(s: &str, last: u32) -> Option<u32> {
    crate::overworld::c_number(s).filter(|&n| n <= last)
}

/// A line as eidos reads it (sdk/follow_table.c `take_apart`): None for an
/// empty one, Err for one it leaves out.
fn parse(text: &str) -> Option<Result<Line, String>> {
    let body = text.split('#').next().unwrap_or("");
    if body.trim().is_empty() {
        return None;
    }
    Some(parse_body(body))
}

fn parse_body(body: &str) -> Result<Line, String> {
    let (left, right) = body
        .split_once('=')
        .ok_or("expected `following = on` or `<species> = <picture.png>`")?;
    let mut words = right.split_whitespace();
    let value = words.next().ok_or("nothing stands after the `=`")?;
    let (mut like, mut air) = (None, Air::Auto);
    while let Some(w) = words.next() {
        match w {
            "flies" if air == Air::Auto => air = Air::Flies,
            "walks" if air == Air::Auto => air = Air::Walks,
            "like" if like.is_none() => {
                let code = words.next().and_then(|n| number(n, LAST_CODE));
                like = code.filter(|&n| n != 0).map(|n| n as u16);
                if like.is_none() {
                    return Err(AFTER.into());
                }
            }
            _ => return Err(AFTER.into()),
        }
    }
    let mut words = left.split_whitespace();
    let first = words.next().unwrap_or("");
    if first == "following" {
        return match (words.next(), like, air, value) {
            (None, None, Air::Auto, "on") => Ok(Line::Following(true)),
            (None, None, Air::Auto, "off") => Ok(Line::Following(false)),
            _ => Err("`following` is `on` or `off`".into()),
        };
    }
    let species = number(first, 0xFFFE)
        .filter(|&n| n != 0)
        .ok_or("the line starts with a species' number")? as u16;
    let mut key = Key {
        species,
        form: 0,
        sex: Sex::Any,
        shiny: false,
    };
    let mut form = false;
    while let Some(w) = words.next() {
        match w {
            "male" | "female" if key.sex != Sex::Any => {
                return Err("`male` or `female`, once".into())
            }
            "male" => key.sex = Sex::Male,
            "female" => key.sex = Sex::Female,
            "shiny" => key.shiny = true,
            "form" => {
                let n = words.next().and_then(|n| number(n, 0xFF));
                key.form = n.ok_or("`form` takes a number")? as u16;
                form = true;
            }
            _ => return Err("after the species: `form <n>`, `male`, `female` or `shiny`".into()),
        }
    }
    let digits = value.starts_with(|c: char| c.is_ascii_digit()) && !value.contains(['.', '/']);
    let value = if value == "none" {
        if air != Air::Auto {
            return Err("`flies` and `walks` belong to a picture or a code".into());
        }
        Value::Nobody
    } else if digits {
        let code = number(value, LAST_CODE).filter(|&n| n != 0);
        Value::Code(code.ok_or("an object code is 1 to 0x3EFF")? as u16, air)
    } else if value.contains("..") || value.starts_with('/') || value.contains(['\\', ':']) {
        return Err("the picture must be inside the mod's folder".into());
    } else if value.len() < 5 || !value.ends_with(".png") {
        return Err("the picture is a .png file, an object code or `none`".into());
    } else if value.len() >= 200 {
        return Err("the picture's path is too long".into());
    } else {
        Value::Picture {
            png: value.into(),
            like: like.unwrap_or(LIKE),
            air,
        }
    };
    if like.is_some() && !matches!(value, Value::Picture { .. }) {
        return Err("`like` belongs to a picture".into());
    }
    Ok(Line::Sprite { key, form, value })
}

fn text(project: &Project) -> String {
    std::fs::read_to_string(project.data.join(FILE)).unwrap_or_default()
}

fn write(project: &Project, lines: &[String]) -> Result<(), Error> {
    let path = project.data.join(FILE);
    if lines.iter().all(|l| {
        let l = l.trim();
        l.is_empty() || l == HEADER.trim()
    }) {
        if path.is_file() {
            std::fs::remove_file(&path).map_err(io)?;
        }
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(io)?;
    }
    let mut text = lines.join("\n");
    text.push('\n');
    eidos_mod::manifest::write_atomic(&path, text.as_bytes()).map_err(io)
}

/// Rewrites the file: `keep` picks the lines that stay, `add` comes last
/// (`following` first).
fn edit(
    project: &Project,
    keep: impl Fn(&Line) -> bool,
    add: Option<(Line, String)>,
) -> Result<(), Error> {
    let old = text(project);
    let mut lines: Vec<String> = old
        .lines()
        .filter(|l| !matches!(parse(l), Some(Ok(line)) if !keep(&line)))
        .map(str::to_string)
        .collect();
    if let Some((line, words)) = add {
        if lines.is_empty() {
            lines.push(HEADER.trim().into());
        }
        if matches!(line, Line::Following(_)) {
            let comments = lines.iter().take_while(|l| l.starts_with('#')).count();
            lines.insert(comments, words);
        } else {
            lines.push(words);
        }
    }
    write(project, &lines)
}

/// The mod's lines, a later one for the same sprite taking the earlier
/// one's place.
struct Mod {
    on: Option<bool>,
    sprites: BTreeMap<Key, Value>,
    /// Species that do not follow, whatever their form.
    stays: Vec<u16>,
}

fn read(project: Option<&Arc<Project>>) -> Mod {
    let mut out = Mod {
        on: None,
        sprites: BTreeMap::new(),
        stays: Vec::new(),
    };
    let text = project.map(|p| text(p)).unwrap_or_default();
    for line in text.lines().filter_map(parse).flatten() {
        match line {
            Line::Following(on) => out.on = Some(on),
            Line::Sprite {
                key,
                form: false,
                value: Value::Nobody,
            } => {
                // (nothing before the line counts: eidos `find`)
                out.sprites.retain(|k, _| k.species != key.species);
                out.stays.push(key.species);
            }
            Line::Sprite { key, value, .. } => {
                out.stays.retain(|&s| s != key.species);
                out.sprites.insert(key, value);
            }
        }
    }
    out
}

/// The game's sprites: object code by species, form and sex.
fn game(bridge: &Bridge) -> Result<Arc<HashMap<Key, u16>>, Error> {
    bridge.cached("followers/game", || {
        let list = bridge.member(Member {
            arc: LIST_ARC,
            index: 0,
        })?;
        Ok(list
            .as_chunks::<8>()
            .0
            .iter()
            .filter_map(|r| {
                let n = |i: usize| u16::from_le_bytes([r[i], r[i + 1]]);
                let key = Key {
                    species: n(0),
                    sex: match n(2) {
                        0 => Sex::Male,
                        1 => Sex::Female,
                        _ => Sex::Any,
                    },
                    form: n(4),
                    shiny: false,
                };
                (key.species != 0).then_some((key, n(6)))
            })
            .collect())
    })
}

/// The sprite file of one entry: the mod's, else the game's.
fn file(bridge: &Bridge, key: Key) -> Result<Option<Arc<Vec<u8>>>, Error> {
    if let Some(value) = read(bridge.project()).sprites.get(&key) {
        if let Ok(f) = make(bridge, value) {
            return Ok(Some(f));
        }
    }
    match game(bridge)?.get(&key) {
        Some(&code) => overworld::sprite(bridge, code),
        None => Ok(None),
    }
}

fn make(bridge: &Bridge, value: &Value) -> Result<Arc<Vec<u8>>, String> {
    match value {
        Value::Picture { png, like, .. } => {
            let project = bridge.project().ok_or("no project is open")?;
            let bytes = std::fs::read(project.data.join(png)).map_err(|e| format!("{png}: {e}"))?;
            overworld::made_like(bridge, *like, &bytes)
                .map(Arc::new)
                .map_err(|why| format!("{png}: {why}"))
        }
        Value::Code(code, _) => overworld::sprite(bridge, *code)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("0x{code:X} is not a flat sprite")),
        Value::Nobody => Err("this form does not follow".into()),
    }
}

/// One frame of a sprite as the field draws it.
pub fn frame(bridge: &Bridge, key: Key, index: usize) -> Result<Option<Rgba>, Error> {
    Ok(file(bridge, key)?.and_then(|f| overworld::file_frame(&f, index)))
}

/// A sprite as a sheet to draw over.
pub fn sheet(bridge: &Bridge, key: Key) -> Result<Vec<u8>, Error> {
    let file = file(bridge, key)?.ok_or_else(|| bad("this Pokemon has no walking sprite"))?;
    overworld::file_sheet(&file)
}

/// A walking sprite in the list.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sprite {
    pub form: u16,
    pub sex: Sex,
    pub shiny: bool,
    /// "game" or "mod".
    pub source: &'static str,
    /// The game has one too: taking the mod's away shows it again.
    pub over_game: bool,
    pub frames: usize,
    pub width: usize,
    pub height: usize,
    /// What the mod's line says about flying.
    pub air: Air,
    /// Why eidos leaves the mod's line out.
    pub problem: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Follower {
    pub species: u16,
    pub sprites: Vec<Sprite>,
    /// The mod says it does not follow.
    pub stays: bool,
    /// Only Black 2 and White 2 have its sprite.
    pub later: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Followers {
    pub on: bool,
    pub list: Vec<Follower>,
    /// Lines eidos leaves out: line number and reason.
    pub bad_lines: Vec<(usize, String)>,
}

/// Every Pokemon, the game's then the mod's, with its walking sprites.
pub fn list(bridge: &Bridge) -> Result<Followers, Error> {
    let m = read(bridge.project());
    let game = game(bridge)?;
    let added = crate::species_add::layout(bridge).species;
    let size = |f: &[u8]| overworld::file_size(f).unwrap_or((0, 0, 0));
    let mut by: BTreeMap<u16, BTreeMap<Key, Sprite>> = BTreeMap::new();
    for (&key, &code) in game.iter() {
        let (frames, width, height) =
            overworld::sprite(bridge, code)?.map_or((0, 0, 0), |f| size(&f));
        by.entry(key.species).or_default().insert(
            key,
            Sprite {
                form: key.form,
                sex: key.sex,
                shiny: false,
                source: "game",
                over_game: false,
                frames,
                width,
                height,
                air: Air::Auto,
                problem: None,
            },
        );
    }
    for (&key, value) in &m.sprites {
        if *value == Value::Nobody {
            continue;
        }
        let made = make(bridge, value);
        let over_game = game.contains_key(&key);
        let entry = by.entry(key.species).or_default();
        match made {
            Err(why) if over_game => {
                entry.entry(key).and_modify(|s| {
                    s.source = "mod";
                    s.over_game = true;
                    s.air = value.air();
                    s.problem = Some(why);
                });
            }
            made => {
                let (frames, width, height) = made.as_ref().map_or((0, 0, 0), |f| size(f));
                entry.insert(
                    key,
                    Sprite {
                        form: key.form,
                        sex: key.sex,
                        shiny: key.shiny,
                        source: "mod",
                        over_game,
                        frames,
                        width,
                        height,
                        air: value.air(),
                        problem: made.err(),
                    },
                );
            }
        }
    }
    let species = (1..=LAST_GAME).chain(added);
    Ok(Followers {
        on: m.on == Some(true),
        list: species
            .map(|s| s as u16)
            .map(|species| Follower {
                species,
                sprites: by
                    .remove(&species)
                    .map(|v| v.into_values().collect())
                    .unwrap_or_default(),
                stays: m.stays.contains(&species),
                later: LATER.contains(&species),
            })
            .collect(),
        bad_lines: bridge
            .project()
            .map(|p| text(p))
            .unwrap_or_default()
            .lines()
            .enumerate()
            .filter_map(|(i, l)| Some((i + 1, parse(l)?.err()?)))
            .collect(),
    })
}

fn project_of(bridge: &Bridge) -> Result<&Arc<Project>, Error> {
    bridge.project().ok_or_else(|| bad("open a project first"))
}

/// Turns following on for the mod, or takes the line out.
pub fn set_on(bridge: &Bridge, on: bool) -> Result<(), Error> {
    let project = project_of(bridge)?;
    edit(
        project,
        |l| !matches!(l, Line::Following(_)),
        on.then(|| (Line::Following(true), "following = on".into())),
    )?;
    bridge.invalidate();
    Ok(())
}

/// Gives a Pokemon a walking sprite from a PNG sheet.
pub fn set_sprite(bridge: &Bridge, key: Key, png: &[u8]) -> Result<(), Error> {
    let project = project_of(bridge)?;
    let s = key.species as usize;
    if !(1..=LAST_GAME).contains(&s) && !crate::species_add::layout(bridge).species.contains(&s) {
        return Err(bad(format!("there is no Pokemon {s}")));
    }
    let (like, sheet) = overworld::fit_sheet(bridge, &TEMPLATES, png)?;
    let rel = free_png(project, key);
    let path: PathBuf = project.data.join(&rel);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(io)?;
    }
    eidos_mod::manifest::write_atomic(&path, &sheet).map_err(io)?;
    let mut words = format!("{} = {rel}", key.words(key.form != 0));
    if like != LIKE {
        words.push_str(&format!(" like 0x{like:04X}"));
    }
    // A new picture of the same sprite moves as the old one did.
    let old = read(Some(project)).sprites.remove(&key);
    if let Some(word) = old.and_then(|v| v.air().word()) {
        words.push_str(&format!(" {word}"));
    }
    let line = Line::Sprite {
        key,
        form: key.form != 0,
        value: Value::Nobody,
    };
    replace(project, key, Some((line, words)), &rel)?;
    bridge.invalidate();
    Ok(())
}

/// Gives Pokemon walking sprites at once, where the mod says nothing of them
/// yet. Returns how many it added, and what was wrong with the others.
pub fn add_all(bridge: &Bridge, list: Vec<(Key, Vec<u8>)>) -> Result<(usize, Vec<String>), Error> {
    let project = project_of(bridge)?;
    let mut lines: Vec<String> = text(project).lines().map(str::to_string).collect();
    if lines.is_empty() {
        lines.push(HEADER.trim().into());
    }
    let keys: Vec<Key> = list.iter().map(|(k, _)| *k).collect();
    let keys = missing(bridge, &keys);
    let (mut added, mut wrong) = (0, Vec::new());
    for (key, png) in list.into_iter().filter(|(k, _)| keys.contains(k)) {
        let (like, sheet) = match overworld::fit_sheet(bridge, &TEMPLATES, &png) {
            Ok(v) => v,
            Err(why) => {
                wrong.push(format!("{}: {why}", key.file()));
                continue;
            }
        };
        let rel = free_png(project, key);
        let path = project.data.join(&rel);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(io)?;
        }
        eidos_mod::manifest::write_atomic(&path, &sheet).map_err(io)?;
        let mut words = format!("{} = {rel}", key.words(key.form != 0));
        if like != LIKE {
            words.push_str(&format!(" like 0x{like:04X}"));
        }
        lines.push(words);
        added += 1;
    }
    if added > 0 {
        write(project, &lines)?;
        bridge.invalidate();
    }
    Ok((added, wrong))
}

/// Of `keys`, the ones the mod has no line for.
pub fn missing(bridge: &Bridge, keys: &[Key]) -> Vec<Key> {
    let have = read(bridge.project());
    keys.iter()
        .filter(|k| !have.sprites.contains_key(k) && !have.stays.contains(&k.species))
        .copied()
        .collect()
}

/// The sprite's picture path. A species moved down keeps its picture's old
/// name, so a name another line uses is not taken.
fn free_png(project: &Project, key: Key) -> String {
    let others = pictures(
        project,
        |l| matches!(l, Line::Sprite { key: k, .. } if *k != key),
    );
    let rel = key.png();
    let stem = rel.trim_end_matches(".png").to_string();
    std::iter::once(rel)
        .chain((2..).map(|n| format!("{stem}-{n}.png")))
        .find(|p| !others.contains(p))
        .expect("a free name")
}

/// Drops the sprite's own lines and the pictures only they used, then adds
/// `add`. `keep` is a picture that stays.
fn replace(
    project: &Project,
    key: Key,
    add: Option<(Line, String)>,
    keep: &str,
) -> Result<(), Error> {
    let same = |l: &Line| {
        matches!(l, Line::Sprite { key: k, value, form }
            if *k == key && (*value != Value::Nobody || *form))
    };
    let old = pictures(project, same);
    edit(project, |l| !same(l), add)?;
    drop_pictures(project, old.into_iter().filter(|p| p != keep))
}

fn pictures(project: &Project, of: impl Fn(&Line) -> bool) -> Vec<String> {
    text(project)
        .lines()
        .filter_map(parse)
        .flatten()
        .filter(|l| of(l))
        .filter_map(|l| match l {
            Line::Sprite {
                value: Value::Picture { png, .. },
                ..
            } => Some(png),
            _ => None,
        })
        .collect()
}

/// Removes pictures in kenon's own folder that no line uses any more.
fn drop_pictures(project: &Project, old: impl Iterator<Item = String>) -> Result<(), Error> {
    let used = pictures(project, |_| true);
    for png in old.filter(|p| p.starts_with(SPRITES) && !used.contains(p)) {
        let path = project.data.join(png);
        if path.is_file() {
            std::fs::remove_file(path).map_err(io)?;
        }
    }
    Ok(())
}

/// Says whether one of the mod's sprites flies.
pub fn set_air(bridge: &Bridge, key: Key, air: Air) -> Result<(), Error> {
    let project = project_of(bridge)?;
    let value = read(Some(project)).sprites.remove(&key);
    let (mut words, png) = match value {
        Some(Value::Picture { png, like, .. }) => {
            let mut w = png.clone();
            if like != LIKE {
                w.push_str(&format!(" like 0x{like:04X}"));
            }
            (w, png)
        }
        Some(Value::Code(code, _)) => (format!("0x{code:04X}"), String::new()),
        _ => return Err(bad("the mod has no sprite of its own here")),
    };
    if let Some(word) = air.word() {
        words.push_str(&format!(" {word}"));
    }
    let form = key.form != 0;
    let line = Line::Sprite {
        key,
        form,
        value: Value::Nobody,
    };
    let text = format!("{} = {words}", key.words(form));
    replace(project, key, Some((line, text)), &png)?;
    bridge.invalidate();
    Ok(())
}

/// Takes the mod's sprite away.
pub fn remove_sprite(bridge: &Bridge, key: Key) -> Result<(), Error> {
    replace(project_of(bridge)?, key, None, "")?;
    bridge.invalidate();
    Ok(())
}

/// Whether a Pokemon stays behind (`<species> = none`). The mod's sprites
/// of it stay in the file and show again once the line is gone.
pub fn set_stays(bridge: &Bridge, species: u16, stays: bool) -> Result<(), Error> {
    let project = project_of(bridge)?;
    let key = Key {
        species,
        form: 0,
        sex: Sex::Any,
        shiny: false,
    };
    let line = Line::Sprite {
        key,
        form: false,
        value: Value::Nobody,
    };
    edit(
        project,
        |l| !matches!(l, Line::Sprite { key: k, form: false, value: Value::Nobody } if k.species == species),
        stays.then(|| (line, format!("{species} = none"))),
    )?;
    bridge.invalidate();
    Ok(())
}

/// Gives each sprite line the species and form `to` says, or drops it.
fn renumber(project: &Project, to: impl Fn(Key) -> Option<Key>) -> Result<(), Error> {
    let old = text(project);
    if old.is_empty() {
        return Ok(());
    }
    let gone = pictures(
        project,
        |l| matches!(l, Line::Sprite { key, .. } if to(*key).is_none()),
    );
    let lines: Vec<String> = old
        .lines()
        .filter_map(|text| match parse(text) {
            Some(Ok(Line::Sprite { key, form, .. })) => {
                let new = to(key)?;
                if new == key {
                    return Some(text.to_string());
                }
                let (_, right) = text.split_once('=')?;
                Some(format!("{} ={right}", new.words(form)))
            }
            _ => Some(text.to_string()),
        })
        .collect();
    write(project, &lines)?;
    drop_pictures(project, gone.into_iter())
}

/// After a species is removed: its lines go, later species move down one.
pub fn remove_species(project: &Project, id: usize) -> Result<(), Error> {
    renumber(project, |k| (k.species as usize != id).then_some(k))
}

/// After a form is removed: its lines go, later forms move down one.
pub fn remove_form(project: &Project, species: usize, form: usize) -> Result<(), Error> {
    renumber(project, |mut k| {
        if k.species as usize == species {
            if k.form as usize == form {
                return None;
            }
            if k.form as usize > form {
                k.form -= 1;
            }
        }
        Some(k)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_read_as_eidos_reads_them() {
        let ok = |t: &str| parse(t).unwrap().unwrap();
        assert_eq!(ok("following = on  # yes"), Line::Following(true));
        assert_eq!(ok("following=off"), Line::Following(false));
        let Line::Sprite { key, value, form } = ok("585 form 2 female shiny = a/b.png like 0x1000")
        else {
            panic!()
        };
        assert!(form);
        assert_eq!(
            (key.species, key.form, key.sex, key.shiny),
            (585, 2, Sex::Female, true)
        );
        assert_eq!(
            value,
            Value::Picture {
                png: "a/b.png".into(),
                like: 0x1000,
                air: Air::Auto
            }
        );
        assert!(matches!(
            ok("143 = none"),
            Line::Sprite {
                value: Value::Nobody,
                ..
            }
        ));
        assert!(matches!(
            ok("501 = 0x3100"),
            Line::Sprite {
                value: Value::Code(0x3100, _),
                ..
            }
        ));
        for (line, air) in [
            ("501 = a.png flies", Air::Flies),
            ("501 = a.png walks like 0x1000", Air::Walks),
            ("501 = 0x1019 like 0x1000", Air::Auto),
            ("501 = 0x1019 flies", Air::Flies),
        ] {
            match parse(line).unwrap() {
                Ok(Line::Sprite { value, .. }) => assert_eq!(value.air(), air, "{line}"),
                other => assert!(other.is_err() && air == Air::Auto, "{line}"),
            }
        }
        assert!(parse("  # only a comment").is_none());
        for wrong in [
            "501",
            "501 =",
            "following = yes",
            "following x = on",
            "0 = a.png",
            "abc = a.png",
            "501 male female = a.png",
            "501 form = a.png",
            "501 big = a.png",
            "501 = ../a.png",
            "501 = C:a.png",
            "501 = a.gif",
            "501 = none like 0x1000",
            "501 = 0x3100 like 0x1000",
            "501 = a.png likes 0x1000",
            "501 = 0x4000",
            "501 = a.png flies walks",
            "501 = none flies",
            "following = on flies",
            "501 = a.png like",
        ] {
            assert!(parse(wrong).unwrap().is_err(), "{wrong}");
        }
    }
}
