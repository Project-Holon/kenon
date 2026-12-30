//! A save with room for what the project adds, worked out at each export.
//!
//! The save chip (512 KB) holds two copies of the game's data, then seven
//! smaller areas, then three that stay where they are (aletheia
//! `arm9/save_control.c`, `_MainSaveDesc` and `_ExtraSaveDescs`):
//!
//! ```text
//! 00000 24000   the data, twice
//! 48000         battle records, C-Gear skin, Battle Institute
//! 56000 20000   a downloaded musical
//! 76000         Pokedex skin, Hall of Fame, the Pokemon in Dream World
//! ```
//!
//! The game reads these places from a table, and lays out the blocks inside
//! the data from the size each one's function gives. So a block that gives a
//! larger size moves the ones after it, and when the data no longer fits, both
//! copies grow, the areas after them move up, and the musical gives the room.
//!
//! The Pokedex's block has bits for species up to 672. After them come two
//! bytes for each species from 673 on (core/rom/dex.c). A block's size is
//! rounded up to where the next one starts anyway, so a later export that
//! still fits reads the saves of an earlier one. A mod with rules has more
//! behind them, always of one size.
//!
//! The game accepts a save whose data ends in its magic number. A larger
//! layout has its own, so the ROM does not read the original game's save, or
//! one of another layout, as something it is not.

use crate::code::Image;
use crate::project::Project;
use crate::romblock;
use crate::romblock::{last, SavePlaces};
use crate::romcode::Code;

/// The Pokedex: its block, its size in the game, and the last species with
/// bits in it.
const DEX: usize = 0x37;
const DEX_SIZE: u32 = 0x4D4;
const DEX_FLAGS: usize = 672;
/// What the mod's rules and settings keep, at the block's end
/// (core/rom/store.c).
const STORE: u32 = 0x1800;
/// Both copies, and the most one of them holds.
const COPY: u32 = 0x2_4000;
/// The game's magic number, `_MainSaveDesc.magic`.
const MAGIC: u32 = 0x3105_3527;
/// The areas after the copies that move, the musical last.
const MOVES: u32 = 7;
const MUSICAL: u32 = 0x2_0000;
/// The unit the save chip is written in.
const PAGE: u32 = 0x1000;
/// Two bytes behind each block (count and checksum), twice.
const TAIL: u32 = 4;

/// What the project's save needs beyond the game's.
#[derive(Debug, PartialEq, Eq)]
struct Layout {
    /// The Pokedex block's new size.
    dex: u32,
    /// What each copy of the data grows by.
    grows: u32,
    magic: u32,
}

/// Where a block of `size` bytes puts the next one.
fn slot(size: u32) -> u32 {
    (size + TAIL).next_multiple_of(0x100)
}

fn layout(species: usize, store: bool) -> Option<Layout> {
    if species <= DEX_FLAGS && !store {
        return None;
    }
    let need = DEX_SIZE + species.saturating_sub(DEX_FLAGS) as u32 * 2;
    let store = if store { STORE } else { 0 };
    let dex = slot(need) + store - TAIL;
    let more = slot(dex) - slot(DEX_SIZE);
    Some(Layout {
        dex,
        grows: more.next_multiple_of(PAGE),
        // Sizes are below 0x10000, so another layout has another number.
        magic: MAGIC ^ dex << 16 ^ u32::from(store > 0),
    })
}

/// Gives the save room for the project's species. False when the game's own
/// has it.
pub(crate) fn grow(code: &mut Code, project: &Project, store: bool) -> Result<bool, String> {
    let species = last(project, "species");
    let Some(new) = layout(species, store) else {
        return Ok(false);
    };
    let SavePlaces {
        areas,
        heaps,
        main: size_of_main,
        work,
    } = romblock::save_places(&code.game)?;
    let odd = || "The game's save is not laid out as kenon expects.".to_string();

    // The two copies: blocks, their count, where each copy is, its size.
    let main = code.words(Image::Arm9, areas, 6)?;
    if main[1..] != [0x45, 0, COPY, COPY, MAGIC] {
        return Err(odd());
    }
    let size = COPY + new.grows;
    set(code, areas + 12, &[size, size, new.magic])?;

    // The areas after them.
    let moved = new.grows * 2;
    for i in 0..MOVES {
        let at = areas + 24 * (i + 1);
        let area = code.words(Image::Arm9, at, 6)?;
        if area[1] != 1 || area[5] != MAGIC || !(COPY * 2..COPY * 2 + MUSICAL).contains(&area[2]) {
            return Err(odd());
        }
        set(code, at + 8, &[area[2] + moved, area[3] + moved])?;
        if i + 1 < MOVES {
            continue;
        }
        // The musical ends where it did, so it holds less.
        if area[4] != MUSICAL {
            return Err(odd());
        }
        set(code, at + 16, &[MUSICAL - moved])?;
        let function = code.words(Image::Arm9, area[0] + 4, 1)?[0] & !1;
        // movs r0, #0x7F; lsls r0, r0, #10; bx lr
        let bytes = code.bytes(Image::Arm9, function, 6)?;
        if bytes != [0x7F, 0x20, 0x80, 0x02, 0x70, 0x47] {
            return Err(odd());
        }
        bytes[0] -= (moved >> 10) as u8;
    }

    // The Pokedex's block.
    let block = code.words(Image::Arm9, main[0] + DEX as u32 * 12, 2)?;
    let function = block[1] & !1;
    let literal = code.words(Image::Arm9, function, 2)?;
    if block[0] != DEX as u32 || literal != [0x4770_4800, DEX_SIZE] {
        return Err(odd());
    }
    set(code, function + 4, &[new.dex])?;

    // The game keeps one copy in memory all the time, in a heap of its own,
    // and takes room for the other while it loads. The heap both are in grows
    // by the same, into memory no heap has.
    let heap = code.words(Image::Arm9, heaps, 4)?;
    if heap != [0x6000, 0, size_of_main, 0] {
        return Err(odd());
    }
    set(code, heaps + 8, &[heap[2] + moved])?;
    // movs r2, #0x25, shifted left by 12 below
    let pages = code.bytes(Image::Arm9, work, 2)?;
    if pages != [0x25, 0x22] {
        return Err(odd());
    }
    pages[0] += (new.grows / PAGE) as u8;
    code.room.taken = moved as usize;
    code.room.larger_dex = species > DEX_FLAGS;
    code.room.store = store;
    Ok(true)
}

fn set(code: &mut Code, at: u32, words: &[u32]) -> Result<(), String> {
    let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    code.bytes(Image::Arm9, at, bytes.len())?
        .copy_from_slice(&bytes);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_save_grows_only_when_it_must() {
        assert_eq!(layout(0, false), None);
        assert_eq!(layout(672, false), None);
        let first = layout(715, false).unwrap();
        assert_eq!((first.dex, first.grows), (0x5FC, 0x1000));
        // The same save up to the next step, then another one.
        assert_eq!(layout(820, false).unwrap(), first);
        let next = layout(821, false).unwrap();
        assert_eq!((next.dex, next.grows), (0x6FC, 0x1000));
        assert_ne!(next.magic, first.magic);
        // The most kenon allows.
        let most = layout(crate::species_add::CEILING, false).unwrap();
        assert_eq!((most.dex, most.grows), (0xFFC, 0x1000));
        let rules = layout(0, true).unwrap();
        assert_eq!((rules.dex, rules.grows), (0x1CFC, 0x2000));
    }
}
