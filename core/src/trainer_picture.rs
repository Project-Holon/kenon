//! The two pictures of a trainer's front sprite (a/0/7/2, 8 members per
//! graphic). Member +0 is a sheet of tiles that a one-cell bank assembles,
//! the one kenon shows and edits. Member +1 is the same picture as a linear
//! bitmap, and the battle draws that one. Every still graphic of the game
//! holds the same 80x80 pixels in both, so an edit of +0 is laid on +1. The
//! animated graphics (N) keep a rig of their own in +1 and are left alone.

use crate::bridge::{Bridge, Error, Member};
use crate::ncer::Ncer;
use crate::ncgr::Ncgr;
use crate::{catalog, lz};

/// The front and back sprites' archives, and their members per graphic.
pub const ARC: u16 = 72;
pub const BACK_ARC: u16 = 73;
pub const PER: usize = 8;

/// A still front sprite is 80x80.
pub(crate) const SIDE: usize = 80;

/// The shared bank's pieces in the sheet's order: column, row, columns and
/// rows, in tiles.
pub(crate) const PIECES: [(usize, usize, usize, usize); 6] = [
    (0, 0, 8, 8),
    (8, 0, 2, 4),
    (8, 4, 2, 4),
    (0, 8, 4, 2),
    (4, 8, 4, 2),
    (8, 8, 2, 2),
];

/// The still graphic whose small sheet `m` is.
fn still_sheet(bridge: &Bridge, m: Member) -> Option<Member> {
    if m.arc != ARC || !m.index.is_multiple_of(PER) {
        return None;
    }
    let bank = bridge.base_archive(ARC).ok()?;
    let is_added = m.index + 2 >= bank.len();
    // For vanilla graphics, a mod's own animation (crate::flipbook) has cells of its own.
    if !is_added {
        let mine =
            |p: &std::sync::Arc<crate::project::Project>| p.member(ARC, m.index + 2).is_some();
        if bridge.project().is_some_and(mine) {
            return None;
        }
    }
    let raw = if is_added {
        bridge.member(Member { arc: ARC, index: m.index + 2 }).ok()?
    } else {
        bank.raw(m.index + 2).ok()?.to_vec()
    };
    // Only an animated graphic has a 2D bank of its own (catalog.rs).
    let animated =
        Ncer::parse(&lz::decompress_if_compressed(&raw)).is_ok_and(|bank| bank.mapping == 4);
    (!animated).then_some(Member {
        arc: ARC,
        index: m.index + 1,
    })
}

/// Appends a new 8-member trainer front (arc 72) or back (arc 73) sprite set,
/// cloned from `copy_from` (defaults to graphic 0). Returns the new graphic index.
pub fn add_sprite(bridge: &Bridge, arc: u16, copy_from: Option<usize>) -> Result<usize, Error> {
    if arc != ARC && arc != BACK_ARC {
        return Err(Error::Format(format!(
            "archive {arc} is not trainer front (72) or back (73) sprites"
        )));
    }
    let mut total_members = bridge.base_archive(arc)?.len();
    if let Some(p) = bridge.project() {
        if let Some(&last) = p.members(arc).iter().max() {
            total_members = total_members.max(last + 1);
        }
    }
    let count = total_members / PER;
    if count == 0 {
        return Err(Error::Format("trainer sprite archive is empty".into()));
    }
    let src = copy_from.filter(|&g| g < count).unwrap_or(0);
    let dst = count;
    for k in 0..PER {
        let bytes = bridge.member(Member {
            arc,
            index: src * PER + k,
        })?;
        catalog::write_member(
            bridge,
            Member {
                arc,
                index: dst * PER + k,
            },
            &bytes,
        )?;
    }
    Ok(dst)
}

/// Lays a small sheet that was just written or reverted on the battle
/// picture. Does nothing for any other member.
pub fn follow(bridge: &Bridge, m: Member) -> Result<(), Error> {
    let Some(battle) = still_sheet(bridge, m) else {
        return Ok(());
    };
    let parse = |file: &[u8]| Ncgr::parse(file).map_err(|e| Error::Format(e.to_string()));
    let sheet = parse(&bridge.member(m)?)?;
    let file = bridge.member(battle)?;
    let mut picture = parse(&file)?;
    let Some((width, _)) = picture.size_px().filter(|_| picture.linear) else {
        return Ok(());
    };
    let mut from = 0;
    for (left, top, wide, high) in PIECES {
        for row in top..top + high {
            for column in left..left + wide {
                let tile = sheet.tile(from, false, false);
                from += 1;
                for (p, &v) in tile.iter().enumerate() {
                    picture.set_pixel(row * (width / 8) + column, p % 8, p / 8, v);
                }
            }
        }
    }
    let out = Ncgr::with_data(&file, &picture.data).map_err(|e| Error::Format(e.to_string()))?;
    catalog::write_member(bridge, battle, &out)
}

/// After a small sheet went back to the game's: the animation the mod gave
/// that trainer goes too.
pub fn revert_rest(bridge: &Bridge, m: Member) -> Result<(), Error> {
    let Some(project) = bridge.project() else {
        return Ok(());
    };
    let whole = m.arc == ARC && m.index.is_multiple_of(PER);
    if !whole || project.member(ARC, m.index + 2).is_none() {
        return Ok(());
    }
    for index in m.index + 1..m.index + PER {
        if project.member(ARC, index).is_some() {
            project
                .revert_member(ARC, index)
                .map_err(|e| Error::Missing(e.to_string()))?;
        }
    }
    bridge.invalidate();
    Ok(())
}

/// Gives a project's edited sheets their battle pictures, where the project
/// has none: kenon up to 0.2.9 wrote the sheet alone. Returns how many.
pub fn repair(bridge: &Bridge) -> usize {
    let Some(project) = bridge.project() else {
        return 0;
    };
    let edited = project.members(ARC);
    edited
        .iter()
        .filter(|&&index| index.is_multiple_of(PER) && !edited.contains(&(index + 1)))
        .filter(|&&index| {
            let sheet = Member { arc: ARC, index };
            follow(bridge, sheet).is_ok() && project.member(ARC, index + 1).is_some()
        })
        .count()
}
