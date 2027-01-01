//! The two pairs of games: Black and White, Black 2 and White 2.
//!
//! The second pair has the first one's files and tables, most of them under
//! another number. kenon names an archive by the number Black and White give
//! it (`Member::arc`, docs/ui-assets-inventory.md), and [`Pair`] says which
//! file that is in the game at hand. So a page reads "the Pokemon icons are
//! archive 7" and works on either pair.
//!
//! A mod can be for one pair or for both (eidos docs/mods.md, "Black 2 and
//! White 2"). Its data for Black and White is at its root. Its data for the
//! second pair is in `games/bw2/` when it is for both, and at its root when
//! it is for that pair alone. Settings, rules and code are shared.

use serde::{Deserialize, Serialize};

use crate::rom::Game;

/// Where a mod for both pairs keeps the second one's data.
pub const SECOND_FOLDER: &str = "games/bw2";

/// Said where kenon cannot add an entry of its own to the second pair yet.
pub const NOT_YET: &str = "Adding new entries to Black 2 and White 2 is not in kenon yet.";

/// Archives only the second pair has are numbered from here on, by their own
/// number.
const OWN: u16 = 1000;

/// Text banks of a/0/0/2 kenon names by number: the first pair's, the
/// second's. Found by comparing their lines.
const TEXTS: [(usize, usize); 30] = [
    (13, 16),
    (16, 20),
    (18, 2),
    (19, 3),
    (24, 27),
    (35, 37),
    (53, 63),
    (54, 64),
    (70, 90),
    (89, 109),
    (182, 374),
    (183, 375),
    (190, 382),
    (191, 383),
    (199, 398),
    (202, 402),
    (203, 403),
    (235, 442),
    // (one description for both games: the next bank is empty)
    (236, 442),
    (244, 450),
    (245, 451),
    (260, 464),
    (268, 471),
    (279, 481),
    (280, 482),
    (281, 483),
    (284, 486),
    (285, 487),
    (286, 488),
    (287, 489),
];

/// What the first pair has as archive `first` to `last`, the second has
/// `shift` further on. Found by comparing the archives' members (eidos
/// sdk/mod_check.c, `k_shifts`). An archive in no run has no counterpart.
const SHIFTS: [(u16, u16, i16); 13] = [
    (0, 29, 0),
    (31, 99, -1),
    (102, 133, 1),
    (136, 148, 0),
    (151, 153, -1),
    (155, 179, -2),
    (181, 208, -3),
    (211, 211, -3),
    (212, 216, -3),
    (218, 218, -4),
    (221, 225, -5),
    (228, 228, -4),
    (233, 234, -4),
];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Pair {
    /// Black and White.
    #[default]
    #[serde(rename = "bw")]
    First,
    /// Black 2 and White 2.
    #[serde(rename = "bw2")]
    Second,
}

impl Pair {
    pub const ALL: [Pair; 2] = [Pair::First, Pair::Second];

    pub fn of_game(game: Game) -> Option<Pair> {
        match game {
            Game::Black | Game::White => Some(Pair::First),
            Game::Black2 | Game::White2 => Some(Pair::Second),
            Game::Other => None,
        }
    }

    /// The games of the pair, as a manifest names them.
    pub fn games(self) -> [&'static str; 2] {
        match self {
            Pair::First => ["black", "white"],
            Pair::Second => ["black2", "white2"],
        }
    }

    /// The game's own number of archive `arc`, None when it has none.
    pub fn file_number(self, arc: u16) -> Option<u16> {
        if self == Pair::First {
            return Some(arc);
        }
        if let Some(own) = arc.checked_sub(OWN) {
            return (self.arc_of(own) == arc).then_some(own);
        }
        SHIFTS
            .iter()
            .find(|(first, last, _)| (*first..=*last).contains(&arc))
            .and_then(|&(_, _, shift)| arc.checked_add_signed(shift))
    }

    /// The archive a number of the game's own is.
    pub fn arc_of(self, number: u16) -> u16 {
        if self == Pair::First {
            return number;
        }
        SHIFTS
            .iter()
            .find_map(|&(first, last, shift)| {
                let arc = number.checked_add_signed(-shift)?;
                (first..=last).contains(&arc).then_some(arc)
            })
            .unwrap_or(number + OWN)
    }

    /// The NitroFS path of archive `arc`.
    pub fn archive_path(self, arc: u16) -> Option<String> {
        crate::narc::archive_path(self.file_number(arc)?)
    }

    /// The bank of a/0/0/2 that is bank `first` of Black and White.
    pub fn text_bank(self, first: usize) -> usize {
        match self {
            Pair::First => first,
            Pair::Second => TEXTS
                .iter()
                .find(|(one, _)| *one == first)
                .map_or(usize::MAX, |(_, two)| *two),
        }
    }

    /// Every bank `text_bank` translates, for the front end.
    pub fn text_banks(self) -> std::collections::BTreeMap<usize, usize> {
        match self {
            Pair::First => Default::default(),
            Pair::Second => TEXTS.into_iter().collect(),
        }
    }

    /// The members of the Pokemon icons before species 0's: the palettes,
    /// the animations and the cells.
    pub fn first_icon(self) -> usize {
        match self {
            Pair::First => 7,
            Pair::Second => 8,
        }
    }

    /// The sound archive's path.
    pub fn sound_archive(self) -> &'static str {
        match self {
            Pair::First => crate::catalog::SOUND_ARCHIVE,
            Pair::Second => "swan_sound_data.sdat",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_go_there_and_back() {
        assert_eq!(Pair::First.file_number(235), Some(235));
        let two = Pair::Second;
        // stats, trainers, encounters, icons of the Pokedex
        for (arc, own) in [(16, 16), (92, 91), (126, 127), (167, 165), (208, 205)] {
            assert_eq!(two.file_number(arc), Some(own));
            assert_eq!(two.arc_of(own), arc);
        }
        assert_eq!(two.file_number(30), None);
        // every archive of the second pair has one number, and only one
        let mut seen = std::collections::HashSet::new();
        for own in 0..300 {
            let arc = two.arc_of(own);
            assert!(seen.insert(arc), "{own}");
            assert_eq!(two.file_number(arc), Some(own));
        }
        assert_eq!(two.archive_path(92).as_deref(), Some("a/0/9/1"));
    }
}
