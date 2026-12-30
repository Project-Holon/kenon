//! New types for an exported ROM: the files, and the tables with a row per
//! type. The code is core/rom/types.c and eidos's own screens (tools/rom-code.py).
//!
//! eidos gives a new type's icon two colours while the game runs. The palette
//! of the game's icons (a/0/8/3 file 0x21) has three rows, one per group of
//! types, and leaves six colours of the third free. Here they are the colours of
//! the first three new types. A later one takes the nearest colours of that row.

use crate::bridge::{Bridge, Member};
use crate::code::Image;
use crate::msg;
use crate::project::Project;
use crate::romblock;
use crate::romcode::{Code, TYPES};
use crate::type_pictures::{self, TypeLook};

const ICONS: u16 = 83;
const LABELS: u16 = 159;
const BUTTONS: u16 = 11;
const ICON_PALETTE: usize = 0x21;
/// Normal's icon and move button.
const NORMAL_ICON: usize = 0x22;
const NORMAL_BUTTON: usize = 0xC2;
/// The row of the icon palette with free colours, and which.
const ROW: usize = 2;
const FREE: std::ops::Range<usize> = 8..14;
/// Colours of a move button that go by type.
const SHADES: usize = 8;
/// "No type" in the game, and in the ROM: past every type a mod can add.
const NO_TYPE: u8 = TYPES as u8;
const NEW_NO_TYPE: u8 = 31;

/// The names of types, and the texts of the Pokedex's search, which finds a
/// new type's name where eidos does (`patch_ov210_zknsearch_main.c`).
pub(crate) const NAMES: usize = 199;
pub(crate) const SEARCH: usize = 277;
const SEARCH_LINE: usize = 256;

pub(crate) struct Types {
    /// Files: archive, number, bytes.
    pub members: Vec<(u16, usize, Vec<u8>)>,
    count: usize,
    chart: Vec<u8>,
    /// Icon and label files of each new type.
    looks: Vec<[u16; 2]>,
    /// Per type: the palette of its move button, and in the Hall of Fame.
    buttons: Vec<u32>,
    hof: Vec<(u32, u32)>,
    /// New types with no colours of their own.
    pub crowded: usize,
}

/// Where a file's colours or pixels start: after the header of its block.
fn data_at(file: &[u8], block: &[u8; 4], header: usize) -> Result<usize, String> {
    file.windows(4)
        .position(|w| w == block)
        .map(|at| at + header)
        .filter(|&at| at < file.len())
        .ok_or_else(|| "A type's picture does not read.".into())
}

fn color(file: &[u8], at: usize, i: usize) -> u16 {
    u16::from_le_bytes([file[at + i * 2], file[at + i * 2 + 1]])
}

fn set_color(file: &mut [u8], at: usize, i: usize, c: u16) {
    file[at + i * 2..at + i * 2 + 2].copy_from_slice(&c.to_le_bytes());
}

fn distance(a: u16, b: u16) -> i32 {
    let part = |c: u16, s: u16| (c >> s & 31) as i32;
    [0, 5, 10]
        .map(|s| (part(a, s) - part(b, s)).pow(2))
        .iter()
        .sum()
}

/// Changes the colour numbers of a picture of 16 colours.
fn recolour(file: &mut [u8], to: &[u8; 16]) -> Result<(), String> {
    let at = data_at(file, b"RAHC", 0x20)?;
    for b in &mut file[at..] {
        *b = to[(*b & 15) as usize] | to[(*b >> 4) as usize] << 4;
    }
    Ok(())
}

pub(crate) fn make(bridge: &Bridge, project: &Project) -> Result<Option<Types>, String> {
    let chart = crate::types::chart(bridge).map_err(|e| e.to_string())?;
    let count = chart.len();
    if count <= TYPES {
        return Ok(None);
    }
    let read = |arc: u16, index: usize| {
        bridge
            .member(Member { arc, index })
            .map_err(|e| e.to_string())
    };
    let looks = type_pictures::all(project);
    let mut palette = read(ICONS, ICON_PALETTE)?;
    let colors = data_at(&palette, b"TTLP", 0x18)? + ROW * 32;
    let button = read(BUTTONS, NORMAL_BUTTON)?;
    let shades = data_at(&button, b"TTLP", 0x18)? + SHADES * 2;
    let mut next_button = bridge
        .base_archive(BUTTONS)
        .map_err(|e| e.to_string())?
        .len()
        .max(project.last_member(BUTTONS).map_or(0, |l| l + 1));
    let mut out = Types {
        members: Vec::new(),
        count,
        chart: chart.concat(),
        looks: Vec::new(),
        buttons: Vec::new(),
        hof: Vec::new(),
        crowded: 0,
    };
    let mut free = FREE;
    for t in TYPES..count {
        let Some(look) = looks.get(&t).filter(|l| l.icon != 0) else {
            out.looks.push([NORMAL_ICON as u16, u16::MAX]);
            out.buttons.push(NORMAL_BUTTON as u32);
            let (particles, palette) = type_pictures::HOF[0];
            out.hof.push((particles as u32, palette as u32));
            continue;
        };
        // The icon's colours 1, 2 .. become places in the palette's row.
        let mut to: [u8; 16] = std::array::from_fn(|i| i as u8);
        let mine: Vec<u16> = look
            .colors
            .iter()
            .filter_map(|c| type_pictures::from_hex(c))
            .collect();
        let own = free.len() >= mine.len();
        out.crowded += usize::from(!own);
        for (i, &c) in mine.iter().enumerate().take(13) {
            let place = if own {
                let place = free.next().expect("counted");
                set_color(&mut palette, colors, place, c);
                place
            } else {
                (1..FREE.end)
                    .min_by_key(|&k| distance(color(&palette, colors, k), c))
                    .expect("a row has colours")
            };
            to[i + 1] = place as u8;
        }
        let mut place = |arc: u16, index: usize| -> Result<u16, String> {
            let mut file = read(arc, index)?;
            recolour(&mut file, &to)?;
            out.members.push((arc, index, file));
            Ok(index as u16)
        };
        let icon = place(ICONS, look.icon)?;
        let label = look.label.map_or(Ok(u16::MAX), |l| place(LABELS, l))?;
        out.looks.push([icon, label]);
        out.buttons.push(match button_colors(look) {
            Some(colors) => {
                let mut file = button.clone();
                for (i, c) in colors.into_iter().enumerate() {
                    set_color(&mut file, shades, i, c);
                }
                out.members.push((BUTTONS, next_button, file));
                next_button += 1;
                next_button as u32 - 1
            }
            None => NORMAL_BUTTON as u32,
        });
        out.hof.push((look.hof.0 as u32, look.hof.1 as u32));
    }
    out.members.push((ICONS, ICON_PALETTE, palette));
    Ok(Some(out))
}

fn button_colors(look: &TypeLook) -> Option<[u16; 6]> {
    let all: Option<Vec<u16>> = look
        .button
        .iter()
        .map(|c| type_pictures::from_hex(c))
        .collect();
    all?.try_into().ok()
}

impl Types {
    /// The search's texts with the names of the new types, from their bank.
    pub fn search_lines(&self, search: &[u8], names: &[u8]) -> Result<Vec<u8>, String> {
        let read = |b: &[u8]| {
            let plain = crate::lz::decompress_if_compressed(b);
            msg::Bank::parse(&plain).map_err(|e| e.to_string())
        };
        let (mut bank, names) = (read(search)?, read(names)?);
        for (s, from) in bank.sections.iter_mut().zip(&names.sections) {
            let empty = msg::Message {
                units: Vec::new(),
                reserved: 0,
            };
            if s.messages.len() > SEARCH_LINE {
                return Err("The Pokédex's search texts are longer than kenon expects.".into());
            }
            s.messages.resize(SEARCH_LINE, empty);
            s.messages
                .extend(from.messages.iter().take(self.count).skip(TYPES).cloned());
        }
        Ok(bank.build())
    }

    /// Puts the tables in the block and "no type" past the new types.
    pub fn put(&self, code: &mut Code) -> Result<romblock::TypeParams, String> {
        const ODD: &str = "The game's code is not what kenon expects (types).";
        let places = romblock::type_places(&code.game.clone())?;
        for (region, at) in &places.none {
            let byte = &mut code.bytes(romblock::image_of(region), romblock::hex(at), 1)?[0];
            if *byte != NO_TYPE {
                return Err(ODD.into());
            }
            *byte = NEW_NO_TYPE;
        }
        let tables = [
            (&places.buttons, self.buttons.clone()),
            (&places.particles, self.hof.iter().map(|h| h.0).collect()),
            (&places.palettes, self.hof.iter().map(|h| h.1).collect()),
        ];
        for ((region, table, pointer), mine) in tables {
            let (image, table) = (romblock::image_of(region), romblock::hex(table));
            let mut all = code.words(image, table, TYPES)?;
            all.extend(mine);
            let bytes: Vec<u8> = all.iter().flat_map(|w| w.to_le_bytes()).collect();
            code.point(image, romblock::hex(pointer), table, &bytes)?;
        }
        let looks: Vec<u8> = self
            .looks
            .as_flattened()
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        code.holds(Image::Overlay(93), "types");
        code.holds(Image::Overlay(93), "type_chart");
        Ok(romblock::TypeParams {
            count: self.count as u32,
            chart: code.room.put(&self.chart),
            looks: code.room.put(&looks),
        })
    }
}
