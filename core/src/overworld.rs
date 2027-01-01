//! Overworld characters: each object code's a/0/4/8 row (draw type, size,
//! shadow, footprints, walk) and, for a flat sprite, its a/0/4/9 sprite
//! file (a BTX0 of 4-bit frames and a palette).
//!
//! kenon changes the game's own data. A new picture goes into the code's
//! sprite file, or into a file of its own past the game's when other codes
//! share it (the row then points there). A new character is a row
//! appended past the game's 799, copied from another code's row, with a
//! code from 0x3000 to 0x3EFF and a sprite file of its own: eidos (0.3.0)
//! finds such a row by the code it holds (sdk/ow_sprites.c). Names live
//! in the project's names file (crate::scriptnames, `look` lines).
//!
//! A mod can also give sprites with eidos's `eidos/tables/overworld.txt`
//! (eidos docs/game-tables.md), `<code> = <picture.png> [like <code>]`.
//! This module reads those lines by eidos's rules, so the editor draws what
//! the game draws and shows the lines eidos leaves out. A new picture for
//! a line's code goes into the data and the line goes. PNG sheets in and
//! out hold the frames left to right, 16 colours with colour 0 see-through
//! (the layout of eidos's EIDOS_OW_EXPORT).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use serde::Serialize;

use crate::bridge::{Bridge, Error, Member};
use crate::characters::{FIRST_NEW_CODE, LAST_NEW_CODE, MOST_ROWS};
use crate::image::Rgba;
use crate::pair::Pair;
use crate::project::Project;

pub const FILE: &str = "eidos/tables/overworld.txt";
const SPRITES: &str = "eidos/sprites";
const OBJECT_CODES: u16 = 48;
const OBJECT_TEXTURES: u16 = 49;
const ROW: usize = 28;
/// The game's own rows; a mod's added rows come after them.
fn game_rows(pair: Pair) -> usize {
    match pair {
        Pair::First => 799,
        Pair::Second => 1008,
    }
}
/// The most frames eidos takes from a template.
const MAX_FRAMES: usize = 64;

fn bad(msg: impl Into<String>) -> Error {
    Error::Refused(msg.into())
}

fn io(e: std::io::Error) -> Error {
    Error::Refused(e.to_string())
}

fn rd16(b: &[u8], at: usize) -> Option<u16> {
    b.get(at..at + 2).map(|x| u16::from_le_bytes([x[0], x[1]]))
}

fn rd32(b: &[u8], at: usize) -> Option<u32> {
    b.get(at..at + 4)
        .map(|x| u32::from_le_bytes(x.try_into().unwrap()))
}

/// A line of overworld.txt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub code: u16,
    /// The PNG, from the mod's folder.
    pub png: String,
    /// The code whose row and sprite a new code starts from.
    pub like: Option<u16>,
    /// The name kenon shows (the line's comment).
    pub name: String,
}

/// A number as C's `strtoul(s, &end, 0)` reads a whole word: `0x` hex, a
/// leading `0` octal, else decimal.
pub(crate) fn c_number(s: &str) -> Option<u32> {
    let (digits, radix) = match s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        Some(hex) => (hex, 16),
        None if s.len() > 1 && s.starts_with('0') => (&s[1..], 8),
        None => (s, 10),
    };
    if digits.is_empty() || digits.starts_with(['+', '-']) {
        return None;
    }
    u32::from_str_radix(digits, radix).ok()
}

/// One line as eidos reads it: None for an empty line, Err for one it
/// leaves out.
fn parse_line(text: &str) -> Option<Result<Line, String>> {
    let (body, comment) = text.split_once('#').unwrap_or((text, ""));
    let body = body.trim_start();
    if body.is_empty() {
        return None;
    }
    let shape = || Err("expected `<code> = <picture.png> [like <code>]`".to_string());
    let end = body
        .find(|c: char| c == '=' || c.is_whitespace())
        .unwrap_or(body.len());
    let (code, rest) = body.split_at(end);
    let Some(rest) = rest.trim_start().strip_prefix('=') else {
        return Some(shape());
    };
    let mut words = rest.split_whitespace();
    let (Some(png), word, like) = (words.next(), words.next(), words.next()) else {
        return Some(shape());
    };
    if word.is_some() && (word != Some("like") || like.is_none()) {
        return Some(shape());
    }
    let Some(code) = c_number(code) else {
        return Some(shape());
    };
    let like = match like.map(c_number) {
        Some(None) => return Some(Err("`like` takes an object code".into())),
        Some(Some(n)) => n,
        None => 0,
    };
    if png.contains("..") || png.starts_with(['/', '\\']) || png.contains(':') {
        return Some(Err("the picture must be inside the mod's folder".into()));
    }
    let (Ok(code), Ok(like)) = (u16::try_from(code), u16::try_from(like)) else {
        return Some(Err(format!("0x{code:X} is not an object code")));
    };
    Some(Ok(Line {
        code,
        png: png.to_string(),
        like: (like != 0).then_some(like),
        name: comment.trim().to_string(),
    }))
}

/// The mod's lines in file order, a later line for a code taking the
/// earlier one's place (as eidos's later mod does).
pub fn lines(project: &Project) -> Vec<Line> {
    let Ok(text) = std::fs::read_to_string(project.data.join(FILE)) else {
        return Vec::new();
    };
    let mut out: Vec<Line> = Vec::new();
    for line in text.lines().filter_map(parse_line).flatten() {
        match out.iter_mut().find(|l| l.code == line.code) {
            Some(old) => *old = line,
            None => out.push(line),
        }
    }
    out
}

/// The lines eidos leaves out for their wording: (line number, reason).
pub fn bad_lines(project: &Project) -> Vec<(usize, String)> {
    let Ok(text) = std::fs::read_to_string(project.data.join(FILE)) else {
        return Vec::new();
    };
    text.lines()
        .enumerate()
        .filter_map(|(i, l)| match parse_line(l)? {
            Err(why) => Some((i + 1, why)),
            Ok(_) => None,
        })
        .collect()
}

fn write(project: &Project, lines: &[Line]) -> Result<(), Error> {
    let path = project.data.join(FILE);
    if lines.is_empty() {
        if path.is_file() {
            std::fs::remove_file(&path).map_err(io)?;
        }
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(io)?;
    }
    let mut text =
        String::from("# Written by kenon: <code> = <picture.png> [like <code>]  # <name>\n");
    for l in lines {
        text.push_str(&format!("0x{:04X} = {}", l.code, l.png));
        if let Some(like) = l.like {
            text.push_str(&format!(" like 0x{like:04X}"));
        }
        let name: String = l
            .name
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect();
        if !name.trim().is_empty() {
            text.push_str(&format!("  # {}", name.trim()));
        }
        text.push('\n');
    }
    eidos_mod::manifest::write_atomic(&path, text.as_bytes()).map_err(io)?;
    Ok(())
}

// The sprite file (eidos sdk/ow_sprites.c `btx_parse`).

/// A sprite file: a BTX0 whose TEX0 holds 4-bit textures of one size.
struct Btx {
    frames: usize,
    cw: usize,
    ch: usize,
    /// Where each frame's texels are.
    texel: Vec<usize>,
    /// Where the first palette's 16 colours are.
    palette: usize,
}

/// A TEX0 dictionary's entries: (start, count, entry size).
fn dict_entries(d: &[u8], at: usize) -> Option<(usize, usize, usize)> {
    let n = d.len();
    if at + 4 > n {
        return None;
    }
    let num = d[at + 1] as usize;
    let base = at + 12 + num * 4;
    if base + 4 > n {
        return None;
    }
    let esz = rd16(d, base)? as usize;
    (esz >= 4 && base + 4 + num * esz <= n).then_some((base + 4, num, esz))
}

fn btx(d: &[u8]) -> Option<Btx> {
    let n = d.len();
    if n < 0x14 || &d[..4] != b"BTX0" {
        return None;
    }
    let t = rd32(d, 0x10)? as usize;
    if t + 0x3C > n || &d[t..t + 4] != b"TEX0" {
        return None;
    }
    let tex_dict = t + rd16(d, t + 0x0E)? as usize;
    let tex_data = t + rd32(d, t + 0x14)? as usize;
    let pal_dict = t + rd32(d, t + 0x34)? as usize;
    let pal_data = t + rd32(d, t + 0x38)? as usize;
    let (ents, count, esz) = dict_entries(d, tex_dict)?;
    if count == 0 || count > MAX_FRAMES {
        return None;
    }
    let mut b = Btx {
        frames: count,
        cw: 0,
        ch: 0,
        texel: Vec::with_capacity(count),
        palette: 0,
    };
    for i in 0..count {
        let p = rd32(d, ents + i * esz)?;
        let w = 8usize << ((p >> 20) & 7);
        let h = 8usize << ((p >> 23) & 7);
        if (p >> 26) & 7 != 3 || (i > 0 && (w, h) != (b.cw, b.ch)) {
            return None; // (16 colours, one size)
        }
        b.cw = w;
        b.ch = h;
        let at = tex_data + (((p & 0xFFFF) as usize) << 3);
        if at + w * h / 2 > n {
            return None;
        }
        b.texel.push(at);
    }
    let (ents, count, _) = dict_entries(d, pal_dict)?;
    if count == 0 {
        return None;
    }
    b.palette = pal_data + ((rd16(d, ents)? as usize) << 3);
    (b.palette + 32 <= n).then_some(b)
}

/// A 15-bit colour at 8 bits per channel, as eidos writes it.
fn expand(c: u16) -> [u8; 3] {
    let e = |v: u16| ((v & 31) << 3 | (v & 31) >> 2) as u8;
    [e(c), e(c >> 5), e(c >> 10)]
}

/// An 8-bit colour cut to the DS's 5 bits, as eidos does.
fn cut(r: u8, g: u8, b: u8) -> u16 {
    (r >> 3) as u16 | ((g >> 3) as u16) << 5 | ((b >> 3) as u16) << 10
}

/// The sprite's frames as colour numbers, frame after frame, and its 16
/// colours.
fn cells(d: &[u8], b: &Btx) -> (Vec<u8>, [u16; 16]) {
    let per = b.cw * b.ch;
    let mut out = vec![0u8; b.frames * per];
    for f in 0..b.frames {
        for i in 0..per {
            let t = d[b.texel[f] + i / 2];
            out[f * per + i] = if i % 2 == 0 { t & 15 } else { t >> 4 };
        }
    }
    let mut colours = [0u16; 16];
    for (i, c) in colours.iter_mut().enumerate() {
        *c = rd16(d, b.palette + i * 2).unwrap_or(0);
    }
    (out, colours)
}

/// The template with these frames and colours (eidos `make_sprite`): the
/// texels of each frame and the first palette.
fn make_sprite(tmpl: &[u8], b: &Btx, cells: &[u8], colours: &[u16; 16]) -> Vec<u8> {
    let mut out = tmpl.to_vec();
    let per = b.cw * b.ch;
    for f in 0..b.frames {
        let c = &cells[f * per..(f + 1) * per];
        for i in (0..per).step_by(2) {
            out[b.texel[f] + i / 2] = c[i] | c[i + 1] << 4;
        }
    }
    for (i, c) in colours.iter().enumerate() {
        out[b.palette + i * 2..b.palette + i * 2 + 2].copy_from_slice(&c.to_le_bytes());
    }
    out
}

// The PNG a line names (eidos `png_frames`).

/// A PNG as eidos's reader sees it.
enum Picture {
    /// Palette colours: the colour numbers and the palette.
    Indexed {
        width: usize,
        height: usize,
        index: Vec<u8>,
        palette: Vec<[u8; 3]>,
    },
    Rgba(Rgba),
}

impl Picture {
    fn size(&self) -> (usize, usize) {
        match self {
            Picture::Indexed { width, height, .. } => (*width, *height),
            Picture::Rgba(img) => (img.width, img.height),
        }
    }
}

fn read_png(bytes: &[u8]) -> Result<Picture, Error> {
    let bad_png = |e: png::DecodingError| bad(format!("not a PNG picture: {e}"));
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::IDENTITY);
    let reader = decoder.read_info().map_err(bad_png)?;
    let info = reader.info();
    if info.color_type != png::ColorType::Indexed || info.bit_depth == png::BitDepth::Sixteen {
        return crate::import::decode_png(bytes).map(Picture::Rgba);
    }
    let palette: Vec<[u8; 3]> = info
        .palette
        .as_deref()
        .unwrap_or(&[])
        .as_chunks::<3>()
        .0
        .to_vec();
    let depth = info.bit_depth as usize;
    let mut reader = reader;
    let mut buf = vec![
        0;
        reader
            .output_buffer_size()
            .ok_or_else(|| bad("PNG too large"))?
    ];
    let frame = reader.next_frame(&mut buf).map_err(bad_png)?;
    let (width, height) = (frame.width as usize, frame.height as usize);
    let line = frame.line_size;
    let per_byte = 8 / depth;
    let mask = (1u16 << depth) as u8 - 1;
    let mut index = Vec::with_capacity(width * height);
    for y in 0..height {
        let row = &buf[y * line..(y + 1) * line];
        for x in 0..width {
            let byte = row[x / per_byte];
            let shift = 8 - depth * (x % per_byte + 1);
            index.push((byte >> shift) & mask);
        }
    }
    Ok(Picture::Indexed {
        width,
        height,
        index,
        palette,
    })
}

/// The picture's frames for a template, in eidos's rules: the template's
/// frame count of its frame size, left to right then top to bottom; with a
/// palette, colour numbers 0 to 15; without one, each pixel fully
/// see-through or fully drawn and at most 15 colours, numbered as they
/// appear. Colour 0 is the see-through one: the game never draws it
/// (BILLBOARD_Draw sets that itself, whatever a texture's bit 29 says).
fn png_frames(pic: &Picture, b: &Btx) -> Result<(Vec<u8>, [u16; 16]), String> {
    let (w, h) = pic.size();
    if w % b.cw != 0 || h % b.ch != 0 || (w / b.cw) * (h / b.ch) != b.frames {
        return Err(format!(
            "the picture is {w}x{h}; it must hold the template's {} frames of {}x{}, \
             left to right then top to bottom",
            b.frames, b.cw, b.ch
        ));
    }
    let across = w / b.cw;
    let per = b.cw * b.ch;
    let mut cells = vec![0u8; b.frames * per];
    let mut colours = [0u16; 16];
    let mut used: Vec<u16> = vec![0];
    if let Picture::Indexed { palette, .. } = pic {
        for (i, c) in palette.iter().take(16).enumerate() {
            colours[i] = cut(c[0], c[1], c[2]);
        }
    }
    for y in 0..h {
        for x in 0..w {
            let at = y * w + x;
            let v = match pic {
                Picture::Indexed { index, .. } => {
                    let v = index[at];
                    if v >= 16 {
                        return Err(format!(
                            "pixel ({x}, {y}) uses palette entry {v}; a sprite has 16 colors (0 to 15)"
                        ));
                    }
                    v
                }
                Picture::Rgba(img) => {
                    let p = &img.pixels[at * 4..at * 4 + 4];
                    if p[3] != 0 && p[3] != 255 {
                        return Err(format!(
                            "pixel ({x}, {y}) is part see-through; each pixel must be fully \
                             see-through or not at all"
                        ));
                    }
                    if p[3] == 0 {
                        0
                    } else {
                        let c = cut(p[0], p[1], p[2]);
                        match used[1..].iter().position(|&u| u == c) {
                            Some(k) => (k + 1) as u8,
                            None if used.len() == 16 => {
                                return Err(
                                    "more than 15 colors; save it with fewer, or as palette colors"
                                        .into(),
                                )
                            }
                            None => {
                                colours[used.len()] = c;
                                used.push(c);
                                (used.len() - 1) as u8
                            }
                        }
                    }
                }
            };
            let frame = (y / b.ch) * across + x / b.cw;
            cells[frame * per + (y % b.ch) * b.cw + x % b.cw] = v;
        }
    }
    Ok((cells, colours))
}

// The table and what the mod's lines make of it.

/// a/0/4/8's rows as eidos counts them (by the member's size).
struct Table {
    pair: Pair,
    bytes: Vec<u8>,
    rows: usize,
}

impl Table {
    fn read(bridge: &Bridge) -> Result<Table, Error> {
        let bytes = bridge.member(Member {
            arc: OBJECT_CODES,
            index: 0,
        })?;
        let rows = bytes.len().saturating_sub(4) / ROW;
        Ok(Table {
            pair: bridge.pair(),
            bytes,
            rows,
        })
    }

    fn row(&self, r: usize) -> &[u8] {
        &self.bytes[4 + r * ROW..4 + (r + 1) * ROW]
    }

    fn code(&self, r: usize) -> u16 {
        rd16(self.row(r), 0).unwrap_or(0)
    }

    /// FLDMMDL_ObjCodeToTableIndex's three ranges.
    fn game_row(pair: Pair, code: u16) -> Option<usize> {
        if pair == Pair::Second {
            return match code {
                0..0x179 => Some(code as usize),
                0x1000..0x126C => Some(code as usize - 0x1000 + 0x179),
                0x2000..0x200B => Some(code as usize - 0x2000 + 0x179 + 0x26C),
                _ => None,
            };
        }
        match code {
            0..0xDF => Some(code as usize),
            0x1000..0x1236 => Some(code as usize - 0xF21),
            0x2000..0x200A => Some(code as usize - 0x1CEB),
            _ => None,
        }
    }

    /// A code's row: a game code's by its range, a mod's by the code its
    /// row holds (the last such row past the game's).
    fn row_of(&self, code: u16) -> Option<usize> {
        if let Some(r) = Self::game_row(self.pair, code) {
            return (r < self.rows && self.code(r) == code).then_some(r);
        }
        if !(FIRST_NEW_CODE..=LAST_NEW_CODE).contains(&code) {
            return None;
        }
        (game_rows(self.pair)..self.rows)
            .rev()
            .find(|&r| self.code(r) == code)
    }

    fn draws_sprite(&self, r: usize) -> bool {
        self.row(r)[2] == 1
    }

    fn member(&self, r: usize) -> u16 {
        rd16(self.row(r), 0x10).unwrap_or(0)
    }

    /// The game's own table, as the cartridge has it.
    fn base(bridge: &Bridge) -> Result<Table, Error> {
        let base = bridge.base_archive(OBJECT_CODES)?;
        let raw = base
            .raw(0)
            .map_err(|_| bad("the game has no character table"))?;
        let bytes = crate::lz::decompress_if_compressed(raw).to_vec();
        let rows = bytes.len().saturating_sub(4) / ROW;
        Ok(Table {
            pair: bridge.pair(),
            bytes,
            rows,
        })
    }

    fn set_member(&mut self, r: usize, member: u16) {
        let at = 4 + r * ROW + 0x10;
        self.bytes[at..at + 2].copy_from_slice(&member.to_le_bytes());
    }

    fn push(&mut self, row: &[u8]) {
        let end = 4 + self.rows * ROW;
        self.bytes.splice(end..end, row.iter().copied());
        self.rows += 1;
    }

    fn remove(&mut self, r: usize) {
        self.bytes.drain(4 + r * ROW..4 + (r + 1) * ROW);
        self.rows -= 1;
    }

    /// Writes the table to the mod, its first word the row count.
    fn write(&mut self, bridge: &Bridge) -> Result<(), Error> {
        self.bytes[0..4].copy_from_slice(&(self.rows as u32).to_le_bytes());
        crate::catalog::write_member(
            bridge,
            Member {
                arc: OBJECT_CODES,
                index: 0,
            },
            &self.bytes,
        )
    }
}

/// What one line makes: its sprite file, or why eidos leaves it out.
#[derive(Clone)]
struct Made {
    /// The code whose row and sprite it starts from.
    from: u16,
    result: Result<Arc<Vec<u8>>, String>,
}

/// The mod's lines as eidos applies them, by code.
fn applied(bridge: &Bridge) -> Result<Arc<HashMap<u16, Made>>, Error> {
    bridge.cached("overworld", || {
        let mut out = HashMap::new();
        let Some(project) = bridge.project() else {
            return Ok(out);
        };
        let table = Table::read(bridge)?;
        let mut added = 0usize;
        for l in lines(project) {
            let from = l.like.unwrap_or(l.code);
            let own = table.row_of(l.code);
            let result = (|| {
                if own.is_none() && !(FIRST_NEW_CODE..=LAST_NEW_CODE).contains(&l.code) {
                    return Err(format!(
                        "0x{:X} is neither a game code nor a new code 0x{FIRST_NEW_CODE:X} to 0x{LAST_NEW_CODE:X}",
                        l.code
                    ));
                }
                if own.is_none() && l.like.is_none() {
                    return Err("a new code needs `like <code>`, the code whose row and sprite it starts from".into());
                }
                let src = table
                    .row_of(from)
                    .ok_or_else(|| format!("there is no code 0x{from:X}"))?;
                if !table.draws_sprite(src) {
                    return Err(format!("code 0x{from:X} is not drawn as a flat sprite"));
                }
                // (eidos: rows + added + its 16 >= 2341)
                if own.is_none() && table.rows + added >= MOST_ROWS {
                    return Err(format!("the field holds {MOST_ROWS} codes at most"));
                }
                let bytes = std::fs::read(project.data.join(&l.png))
                    .map_err(|e| format!("{}: {e}", l.png))?;
                let pic = read_png(&bytes).map_err(|e| format!("{}: {e}", l.png))?;
                let tmpl = bridge
                    .member(Member {
                        arc: OBJECT_TEXTURES,
                        index: table.member(src) as usize,
                    })
                    .map_err(|_| format!("{}: no template", l.png))?;
                let b = btx(&tmpl).ok_or_else(|| {
                    format!(
                        "{}: the template's sprite file is not one this table can change",
                        l.png
                    )
                })?;
                let (cells, colours) =
                    png_frames(&pic, &b).map_err(|why| format!("{}: {why}", l.png))?;
                Ok(Arc::new(make_sprite(&tmpl, &b, &cells, &colours)))
            })();
            if result.is_ok() && own.is_none() {
                added += 1;
            }
            out.insert(l.code, Made { from, result });
        }
        Ok(out)
    })
}

/// The sprite file a code draws with in this mod, or None when it is not
/// drawn as a flat sprite.
pub fn sprite(bridge: &Bridge, code: u16) -> Result<Option<Arc<Vec<u8>>>, Error> {
    if let Some(Made { result: Ok(s), .. }) = applied(bridge)?.get(&code) {
        return Ok(Some(s.clone()));
    }
    let table = Table::read(bridge)?;
    let Some(r) = table.row_of(code).filter(|&r| table.draws_sprite(r)) else {
        return Ok(None);
    };
    let bytes = bridge.member(Member {
        arc: OBJECT_TEXTURES,
        index: table.member(r) as usize,
    })?;
    Ok(Some(Arc::new(bytes)))
}

/// One frame of a code's sprite as the field draws it.
pub fn frame(bridge: &Bridge, code: u16, index: usize) -> Result<Option<Rgba>, Error> {
    Ok(sprite(bridge, code)?.and_then(|file| file_frame(&file, index)))
}

/// A sprite file's frame count and frame size.
pub(crate) fn file_size(file: &[u8]) -> Option<(usize, usize, usize)> {
    btx(file).map(|b| (b.frames, b.cw, b.ch))
}

/// One frame of a sprite file as the field draws it.
pub(crate) fn file_frame(file: &[u8], index: usize) -> Option<Rgba> {
    let Some(b) = btx(file) else {
        // A file eidos cannot change: drawn as kenon reads any texture.
        let block = crate::g3d::find_tex0(file).into_iter().next();
        return block
            .and_then(crate::g3d::Tex0::parse)
            .and_then(|t| t.decode(index));
    };
    if index >= b.frames {
        return None;
    }
    let (cells, colours) = cells(file, &b);
    let per = b.cw * b.ch;
    let mut img = Rgba::new(b.cw, b.ch);
    for (i, &v) in cells[index * per..(index + 1) * per].iter().enumerate() {
        let [r, g, bl] = expand(colours[v as usize]);
        // (BILLBOARD_Draw: colour 0 is never drawn)
        let a = if v == 0 { 0 } else { 255 };
        img.pixels[i * 4..i * 4 + 4].copy_from_slice(&[r, g, bl, a]);
    }
    Some(img)
}

/// A picture made with `like`'s sprite file as its template, as eidos makes
/// it from a table's line; Err says why eidos leaves the line out.
pub(crate) fn made_like(bridge: &Bridge, like: u16, png: &[u8]) -> Result<Vec<u8>, String> {
    let table = Table::read(bridge).map_err(|e| e.to_string())?;
    let (_, file, b) = sprite_row(bridge, &table, like).map_err(|e| e.to_string())?;
    let pic = read_png(png).map_err(|e| e.to_string())?;
    let (cells, colours) = png_frames(&pic, &b)?;
    Ok(make_sprite(&file, &b, &cells, &colours))
}

/// A PNG as a sheet eidos takes, with the first of `likes` whose frames the
/// picture holds. Its colours are made to fit (`fitted`).
pub(crate) fn fit_sheet(
    bridge: &Bridge,
    likes: &[u16],
    png: &[u8],
) -> Result<(u16, Vec<u8>), Error> {
    let table = Table::read(bridge)?;
    let (w, h) = read_png(png)?.size();
    for &like in likes {
        let (_, _, b) = sprite_row(bridge, &table, like)?;
        if (w, h) == (b.frames * b.cw, b.ch) {
            let (cells, colours) = fitted(&b, png)?;
            return Ok((like, sheet_png(&b, &cells, &colours)));
        }
    }
    Err(bad(format!(
        "The picture is {w}x{h}. A walking sprite is 192x32 (6 frames), 256x32 (8 frames) or \
         384x64 (6 large frames)."
    )))
}

/// A sheet as a 4-bit palette PNG: the frames left to right, colour 0
/// see-through as the game draws it (eidos EIDOS_OW_EXPORT's layout).
fn sheet_png(b: &Btx, cells: &[u8], colours: &[u16; 16]) -> Vec<u8> {
    let (w, h) = (b.frames * b.cw, b.ch);
    let per = b.cw * b.ch;
    let mut data = Vec::with_capacity(w.div_ceil(2) * h);
    for y in 0..h {
        let mut row = vec![0u8; w.div_ceil(2)];
        for x in 0..w {
            let (f, fx) = (x / b.cw, x % b.cw);
            let v = cells[f * per + y * b.cw + fx];
            row[x / 2] |= if x % 2 == 0 { v << 4 } else { v };
        }
        data.extend_from_slice(&row);
    }
    let palette: Vec<u8> = colours.iter().flat_map(|&c| expand(c)).collect();
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, w as u32, h as u32);
        enc.set_color(png::ColorType::Indexed);
        enc.set_depth(png::BitDepth::Four);
        enc.set_palette(palette);
        enc.set_trns(vec![0u8]);
        let mut writer = enc.write_header().expect("PNG header");
        writer.write_image_data(&data).expect("PNG data");
    }
    out
}

/// A code's sprite as a sheet to draw over: a 4-bit palette PNG.
pub fn sheet(bridge: &Bridge, code: u16) -> Result<Vec<u8>, Error> {
    let file = sprite(bridge, code)?
        .ok_or_else(|| bad(format!("character 0x{code:04X} is not a flat sprite")))?;
    file_sheet(&file)
}

/// A sprite file as a sheet.
pub(crate) fn file_sheet(file: &[u8]) -> Result<Vec<u8>, Error> {
    let b = btx(file).ok_or_else(|| bad("this sprite file cannot be changed"))?;
    let (cells, colours) = cells(file, &b);
    Ok(sheet_png(&b, &cells, &colours))
}

// What the screen lists.

/// A character the field can place.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Character {
    pub code: u16,
    /// The name kenon knows it by: the mod's, else the game's look name.
    pub name: Option<String>,
    /// "game", or "new": a row the mod added, or an overworld.txt line.
    pub kind: &'static str,
    /// Drawn as a flat sprite: its picture can change.
    pub sprite: bool,
    /// The game picks its look from a script variable.
    pub variable: bool,
    pub frames: usize,
    pub width: usize,
    pub height: usize,
    /// The code it starts from (a new code's `like`).
    pub like: Option<u16>,
    /// The mod gives it a picture.
    pub replaced: bool,
    /// Why eidos leaves the mod's line out.
    pub problem: Option<String>,
}

/// Codes 162 to 177 are looks the game reads from a script variable
/// (FLDMMDL_GetEventWorkObjCode).
pub fn is_variable(code: u16) -> bool {
    (162..=177).contains(&code)
}

/// Every character, the game's first, then the mod's.
pub fn list(bridge: &Bridge) -> Result<Vec<Character>, Error> {
    let table = Table::read(bridge)?;
    let base = Table::base(bridge)?;
    let made = applied(bridge)?;
    let lines: HashMap<u16, Line> = bridge
        .project()
        .map(|p| lines(p).into_iter().map(|l| (l.code, l)).collect())
        .unwrap_or_default();
    let names = crate::scriptnames::look_names(bridge);
    let name = |code: u16| names.get(&code.into()).cloned();
    let own_file = |m: u16| {
        bridge
            .project()
            .is_some_and(|p| p.member(OBJECT_TEXTURES, m as usize).is_some())
    };
    let size = |code: u16| {
        sprite(bridge, code)
            .ok()
            .flatten()
            .and_then(|f| btx(&f).map(|b| (b.frames, b.cw, b.ch)))
            .unwrap_or((0, 0, 0))
    };
    let mut out = Vec::new();
    let mut listed: HashSet<u16> = HashSet::new();
    for r in 0..table.rows {
        let code = table.code(r);
        if table.row_of(code) != Some(r) || !listed.insert(code) {
            continue;
        }
        let line = lines.get(&code);
        let m = made.get(&code);
        let (frames, width, height) = size(code);
        let drawn_from = m
            .filter(|m| m.result.is_ok())
            .and_then(|m| table.row_of(m.from))
            .unwrap_or(r);
        let game = r < game_rows(bridge.pair());
        let own = table.draws_sprite(r)
            && (own_file(table.member(r))
                || (game && r < base.rows && base.member(r) != table.member(r)));
        out.push(Character {
            code,
            name: name(code),
            kind: if game { "game" } else { "new" },
            sprite: table.draws_sprite(drawn_from) && !is_variable(code),
            variable: is_variable(code),
            frames,
            width,
            height,
            like: line.and_then(|l| l.like),
            replaced: own || m.is_some_and(|m| m.result.is_ok()),
            problem: m.and_then(|m| m.result.clone().err()),
        });
    }
    for (code, l) in lines.iter().filter(|(c, _)| !listed.contains(c)) {
        let m = made.get(code);
        let (frames, width, height) = size(*code);
        out.push(Character {
            code: *code,
            name: name(*code),
            kind: "new",
            sprite: true,
            variable: false,
            frames,
            width,
            height,
            like: l.like,
            replaced: m.is_some_and(|m| m.result.is_ok()),
            problem: m.and_then(|m| m.result.clone().err()),
        });
    }
    let game = out.iter().filter(|c| c.kind == "game").count();
    out[game..].sort_by_key(|c| c.code);
    Ok(out)
}

/// The names the mod's overworld.txt gives its characters.
pub fn names(project: &Project) -> Vec<(u16, String)> {
    lines(project)
        .into_iter()
        .filter(|l| !l.name.is_empty())
        .map(|l| (l.code, l.name))
        .collect()
}

// Changes: the game's own data, a/0/4/8's rows and a/0/4/9's sprite files.

fn project_of(bridge: &Bridge) -> Result<&Arc<Project>, Error> {
    bridge.project().ok_or_else(|| bad("open a project first"))
}

const VARIABLE: &str = "the game picks this character's look from a script variable";

/// A PNG's frames and colours for a sprite file: as they are when the PNG
/// fits eidos's rules, else with its see-through and colours made to fit.
/// A pixel at least half opaque is drawn, and past 15 colours (colour 0 is
/// never drawn) the colours are merged by median cut, as kenon does for
/// every picture it brings into the game.
fn fitted(b: &Btx, png: &[u8]) -> Result<(Vec<u8>, [u16; 16]), Error> {
    let pic = read_png(png)?;
    let picture = match pic {
        Picture::Indexed { .. } => pic,
        Picture::Rgba(mut img) => {
            for px in img.pixels.as_chunks_mut::<4>().0 {
                px[3] = if px[3] >= 128 { 255 } else { 0 };
            }
            let cap = 15;
            let mut counts: BTreeMap<u16, u32> = BTreeMap::new();
            for px in img.pixels.as_chunks::<4>().0.iter().filter(|p| p[3] == 255) {
                *counts.entry(cut(px[0], px[1], px[2])).or_default() += 1;
            }
            if counts.len() > cap {
                let palette = crate::characters::palette_of(counts.into_iter().collect(), cap);
                for px in img.pixels.as_chunks_mut::<4>().0.iter_mut() {
                    if px[3] == 255 {
                        let k = crate::characters::nearest(&palette, cut(px[0], px[1], px[2]));
                        let [r, g, bl] = expand(palette[k as usize - 1]);
                        px[..3].copy_from_slice(&[r, g, bl]);
                    }
                }
            }
            Picture::Rgba(img)
        }
    };
    png_frames(&picture, b).map_err(bad)
}

/// A code's row that draws a flat sprite, with its sprite file.
fn sprite_row(bridge: &Bridge, table: &Table, code: u16) -> Result<(usize, Vec<u8>, Btx), Error> {
    if is_variable(code) {
        return Err(bad(VARIABLE));
    }
    let r = table
        .row_of(code)
        .ok_or_else(|| bad(format!("there is no character 0x{code:04X}")))?;
    if !table.draws_sprite(r) {
        return Err(bad(format!(
            "character 0x{code:04X} is drawn as a 3D model, not a flat sprite"
        )));
    }
    let file = bridge.member(Member {
        arc: OBJECT_TEXTURES,
        index: table.member(r) as usize,
    })?;
    let b = btx(&file).ok_or_else(|| bad("this character's sprite file cannot be changed"))?;
    Ok((r, file, b))
}

/// The first a/0/4/9 member past the game's that the mod does not use.
fn next_sprite_member(bridge: &Bridge) -> Result<u16, Error> {
    let mut index = bridge.base_archive(OBJECT_TEXTURES)?.len();
    while bridge
        .project()
        .is_some_and(|p| p.member(OBJECT_TEXTURES, index).is_some())
    {
        index += 1;
    }
    u16::try_from(index).map_err(|_| bad("the sprite archive is full"))
}

fn write_sprite(bridge: &Bridge, index: u16, bytes: &[u8]) -> Result<(), Error> {
    crate::catalog::write_member(
        bridge,
        Member {
            arc: OBJECT_TEXTURES,
            index: index as usize,
        },
        bytes,
    )
}

/// Drops a sprite file the mod added when no row uses it any more; the
/// mod's later files move down one, so the archive has no gap.
fn free_sprite(bridge: &Bridge, table: &mut Table, index: u16) -> Result<(), Error> {
    let project = project_of(bridge)?;
    let first = bridge.base_archive(OBJECT_TEXTURES)?.len();
    if (index as usize) < first || (0..table.rows).any(|r| table.member(r) == index) {
        return Ok(());
    }
    let mut at = index as usize;
    while let Some(next) = project.member(OBJECT_TEXTURES, at + 1) {
        project
            .write_member(OBJECT_TEXTURES, at, &next)
            .map_err(io)?;
        for r in 0..table.rows {
            if table.member(r) as usize == at + 1 {
                table.set_member(r, at as u16);
            }
        }
        at += 1;
    }
    project.revert_member(OBJECT_TEXTURES, at).map_err(io)?;
    table.write(bridge)?;
    bridge.invalidate();
    Ok(())
}

/// A free code for a new character.
fn free_code(table: &Table, lines: &[Line]) -> Result<u16, Error> {
    let new_lines = lines
        .iter()
        .filter(|l| table.row_of(l.code).is_none())
        .count();
    if table.rows + new_lines >= MOST_ROWS {
        return Err(bad(format!(
            "the field reaches {MOST_ROWS} characters, and the mod has them all"
        )));
    }
    let used: HashSet<u16> = (0..table.rows)
        .map(|r| table.code(r))
        .chain(lines.iter().map(|l| l.code))
        .collect();
    (FIRST_NEW_CODE..=LAST_NEW_CODE)
        .find(|c| !used.contains(c))
        .ok_or_else(|| bad("no character code is free"))
}

/// Appends a row for `code` copied from `like`'s, with a sprite file of
/// its own from the PNG.
fn add_row(bridge: &Bridge, code: u16, like: u16, png: &[u8]) -> Result<(), Error> {
    let mut table = Table::read(bridge)?;
    let (src, file, b) = sprite_row(bridge, &table, like)?;
    let (cells, colours) = fitted(&b, png)?;
    let index = next_sprite_member(bridge)?;
    write_sprite(bridge, index, &make_sprite(&file, &b, &cells, &colours))?;
    let mut row = table.row(src).to_vec();
    row[0..2].copy_from_slice(&code.to_le_bytes());
    table.push(&row);
    table.set_member(table.rows - 1, index);
    table.write(bridge)
}

/// Gives a character a new picture (a PNG of its frames): written into its
/// sprite file, or into a file of its own when other characters share it.
pub fn set_sprite(bridge: &Bridge, code: u16, png: &[u8]) -> Result<(), Error> {
    let project = project_of(bridge)?;
    let mut table = Table::read(bridge)?;
    if table.row_of(code).is_none() {
        // A new code from an overworld.txt line becomes a row of its own.
        let line = lines(project).into_iter().find(|l| l.code == code);
        let like = line
            .and_then(|l| l.like)
            .ok_or_else(|| bad(format!("there is no character 0x{code:04X}")))?;
        add_row(bridge, code, like, png)?;
        return drop_line(bridge, project, code);
    }
    let (r, file, b) = sprite_row(bridge, &table, code)?;
    let (cells, colours) = fitted(&b, png)?;
    let bytes = make_sprite(&file, &b, &cells, &colours);
    let member = table.member(r);
    if (0..table.rows).any(|o| o != r && table.member(o) == member) {
        let index = next_sprite_member(bridge)?;
        write_sprite(bridge, index, &bytes)?;
        table.set_member(r, index);
        table.write(bridge)?;
    } else {
        write_sprite(bridge, member, &bytes)?;
    }
    // A line for the code would draw over the file in eidos.
    drop_line(bridge, project, code)
}

/// Adds a character that starts from `like`'s row (size, shadow, walk) and
/// sprite, with its own picture. Returns its code.
pub fn add(bridge: &Bridge, like: u16, png: &[u8], name: &str) -> Result<u16, Error> {
    let project = project_of(bridge)?;
    let all = lines(project);
    let table = Table::read(bridge)?;
    // A code that is only an overworld.txt line starts from its own `like`.
    let like = match all.iter().find(|l| l.code == like) {
        Some(l) if table.row_of(like).is_none() => l
            .like
            .ok_or_else(|| bad(format!("character 0x{like:04X} has no row to copy")))?,
        _ => like,
    };
    let code = free_code(&table, &all)?;
    add_row(bridge, code, like, png)?;
    if !name.trim().is_empty() {
        crate::scriptnames::set_look_name(bridge, code, name)?;
    }
    bridge.invalidate();
    Ok(code)
}

/// Gives a game character its own sprite back.
pub fn restore(bridge: &Bridge, code: u16) -> Result<(), Error> {
    let project = project_of(bridge)?;
    let mut table = Table::read(bridge)?;
    let base = Table::base(bridge)?;
    let r = table
        .row_of(code)
        .filter(|&r| r < game_rows(bridge.pair()) && r < base.rows)
        .ok_or_else(|| bad("a new character is removed, not restored"))?;
    let (now, was) = (table.member(r), base.member(r));
    if now != was {
        table.set_member(r, was);
        table.write(bridge)?;
        free_sprite(bridge, &mut table, now)?;
    } else if !(0..table.rows).any(|o| o != r && table.member(o) == now) {
        crate::catalog::revert(
            bridge,
            Member {
                arc: OBJECT_TEXTURES,
                index: now as usize,
            },
        )?;
    }
    drop_line(bridge, project, code)
}

/// Removes a character the mod added. Refused while a map still places it.
pub fn remove(bridge: &Bridge, code: u16) -> Result<(), Error> {
    let project = project_of(bridge)?;
    let mut table = Table::read(bridge)?;
    let r = table.row_of(code);
    if r.is_some_and(|r| r < game_rows(bridge.pair())) {
        return Err(bad("a game character is restored, not removed"));
    }
    let places = crate::zonemap::zones_placing(bridge, code)?;
    if !places.is_empty() {
        return Err(bad(format!("still placed in: {}", places.join(", "))));
    }
    if let Some(r) = r {
        let member = table.member(r);
        table.remove(r);
        table.write(bridge)?;
        free_sprite(bridge, &mut table, member)?;
    }
    crate::scriptnames::set_look_name(bridge, code, "")?;
    drop_line(bridge, project, code)
}

fn drop_line(bridge: &Bridge, project: &Project, code: u16) -> Result<(), Error> {
    let mut all = lines(project);
    if let Some(i) = all.iter().position(|l| l.code == code) {
        let old = all.remove(i);
        drop_picture(project, &all, &old.png)?;
        write(project, &all)?;
    }
    bridge.invalidate();
    Ok(())
}

/// Removes a picture in the mod's sprite folder when no line uses it any more.
fn drop_picture(project: &Project, lines: &[Line], png: &str) -> Result<(), Error> {
    if png.starts_with(&format!("{SPRITES}/")) && !lines.iter().any(|l| l.png == png) {
        let path = project.data.join(png);
        if path.is_file() {
            std::fs::remove_file(path).map_err(io)?;
        }
    }
    Ok(())
}

/// Names a character for the mod (the script editor and the maps use the
/// name too). An empty name gives the game's back.
pub fn rename(bridge: &Bridge, code: u16, name: &str) -> Result<(), Error> {
    crate::scriptnames::set_look_name(bridge, code, name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_read_as_eidos_reads_them() {
        let ok = |t: &str| parse_line(t).unwrap().unwrap();
        let l = ok("0x3100 = sprites/guard.png like 0x0D   # Guard");
        assert_eq!(
            (l.code, l.png.as_str(), l.like, l.name.as_str()),
            (0x3100, "sprites/guard.png", Some(0x0D), "Guard")
        );
        assert_eq!(ok("0x1001=a.png").code, 0x1001);
        assert_eq!(ok("017 = a.png").code, 15, "a leading 0 is octal");
        assert_eq!(ok("5 = a.png like 0").like, None, "like 0 is no like");
        assert!(parse_line("  # only a comment").is_none());
        assert!(parse_line("").is_none());
        for wrong in [
            "0x3100 sprites/a.png",
            "0x3100 = a.png likes 0x0D",
            "0x3100 = a.png like",
            "0x31G0 = a.png",
            "0x3100 = ../a.png",
            "0x3100 = /a.png",
            "0x3100 = C:a.png",
            "0x3100 = a.png like zz",
        ] {
            assert!(parse_line(wrong).unwrap().is_err(), "{wrong}");
        }
    }

    #[test]
    fn game_codes_find_their_rows() {
        assert_eq!(Table::game_row(Pair::First, 0xDE), Some(0xDE));
        assert_eq!(Table::game_row(Pair::First, 0xDF), None);
        assert_eq!(Table::game_row(Pair::First, 0x1000), Some(0xDF));
        assert_eq!(Table::game_row(Pair::First, 0x1235), Some(0x314));
        assert_eq!(Table::game_row(Pair::First, 0x2009), Some(798));
        assert_eq!(Table::game_row(Pair::First, 0x3000), None);
        assert_eq!(Table::game_row(Pair::Second, 0x1000), Some(0x179));
        assert_eq!(Table::game_row(Pair::Second, 0x200A), Some(1007));
    }
}
