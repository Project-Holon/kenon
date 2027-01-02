//! The marks the Pokemon behind the player leaves on the ground (eidos
//! 0.3.2, docs/footprints.md): the mod's lines, and what the game's files
//! say of a Pokemon's body. The marks themselves are worked out in
//! ui/src/lib/footprints.ts, as eidos does (sdk/marks.c).
//!
//! ```text
//! eidos/tables/footprints.txt   footprints = on|off
//!                               all = strength=20
//!                               25 form 1 = two_feet width=5
//! ```

use serde::Serialize;

use crate::bridge::{Bridge, Error, Member};
use crate::followers::{self, Key};
use crate::image::Rgba;
use crate::project::Project;

const TABLE: &str = "footprints";
const PRINTS: u16 = 167;
const BODY_FORMS: u16 = 98;
const PERSONAL: u16 = 16;
const BATTLE_SPRITES: u16 = 4;
const LAST_GAME: usize = 649;
/// Map units a pixel of a walking picture is.
const UNIT: f32 = 0.875;

/// What a line is about: every Pokemon, a species, or one form of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Of {
    Switch,
    All,
    Species(u16, Option<u16>),
}

fn parse(line: &str) -> Option<(Of, &str)> {
    let (left, right) = line.split('#').next()?.split_once('=')?;
    let words: Vec<&str> = left.split_whitespace().collect();
    let of = match words[..] {
        ["footprints"] => Of::Switch,
        ["all"] => Of::All,
        [n] => Of::Species(n.parse().ok()?, None),
        [n, "form", f] => Of::Species(n.parse().ok()?, Some(f.parse().ok()?)),
        _ => return None,
    };
    Some((of, right.trim()))
}

fn name(of: Of) -> String {
    match of {
        Of::Switch => "footprints".into(),
        Of::All => "all".into(),
        Of::Species(n, None) => n.to_string(),
        Of::Species(n, Some(f)) => format!("{n} form {f}"),
    }
}

fn text(project: &Project) -> String {
    std::fs::read_to_string(project.table_path(TABLE)).unwrap_or_default()
}

fn write(project: &Project, lines: &[String]) -> Result<(), Error> {
    let io = |e: std::io::Error| Error::Refused(e.to_string());
    let path = project.table_path(TABLE);
    if lines.iter().all(|l| l.trim().is_empty()) {
        return match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(io(e)),
            _ => Ok(()),
        };
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(io)?;
    }
    eidos_mod::manifest::write_atomic(&path, (lines.join("\n") + "\n").as_bytes()).map_err(io)
}

/// The settings of the lines for one thing, in the file's order.
fn said(text: &str, of: Of) -> Vec<String> {
    let lines = text.lines().filter_map(parse);
    lines
        .filter(|(o, _)| *o == of)
        .map(|(_, s)| s.to_string())
        .collect()
}

/// Puts one line in place of every line for the same thing; empty takes
/// them away. Comments and other lines stay.
fn put(text: &str, of: Of, settings: &str) -> Vec<String> {
    let mut new = (!settings.trim().is_empty()).then(|| {
        format!(
            "{} = {}",
            name(of),
            settings.split_whitespace().collect::<Vec<_>>().join(" ")
        )
    });
    let mut out = Vec::new();
    for line in text.lines() {
        if parse(line).is_some_and(|(o, _)| o == of) {
            out.extend(new.take());
        } else {
            out.push(line.to_string());
        }
    }
    out.extend(new);
    out
}

/// What the game's files say of a Pokemon's body, and its walking picture.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Body {
    pub species: u16,
    /// The body form of the Pokedex search.
    pub form: u8,
    pub has_print: bool,
    pub in_air: bool,
    /// Map units: from the middle to a foot, and how wide and deep the feet
    /// of its picture are. 0 where the picture does not show it.
    pub foot: f32,
    pub wide: f32,
    pub deep: f32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Footprints {
    pub on: bool,
    pub body: Body,
    /// The mod's lines: for every Pokemon, the species, its form.
    pub all: Vec<String>,
    pub species: Vec<String>,
    pub form: Vec<String>,
}

fn print_file(species: usize) -> Member {
    Member {
        arc: PRINTS,
        index: species + 5,
    }
}

/// Where dot `i` of the 16 x 16 is in a footprint's file: the byte and its
/// shift. Past the headers stand eight tiles of 8 x 8 with four bits a dot:
/// the print is the tiles 4 and 5 over 0 and 1, the others are filler.
fn place(i: usize) -> (usize, usize) {
    let (x, y) = (i % 16, i / 16);
    let tile = [4, 5, 0, 1][y / 8 * 2 + x / 8];
    (0x30 + tile * 32 + y % 8 * 4 + x % 8 / 2, x % 2 * 4)
}

/// A footprint's 16 x 16 dots, toes up: 1 is pressed. None: it has none.
pub fn print(bridge: &Bridge, species: usize) -> Option<Vec<u8>> {
    let file = bridge.member(print_file(species)).ok()?;
    let dot = |i| {
        let (at, shift) = place(i);
        file.get(at).map(|b| u8::from(b >> shift & 15 != 0))
    };
    let out: Vec<u8> = (0..256).map(dot).collect::<Option<_>>()?;
    out.contains(&1).then_some(out)
}

/// Writes a Pokemon's footprint; no dot pressed: it has none.
pub fn set_print(bridge: &Bridge, species: usize, dots: &[u8]) -> Result<(), Error> {
    const INK: u8 = 4;
    let mut file = bridge.game_member(print_file(1))?;
    for (i, &on) in dots.iter().enumerate().take(256) {
        let (at, shift) = place(i);
        let byte = file
            .get_mut(at)
            .ok_or_else(|| Error::Format("the game's footprints are not as expected".into()))?;
        *byte = *byte & !(15 << shift) | if on != 0 { INK << shift } else { 0 };
    }
    crate::catalog::write_member(bridge, print_file(species), &file)
}

/// Where kenon puts the mod's own prints.
const PICTURES: &str = "eidos/sprites/prints/";

/// A 16 x 16 picture as dots: what is not see-through is pressed.
pub fn dots(png: &[u8]) -> Result<Vec<u8>, Error> {
    let img = crate::import::decode_png(png)?;
    if (img.width, img.height) != (16, 16) {
        return Err(Error::Refused("A footprint is 16x16 pixels.".into()));
    }
    let on = img.pixels.as_chunks::<4>().0.iter();
    Ok(on.map(|p| u8::from(p[3] > 127)).collect())
}

/// The dots of a `print` setting: a species' number or a picture of the
/// mod. None: the oval.
pub fn dots_of(bridge: &Bridge, setting: &str) -> Option<Vec<u8>> {
    if let Ok(species) = setting.parse() {
        return print(bridge, species);
    }
    if !setting.ends_with(".png") || setting.contains("..") || setting.contains([':', '\\']) {
        return None;
    }
    dots(&std::fs::read(bridge.project()?.data.join(setting)).ok()?).ok()
}

/// Takes a picture into the mod for `print`, and gives its path there.
pub fn add_picture(bridge: &Bridge, species: u16, png: &[u8]) -> Result<String, Error> {
    let project = bridge.project();
    let project = project.ok_or_else(|| Error::Refused("open a project first".into()))?;
    if !dots(png)?.contains(&1) {
        return Err(Error::Refused("The picture is empty.".into()));
    }
    let io = |e: std::io::Error| Error::Refused(e.to_string());
    let dir = project.data.join(PICTURES);
    std::fs::create_dir_all(&dir).map_err(io)?;
    let name = (1..)
        .map(|n| match n {
            1 => format!("{species:04}.png"),
            n => format!("{species:04}_{n}.png"),
        })
        .find(|n| std::fs::read(dir.join(n)).map_or(true, |old| old == png))
        .unwrap_or_default();
    std::fs::write(dir.join(&name), png).map_err(io)?;
    Ok(format!("{PICTURES}{name}"))
}

fn flies(bridge: &Bridge, species: usize) -> bool {
    // By number, as eidos has them (sdk/follow_table.c): these fly or walk
    // otherwise in the field than in a battle.
    const FLIES: [usize; 21] = [
        18, 144, 164, 165, 207, 227, 277, 329, 334, 343, 397, 398, 519, 520, 521, 581, 603, 604,
        630, 643, 644,
    ];
    const WALKS: [usize; 6] = [70, 71, 174, 567, 587, 618];
    const WATER: u8 = 10;
    const EGG_BIRD: u8 = 4;
    if FLIES.contains(&species) || WALKS.contains(&species) {
        return FLIES.contains(&species);
    }
    let read = |arc, index| bridge.member(Member { arc, index }).unwrap_or_default();
    // A table stands after the battle sprite's cells; its second byte says
    // that it is in the air. A fish hovers there too.
    let cells = read(BATTLE_SPRITES, species * 20 + 8);
    let n = cells
        .first_chunk::<2>()
        .map_or(0, |b| u16::from_le_bytes(*b) as usize);
    let hovers = cells
        .get(((0x30 * n + 0xC) & !3) + 1)
        .is_some_and(|&b| b != 0);
    let p = read(PERSONAL, species);
    let swims = p.len() > 0x17 && p[6..8].contains(&WATER) && !p[0x16..0x18].contains(&EGG_BIRD);
    hovers && !swims
}

/// The lowest row with a dot, + 1, and how wide the lowest `rows` are.
fn feet(img: &Rgba, rows: usize) -> (usize, usize) {
    let (w, h) = (img.width, img.height);
    let dot = |x: usize, y: usize| img.pixels[(y * w + x) * 4 + 3] != 0;
    let low = (0..h).rev().find(|&y| (0..w).any(|x| dot(x, y)));
    let low = low.map_or(0, |y| y + 1);
    let at = (low.saturating_sub(rows)..low).flat_map(|y| (0..w).filter(move |&x| dot(x, y)));
    let (left, right) = at.fold((w, 0), |(l, r), x| (l.min(x), r.max(x + 1)));
    (low, right.saturating_sub(left))
}

/// The middle of a row's dots, counted from the picture's.
fn middle(img: &Rgba, y: usize) -> Option<f32> {
    let w = img.width;
    let on: Vec<usize> = (0..w)
        .filter(|x| img.pixels[(y * w + x) * 4 + 3] != 0)
        .collect();
    let sum: usize = on.iter().map(|x| 2 * x + 1).sum();
    (!on.is_empty()).then(|| sum as f32 / (2 * on.len()) as f32 - w as f32 / 2.0)
}

fn body(bridge: &Bridge, key: Key, air: followers::Air) -> Result<Body, Error> {
    let species = key.species as usize;
    let member = |arc, index| bridge.member(Member { arc, index }).unwrap_or_default();
    let forms = member(BODY_FORMS, 2);
    let p = member(PERSONAL, species);
    const FLYING: u8 = 2;
    const LEVITATE: u8 = 26;
    let light = p.len() > 0x1A && (p[6..8].contains(&FLYING) || p[0x18..0x1B].contains(&LEVITATE));
    let mut b = Body {
        species: key.species,
        // (two legs: a mod's Pokemon says its own on a line)
        form: forms
            .get(species)
            .copied()
            .filter(|_| species <= LAST_GAME)
            .unwrap_or(9),
        has_print: print(bridge, species).is_some(),
        in_air: light
            || match air {
                followers::Air::Auto => flies(bridge, species),
                air => air == followers::Air::Flies,
            },
        ..Body::default()
    };
    let frame = |i| followers::frame(bridge, key, i);
    if let (Some(a), Some(z), Some(side)) = (frame(2)?, frame(3)?, frame(4)?) {
        let (low, wide) = feet(&a, 5);
        b.wide = wide as f32 * UNIT;
        b.deep = feet(&side, 4).1 as f32 * UNIT;
        let low = low.max(feet(&z, 5).0);
        if low >= 2 {
            let at = |img: &Rgba| middle(img, low - 1).or_else(|| middle(img, low - 2));
            let (a, z) = (at(&a).unwrap_or(0.0), at(&z).unwrap_or(0.0));
            if a * z < 0.0 && (a - z).abs() >= 2.0 {
                b.foot = (a - z).abs() * 0.5 * UNIT;
            }
        }
    }
    Ok(b)
}

/// The marks' side of one walking sprite.
pub fn of(bridge: &Bridge, key: Key, air: followers::Air) -> Result<Footprints, Error> {
    let text = bridge.project().map(|p| text(p)).unwrap_or_default();
    Ok(Footprints {
        on: said(&text, Of::Switch).last().is_none_or(|s| s != "off"),
        body: body(bridge, key, air)?,
        all: said(&text, Of::All),
        species: said(&text, Of::Species(key.species, None)),
        form: said(&text, Of::Species(key.species, Some(key.form))),
    })
}

fn save(bridge: &Bridge, of: Of, settings: &str) -> Result<(), Error> {
    let project = bridge.project();
    let project = project.ok_or_else(|| Error::Refused("open a project first".into()))?;
    write(project, &put(&text(project), of, settings))?;
    bridge.invalidate();
    Ok(())
}

/// Writes the settings of a species or of one form; empty: calculated.
pub fn set(bridge: &Bridge, species: u16, form: Option<u16>, settings: &str) -> Result<(), Error> {
    save(bridge, Of::Species(species, form), settings)
}

/// On is how it is without a line.
pub fn set_on(bridge: &Bridge, on: bool) -> Result<(), Error> {
    save(bridge, Of::Switch, if on { "" } else { "off" })
}

fn renumber(
    project: &Project,
    to: impl Fn(u16, Option<u16>) -> Option<Option<u16>>,
) -> Result<(), Error> {
    let old = text(project);
    let lines = old.lines().filter_map(|line| match parse(line) {
        Some((Of::Species(s, f), _)) => {
            let new = to(s, f)?;
            let (_, right) = line.split_once('=')?;
            Some(if new == f {
                line.into()
            } else {
                format!("{} ={right}", name(Of::Species(s, new)))
            })
        }
        _ => Some(line.to_string()),
    });
    let lines: Vec<String> = lines.collect();
    if old.is_empty() {
        Ok(())
    } else {
        write(project, &lines)
    }
}

/// After a species is removed: its lines go.
pub fn remove_species(project: &Project, id: usize) -> Result<(), Error> {
    renumber(project, |s, f| (s as usize != id).then_some(f))
}

/// After a form is removed: its lines go, later forms move down one.
pub fn remove_form(project: &Project, species: usize, form: usize) -> Result<(), Error> {
    renumber(project, |s, f| match f {
        Some(f) if s as usize == species => match (f as usize).cmp(&form) {
            std::cmp::Ordering::Less => Some(Some(f)),
            std::cmp::Ordering::Equal => None,
            std::cmp::Ordering::Greater => Some(Some(f - 1)),
        },
        f => Some(f),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_line_changes_and_the_others_stay() {
        let t = "# mine\nall = strength=20\n25 = hop\n25 form 1 = none # why\n25 = size=4\n";
        assert_eq!(said(t, Of::Species(25, None)), ["hop", "size=4"]);
        assert_eq!(said(t, Of::Species(25, Some(1))), ["none"]);
        let put = |of, s| put(t, of, s).join("\n");
        assert_eq!(
            put(Of::Species(25, None), " two_feet  size=5 "),
            "# mine\nall = strength=20\n25 = two_feet size=5\n25 form 1 = none # why"
        );
        assert_eq!(
            put(Of::Species(25, None), ""),
            "# mine\nall = strength=20\n25 form 1 = none # why"
        );
        assert!(put(Of::Switch, "off").ends_with("\nfootprints = off"));
    }

    #[test]
    fn a_removed_form_takes_its_line_along() {
        let dir = tempfile::tempdir().unwrap();
        let p = Project::create(&dir.path().join("m"), "M", None).unwrap();
        let t = [
            "25 = hop",
            "25 form 1 = none",
            "25 form 2 = roll",
            "26 form 2 = drag",
        ];
        write(&p, &t.map(String::from)).unwrap();
        remove_form(&p, 25, 1).unwrap();
        assert_eq!(text(&p), "25 = hop\n25 form 1 = roll\n26 form 2 = drag\n");
        remove_species(&p, 25).unwrap();
        assert_eq!(text(&p), "26 form 2 = drag\n");
    }
}
