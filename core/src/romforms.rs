//! The pictures of forms a project adds, for an exported ROM.
//!
//! A species' record names its first form's picture. eidos reads a number
//! from 715 as the slot itself (sdk/form_gfx.c). The game adds 652 to every
//! number, and looks for the palettes of forms that only change color in a
//! list of its own. Here the records get the numbers the game needs, and
//! those palettes go behind the archive's files.

use std::collections::BTreeMap;

use crate::species_add::{FIRST_NEW, GAME_FORM_PALETTES, GAME_FORM_SLOTS, SHARED};

const PICTURE: usize = 0x1E;
const COUNT: usize = 0x20;
const FLAGS: usize = 0x21;
/// Files of one Pokémon in the archive, and where its palettes are.
const SET: usize = 20;
const PALETTE: usize = 18;

/// What a species' record says of its forms: the first one's slot, how many
/// forms there are besides its own, and whether they share its sprite. None
/// when the game finds their pictures by itself.
fn added(record: &[u8]) -> Option<(usize, usize, bool)> {
    let picture = record.get(PICTURE..PICTURE + 2)?;
    let slot = u16::from_le_bytes([picture[0], picture[1]]) as usize;
    let forms = (*record.get(COUNT)? as usize).saturating_sub(1);
    (slot >= FIRST_NEW && forms > 0).then_some((slot, forms, record.get(FLAGS)? & SHARED != 0))
}

/// The numbers for the records of `species`. The palettes of forms that share
/// a sprite are added to `sprites`, the archive's files.
pub(crate) fn numbers(
    species: &BTreeMap<usize, Vec<u8>>,
    sprites: &mut Vec<Vec<u8>>,
) -> BTreeMap<usize, u16> {
    let mut out = BTreeMap::new();
    for (&id, record) in species {
        let Some((slot, forms, shared)) = added(record) else {
            continue;
        };
        let number = if shared {
            let first = sprites.len().saturating_sub(GAME_FORM_PALETTES).div_ceil(2);
            let at = GAME_FORM_PALETTES + first * 2;
            sprites.resize(at, Vec::new());
            for file in (0..forms).flat_map(|f| [0, 1].map(|c| (slot + f) * SET + PALETTE + c)) {
                sprites.push(sprites.get(file).cloned().unwrap_or_default());
            }
            first
        } else {
            slot - GAME_FORM_SLOTS
        };
        out.insert(id, number as u16);
    }
    out
}

pub(crate) fn set(record: &mut [u8], number: u16) {
    record[PICTURE..PICTURE + 2].copy_from_slice(&number.to_le_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(slot: u16, count: u8, flags: u8) -> Vec<u8> {
        let mut r = vec![0; 60];
        set(&mut r, slot);
        r[COUNT] = count;
        r[FLAGS] = flags;
        r
    }

    #[test]
    fn a_form_gets_the_number_the_game_needs() {
        let records = [
            (545, record(715, 2, 0)),
            (493, record(1, 17, SHARED)),
            (1, record(716, 3, SHARED)),
        ];
        // Slots 715 to 717, each file with its own number in it.
        let mut sprites: Vec<Vec<u8>> = (0..718 * SET)
            .map(|i| (i as u32).to_le_bytes().to_vec())
            .collect();
        let numbers = numbers(&records.into(), &mut sprites);
        // The game's: 0x32F0 + 20 * number, icons 1311 + 2 * number.
        assert_eq!(0x32F0 + 20 * numbers[&545] as usize, 715 * SET);
        assert_eq!(1311 + 2 * numbers[&545] as usize, 715 * 2 + 7);
        assert!(!numbers.contains_key(&493), "the game's own forms stay");
        // The game's: 0x37AD + 2 * (number + form - 1) + shiny.
        for (form, shiny) in [(1, 0), (1, 1), (2, 0), (2, 1)] {
            let at = 0x37AD + 2 * (numbers[&1] as usize + form - 1) + shiny;
            let from = (716 + form - 1) * SET + PALETTE + shiny;
            assert!(at >= 718 * SET);
            assert_eq!(sprites[at], (from as u32).to_le_bytes());
        }
    }
}
