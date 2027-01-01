//! The battle music of a trainer.
//!
//! The game picks it by the trainer's class
//! (`ENCEFF_SelectEffectAndBgmForTrainer`, aletheia ov021/enceff.c): a table
//! gives 28 classes a kind, and a kind below 11 has a song in a second
//! table. Every other class plays the common trainer song.
//!
//! The songs of single trainers are one table and one rule on eidos's
//! `encounter.trainer` event, however many trainers have one:
//!
//! ```text
//! tables/trainer_music.txt
//!     default = 0
//!     <trainer> = <sequence number, or the name of a song the mod adds>
//! rules/trainer_music.rule
//!     language 1
//!     rule trainer_music on encounter.trainer
//!         when table.trainer_music[event.trainer_id] != 0
//!         do set event.music table.trainer_music[event.trainer_id]
//! ```
//!
//! A song the mod adds is kept by its name: its number depends on the other
//! sound mods that load first. eidos looks the name up in the sound archive
//! (eidos docs/mod-tables.md, "A song by its name").
//!
//! `rule_text` and `table_text` alone decide that form. A file with any
//! other text is the user's own and is never written over. The eidos that
//! reads the field is in features.json (`FEATURE`).

use std::collections::BTreeMap;

use serde::Serialize;

use crate::bridge::{Bridge, Error, Member};
use crate::code::{CodeImages, Image};
use crate::hackcode::Covered;
use crate::modcode;
use crate::pair::Pair;
use crate::project::{Change, Project};
use crate::tables::{self, BankRef};
use crate::thumb;

pub const EVENT: &str = "encounter.trainer";
/// The writable field of the event that holds the song.
const FIELD: &str = "music";
/// The key of features.json for that field.
pub const FEATURE: &str = "event encounter.trainer music";
/// The name of the table and of the rule.
pub const TABLE: &str = "trainer_music";
pub const TABLE_FILE: &str = "tables/trainer_music.txt";
pub const RULE_FILE: &str = "rules/trainer_music.rule";
const HEADER: &str = "# Written by kenon (Trainers, Battle music).";

const TRAINERS: u16 = 92;
/// SEQ_BGM_VS_TRAINER, the song of every other class.
const COMMON_SONG: u16 = 0x46A;
/// SEQ_BGM_VS_NORAPOKE, what a battle starts with (`BTL_SETUP_Init`).
const WILD_SONG: u16 = 0x468;

/// The game's battle songs, in the order they are offered: the sequence,
/// its name in the sound archive, and what it is called here. Where each
/// name comes from:
/// - 1130 to 1139 and 1145: the class tables above, and 1131 also
///   `BTL_SETUP_ChangeToSubway` (arm9/btl_setup.c);
/// - 1128, 1129, 1140 to 1144: the species in `ENCEFF_SelectEffectAndBgm`
///   (ov021/enceff.c);
/// - 1146: `SEQ_BGM_BATTLEPINCH`, the low HP song of ov094;
/// - 1147: `BTL_CLIENT_StepShowTrainerLine` (ov093/btl_client.c), a Gym
///   Leader's line for the last Pokemon;
/// - 1163, 1164: the host's and the guest's song in ov010/event_ircbattle.c.
pub const BATTLE_SONGS: &[(u16, &str, &str)] = &[
    (1136, "SEQ_BGM_VS_CHAMP", "Champion"),
    (1132, "SEQ_BGM_VS_GYMLEADER", "Gym Leader"),
    (1147, "SEQ_BGM_BATTLESUPERIOR", "Gym Leader's last Pokémon"),
    (1135, "SEQ_BGM_VS_SHITENNO", "Elite Four"),
    (1137, "SEQ_BGM_VS_N", "N"),
    (1138, "SEQ_BGM_VS_N_2", "N, final battle"),
    (1139, "SEQ_BGM_VS_G_CIS", "Ghetsis"),
    (1133, "SEQ_BGM_VS_RIVAL", "Rival"),
    (1134, "SEQ_BGM_VS_PLASMA", "Team Plasma"),
    (1145, "SEQ_BGM_VS_SHIRONA", "Cynthia"),
    (1130, "SEQ_BGM_VS_TRAINER", "Trainer"),
    (1131, "SEQ_BGM_VS_SUBWAY_TRAINER", "Battle Subway"),
    (1140, "SEQ_BGM_VS_SHIN", "Reshiram"),
    (1141, "SEQ_BGM_VS_MU", "Zekrom"),
    (1142, "SEQ_BGM_VS_RAI", "Kyurem"),
    (
        1143,
        "SEQ_BGM_VS_MOVEPOKE",
        "Tornadus, Thundurus and Landorus",
    ),
    (
        1144,
        "SEQ_BGM_VS_SETPOKE",
        "Victini, Cobalion, Terrakion, Virizion and Keldeo",
    ),
    (1129, "SEQ_BGM_VS_TSUYOPOKE", "Strong wild Pokémon"),
    (1128, "SEQ_BGM_VS_NORAPOKE", "Wild Pokémon"),
    (1163, "SEQ_BGM_VS_TRAINER_M", "Infrared battle, host"),
    (1164, "SEQ_BGM_VS_TRAINER_S", "Infrared battle, guest"),
    (1146, "SEQ_BGM_BATTLEPINCH", "Low HP"),
];

/// The rule that plays the songs of the table.
pub fn rule_text() -> String {
    format!(
        "{HEADER}\n\
         language 1\n\
         rule {TABLE} on {EVENT}\n    \
         when table.{TABLE}[event.trainer_id] != 0\n    \
         do set event.{FIELD} table.{TABLE}[event.trainer_id]\n"
    )
}

/// A song as the table keeps it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kept {
    /// One of the game's, by its number.
    Game(u16),
    /// One the mod adds, by its name in the sound archive.
    Added(String),
}

/// An added song's name has no `<mod>:` part: that form is for the `seq`
/// lines of a mod's `sdat.txt`, and `sound_add` puts the song in the mod's
/// whole sound archive.
fn line(trainer: usize, song: &Kept) -> String {
    match song {
        Kept::Game(id) => format!("{trainer} = {id}\n"),
        Kept::Added(name) => format!("{trainer} = {name}\n"),
    }
}

/// Reads a `line` back. `parse` refuses what `line` would write otherwise.
fn read_line(text: &str) -> Option<(usize, Kept)> {
    let (trainer, song) = text.split_once(" = ")?;
    let song = if can_keep(song) {
        Kept::Added(song.into())
    } else {
        Kept::Game(song.parse().ok()?)
    };
    Some((trainer.parse().ok()?, song))
}

/// The longest name eidos reads in a table (sdk/mod_table.c, parse_value).
/// A longer one would keep the whole table from loading.
const NAME_MAX: usize = 129;

/// Whether eidos reads this name of the sound archive in a table.
fn can_keep(name: &str) -> bool {
    name.len() <= NAME_MAX
        && name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
}

/// The table of the songs by trainer. eidos reads it, `parse` reads it back.
pub fn table_text(songs: &BTreeMap<usize, Kept>) -> String {
    let mut out = format!("{HEADER}\n# trainer = song\ndefault = 0\n");
    for (trainer, song) in songs {
        out += &line(*trainer, song);
    }
    out
}

/// The songs of a table kenon wrote. None for any other text.
fn parse(text: &str) -> Option<BTreeMap<usize, Kept>> {
    let text = text.replace("\r\n", "\n");
    let songs = text
        .strip_prefix(&table_text(&BTreeMap::new()))?
        .lines()
        .map(read_line)
        .collect::<Option<_>>()?;
    (table_text(&songs) == text).then_some(songs)
}

/// kenon's table and rule in a mod.
#[derive(Default)]
struct Own {
    /// The songs in force: the table and the rule are both there, declared
    /// and as kenon writes them.
    songs: BTreeMap<usize, Kept>,
    in_force: bool,
    /// The user's own file that is in the way of them.
    blocked: Option<String>,
    /// Another rule reads the table.
    read: bool,
}

fn own(project: &Project) -> Result<Own, Error> {
    let root = &project.root;
    let mut out = Own::default();
    let mut rule = false;
    for r in modcode::list_rules(root).map_err(io)? {
        if !r.exists {
            continue;
        }
        let text = modcode::read_rule(root, &r.path).map_err(io)?;
        if r.path != RULE_FILE {
            out.read |= reads_table(&text);
        } else if text.replace("\r\n", "\n") == rule_text() {
            rule = r.bound.as_deref() == Some(EVENT);
        } else {
            out.blocked = Some(r.path);
        }
    }
    let mut declared = false;
    for t in modcode::list_tables(root).map_err(io)? {
        if t.name == TABLE && t.path == TABLE_FILE {
            declared = true;
        } else if t.name == TABLE || t.path == TABLE_FILE {
            out.blocked.get_or_insert(t.path);
        }
    }
    let file = root.join(TABLE_FILE);
    if file.exists() {
        // Bytes that are no text are not kenon's either.
        match std::fs::read_to_string(&file).ok().and_then(|t| parse(&t)) {
            Some(songs) => {
                out.in_force = rule && declared && out.blocked.is_none();
                if out.in_force {
                    out.songs = songs;
                } else if out.read {
                    // Without kenon's rule it is the table of the other one.
                    out.blocked.get_or_insert(TABLE_FILE.into());
                }
            }
            None => {
                out.blocked.get_or_insert(TABLE_FILE.into());
            }
        }
    }
    Ok(out)
}

/// Whether the code of a rule reads kenon's table.
fn reads_table(text: &str) -> bool {
    let head = format!("table.{TABLE}");
    text.lines()
        .map(|l| l.split('#').next().unwrap_or(""))
        .any(|l| {
            l.match_indices(&head).any(|(at, _)| {
                let next = l[at + head.len()..].chars().next();
                next.is_none_or(|c| !c.is_ascii_alphanumeric() && c != '_')
            })
        })
}

/// What a rule file on `encounter.trainer` that kenon did not write does to
/// a trainer's music.
enum Reach {
    Never,
    /// Its guard names this trainer.
    This,
    /// Its guards are something else: it can.
    Maybe,
}

fn reach(text: &str, trainer: usize) -> Reach {
    let lines: Vec<Vec<&str>> = text
        .lines()
        .map(|l| l.split('#').next().unwrap_or("").split_whitespace())
        .map(Iterator::collect)
        .collect();
    let field = format!("event.{FIELD}");
    if !lines
        .iter()
        .any(|l| matches!(l[..], ["do", "set" | "add" | "sub", f, ..] if f == field))
    {
        return Reach::Never;
    }
    // Every guard must hold, so one that names a trainer settles it.
    for l in &lines {
        if let ["when", "event.trainer_id", "==", id] = l[..] {
            if let Ok(id) = id.parse::<usize>() {
                return if id == trainer {
                    Reach::This
                } else {
                    Reach::Never
                };
            }
        }
    }
    Reach::Maybe
}

/// The rules of a mod, as the choice of one trainer sees them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stored {
    /// The song in kenon's table, by its number now. None too for an added
    /// song that is gone.
    pub song: Option<u16>,
    /// Its name, for a song the mod adds.
    pub added: Option<String>,
    /// A file of the user's in the way of kenon's table or rule: no song can
    /// be saved.
    pub blocked: Option<String>,
    /// The user's own rule for this trainer: kenon leaves the music to it.
    pub own_rule: Option<String>,
    /// The user's rules that set battle music and may reach this trainer.
    pub other_rules: Vec<String>,
}

pub fn stored(bridge: &Bridge, trainer: usize) -> Result<Stored, Error> {
    let Some(project) = bridge.project() else {
        return Ok(Stored::default());
    };
    let own = own(project)?;
    let kept = own.songs.get(&trainer);
    let mut out = Stored {
        song: kept.and_then(|k| number(bridge, k)),
        added: match kept {
            Some(Kept::Added(name)) => Some(name.clone()),
            _ => None,
        },
        blocked: own.blocked,
        ..Stored::default()
    };
    for r in modcode::list_rules(&project.root).map_err(io)? {
        if !r.exists || r.path == RULE_FILE || r.bound.as_deref() != Some(EVENT) {
            continue;
        }
        let text = modcode::read_rule(&project.root, &r.path).map_err(io)?;
        match reach(&text, trainer) {
            Reach::Never => {}
            Reach::This => out.own_rule = Some(r.path),
            Reach::Maybe => out.other_rules.push(r.path),
        }
    }
    Ok(out)
}

/// The first eidos that plays it (features.json).
pub fn needs() -> Option<String> {
    let features = crate::min_eidos::Features::load(None).ok()?;
    features.0.get(FEATURE).map(ToString::to_string)
}

/// The number of a kept song in the open project.
fn number(bridge: &Bridge, song: &Kept) -> Option<u16> {
    match song {
        Kept::Game(id) => Some(*id),
        Kept::Added(name) => {
            let id = bridge.sdat()?.find(crate::sdat::Kind::Seq, name)?;
            u16::try_from(id).ok()
        }
    }
}

/// The song of each trainer that has one, by its number in the open project.
pub(crate) fn numbers(bridge: &Bridge) -> Result<BTreeMap<usize, u16>, Error> {
    let Some(project) = bridge.project() else {
        return Ok(BTreeMap::new());
    };
    let songs = own(project)?.songs;
    let row = |(t, k): (&usize, &Kept)| Some((*t, number(bridge, k)?));
    Ok(songs.iter().filter_map(row).collect())
}

/// Whether kenon's table and rule do their work: they are not the user's.
pub(crate) fn in_force(project: &Project) -> bool {
    own(project).is_ok_and(|o| o.in_force)
}

/// How to keep a song of the open project. None when there is no such song,
/// or an added one has no name of its own to keep it by.
fn keep(bridge: &Bridge, song: u16) -> Option<Kept> {
    let sdat = bridge.sdat()?;
    sdat.seq_record(u32::from(song)).filter(|_| song != 0)?;
    if u32::from(song) < game_songs(bridge) {
        return Some(Kept::Game(song));
    }
    let name = sdat.name(crate::sdat::Kind::Seq, u32::from(song))?;
    let kept = Kept::Added(name.to_string());
    (can_keep(name) && number(bridge, &kept) == Some(song)).then_some(kept)
}

/// How many sequences the game has: the mod's own come after them.
fn game_songs(bridge: &Bridge) -> u32 {
    bridge
        .game()
        .sdat()
        .map_or(u32::MAX, |s| s.count(crate::sdat::Kind::Seq))
}

/// Sets the battle music of a trainer. None is the class's song again. The
/// manifest can change: open the project again after it.
pub fn set(bridge: &Bridge, trainer: usize, song: Option<u16>) -> Result<(), Error> {
    let project = bridge
        .project()
        .ok_or_else(|| Error::Refused("No project is open.".into()))?;
    let Some(song) = song else {
        return remove(bridge, project, trainer);
    };
    let member = Member {
        arc: TRAINERS,
        index: trainer,
    };
    if trainer == 0 || trainer > usize::from(u16::MAX) || bridge.member(member).is_err() {
        return Err(Error::Refused(format!("There is no trainer {trainer}.")));
    }
    let Some(song) = keep(bridge, song) else {
        return Err(Error::Refused(format!("Song {song} cannot be used here.")));
    };
    if let Some(path) = stored(bridge, trainer)?.own_rule {
        return Err(Error::Refused(format!(
            "{path} already sets this trainer's battle music."
        )));
    }
    let mut own = own(project)?;
    refuse_blocked(&own)?;
    own.songs.insert(trainer, song);
    write_table(project, &own.songs)?;
    // The table comes first: eidos refuses a rule whose table is missing.
    // What the checker says of the rule is for the rule editor to show: the
    // checker of an older morphe does not know the field.
    if !own.in_force {
        modcode::write_rule(&project.root, RULE_FILE, &rule_text()).map_err(io)?;
    }
    bridge.invalidate();
    Ok(())
}

/// Takes a trainer out of the table. The rule and the table go with the
/// last one.
fn remove(bridge: &Bridge, project: &Project, trainer: usize) -> Result<(), Error> {
    let mut own = own(project)?;
    refuse_blocked(&own)?;
    if own.songs.remove(&trainer).is_none() {
        return Ok(());
    }
    if own.songs.is_empty() {
        modcode::delete_rule(&project.root, RULE_FILE).map_err(io)?;
    }
    if own.songs.is_empty() && !own.read {
        modcode::delete_table(&project.root, TABLE).map_err(io)?;
    } else {
        write_table(project, &own.songs)?;
    }
    bridge.invalidate();
    Ok(())
}

fn refuse_blocked(own: &Own) -> Result<(), Error> {
    match &own.blocked {
        Some(path) => Err(Error::Refused(format!(
            "{path} was not written by kenon, so battle music cannot be saved."
        ))),
        None => Ok(()),
    }
}

fn write_table(project: &Project, songs: &BTreeMap<usize, Kept>) -> Result<(), Error> {
    let root = &project.root;
    let tables = modcode::list_tables(root).map_err(io)?;
    if !tables.iter().any(|t| t.name == TABLE) {
        // One of kenon's own that lost its manifest line (see `own`).
        let file = root.join(TABLE_FILE);
        if file.exists() {
            std::fs::remove_file(file).map_err(io)?;
        }
        modcode::new_table(root, TABLE).map_err(io)?;
    }
    modcode::write_table(root, TABLE, &table_text(songs)).map_err(io)?;
    Ok(())
}

fn io(e: std::io::Error) -> Error {
    Error::Missing(e.to_string())
}

/// The song each trainer class plays in the game. Empty for a cartridge
/// whose code kenon does not know.
pub fn class_songs(bridge: &Bridge) -> Vec<u16> {
    bridge
        .code()
        .and_then(|code| songs_by_code(code, bridge.pair()))
        .map_or_else(Vec::new, |p| p.songs)
}

/// What the function picks by class.
pub(crate) struct Picked {
    pub songs: Vec<u16>,
    /// How the battle opens.
    pub effects: Vec<u16>,
    /// The code and the data that decide it.
    pub from: Covered,
}

/// The song of each class as the cartridge's own function picks it
/// (`ENCEFF_SelectEffectAndBgmForTrainer`), and the code and data that
/// decide it.
pub(crate) fn songs_by_code(code: &CodeImages, pair: Pair) -> Option<Picked> {
    let (image, function) = code.table_at("fn_trainer_song")?;
    let at = |name| code.table_at(name).map(|t| t.1);
    let (field, kind) = (at("fn_trainer_field")?, at("fn_trainer_kind")?);
    let class_type = at("fn_trainer_type")?;
    let classes = match pair {
        Pair::First => 128,
        Pair::Second => 236,
    };
    let images = [image, Image::Arm9];
    let (effect, song) = (thumb::SCRATCH, thumb::SCRATCH + 4);
    let mut out = Vec::new();
    let mut effects = Vec::new();
    let mut from: Covered = Vec::new();
    for class in 0..classes {
        let mut run = thumb::Run::new(code, &images);
        // what BTL_SETUP_Init puts there first
        run.set_u16(song, WILD_SONG)?;
        run.call(function, [0, 0, effect, song], &|to, _| {
            if to == field {
                // the trainer's record: its class is asked for
                thumb::Call::Answer(class)
            } else if to == kind || to == class_type {
                thumb::Call::Run
            } else {
                // the rest picks the effect, by where the player stands
                thumb::Call::Answer(0)
            }
        })?;
        out.push(run.u16_at(song)?);
        effects.push(run.u16_at(effect)?);
        from.extend(
            run.reads
                .iter()
                .chain(&run.ran)
                .map(|&(i, a, n)| (i, a..a + n)),
        );
    }
    Some(Picked {
        songs: out,
        effects,
        from,
    })
}

/// Gives trainers the songs a ROM hack gives their classes. Returns how many
/// trainers that is.
pub(crate) fn set_by_class(bridge: &Bridge, songs: &[u16]) -> Result<usize, Error> {
    let game = class_songs(bridge);
    let project = bridge
        .project()
        .ok_or_else(|| Error::Refused("No project is open.".into()))?;
    let mut own = own(project)?;
    refuse_blocked(&own)?;
    let mut done = 0;
    // (a hack's new trainers come after the game's)
    let game_trainers = bridge.base_archive(TRAINERS)?.len();
    let trainers = game_trainers.max(project.last_member(TRAINERS).map_or(0, |l| l + 1));
    for trainer in 1..trainers {
        let Some(class) = class_of(bridge, trainer) else {
            continue;
        };
        let (Some(was), Some(is)) = (game.get(class), songs.get(class)) else {
            continue;
        };
        if was == is {
            continue;
        }
        if let Some(song) = keep(bridge, *is) {
            own.songs.insert(trainer, song);
            done += 1;
        }
    }
    if done > 0 {
        write_table(project, &own.songs)?;
        modcode::write_rule(&project.root, RULE_FILE, &rule_text()).map_err(io)?;
        bridge.invalidate();
    }
    Ok(done)
}

/// A song to choose.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Song {
    pub id: u16,
    /// The name in the sound archive.
    pub name: String,
    /// What a battle song is (`BATTLE_SONGS`).
    pub label: Option<String>,
    /// The trainers who have it by their class, when a few classes share it.
    pub trainers: Vec<String>,
    /// Added by the mod.
    pub added: bool,
}

/// Every song: the battle songs, the mod's own, then the rest.
pub fn songs(bridge: &Bridge) -> Result<Vec<Song>, Error> {
    let sdat = bridge
        .sdat()
        .ok_or_else(|| Error::Missing("the ROM has no sound archive".into()))?;
    let game = game_songs(bridge);
    let by_class = class_songs(bridge);
    let names = tables::bank_strings(
        bridge,
        &BankRef {
            archive: 2,
            bank: 190,
        },
    );
    let mut users: BTreeMap<u16, Vec<String>> = BTreeMap::new();
    for (trainer, name) in names.iter().enumerate().skip(1) {
        let Some(&song) = class_of(bridge, trainer).and_then(|c| by_class.get(c)) else {
            continue;
        };
        if song != COMMON_SONG && !name.is_empty() {
            let list = users.entry(song).or_default();
            if !list.contains(name) {
                list.push(name.clone());
            }
        }
    }
    let rank = |s: &Song| {
        BATTLE_SONGS
            .iter()
            .position(|b| b.0 == s.id)
            .unwrap_or(BATTLE_SONGS.len() + usize::from(!s.added))
    };
    let mut out: Vec<Song> = crate::catalog::sounds(&sdat)
        .into_iter()
        .filter(|s| s.group == "music")
        .filter_map(|s| {
            let id = u16::try_from(s.index).ok()?;
            Some(Song {
                id,
                label: BATTLE_SONGS
                    .iter()
                    .find(|b| b.0 == id && b.1 == s.name)
                    .map(|b| b.2.to_string()),
                name: s.name,
                trainers: users.remove(&id).unwrap_or_default(),
                added: s.index >= game,
            })
        })
        .collect();
    out.sort_by_key(|s| (rank(s), s.id));
    Ok(out)
}

fn class_of(bridge: &Bridge, trainer: usize) -> Option<usize> {
    let record = bridge
        .member(Member {
            arc: TRAINERS,
            index: trainer,
        })
        .ok()?;
    record.get(1).map(|&c| usize::from(c))
}

/// A name of the sound archive to read: "SEQ_BGM_MY_THEME" is "My theme".
fn words(name: &str) -> String {
    let words = name.trim_start_matches("SEQ_BGM_").replace('_', " ");
    let mut c: Vec<char> = words.to_lowercase().chars().collect();
    if let Some(first) = c.first_mut() {
        *first = first.to_ascii_uppercase();
    }
    c.into_iter().collect()
}

/// A song's name in a list of changes.
fn title(bridge: &Bridge, song: &Kept) -> String {
    let song = match song {
        Kept::Game(id) => *id,
        Kept::Added(name) => return words(name),
    };
    if let Some(b) = BATTLE_SONGS.iter().find(|b| b.0 == song) {
        return b.2.to_string();
    }
    bridge
        .sdat()
        .and_then(|s| s.name(crate::sdat::Kind::Seq, u32::from(song)).map(words))
        .unwrap_or_else(|| format!("Song {song}"))
}

/// The path one trainer's song has in a list of changes.
pub fn change_path(trainer: usize) -> String {
    format!("{TABLE_FILE}#{trainer}")
}

/// The trainer of a `change_path`.
fn trainer_of(path: &str) -> Option<usize> {
    let n = path.strip_prefix(TABLE_FILE)?.strip_prefix('#')?;
    let trainer = n.parse().ok()?;
    (change_path(trainer) == path).then_some(trainer)
}

/// The changes of a mod with one for each trainer in place of kenon's table
/// and rule. Files that are not kenon's, or not in force, stay as they are.
pub fn split_changes(project: &Project, changes: Vec<Change>) -> Vec<Change> {
    if !changes.iter().any(|c| c.path == TABLE_FILE) {
        return changes;
    }
    let songs = own(project).map(|o| o.songs).unwrap_or_default();
    if songs.is_empty() {
        return changes;
    }
    let mut out = Vec::new();
    for c in changes {
        if c.path == TABLE_FILE {
            out.extend(songs.iter().map(|(&trainer, song)| Change {
                path: change_path(trainer),
                bytes: line(trainer, song).len() as u64,
            }));
        } else if c.path != RULE_FILE {
            out.push(c);
        }
    }
    out
}

/// Undoes the song of the trainer a change path names. False when it names
/// none.
pub fn revert(bridge: &Bridge, path: &str) -> Result<bool, Error> {
    let Some(trainer) = trainer_of(path) else {
        return Ok(false);
    };
    set(bridge, trainer, None)?;
    Ok(true)
}

/// One trainer's song as a change: the trainer, the song of the class and
/// the one chosen. None for a path that is no trainer's.
pub fn describe(bridge: &Bridge, path: &str) -> Option<(String, String, String)> {
    let trainer = trainer_of(path)?;
    let mut own = own(bridge.project()?).ok()?;
    let song = own.songs.remove(&trainer)?;
    let name = tables::entries(bridge, "trainers")
        .ok()
        .and_then(|e| {
            e.iter()
                .find(|e| e.index == trainer)
                .map(|e| e.name.clone())
        })
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| format!("#{trainer}"));
    let old = class_of(bridge, trainer)
        .and_then(|c| class_songs(bridge).get(c).copied())
        .map(|s| title(bridge, &Kept::Game(s)))
        .unwrap_or_default();
    Some((name, old, title(bridge, &song)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_back_only_its_own_text() {
        let songs = BTreeMap::from([
            (12, Kept::Game(1133)),
            (13, Kept::Added("SEQ_BGM_MINE".into())),
            (407, Kept::Game(1136)),
        ]);
        let text = table_text(&songs);
        assert_eq!(parse(&text), Some(songs.clone()));
        assert_eq!(parse(&text.replace('\n', "\r\n")), Some(songs));
        for other in [
            text.replace("default = 0", "default = 1136"),
            text.replace("# Written", "# Edited"),
            text.replace("407 = 1136", "407 = 1136 # Alder"),
            text.replace("407 = 1136", "407 = 0x470"),
            format!("{text}12 = 1134\n"),
            format!("{text}\n# mine\n"),
            format!("{text}# 500 = two words\n"),
            format!("{text}# mine\n"),
            String::new(),
        ] {
            assert_eq!(parse(&other), None, "{other}");
        }
    }

    #[test]
    fn paths_name_one_trainer() {
        assert_eq!(trainer_of(&change_path(12)), Some(12));
        for path in ["#012", "#x", "#", ""] {
            assert_eq!(trainer_of(&format!("{TABLE_FILE}{path}")), None);
        }
        assert_eq!(trainer_of("tables/other.txt#12"), None);
    }

    #[test]
    fn names_agree() {
        assert_eq!(FEATURE, format!("event {EVENT} {FIELD}"));
        assert_eq!(TABLE_FILE, format!("tables/{TABLE}.txt"));
    }

    #[test]
    fn finds_reads_of_the_table() {
        assert!(reads_table(&rule_text()));
        assert!(!reads_table("when table.trainer_music_2[1] == 0"));
        assert!(!reads_table("when badges > 1 # table.trainer_music[1]"));
    }
}
