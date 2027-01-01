//! Turns a ROM hack patch (xdelta) into a project: the patch is applied to
//! the player's ROM in memory, the result is compared with the ROM, and
//! every changed archive member and file becomes an override in a new mod
//! folder, which kenon then edits like any other project.
//!
//! What a data mod cannot carry is reported, not dropped silently: changed
//! code (ARM9, overlays, ARM7), the header and the banner, members an
//! archive lost, and files the ROM does not have.

use std::fs;
use std::path::Path;
use std::sync::Arc;

use eidos_mod::manifest::Icon;
use nds::banner::Banner;
use nds::rom::{Game, Rom};
use nds::romdiff::{self, CodeDiff, FileDiff};
use serde::Serialize;

use crate::bridge::{Bridge, Error};
use crate::code::Image;
use crate::codenames;
use crate::codeview::{self, CodeView, Context};
use crate::hackcode;
use crate::project::Project;
use crate::source::Source;

/// Where the banner's icon goes in the project.
const ICON_FILE: &str = "icon.png";
/// How an xdelta patch starts (VCDIFF).
const XDELTA_MAGIC: [u8; 3] = [0xD6, 0xC3, 0xC4];

/// What an import did and what it left out.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PatchImport {
    /// The project folder.
    pub root: String,
    /// The mod's name: the hack's banner title when it has its own.
    pub name: String,
    /// The hack's banner icon became the mod's icon.
    pub icon: bool,
    pub game_code: String,
    /// Member overrides written, and the archives they are in.
    pub members: usize,
    pub archives: usize,
    /// Lists in the game's code written as the mod's tables.
    pub tables: Vec<String>,
    /// Whole files written.
    pub files: Vec<String>,
    /// Code the patch changes, which the mod does not carry: one per part.
    pub code: Vec<CodeChange>,
    /// Other things the mod does not carry.
    pub left_out: Vec<String>,
    /// Parts of the ROM past its game data that differ from the ROM the
    /// patch was made on (only filler there).
    pub filler_windows: usize,
}

/// The code a patch changes in one part (ARM9, an overlay, ARM7).
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeChange {
    /// "ARM9" or "Overlay 36".
    pub part: String,
    /// It likely changes nothing a player misses (`hackcode::is_minor`).
    pub minor: bool,
    /// Code the hack's author wrote: where it is and what calls it.
    pub added: Vec<String>,
    /// The changed functions and data tables by the decompilation's names,
    /// grouped by what they are about.
    pub areas: Vec<(String, Vec<String>)>,
    /// "arm9: 96 bytes changed at ..."
    pub summary: String,
    /// The game's instructions and the patch's, side by side (ARM9 and
    /// overlays; the ARM7 has none).
    pub views: Vec<CodeView>,
}

/// Applies `patch` (an xdelta patch, or the hacked ROM itself) to `rom` and writes the differences as a new project in
/// `into` (an empty or new folder).
pub fn import_patch(
    rom: &Path,
    patch: &Path,
    into: &Path,
    name: &str,
) -> Result<PatchImport, Error> {
    let io = |what: &str, e: std::io::Error| Error::Missing(format!("{what}: {e}"));
    let source = fs::read(rom).map_err(|e| io("the ROM", e))?;
    let patch_bytes = fs::read(patch).map_err(|e| io("the patch", e))?;
    let base =
        Rom::from_bytes(source.clone()).map_err(|e| Error::Format(format!("the ROM: {e}")))?;

    // A hack shared as a whole ROM needs no patching: it is compared as it is.
    let whole = !patch_bytes.starts_with(&XDELTA_MAGIC);
    let (output, bad) = if whole {
        (patch_bytes, Vec::new())
    } else {
        xdelta::apply_checked(&source, &patch_bytes).map_err(|e| Error::Format(e.to_string()))?
    };
    // A window that fails its checksum is fine only past the game data, and
    // only where it copies the ROM's own filler: the patch's maker had other
    // filler bytes there. Anywhere else the ROM is not the one the patch
    // was made for.
    let used = used_size(&source);
    for m in &bad {
        let (s, e) = (m.offset as usize, (m.offset + m.len) as usize);
        if m.offset < used || source.get(s..e) != output.get(s..e) {
            return Err(Error::Format(format!(
                "this patch was made for another ROM: the game data does not match at {:#x}. The open ROM is {}; the patch needs a clean, unchanged dump of the game it was made for.",
                m.offset, base.identity.game_code
            )));
        }
    }
    let hacked =
        Rom::from_bytes(output).map_err(|e| Error::Format(format!("the patched ROM: {e}")))?;
    if whole && hacked.identity.game != base.identity.game {
        return Err(Error::Format(format!(
            "this hack is made from another game (game code {}). The open ROM is {}.",
            hacked.identity.game_code, base.identity.game_code
        )));
    }
    let diff = romdiff::diff(&base, &hacked)
        .map_err(|e| Error::Format(format!("comparing the ROMs: {e}")))?;

    // A hack is built on one game's files: it works on that game only.  An
    // empty game would say the mod is for both.
    let game = match base.identity.game {
        Game::Black => "black",
        Game::White => "white",
        Game::Black2 => "black2",
        Game::White2 => "white2",
        Game::Other => {
            return Err(Error::Format(format!(
                "the open ROM is not Pokémon Black, White, Black 2 or White 2 (game code {}).",
                base.identity.game_code
            )))
        }
    };
    let mut project =
        Project::create(into, name, Some(rom)).map_err(|e| io("the project folder", e))?;
    project.manifest.set_games(&[game]);
    let pair = crate::pair::Pair::of_game(base.identity.game).unwrap_or_default();
    let mut project = project.for_pair(pair);
    if let Some(file) = patch.file_name() {
        project.manifest.description = format!("Made from {}.", file.to_string_lossy());
    }
    // The hack's own banner names the mod, and its icon becomes the mod's.
    let mut icon = false;
    if diff.banner_changed {
        let (old, new) = (
            base.banner().map_err(|e| Error::Format(e.to_string()))?,
            hacked.banner().map_err(|e| Error::Format(e.to_string()))?,
        );
        if let Some(banner) = Banner::parse(&new) {
            let title = banner.name();
            if !title.is_empty() {
                project.manifest.name = title;
            }
            if Banner::icon_differs(&old, &new) {
                fs::write(
                    project.root.join(ICON_FILE),
                    nds::image::encode_png(&banner.icon),
                )
                .map_err(|e| io(ICON_FILE, e))?;
                project.manifest.icon = Some(Icon::File(ICON_FILE.into()));
                icon = true;
            }
        }
    }
    project.save_meta().map_err(|e| io("the project", e))?;

    let mut report = PatchImport {
        root: into.to_string_lossy().into_owned(),
        name: project.manifest.name.clone(),
        icon,
        game_code: base.identity.game_code.clone(),
        filler_windows: bad.len(),
        ..Default::default()
    };
    for f in &diff.files {
        match f {
            FileDiff::Narc {
                path,
                changed,
                added,
                removed,
            } => {
                let id = archive_id(path).ok_or_else(|| Error::BadPath(path.clone()))?;
                let id = pair.arc_of(id);
                let narc = nds::narc::Narc::parse(
                    hacked
                        .file(path)
                        .map_err(|e| Error::Missing(e.to_string()))?,
                )
                .map_err(|e| Error::Format(format!("{path}: {e:?}")))?;
                for &i in changed.iter().chain(added) {
                    let bytes = narc
                        .raw(i)
                        .map_err(|e| Error::Format(format!("{path}/{i}: {e:?}")))?;
                    project
                        .write_member(id, i, bytes)
                        .map_err(|e| io(path, e))?;
                }
                report.members += changed.len() + added.len();
                report.archives += 1;
                if *removed > 0 {
                    report.left_out.push(format!("{path}: the patch removes {removed} members at the end; a mod cannot remove members"));
                }
            }
            FileDiff::Whole { path, .. } => {
                write_file(&project, path, &hacked)?;
                report.files.push(path.clone());
            }
        }
    }
    for path in &diff.added_files {
        write_file(&project, path, &hacked)?;
        report.files.push(path.clone());
        report.left_out.push(format!(
            "{path} is a new file: it is written, but eidos only reads paths the game has"
        ));
    }
    for path in &diff.removed_files {
        report.left_out.push(format!(
            "{path}: the patch removes this file; a mod cannot remove files"
        ));
    }
    // The lists in its code, as the mod's tables; the rest is reported.
    let (base, hacked) = (Arc::new(base), Arc::new(hacked));
    let mine = Bridge::new(Source::Rom(base.clone())).with_project(Some(Arc::new(project)));
    let hack = Bridge::new(Source::Rom(hacked.clone()));
    let mut carried = hackcode::carry(&mine, &hack)?;
    report.tables = carried.done;
    if let (Some(n), Some(old), Some(new)) = (carried.types, mine.code(), hack.code()) {
        for c in &diff.code {
            if let Some(image) = image_of(c) {
                let more = hackcode::type_checks(old, new, image, &c.ranges, n);
                carried.covered.extend(more);
            }
        }
    }
    // Calls the hack adds to the game's functions: where they land in changed
    // bytes outside every function, the author's own code is.
    let calls: Vec<(u32, &str)> = match (mine.code(), hack.code()) {
        (Some(old), Some(new)) => diff
            .code
            .iter()
            .filter_map(|c| Some((image_of(c)?, c)))
            .flat_map(|(image, c)| hackcode::new_calls(old, new, image, &c.ranges))
            .collect(),
        _ => Vec::new(),
    };
    for c in &diff.code {
        let mut c = c.clone();
        c.ranges = left(&c, &carried.covered);
        // The mark the start-up code looks for, copied past the end of an
        // unpacked ARM9.
        if let Some(new) = hack.code().filter(|_| image_of(&c) == Some(Image::Arm9)) {
            let end = c.address + c.old_size as u32;
            c.ranges
                .retain(|&(s, _)| s < end || new.u32_at(Image::Arm9, s) != Some(0xDEC0_0621));
        }
        // What lies between two converted places can be the game's own.
        if let (Some(image), Some(old), Some(new)) = (image_of(&c), mine.code(), hack.code()) {
            c.ranges.retain(|&(s, e)| {
                let bytes = |code: &crate::code::CodeImages| {
                    code.read(image, s, (e - s) as usize).map(<[u8]>::to_vec)
                };
                let (a, b) = (bytes(old), bytes(new));
                a.is_none() || a != b
            });
        }
        // Filler in front of a part that loads lower than the game's.
        if let (Some(image), Some(old), Some(new)) = (image_of(&c), mine.code(), hack.code()) {
            let start = old.address(image).unwrap_or(0);
            c.ranges.retain(|&(s, e)| {
                e > start
                    || new
                        .read(image, s, (e - s) as usize)
                        .is_none_or(|b| b.iter().any(|&v| v != 0xFF && v != 0))
            });
        }
        if c.ranges.is_empty() {
            continue;
        }
        let c = &c;
        let bytes: u32 = c.ranges.iter().map(|(s, e)| e - s).sum();
        let spans: Vec<String> = c
            .ranges
            .iter()
            .take(6)
            .map(|(s, e)| format!("{s:#010x}-{e:#010x}"))
            .collect();
        let more = if c.ranges.len() > 6 {
            format!(" and {} more", c.ranges.len() - 6)
        } else {
            String::new()
        };
        let summary = format!(
            "{}: {bytes} bytes changed at {}{more}",
            c.part,
            spans.join(", ")
        );
        let region = match c.overlay {
            Some(n) => codenames::overlay_region(n),
            None => c.part.clone(),
        };
        let mut names: Vec<String> = Vec::new();
        let mut added: Vec<String> = Vec::new();
        let more_types = carried.types.is_some();
        let mut minor = true;
        for &(s, e) in &c.ranges {
            let own = |a: u32| codenames::function_at(&base.identity.game_code, &region, a);
            let from: Vec<&str> = calls
                .iter()
                .filter(|(to, _)| (s..e).contains(to) && own(*to).is_none())
                .map(|(_, f)| *f)
                .collect();
            if !from.is_empty() {
                minor &= from
                    .iter()
                    .all(|f| hackcode::is_minor(hackcode::area_of(f), more_types));
                added.push(format!("{s:#010x}, called by {}", from.join(", ")));
                continue;
            }
            for (f, _) in codenames::functions_in(&base.identity.game_code, &region, s, e) {
                if !names.contains(&f.name) {
                    names.push(f.name.clone());
                }
            }
            // (a range can go over several tables)
            for at in (s..e).step_by(4) {
                let name = codenames::data_at(&base.identity.game_code, &region, at);
                if let Some(name) = name.filter(|name| !names.iter().any(|n| n == name)) {
                    names.push(name.to_string());
                }
            }
        }
        let areas = hackcode::areas(&names);
        report.code.push(CodeChange {
            part: match c.overlay {
                Some(n) => format!("Overlay {n}"),
                None => c.part.to_uppercase(),
            },
            minor: minor && areas.iter().all(|(a, _)| hackcode::is_minor(a, more_types)),
            areas,
            added,
            summary,
            views: code_views(&base, &hacked, c),
        });
    }
    Ok(report)
}

/// The image a changed part is (the ARM7 has none).
fn image_of(c: &CodeDiff) -> Option<Image> {
    match c.overlay {
        Some(n) => Some(Image::Overlay(n)),
        None => (c.part == "arm9").then_some(Image::Arm9),
    }
}

/// The changed ranges of a part that no step took care of.
fn left(c: &CodeDiff, covered: &hackcode::Covered) -> Vec<(u32, u32)> {
    let Some(image) = image_of(c) else {
        return c.ranges.clone();
    };
    let mut out = c.ranges.clone();
    for (_, r) in covered.iter().filter(|(i, _)| *i == image) {
        out = out
            .into_iter()
            .flat_map(|(s, e)| [(s, e.min(r.start)), (s.max(r.end), e)])
            .filter(|(s, e)| s < e)
            .collect();
    }
    out
}

/// The side-by-side views of one changed code part; none for the ARM7 or
/// when a part cannot be read.
fn code_views(base: &Rom, hacked: &Rom, c: &CodeDiff) -> Vec<CodeView> {
    let (region, old, new) = match c.overlay {
        Some(n) => (
            codenames::overlay_region(n),
            base.overlay(n).unwrap_or_default(),
            hacked.overlay(n).unwrap_or_default(),
        ),
        None if c.part == "arm9" => (
            "arm9".to_string(),
            base.arm9().unwrap_or_default(),
            hacked.arm9().unwrap_or_default(),
        ),
        None => return Vec::new(),
    };
    let arm9_start = base.arm9_address().unwrap_or(0);
    let arm9_len = base.arm9().map_or(0, |b| b.len() as u32);
    let overlays: Vec<(u16, u32, u32)> = base
        .overlays()
        .iter()
        .enumerate()
        .map(|(n, e)| (n as u16, e.address, e.address + e.size + e.bss_size))
        .collect();
    // overlays are unpacked once, when a literal names their address
    let cache = std::cell::RefCell::new(std::collections::HashMap::<u16, Vec<u8>>::new());
    let word = |n: u16, a: u32| -> Option<u32> {
        let start = base.overlays().get(n as usize)?.address;
        let mut cache = cache.borrow_mut();
        let bytes = cache
            .entry(n)
            .or_insert_with(|| base.overlay(n).unwrap_or_default());
        let off = a.checked_sub(start)? as usize;
        Some(u32::from_le_bytes(
            bytes.get(off..off + 4)?.try_into().ok()?,
        ))
    };
    let ctx = Context {
        game_code: &base.identity.game_code,
        arm9: (arm9_start, arm9_start + arm9_len),
        overlays,
        word: &word,
    };
    codeview::views(&ctx, &region, c.address, &old, &new, &c.ranges)
}

/// The ROM's used size (header 0x80): where its game data ends.
fn used_size(rom: &[u8]) -> u64 {
    rom.get(0x80..0x84)
        .map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as u64)
}

/// `a/0/1/6` -> 16.
fn archive_id(path: &str) -> Option<u16> {
    let rest = path.strip_prefix("a/")?;
    let digits: Vec<&str> = rest.split('/').collect();
    if digits.len() != 3
        || digits
            .iter()
            .any(|d| d.len() != 1 || !d.as_bytes()[0].is_ascii_digit())
    {
        return None;
    }
    digits.concat().parse().ok()
}

fn write_file(project: &Project, path: &str, rom: &Rom) -> Result<(), Error> {
    let bytes = rom.file(path).map_err(|e| Error::Missing(e.to_string()))?;
    let target = project.root.join(path.trim_start_matches('/'));
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|e| Error::Missing(format!("{path}: {e}")))?;
    }
    fs::write(&target, bytes).map_err(|e| Error::Missing(format!("{path}: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_left_of_a_range() {
        let c = CodeDiff {
            part: "overlay 3".into(),
            overlay: Some(3),
            address: 0,
            ranges: vec![(10, 20), (30, 40)],
            old_size: 0,
            new_size: 0,
        };
        let covered = vec![(Image::Overlay(3), 12..15), (Image::Overlay(3), 28..40)];
        assert_eq!(left(&c, &covered), vec![(10, 12), (15, 20)]);
        assert_eq!(left(&c, &vec![(Image::Arm9, 0..99)]), c.ranges);
    }

    #[test]
    fn archive_ids() {
        assert_eq!(archive_id("a/0/1/6"), Some(16));
        assert_eq!(archive_id("a/1/2/5"), Some(125));
        assert_eq!(archive_id("a/0/1"), None);
        assert_eq!(archive_id("data/x"), None);
    }
}
