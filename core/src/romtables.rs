//! Tables an exported ROM's own code reads: single trainers
//! (core/rom/trainers.c), forms of wild slots (wild.c), new TMs (machines.c),
//! Poke Balls (balls.c), the room of particle files (particles.c), settings
//! (options.c) and rules (rules.c).

use std::collections::BTreeMap;

use crate::balls::{self, Ball};
use crate::battle_places;
use crate::bridge::{Bridge, Member};
use crate::project::Project;
use crate::romcode::{left, Code, Word, TYPES};
use crate::romrules::Rules;
use crate::type_pictures::{self, GAME_TYPE_WORDS};
use crate::{
    effscript, flipbook, machines, particle_limits, romgimmicks, romoptions, trainer_mons,
    trainer_music, wild_forms,
};

/// The archive of the evolution records.
pub(crate) const EVOLUTIONS: u16 = 19;

/// What a species becomes, by its record: seven of method, parameter, species.
pub(crate) fn evolves_to(bridge: &Bridge, species: usize) -> Vec<u16> {
    let record = bridge.member(Member {
        arc: EVOLUTIONS,
        index: species,
    });
    let record = record.unwrap_or_default();
    let words = record.as_chunks::<2>().0.iter();
    let words: Vec<u16> = words.map(|b| u16::from_le_bytes(*b)).collect();
    let rows = words.as_chunks::<3>().0.iter();
    let rows = rows.filter(|r| r[0] != 0 && r[2] != 0);
    rows.map(|r| r[2]).collect()
}

/// The parts of core/rom these tables are for, in the order of
/// `struct Kenon`.
pub(crate) const PARTS: [&str; 20] = [
    "trainers",
    "trainers",
    "wild",
    "machines",
    "balls",
    "particles",
    "plates",
    "options",
    "colors",
    "tint",
    "sheets",
    "clacts",
    "realmap",
    "rules",
    "rules",
    "rules",
    "rules",
    "rules",
    "rules",
    "rules",
];
/// Where the settings, the colors, the colors of particles, whether sprites
/// have more than one sheet, whether scripts have more cell actors, the battles on the map and the first of the rules' tables are.
const OPTIONS: usize = 7;
const COLORS: usize = 8;
const TINTS: usize = 9;
const SHEETS: usize = 10;
const CLACTS: usize = 11;
const REAL_MAP: usize = 12;
const RULES: usize = 13;
/// Rows of each table: where they start in the block, and how many.
pub(crate) type Rows = [(u32, u32); PARTS.len()];

/// A form a Pokemon's data has room for.
const LAST_FORM: i64 = 31;
const EVERY_SEASON: u8 = 4;
/// Slots of the Bag's pocket for TMs and HMs.
const POCKET: usize = 109;

pub(crate) fn put(
    bridge: &Bridge,
    project: &Project,
    language: &str,
    code: &mut Code,
    words: &mut Vec<Word>,
    rules: &Rules,
) -> Result<(), String> {
    let songs = trainer_music::numbers(bridge).map_err(|e| e.to_string())?;
    let all = [
        trainers(project),
        songs
            .into_iter()
            .map(|(trainer, song)| [(trainer as u16).to_le_bytes(), song.to_le_bytes()].concat())
            .collect(),
        wild(project, words),
        tms(bridge, words)?,
        ball_rows(bridge, project, words),
        particles(bridge, project)?,
        plates(project),
    ];
    for (i, rows) in all.into_iter().enumerate() {
        if !rows.is_empty() {
            code.room.rows[i] = (code.room.put(&rows.concat()), rows.len() as u32);
        }
    }
    let (options, count) = romoptions::table(project, language, &rules.own);
    if count > 0 {
        code.room.rows[OPTIONS] = (code.room.put(&options), count);
        if language.is_empty() {
            words.push(Word {
                left: false,
                title: "Settings".into(),
                detail: "The Japanese game's Options screen has no page for them. They stay as the mod starts them.".into(),
                table: "",
            });
        }
    }
    if romoptions::colors(project) {
        let colors = type_colors(project);
        let bytes: Vec<u8> = colors.iter().flat_map(|c| c.to_le_bytes()).collect();
        code.room.rows[COLORS] = (code.room.put(&bytes), colors.len() as u32);
    }
    if animations(project, effscript::more_actors) {
        code.room.rows[CLACTS] = (code.room.put(&[1]), 1);
    }
    if romoptions::real_maps(project) {
        let first = bridge.member_count(battle_places::ARCHIVE);
        let first = first.map_err(|e| e.to_string())? as u32;
        code.room.rows[REAL_MAP] = (code.room.put(&first.to_le_bytes()), 1);
    }
    if animations(project, |b| effscript::uses(b, effscript::PARTICLE_COLOR)) {
        let color = |t| type_pictures::from_hex(&type_pictures::color(project, t).0);
        let count = type_pictures::all(project)
            .keys()
            .max()
            .map_or(TYPES, |&t| TYPES.max(t + 1));
        let bytes: Vec<u8> = (0..count)
            .flat_map(|t| color(t).unwrap_or(0x7FFF).to_le_bytes())
            .collect();
        code.room.rows[TINTS] = (code.room.put(&bytes), count as u32);
    }
    let sprites = std::fs::read_dir(project.root.join("a/0/0/4"));
    let long = |f: std::fs::DirEntry| {
        let index = f.file_name().to_str().and_then(|n| n.parse().ok());
        let file = std::fs::read(f.path()).unwrap_or_default();
        index.is_some_and(|i| flipbook::is_paged(i, &file))
    };
    if sprites.into_iter().flatten().flatten().any(long) {
        code.room.rows[SHEETS] = (code.room.put(&[1]), 1);
    }
    for (i, (bytes, count)) in rules.rows().into_iter().enumerate() {
        if count > 0 {
            code.room.rows[RULES + i] = (code.room.put(&bytes), count);
        }
    }
    Ok(())
}

/// Whether one of the project's battle animations is so.
fn animations(project: &Project, so: impl Fn(&[u8]) -> bool) -> bool {
    let mut scripts = ["0/6/6", "0/6/7"].into_iter().flat_map(|arc| {
        let files = std::fs::read_dir(project.root.join("a").join(arc));
        files.into_iter().flatten().flatten()
    });
    scripts.any(|f| so(&std::fs::read(f.path()).unwrap_or_default()))
}

/// Each type's color in text, as eidos has them (engine/ui/kit.c).
fn type_colors(project: &Project) -> Vec<u16> {
    const GAME: [u32; TYPES] = [
        0xACA494, 0xC03028, 0xA890F0, 0xA040A0, 0xE0C068, 0xB8A038, 0xA8B820, 0x705898, 0xB8B8D0,
        0xF65231, 0x6890F0, 0x78C850, 0xF8D030, 0xF85888, 0x98D8D8, 0x7038F8, 0x705848,
    ];
    let looks = type_pictures::all(project);
    let count = looks.keys().max().map_or(TYPES, |&t| TYPES.max(t + 1));
    let color = |t: usize| {
        let own = looks.get(&t).map(|l| l.color.as_str());
        own.and_then(type_pictures::from_hex).unwrap_or_else(|| {
            let c = GAME[if t < TYPES { t } else { 0 }];
            (c >> 19 & 31 | (c >> 11 & 31) << 5 | (c >> 3 & 31) << 10) as u16
        })
    };
    (0..count).map(color).collect()
}

/// Plates and drives of new types: `struct TypeItem` of core/rom/kenon.h.
pub(crate) fn plates(project: &Project) -> Vec<Vec<u8>> {
    let looks = type_pictures::all(project).into_iter();
    let looks = looks.filter(|(_, l)| l.plate.is_some() || l.drive.is_some());
    looks
        .map(|(id, l)| {
            let (drive, form) = l.drive.unwrap_or_default();
            let row = [id, l.plate.unwrap_or(0), drive, form];
            row.map(|v| (v as u16).to_le_bytes()).concat()
        })
        .collect()
}

fn trainers(project: &Project) -> Vec<Vec<u8>> {
    let mut rows = Vec::new();
    for ((trainer, slot), e) in trainer_mons::all(project) {
        let gimmicks = romgimmicks::of_trainer(&e);
        let ability = e.ability.as_deref().map(|a| match a {
            "hidden" => 3,
            "2" => 2,
            _ => 1,
        });
        let has = [
            e.ivs.is_some(),
            e.evs.is_some(),
            e.nature.is_some(),
            e.shiny.is_some(),
            e.friendship.is_some(),
            ability.is_some(),
            gimmicks.is_some(),
        ];
        let has: u8 = has.iter().enumerate().map(|(i, &h)| u8::from(h) << i).sum();
        let (Ok(id), Ok(slot), true) = (u16::try_from(trainer), u8::try_from(slot), has > 0) else {
            continue;
        };
        let mut row = id.to_le_bytes().to_vec();
        row.extend([slot, has]);
        row.extend(e.ivs.unwrap_or_default());
        row.extend(e.evs.unwrap_or_default());
        row.extend([
            e.nature.unwrap_or(0),
            u8::from(e.shiny == Some(true)),
            e.friendship.unwrap_or(0),
            ability.unwrap_or(0),
        ]);
        row.extend(gimmicks.unwrap_or(0).to_le_bytes());
        rows.push(row);
    }
    rows
}

fn wild(project: &Project, words: &mut Vec<Word>) -> Vec<Vec<u8>> {
    let mut forms = BTreeMap::new();
    let mut large = false;
    for l in wild_forms::read(project).0 {
        let group = wild_forms::GROUPS.iter().position(|g| *g == l.group);
        let (Some(group), Ok(table)) = (group, u16::try_from(l.table)) else {
            continue;
        };
        if l.form > LAST_FORM {
            large = true;
            continue;
        }
        let slots = if group < 3 { 12 } else { 5 };
        for slot in (0..slots).filter(|s| l.slot.is_none_or(|x| x == *s)) {
            let season = l.season.map_or(EVERY_SEASON, |s| s as u8);
            // A later line wins.
            forms.insert((table, season, group as u8, slot as u8), l.form as u8);
        }
    }
    if large {
        left(
            words,
            "wild_forms",
            "Forms past 31",
            "The game keeps a Pokémon's form in five bits.",
        );
    }
    let row = |((table, season, group, slot), form): ((u16, u8, u8, u8), u8)| {
        let mut row = table.to_le_bytes().to_vec();
        row.extend([season, group, slot, form]);
        row
    };
    forms.into_iter().map(row).collect()
}

fn tms(bridge: &Bridge, words: &mut Vec<Word>) -> Result<Vec<Vec<u8>>, String> {
    let items = machines::new_items(bridge);
    let Some((&last, _)) = items.last_key_value() else {
        return Ok(Vec::new());
    };
    if machines::COUNT + items.len() > POCKET {
        words.push(Word {
            left: false,
            title: "New TMs".into(),
            detail: format!(
                "The Bag holds {POCKET} different TMs and HMs. A player with that many cannot take another one."
            ),
            table: "machine_items",
        });
    }
    let moves = machines::moves(bridge).map_err(|e| e.to_string())?;
    Ok((machines::COUNT..=last)
        .map(|i| {
            let item = items.get(&i).copied().unwrap_or(0) as u16;
            let mv = moves.get(i).copied().unwrap_or(0);
            [item.to_le_bytes(), mv.to_le_bytes()].concat()
        })
        .collect())
}

/// The game's number type: 1.0 is 0x1000.
fn fixed(text: &str, least: f64) -> Option<u32> {
    let v: f64 = text.parse().ok()?;
    (least..=255.0)
        .contains(&v)
        .then_some((v * 4096.0 + 0.5) as u32)
}

/// One `struct Ball` of core/rom/kenon.h, with the game's numbers
/// (eidos sdk/balls.c `game_value`) where the line gives none. `None` for a
/// line eidos leaves out.
fn ball_row(item: u16, id: u16, shown: u16, line: &Ball, types: &[String]) -> Option<Vec<u8>> {
    let mut ratio = match shown {
        2 => 0x2000,
        3 => 0x1800,
        6 | 9 => 0x3000,
        7 | 13 => 0x3800,
        8 | 10 => 0x4000,
        15 => 0x5000,
        _ => 0x1000,
    };
    let (mut per_turn, mut kinds) = (0x4CD, [10, 6]);
    let (mut level, mut turns, mut friendship) = (30, 1, -1i16);
    let (mut heals, mut bonus) = (u8::from(shown == 14), u8::from(shown == 11));
    let known = balls::keys_for(shown);
    for (key, text) in &line.keys {
        let whole = |least, most| {
            text.parse::<u8>()
                .ok()
                .filter(|v| (least..=most).contains(v))
        };
        let kind = || {
            let mut names = GAME_TYPE_WORDS
                .iter()
                .copied()
                .chain(types.iter().map(String::as_str));
            let at = names.position(|n| n.eq_ignore_ascii_case(text));
            let count = GAME_TYPE_WORDS.len() + types.len();
            at.or_else(|| text.parse().ok())
                .filter(|&t| t < count)
                .map(|t| t as u8)
        };
        match key.as_str() {
            k if !known.contains(&k) => return None,
            "ratio" => ratio = fixed(text, 0.1)?,
            "per_turn" => per_turn = fixed(text, 0.0)?,
            "type" => kinds[0] = kind()?,
            "type.2" => kinds[1] = kind()?,
            "level" => level = whole(1, 101)?,
            "turns" => turns = whole(1, 255)?,
            "heal" => heals = whole(0, 1)?,
            "friendship" => friendship = whole(0, 255)?.into(),
            "friendship_bonus" => bonus = whole(0, 10)?,
            _ => return None,
        }
    }
    let mut row: Vec<u8> = [item, line.base, id, shown]
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    row.extend(ratio.to_le_bytes());
    row.extend(per_turn.to_le_bytes());
    row.extend(kinds);
    row.extend([level, turns, heals, bonus]);
    row.extend(friendship.to_le_bytes());
    for (files, count) in [(&line.particles, 6), (&line.sprite, 2), (&line.icon, 2)] {
        if !files.is_empty() && files.len() != count {
            return None;
        }
        for i in 0..count {
            let file = files.get(i).map_or(Ok(u16::MAX), |&f| u16::try_from(f));
            row.extend(file.ok()?.to_le_bytes());
        }
    }
    Some(row)
}

fn ball_rows(bridge: &Bridge, project: &Project, words: &mut Vec<Word>) -> Vec<Vec<u8>> {
    let lines = balls::all(project);
    if lines.is_empty() {
        return Vec::new();
    }
    let types = crate::type_pictures::key_names(project);
    let types: Vec<String> = types.into_iter().map(|t| t.1).collect();
    let game = balls::game_balls(bridge);
    let mut rows = BTreeMap::new();
    for (&item, &id) in &game {
        let plain = Ball {
            base: item,
            ..Default::default()
        };
        rows.insert(id, ball_row(item, id, id, &plain, &types));
    }
    let mut bad = false;
    for (item, line) in lines {
        let own = game.get(&(item as u16)).copied();
        let made = u16::try_from(item).ok().and_then(|item| {
            let base = *game.get(&line.base)?;
            let (id, shown) = match (own, line.ball) {
                (Some(own), None) => (own, own),
                (None, Some(id)) => (id, base),
                _ => return None,
            };
            Some((id, shown, ball_row(item, id, base, &line, &types)?))
        });
        let Some((id, shown, mut row)) = made else {
            bad = true;
            continue;
        };
        row[6..8].copy_from_slice(&shown.to_le_bytes());
        rows.insert(id, Some(row));
    }
    if bad {
        left(
            words,
            "balls",
            "Some Poké Balls",
            "eidos leaves these lines out too: a setting the base ball does not have, or no ball number.",
        );
    }
    rows.into_values().flatten().collect()
}

/// The archive of battle effects' particle files.
const PARTICLES: u16 = 6;
/// The buffer the game gives a file.
const BUFFER: u32 = 0x4800;

/// The bytes a particle file plays in, as eidos counts them
/// (sdk/move_anims.c `bw_anim_particle_work`), or `None` for no such file.
fn particle_room(file: &[u8], emitters: u32, particles: u32) -> Option<u32> {
    /// The bytes a resource's flags add to it.
    const PARTS: [(u32, usize); 11] = [
        (8, 0x0C),
        (9, 0x0C),
        (10, 0x08),
        (11, 0x0C),
        (16, 0x14),
        (24, 0x08),
        (25, 0x08),
        (26, 0x10),
        (27, 0x04),
        (28, 0x08),
        (29, 0x10),
    ];
    let half = |at: usize| Some(u16::from_le_bytes([*file.get(at)?, *file.get(at + 1)?]) as u32);
    let mut room = 0x4C + 0x9C * emitters + 0x44 * particles + 0x14 * half(0xA)?;
    let mut at = 0x20;
    for _ in 0..half(8)? {
        file.get(at..at + 0x58)?;
        let flags = half(at)? | half(at + 2)? << 16;
        let set = PARTS.iter().filter(|p| flags >> p.0 & 1 != 0);
        at += 0x58 + set.map(|p| p.1).sum::<usize>();
        room += 0x20 + 8 * (flags >> 24 & 0x3F).count_ones();
    }
    Some(room.next_multiple_of(4).max(BUFFER))
}

/// The project's particle files that play in more than the game gives them.
fn particles(bridge: &Bridge, project: &Project) -> Result<Vec<Vec<u8>>, String> {
    let mut files = project.members(PARTICLES);
    files.extend(project.table_lines("particles").into_keys());
    files.sort_unstable();
    files.dedup();
    let mut rows = Vec::new();
    for index in files {
        let Ok(id) = u16::try_from(index) else {
            continue;
        };
        let limits = particle_limits::get(project, index);
        let member = Member {
            arc: PARTICLES,
            index,
        };
        let Ok(file) = bridge.member(member) else {
            continue;
        };
        let Some(room) = particle_room(&file, limits.emitters, limits.particles) else {
            continue;
        };
        if room == BUFFER && limits == Default::default() {
            continue;
        }
        let mut row = Vec::new();
        for v in [id, limits.emitters as u16, limits.particles as u16, 0] {
            row.extend(v.to_le_bytes());
        }
        row.extend(room.to_le_bytes());
        // The game's record of a system, and the load job.
        row.extend((file.len() as u32 + 0x260 + 0x10).to_le_bytes());
        rows.push(row);
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn balls_have_the_games_numbers() {
        let line = |keys: &[(&str, &str)]| Ball {
            base: 2,
            keys: keys
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            ..Default::default()
        };
        let row = ball_row(700, 26, 2, &line(&[]), &[]).unwrap();
        assert_eq!(row.len(), 44);
        assert_eq!(row[..8], [0xBC, 2, 2, 0, 26, 0, 2, 0]);
        assert_eq!(row[8..12], 0x2000u32.to_le_bytes());
        assert_eq!(row[22..26], [0xFF; 4]);
        let row = ball_row(700, 26, 2, &line(&[("ratio", "2.5")]), &[]).unwrap();
        assert_eq!(row[8..12], 0x2800u32.to_le_bytes());
        // The Ultra Ball has no level, the Net Ball takes a new type.
        assert!(ball_row(700, 26, 2, &line(&[("level", "20")]), &[]).is_none());
        let fairy = ["fairy".to_string()];
        let row = ball_row(700, 26, 6, &line(&[("type", "Fairy")]), &fairy).unwrap();
        assert_eq!(row[16..18], [17, 6]);
    }
}
