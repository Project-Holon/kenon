//! Room for our own code and tables in an exported ROM, and the game's
//! limits raised to the project's counts.
//!
//! The room. The game's overlay table has many entries that hold 32 zero
//! bytes and that nothing loads. One of them ([`SLOT`]) gets our block. Its
//! place in memory is the top of the main arena, below [`TOP`], which no
//! heap of the game takes (`_ArenaTableDs`, aletheia `arm9/gfl_use.c`).
//!
//! The loader. `GFL_USE_InitSystem` calls `OS_InitAlloc` once, after the
//! file system is up and before any heap is made. Its first instruction
//! becomes a branch to [`loader`], which lowers the arena's end to our block,
//! loads the overlay with the game's own `FS_LoadOverlay`, and goes on in
//! `OS_InitAlloc` with the new end. The loader takes the place of
//! `FS_WriteFile`, which no code of the game refers to.
//!
//! The start-up code itself is in the first 0x4000 bytes, which the export
//! does not change (`crate::romexport`).
//!
//! The limits. `limits.json` (tools/code-limits.py) lists every place where
//! the code of each cartridge holds its count of Pokemon, items or moves.
//!
//! Battle effects. Overlay 93 finds what a move, an ability or an item does
//! in a list of numbers and functions. A longer copy of it goes in the block,
//! with a row for each entry that works like another ([`effects`]).
//!
//! Our code. `rom_code.json` (tools/rom-code.py, from core/rom/) is compiled
//! for the end of the arena and closes the block. The functions of the game
//! it takes over start with a [`jump`] to it. Its first bytes are what it
//! needs to know of the project.
//!
//! Turns. What only the battle's overlays use of our code, and what only the
//! overworld's does, are overlays of their own ([`WINDOWS`]) that share the
//! place just below the code that stays. Each comes with the game's
//! (core/rom/windows.c). One the project does not use takes no room, and
//! one without the engine of the battle effects is shorter.

use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;

use serde::Deserialize;

use crate::bridge::Bridge;
use crate::code::{Image, ARM9_ADDRESS};
use crate::content;
use crate::handlers::{self, Row};
use crate::project::Project;
use crate::romcode::{left, Code, Word, SECURE};
use crate::romeffects::Engine;
use crate::rommods::ModCode;
use crate::{cries, move_anims, romtables, species_add};

/// The empty overlay that takes our block.
const SLOT: u64 = 232;
/// The parts of our code that take turns: their name in `rom_code.json`,
/// the empty overlay each takes, and its bit in `windows` (windows.c).
const WINDOWS: [(&str, u64, u8); 2] = [("battle", 233, 1), ("field", 234, 2)];
/// The end of the main arena as a DS starts the game (`OS_GetInitArenaHi`).
const TOP: u32 = 0x023E_0000;
/// The most our block may take of the memory no heap has. On a DS the heaps
/// end at 0x023B47F0 (read in a running game, English Black), and at most
/// 0x20 bytes higher in the other cartridges. 4 KB stay free.
const MOST: usize = 0x2_A800;
/// `push {r3-r7, lr}`, how `OS_InitAlloc` begins.
const FIRST: u32 = 0xE92D_40F8;

#[derive(Deserialize)]
struct Place {
    image: String,
    at: String,
    how: String,
    then: String,
    shift: u32,
    is: u32,
    limit: String,
    plus: u32,
    times: u32,
    dex: bool,
    #[serde(rename = "in")]
    function: String,
}

/// A list of battle effects: the words that point into it, and its count.
#[derive(Deserialize)]
struct List {
    rows: usize,
    points: Vec<(String, u32)>,
    count: (String, String),
}

#[derive(Deserialize)]
struct Cartridge {
    boot: HashMap<String, String>,
    save: HashMap<String, String>,
    effects: HashMap<String, List>,
    types: TypePlaces,
    places: Vec<Place>,
}

/// For new types: the checks for "no type", and the tables with a row per
/// type (where, the table, the word that points at it).
#[derive(Deserialize)]
pub(crate) struct TypePlaces {
    pub none: Vec<(String, String)>,
    pub buttons: (String, String, String),
    pub particles: (String, String, String),
    pub palettes: (String, String, String),
}

pub(crate) fn type_places(game: &str) -> Result<&'static TypePlaces, String> {
    Ok(&cartridge(game)?.types)
}

fn cartridge(game: &str) -> Result<&'static Cartridge, String> {
    static T: OnceLock<HashMap<String, Cartridge>> = OnceLock::new();
    T.get_or_init(|| serde_json::from_str(include_str!("limits.json")).expect("limits.json"))
        .get(game)
        .ok_or_else(|| "kenon does not know this cartridge's code.".into())
}

/// Where the save's layout is (`crate::romsave`): the table of its areas, the
/// sizes of the main heaps, and the size of the heap it is kept in.
pub(crate) struct SavePlaces {
    pub areas: u32,
    pub heaps: u32,
    /// The size of the second of them.
    pub main: u32,
    pub work: u32,
}

pub(crate) fn save_places(game: &str) -> Result<SavePlaces, String> {
    let save = &cartridge(game)?.save;
    let at = |n: &str| save.get(n).map_or(0, |a| hex(a));
    Ok(SavePlaces {
        areas: at("areas"),
        heaps: at("heaps"),
        main: at("main"),
        work: at("work"),
    })
}

/// The parts of our code that are only for a larger save (core/rom/).
const DEX_PARTS: [&str; 2] = ["dex", "dexlist"];
/// The field moves a mod adds to the party menu.
const PARTY_MOVES_PART: &str = "partymoves";
/// For battle effects that need eidos's code (`crate::romeffects`).
const EFFECT_PART: &str = "effects";
/// For Mega Evolution and the like (`crate::romgimmicks`), which needs the effects too.
const GIMMICK_PART: &str = "gimmicks";
/// And for new types.
const TYPE_PART: &str = "types";
/// The way into a mod's own code. Its events come from the rules' part.
const MOD_PART: &str = "mods";
const RULE_PART: &str = "rules";

/// Our compiled code for a cartridge.
#[derive(Deserialize)]
struct Compiled {
    base: String,
    code: String,
    /// The part it is in, where, the game's function, ours.
    hooks: Vec<(String, String, String, String)>,
    /// The part it is in, where, the call, its bytes, ours.
    calls: Vec<(String, String, String, String, String)>,
    /// Variables the export sets.
    places: HashMap<String, String>,
    windows: HashMap<String, Window>,
    /// What a mod's own code is linked with, and whether it is code.
    mods: BTreeMap<String, (String, bool)>,
    fast: String,
}

/// Code that is there in turns. All of it ends where `Compiled::base` is.
#[derive(Deserialize)]
struct Window {
    base: String,
    /// First comes what only gimmicks need, then from here what only effects do,
    effects: usize,
    /// and from here what is always there.
    more: usize,
    code: String,
}

/// Code with test commands (`tools/rom-code.py --debug`), in debug builds.
fn test_code() -> Option<String> {
    let path = std::env::var_os("KENON_ROM_CODE").filter(|_| cfg!(debug_assertions))?;
    Some(std::fs::read_to_string(path).expect("KENON_ROM_CODE"))
}

fn compiled(game: &str) -> Result<&'static Compiled, String> {
    static T: OnceLock<HashMap<String, Compiled>> = OnceLock::new();
    T.get_or_init(|| match test_code() {
        Some(own) => serde_json::from_str(&own).expect("KENON_ROM_CODE"),
        None => serde_json::from_str(include_str!("rom_code.json")).expect("rom_code.json"),
    })
    .get(game)
    .ok_or_else(|| "kenon does not know this cartridge's code.".into())
}

/// The functions and variables a mod's own code uses (`crate::rommods`).
pub(crate) fn for_mods(game: &str) -> Result<&'static BTreeMap<String, (String, bool)>, String> {
    Ok(&compiled(game)?.mods)
}

/// The first byte of the fast memory (ITCM) that the game leaves free.
pub(crate) fn fast(game: &str) -> Result<u32, String> {
    Ok(hex(&compiled(game)?.fast))
}

pub(crate) fn image_of(region: &str) -> Image {
    match region.strip_prefix("ov").and_then(|n| n.parse().ok()) {
        Some(n) => Image::Overlay(n),
        None => Image::Arm9,
    }
}

pub(crate) fn unhex(text: &str) -> Vec<u8> {
    let digit = |b: u8| (b as char).to_digit(16).unwrap_or(0) as u8;
    let pairs = text.as_bytes().as_chunks::<2>().0;
    pairs
        .iter()
        .map(|p| digit(p[0]) << 4 | digit(p[1]))
        .collect()
}

pub(crate) fn hex(text: &str) -> u32 {
    u32::from_str_radix(text.trim_start_matches("0x"), 16).unwrap_or(0)
}

/// What goes in the block, and the words of the game that must point at it.
/// The block's address is known once everything is in.
#[derive(Default)]
pub(crate) struct Room {
    bytes: Vec<u8>,
    pub types: Option<TypeParams>,
    pub rows: romtables::Rows,
    /// Where the word is, and what it points at from the block's start.
    refs: Vec<(Image, u32, u32)>,
    /// Words of the block itself that point into it.
    pub inner: Vec<(u32, u32)>,
    pub engine: Engine,
    /// The type named `fairy`, 0 for none.
    pub fairy: u32,
    params: Option<Params>,
    /// Memory above the game's heaps that they grew into.
    pub taken: usize,
    /// The save has the Pokedex of more species, and the store of the rules.
    pub larger_dex: bool,
    /// The mod is of an API version whose `move.known` asks for the party menu.
    pub party_moves: bool,
    pub store: bool,
    /// The mod's own code.
    pub mods: Option<ModCode>,
}

/// The tables of the types, from the block's start.
#[derive(Clone, Copy)]
pub(crate) struct TypeParams {
    pub count: u32,
    pub chart: u32,
    pub looks: u32,
}

/// `struct Kenon` in core/rom/kenon.h. The tables are where they start in
/// the block, and how long they are.
struct Params {
    species: u32,
    items: u32,
    moves: u32,
    anims: (u32, u32),
    cries: (u32, u32),
    types: Option<TypeParams>,
    fairy: u32,
    rows: romtables::Rows,
    store: bool,
}

const MARK: u32 = 0x4E4E_454B;

impl Params {
    fn bytes(&self, block: u32) -> Vec<u8> {
        let table = |t: (u32, u32)| if t.1 == 0 { 0 } else { block + t.0 };
        let mut words = vec![
            MARK,
            self.species,
            self.items,
            self.moves,
            table(self.anims),
            self.anims.1,
            table(self.cries),
            self.cries.1,
            self.types.map_or(0, |t| t.count),
            self.types.map_or(0, |t| block + t.chart),
            self.types.map_or(0, |t| block + t.looks),
            self.fairy,
        ];
        words.extend(self.rows.iter().flat_map(|&r| [table(r), r.1]));
        words.push(u32::from(self.store));
        words.iter().flat_map(|w| w.to_le_bytes()).collect()
    }
}

impl Room {
    pub(crate) fn point(&mut self, image: Image, word: u32, to: u32) {
        self.refs.push((image, word, to));
    }

    pub(crate) fn put(&mut self, bytes: &[u8]) -> u32 {
        self.bytes.resize(self.bytes.len().next_multiple_of(4), 0);
        let at = self.bytes.len() as u32;
        self.bytes.extend_from_slice(bytes);
        at
    }
}

/// Bytes for one of the game's empty overlays.
pub(crate) struct Block {
    pub slot: u64,
    pub bytes: Vec<u8>,
    base: u32,
}

impl Block {
    /// The file that takes the block, and the overlay table's entry for it.
    pub fn entry(&self, old: &[u8]) -> Result<(usize, Vec<u8>), String> {
        let word = |k: usize| u32::from_le_bytes(old[k * 4..k * 4 + 4].try_into().unwrap());
        if word(0) != self.slot as u32 || word(2) != 32 || word(3) != 0 {
            return Err("The ROM's empty place for new code is taken.".into());
        }
        // Number, address, size, zeroed part, start-up list (none), file,
        // and no flags: stored as it is, without a hash.
        let new = [
            self.slot as u32,
            self.base,
            self.bytes.len() as u32,
            0,
            self.base,
            self.base,
            word(6),
            0,
        ];
        let new = new.iter().flat_map(|w| w.to_le_bytes()).collect();
        Ok((word(6) as usize, new))
    }
}

/// The last id of a kind ("species", "items", "moves") in the project, from
/// `limit.<kind>`; 0 when it adds none.
pub(crate) fn last(project: &Project, kind: &str) -> usize {
    content::limit(&project.manifest.other, &format!("limit.{kind}")).unwrap_or(0)
}

/// Puts a longer copy of a table of the ARM9 in the block. Every word of the
/// ARM9's code that points at one of the first record's `fields` (2 bytes
/// each) is moved to it. False when there is none.
pub(crate) fn move_table(
    code: &mut Code,
    at: u32,
    table: Vec<u8>,
    fields: u32,
) -> Result<bool, String> {
    let (_, _, main) = code.image(Image::Arm9)?;
    let found: Vec<(u32, u32)> = (SECURE..main.len() & !3)
        .step_by(4)
        .filter_map(|i| {
            let word = u32::from_le_bytes(main[i..i + 4].try_into().unwrap());
            let field = word.wrapping_sub(at);
            (field % 2 == 0 && field / 2 < fields).then_some((ARM9_ADDRESS + i as u32, field))
        })
        .collect();
    if found.is_empty() {
        return Ok(false);
    }
    let start = code.room.put(&table);
    for (word, field) in found {
        code.room.refs.push((Image::Arm9, word, start + field));
    }
    Ok(true)
}

/// Raises the game's counts to the project's.
pub(crate) fn raise(code: &mut Code, project: &Project) -> Result<(), String> {
    let lasts: HashMap<&str, u32> = [("species", 649), ("items", 626), ("moves", 559)]
        .into_iter()
        .map(|(k, game)| (k, (last(project, k) as u32, game)))
        .filter(|(_, (mine, game))| mine > game)
        .map(|(k, (mine, _))| (k, mine))
        .collect();
    if lasts.is_empty() {
        return Ok(());
    }
    let wrong = |p: &Place| {
        format!(
            "The game's code is not what kenon expects ({}).",
            p.function
        )
    };
    for p in &cartridge(&code.game.clone())?.places {
        // The game's save has room for its own species.
        let wait = p.dex && !code.room.larger_dex;
        let Some(&last) = lasts.get(p.limit.as_str()).filter(|_| !wait) else {
            continue;
        };
        let image = image_of(&p.image);
        let new = (last + p.plus) * p.times;
        if p.how == "word" {
            let word = code.bytes(image, hex(&p.at), 4)?;
            if word != p.is.to_le_bytes() {
                return Err(wrong(p));
            }
            word.copy_from_slice(&new.to_le_bytes());
            continue;
        }
        // movs rX, #n then lsls rY, rX, #s.
        let mut half = |at: &str| -> Result<u16, String> {
            let b = code.bytes(image, hex(at), 2)?;
            Ok(u16::from_le_bytes([b[0], b[1]]))
        };
        let (movs, lsls) = (half(&p.at)?, half(&p.then)?);
        if (movs as u32 & 0xFF) << p.shift != p.is || (lsls >> 6 & 31) as u32 != p.shift {
            return Err(wrong(p));
        }
        let shift = (p.shift..24)
            .find(|s| new.div_ceil(1 << s) < 256)
            .ok_or_else(|| wrong(p))?;
        // Not every number can be made this way: the check may let a few
        // more in. The one that must be exact is our code's (small.c).
        let n = new.div_ceil(1 << shift);
        let movs = movs & 0xFF00 | n as u16;
        let lsls = lsls & !(31 << 6) | (shift as u16) << 6;
        code.bytes(image, hex(&p.at), 2)?
            .copy_from_slice(&movs.to_le_bytes());
        code.bytes(image, hex(&p.then), 2)?
            .copy_from_slice(&lsls.to_le_bytes());
    }
    Ok(())
}

/// The game's entry whose effect an entry has: the end of its line's chain.
/// None when that is more than another number (`stages=-2`, `22 + 26`, an
/// effect eidos adds).
fn effect_of(rows: &BTreeMap<usize, Row>, id: usize) -> Option<usize> {
    let mut at = id;
    for _ in 0..=rows.len() {
        if at >= handlers::NAMED_FIRST {
            return None;
        }
        match rows.get(&at).map(Vec::as_slice) {
            None => return Some(at),
            Some([part]) if part.keys.is_empty() => {
                if part.base == at {
                    return Some(at);
                }
                at = part.base;
            }
            Some(_) => return None,
        }
    }
    None
}

/// The kinds of entry with a battle effect, and their tables.
const EFFECTS: [(&str, &str); 3] = [
    ("move", "move_handlers"),
    ("ability", "ability_handlers"),
    ("item", "item_handlers"),
];

/// Whether every line of a table only names another entry of the game.
pub(crate) fn simple(project: &Project, table: &str) -> bool {
    let kind = EFFECTS.iter().find(|e| e.1 == table).map_or("", |e| e.0);
    let rows = handlers::rows(project, kind);
    handlers::own_lines(project, kind).is_empty()
        && rows.keys().all(|&id| effect_of(&rows, id).is_some())
}

/// Gives the entries that work like another its battle effect, when that is
/// all the project's lines ask for ([`simple`]).
pub(crate) fn effects(
    code: &mut Code,
    project: &Project,
    words: &mut Vec<Word>,
) -> Result<(), String> {
    const WRONG: &str = "The game's battle effects are not where kenon expects them.";
    for (kind, table) in EFFECTS {
        let rows = handlers::rows(project, kind);
        if rows.is_empty() {
            continue;
        }
        let list = &cartridge(&code.game.clone())?.effects[kind];
        let (image, at) = code.at(table)?;
        let bytes = code.bytes(image, at, list.rows * 8)?;
        let mut all: Vec<[u8; 8]> = bytes.as_chunks::<8>().0.to_vec();
        let number = |r: &[u8; 8]| u16::from_le_bytes([r[0], r[1]]) as usize;
        let game = all.clone();
        for &id in rows.keys().filter(|&&id| id <= u16::MAX as usize) {
            let Some(base) = effect_of(&rows, id) else {
                continue;
            };
            all.retain(|r| number(r) != id);
            if let Some(mut row) = game.iter().find(|r| number(r) == base).copied() {
                row[..2].copy_from_slice(&(id as u16).to_le_bytes());
                all.push(row);
            }
        }
        if all == game {
            continue;
        }
        let (how, count_at) = (&list.count.0, hex(&list.count.1));
        if how == "byte" {
            let byte = &mut code.bytes(image, count_at, 1)?[0];
            if *byte as usize != list.rows {
                return Err(WRONG.into());
            }
            let Ok(n) = u8::try_from(all.len()) else {
                left(
                    words,
                    table,
                    "Battle effects",
                    "The game's list ends at 255 entries.",
                );
                continue;
            };
            *byte = n;
        } else {
            let word = code.bytes(image, count_at, 4)?;
            if word != (list.rows as u32).to_le_bytes() {
                return Err(WRONG.into());
            }
            word.copy_from_slice(&(all.len() as u32).to_le_bytes());
        }
        let start = code.room.put(all.as_flattened());
        for (word, field) in &list.points {
            let word = hex(word);
            if code.bytes(image, word, 4)? != (at + field).to_le_bytes() {
                return Err(WRONG.into());
            }
            code.room.refs.push((image, word, start + field));
        }
        code.holds(image, table);
    }
    Ok(())
}

/// What our code needs to know, when the project needs any of it.
pub(crate) fn own_code(code: &mut Code, bridge: &Bridge, project: &Project, words: &mut Vec<Word>) {
    let kinds = ["species", "items", "moves"].map(|k| last(project, k));
    let lines = move_anims::all(project);
    let (voices, missing) = cries::found(bridge, project);
    if !missing.is_empty() {
        let detail = format!("The sound archive has no {}.", missing.join(", "));
        left(words, "cries", "Cries", detail);
    }
    let nothing = kinds == [0; 3] && lines.is_empty() && voices.is_empty();
    let api = project.manifest.api.unwrap_or(crate::modcode::API_UNSTATED);
    code.room.party_moves = api >= crate::modcode::API_PARTY_MOVES;
    let empty = code.room.bytes.is_empty() && code.room.mods.is_none();
    if empty && nothing && test_code().is_none() {
        return;
    }
    let mut anims = Vec::new();
    if kinds[2] > 0 || !lines.is_empty() {
        for id in 0..=kinds[2].max(559) {
            anims.push(move_anims::current(project, id));
        }
    }
    let mut rows: Vec<[u16; 3]> = Vec::new();
    let mut voice = |species: usize, form: u16, wave: u32| {
        if let (Ok(species), Ok(wave)) = (u16::try_from(species), u16::try_from(wave)) {
            rows.push([species, form, wave]);
        }
    };
    // A new species' forms have its cry; a game species' keep the game's.
    for species in species_add::FIRST_NEW..=kinds[0] {
        let key = cries::Key { species, form: 0 };
        let wave = voices.get(&key).copied();
        voice(
            species,
            u16::MAX,
            wave.unwrap_or_else(|| cries::default_for(project, key)),
        );
    }
    for (key, wave) in voices {
        if key.species < species_add::FIRST_NEW || key.form > 0 {
            voice(key.species, key.form as u16, wave);
        }
    }
    let flat = |t: &[u16]| t.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>();
    let params = Params {
        species: kinds[0].max(649) as u32,
        items: kinds[1].max(626) as u32,
        moves: kinds[2].max(559) as u32,
        anims: (code.room.put(&flat(&anims)), anims.len() as u32),
        cries: (code.room.put(&flat(rows.as_flattened())), rows.len() as u32),
        types: code.room.types,
        fairy: code.room.fairy,
        rows: code.room.rows,
        store: code.room.store,
    };
    code.room.params = Some(params);
}

/// Thumb code that goes on at `to` (a Thumb address, odd) and changes no
/// register: `bx pc`, `nop`, then in ARM `ldr pc, [to]`.
fn jump(to: u32) -> [u8; 12] {
    let mut b = [0; 12];
    b[..2].copy_from_slice(&0x4778u16.to_le_bytes());
    b[2..4].copy_from_slice(&0x46C0u16.to_le_bytes());
    b[4..8].copy_from_slice(&0xE51F_F004u32.to_le_bytes());
    b[8..].copy_from_slice(&to.to_le_bytes());
    b
}

/// An ARM branch from one address to another.
fn branch(link: bool, from: u32, to: u32) -> u32 {
    let offset = to.wrapping_sub(from).wrapping_sub(8) >> 2 & 0x00FF_FFFF;
    (if link { 0xEB00_0000 } else { 0xEA00_0000 }) | offset
}

/// The loader's words, at `at`, for a block at `base`.
fn loader(at: u32, base: u32, set_end: u32, load: u32, alloc: u32) -> [u32; 12] {
    [
        0xE92D_400B, // push {r0, r1, r3, lr}
        0xE59F_1020, // ldr  r1, [base]
        0xE3A0_0000, // mov  r0, #0
        branch(true, at + 12, set_end),
        0xE3A0_0000,               // mov  r0, #0
        0xE3A0_1000 | SLOT as u32, // mov  r1, #SLOT
        branch(true, at + 24, load),
        0xE8BD_400B, // pop  {r0, r1, r3, lr}
        0xE59F_2004, // ldr  r2, [base]
        FIRST,
        branch(false, at + 40, alloc + 4),
        base,
    ]
}

/// Room for `at_start`: its code and up to `WORDS` words.
const START_ROOM: usize = (19 + 2 * WORDS + 1) * 4;
const WORDS: usize = 32;

/// What the ROM keeps as it was and only the running game has otherwise: the
/// words of the secure area (the ARM9's first 0x4000 bytes), written as the
/// game starts. The loader goes on here in place of its own end, and this
/// ends the same way.
fn at_start(at: u32, base: u32, alloc: u32, words: &[(u32, u32)]) -> Vec<u8> {
    let code = [
        0xE28F_1044, // add  r1, pc, #table
        0xE491_0004, // next: ldr r0, [r1], #4
        0xE350_0000, // cmp  r0, #0
        0x0A00_0005, // beq  done
        0xE491_2004, // ldr  r2, [r1], #4
        0xE580_2000, // str  r2, [r0]
        0xEE07_0F3E, // the data cache's line goes to memory
        0xEE07_0F35, // the instruction cache forgets it
        0xEAFF_FFF7, // b    next
        0xE1A0_0000, // nop
        0xE3A0_0000, // done: mov r0, #0
        0xEE07_0F9A, // the write buffer is empty
        0xE8BD_400B, // pop  {r0, r1, r3, lr}
        0xE59F_2004, // ldr  r2, [base]
        FIRST,
        branch(false, at + 60, alloc + 4),
        base,
        0,
        0,
    ];
    let table = words.iter().flat_map(|&(to, word)| [to, word]);
    let all = code.into_iter().chain(table).chain([0]);
    all.flat_map(u32::to_le_bytes).collect()
}

/// Gives the block its address, points the game at it and adds the loader.
/// The overlays for the empty places come back.
pub(crate) fn finish(code: &mut Code) -> Result<Vec<Block>, String> {
    let mut room = std::mem::take(&mut code.room);
    let Some(params) = room.params.take() else {
        return Ok(Vec::new());
    };
    let ours = compiled(&code.game.clone())?;
    let mut program = unhex(&ours.code);
    let end = hex(&ours.base) + program.len().next_multiple_of(32) as u32;
    if program[..4] != MARK.to_le_bytes() || end != TOP {
        return Err("kenon's code for this cartridge is not in order.".into());
    }
    let engine = std::mem::take(&mut room.engine);
    let effects = !engine.points.is_empty();
    let gimmicks = engine.points.iter().any(|p| p.0 == GIMMICK_PART);
    let mods = room.mods.take();
    let one = |part: &str| match part {
        MOD_PART => mods.is_some(),
        RULE_PART if mods.is_some() => true,
        TYPE_PART => room.types.is_some(),
        PARTY_MOVES_PART => room.party_moves,
        EFFECT_PART => effects,
        GIMMICK_PART => gimmicks,
        _ if DEX_PARTS.contains(&part) => room.larger_dex,
        _ if romtables::PARTS.contains(&part) => {
            let mut rows = romtables::PARTS.iter().zip(&room.rows);
            rows.any(|(p, rows)| *p == part && rows.1 > 0)
        }
        _ => true,
    };
    // "a b" is for either part.
    let used = |parts: &str| parts.split(' ').any(one);
    let hooks: Vec<_> = ours.hooks.iter().filter(|h| used(&h.0)).collect();
    let calls: Vec<_> = ours.calls.iter().filter(|c| used(&c.0)).collect();

    let mut blocks = Vec::new();
    let mut windows = 0;
    for (name, slot, bit) in WINDOWS {
        let window = &ours.windows[name];
        let regions = hooks.iter().map(|h| (&h.0, &h.1));
        let regions = regions.chain(calls.iter().map(|c| (&c.0, &c.1)));
        let mut parts = regions.filter(|r| window_of(r.1) == Some(name)).peekable();
        if parts.peek().is_none() {
            continue;
        }
        let from = if gimmicks {
            0
        } else if parts.any(|r| r.0 == EFFECT_PART) {
            window.effects
        } else {
            window.more
        };
        let bytes = unhex(&window.code)[from..].to_vec();
        if bytes.is_empty() {
            continue; // the overlay's functions are all in the code that stays
        }
        windows |= bit;
        blocks.push(Block {
            slot,
            bytes,
            base: hex(&window.base) + from as u32,
        });
    }
    let shared = blocks.iter().map(|b| b.base).min();
    let shared = shared.unwrap_or(hex(&ours.base));

    let mod_at = room.bytes.len().next_multiple_of(32);
    if let Some(mods) = &mods {
        room.bytes.resize(mod_at + mods.size, 0);
    }
    let start_at = room.bytes.len().next_multiple_of(32);
    let tables = (start_at + START_ROOM).next_multiple_of(32);
    room.bytes.resize(tables, 0);
    let base = shared - tables as u32;
    let size = (TOP - base) as usize;
    let most = MOST - room.taken;
    if size > most {
        let code = mods.map_or(String::new(), |m| {
            format!(
                " The mod's own code takes {} KB of them.",
                m.size.div_ceil(1024)
            )
        });
        return Err(format!(
            "The project's new entries and code need {} KB of the DS's memory, and {} KB are free.{code}",
            size >> 10,
            most >> 10
        ));
    }
    let mut entrance = 0;
    if let Some(mods) = &mods {
        entrance = base + mod_at as u32;
        let image = mods.link(entrance)?;
        room.bytes[mod_at..mod_at + image.len()].copy_from_slice(&image);
    }
    let known = params.bytes(base);
    program[..known.len()].copy_from_slice(&known);
    let points = engine.points.iter();
    let points = points.map(|&(name, to)| (name, (base + to).to_le_bytes().to_vec()));
    let values = engine.values.into_iter();
    for (name, bytes) in points.chain(values).chain([
        ("windows", vec![windows]),
        ("mods", entrance.to_le_bytes().to_vec()),
    ]) {
        // "name+4" is inside a variable.
        let (name, inside) = name.split_once('+').unwrap_or((name, "0"));
        let at = ours.places.get(name).map_or(0, |a| hex(a) + hex(inside));
        let at = at.wrapping_sub(hex(&ours.base)) as usize;
        program
            .get_mut(at..at.saturating_add(bytes.len()))
            .ok_or("kenon's code for this cartridge is not in order.")?
            .copy_from_slice(&bytes);
    }
    for (at, to) in std::mem::take(&mut room.inner) {
        let at = at as usize;
        room.bytes[at..at + 4].copy_from_slice(&(base + to).to_le_bytes());
    }
    room.bytes.resize((hex(&ours.base) - base) as usize, 0);
    room.bytes.extend_from_slice(&program);
    room.bytes.resize(size, 0);
    for (image, at, to) in room.refs {
        code.bytes(image, at, 4)?
            .copy_from_slice(&(base + to).to_le_bytes());
    }
    for (_, region, at, to) in hooks {
        let mut at = hex(at);
        if at & 2 != 0 {
            code.bytes(image_of(region), at, 2)?
                .copy_from_slice(&0x46C0u16.to_le_bytes()); // nop: the jump starts at a word
            at += 2;
        }
        code.bytes(image_of(region), at, 12)?
            .copy_from_slice(&jump(hex(to)));
    }
    for (_, region, at, old, new) in calls {
        let call = code.bytes(image_of(region), hex(at), 4)?;
        if call != unhex(old) {
            return Err("The game's code is not what kenon expects (a call).".into());
        }
        call.copy_from_slice(&unhex(new));
    }
    let boot = &cartridge(&code.game.clone())?.boot;
    let [alloc, set_end, load, place] = [
        "OS_InitAlloc",
        "OS_SetArenaHi",
        "FS_LoadOverlay",
        "FS_WriteFile",
    ]
    .map(|n| boot.get(n).map_or(0, |a| hex(a)));
    let first = code.bytes(Image::Arm9, alloc, 4)?;
    if first != FIRST.to_le_bytes() {
        return Err("The game's start is not what kenon expects.".into());
    }
    first.copy_from_slice(&branch(false, alloc, place).to_le_bytes());
    let mut words = loader(place, base, set_end, load, alloc);
    // The secure area stays the ROM's own (see `at_start`).
    let (main, old, new) = code.image(Image::Arm9)?;
    let (old, new) = (&old[..SECURE], &mut new[..SECURE]);
    let mut late = Vec::new();
    let words_of = old
        .as_chunks::<4>()
        .0
        .iter()
        .zip(new.as_chunks_mut::<4>().0);
    for (i, (was, now)) in words_of.enumerate() {
        if was != now {
            late.push((*main + i as u32 * 4, u32::from_le_bytes(*now)));
            *now = *was;
        }
    }
    if late.len() > WORDS {
        return Err("kenon's code for this cartridge is not in order (the start).".into());
    }
    if !late.is_empty() {
        let at = base + start_at as u32;
        let bytes = at_start(at, base, alloc, &late);
        room.bytes[start_at..start_at + bytes.len()].copy_from_slice(&bytes);
        words[7] = branch(false, place + 28, at);
    }
    code.bytes(Image::Arm9, place, words.len() * 4)?
        .copy_from_slice(words.map(u32::to_le_bytes).as_flattened());
    blocks.push(Block {
        slot: SLOT,
        bytes: room.bytes,
        base,
    });
    Ok(blocks)
}

/// Whose turn it is when one of the game's overlays is there.
fn window_of(region: &str) -> Option<&'static str> {
    match region {
        "ov093" | "ov094" | "ov095" | "ov096" => Some("battle"),
        "ov021" => Some("field"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_loader_reads_its_own_address_and_goes_back() {
        let at = 0x0207_8BC4;
        let w = loader(at, 0x023D_F000, 0x0208_6760, 0x0207_9264, 0x0208_6A50);
        for (i, want) in [(3, 0x0208_6760), (6, 0x0207_9264), (10, 0x0208_6A54)] {
            let from = at + i as u32 * 4 + 8;
            let offset = ((w[i] << 8) as i32 >> 6) as u32;
            assert_eq!(from.wrapping_add(offset), want);
        }
        // Both loads read the last word.
        for i in [1usize, 8] {
            assert_eq!(i + 2 + (w[i] & 0xFFF) as usize / 4, 11, "word {i}");
        }
    }

    #[test]
    fn an_entry_has_the_effect_its_chain_ends_at() {
        let part = |base, key: Option<&str>| handlers::Part {
            base,
            keys: key.map(|k| (k.into(), "1".into())).into_iter().collect(),
        };
        let rows: BTreeMap<usize, Row> = [
            (165, vec![part(22, None)]),
            (166, vec![part(165, None)]),
            (167, vec![part(22, Some("stages"))]),
            (168, vec![part(167, None)]),
            (169, vec![part(22, None), part(26, None)]),
            (170, vec![part(171, None)]),
            (171, vec![part(170, None)]),
            (30, vec![part(30, None)]),
            (172, vec![part(handlers::NAMED_FIRST, None)]),
        ]
        .into();
        let of = |id| effect_of(&rows, id);
        assert_eq!([of(165), of(166), of(30)], [Some(22), Some(22), Some(30)]);
        for id in [167, 168, 169, 170, 172] {
            assert_eq!(of(id), None, "{id}");
        }
    }

    #[test]
    fn our_code_ends_where_the_arena_does() {
        for game in cartridge("IRBO")
            .map(|_| ["IRBO", "IRAJ", "IRBD", "IRAF"])
            .unwrap()
        {
            let c = compiled(game).unwrap();
            let code = unhex(&c.code);
            assert_eq!(code[..4], MARK.to_le_bytes());
            assert_eq!(hex(&c.base) + code.len().next_multiple_of(32) as u32, TOP);
            // A jump stands in a function that no other one is in. Only the
            // gimmicks' version of a function takes the place of the
            // effects', which it has in it, and so comes after it.
            let mut at = HashMap::new();
            for (part, region, place, _) in &c.hooks {
                let before = at.insert((region, place), part.as_str());
                let fine = before.is_none()
                    || (before, part.as_str()) == (Some(EFFECT_PART), GIMMICK_PART);
                assert!(fine, "{game}: {region} {place}");
            }
            assert!(at.len() > 200, "{game}");
            // A mod's code reaches what it is linked with at any time.
            assert!(c.mods.len() > 100, "{game}");
            assert!((0x01FF_8000..0x01FF_C000).contains(&hex(&c.fast)), "{game}");
        }
    }

    /// The game's code never goes to a part of ours that is not there.
    #[test]
    fn code_that_takes_turns_is_there_when_it_is_called() {
        for game in ["IRBO", "IRAO", "IRBJ", "IRBS"] {
            let c = compiled(game).unwrap();
            let stays = hex(&c.base);
            for (name, ..) in WINDOWS {
                let w = &c.windows[name];
                let end = hex(&w.base) + (w.code.len() as u32 / 2).next_multiple_of(32);
                assert_eq!(end, stays, "{game} {name}");
            }
            for (part, region, _, to) in &c.hooks {
                let to = hex(to);
                if to >= stays {
                    continue;
                }
                let name = window_of(region).unwrap_or_else(|| panic!("{game} {region}"));
                let w = &c.windows[name];
                let from = match part.as_str() {
                    GIMMICK_PART => 0,
                    EFFECT_PART => w.effects,
                    _ => w.more,
                };
                assert!(to >= hex(&w.base) + from as u32, "{game} {region} {to:#x}");
            }
        }
    }

    #[test]
    fn every_cartridge_has_the_same_places() {
        let of = |c| {
            let c = cartridge(c).unwrap();
            c.places
                .iter()
                .map(|p| (&p.function, &p.how, p.is))
                .collect::<Vec<_>>()
        };
        for c in [
            "IRAO", "IRBF", "IRAF", "IRBD", "IRAD", "IRBI", "IRAI", "IRBS", "IRAS", "IRBJ", "IRAJ",
        ] {
            assert_eq!(of("IRBO"), of(c), "{c}");
        }
    }
}
