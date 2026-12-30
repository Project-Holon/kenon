//! Battle sprites with more than one sheet (`crate::flipbook`), for an
//! exported ROM. The game has texture memory for one, so the ROM's code
//! reads the page it needs from the cartridge (core/rom/sheets.c).

use crate::flipbook;
use crate::lz::{self, Kind};
use crate::ncgr::{Depth, Ncgr};
use crate::nitro;

const PAGE: usize = 0x4000;
/// Files of one Pokémon.
const SET: usize = 20;
/// The male and the female sheet of a side, and the side's cells.
const SIDES: [([usize; 2], usize); 2] = [([2, 3], 8), ([11, 12], 17)];
const MARK: u32 = 0x5345_4750;
const CELLS: usize = 12;
const CELL: usize = 0x30;
const EYE: usize = 0x18;

fn word(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// Whether a set of files has a side with more than one page.
pub(crate) fn paged(files: &[Vec<u8>], set: usize) -> bool {
    let sheets = SIDES.iter().flat_map(|s| s.0).map(|k| set * SET + k);
    sheets
        .into_iter()
        .any(|i| files.get(i).is_some_and(|f| flipbook::is_paged(i, f)))
}

/// Puts the pages of a set in files of their own at the end of `files`.
/// Err says why the set cannot be used; the files are then as they were.
pub(crate) fn split(files: &mut Vec<Vec<u8>>, set: usize) -> Result<(), &'static str> {
    let mut changed = Vec::new();
    let mut more = Vec::new();
    for (sheets, cells) in SIDES {
        let sheets = sheets.map(|k| set * SET + k);
        let Some(&long) = sheets.iter().find(|&&i| flipbook::is_paged(i, &files[i])) else {
            continue;
        };
        // The two sheets share the cells. One that is not there is not used.
        let mut own: Vec<Vec<u8>> = Vec::new();
        for i in sheets {
            let from = if files[i].is_empty() || flipbook::is_paged(i, &files[i]) {
                i
            } else {
                long
            };
            let from = if files[from].is_empty() { long } else { from };
            own.push(lz::decompress_if_compressed(&files[from]).into_owned());
        }
        let same = own[0] == own[1];
        own.truncate(if same { 1 } else { 2 });
        let file = (files.len() + more.len()) as u32;
        let mut pages = usize::MAX;
        for (k, sheet) in own.iter().enumerate() {
            let pixels = pixels(sheet)?;
            pages = pages.min(pixels.len() / PAGE);
            let first = lz::compress(Kind::Lz11, &one_page(&pixels[..PAGE]));
            for (j, &i) in sheets.iter().enumerate() {
                if (same || j == k) && !files[i].is_empty() {
                    changed.push((i, first.clone()));
                }
            }
            more.push(pixels);
        }
        let cells = set * SET + cells;
        let mark = MARK | u32::from(!same);
        changed.push((cells, in_pages(&files[cells], pages, mark, file)?));
    }
    if files.len() + more.len() > usize::from(u16::MAX) {
        return Err("the archive has no room for more files");
    }
    for (i, bytes) in changed {
        files[i] = bytes;
    }
    files.extend(more);
    Ok(())
}

/// The pixels of a long sheet: a picture 256 wide with 16 colors, in whole
/// pages, as eidos takes it (engine/g2d/sheet_pages.c).
fn pixels(sheet: &[u8]) -> Result<Vec<u8>, &'static str> {
    let ncgr = Ncgr::parse(sheet).map_err(|_| "a sheet does not read")?;
    let data = ncgr.data;
    if !ncgr.linear
        || ncgr.depth != Depth::Bpp4
        || ncgr.tiles_wide != 32
        || data.is_empty()
        || data.len() % PAGE != 0
    {
        return Err("a sheet is not in pages of 256x128 with 16 colors");
    }
    Ok(data)
}

/// A sheet of one page, as the game's are.
fn one_page(pixels: &[u8]) -> Vec<u8> {
    let mut head = Vec::new();
    // 16 tiles high and 32 wide, 16 colors, a linear picture.
    let fields: [u32; 6] = [(32 << 16) | 16, 3, 0, 1, PAGE as u32, 24];
    head.extend(fields.iter().flat_map(|v| v.to_le_bytes()));
    head.extend_from_slice(pixels);
    nitro::build(b"RGCN", &[(b"RAHC", &head)])
}

/// The cells with their rectangles in their pages, and each one's page.
fn in_pages(file: &[u8], pages: usize, mark: u32, member: u32) -> Result<Vec<u8>, &'static str> {
    let mut out = file.to_vec();
    let short = "the cells are cut short";
    let count = word(file, 0).ok_or(short)? as usize;
    for i in 0..count {
        let at = CELLS + i * CELL;
        let v = |k: usize| word(file, at + k * 4).ok_or(short);
        let (w, h, s, t) = (v(2)?, v(3)?, v(4)? >> 12, v(5)? >> 12);
        if v(8)? != 0 {
            return Err("a picture has an eye rectangle");
        }
        let empty = w == 0 || h == 0;
        let page = if empty { 0 } else { t / 128 };
        if page as usize >= pages {
            return Err("a picture is past the sheet's end");
        }
        if !empty && (s + (w >> 12) > 256 || t % 128 + (h >> 12) > 128) {
            return Err("a picture crosses the edge of a page");
        }
        out[at + 20..at + 24].copy_from_slice(&((t % 128) << 12).to_le_bytes());
        // `struct Eye` of core/rom/sheets.c.
        let eye = [mark, page * PAGE as u32, 0, 0, 0, member];
        for (k, v) in eye.into_iter().enumerate() {
            out[at + EYE + k * 4..at + EYE + k * 4 + 4].copy_from_slice(&v.to_le_bytes());
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn long(first: u8, pages: usize) -> Vec<u8> {
        let mut head = Vec::new();
        let size = (pages * PAGE) as u32;
        let fields: [u32; 6] = [(32 << 16) | (16 * pages as u32), 3, 0, 1, size, 24];
        head.extend(fields.iter().flat_map(|v| v.to_le_bytes()));
        head.extend((0..pages).flat_map(|p| vec![first + p as u8; PAGE]));
        let file = nitro::build(b"RGCN", &[(b"RAHC", &head)]);
        lz::compress(Kind::Lz11, &file)
    }

    /// Cells of 96x96, each at the top left of its page.
    fn cells(tops: &[u32]) -> Vec<u8> {
        let mut out = (tops.len() as u32).to_le_bytes().to_vec();
        out.extend([0; 8]);
        for t in tops {
            let quad = [0, 0, 96 << 12, 96 << 12, 0, t << 12];
            out.extend(
                quad.iter()
                    .chain(&[0; 6])
                    .flat_map(|v: &u32| v.to_le_bytes()),
            );
        }
        out.extend([0xFF, 0, 0, 0]);
        out
    }

    fn set(male: Vec<u8>, female: Vec<u8>, tops: &[u32]) -> Vec<Vec<u8>> {
        let mut files = vec![Vec::new(); SET];
        (files[2], files[3], files[8]) = (male, female, cells(tops));
        files
    }

    #[test]
    fn pages_go_behind_the_archive() {
        let mut files = set(long(1, 3), Vec::new(), &[0, 128, 256]);
        assert!(paged(&files, 0));
        split(&mut files, 0).unwrap();
        assert!(!paged(&files, 0));
        assert_eq!(files.len(), SET + 1);
        assert!(files[3].is_empty());
        let first = lz::decompress(&files[2]).unwrap();
        assert_eq!(pixels(&first).unwrap(), vec![1; PAGE]);
        assert_eq!(files[SET][2 * PAGE], 3);
        let third = CELLS + 2 * CELL;
        let eye = |k: usize| word(&files[8], third + EYE + 4 * k);
        assert_eq!(word(&files[8], third + 20), Some(0));
        assert_eq!((eye(0), eye(1)), (Some(MARK), Some(2 * PAGE as u32)));
        assert_eq!((eye(2), eye(5)), (Some(0), Some(SET as u32)));
    }

    #[test]
    fn a_female_sheet_has_its_own_file() {
        let mut files = set(long(1, 2), long(5, 2), &[0, 128]);
        split(&mut files, 0).unwrap();
        assert_eq!(files.len(), SET + 2);
        assert_eq!((files[SET][0], files[SET + 1][0]), (1, 5));
        assert_eq!(word(&files[8], CELLS + EYE), Some(MARK | 1));
    }

    #[test]
    fn a_wrong_set_stays_as_it_was() {
        for tops in [[0, 64], [0, 384]] {
            let mut files = set(long(1, 2), Vec::new(), &tops);
            let before = files.clone();
            assert!(split(&mut files, 0).is_err());
            assert_eq!(files, before);
        }
    }
}
