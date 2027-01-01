//! The asset bridge: decoded images and text from the user's data folder,
//! addressed by short paths, so the front end never parses a game format.
//!
//! The app serves these paths on its own URI scheme. A resource is written
//! `arc:member`, with the archive id in decimal (`5:9` is member 9 of
//! `a/0/0/5`). Paths:
//!
//! ```text
//! sheet/{chr}/{pal}/{bank}                 an NCGR (16 tiles wide, or
//!                                          `?cols=N`, when it gives no size)
//! tiles/{chr}/{pal}/{bank}/{cols}/{list}   tiles by index, `cols` per row;
//!                                          the list is comma separated and
//!                                          `-` leaves a tile blank
//! screen/{chr}/{pal}/{scr}                 an NSCR over its tiles
//! cell/{chr}/{pal}/{cer}/{cell}            one cell of an NCER
//! anim/{chr}/{pal}/{cer}/{anr}/{seq}/{n}   the cell shown by frame n of an
//!                                          NANR sequence
//! animinfo/{anr}                           JSON: per sequence, the loop
//!                                          start, play mode, and each
//!                                          frame's cell and duration
//! text/{font}/{pal}/{bank}/{colors}/{text} text in a game font; `colors` is
//!                                          three palette indices `1,2,0`
//! msg/{arc}/{bank}/{index}                 a message in the display form
//!                                          of `msg::Display`, as text
//! cursor/{pal}/{bank}                      the list-menu cursor tile (ARM9
//!                                          data; index 15 is transparent)
//! table/{name}                             JSON: a UI table read from code
//!                                          (see `UI_TABLES`)
//! preview/{chr}/{pal}                      a sheet as the game shows it (`?paloffset=N`): its
//!                                          cells assembled when the archive
//!                                          has a cell bank for it, else tiles
//! textures/{m}                             JSON: the 3D textures of a member
//! texture/{m}/{block}/{i}                  one 3D texture as PNG
//! riginfo/{sheet}/{pal}/{cer}/{anr}/{mcr}  JSON: a battle rig's animation
//!                                          (frame count, durations, size)
//! rigframe/{sheet}/{pal}/{cer}/{anr}/{mcr}/{i}  one frame of it as PNG
//! townmap                                  the Town Map picture (terrain with
//!                                          the routes drawn over it)
//! maprender/{zone}                         the zone's map as the game draws it,
//!                                          from above, tile (x, z) at pixels
//!                                          [x*px, (x+1)*px) by [z*px, (z+1)*px);
//!                                          `?px=N` (default 16), `?buildings=0`;
//!                                          see the maprender options below
//! maprender/{zone}/info                    JSON: image size and the tile mapping
//!                                          (matches `zonemap::zone_map`)
//! maprender/{zone}/anim                    JSON: the loop of the zone's moving textures:
//!                                          `animated`, `loop` (frames at 60 Hz), `distinct`
//!                                          pictures, and `steps` (`at`, `frame`): from loop
//!                                          frame `at` the picture is the render at
//!                                          `&frame=` (`?season=`)
//! maprender/{zone}?view=camera&x=&z=       the field camera's view around tile
//!                                          (x, z): `w`, `h` (512x384), `cam`
//! propmodel/{zone}/{model}                 one building or prop model of the zone's
//!                                          area (ids from `props::prop_models`)
//!                                          from the front and above, lit like
//!                                          day, transparent background; `?px=N`
//!                                          square (default 64)
//! propmodel/{zone}/{model}/info            JSON: width, depth, height in tiles
//!                                          and the bounds in world units
//! cry/{n}                                  Pokemon cry n (its wave archive) as WAV
//! sound/{seq or name}                      a sequence rendered to WAV
//!                                          (`?seconds=N`, default 30)
//! ```
//!
//! `maprender` options (both views unless noted):
//!
//! | parameter   | values                                  | default            |
//! |-------------|-----------------------------------------|--------------------|
//! | `px`        | pixels per tile, top-down only          | 16                 |
//! | `buildings` | `0` leaves out buildings and props      | `1`                |
//! | `ss`        | samples per pixel edge, 1 to 4          | 2 (small tiles)    |
//! | `people`    | `1` / `0`: the zone's NPCs, 32x32 units | top-down `0`, camera `1` |
//! | `season`    | `0` to `3`: spring, summer, autumn, winter (texture set and light table) | `0` |
//! | `time`      | `day`, `morning`, `evening`, `night`, an hour (`15`, `15.5`) or `hh:mm` | `day` (12:00) |
//! | `light`     | `0` draws textures unlit                | `1`                |
//! | `roofs`     | top-down only: `1` whole buildings, `0` cut buildings above `roofh` tiles (default 3), unset: cut when the zone has buildings over 5 tiles tall | auto |
//! | `roofh`     | tiles, with `roofs=0`                   | 3                  |
//! | `frame`     | 60 Hz frame of the moving textures (water, falls); unset draws them as stored | unset |
//! | `fog`       | camera view only: `0` turns the zone and weather fog off | `1` |
//! | `weather`   | camera view only: `0` or `off` for none, a weather id, or `rain`, `heavyrain`, `storm`, `snow`, `blizzard`, `dust`, `sand`, `fog`; unset is the zone's weather | zone's |
//! | `w`, `h`, `x`, `z`, `cam` | camera view only          | 512x384, 0, 0, zone's |
//!
//! Every image is a PNG with colour 0 transparent. `screen` takes
//! `?zero=opaque` to draw colour 0 as a backdrop; `cell` and `anim` take
//! `?paloffset=N`. Members are LZ-decompressed when they are compressed.
//! `cursor` and `table` need the game's code images.

use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};

use crate::code::CodeImages;
use crate::image::{self, Rgba, Zero};
use crate::msg;
use crate::nanr::Nanr;
use crate::ncer::Ncer;
use crate::ncgr::Ncgr;
use crate::nclr::Palette;
use crate::nftr::Font;
use crate::nscr::Nscr;
use crate::pair::Pair;
use crate::project::Project;
use crate::source::Source;
use crate::{lz, narc, sound_files};

/// A served resource.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    pub mime: &'static str,
    pub bytes: Vec<u8>,
    /// For a cell: where its origin falls on the image.
    pub origin: Option<(i32, i32)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The path does not name a resource.
    BadPath(String),
    /// The archive or member could not be read.
    Missing(String),
    /// A member is not the format the path asks for.
    Format(String),
    /// What the user gave does not work, in words for them.
    Refused(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::BadPath(s) => write!(f, "bad asset path: {s}"),
            Error::Missing(s) => write!(f, "missing: {s}"),
            Error::Format(s) => write!(f, "wrong format: {s}"),
            Error::Refused(s) => f.write_str(s),
        }
    }
}

impl std::error::Error for Error {}

/// A member reference, `arc:member`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Member {
    pub arc: u16,
    pub index: usize,
}

impl std::str::FromStr for Member {
    type Err = Error;
    fn from_str(s: &str) -> Result<Self, Error> {
        let bad = || Error::BadPath(format!("expected arc:member, got {s}"));
        let (arc, index) = s.split_once(':').ok_or_else(bad)?;
        Ok(Member {
            arc: arc.parse().map_err(|_| bad())?,
            index: index.parse().map_err(|_| bad())?,
        })
    }
}

/// UI tables that live in code (inventory section 14): name and length in
/// bytes. Where each sits depends on the cartridge (`addresses`).
pub const UI_TABLES: &[(&str, usize)] = &[
    // _PokeTypePltOffset: the palette offset of each type icon.
    ("type_palette", 18),
    // _WazaKindPltOffset: the palette offset of each move-kind icon.
    ("move_kind_palette", 3),
    // The text speed table.
    ("text_speed", 5),
    // TrainerGraIndexTable: the sprite graphic of each trainer class (the
    // first member in a/0/7/2 is 8 * graphic).
    ("trainer_graphic", 106),
    // item_gfx_member: per item, the u16 tile and palette members in a/0/2/5.
    ("item_icons", 627 * 4),
    // _IconPaletteTable: per icon, the palette bank (low nibble; female high).
    ("icon_palette", 700),
];

/// The entries a cache keeps before it starts over.
const CACHE_LIMIT: usize = 4096;

/// The message archives (a/0/0/2 and a/0/0/3), whose members take `.msg`
/// line files.
pub const TEXT_ARCHIVES: [u16; 2] = [2, 3];

/// A bank with lines set over it: an index past the end grows the bank,
/// with empty strings in between (eidos sdk/vfs_msg.h, "Merge").
pub fn merge_lines(
    bank: &[u8],
    lines: &std::collections::BTreeMap<usize, String>,
) -> Result<Vec<u8>, Error> {
    let mut parsed = msg::Bank::parse(bank).map_err(|e| Error::Format(e.to_string()))?;
    let section = parsed
        .sections
        .first_mut()
        .ok_or_else(|| Error::Format("the bank has no text".into()))?;
    for (&index, text) in lines {
        let units = msg::parse_display(text).map_err(Error::BadPath)?;
        while section.messages.len() <= index {
            section.messages.push(msg::Message {
                units: Vec::new(),
                reserved: 0,
            });
        }
        section.messages[index].units = units;
    }
    Ok(parsed.build())
}

/// Serves assets from one data folder, caching archives, fonts and results.
pub struct Bridge {
    source: Source,
    pair: Pair,
    /// The open project, whose files and members win over the game's.
    project: Option<Arc<Project>>,
    code: Option<CodeImages>,
    archives: Mutex<HashMap<u16, Arc<narc::Narc>>>,
    /// The sound archive, read when first asked for and after an edit.
    sdat: Mutex<Option<Option<Arc<crate::sdat::Sdat>>>>,
    /// The cell bank that assembles each sheet, once found.
    cell_banks: Mutex<HashMap<Member, Option<usize>>>,
    /// Listings and names, made once per game and dropped on an edit:
    /// member listings per archive, named pictures per archive, entry
    /// names per table.
    listings: Mutex<HashMap<String, Arc<dyn std::any::Any + Send + Sync>>>,
    fonts: Mutex<HashMap<Member, Arc<Font>>>,
    served: Mutex<HashMap<String, Arc<Asset>>>,
    /// The same game without the project, for showing what a change was.
    game: std::sync::OnceLock<Arc<Bridge>>,
}

impl Bridge {
    pub fn new(source: impl Into<Source>) -> Self {
        let source = source.into();
        Bridge {
            code: source.code(),
            pair: source.pair(),
            source,
            project: None,
            sdat: Mutex::new(None),
            cell_banks: Mutex::new(HashMap::new()),
            listings: Mutex::new(HashMap::new()),
            archives: Mutex::new(HashMap::new()),
            fonts: Mutex::new(HashMap::new()),
            served: Mutex::new(HashMap::new()),
            game: std::sync::OnceLock::new(),
        }
    }

    /// The game as it ships, without the project's changes.
    pub fn game(&self) -> Arc<Bridge> {
        self.game
            .get_or_init(|| Arc::new(Bridge::new(self.source.clone())))
            .clone()
    }

    pub fn source(&self) -> &Source {
        &self.source
    }

    /// Reads through a project: its overrides win over the game's files.
    pub fn with_project(mut self, project: Option<Arc<Project>>) -> Self {
        self.project = project;
        self
    }

    /// Which games this is one of.
    pub fn pair(&self) -> Pair {
        self.pair
    }

    pub fn project(&self) -> Option<&Arc<Project>> {
        self.project.as_ref()
    }

    /// The sound archive, the project's version when it has one.
    pub fn sdat(&self) -> Option<Arc<crate::sdat::Sdat>> {
        let name = self.pair.sound_archive();
        lock(&self.sdat)
            .get_or_insert_with(|| {
                let bytes = match self.project.as_ref().and_then(|p| p.file(name)) {
                    Some(bytes) => bytes,
                    None => self.source.read(name).ok()?,
                };
                let sdat = crate::sdat::Sdat::parse(bytes).ok()?;
                let own = self.project.as_ref().filter(|p| sound_files::has(p));
                let merged = own.and_then(|p| sound_files::of(&sdat, p).ok());
                let merged = merged.and_then(|m| crate::sdat::Sdat::parse(m.bytes).ok());
                Some(Arc::new(merged.unwrap_or(sdat)))
            })
            .clone()
    }

    /// The cell bank that assembles a sheet (see `catalog::best_cell_bank`),
    /// remembered per sheet.
    pub fn cell_bank(&self, chr: Member) -> Result<Option<usize>, Error> {
        if let Some(found) = lock(&self.cell_banks).get(&chr) {
            return Ok(*found);
        }
        let found = crate::catalog::best_cell_bank(self, chr)?;
        lock(&self.cell_banks).insert(chr, found);
        Ok(found)
    }

    /// A battle rig's animation, made once (members: sheet, palette, cell
    /// bank, animation bank, multi-cell bank).
    pub fn rig(&self, parts: &[&str]) -> Result<Arc<crate::rig::Animation>, Error> {
        let m: Vec<Member> = parts.iter().map(|p| p.parse()).collect::<Result<_, _>>()?;
        self.cached(&format!("rig/{}", parts.join("/")), || {
            let fmt = |e: crate::nitro::Error| Error::Format(e.to_string());
            let sheet = Ncgr::parse(&self.member(m[0])?).map_err(fmt)?;
            let palette = Palette::parse(&self.member(m[1])?).map_err(fmt)?;
            let cells = Ncer::parse(&self.member(m[2])?).map_err(fmt)?;
            let anims = Nanr::parse(&self.member(m[3])?).map_err(fmt)?;
            let rig = crate::rig::Nmcr::parse(&self.member(m[4])?).map_err(fmt)?;
            // A Pokemon battle sprite (a/0/0/4) has a cell header 4 members
            // after its cell bank (pokegra.c: cells +4 and +13, headers +8
            // and +17): the rectangles the game draws.
            let rects = (m[2].arc == 4)
                .then(|| {
                    self.member(Member {
                        arc: 4,
                        index: m[2].index + 4,
                    })
                })
                .and_then(Result::ok)
                .and_then(|b| crate::rig::parse_rects(&b).ok())
                .filter(|r| r.len() == cells.cells.len());
            let cells = crate::rig::Cells {
                bank: &cells,
                rects: rects.as_deref(),
            };
            // A sixth part names a multi-cell animation: play its longest
            // sequence (the others are single still poses).
            if let Some(&multi) = m.get(5) {
                let multi = Nanr::parse_multi(&self.member(multi)?).map_err(fmt)?;
                let seq = (0..multi.sequences.len())
                    .max_by_key(|&i| {
                        let f = &multi.sequences[i].frames;
                        (f.len(), f.iter().map(|x| x.duration as u32).sum::<u32>())
                    })
                    .unwrap_or(0);
                return crate::rig::animate_multi(
                    &sheet, &palette, cells, &anims, &rig, &multi, seq,
                )
                .ok_or_else(|| Error::Format("the rig draws nothing".into()));
            }
            crate::rig::animate(&sheet, &palette, cells, &anims, &rig)
                .ok_or_else(|| Error::Format("the rig draws nothing".into()))
        })
    }

    /// Forgets cached results, after the project changed something.
    pub fn invalidate(&self) {
        lock(&self.served).clear();
        *lock(&self.sdat) = None;
        lock(&self.fonts).clear();
        lock(&self.listings).clear();
    }

    /// A listing made once and kept until the next edit.
    pub fn cached<T: Send + Sync + 'static>(
        &self,
        key: &str,
        make: impl FnOnce() -> Result<T, Error>,
    ) -> Result<Arc<T>, Error> {
        if let Some(found) = lock(&self.listings).get(key) {
            if let Ok(value) = found.clone().downcast::<T>() {
                return Ok(value);
            }
        }
        let value = Arc::new(make()?);
        lock(&self.listings).insert(key.to_string(), value.clone());
        Ok(value)
    }

    /// The game's archive, without the project's overrides.
    pub fn base_archive(&self, arc: u16) -> Result<Arc<narc::Narc>, Error> {
        self.archive(arc)
    }

    /// Serves a path (with an optional `?query`), from the cache when it can.
    pub fn serve(&self, path: &str) -> Result<Arc<Asset>, Error> {
        let path = path.trim_start_matches('/');
        if let Some(asset) = lock(&self.served).get(path) {
            return Ok(asset.clone());
        }
        // `game/<path>`: the same asset as the game ships it.
        if let Some(rest) = path.strip_prefix("game/") {
            return self.game().serve(rest);
        }
        let asset = Arc::new(self.render(path)?);
        let mut served = lock(&self.served);
        if served.len() >= CACHE_LIMIT {
            served.clear();
        }
        served.insert(path.to_string(), asset.clone());
        Ok(asset)
    }

    fn render(&self, path: &str) -> Result<Asset, Error> {
        let (path, query) = path.split_once('?').unwrap_or((path, ""));
        let parts: Vec<&str> = path.split('/').collect();
        let member = |i: usize| -> Result<Member, Error> {
            parts
                .get(i)
                .ok_or_else(|| Error::BadPath(path.to_string()))?
                .parse()
        };
        let number = |i: usize| -> Result<usize, Error> {
            parts
                .get(i)
                .and_then(|s| s.parse().ok())
                .ok_or_else(|| Error::BadPath(path.to_string()))
        };
        let query_number = |key: &str| {
            query
                .split('&')
                .find_map(|q| q.strip_prefix(key)?.strip_prefix('='))
                .and_then(|v| v.parse::<usize>().ok())
        };
        let json = |body: String| Asset {
            mime: "application/json",
            bytes: body.into_bytes(),
            origin: None,
        };
        let png = |img: Rgba| Asset {
            mime: "image/png",
            bytes: encode_png(&img),
            origin: None,
        };
        match parts.first().copied() {
            Some("sheet") if parts.len() == 4 => {
                let tiles = self.ncgr(member(1)?)?;
                let palette = self.nclr(member(2)?)?;
                let bank = number(3)?;
                // A sheet with no size of its own is laid out 16 tiles wide
                // (or `?cols=N`).
                let img = match image::render_sheet(&tiles, &palette, bank, Zero::Transparent) {
                    Some(img) => img,
                    None => {
                        let list: Vec<Option<usize>> = (0..tiles.tile_count()).map(Some).collect();
                        let cols = query_number("cols").unwrap_or(16).clamp(1, 64);
                        render_tiles(&tiles, &palette, bank, cols.min(list.len().max(1)), &list)
                    }
                };
                Ok(png(img))
            }
            Some("tiles") if parts.len() == 6 => {
                let tiles = self.ncgr(member(1)?)?;
                let palette = self.nclr(member(2)?)?;
                let cols = number(4)?.max(1);
                let list = parts[5]
                    .split(',')
                    .map(|t| match t {
                        "-" => Ok(None),
                        t => t
                            .parse()
                            .map(Some)
                            .map_err(|_| Error::BadPath(path.to_string())),
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(png(render_tiles(&tiles, &palette, number(3)?, cols, &list)))
            }
            Some("screen") if parts.len() == 4 => {
                let tiles = self.ncgr(member(1)?)?;
                let palette = self.nclr(member(2)?)?;
                // A palette file the game loads from palette n on (the
                // battle's effect pictures: 8).
                let palette = match query_number("palfirst") {
                    Some(n @ 1..=15) => {
                        let mut p = palette;
                        p.colors.splice(0..0, vec![0; n * 16]);
                        p
                    }
                    _ => palette,
                };
                let screen = Nscr::parse(&self.member(member(3)?)?)
                    .map_err(|e| Error::Format(format!("{path}: {e}")))?;
                let zero = if query.split('&').any(|q| q == "zero=opaque") {
                    Zero::Opaque
                } else {
                    Zero::Transparent
                };
                Ok(png(image::render_screen(&screen, &tiles, &palette, zero)))
            }
            Some("cell") if parts.len() == 5 => {
                let tiles = self.ncgr(member(1)?)?;
                let palette = self.nclr(member(2)?)?;
                let bank = Ncer::parse(&self.member(member(3)?)?)
                    .map_err(|e| Error::Format(format!("{path}: {e}")))?;
                let cell = bank
                    .cells
                    .get(number(4)?)
                    .ok_or_else(|| Error::Missing(path.to_string()))?;
                let offset = query_number("paloffset").unwrap_or(0);
                let drawn = image::render_cell(&bank, cell, &tiles, &palette, offset);
                Ok(Asset {
                    origin: Some(drawn.origin),
                    ..png(drawn.image)
                })
            }
            Some("anim") if parts.len() == 7 => {
                let tiles = self.ncgr(member(1)?)?;
                let palette = self.nclr(member(2)?)?;
                let bank = Ncer::parse(&self.member(member(3)?)?)
                    .map_err(|e| Error::Format(format!("{path}: {e}")))?;
                let anims = Nanr::parse(&self.member(member(4)?)?)
                    .map_err(|e| Error::Format(format!("{path}: {e}")))?;
                let frame = anims
                    .sequences
                    .get(number(5)?)
                    .and_then(|s| s.frames.get(number(6).unwrap_or(0)))
                    .ok_or_else(|| Error::Missing(path.to_string()))?;
                let cell = bank
                    .cells
                    .get(frame.cell as usize)
                    .ok_or_else(|| Error::Missing(format!("{path}: cell {}", frame.cell)))?;
                let offset = query_number("paloffset").unwrap_or(0);
                let drawn = image::render_cell(&bank, cell, &tiles, &palette, offset);
                Ok(Asset {
                    origin: Some((
                        drawn.origin.0 + frame.offset.0 as i32,
                        drawn.origin.1 + frame.offset.1 as i32,
                    )),
                    ..png(drawn.image)
                })
            }
            Some("animinfo") if parts.len() == 2 => {
                let anims = Nanr::parse(&self.member(member(1)?)?)
                    .map_err(|e| Error::Format(format!("{path}: {e}")))?;
                let sequences: Vec<String> = anims
                    .sequences
                    .iter()
                    .map(|s| {
                        let frames: Vec<String> = s
                            .frames
                            .iter()
                            .map(|f| format!(r#"{{"cell":{},"duration":{}}}"#, f.cell, f.duration))
                            .collect();
                        format!(
                            r#"{{"loopStart":{},"playMode":{},"frames":[{}]}}"#,
                            s.loop_start,
                            s.play_mode,
                            frames.join(",")
                        )
                    })
                    .collect();
                Ok(json(format!("[{}]", sequences.join(","))))
            }
            Some("msg") if parts.len() == 4 => {
                let bank = msg::Bank::parse(&self.member(Member {
                    arc: number(1)? as u16,
                    index: number(2)?,
                })?)
                .map_err(|e| Error::Format(format!("{path}: {e}")))?;
                let message = bank
                    .messages()
                    .get(number(3)?)
                    .ok_or_else(|| Error::Missing(path.to_string()))?;
                Ok(Asset {
                    mime: "text/plain; charset=utf-8",
                    bytes: msg::display(&message.units, self.packed_table().as_deref())
                        .into_bytes(),
                    origin: None,
                })
            }
            Some("cursor") if parts.len() == 3 => {
                let palette = self.nclr(member(1)?)?;
                let raw = self
                    .code_table("cursor_tile", 32)
                    .ok_or_else(|| Error::Missing("the game's code".to_string()))?;
                let base = number(2)? * 16;
                let mut img = Rgba::new(8, 8);
                for (i, b) in raw.iter().enumerate() {
                    for (k, ci) in [b & 0xF, b >> 4].into_iter().enumerate() {
                        // BMP_CURSOR_Draw blits with 15 as the transparent index.
                        if ci != 0xF {
                            let p = (i * 2 + k) * 4;
                            img.pixels[p..p + 4].copy_from_slice(&palette.rgba(base + ci as usize));
                        }
                    }
                }
                Ok(png(img))
            }
            Some("table") if parts.len() == 2 => {
                let &(name, len) = UI_TABLES
                    .iter()
                    .find(|t| t.0 == parts[1])
                    .ok_or_else(|| Error::BadPath(path.to_string()))?;
                // (the second pair has more items and icons)
                let len = match (self.pair(), name) {
                    (Pair::Second, "item_icons") => 639 * 4,
                    (Pair::Second, "icon_palette") => 756,
                    _ => len,
                };
                let mut bytes = self
                    .code_table(name, len)
                    .ok_or_else(|| Error::Missing("the game's code".to_string()))?;
                // The item icons with the mod's rows (crate::content).
                if name == "item_icons" {
                    if let Some(k) = crate::content::kind("items") {
                        let count = crate::content::count(self, k)?;
                        bytes.resize(count * 4, 0);
                        let rows = self
                            .project()
                            .map(|p| p.table_rows("item_icons"))
                            .unwrap_or_default();
                        for (id, row) in rows.iter().filter(|(id, r)| **id < count && r.len() >= 2)
                        {
                            let at = id * 4;
                            bytes[at..at + 2].copy_from_slice(&(row[0] as u16).to_le_bytes());
                            bytes[at + 2..at + 4].copy_from_slice(&(row[1] as u16).to_le_bytes());
                        }
                    }
                }
                let values: Vec<String> = bytes.iter().map(u8::to_string).collect();
                Ok(json(format!("[{}]", values.join(","))))
            }
            Some("preview") if parts.len() == 3 => {
                let chr = member(1)?;
                // `?cells=N` names the bank, `?cells=none` the plain sheet;
                // otherwise the bank is found.
                let named = query
                    .split('&')
                    .find_map(|q| q.strip_prefix("cells="))
                    .map(|v| v.parse::<usize>().ok());
                let bank = match named {
                    Some(given) => given,
                    None => self.cell_bank(chr)?,
                };
                let layout = match bank {
                    Some(cer) => crate::catalog::Layout::Cells {
                        cer: [chr.arc as usize, cer],
                    },
                    None => crate::catalog::Layout::Grid {
                        cols: query_number("cols"),
                    },
                };
                let mut data = crate::catalog::sheet_data(self, chr, member(2)?, &layout)?;
                // The palette bank offset a sprite actor adds (icons).
                let offset = query_number("paloffset").unwrap_or(0) as u8;
                if offset > 0 {
                    data.banks
                        .iter_mut()
                        .for_each(|b| *b = b.saturating_add(offset));
                }
                Ok(png(data.render()))
            }
            Some("textures") if parts.len() == 2 => {
                // The 3D textures of a member: every TEX0 block it holds.
                let bytes = self.member(member(1)?)?;
                let mut list = Vec::new();
                for (b, block) in crate::g3d::find_tex0(&bytes).into_iter().enumerate() {
                    if let Some(tex) = crate::g3d::Tex0::parse(block) {
                        for (i, t) in tex.textures.iter().enumerate() {
                            list.push(format!(
                                r#"{{"block":{b},"index":{i},"name":{:?},"width":{},"height":{},"format":"{:?}"}}"#,
                                t.name, t.width, t.height, t.format
                            ));
                        }
                    }
                }
                Ok(json(format!("[{}]", list.join(","))))
            }
            Some("character") if parts.len() == 3 => {
                // A frame of a character's sprite as the field draws it:
                // the game's, or the mod's (crate::overworld).
                let code =
                    u16::try_from(number(1)?).map_err(|_| Error::BadPath(path.to_string()))?;
                let img = crate::overworld::frame(self, code, number(2)?)?
                    .ok_or_else(|| Error::Missing(path.to_string()))?;
                Ok(png(img))
            }
            Some("charactersheet") if parts.len() == 2 => {
                // A character's sprite as a sheet to draw over: its frames
                // left to right, 16 palette colours (crate::overworld).
                let code =
                    u16::try_from(number(1)?).map_err(|_| Error::BadPath(path.to_string()))?;
                Ok(Asset {
                    mime: "image/png",
                    bytes: crate::overworld::sheet(self, code)?,
                    origin: None,
                })
            }
            Some("follower") if parts.len() == 6 => {
                // A frame of a Pokemon's walking sprite: species, form, sex
                // (2: either), shiny, frame (crate::followers).
                let key = crate::followers::Key::from_numbers([
                    number(1)?,
                    number(2)?,
                    number(3)?,
                    number(4)?,
                ])
                .ok_or_else(|| Error::BadPath(path.to_string()))?;
                let img = crate::followers::frame(self, key, number(5)?)?
                    .ok_or_else(|| Error::Missing(path.to_string()))?;
                Ok(png(img))
            }
            Some("followersheet") if parts.len() == 5 => {
                let key = crate::followers::Key::from_numbers([
                    number(1)?,
                    number(2)?,
                    number(3)?,
                    number(4)?,
                ])
                .ok_or_else(|| Error::BadPath(path.to_string()))?;
                Ok(Asset {
                    mime: "image/png",
                    bytes: crate::followers::sheet(self, key)?,
                    origin: None,
                })
            }
            Some("texture") if parts.len() == 4 => {
                let bytes = self.member(member(1)?)?;
                let blocks = crate::g3d::find_tex0(&bytes);
                let tex = blocks
                    .get(number(2)?)
                    .and_then(|b| crate::g3d::Tex0::parse(b))
                    .ok_or_else(|| Error::Format(format!("{path}: no texture block")))?;
                // With the palette the models draw it with, when known.
                let i = number(3)?;
                let p = crate::texedit::default_palette(self, member(1)?, &tex, i)?;
                let img = tex
                    .decode_with(i, p)
                    .ok_or_else(|| Error::Format(format!("{path}: does not decode")))?;
                Ok(png(img))
            }
            Some("riginfo") if parts.len() == 6 || parts.len() == 7 => {
                let anim = self.rig(&parts[1..])?;
                let (w, h) = anim.frames.first().map_or((0, 0), |f| (f.width, f.height));
                Ok(json(format!(
                    r#"{{"frames":{},"durations":{:?},"width":{w},"height":{h}}}"#,
                    anim.frames.len(),
                    anim.durations
                )))
            }
            Some("rigframe") if parts.len() == 7 || parts.len() == 8 => {
                let last = parts.len() - 1;
                let anim = self.rig(&parts[1..last])?;
                let frame = anim
                    .frames
                    .get(number(last)?)
                    .ok_or_else(|| Error::Missing(path.to_string()))?;
                Ok(png(frame.clone()))
            }
            Some("propmodel") if parts.len() == 3 || parts.len() == 4 => {
                // One building or prop model of a zone's area (see
                // `maprender::render_prop`).
                let (zone, model) = (number(1)?, number(2)? as u16);
                if parts.get(3) == Some(&"info") {
                    let info = crate::maprender::prop_info(self, zone, model)?;
                    return Ok(json(
                        serde_json::to_string(&info).map_err(|e| Error::Format(e.to_string()))?,
                    ));
                }
                if parts.len() == 4 {
                    return Err(Error::BadPath(path.to_string()));
                }
                let px = query_number("px").unwrap_or(64).clamp(8, 1024);
                let image = crate::maprender::render_prop(self, zone, model, px)?;
                Ok(Asset {
                    mime: "image/png",
                    bytes: crate::maprender::encode_png_fast(&image),
                    origin: None,
                })
            }
            Some("maprender") if parts.len() == 2 || parts.len() == 3 => {
                // A zone's map as the game draws it (see `maprender`).
                let zone = number(1)?;
                let flag = |key: &str| {
                    query
                        .split('&')
                        .find_map(|q| q.strip_prefix(key)?.strip_prefix('='))
                };
                let float = |key: &str| flag(key).and_then(|v| v.parse::<f32>().ok());
                let px = query_number("px").unwrap_or(16).clamp(1, 64);
                let buildings = flag("buildings") != Some("0");
                if parts.get(2) == Some(&"info") {
                    let layout = crate::maprender::info(self, zone, px)?;
                    return Ok(json(
                        serde_json::to_string(&layout).map_err(|e| Error::Format(e.to_string()))?,
                    ));
                }
                let season = query_number("season").unwrap_or(0).min(3) as u8;
                if parts.get(2) == Some(&"anim") {
                    let info = crate::maprender::anim_info(self, zone, season)?;
                    return Ok(json(
                        serde_json::to_string(&info).map_err(|e| Error::Format(e.to_string()))?,
                    ));
                }
                if parts.len() == 3 {
                    return Err(Error::BadPath(path.to_string()));
                }
                let frame = query_number("frame").map(|f| f as u32);
                let hour = match flag("time") {
                    Some("day") | None => crate::maprender::DAY_HOUR,
                    Some("morning") => 7.0,
                    Some("evening") => 17.5,
                    Some("night") => 22.0,
                    Some(t) => {
                        // An hour (13 or 13.5) or hh:mm.
                        let (h, m) = t.split_once(':').unwrap_or((t, "0"));
                        let h = h.parse::<f32>().ok().unwrap_or(12.0);
                        h + m.parse::<f32>().unwrap_or(0.0) / 60.0
                    }
                };
                let light = flag("light") != Some("0");
                if flag("view") == Some("camera") {
                    let opts = crate::maprender::CameraOptions {
                        x: float("x").unwrap_or(0.0),
                        z: float("z").unwrap_or(0.0),
                        width: query_number("w").unwrap_or(512),
                        height: query_number("h").unwrap_or(384),
                        setting: query_number("cam"),
                        buildings,
                        supersample: query_number("ss").unwrap_or(0),
                        people: flag("people") != Some("0"),
                        season,
                        hour,
                        light,
                        frame,
                        fog: flag("fog") != Some("0"),
                        weather: match flag("weather") {
                            None => crate::maprender::WeatherSel::Zone,
                            Some("0" | "off") => crate::maprender::WeatherSel::Off,
                            Some(w) => crate::maprender::Weather::parse(w).map_or(
                                crate::maprender::WeatherSel::Off,
                                crate::maprender::WeatherSel::Kind,
                            ),
                        },
                    };
                    let image = crate::maprender::render_camera(self, zone, &opts)?;
                    return Ok(Asset {
                        mime: "image/png",
                        bytes: crate::maprender::encode_png_fast(&image),
                        origin: None,
                    });
                }
                // `roofs=1` draws every building whole, `roofs=0` cuts the
                // tall ones (limit `roofh` tiles, default 3), else the zone
                // decides.
                let roofs = match (flag("roofs"), float("roofh")) {
                    (Some("1"), _) => crate::maprender::Roofs::All,
                    (Some("0"), h) => crate::maprender::Roofs::Cut(h.unwrap_or(3.0) * 16.0),
                    _ => crate::maprender::Roofs::Auto,
                };
                let opts = crate::maprender::Options {
                    px,
                    buildings,
                    supersample: query_number("ss").unwrap_or(0),
                    people: flag("people") == Some("1"),
                    season,
                    hour,
                    light,
                    roofs,
                    frame,
                };
                let image = crate::maprender::render(self, zone, &opts)?.image;
                Ok(Asset {
                    mime: "image/png",
                    bytes: crate::maprender::encode_png_fast(&image),
                    origin: None,
                })
            }
            Some("townmap") => {
                // The Town Map screen's two layers (townmap_grh.c): terrain
                // (tiles 7, screen 16) under the routes and towns (tiles 5,
                // screen 17), both with palette 0 of a/0/8/5.
                let pal = self.nclr(Member { arc: 85, index: 0 })?;
                let layer = |chr: usize, scr: usize, zero| -> Result<Rgba, Error> {
                    let tiles = self.ncgr(Member {
                        arc: 85,
                        index: chr,
                    })?;
                    let screen = Nscr::parse(&self.member(Member {
                        arc: 85,
                        index: scr,
                    })?)
                    .map_err(|e| Error::Format(e.to_string()))?;
                    Ok(image::render_screen(&screen, &tiles, &pal, zero))
                };
                let mut map = layer(7, 16, Zero::Opaque)?;
                let top = layer(5, 17, Zero::Transparent)?;
                for (i, px) in top.pixels.chunks(4).enumerate() {
                    if px[3] != 0 && i * 4 + 4 <= map.pixels.len() {
                        map.pixels[i * 4..i * 4 + 4].copy_from_slice(px);
                    }
                }
                // The terrain fills the top 168 lines of the screen.
                let height = 168.min(map.height);
                map.pixels.truncate(map.width * height * 4);
                map.height = height;
                Ok(png(map))
            }
            Some("spatex") if parts.len() == 3 => {
                // A particle file's texture (crate::spa).
                let n = |i: usize| {
                    parts[i]
                        .parse::<usize>()
                        .map_err(|_| Error::BadPath(path.to_string()))
                };
                let s = crate::spa::load(self, n(1)?)?;
                let block = s
                    .textures
                    .get(n(2)?)
                    .ok_or_else(|| Error::Missing(path.to_string()))?;
                let (info, pixels) = crate::spa::decode_texture(block)?;
                Ok(png(image::Rgba {
                    width: info.width,
                    height: info.height,
                    pixels,
                }))
            }
            Some("typeicon") if parts.len() == 2 => {
                // A type icon with its colours (an added type's, from
                // types.txt; crate::type_pictures).
                let t: usize = parts[1]
                    .parse()
                    .map_err(|_| Error::BadPath(path.to_string()))?;
                let icon = crate::type_pictures::icon_of(self, t)?;
                let pixels =
                    crate::type_pictures::rgba(&icon, &crate::type_pictures::palette_of(self, t));
                Ok(png(image::Rgba {
                    width: 32,
                    height: 16,
                    pixels,
                }))
            }
            Some("cry") if parts.len() == 2 => {
                // A Pokemon cry: wave archive n holds its one wave
                // (docs/game-data-map.md, pm_voice.c).
                let sdat = self
                    .sdat()
                    .ok_or_else(|| Error::Missing("the sound archive".to_string()))?;
                let n: u32 = parts[1]
                    .trim_end_matches(".wav")
                    .parse()
                    .map_err(|_| Error::BadPath(path.to_string()))?;
                let swar = sdat
                    .wave_archive_file(n)
                    .ok_or_else(|| Error::Missing(path.to_string()))?;
                let swar =
                    crate::sdat::Swar::parse(swar).map_err(|e| Error::Format(e.to_string()))?;
                let wave = swar.wave(0).map_err(|e| Error::Format(e.to_string()))?;
                let mono = wave.decode();
                let stereo: Vec<i16> = mono.iter().flat_map(|&v| [v, v]).collect();
                Ok(Asset {
                    mime: "audio/wav",
                    bytes: crate::sdat::to_wav(&stereo, wave.native_rate().round() as u32),
                    origin: None,
                })
            }
            Some("sound") if parts.len() == 2 => {
                let sdat = self
                    .sdat()
                    .ok_or_else(|| Error::Missing("the sound archive".to_string()))?;
                let seq = parts[1].trim_end_matches(".wav");
                let index = match seq.parse::<u32>() {
                    Ok(n) => n,
                    Err(_) => sdat
                        .find(crate::sdat::Kind::Seq, seq)
                        .ok_or_else(|| Error::Missing(path.to_string()))?,
                };
                let seconds = query_number("seconds").unwrap_or(30) as f64;
                let clip = crate::sdat::render(
                    &sdat,
                    index,
                    &crate::sdat::Options {
                        max_seconds: seconds,
                        ..Default::default()
                    },
                )
                .map_err(|e| Error::Format(format!("{path}: {e}")))?;
                Ok(Asset {
                    mime: "audio/wav",
                    bytes: crate::sdat::to_wav(&clip.samples, clip.rate),
                    origin: None,
                })
            }
            Some("text") if parts.len() >= 6 => {
                let font = self.font(member(1)?)?;
                let palette = self.nclr(member(2)?)?;
                let bank = number(3)?;
                let colors = parse_colors(parts[4])
                    .ok_or_else(|| Error::BadPath(format!("{path}: colors")))?;
                // The text may itself hold '/'.
                let text = parts[5..].join("/");
                let units: Vec<u16> = text.encode_utf16().collect();
                Ok(png(render_text(&font, &palette, bank, colors, &units)))
            }
            _ => Err(Error::BadPath(path.to_string())),
        }
    }

    /// The game's code images, when the source has them.
    pub fn code(&self) -> Option<&CodeImages> {
        self.code.as_ref()
    }

    /// The game's packed-character table (codes 0x100..0x131 of packed
    /// strings), read from the ROM's ARM9 image.
    pub fn packed_table(&self) -> Option<Vec<u16>> {
        let raw = self.code_table("packed_chars", crate::msg::PACKED_TABLE_LEN * 2)?;
        Some(
            raw.as_chunks::<2>()
                .0
                .iter()
                .map(|&c| u16::from_le_bytes(c))
                .collect(),
        )
    }

    /// The bytes of a named code table in this cartridge.
    fn code_table(&self, name: &str, len: usize) -> Option<Vec<u8>> {
        Some(self.code.as_ref()?.table(name, len)?.to_vec())
    }

    fn archive(&self, arc: u16) -> Result<Arc<narc::Narc>, Error> {
        if let Some(a) = lock(&self.archives).get(&arc) {
            return Ok(a.clone());
        }
        let rel = self
            .pair()
            .archive_path(arc)
            .ok_or_else(|| Error::Missing(format!("archive {arc} is not in this game")))?;
        let bytes = self
            .source
            .read(&rel)
            .map_err(|e| Error::Missing(format!("{rel}: {e}")))?;
        let archive =
            Arc::new(narc::Narc::parse(bytes).map_err(|e| Error::Format(format!("{rel}: {e}")))?);
        lock(&self.archives).insert(arc, archive.clone());
        Ok(archive)
    }

    /// A member's bytes, decompressed when compressed.
    pub fn member(&self, m: Member) -> Result<Vec<u8>, Error> {
        let bytes = self.member_base(m)?;
        // A text bank takes the mod's line file on top, as the port merges
        // it (eidos sdk/vfs_msg.h).
        if TEXT_ARCHIVES.contains(&m.arc) {
            if let Some(p) = &self.project {
                let lines = p.msg_lines(m.arc, m.index);
                if !lines.is_empty() {
                    return merge_lines(&bytes, &lines);
                }
            }
        }
        Ok(bytes)
    }

    /// How many files an archive has with the mod's.
    pub fn member_count(&self, arc: u16) -> Result<usize, Error> {
        let own = self.project.as_ref().and_then(|p| p.last_member(arc));
        Ok(self.archive(arc)?.len().max(own.map_or(0, |i| i + 1)))
    }

    /// A member as stored, compressed or not: the mod's file, else the
    /// game's. For copying a member to another index without changing how
    /// it is packed (the game reads some LZ10 or LZ11 packed, some raw).
    pub fn member_stored(&self, m: Member) -> Result<Vec<u8>, Error> {
        if let Some(bytes) = self.project.as_ref().and_then(|p| p.member(m.arc, m.index)) {
            return Ok(bytes);
        }
        let archive = self.archive(m.arc)?;
        archive
            .raw(m.index)
            .map(<[u8]>::to_vec)
            .map_err(|e| Error::Missing(format!("{}:{}: {e}", m.arc, m.index)))
    }

    /// The game's own member, decompressed, whatever the mod holds.
    pub fn game_member(&self, m: Member) -> Result<Vec<u8>, Error> {
        let archive = self.archive(m.arc)?;
        let raw = archive
            .raw(m.index)
            .map_err(|e| Error::Missing(format!("{}:{}: {e}", m.arc, m.index)))?;
        Ok(lz::decompress_if_compressed(raw).into_owned())
    }

    /// A member without the mod's text lines: the mod's member, else the
    /// game's.
    pub fn member_base(&self, m: Member) -> Result<Vec<u8>, Error> {
        if let Some(bytes) = self.project.as_ref().and_then(|p| p.member(m.arc, m.index)) {
            return Ok(lz::decompress_if_compressed(&bytes).into_owned());
        }
        let archive = self.archive(m.arc)?;
        let raw = archive
            .raw(m.index)
            .map_err(|e| Error::Missing(format!("{}:{}: {e}", m.arc, m.index)))?;
        Ok(lz::decompress_if_compressed(raw).into_owned())
    }

    /// A member's bytes as stored, compressed or not.
    pub fn member_raw(&self, m: Member) -> Result<Vec<u8>, Error> {
        if let Some(bytes) = self.project.as_ref().and_then(|p| p.member(m.arc, m.index)) {
            return Ok(bytes);
        }
        let archive = self.archive(m.arc)?;
        archive
            .raw(m.index)
            .map(|raw| raw.to_vec())
            .map_err(|e| Error::Missing(format!("{}:{}: {e}", m.arc, m.index)))
    }

    fn ncgr(&self, m: Member) -> Result<Ncgr, Error> {
        Ncgr::parse(&self.member(m)?)
            .map_err(|e| Error::Format(format!("{}:{}: {e}", m.arc, m.index)))
    }

    fn nclr(&self, m: Member) -> Result<Palette, Error> {
        Palette::parse(&self.member(m)?)
            .map_err(|e| Error::Format(format!("{}:{}: {e}", m.arc, m.index)))
    }

    /// A font, parsed once.
    pub fn font(&self, m: Member) -> Result<Arc<Font>, Error> {
        if let Some(f) = lock(&self.fonts).get(&m) {
            return Ok(f.clone());
        }
        let font = Arc::new(
            Font::parse(&self.member(m)?)
                .map_err(|e| Error::Format(format!("{}:{}: {e}", m.arc, m.index)))?,
        );
        lock(&self.fonts).insert(m, font.clone());
        Ok(font)
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn parse_colors(s: &str) -> Option<[u8; 3]> {
    let v: Vec<u8> = s
        .split(',')
        .map(|c| c.parse().ok())
        .collect::<Option<_>>()?;
    v.try_into().ok()
}

/// Tiles by index into rows of `cols`, colour 0 transparent.
pub fn render_tiles(
    tiles: &Ncgr,
    palette: &Palette,
    bank: usize,
    cols: usize,
    list: &[Option<usize>],
) -> Rgba {
    let rows = list.len().div_ceil(cols).max(1);
    let mut out = Rgba::new(cols * 8, rows * 8);
    let base = match tiles.depth {
        crate::ncgr::Depth::Bpp4 => bank * 16,
        crate::ncgr::Depth::Bpp8 => 0,
    };
    for (n, index) in list.iter().enumerate() {
        let Some(index) = index else { continue };
        let tile = tiles.tile(*index, false, false);
        for (p, &ci) in tile.iter().enumerate() {
            if ci != 0 {
                let x = n % cols * 8 + p % 8;
                let y = n / cols * 8 + p / 8;
                let i = (y * out.width + x) * 4;
                out.pixels[i..i + 4].copy_from_slice(&palette.rgba(base + ci as usize));
            }
        }
    }
    out
}

/// Text as the game prints it (printsys.c): each glyph is drawn at the pen
/// plus its left bearing, `width` columns of the cell, colour 0 left
/// transparent; the pen moves by the glyph's advance. A newline (U+000A or
/// the game's 0xFFFE) starts a new line one line height lower.
pub fn render_text(
    font: &Font,
    palette: &Palette,
    bank: usize,
    colors: [u8; 3],
    text: &[u16],
) -> Rgba {
    let lines: Vec<&[u16]> = text.split(|&c| c == 0x000A || c == 0xFFFE).collect();
    let width = lines
        .iter()
        .map(|l| font.measure(l) as usize)
        .max()
        .unwrap_or(0)
        .max(1);
    let line_height = font.line_height as usize;
    let mut out = Rgba::new(width, (line_height * lines.len()).max(1));
    let cw = font.cell_width as usize;
    for (row, line) in lines.iter().enumerate() {
        let mut pen = 0i32;
        for &code in *line {
            let Some(glyph) = font.glyph_for(code) else {
                continue;
            };
            let indices = glyph.colored(colors);
            for y in 0..(font.cell_height as usize).min(line_height) {
                for x in 0..(glyph.width as usize).min(cw) {
                    let ci = indices[y * cw + x];
                    if ci == 0 {
                        continue;
                    }
                    let px = pen + glyph.left as i32 + x as i32;
                    let py = row * line_height + y;
                    if px < 0 || px as usize >= out.width {
                        continue;
                    }
                    let i = (py * out.width + px as usize) * 4;
                    out.pixels[i..i + 4].copy_from_slice(&palette.rgba(bank * 16 + ci as usize));
                }
            }
            pen += glyph.advance as i32;
        }
    }
    out
}

pub use nds::image::encode_png;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ncgr, nclr};

    #[test]
    fn member_refs() {
        assert_eq!(
            "5:9".parse::<Member>().unwrap(),
            Member { arc: 5, index: 9 }
        );
        assert!("5".parse::<Member>().is_err());
        assert!("x:1".parse::<Member>().is_err());
    }

    #[test]
    fn png_round_numbers() {
        let mut img = Rgba::new(2, 1);
        img.pixels[..4].copy_from_slice(&[255, 0, 0, 255]);
        let bytes = encode_png(&img);
        assert_eq!(&bytes[1..4], b"PNG");
        let decoder = png::Decoder::new(std::io::Cursor::new(bytes));
        let mut reader = decoder.read_info().unwrap();
        let mut buf = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut buf).unwrap();
        assert_eq!(&buf[..8], &[255, 0, 0, 255, 0, 0, 0, 0]);
    }

    #[test]
    fn tiles_layout() {
        let data: Vec<u8> = (0..2u8).flat_map(|t| [(t + 1) * 0x11; 32]).collect();
        let tiles = Ncgr::parse(&ncgr::build(2, 1, ncgr::Depth::Bpp4, &data)).unwrap();
        let palette = Palette::parse(&nclr::build(3, &[0, 0x001F, 0x03E0])).unwrap();
        let img = render_tiles(&tiles, &palette, 0, 2, &[Some(1), None, Some(0)]);
        assert_eq!((img.width, img.height), (16, 16));
        assert_eq!(img.get(0, 0), palette.rgba(2));
        assert_eq!(img.get(8, 0), [0, 0, 0, 0]);
        assert_eq!(img.get(0, 8), palette.rgba(1));
    }

    #[test]
    fn raw_and_decompressed_members() {
        let dir = tempfile::tempdir().unwrap();
        let plain: Vec<u8> = (0..200u32).map(|i| (i % 7) as u8).collect();
        let packed = crate::lz::compress(crate::lz::Kind::Lz10, &plain);
        assert_ne!(packed, plain);
        let file = dir.path().join("data").join(narc::archive_path(5).unwrap());
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, narc::build(&[&packed, &plain])).unwrap();
        let crate::data_root::DataRootCheck::Ready(root) = crate::data_root::check(dir.path())
        else {
            panic!()
        };
        let bridge = Bridge::new(root);
        let m = Member { arc: 5, index: 0 };
        assert_eq!(bridge.member_raw(m).unwrap(), packed);
        assert_eq!(bridge.member(m).unwrap(), plain);
        let m = Member { arc: 5, index: 1 };
        assert_eq!(bridge.member_raw(m).unwrap(), plain);
        assert!(bridge.member_raw(Member { arc: 5, index: 2 }).is_err());
    }

    #[test]
    fn bad_paths() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("data/a")).unwrap();
        let crate::data_root::DataRootCheck::Ready(root) = crate::data_root::check(dir.path())
        else {
            panic!()
        };
        let bridge = Bridge::new(root);
        assert!(matches!(bridge.serve("nothing"), Err(Error::BadPath(_))));
        assert!(matches!(
            bridge.serve("sheet/5:9/5:3/x"),
            Err(Error::Missing(_)) | Err(Error::BadPath(_))
        ));
        assert!(matches!(
            bridge.serve("sheet/5:9/5:3/0"),
            Err(Error::Missing(_))
        ));
    }
}
