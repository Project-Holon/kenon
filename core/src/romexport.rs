//! A project as a playable `.nds`: the user's own ROM with the project's
//! files put in, written to a new file. The ROM it reads is never written.
//!
//! Archive members (replaced or added), whole files and text lines go in.
//! The parts eidos adds to the game (its tables, rules, code, settings,
//! further languages) are not carried over yet: each is a [`Note`], shown
//! before anything is written.
//!
//! Where a changed file goes, in this order:
//!
//! 1. Its own place, when it still fits before the next file.
//! 2. The files from the first one that grew are laid out again, in order
//!    and on 0x200 bounds. The room is the free tail of each slot, the space
//!    up to the DSi hash tables, and the space after the DS part (header
//!    0x80).
//!
//! The DSi region (header 0x92, in 0x80000 units) always goes to the end of
//! the image, so all the space before it is for files. The image is doubled
//! when that is not enough (header 0x14). A file cannot go after the DSi
//! region: in DS mode the game refuses every file from there on (aletheia
//! `arm9/fs_proc_rom.c`, `FSi_IsUnreadableRomOffset`), and it stops at a
//! white screen.
//!
//! The tables the game keeps in its code are changed there (`crate::romcode`)
//! and the code is packed again (`crate::blz_pack`):
//!
//! - An overlay gets its new size in the overlay table. A start from the
//!   cartridge does not compare it with its hash (aletheia
//!   `arm9/fs_overlay.c`, `FS_StartOverlay`: only for a boot type other
//!   than 1).
//! - The ARM9 is packed to exactly the size it had, and its first 0x4000
//!   bytes (the secure area, with the start-up code and its table of sizes)
//!   stay as they are. So the header's size (0x2C), the packed end in that
//!   table (ARM9 + 0xFC4) and the secure area's checksum (header 0x6C) stay
//!   true without a change. The game's own check of the ARM9
//!   (`arm9_autoload0_ITCM/os_reset.c`, `OSi_VerifyStaticSegments`) runs on a
//!   reset in DSi mode alone, and there it would stop the game.
//!
//! The file names, the banner, and the DSi binaries, hash tables, hashes and
//! signature keep their bytes. The DSi hash tables cover the DS files, so
//! they no longer describe a changed ROM, and only the signature's owner
//! could sign new ones. A start in DS mode does not read them (aletheia
//! docs/NOTES.md, "DSi digest tables and the TWL signature").
//!
//! Header 0x80 is read by the game: `CARDi_InitRom` (aletheia
//! `arm9/card_rom.c`) loads the 0x88-byte download play signature from that
//! offset. When files are put past it, the bytes there move along.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::{self, File};
use std::io::{self, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Serialize;

use crate::battle_places::{self, Baker};
use crate::bridge::{merge_lines, Bridge};
use crate::code::Image as CodeImage;
use crate::project::{game_versions, Project, LANGUAGES, SCRIPT_TEXT};
use crate::rom::{crc16, Game, Rom};
use crate::rommods::{self, Compiler, ModCode};
use crate::romrules::Rules;
use crate::trainer_picture;
use crate::{
    blz_pack, effscript, fieldscript, lz, narc, reference, romblock, romcode, romdex, romeffects,
    romforms, romgimmicks, romoptions, romrules, romsheets, romstarters, romtables, romtypes, sdat,
    sound_files, species_add, starters, trainer_music,
};

const ALIGN: u64 = 0x200;
/// The largest image the header's capacity byte is raised to: 512 MB.
const LARGEST: u64 = 0x2000_0000;
/// What a battle animation holds at a time.
const PARTICLE_FILES: usize = 16;
/// The files of one Pokemon in the battle sprites (a/0/0/4).
const SPRITE_SET: usize = 20;
const BATTLE_SPRITES: u16 = 4;
const EFFECT_SCRIPTS: [u16; 2] = [66, 67];
const ZONE_HEADERS: u16 = 12;
const OBJECT_CODES: u16 = 48;
const SOUNDS: &str = "wb_sound_data.sdat";

/// What becomes of a part of the project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Fate {
    /// Not in the exported ROM yet.
    Left,
    /// In the ROM; whether the game's code copes with it was not checked.
    Unchecked,
}

/// One thing the user should know before the ROM is written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub fate: Fate,
    pub title: String,
    pub detail: String,
    /// The project's files it is about.
    pub paths: Vec<String>,
}

/// What an export does, or did.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub replaced: usize,
    pub added: usize,
    pub lines: usize,
    pub whole_files: usize,
    /// eidos tables written into the game's code or item records.
    pub tables: usize,
    /// ROM files with other bytes than the game's.
    pub changed_files: usize,
    /// ROM files that sit at another offset.
    pub moved_files: usize,
    pub size: u64,
    pub notes: Vec<Note>,
}

fn word(b: &[u8], at: usize) -> u64 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap()) as u64
}

fn up(v: u64) -> u64 {
    v.div_ceil(ALIGN) * ALIGN
}

/// The parts of a ROM the export needs beyond [`Rom`].
struct Image {
    path: PathBuf,
    rom: Rom,
    file: File,
    header: Vec<u8>,
    len: u64,
    fat_at: u64,
    /// Start and end of each file, by id.
    files: Vec<(u64, u64)>,
    ids: HashMap<String, usize>,
    /// Bytes to change outside the files (the overlay table, the ARM9), by
    /// offset in the ROM.
    patches: Vec<(u64, Vec<u8>)>,
}

impl Image {
    fn open(path: &Path) -> Result<Image, String> {
        let rom = Rom::open(path).map_err(|e| format!("The ROM: {e}"))?;
        if rom.identity.game == Game::Other {
            return Err("The ROM is not Pokémon Black or White.".into());
        }
        let mut file = File::open(path).map_err(|e| format!("The ROM: {e}"))?;
        let len = file.metadata().map_err(|e| e.to_string())?.len();
        let header = read_at(&mut file, 0, 0x1000)?;
        let table = |file: &mut File, at: usize| {
            read_at(file, word(&header, at), word(&header, at + 4) as usize)
        };
        let fat = table(&mut file, 0x48)?;
        let fnt = table(&mut file, 0x40)?;
        let files = fat
            .as_chunks::<8>()
            .0
            .iter()
            .map(|e| (word(e, 0), word(e, 4)))
            .collect();
        Ok(Image {
            path: path.into(),
            ids: file_ids(&fnt).ok_or("The ROM's file names do not read.")?,
            fat_at: word(&header, 0x48),
            rom,
            file,
            header,
            len,
            files,
            patches: Vec::new(),
        })
    }

    fn read(&mut self, id: usize) -> Result<Vec<u8>, String> {
        let (s, e) = self.files[id];
        read_at(&mut self.file, s, (e - s) as usize)
    }

    /// Whether a range holds only filler (0xFF).
    fn is_free(&mut self, from: u64, to: u64) -> Result<bool, String> {
        let mut at = from;
        while at < to.min(self.len) {
            let n = (to.min(self.len) - at).min(1 << 20) as usize;
            if read_at(&mut self.file, at, n)?.iter().any(|&b| b != 0xFF) {
                return Ok(false);
            }
            at += n as u64;
        }
        Ok(true)
    }
}

fn read_at(file: &mut File, at: u64, len: usize) -> Result<Vec<u8>, String> {
    let mut out = vec![0; len];
    file.seek(SeekFrom::Start(at))
        .and_then(|_| file.read_exact(&mut out))
        .map_err(|e| format!("The ROM could not be read: {e}"))?;
    Ok(out)
}

/// The file ids by path, from the file name table (`rom.rs` has its layout).
fn file_ids(fnt: &[u8]) -> Option<HashMap<String, usize>> {
    let u16_at = |at: usize| Some(u16::from_le_bytes([*fnt.get(at)?, *fnt.get(at + 1)?]) as usize);
    let mut out = HashMap::new();
    let dirs = u16_at(6)?;
    let mut work = vec![(0usize, String::new())];
    while let Some((dir, path)) = work.pop() {
        if dir >= dirs || out.len() > 0xFFFF {
            return None;
        }
        let mut at = u16_at(dir * 8)? | u16_at(dir * 8 + 2)? << 16;
        let mut id = u16_at(dir * 8 + 4)?;
        loop {
            let head = *fnt.get(at)?;
            let n = (head & 0x7F) as usize;
            if head == 0 {
                break;
            }
            let name = String::from_utf8_lossy(fnt.get(at + 1..at + 1 + n)?);
            let full = format!("{path}{name}");
            at += 1 + n;
            if head & 0x80 != 0 {
                work.push((u16_at(at)? & 0xFFF, format!("{full}/")));
                at += 2;
            } else {
                out.insert(full, id);
                id += 1;
            }
        }
    }
    Some(out)
}

/// An archive with other members: the header and the name table keep their
/// bytes, members sit on 4-byte bounds with 0xFF between, as the game's do.
fn pack(original: &[u8], members: &[&[u8]]) -> Result<Vec<u8>, String> {
    let bad = || "an archive is laid out in a way kenon does not write".to_string();
    if members.len() > 0xFFFF {
        return Err("an archive holds at most 65535 files".into());
    }
    let head = u16::from_le_bytes([original[0x0C], original[0x0D]]) as usize;
    let mut out = original[..head].to_vec();
    let mut at = head;
    let mut order = Vec::new();
    while at + 8 <= original.len() {
        let size = word(original, at + 4) as usize;
        let chunk = original
            .get(at..at + size)
            .filter(|c| c.len() >= 8)
            .ok_or_else(bad)?;
        order.push(chunk[..4].to_vec());
        match &chunk[..4] {
            b"BTAF" => {
                out.extend_from_slice(b"BTAF");
                out.extend_from_slice(&(12 + members.len() as u32 * 8).to_le_bytes());
                out.extend_from_slice(&(members.len() as u16).to_le_bytes());
                out.extend_from_slice(&chunk[10..12]);
                let mut pos = 0u32;
                for m in members {
                    let end = pos + m.len() as u32;
                    out.extend_from_slice(&pos.to_le_bytes());
                    out.extend_from_slice(&end.to_le_bytes());
                    pos = end.next_multiple_of(4);
                }
            }
            b"GMIF" => {
                let start = out.len();
                out.extend_from_slice(b"GMIF\0\0\0\0");
                for m in members {
                    out.extend_from_slice(m);
                    while !(out.len() - start).is_multiple_of(4) {
                        out.push(0xFF);
                    }
                }
                let size = (out.len() - start) as u32;
                out[start + 4..start + 8].copy_from_slice(&size.to_le_bytes());
            }
            _ => out.extend_from_slice(chunk),
        }
        at += size;
    }
    if order != [b"BTAF", b"BTNF", b"GMIF"] {
        return Err(bad());
    }
    let total = out.len() as u32;
    out[8..12].copy_from_slice(&total.to_le_bytes());
    Ok(out)
}

/// What the project's files are to a ROM.
#[derive(Default)]
struct Sorted {
    /// Members by archive path, each with the file that holds it.
    members: BTreeMap<String, BTreeMap<usize, String>>,
    /// Text line files by archive path and bank, the plain one first.
    lines: BTreeMap<String, BTreeMap<usize, Vec<String>>>,
    whole: Vec<String>,
}

struct Notes(Vec<Note>);

impl Notes {
    /// Adds a note, or its file to the note with the same words.
    fn add(&mut self, fate: Fate, (title, detail): (&str, &str), path: &str) {
        let found = self
            .0
            .iter()
            .position(|n| n.fate == fate && n.title == title && n.detail == detail);
        let i = found.unwrap_or_else(|| {
            self.0.push(Note {
                fate,
                title: title.into(),
                detail: detail.into(),
                paths: Vec::new(),
            });
            self.0.len() - 1
        });
        if !path.is_empty() {
            self.0[i].paths.push(path.into());
        }
    }

    fn left(&mut self, words: (&str, &str), path: &str) {
        self.add(Fate::Left, words, path);
    }

    fn unchecked(&mut self, words: (&str, &str), path: &str) {
        self.add(Fate::Unchecked, words, path);
    }
}

type Words = (&'static str, &'static str);

const CODE: Words = (
    "Code",
    "Only code with its C files in src/ goes into a ROM. This is a finished module for eidos.",
);
const NO_COMPILER: Words = (
    "Code",
    "It is compiled for the DS at the export. Get the compiler on the Code page first.",
);
const RULES: Words = ("Rules", "eidos_mod.txt does not name this file.");
const SETTINGS: Words = ("Mod settings", "No rule in the ROM reads these.");
const OTHER: Words = ("Other files", "The game has no file with this path.");
const TRANSLATIONS: Words = (
    "Translations",
    "The ROM gets the text for its own language.",
);
const WORDS: Words = (
    "Words of rules, settings and the eidos interface",
    "The game has no place for these texts yet.",
);
const TEXTS: Words = ("Texts in strings.txt", "No rule in the ROM shows these.");
const ICON: Words = ("Mod icon", "The ROM keeps the game's icon and title.");
const LARGE_SOUNDS: Words = (
    "Larger sound archive",
    "New or longer sounds need more of the game's sound memory than it sets aside. eidos gives them more.",
);
const WRITTEN: &str = "The ROM shows them in the language the mod is written in.";
const TABLE_DETAIL: &str = "The game has no code for this, and the export does not add it yet.";
const MAIN_PROGRAM: Words = (
    "Changes in the main program",
    "The start-up code and every size stay the game's own. Whether every console and flash card starts it was not checked. Play it as a DS game: in DSi mode the game checks its program after a reset, and would stop.",
);
/// What the game does with files added to an archive (aletheia: the count
/// comes from the archive itself in `ARC_TOOL_SeekMember`, arc_tool.c).
fn added_words(archive: Option<u16>) -> Words {
    match archive {
        // FIELD_NOGRID_MAPPER_LoadData, field_nogrid_mapper.c
        Some(79) => (
            "Files added for rail maps",
            "The game expects the ground settings in the second half of this archive. Added files move that half, so rail maps can break.",
        ),
        // MUSICAL_MCSS_GetArcFileCount, mus_item_draw.c
        Some(45) => (
            "Files added for musical props",
            "The game never takes the last two files of this archive for a prop.",
        ),
        // The iss_*_sys.c files: a byte holds the count.
        Some(132 | 136 | 146 | 147 | 185) => (
            "Files added for sounds of places",
            "The game reads all of them, up to 255 in one archive.",
        ),
        _ => (
            "Files added to the game's archives",
            "The game finds them by their number. Whether the code that uses them has a limit of its own was not checked for every archive.",
        ),
    }
}

/// What an eidos table (`eidos/tables/<name>.txt`) sets, for people.
fn table_title(name: &str) -> String {
    match name {
        "ability_handlers" => "Ability effects",
        "move_handlers" => "Move effects",
        "item_handlers" => "Item effects",
        "trainer_mons" => "Extra settings of trainers' Pokémon",
        "icon_palette" => "Icon colors",
        "item_icons" => "Item icons given to items",
        "machine_moves" => "TM and HM moves",
        "machine_items" => "New TMs",
        "shops" => "Shop stock",
        "move_anims" => "Animations given to moves",
        "cries" => "Cries given to Pokémon",
        "regional_dex" => "Regional Pokédex order",
        "pokedex" => "Pokédex settings",
        "type_chart" => "Type matchups",
        "types" => "Type settings",
        "item_heal" => "Healing amounts",
        "move_kinds" => "Kinds of move",
        "wild_forms" => "Forms of wild Pokémon",
        "balls" => "Poké Balls",
        "text_from" => "Sentences of new moves and items in other languages",
        "overworld" => "Overworld sprites set by picture",
        "followers" => "Following Pokémon",
        "particles" => "Particle limits",
        "mega" => "Mega Evolution",
        "z_moves" => "Z-Moves",
        "max_moves" => "Max Moves",
        "tera" => "Terastallization",
        "gimmick_items" => "Tera Shards and other gimmick items",
        _ => return format!("eidos table {name}"),
    }
    .into()
}

/// Sorts a file under an archive's folder: a member, a text line file, or
/// neither. The names are eidos's (sdk/vfs_narc.c, `member_index`).
fn sort_member(s: &mut Sorted, notes: &mut Notes, arc: &str, path: &str, name: &str, lang: &str) {
    if let Some(stem) = name.strip_suffix(".msg") {
        let (bank, own) = stem.split_once('.').unwrap_or((stem, ""));
        if let Ok(bank) = bank.parse::<usize>() {
            if matches!(arc, "a/0/0/2" | "a/0/0/3") {
                if own.is_empty() || own == lang {
                    let files = s.lines.entry(arc.into()).or_default();
                    let files = files.entry(bank).or_default();
                    files.push(path.into());
                    files.sort_by_key(|p| p.matches('.').count());
                    return;
                }
                if LANGUAGES.contains(&own) {
                    return notes.left(TRANSLATIONS, path);
                }
            }
        }
    }
    let (stem, ext) = name.split_once('.').unwrap_or((name, ""));
    let digits = !stem.is_empty() && stem.bytes().all(|b| b.is_ascii_digit());
    match stem.parse::<usize>() {
        Ok(i) if digits && !ext.contains('.') && ext != "msg" => {
            let members = s.members.entry(arc.into()).or_default();
            members.insert(i, path.into());
        }
        _ => notes.left(OTHER, path),
    }
}

/// strings.txt or a language's strings.fr.txt.
fn is_strings(name: &str) -> bool {
    name.starts_with("strings.") && name.ends_with(".txt")
}

/// Sorts every file and manifest line of the project.
fn sort(
    project: &Project,
    image: &Image,
    rules: &Rules,
    notes: &mut Notes,
    // The mod has C files, and they are compiled.
    (coded, compiled): (bool, bool),
) -> Result<Sorted, String> {
    let mut s = Sorted::default();
    let lang = reference::language_of(&image.rom).unwrap_or("");
    let m = &project.manifest;
    if !m.game.is_empty() {
        let black = image.rom.identity.game == Game::Black;
        let (mine, other) = if black {
            ("black", "White")
        } else {
            ("white", "Black")
        };
        if !game_versions(&m.game)?.contains(&mine) {
            return Err(format!(
                "This project is for Pokémon {other}. Open that ROM to export it."
            ));
        }
    }
    let mut named: HashMap<String, Words> = HashMap::new();
    // Trainers' songs are a table and a rule in eidos, and in our code here.
    // The starter screen's rule becomes three numbers.
    let songs = trainer_music::in_force(project);
    let starters = starters::own_rule(project).is_some();
    let in_code = |file: &str| {
        (songs && [trainer_music::TABLE_FILE, trainer_music::RULE_FILE].contains(&file))
            || (starters && file == starters::RULE_FILE)
            || rules.done.iter().any(|f| f == file)
            || rules.used_files.iter().any(|f| f == file)
    };
    for (file, why) in &rules.left {
        notes.left(("Rules", why), file);
    }
    for label in &rules.unread {
        notes.left(SETTINGS, label);
    }
    if !rules.shown.is_empty() {
        for key in &rules.unshown {
            notes.left(TEXTS, key);
        }
    }
    let mut settings = String::new();
    let mut written = "en".to_string();
    for line in &m.other {
        let Some((key, value)) = line.split('#').next().unwrap_or("").split_once('=') else {
            continue;
        };
        let (key, value) = (key.trim(), value.trim());
        // `rule = <event> <file>`; the others name their file alone.
        let file = value.split_whitespace().last().unwrap_or("").to_string();
        if in_code(&file) {
            continue;
        }
        let words = match key {
            // What the mod is made for, not something it does.
            "eidos" => continue,
            "lang" => {
                written = file;
                continue;
            }
            // Go into the game's code (`crate::romblock`).
            "limit.species" | "limit.moves" | "limit.items" | "limit.types" => continue,
            // The C files are what counts.
            "code" | "state" if coded => continue,
            "code" | "override" | "state" => CODE,
            // In our code, or noted above.
            "rule" => continue,
            "settings" => {
                settings = file;
                continue;
            }
            "subscribe" => CODE,
            _ => {
                notes.left(
                    (
                        "Other mod lines",
                        "The ROM has no place for these lines of eidos_mod.txt.",
                    ),
                    key,
                );
                continue;
            }
        };
        notes.left(words, "");
        named.insert(file, words);
    }
    for c in project.changes() {
        let path = c.path.as_str();
        let parts: Vec<&str> = path.split('/').collect();
        let name = parts[parts.len() - 1];
        let noted = path == settings || rules.left.iter().any(|(f, _)| f == path);
        if name.ends_with(SCRIPT_TEXT) || path == "kenon_maps.txt" || in_code(path) || noted {
            // kenon's own notes: the script or map itself is another file.
            continue;
        }
        let ext = name.rsplit_once('.').map_or("", |x| x.1);
        let arc = parts[..parts.len() - 1].join("/");
        let table = path
            .strip_prefix("eidos/tables/")
            .and_then(|t| t.strip_suffix(".txt"));
        if image.ids.contains_key(path) {
            s.whole.push(path.into());
        } else if arc.starts_with("a/") && image.ids.contains_key(&arc) {
            sort_member(&mut s, notes, &arc, path, name, lang);
        } else if arc == SOUNDS && !image.ids.contains_key(path) {
            // Goes into the sound archive (`sounds`).
        } else if table.is_some_and(|t| romcode::TABLES.contains(&t)) {
            // Goes into the code, or is noted there (`put_code`).
        } else if table == Some("text_from") {
            // The mod's own lines go into the ROM, in the language they are
            // written in.
            if written != lang {
                notes.left((&table_title("text_from"), WRITTEN), path);
            }
        } else if let Some(t) = table {
            notes.left((&table_title(t), TABLE_DETAIL), path);
        } else if path.starts_with(crate::followers::SPRITES) {
            notes.left((&table_title("followers"), TABLE_DETAIL), path);
        } else if path.starts_with("eidos/sprites/") {
            notes.left((&table_title("overworld"), TABLE_DETAIL), path);
        } else if let Some(words) = named.get(path) {
            notes.left(*words, path);
        } else if ext == "rule" {
            notes.left(RULES, path);
        } else if matches!(ext, "wasm" | "c" | "h" | "dll" | "so" | "dylib") {
            if !coded {
                notes.left(CODE, path);
            } else if !compiled {
                notes.left(NO_COMPILER, path);
            }
        } else if !rules.shown.is_empty() && arc.is_empty() && is_strings(name) {
            // The rules' texts are in; the unused ones are noted above.
            let own = ["strings.txt".to_string(), format!("strings.{lang}.txt")];
            if !own.contains(&name.to_string()) {
                notes.left(TRANSLATIONS, path);
            }
        } else if ext == "txt" && (name.starts_with("strings") || name.starts_with("ui_text")) {
            notes.left(WORDS, path);
        } else if parts.len() == 1 && m.icon.is_some() && matches!(ext, "png" | "gif") {
            notes.left(ICON, path);
        } else {
            notes.left(OTHER, path);
        }
    }
    Ok(s)
}

/// Why the game's own code cannot take a member, when it holds something
/// eidos added.
fn needs_eidos(arc: Option<u16>, stored: &[u8], commands: bool) -> Option<&'static str> {
    let id = arc?;
    let plain = lz::decompress_if_compressed(stored);
    if id == fieldscript::ARCHIVE && !commands && fieldscript::uses_mod_commands(&plain) {
        return Some("Map scripts with a mod's commands");
    }
    None
}

fn arc_id(path: &str) -> Option<u16> {
    let mut n = 0;
    for p in path.strip_prefix("a/")?.split('/') {
        n = n * 10 + p.parse::<u16>().ok().filter(|&d| d < 10)?;
    }
    Some(n)
}

/// The level-up lists, pairs of move and level.
const LEVEL_UP: u16 = 18;

/// The files the export changes, by id.
type Files = BTreeMap<usize, Vec<u8>>;

/// Puts the changed code images into the ROM's places for them. Gives the
/// tables of those that have no room, an error when our code (`ours`) needs
/// them.
fn put_code(
    image: &mut Image,
    images: Vec<(CodeImage, Vec<u8>, Vec<&'static str>)>,
    files: &mut Files,
    ours: bool,
) -> Result<Vec<&'static str>, String> {
    let mut left = Vec::new();
    for (which, bytes, tables) in images {
        let packed = match which {
            CodeImage::Arm9 => {
                let (at, size) = (word(&image.header, 0x20), word(&image.header, 0x2C));
                let packed = blz_pack::compress_to(&bytes, romcode::SECURE, size as usize);
                if let Some(p) = &packed {
                    image.patches.push((at, p.clone()));
                }
                packed
            }
            CodeImage::Overlay(n) => {
                let entry_at = word(&image.header, 0x50) + n as u64 * 32;
                let entry = read_at(&mut image.file, entry_at, 32)?;
                let id = word(&entry, 24) as usize;
                if word(&entry, 28) >> 24 & 1 == 0 {
                    // The game keeps this one unpacked, and it has the same size.
                    files.insert(id, bytes);
                    continue;
                }
                // One that outgrows its place goes behind the files (`place_files`).
                let packed = blz_pack::compress(&bytes);
                let size = packed.len() as u32 | (entry[31] as u32) << 24;
                let size = size.to_le_bytes().to_vec();
                image.patches.push((entry_at + 28, size));
                files.insert(id, packed.clone());
                Some(packed)
            }
        };
        match packed {
            Some(p) if crate::blz::decompress(&p).is_ok_and(|b| b == bytes) => {}
            Some(_) => return Err("The game's code could not be packed.".into()),
            None if ours => {
                return Err("The changed game code does not fit in its place in the ROM.".into());
            }
            None => left.extend(tables),
        }
    }
    Ok(left)
}

/// The Pokedex's files, when the project adds species or changes what the
/// Pokedex says of the game's.
fn dex_files(bridge: &Bridge, project: &Project) -> Result<Option<romdex::Dex>, String> {
    if !needs_dex(project) {
        return Ok(None);
    }
    romdex::make(bridge, project, romblock::last(project, "species")).map(Some)
}

fn needs_dex(project: &Project) -> bool {
    let has = |t: &str| project.root.join(romcode::path(t)).is_file();
    romblock::last(project, "species") >= species_add::FIRST_NEW
        || has("regional_dex")
        || has("pokedex")
}

/// The project's sounds in their own files go into the sound archive. Gives
/// the new ones' numbers by name.
fn sounds(
    image: &mut Image,
    project: &Project,
    files: &mut Files,
    report: &mut Report,
    notes: &mut Notes,
) -> Result<BTreeMap<String, u32>, String> {
    if !sound_files::has(project) {
        return Ok(BTreeMap::new());
    }
    let id = image.ids[SOUNDS];
    let old = sdat::Sdat::parse(image.read(id)?).map_err(|e| format!("{SOUNDS}: {e}"))?;
    let new = sound_files::of(&old, project)?;
    if !new.wrong.is_empty() {
        let title = "Lines of sdat.txt";
        notes.left((title, &new.wrong.join(", ")), "");
    }
    if !new.large.is_empty() {
        let detail = format!("The DS has no room to play them: {}.", new.large.join(", "));
        notes.left(("Long sound effects", &detail), "");
    }
    if new.bytes != old.bytes() {
        report.whole_files += 1;
        notes.unchecked(LARGE_SOUNDS, SOUNDS);
        files.insert(id, new.bytes);
    }
    Ok(new.named)
}

/// The game with the project's changes.
fn changed(rom: &Path, project: &Project) -> Result<Bridge, String> {
    let rom = Rom::open(rom).map_err(|e| format!("The ROM: {e}"))?;
    let project = Project::open(&project.root).map_err(|e| e.to_string())?;
    Ok(Bridge::new(rom).with_project(Some(Arc::new(project))))
}

fn build(
    image: &mut Image,
    project: &Project,
    compiler: Option<Compiler>,
    baker: Option<Baker>,
) -> Result<(Files, Report), String> {
    let mut notes = Notes(Vec::new());
    let mut report = Report::default();
    let coded = rommods::has_code(project);
    let compiler = compiler.filter(|_| coded);
    let language = reference::language_of(&image.rom).unwrap_or("");
    let mut rules = romrules::read(project, language, compiler.is_some())?;
    let mods = match compiler {
        Some(compiler) => {
            let game = &image.rom.identity.game_code;
            let named = |all: &[(String, u32)]| all.to_vec();
            let (settings, tables) = (named(&rules.setting_names), named(&rules.table_names));
            Some(ModCode::build(project, game, compiler, &settings, &tables)?)
        }
        None => None,
    };
    if let Some(mods) = &mods {
        let missing = mods.missing().join(", ");
        if !missing.is_empty() {
            let title = "Calls of the mod's code that do nothing in a ROM";
            notes.left((title, &missing), "");
        }
    }
    let commands = mods.is_some();
    let sorted = sort(project, image, &rules, &mut notes, (coded, commands))?;
    let mut files = Files::new();
    let bridge = changed(&image.path, project)?;
    rules.lines(|| {
        let last = romblock::last(project, "species").max(species_add::FIRST_NEW - 1);
        let line = |species| romtables::evolves_to(&bridge, species);
        (0..=last).map(line).collect()
    });
    let types = romtypes::make(&bridge, project)?;
    let code = romcode::apply(&image.rom, project, &bridge, &rules, types.as_ref(), mods)?;
    let ours = !code.blocks.is_empty();
    for block in code.blocks {
        let entry_at = word(&image.header, 0x50) + block.slot * 32;
        let entry = read_at(&mut image.file, entry_at, 32)?;
        let (id, entry) = block.entry(&entry)?;
        image.patches.push((entry_at, entry));
        files.insert(id, block.bytes);
    }
    let main = code.images.iter().any(|i| i.0 == CodeImage::Arm9);
    report.tables = code.images.iter().map(|i| i.2.len()).sum();
    for table in put_code(image, code.images, &mut files, ours)? {
        report.tables -= 1;
        let detail = "There is no room for it in the game's code.";
        notes.left((&table_title(table), detail), &romcode::path(table));
    }
    if main && !image.patches.is_empty() {
        notes.unchecked(MAIN_PROGRAM, "");
    }
    for w in &code.words {
        let fate = if w.left { Fate::Left } else { Fate::Unchecked };
        let path = if w.table.is_empty() {
            String::new()
        } else {
            romcode::path(w.table)
        };
        notes.add(fate, (&w.title, &w.detail), &path);
    }
    // Healing amounts, by item: they belong in the item's record.
    let mut heals: BTreeMap<usize, Vec<(usize, u8)>> = BTreeMap::new();
    for (item, at, byte) in code.items {
        heals.entry(item).or_default().push((at, byte));
    }
    let items = "a/0/2/4".to_string();
    let mut larger = Vec::new();
    let read = |path: &str| fs::read(project.root.join(path)).map_err(|e| format!("{path}: {e}"));

    for path in &sorted.whole {
        let id = image.ids[path];
        let (old, new) = (image.read(id)?, read(path)?);
        report.whole_files += 1;
        if new.len() > old.len() {
            if path == SOUNDS {
                notes.unchecked(LARGE_SOUNDS, path);
            } else {
                larger.push(path.clone());
            }
        }
        let count = |b: &[u8]| narc::Narc::parse(b.to_vec()).ok().map(|n| n.len());
        if let (Some(a), Some(b)) = (count(&old), count(&new)) {
            if b > a {
                notes.unchecked(added_words(arc_id(path)), path);
            }
        }
        if old != new {
            files.insert(id, new);
        }
    }

    let mut arcs: BTreeSet<&String> = sorted.members.keys().chain(sorted.lines.keys()).collect();
    if !heals.is_empty() {
        arcs.insert(&items);
    }
    let mut messages: BTreeMap<usize, Vec<&romeffects::Message>> = BTreeMap::new();
    for message in &code.messages {
        messages.entry(message.0).or_default().push(message);
    }
    let texts = types.is_some() || !messages.is_empty() || needs_dex(project);
    if texts && reference::language_of(&image.rom).is_none() {
        return Err("This is a Japanese ROM. Its text files are in another order, so kenon cannot export new Pokémon, types or battle messages to it.".into());
    }
    let dex = dex_files(&bridge, project)?;
    let mut made: BTreeMap<String, BTreeMap<usize, &Vec<u8>>> = BTreeMap::new();
    if !messages.is_empty() {
        made.entry(romcode::arc_path(romdex::TEXTS)).or_default();
    }
    if let Some(dex) = &dex {
        made.entry(romcode::arc_path(romdex::TEXTS)).or_default();
        for (arc, index, bytes) in &dex.members {
            let files = made.entry(romcode::arc_path(*arc)).or_default();
            files.insert(*index, bytes);
        }
    }
    if let Some(types) = &types {
        made.entry(romcode::arc_path(romdex::TEXTS)).or_default();
        for (arc, index, bytes) in &types.members {
            let files = made.entry(romcode::arc_path(*arc)).or_default();
            files.insert(*index, bytes);
        }
    }
    let places = match baker.filter(|_| romoptions::real_maps(project)) {
        Some(baker) => {
            let first = bridge.member_count(battle_places::ARCHIVE);
            Some(battle_places::make(
                &bridge,
                baker,
                first.map_err(|e| e.to_string())?,
            )?)
        }
        None => None,
    };
    if romoptions::real_maps(project) {
        let title = "Battles on the real map";
        let detail = "Black City and White Forest keep the game's own scenery: their buildings depend on the save.";
        notes.left((title, detail), "");
    }
    if let Some(places) = &places {
        let files = made
            .entry(romcode::arc_path(battle_places::ARCHIVE))
            .or_default();
        files.extend(places.members.iter().map(|(i, bytes)| (*i, bytes)));
        for (why, zones) in &places.left {
            let detail =
                format!("Zones {zones} keep the game's own scenery in some places: {why}.");
            notes.left(("Battles on the real map", &detail), "");
        }
        for (why, zones) in &places.moved {
            let detail =
                format!("Some battles in zones {zones} use the next spot of the same area: {why}.");
            notes.left(("Battles on the real map", &detail), "");
        }
    }
    let sounds = sounds(image, project, &mut files, &mut report, &mut notes)?;
    let mut silent = Vec::new();
    // A ROM in Japanese has its text files in another order.
    let texts = reference::language_of(&image.rom).is_some();
    let starters = romstarters::make(&bridge, project, texts)?;
    for (index, bytes) in &starters.members {
        let files = made
            .entry(romcode::arc_path(romstarters::SCREEN))
            .or_default();
        files.insert(*index, bytes);
    }
    if !starters.lines.is_empty() {
        made.entry(romcode::arc_path(romstarters::STORY))
            .or_default();
    }
    arcs.extend(made.keys());
    let mut species = BTreeMap::new();
    let records = sorted
        .members
        .get(&romcode::arc_path(species_add::STATS_ARC));
    for (&i, path) in records.into_iter().flatten() {
        species.insert(i, read(path)?);
    }
    // The sprites come before the records.
    let mut form_pictures = romforms::numbers(&species, &mut Vec::new());
    let sprites = romcode::arc_path(BATTLE_SPRITES);
    if !form_pictures.is_empty() {
        arcs.insert(&sprites);
    }
    for arc in arcs {
        let id = image.ids[arc];
        let number = arc_id(arc);
        let original = image.read(id)?;
        let base = narc::Narc::parse(original.clone())
            .map_err(|e| format!("{arc} cannot take single files: {e}"))?;
        // Rebuilt from its own members, an archive must give its own bytes.
        let same: Vec<&[u8]> = base.iter_raw().collect();
        if pack(&original, &same)? != original {
            return Err(format!(
                "{arc}: kenon cannot rebuild this archive byte for byte."
            ));
        }
        let mut members: Vec<Vec<u8>> = base.iter_raw().map(<[u8]>::to_vec).collect();
        let mut mine: BTreeMap<usize, (Vec<u8>, &String)> = BTreeMap::new();
        for (&i, path) in sorted.members.get(arc).into_iter().flatten() {
            mine.insert(i, (read(path)?, path));
        }
        if let (Some(table), Some(OBJECT_CODES)) = (&code.characters, number) {
            if let Some(row) = mine.get_mut(&0) {
                row.0.clone_from(table);
            }
        }
        if number.is_some_and(|n| EFFECT_SCRIPTS.contains(&n)) {
            let changes = romgimmicks::on(project);
            for (bytes, path) in mine.values_mut() {
                let plain = lz::decompress_if_compressed(bytes);
                let mut particles = effscript::particle_keys(&plain);
                particles.sort_unstable();
                particles.dedup();
                let script = effscript::for_rom(&plain, &sounds, changes, &mut silent);
                if let Some(script) = script.map_err(|e| format!("{path}: {e}"))? {
                    *bytes = script;
                }
                if particles.len() > PARTICLE_FILES {
                    notes.unchecked(
                        (
                            "Animations with more than 16 particle files",
                            "The game holds 16 at a time. The ones after them do not play until the animation removes others.",
                        ),
                        path,
                    );
                }
            }
        }
        if number == Some(LEVEL_UP) {
            // The game reads a list into room for 25 moves and the end mark.
            for (bytes, path) in mine.values_mut() {
                let most = 4 * (crate::tables::GAME_LEVEL_MOVES + 1);
                if bytes.len() > most {
                    bytes.drain(..bytes.len() - most);
                    notes.unchecked(
                        (
                            "Level-up lists over 25 moves",
                            "The game's lists hold 25. The first moves of longer ones are left out.",
                        ),
                        path,
                    );
                }
            }
        }
        // A file the game cannot use yet: the game's own stays.
        let mut keep: BTreeMap<usize, &str> = BTreeMap::new();
        for (&i, (bytes, path)) in &mine {
            let Some(why) = needs_eidos(number, bytes, commands) else {
                continue;
            };
            if i >= base.len() {
                notes.unchecked(
                    (
                        why,
                        "The game cannot use them yet, and has no files of its own there. Do not use them anywhere a player can reach.",
                    ),
                    path,
                );
            } else {
                keep.insert(i, why);
            }
        }
        if number == Some(trainer_picture::ARC) {
            // The game loads one page of a sheet. A trainer's files go
            // together: the game's own eight stay.
            let long = mine
                .iter()
                .filter(|(i, (bytes, _))| {
                    *i % trainer_picture::PER == 1 && crate::flipbook::is_long(bytes)
                })
                .map(|(i, _)| i / trainer_picture::PER);
            for graphic in long {
                let first = graphic * trainer_picture::PER;
                for i in first..first + trainer_picture::PER {
                    keep.insert(i, "Trainer animations with many frames");
                }
            }
        }
        for (i, (bytes, path)) in mine {
            if let Some(why) = keep.get(&i) {
                notes.left(
                    (
                        why,
                        "The game cannot use them yet. The ROM keeps the game's own files there.",
                    ),
                    path,
                );
                continue;
            }
            if i < base.len() {
                report.replaced += 1;
                let size = |b: &[u8]| lz::decompress_if_compressed(b).len();
                let grew = size(&bytes) > size(&members[i]);
                if grew && number == Some(ZONE_HEADERS) && i == 0 {
                    notes.unchecked(
                        (
                            "New maps",
                            "The game reads a new map's settings like any other. Wireless features between players skip new maps. Not tried on a console.",
                        ),
                        path,
                    );
                } else if grew && number == Some(OBJECT_CODES) {
                    let words = if code.characters.is_some() {
                        "The game's lookup is changed to find them. It was tested on the PC with every code, not on a console."
                    } else {
                        "The game's lookup does not know their codes, so it shows another character."
                    };
                    notes.unchecked(("New overworld characters", words), path);
                } else if grew {
                    larger.push(path.clone());
                }
            } else {
                report.added += 1;
                notes.unchecked(added_words(number), path);
                if i >= members.len() {
                    // Numbers nobody fills are empty files, as in eidos.
                    members.resize(i + 1, Vec::new());
                }
            }
            members[i] = bytes;
        }
        if number == Some(BATTLE_SPRITES) {
            form_pictures = romforms::numbers(&species, &mut members);
            let raw = |i: usize| base.iter_raw().nth(i).map(<[u8]>::to_vec);
            for set in 0..members.len() / SPRITE_SET {
                if !romsheets::paged(&members, set) {
                    continue;
                }
                if let Err(why) = romsheets::split(&mut members, set) {
                    // The whole set, whose parts fit each other. A new one
                    // looks like the first, which is no Pokemon's.
                    let own = members.iter_mut().enumerate();
                    for (i, file) in own.skip(set * SPRITE_SET).take(SPRITE_SET) {
                        let first = i % SPRITE_SET;
                        let own = raw(i).or_else(|| raw(first));
                        *file = own.unwrap_or_default();
                    }
                    let detail = format!("The ROM keeps the game's own files there: {why}.");
                    let path = format!("{arc}/{}", set * SPRITE_SET);
                    notes.left(("Battle sprites with long sheets", &detail), &path);
                }
            }
        }
        if number == Some(species_add::STATS_ARC) {
            for (&i, &picture) in &form_pictures {
                romforms::set(&mut members[i], picture);
            }
        }
        if *arc == items {
            let mut set = false;
            for (&item, bytes) in &heals {
                let record = members.get_mut(item);
                let Some(record) = record.filter(|r| r.len() > crate::item_heal::HP_BYTE) else {
                    continue;
                };
                for &(at, byte) in bytes {
                    record[at] = byte;
                    set = true;
                }
            }
            report.tables += set as usize;
        }
        for (&index, &bytes) in made.get(arc).into_iter().flatten() {
            members.resize(members.len().max(index + 1), Vec::new());
            members[index].clone_from(bytes);
        }
        for (&bank, paths) in sorted.lines.get(arc).into_iter().flatten() {
            let Some(stored) = members.get(bank).filter(|m| !m.is_empty()).cloned() else {
                notes.left(
                    (
                        "Lines of a missing text file",
                        "Neither the game nor the project has the file these lines belong to.",
                    ),
                    &paths[0],
                );
                continue;
            };
            let kind = lz::sniff(&stored).filter(|_| lz::decompress(&stored).is_ok());
            let mut text = lz::decompress_if_compressed(&stored).into_owned();
            for path in paths {
                let name = path.rsplit('/').next().unwrap_or("");
                let lang = name.split('.').nth(1).filter(|l| *l != "msg");
                for (n, line) in project.msg_lines_in(number.unwrap_or(0), bank, lang) {
                    // One at a time: a line that does not read is named.
                    text = merge_lines(&text, &[(n, line)].into())
                        .map_err(|e| format!("{path}, line {n}: {e}"))?;
                    report.lines += 1;
                }
            }
            members[bank] = match kind {
                Some((k, _)) => lz::compress(k, &text),
                None => text,
            };
        }
        if number == Some(romstarters::STORY) && !starters.lines.is_empty() {
            let stored = &members[romstarters::BANK];
            let kind = lz::sniff(stored).filter(|_| lz::decompress(stored).is_ok());
            let text = merge_lines(&lz::decompress_if_compressed(stored), &starters.lines)
                .map_err(|e| format!("The starter screen's lines: {e}"))?;
            members[romstarters::BANK] = match kind {
                Some((k, _)) => lz::compress(k, &text),
                None => text,
            };
        }
        for (&bank, lines) in messages.iter().filter(|_| number == Some(romdex::TEXTS)) {
            members[bank] = romeffects::add(&members[bank], lines)?;
        }
        if let (Some(dex), Some(romdex::TEXTS)) = (&dex, number) {
            for bank in species_add::DEX_BANKS {
                members[bank] = dex.lines(&members[bank])?;
            }
        }
        if let (Some(types), Some(romdex::TEXTS)) = (&types, number) {
            members[romtypes::SEARCH] =
                types.search_lines(&members[romtypes::SEARCH], &members[romtypes::NAMES])?;
        }
        let refs: Vec<&[u8]> = members.iter().map(Vec::as_slice).collect();
        let new = pack(&original, &refs).map_err(|e| format!("{arc}: {e}"))?;
        if new != original {
            files.insert(id, new);
        }
    }
    if !silent.is_empty() {
        silent.sort();
        silent.dedup();
        let detail = format!("sdat.txt has no {}.", silent.join(", "));
        notes.left(("Sounds of move animations", &detail), "");
    }
    for path in larger {
        notes.unchecked(
            (
                "Files larger than the game's own",
                "They may need more memory than the game sets aside on a DS.",
            ),
            &path,
        );
    }
    report.changed_files = files.len();
    notes.0.sort_by_key(|n| n.fate);
    report.notes = notes.0;
    Ok((files, report))
}

/// Where the files go.
struct Placed {
    /// Start and size by file id, for the files that are written.
    at: BTreeMap<usize, (u64, u64)>,
    /// The header's end of the DS part (0x80) and of the image (0x210).
    used: u64,
    total: u64,
    len: u64,
    /// How far the DSi region moves up.
    dsi: u64,
}

/// The unit of the DSi region's start (header 0x90 and 0x92).
const DSI_UNIT: u64 = 0x8_0000;
/// Header words that say where the parts of the DSi region are: the two
/// programs, what the hash tables cover of it, and the coded parts.
const DSI_PLACES: [usize; 5] = [0x1C0, 0x1D0, 0x1E8, 0x220, 0x228];

fn dsi_start(header: &[u8]) -> u64 {
    u16::from_le_bytes([header[0x92], header[0x93]]) as u64 * DSI_UNIT
}

fn place(image: &mut Image, files: &Files) -> Result<Placed, String> {
    let mut out = place_files(image, files)?;
    if files.is_empty() && image.patches.is_empty() {
        // Nothing changed: the same ROM, byte for byte.
        out.len = image.len;
        return Ok(out);
    }
    let h = &image.header;
    let (used, total, start) = (word(h, 0x80), word(h, 0x210), dsi_start(h));
    if start < used || total < start {
        return Err("The ROM's header does not read.".into());
    }
    if total > image.len {
        return Err("The ROM is cut short: its DSi part is missing.".into());
    }
    if image.len > out.len
        || !image.is_free(up(used) + ALIGN, start)?
        || !image.is_free(up(total), image.len)?
    {
        return Err("The ROM has other data after the game's.".into());
    }
    let size = total - start;
    let room = size.next_multiple_of(DSI_UNIT);
    while up(out.used) + ALIGN + room > out.len {
        out.len *= 2;
    }
    if out.len > LARGEST {
        return Err("The project's files do not fit on the largest DS cartridge (512 MB).".into());
    }
    out.dsi = out.len - room - start;
    out.total = total + out.dsi;
    Ok(out)
}

/// The size of the cartridge, which a cut ROM file does not have.
fn capacity(header: &[u8]) -> u64 {
    0x2_0000 << header[0x14].min(15)
}

/// The files alone: `place` puts the DSi region behind them.
fn place_files(image: &Image, files: &Files) -> Result<Placed, String> {
    let h = &image.header;
    let (used, total) = (word(h, 0x80), word(h, 0x210));
    let mut out = Placed {
        at: BTreeMap::new(),
        used,
        total,
        len: capacity(h),
        dsi: 0,
    };
    let mut order: Vec<usize> = image.ids.values().copied().collect();
    order.sort_by_key(|&id| image.files[id]);
    let last_end = image.files.iter().map(|f| f.1).max().unwrap_or(0);
    // The first thing after the last file: a DSi table, or the end.
    let limit = [0x80, 0x1C0, 0x1D0, 0x1F0, 0x1F8]
        .iter()
        .map(|&at| word(h, at))
        .filter(|&v| v >= last_end)
        .min()
        .ok_or("The ROM's header does not read.")?;
    let size_of = |id: usize| {
        let (s, e) = image.files[id];
        files.get(&id).map_or(e - s, |f| f.len() as u64)
    };
    let sizes: Vec<(usize, u64)> = order.iter().map(|&id| (id, size_of(id))).collect();
    let fits = |i: usize| {
        let end = order.get(i + 1).map_or(limit, |&n| image.files[n].0);
        image.files[order[i]].0 + sizes[i].1 <= end
    };
    for (&id, f) in files {
        out.at.insert(id, (image.files[id].0, f.len() as u64));
    }
    let grown: Vec<(usize, u64)> = (0..order.len())
        .filter(|&i| files.contains_key(&order[i]) && !fits(i))
        .map(|i| sizes[i])
        .collect();
    // Our code sits in a part of the program the game leaves empty. It has no
    // name and grew past its place, so it goes after the named files.
    let extra: Vec<(usize, u64)> = files
        .iter()
        .filter(|(id, f)| {
            let (s, e) = image.files[**id];
            !order.contains(id) && f.len() as u64 > up(e) - s
        })
        .map(|(&id, f)| (id, f.len() as u64))
        .collect();
    if grown.is_empty() && extra.is_empty() {
        return Ok(out);
    }

    // Everything from the first file that grew, laid out again.
    let first = grown.first().map(|g| g.0);
    let from = first
        .and_then(|first| order.iter().position(|&id| id == first))
        .unwrap_or(order.len());
    let start = first.map_or(up(last_end), |id| image.files[id].0);
    let mut tail = sizes[from..].to_vec();
    tail.extend(&extra);
    let tail = &tail[..];
    let need: u64 = tail.iter().map(|x| up(x.1)).sum();
    let over = need.saturating_sub(limit.saturating_sub(start));
    // The signature stays where the DS part ends; it needs a place too.
    let gap = up(used) + ALIGN;
    let mut away: Vec<usize> = Vec::new();
    let mut freed = 0;
    if over > 0 {
        let mut small: Vec<_> = tail.iter().collect();
        small.sort_by_key(|x| x.1);
        if let Some(one) = small.iter().find(|x| up(x.1) >= over) {
            away.push(one.0);
        } else {
            for x in small.iter().rev() {
                if freed < over {
                    freed += up(x.1);
                    away.push(x.0);
                }
            }
        }
    }
    let (mut low, mut high) = (start, gap);
    for &(id, n) in tail {
        let at = if away.contains(&id) {
            &mut high
        } else {
            &mut low
        };
        out.at.insert(id, (*at, n));
        *at += up(n);
    }
    if !away.is_empty() {
        out.used = high;
    }
    Ok(out)
}

/// What an export would do. Nothing is written.
pub fn check(rom: &Path, project: &Project, compiler: Option<Compiler>) -> Result<Report, String> {
    let mut image = Image::open(rom)?;
    let (files, report) = build(&mut image, project, compiler, None)?;
    let placed = place(&mut image, &files)?;
    Ok(finish(&image, &placed, report))
}

fn finish(image: &Image, placed: &Placed, mut report: Report) -> Report {
    report.size = placed.len;
    report.moved_files = placed
        .at
        .iter()
        .filter(|(&id, &(at, _))| image.files[id].0 != at)
        .count();
    report
}

/// Writes the ROM with the project's changes to `dest`, reads it back and
/// compares every file before it takes its name.
/// `compiler` is for a mod's own C code, which stays out without one, `baker`
/// for the maps battles stand on.
pub fn export(
    rom: &Path,
    project: &Project,
    dest: &Path,
    compiler: Option<Compiler>,
    baker: Option<Baker>,
) -> Result<Report, String> {
    if let (Ok(a), Ok(b)) = (rom.canonicalize(), dest.canonicalize()) {
        if a == b {
            return Err("That is the ROM kenon reads. Choose another file.".into());
        }
    }
    let dir = match dest.parent() {
        Some(d) if !d.as_os_str().is_empty() => d.to_path_buf(),
        _ => PathBuf::from("."),
    };
    if let (Ok(d), Ok(root)) = (dir.canonicalize(), project.root.canonicalize()) {
        if d.starts_with(root) {
            return Err(
                "Choose a folder outside the project, or the ROM becomes part of the mod.".into(),
            );
        }
    }
    let name = dest.file_name().ok_or("Choose a file name.")?;
    let mut image = Image::open(rom)?;
    let (files, report) = build(&mut image, project, compiler, baker)?;
    let placed = place(&mut image, &files)?;
    if let Some(free) = free_space(&dir) {
        if free < placed.len + (16 << 20) {
            return Err(format!(
                "Not enough free space there: the ROM needs {} MB and {} MB are free.",
                placed.len >> 20,
                free >> 20
            ));
        }
    }
    let tmp = dir.join(format!("~{}.kenon", name.to_string_lossy()));
    let done = write(&mut image, &files, &placed, &tmp)
        .and_then(|()| verify(&mut image, &files, &tmp))
        .and_then(|()| {
            fs::rename(&tmp, dest).map_err(|e| format!("The file could not be named: {e}"))
        });
    if let Err(e) = done {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(finish(&image, &placed, report))
}

fn fill(out: &mut BufWriter<File>, from: u64, to: u64) -> io::Result<()> {
    out.seek(SeekFrom::Start(from))?;
    io::copy(&mut io::repeat(0xFF).take(to.saturating_sub(from)), out).map(|_| ())
}

fn put(out: &mut BufWriter<File>, at: u64, bytes: &[u8]) -> io::Result<()> {
    out.seek(SeekFrom::Start(at))?;
    out.write_all(bytes)
}

fn write(image: &mut Image, files: &Files, placed: &Placed, tmp: &Path) -> Result<(), String> {
    let io = |e: io::Error| format!("The ROM could not be written: {e}");
    let mut out = File::create(tmp).map_err(io)?;
    image.file.seek(SeekFrom::Start(0)).map_err(io)?;
    io::copy(&mut image.file, &mut out).map_err(io)?;
    let mut out = BufWriter::with_capacity(1 << 20, out);
    fill(&mut out, image.len, placed.len).map_err(io)?;
    if placed.dsi > 0 {
        let (from, to) = (dsi_start(&image.header), word(&image.header, 0x210));
        let bytes = read_at(&mut image.file, from, (to - from) as usize)?;
        fill(&mut out, from, to).map_err(io)?;
        put(&mut out, from + placed.dsi, &bytes).map_err(io)?;
    }
    // The old places first, then the new ones: a new one may cover them.
    for &id in placed.at.keys() {
        let (s, e) = image.files[id];
        fill(&mut out, s, e).map_err(io)?;
    }
    let old_used = word(&image.header, 0x80);
    if placed.used != old_used {
        let mark = read_at(&mut image.file, old_used, ALIGN as usize)?;
        put(&mut out, placed.used, &mark).map_err(io)?;
    }
    for (&id, &(at, size)) in &placed.at {
        match files.get(&id) {
            Some(bytes) => put(&mut out, at, bytes).map_err(io)?,
            None => {
                let bytes = image.read(id)?;
                put(&mut out, at, &bytes).map_err(io)?;
            }
        }
        let entry = ((at + size) << 32 | at).to_le_bytes();
        put(&mut out, image.fat_at + id as u64 * 8, &entry).map_err(io)?;
    }
    for (at, bytes) in &image.patches {
        put(&mut out, *at, bytes).map_err(io)?;
    }
    let mut header = image.header[..0x230].to_vec();
    if placed.dsi > 0 {
        let unit = ((dsi_start(&header) + placed.dsi) / DSI_UNIT) as u16;
        header[0x90..0x92].copy_from_slice(&unit.to_le_bytes());
        header[0x92..0x94].copy_from_slice(&unit.to_le_bytes());
        for at in DSI_PLACES {
            let old = word(&header, at);
            if old > 0 {
                let new = (old + placed.dsi) as u32;
                header[at..at + 4].copy_from_slice(&new.to_le_bytes());
            }
        }
    }
    header[0x80..0x84].copy_from_slice(&(placed.used as u32).to_le_bytes());
    header[0x210..0x214].copy_from_slice(&(placed.total as u32).to_le_bytes());
    header[0x14] += (placed.len / capacity(&image.header)).trailing_zeros() as u8;
    let crc = crc16(&header[..0x15E]);
    header[0x15E..0x160].copy_from_slice(&crc.to_le_bytes());
    put(&mut out, 0, &header).map_err(io)?;
    out.flush().map_err(io)?;
    out.get_ref().sync_all().map_err(io)
}

/// Every file of the new ROM is the game's or the project's, and the parts
/// the export must not touch are as they were.
fn verify(image: &mut Image, files: &Files, tmp: &Path) -> Result<(), String> {
    let mut new = Image::open(tmp)?;
    if new.files.len() != image.files.len() || new.ids != image.ids {
        return Err("The written ROM does not list the same files.".into());
    }
    for id in 0..image.files.len() {
        let bytes = new.read(id)?;
        let same = match files.get(&id) {
            Some(f) => *f == bytes,
            None => image.read(id)? == bytes,
        };
        if !same {
            return Err(format!(
                "File {id} of the written ROM is wrong. Nothing was saved."
            ));
        }
    }
    let want = match image
        .patches
        .iter()
        .find(|p| p.0 == word(&image.header, 0x20))
    {
        Some((_, packed)) => crate::blz::decompress(packed).map_err(|e| e.to_string())?,
        None => image.rom.arm9().map_err(|e| e.to_string())?,
    };
    if new.rom.arm9().map_err(|e| e.to_string())? != want {
        return Err("The written ROM's main program is wrong. Nothing was saved.".into());
    }
    same_cartridge(image, &mut new)?;
    let h = image.header.clone();
    let first = image.ids.values().map(|&id| image.files[id].0).min();
    let fat = (word(&h, 0x48), word(&h, 0x48) + word(&h, 0x4C));
    // The code, names and banner before the files, and the DSi parts.
    let mut parts = vec![(0x1000, fat.0), (fat.1, first.unwrap_or(0))];
    let (old, up) = (dsi_start(&h), dsi_start(&new.header));
    let up = up
        .checked_sub(old)
        .ok_or("The written ROM's header is wrong.")?;
    for (at, len) in [
        (0x1C0, 0x1CC),
        (0x1D0, 0x1DC),
        (0x1F0, 0x1F4),
        (0x1F8, 0x1FC),
    ] {
        parts.push((word(&h, at), word(&h, at) + word(&h, len)));
    }
    for (from, to) in parts {
        let n = to.saturating_sub(from) as usize;
        let mut want = read_at(&mut image.file, from, n)?;
        let mut set = |at: u64, bytes: &[u8]| {
            if at >= from && at + bytes.len() as u64 <= to {
                let at = (at - from) as usize;
                want[at..at + bytes.len()].copy_from_slice(bytes);
            }
        };
        for (&id, bytes) in files {
            let (s, e) = image.files[id];
            if e <= to {
                set(s, &vec![0xFF; (e - s) as usize]);
            }
            if e <= to && new.files[id].0 == s {
                set(s, bytes);
            }
        }
        for (at, bytes) in &image.patches {
            set(*at, bytes);
        }
        let from = if from >= old { from + up } else { from };
        if want != read_at(&mut new.file, from, n)? {
            return Err("A part the export must not touch differs. Nothing was saved.".into());
        }
    }
    Ok(())
}

/// What the game and a card's loader know a cartridge by is the ROM's own:
/// a ROM that runs somewhere still does, and one that does not stays so. The
/// header's sizes, its checksum and the DSi region's place may differ.
fn same_cartridge(old: &mut Image, new: &mut Image) -> Result<(), String> {
    let wrong = |what: &str| {
        Err(format!(
            "The written ROM's {what} changed. Nothing was saved."
        ))
    };
    // Title, code and where the programs are; the card's timing and the
    // secure area's checksum; the logo.
    for (from, to) in [(0, 0x14), (0x15, 0x80), (0xC0, 0x15E)] {
        if old.header[from..to] != new.header[from..to] {
            return wrong("header");
        }
    }
    // Up to the end of the secure area.
    let (from, n) = (0x1000, 0x7000);
    if read_at(&mut old.file, from, n)? != read_at(&mut new.file, from, n)? {
        return wrong("secure area");
    }
    // The two parts of the code the game keeps sealed.
    for n in [230, 231] {
        let part = |image: &mut Image| -> Result<_, String> {
            let entry = read_at(&mut image.file, word(&image.header, 0x50) + n * 32, 32)?;
            let bytes = image.read(word(&entry, 24) as usize)?;
            Ok((entry, bytes))
        };
        if part(old)? != part(new)? {
            return wrong("sealed code");
        }
    }
    // The signature behind the DS part.
    let mark = |image: &mut Image| read_at(&mut image.file, word(&image.header, 0x80), 0x88);
    if mark(old)? != mark(new)? {
        return wrong("signature");
    }
    Ok(())
}

/// The free bytes where a folder is, when the system says.
#[cfg(windows)]
fn free_space(dir: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn GetDiskFreeSpaceExW(
            dir: *const u16,
            free: *mut u64,
            total: *mut u64,
            all: *mut u64,
        ) -> i32;
    }
    let wide: Vec<u16> = dir.as_os_str().encode_wide().chain([0]).collect();
    let mut free = 0u64;
    let none = std::ptr::null_mut();
    // SAFETY: `wide` ends in 0, `free` outlives the call, and the other two
    // results may be null.
    let ok = unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, none, none) };
    (ok != 0).then_some(free)
}

/// `df -Pk` has the free KB in the fourth column of its second line.
#[cfg(not(windows))]
fn free_space(dir: &Path) -> Option<u64> {
    let out = std::process::Command::new("df")
        .arg("-Pk")
        .arg(dir)
        .output();
    let text = String::from_utf8_lossy(&out.ok()?.stdout).into_owned();
    let kb: u64 = text
        .lines()
        .nth(1)?
        .split_whitespace()
        .nth(3)?
        .parse()
        .ok()?;
    Some(kb * 1024)
}
