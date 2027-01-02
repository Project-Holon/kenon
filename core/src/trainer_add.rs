//! What a new trainer has beside its record and name (content.rs): a party
//! (a/0/9/3), what it says (trainer_text.rs), and its script.
//!
//! A map starts trainer `n`'s battle with script 3000 + n (5000 + n for the
//! second of a pair). Both are script `n` of one shared file, a/0/5/7 member
//! 863, whose table has an entry for each trainer of the game, all but one of
//! them the same script. A new trainer needs an entry of its own.

use crate::bridge::{Bridge, Error, Member};
use crate::{catalog, trainer_text};

const PARTIES: u16 = 93;
const SCRIPTS_ARC: u16 = 57;
/// What ends a script file's table.
const END: u16 = 0xFD13;

fn scripts_member(bridge: &Bridge) -> Member {
    Member {
        arc: SCRIPTS_ARC,
        index: bridge.pair().trainer_script_member(),
    }
}

/// Gives the new trainer `id` copies of what `from` has.
pub fn added(bridge: &Bridge, id: usize, from: usize) -> Result<(), Error> {
    let member = |index: usize| Member {
        arc: PARTIES,
        index,
    };
    let party = bridge.member(member(from))?;
    catalog::write_member(bridge, member(id), &party)?;
    let scripts_m = scripts_member(bridge);
    let scripts = bridge.member(scripts_m)?;
    if let Some(longer) = with_scripts(&scripts, id + 1)? {
        catalog::write_member(bridge, scripts_m, &longer)?;
    }
    trainer_text::extend(bridge, id as u16)?;
    for line in trainer_text::trainer_lines(bridge, from as u16)? {
        trainer_text::add_trainer_line(bridge, id as u16, line.kind, &line.text)?;
    }
    Ok(())
}

/// Takes them away again. The entry in the script table stays: nothing starts
/// it, and later trainers keep their places.
pub fn removed(bridge: &Bridge, id: usize) -> Result<(), Error> {
    trainer_text::remove_lines(bridge, id as u16)?;
    catalog::project_of(bridge)?
        .revert_member(PARTIES, id)
        .map_err(|e| Error::Missing(e.to_string()))?;
    bridge.invalidate();
    Ok(())
}

/// The script file with a table of `count` entries, the new ones starting
/// the same script as trainer 1's. None when it is long enough.
fn with_scripts(file: &[u8], count: usize) -> Result<Option<Vec<u8>>, Error> {
    let bad = || Error::Format("the trainers' script file is not as expected".into());
    let word = |at: usize| -> Option<u32> {
        Some(u32::from_le_bytes(file.get(at..at + 4)?.try_into().ok()?))
    };
    // Each entry is how far its script is from the entry's end.
    let mut targets = Vec::new();
    loop {
        let at = 4 * targets.len();
        let mark = file.get(at..at + 2).ok_or_else(bad)?;
        if mark == END.to_le_bytes() {
            break;
        }
        let target = word(at).ok_or_else(bad)?.wrapping_add(at as u32 + 4);
        if target as usize >= file.len() {
            return Err(bad());
        }
        targets.push(target);
    }
    if targets.len() >= count {
        return Ok(None);
    }
    let old = 4 * targets.len();
    let usual = *targets.get(1).ok_or_else(bad)?;
    targets.resize(count, usual);
    let grown = (4 * count - old) as u32;
    let mut out = Vec::with_capacity(file.len() + grown as usize);
    for (i, target) in targets.iter().enumerate() {
        out.extend_from_slice(&(target + grown - (4 * i as u32 + 4)).to_le_bytes());
    }
    out.extend_from_slice(&file[old..]);
    Ok(Some(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_script_table_grows() {
        // Three entries: scripts at 14, 16 and 14, then the end mark.
        let mut file = Vec::new();
        for (i, target) in [14u32, 16, 14].iter().enumerate() {
            file.extend_from_slice(&(target - (4 * i as u32 + 4)).to_le_bytes());
        }
        file.extend_from_slice(&END.to_le_bytes());
        file.extend_from_slice(&[1, 0, 2, 0]);
        assert!(with_scripts(&file, 3).unwrap().is_none());
        let long = with_scripts(&file, 5).unwrap().unwrap();
        assert_eq!(long.len(), file.len() + 8);
        let target = |i: usize| {
            let at = 4 * i;
            u32::from_le_bytes(long[at..at + 4].try_into().unwrap()) as usize + at + 4
        };
        let starts: Vec<u8> = (0..5).map(|i| long[target(i)]).collect();
        assert_eq!(starts, [1, 2, 1, 2, 2]);
        assert_eq!(long[20..22], END.to_le_bytes());
    }
}
