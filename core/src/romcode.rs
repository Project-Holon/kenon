//! The project's tables that the game keeps in its code, written there for
//! an exported ROM (`crate::romexport`): type matchups, shops, TM and HM
//! moves, item icons, icon colours and the numbers of the game's Poke Balls.
//!
//! Only bytes the game already reads are changed, so nothing new has to run.
//! What does not fit that way is a note, not an approximation.
//!
//! Shops: a list is reached through its table of pointers alone (checked in
//! every image that can be loaded with overlay 21), so the room of all lists
//! together is theirs to divide. A list that is part of another one shares
//! its place.
//!
//! Poke Balls: `BTL_SERVER_FLOW_GetBallCatchRate` (aletheia
//! `ov093/btl_server_flow.c`) holds the numbers in its instructions. They are
//! compared with the game's own before one is replaced.
//!
//! New overworld characters: `FLDMMDL_ObjCodeToTableIndex` (aletheia
//! `arm9/fldmmdl_save.c`) turns an object code into its row by the game's
//! three ranges and gives row 10 for any other. It is written again in its
//! own place, with a fourth range for the codes kenon gives. The function
//! takes a number and gives a number, so the test runs it for every code.

use std::collections::{BTreeMap, HashMap};
use std::fs;

use crate::addresses;
use crate::bridge::Bridge;
use crate::code::{Image, ARM9_ADDRESS};
use crate::project::Project;
use crate::rom::Rom;
use crate::rommods::ModCode;
use crate::romtypes::Types;
use crate::shops::{Line, MARTS, MAX_ITEMS, PRIZES};
use crate::{
    item_heal, machines, reference, romblock, romeffects, romgimmicks, romrules, romsave,
    romtables, shops, species_add, starters,
};

/// The tables this module takes, by their name in `eidos/tables/`.
pub(crate) const TABLES: [&str; 25] = [
    "mega",
    "z_moves",
    "max_moves",
    "tera",
    "gimmick_items",
    "particles",
    "type_chart",
    "shops",
    "machine_moves",
    "item_icons",
    "icon_palette",
    "item_heal",
    "balls",
    "move_handlers",
    "ability_handlers",
    "item_handlers",
    "move_kinds",
    "move_anims",
    "cries",
    "regional_dex",
    "pokedex",
    "types",
    "trainer_mons",
    "wild_forms",
    "machine_items",
];

pub(crate) const TYPES: usize = 17;
/// The rows of the game's own tables.
const ITEM_ICONS: usize = 627;
const ICON_COLORS: usize = 712;

const NOT_FOUND: &str = "The game's code does not read its table where kenon expects it.";

pub(crate) fn path(table: &str) -> String {
    format!("eidos/tables/{table}.txt")
}

/// What does not go in, or needs a word.
pub(crate) struct Word {
    /// Left out; else it is in, but was not checked.
    pub left: bool,
    pub title: String,
    pub detail: String,
    pub table: &'static str,
}

#[derive(Default)]
pub(crate) struct Applied {
    /// The changed images, unpacked, each with the tables it holds.
    pub images: Vec<(Image, Vec<u8>, Vec<&'static str>)>,
    /// Bytes of item records: item, place, value.
    pub items: Vec<(usize, usize, u8)>,
    pub words: Vec<Word>,
    /// Battle messages of eidos's effects.
    pub messages: Vec<romeffects::Message>,
    /// The table of overworld characters, with the new ones in code order.
    pub characters: Option<Vec<u8>>,
    /// Our own code and tables, as overlays (`crate::romblock`).
    pub blocks: Vec<romblock::Block>,
}

pub(crate) struct Code<'a> {
    rom: &'a Rom,
    pub(crate) room: romblock::Room,
    pub(crate) game: String,
    images: HashMap<Image, (u32, Vec<u8>, Vec<u8>)>,
    tables: HashMap<Image, Vec<&'static str>>,
}

impl Code<'_> {
    pub(crate) fn image(&mut self, image: Image) -> Result<&mut (u32, Vec<u8>, Vec<u8>), String> {
        if !self.images.contains_key(&image) {
            let (base, bytes) = match image {
                Image::Arm9 => (ARM9_ADDRESS, self.rom.arm9()),
                Image::Overlay(n) => {
                    let entry = self.rom.overlays().get(n as usize);
                    let base = entry.ok_or("The ROM misses a part of its code.")?.address;
                    (base, self.rom.overlay(n))
                }
            };
            let bytes = bytes.map_err(|e| e.to_string())?;
            self.images.insert(image, (base, bytes.clone(), bytes));
        }
        Ok(self.images.get_mut(&image).expect("just put in"))
    }

    pub(crate) fn at(&self, table: &str) -> Result<(Image, u32), String> {
        addresses::lookup(&self.game, table)
            .ok_or_else(|| "kenon does not know this cartridge's code.".into())
    }

    /// The bytes at an address, to read or change.
    pub(crate) fn bytes(&mut self, image: Image, at: u32, len: usize) -> Result<&mut [u8], String> {
        let (base, _, new) = self.image(image)?;
        let from = at.wrapping_sub(*base) as usize;
        new.get_mut(from..from.saturating_add(len))
            .ok_or_else(|| "A table is not where kenon expects it in this ROM.".into())
    }

    pub(crate) fn words(
        &mut self,
        image: Image,
        at: u32,
        count: usize,
    ) -> Result<Vec<u32>, String> {
        let raw = self.bytes(image, at, count * 4)?;
        Ok(raw
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| u32::from_le_bytes(*b))
            .collect())
    }

    /// Puts a longer copy of a table in the block and points a word at it.
    pub(crate) fn point(
        &mut self,
        image: Image,
        word: u32,
        table: u32,
        bytes: &[u8],
    ) -> Result<(), String> {
        if self.bytes(image, word, 4)? != table.to_le_bytes() {
            return Err("A table is not where kenon expects it in this ROM.".into());
        }
        let start = self.room.put(bytes);
        self.room.point(image, word, start);
        Ok(())
    }

    pub(crate) fn holds(&mut self, image: Image, table: &'static str) {
        self.tables.entry(image).or_default().push(table);
    }
}

pub(crate) fn left(
    words: &mut Vec<Word>,
    table: &'static str,
    title: &str,
    detail: impl Into<String>,
) {
    words.push(Word {
        left: true,
        title: title.into(),
        detail: detail.into(),
        table,
    });
}

/// `a/0/1/6` for 16.
pub(crate) fn arc_path(arc: u16) -> String {
    format!("a/{}/{}/{}", arc / 100, arc / 10 % 10, arc % 10)
}

/// Puts the project's tables into the code. Nothing is written to disk.
pub(crate) fn apply(
    rom: &Rom,
    project: &Project,
    bridge: &Bridge,
    rules: &romrules::Rules,
    types: Option<&Types>,
    mods: Option<ModCode>,
) -> Result<Applied, String> {
    let mut code = Code {
        rom,
        room: romblock::Room::default(),
        game: rom.identity.game_code.clone(),
        images: HashMap::new(),
        tables: HashMap::new(),
    };
    let mut out = Applied::default();
    let language = reference::language_of(rom).unwrap_or("");
    let has = |t: &str| project.root.join(path(t)).is_file();
    if let Some(types) = types {
        code.room.types = Some(types.put(&mut code)?);
        if types.crowded > 0 {
            left(&mut out.words, "types", "Colors of some new types", "The game's type icons leave six colors free, two for each new type. The other new types have the nearest of the game's.");
        }
    } else if has("type_chart") {
        type_chart(&mut code, project, &mut out.words)?;
    }
    if has("shops") {
        shop_lists(&mut code, project, &mut out.words)?;
    }
    if has("machine_moves") {
        machine_moves(&mut code, project)?;
    }
    if has("item_icons") {
        item_icons(&mut code, project, &mut out.words)?;
    }
    if has("icon_palette") {
        icon_colors(&mut code, project, &mut out.words)?;
    }
    starter_screen(&mut code, project)?;
    romtables::put(bridge, project, language, &mut code, &mut out.words, rules)?;
    out.characters = characters(&mut code, project)?;
    let kept = mods.as_ref().is_some_and(ModCode::keeps);
    code.room.mods = mods;
    if romsave::grow(&mut code, project, !rules.is_empty() || kept)? {
        out.words.push(Word {
            left: false,
            title: "Larger save".into(),
            detail: "What the mod adds needs more room in the save. A save made with the original game does not load in this ROM, and a downloaded musical can be a little smaller.".into(),
            table: "",
        });
    }
    romblock::raise(&mut code, project)?;
    let mut messages = romeffects::put(&mut code, project, language, rules, &mut out.words);
    if romgimmicks::on(project) {
        let more = romgimmicks::put(&mut code, project, bridge, language, &mut out.words)?;
        messages.get_or_insert_default().extend(more);
    }
    if has("item_heal") {
        item_heals(project, messages.is_some(), &mut out);
    }
    match messages {
        Some(messages) => out.messages = messages,
        None => romblock::effects(&mut code, project, &mut out.words)?,
    }
    romblock::own_code(&mut code, bridge, project, &mut out.words);
    out.blocks = romblock::finish(&mut code)?;
    let (_, old, new) = code.image(Image::Arm9)?;
    if old[..SECURE] != new[..SECURE] {
        return Err(
            "The start of the game's program must stay as it is. Nothing was saved.".into(),
        );
    }
    for (image, (_, old, new)) in code.images {
        if old != new {
            let tables = code.tables.remove(&image).unwrap_or_default();
            out.images.push((image, new, tables));
        }
    }
    out.images.sort_by_key(|(i, ..)| match i {
        Image::Arm9 => 0,
        Image::Overlay(n) => 1 + *n as usize,
    });
    Ok(out)
}

fn type_chart(code: &mut Code, project: &Project, words: &mut Vec<Word>) -> Result<(), String> {
    const TITLE: &str = "Type matchups";
    let mut rows = Vec::new();
    for (attacker, line) in project.table_lines("type_chart") {
        let row: Option<Vec<u8>> = line
            .split('#')
            .next()
            .unwrap_or("")
            .split_whitespace()
            .map(|w| w.parse().ok().filter(|v| [0, 2, 4, 8].contains(v)))
            .collect();
        match row {
            Some(row) if attacker < TYPES && row.len() <= TYPES => rows.push((attacker, row)),
            // A new type, or a line that does not read.
            _ => {
                left(
                    words,
                    "type_chart",
                    TITLE,
                    "The game's table holds its own 17 types. With new types in it, the ROM keeps the game's matchups.",
                );
                return Ok(());
            }
        }
    }
    let (image, at) = code.at("type_chart")?;
    let table = code.bytes(image, at, TYPES * TYPES)?;
    if !table.iter().all(|v| [0, 2, 4, 8].contains(v)) {
        return Err("The type chart is not where kenon expects it in this ROM.".into());
    }
    for (a, row) in rows {
        table[a * TYPES..a * TYPES + row.len()].copy_from_slice(&row);
    }
    code.holds(image, "type_chart");
    Ok(())
}

/// Lists of one kind in the room the game's own lists had. `room` is where
/// each list was, `unit` the bytes of an entry. Gives each list's new
/// address and the bytes to put in the room, or an error when they do not fit.
fn divide(room: &[(u32, usize)], lists: &[Vec<u8>], unit: usize) -> Result<Placing, ()> {
    let mut runs: Vec<(u32, u32)> = Vec::new();
    let mut sorted: Vec<_> = room.iter().filter(|r| r.1 > 0).collect();
    sorted.sort();
    for &&(at, len) in &sorted {
        match runs.last_mut() {
            Some(last) if at <= last.1 => last.1 = last.1.max(at + len as u32),
            _ => runs.push((at, at + len as u32)),
        }
    }
    let mut order: Vec<usize> = (0..lists.len()).collect();
    order.sort_by_key(|&i| (std::cmp::Reverse(lists[i].len()), i));
    let mut placed: Vec<(u32, &[u8])> = Vec::new();
    let mut at = vec![0; lists.len()];
    for i in order {
        let list = lists[i].as_slice();
        let shared = placed.iter().find_map(|(start, other)| {
            let found = (0..=other.len() - list.len())
                .step_by(unit)
                .find(|&o| other[o..].starts_with(list))?;
            Some(start + found as u32)
        });
        if let Some(a) = shared {
            at[i] = a;
            continue;
        }
        // The smallest run that takes it, so the large ones stay whole.
        let run = runs
            .iter_mut()
            .filter(|r| (r.1 - r.0) as usize >= list.len())
            .min_by_key(|r| r.1 - r.0);
        match run {
            Some(run) => {
                at[i] = run.0;
                run.0 += list.len() as u32;
                placed.push((at[i], list));
            }
            None => return Err(()),
        }
    }
    let bytes = placed.into_iter().map(|(a, b)| (a, b.to_vec())).collect();
    Ok(Placing { at, bytes })
}

struct Placing {
    at: Vec<u32>,
    bytes: Vec<(u32, Vec<u8>)>,
}

/// One kind of shop: its lists, counts and pointers.
fn shop_kind(
    code: &mut Code,
    (counts, pointers): (&str, &str),
    n: usize,
    unit: usize,
    mine: &BTreeMap<usize, Vec<u8>>,
) -> Result<Result<(), ()>, String> {
    let (image, counts_at) = code.at(counts)?;
    let (_, pointers_at) = code.at(pointers)?;
    let count = code.bytes(image, counts_at, n)?.to_vec();
    let at = code.words(image, pointers_at, n)?;
    let room: Vec<(u32, usize)> = (0..n).map(|i| (at[i], count[i] as usize * unit)).collect();
    let mut lists = Vec::new();
    for (i, &(at, len)) in room.iter().enumerate() {
        let game = code.bytes(image, at, len)?.to_vec();
        lists.push(mine.get(&i).cloned().unwrap_or(game));
    }
    let placing = if (0..n).all(|i| lists[i].len() <= room[i].1) {
        // Every list has its own place.
        Placing {
            at,
            bytes: (0..n).map(|i| (room[i].0, lists[i].clone())).collect(),
        }
    } else {
        only_the_table(code, image, pointers_at, n, &room)?;
        match divide(&room, &lists, unit) {
            Ok(p) => p,
            Err(()) => return Ok(Err(())),
        }
    };
    for (at, bytes) in &placing.bytes {
        code.bytes(image, *at, bytes.len())?.copy_from_slice(bytes);
    }
    for (i, list) in lists.iter().enumerate() {
        code.bytes(image, counts_at + i as u32, 1)?[0] = (list.len() / unit) as u8;
        code.bytes(image, pointers_at + i as u32 * 4, 4)?
            .copy_from_slice(&placing.at[i].to_le_bytes());
    }
    Ok(Ok(()))
}

/// Stops when code outside the table points into a list: moving the lists
/// would then change what it reads. Images whose place in memory overlaps
/// the shops' overlay are never loaded with it.
fn only_the_table(
    code: &mut Code,
    image: Image,
    table: u32,
    n: usize,
    room: &[(u32, usize)],
) -> Result<(), String> {
    let (base, bytes, _) = code.image(image)?;
    let (from, to) = (*base, *base + bytes.len() as u32);
    let mut images = vec![(from, bytes.clone())];
    let rom = code.rom;
    images.push((ARM9_ADDRESS, rom.arm9().map_err(|e| e.to_string())?));
    for (i, o) in rom.overlays().iter().enumerate() {
        if o.address >= to || o.address + o.size <= from {
            let bytes = rom.overlay(i as u16).map_err(|e| e.to_string())?;
            images.push((o.address, bytes));
        }
    }
    for (base, bytes) in images {
        for (i, w) in bytes.as_chunks::<4>().0.iter().enumerate() {
            let (at, v) = (base + i as u32 * 4, u32::from_le_bytes(*w));
            let own = (table..table + n as u32 * 4).contains(&at);
            if !own && room.iter().any(|r| (r.0..r.0 + r.1 as u32).contains(&v)) {
                return Err(format!(
                    "Something else in the game points into the shop lists (at {at:#010X})."
                ));
            }
        }
    }
    Ok(())
}

fn shop_lists(code: &mut Code, project: &Project, words: &mut Vec<Word>) -> Result<(), String> {
    let text = fs::read_to_string(project.root.join(path("shops"))).map_err(|e| e.to_string())?;
    let (mut marts, mut prizes) = (BTreeMap::new(), BTreeMap::new());
    for line in text.lines() {
        // As in eidos, a list with no item or too many is the game's.
        match shops::parse(line) {
            Some(Line::Mart(n, v)) if (1..=MAX_ITEMS).contains(&v.len()) => {
                marts.insert(n, v.iter().flat_map(|i| i.to_le_bytes()).collect());
            }
            Some(Line::Prize(n, v)) if (1..=MAX_ITEMS).contains(&v.len()) => {
                let row =
                    |&(i, p): &(u16, u16)| [(i as u32).to_le_bytes(), (p as u32).to_le_bytes()];
                prizes.insert(n, v.iter().flat_map(row).flatten().collect());
            }
            _ => {}
        }
    }
    let kinds = [
        (
            "Poké Mart stock",
            ("shop_counts", "shop_lists"),
            MARTS,
            2,
            marts,
        ),
        (
            "Battle Subway prizes",
            ("bp_counts", "bp_lists"),
            PRIZES,
            8,
            prizes,
        ),
    ];
    for (title, tables, n, unit, mine) in kinds {
        if mine.is_empty() {
            continue;
        }
        match shop_kind(code, tables, n, unit, &mine)? {
            Ok(()) => {}
            Err(()) => left(
                words,
                "shops",
                title,
                "The game has room for the length of its own lists. These do not fit, so the ROM keeps the game's. A list can grow by about as much as others shrink.",
            ),
        }
    }
    let (image, _) = code.at("shop_counts")?;
    code.holds(image, "shops");
    Ok(())
}

fn machine_moves(code: &mut Code, project: &Project) -> Result<(), String> {
    let text =
        fs::read_to_string(project.root.join(path("machine_moves"))).map_err(|e| e.to_string())?;
    let (image, at) = code.at("machine_moves")?;
    let table = code.bytes(image, at, machines::COUNT * 2)?;
    for line in text.lines() {
        let row = line.split('#').next().unwrap_or("").split_once('=');
        let Some((i, mv)) =
            row.and_then(|(k, v)| Some((machines::index_of(k)?, v.trim().parse::<u16>().ok()?)))
        else {
            continue;
        };
        // The move of a new TM is in its own table (`crate::romtables`).
        if i < machines::COUNT {
            let at = machines::table_index(i) * 2;
            table[at..at + 2].copy_from_slice(&mv.to_le_bytes());
        }
    }
    code.holds(image, "machine_moves");
    Ok(())
}

fn item_icons(code: &mut Code, project: &Project, words: &mut Vec<Word>) -> Result<(), String> {
    let (image, at) = code.at("item_icons")?;
    let rows = project.table_rows("item_icons");
    let count = romblock::last(project, "items").max(ITEM_ICONS - 1) + 1;
    let mut table = code.bytes(image, at, ITEM_ICONS * 4)?.to_vec();
    // An item without a row shows the picture of item 0, as in eidos.
    for _ in ITEM_ICONS..count {
        table.extend_from_within(..4);
    }
    for (item, row) in rows {
        if let ([chr, pal, ..], true) = (&row[..], item < count) {
            table[item * 4..item * 4 + 2].copy_from_slice(&(*chr as u16).to_le_bytes());
            table[item * 4 + 2..item * 4 + 4].copy_from_slice(&(*pal as u16).to_le_bytes());
        }
    }
    if count == ITEM_ICONS {
        code.bytes(image, at, ITEM_ICONS * 4)?
            .copy_from_slice(&table);
    } else if !romblock::move_table(code, at, table, 2)? {
        left(words, "item_icons", "Icons of new items", NOT_FOUND);
    }
    code.holds(image, "item_icons");
    Ok(())
}

fn icon_colors(code: &mut Code, project: &Project, words: &mut Vec<Word>) -> Result<(), String> {
    let (image, at) = code.at("icon_palette")?;
    let rows = project.table_rows("icon_palette");
    let count = rows.keys().max().map_or(0, |v| v + 1).max(ICON_COLORS);
    let mut table = code.bytes(image, at, ICON_COLORS)?.to_vec();
    table.resize(count, 0);
    for (icon, row) in rows {
        if !row.is_empty() {
            table[icon] = species_add::row_byte(&row);
        }
    }
    if count == ICON_COLORS {
        code.bytes(image, at, ICON_COLORS)?.copy_from_slice(&table);
    } else if !romblock::move_table(code, at, table, 1)? {
        left(
            words,
            "icon_palette",
            "Icon colors of new Pokémon",
            NOT_FOUND,
        );
    }
    code.holds(image, "icon_palette");
    Ok(())
}

/// Amounts an item's record can hold go there; for the others the record
/// gets the nearest amount, and a note says so.
/// The amounts in the items' records. Our code has the `exact` ones when it
/// is there.
fn item_heals(project: &Project, exact: bool, out: &mut Applied) {
    let mut near = false;
    for (item, line) in project.table_lines("item_heal") {
        let heal = item_heal::parse_line(&line);
        if let Some(hp) = heal.hp {
            let (byte, exact) = hp.byte();
            out.items.push((item, item_heal::HP_BYTE, byte));
            near |= !exact;
        }
        if let Some(n) = heal.held {
            out.items
                .push((item, item_heal::HELD_BYTE, n.min(255) as u8));
            near |= n > 255;
        }
    }
    if near && !exact {
        left(
            &mut out.words,
            "item_heal",
            "Exact healing amounts",
            "An item of the game holds 1 to 252 HP, a quarter, half or all, and 1 to 255 HP for a held item. Other amounts are the nearest of these in the ROM.",
        );
    }
}

/// The species of the starter screen (ov223 `sPselIds`): the rule kenon's
/// Starters page writes, as numbers.
fn starter_screen(code: &mut Code, project: &Project) -> Result<(), String> {
    let Some(species) = starters::own_rule(project) else {
        return Ok(());
    };
    let bytes = |s: [u16; 3]| s.map(u16::to_le_bytes).concat();
    let game = bytes(starters::GAME);
    let (_, old, new) = code.image(Image::Overlay(STARTER_SCREEN))?;
    let mut found = (0..old.len() - game.len()).filter(|&i| old[i..].starts_with(&game));
    let (Some(at), None) = (found.next(), found.next()) else {
        return Err("The starter screen is not what kenon expects.".into());
    };
    new[at..at + game.len()].copy_from_slice(&bytes(species));
    Ok(())
}
const STARTER_SCREEN: u16 = 223;

/// `FLDMMDL_ObjCodeToTableIndex`, the same bytes in every cartridge.
const ROW_OF_CODE: [u16; 32] = [
    0x28DF, 0xD318, 0x2201, 0x0312, 0x4290, 0xD307, 0x490A, 0x4288, 0xD204, 0x3ADF, 0x1A80, 0x0400,
    0x0C00, 0x4770, 0x2102, 0x0309, 0x4288, 0xD307, 0x310A, 0x4288, 0xD204, 0x4904, 0x1A40, 0x0400,
    0x0C00, 0x4770, 0x200A, 0x4770, 0x1236, 0x0000, 0x1CEB, 0x0000,
];
/// Its new form, for `n` codes from 0x3000 on.
fn row_of_code(n: u16) -> [u16; 32] {
    [
        0x28DF, //  0 cmp  r0, #0xDF
        0xD314, //  1 bcc  23          row = code
        0x2101, //  2 movs r1, #1
        0x0309, //  3 lsls r1, #12     r1 = 0x1000
        0x1A40, //  4 subs r0, r0, r1  code - 0x1000
        0x4A0A, //  5 ldr  r2, [26]    0x236 codes
        0x4290, //  6 cmp  r0, r2
        0xD201, //  7 bcs  10
        0x30DF, //  8 adds r0, #0xDF
        0x4770, //  9 bx   lr
        0x1A40, // 10 subs r0, r0, r1  code - 0x2000
        0x280A, // 11 cmp  r0, #10
        0xD304, // 12 bcc  18
        0x1A40, // 13 subs r0, r0, r1  code - 0x3000
        0x4A06, // 14 ldr  r2, [28]    n codes
        0x4290, // 15 cmp  r0, r2
        0xD203, // 16 bcs  21
        0x300A, // 17 adds r0, #10
        0x4A05, // 18 ldr  r2, [30]    row 0x315 and on
        0x1880, // 19 adds r0, r0, r2
        0x4770, // 20 bx   lr
        0x200A, // 21 movs r0, #10
        0x4770, // 22 bx   lr
        0x4770, // 23 bx   lr
        0x46C0, // 24 nop
        0x46C0, // 25 nop
        0x0236, 0x0000, n, 0x0000, 0x0315, 0x0000,
    ]
}

const CHARACTER_ROW: usize = 28;
const GAME_CHARACTERS: usize = 799;

/// Gives the game's lookup the new characters' codes, and their rows in the
/// order of their codes. `None` when the project has no new ones.
fn characters(code: &mut Code, project: &Project) -> Result<Option<Vec<u8>>, String> {
    use crate::characters::{FIRST_NEW_CODE, LAST_NEW_CODE, MOST_ROWS};
    let Some(table) = project.member(48, 0) else {
        return Ok(None);
    };
    let table = crate::lz::decompress_if_compressed(&table).into_owned();
    let start = 4 + GAME_CHARACTERS * CHARACTER_ROW;
    let mut new: BTreeMap<usize, &[u8]> = BTreeMap::new();
    for row in table
        .get(start..)
        .unwrap_or(&[])
        .as_chunks::<CHARACTER_ROW>()
        .0
    {
        let c = u16::from_le_bytes([row[0], row[1]]);
        if (FIRST_NEW_CODE..=LAST_NEW_CODE).contains(&c) {
            new.insert((c - FIRST_NEW_CODE) as usize, row);
        }
    }
    let Some((&last, _)) = new.last_key_value() else {
        return Ok(None);
    };
    let old: Vec<u8> = ROW_OF_CODE.iter().flat_map(|h| h.to_le_bytes()).collect();
    let (_, game, main) = code.image(Image::Arm9)?;
    let found: Vec<usize> = (SECURE..game.len() - old.len())
        .step_by(4)
        .filter(|&i| game[i..].starts_with(&old))
        .collect();
    let [at] = found[..] else {
        return Ok(None);
    };
    if GAME_CHARACTERS + last >= MOST_ROWS {
        return Ok(None);
    }
    let bytes = row_of_code(last as u16 + 1).map(u16::to_le_bytes);
    main[at..at + old.len()].copy_from_slice(bytes.as_flattened());
    // A code nobody has keeps the look of row 10, as the game gives it.
    let other = table[4 + 10 * CHARACTER_ROW..4 + 11 * CHARACTER_ROW].to_vec();
    let mut out = table[..start].to_vec();
    for i in 0..=last {
        out.extend_from_slice(new.get(&i).copied().unwrap_or(&other));
    }
    let rows = (GAME_CHARACTERS + last + 1) as u32;
    out[..4].copy_from_slice(&rows.to_le_bytes());
    Ok(Some(out))
}

/// The ARM9's first bytes, which are never packed: the secure area.
pub(crate) const SECURE: usize = 0x4000;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_share_and_move() {
        let list = |v: &[u8]| v.to_vec();
        // Two runs: 4 and 6 bytes.
        let room = [(100, 4), (200, 2), (202, 4)];
        let lists = [list(&[1, 2]), list(&[9, 9, 1, 2, 3, 4]), list(&[3, 4])];
        let p = divide(&room, &lists, 2).unwrap_or_else(|_| panic!("fits"));
        assert_eq!(p.at, [202, 200, 204]);
        assert_eq!(p.bytes, [(200, list(&[9, 9, 1, 2, 3, 4]))]);
        // Sharing starts on whole entries only.
        let lists = [
            list(&[1, 2, 3, 4, 5, 6]),
            list(&[2, 3, 4, 5]),
            list(&[7, 7]),
        ];
        assert!(divide(&room, &lists, 2).is_err());
    }

    /// Runs the few Thumb instructions of the two lookups; `None` for any
    /// other one, and for a read outside the function.
    fn run(f: &[u16; 32], code: u32) -> Option<u32> {
        let mut r = [code, 0, 0, 0, 0, 0, 0, 0];
        let (mut pc, mut carry) = (0usize, false);
        for _ in 0..40 {
            let op = *f.get(pc)?;
            let (d, imm) = ((op >> 8 & 7) as usize, (op & 0xFF) as u32);
            let (lo, mid, hi) = (
                (op & 7) as usize,
                (op >> 3 & 7) as usize,
                (op >> 6 & 7) as usize,
            );
            let shift = (op >> 6 & 31) as u32;
            pc += 1;
            match op {
                0x4770 => return Some(r[0]),
                0x2000..0x2800 => r[d] = imm,
                0x2800..0x3000 => carry = r[d] >= imm,
                0x3000..0x3800 => r[d] = r[d].wrapping_add(imm),
                0x3800..0x4000 => r[d] = r[d].wrapping_sub(imm),
                0x4280..0x42C0 => carry = r[lo] >= r[mid],
                0x1800..0x1A00 => r[lo] = r[mid].wrapping_add(r[hi]),
                0x1A00..0x1C00 => r[lo] = r[mid].wrapping_sub(r[hi]),
                0x0001..0x0800 => r[lo] = r[mid] << shift,
                0x0800..=0x0FFF => r[lo] = r[mid] >> shift,
                0x4800..0x5000 => {
                    // The function starts on a word.
                    let at = ((pc + 1) & !1) + imm as usize * 2;
                    r[d] = *f.get(at)? as u32 | (*f.get(at + 1)? as u32) << 16;
                }
                0xD200..0xD400 => {
                    let taken = carry == (op < 0xD300);
                    if taken {
                        pc = (pc as isize + 1 + (imm as u8 as i8) as isize) as usize;
                    }
                }
                _ => return None,
            }
        }
        None
    }

    #[test]
    fn every_character_code_finds_its_row() {
        let game = |c: u32| match c {
            0..0xDF => c,
            0x1000..0x1236 => c - 0xF21,
            0x2000..0x200A => c - 0x1CEB,
            _ => 10,
        };
        for n in [1u32, 2, 77, 255, 256, 1541] {
            let new = row_of_code(n as u16);
            for c in 0..=0x1_0000 {
                // The runner gives the game's own function its known answers.
                assert_eq!(run(&ROW_OF_CODE, c), Some(game(c)), "{c:#x}");
                let row = if (0x3000..0x3000 + n).contains(&c) {
                    c - 0x3000 + 799
                } else {
                    game(c)
                };
                assert_eq!(run(&new, c), Some(row), "{n} {c:#x}");
            }
        }
    }
}
