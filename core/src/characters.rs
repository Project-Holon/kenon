//! What overworld characters share: the codes a mod's characters take and
//! the colours of a sprite (crate::overworld writes the characters).
//!
//! The game looks a record up by index, not by its code field
//! (`FLDMMDL_ObjCodeToTableIndex`, aletheia `fldmmdl_save.c`): codes
//! 0..0xDE, 0x1000..0x1235 and 0x2000..0x2009 map to records 0..798, and any
//! other code maps to record 10. New codes are 0x3000..=0x3EFF, which the
//! game's table does not use: eidos finds a code there by the code its row
//! holds, in rows past the game's 799 (0x3F00 and up are eidos's own,
//! 0x4000 and up read as script variables). The field reaches 2341 rows (a
//! u16 offset into the table), of which eidos appends 16.

use crate::nclr::bgr555_to_rgba;

/// New codes start here, above the game's own (0..0xDE, 0x1000..0x1235,
/// 0x2000..0x2009).
pub const FIRST_NEW_CODE: u16 = 0x3000;
/// The last code a mod's character can have.
pub const LAST_NEW_CODE: u16 = 0x3EFF;
/// The most rows the table can have for a mod (2341 the field reaches,
/// less eidos's 16).
pub const MOST_ROWS: usize = 2341 - 16;

/// The shared palette of a set of frames: up to `cap` colours, as 15-bit
/// colours. `hist` is (colour, pixel count).
pub(crate) fn palette_of(mut hist: Vec<(u16, u32)>, cap: usize) -> Vec<u16> {
    hist.sort_unstable();
    if hist.len() <= cap {
        return hist.into_iter().map(|(c, _)| c).collect();
    }
    // Median cut: split the box with the widest channel at the weighted
    // median until there are `cap`, then average each box.
    let channel = |c: u16, k: usize| ((c >> (5 * k)) & 31) as i32;
    let mut boxes: Vec<Vec<(u16, u32)>> = vec![hist];
    while boxes.len() < cap {
        let spread = |b: &Vec<(u16, u32)>| {
            (0..3)
                .map(|k| {
                    let lo = b.iter().map(|&(c, _)| channel(c, k)).min().unwrap_or(0);
                    let hi = b.iter().map(|&(c, _)| channel(c, k)).max().unwrap_or(0);
                    (hi - lo, k)
                })
                .max()
                .unwrap_or((0, 0))
        };
        let Some((at, _)) = boxes
            .iter()
            .enumerate()
            .filter(|(_, b)| b.len() > 1)
            .max_by_key(|(_, b)| {
                spread(b).0 * b.iter().map(|&(_, n)| n as i32).sum::<i32>().min(1 << 20)
            })
        else {
            break;
        };
        let mut b = boxes.swap_remove(at);
        let (_, k) = spread(&b);
        b.sort_by_key(|&(c, _)| channel(c, k));
        let total: u64 = b.iter().map(|&(_, n)| n as u64).sum();
        let (mut run, mut cut) = (0u64, 1);
        for (i, &(_, n)) in b.iter().enumerate() {
            run += n as u64;
            if run * 2 >= total {
                cut = (i + 1).clamp(1, b.len() - 1);
                break;
            }
        }
        let right = b.split_off(cut);
        boxes.push(b);
        boxes.push(right);
    }
    let mut out: Vec<u16> = boxes
        .iter()
        .map(|b| {
            let total: u64 = b.iter().map(|&(_, n)| n as u64).sum::<u64>().max(1);
            let avg = |k: usize| {
                (b.iter()
                    .map(|&(c, n)| channel(c, k) as u64 * n as u64)
                    .sum::<u64>()
                    + total / 2)
                    / total
            };
            (avg(0) | avg(1) << 5 | avg(2) << 10) as u16
        })
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// The nearest palette entry (1-based) to a colour.
pub(crate) fn nearest(palette: &[u16], c: u16) -> u8 {
    let [r, g, b, _] = bgr555_to_rgba(c);
    palette
        .iter()
        .enumerate()
        .min_by_key(|&(_, &p)| {
            let [pr, pg, pb, _] = bgr555_to_rgba(p);
            let d = |a: u8, b: u8| (a as i32 - b as i32).pow(2);
            d(r, pr) + d(g, pg) + d(b, pb)
        })
        .map(|(i, _)| i as u8 + 1)
        .unwrap_or(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn few_colours_are_kept() {
        let p = palette_of(vec![(1, 5), (2, 5), (3, 1)], 15);
        assert_eq!(p, vec![1, 2, 3]);
    }

    #[test]
    fn many_colours_make_fifteen() {
        let hist: Vec<(u16, u32)> = (0..200u16).map(|i| (i * 3, 1 + (i as u32 % 5))).collect();
        let p = palette_of(hist, 15);
        assert!(p.len() <= 15 && p.len() >= 8, "{}", p.len());
        assert_eq!(nearest(&p, p[3]), 4);
    }
}
