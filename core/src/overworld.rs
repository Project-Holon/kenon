//! Overworld sprites from PNG files: eidos `eidos/tables/overworld.txt`
//! (0.2.14; eidos docs/game-tables.md and sdk/ow_sprites.c).
//!
//! ```text
//! <code> = <picture.png> [like <code>]    # <name>
//! ```
//!
//! A line gives an object code a sprite from a PNG in the mod. A game code
//! keeps its a/0/4/8 row (size, shadow, footprints, walk) and draws the new
//! frames. A new code from 0x3000 to 0x3EFF copies the row of its `like`
//! code and starts from that code's sprite. At the run's start eidos builds
//! each sprite from its template's a/0/4/9 file, the PNG's frames and its 16
//! colours, and leaves out a line that does not fit, with a message. This
//! module reads the lines by the same rules, so the editor draws what the
//! game draws. It writes them with the pictures as 4-bit palette PNGs in
//! `eidos/sprites/<code>.png`: one row of frames, colour 0 see-through,
//! the layout of eidos's EIDOS_OW_EXPORT. The text after `#` is the
//! character's name in kenon, and eidos skips it.
//!
//! kenon adds characters as lines, not as rows appended to a/0/4/8
//! (crate::characters). A mod's a/0/4/8 replaces the whole table, so two
//! mods that both append rows keep only the last one's, while lines merge
//! code by code. Rows a mod already has are listed and keep their codes.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use serde::Serialize;

use crate::bridge::{Bridge, Error, Member};
use crate::characters::{FIRST_NEW_CODE, LAST_NEW_CODE, MOST_ROWS};
use crate::image::Rgba;
use crate::project::Project;

pub const FILE: &str = "eidos/tables/overworld.txt";
const SPRITES: &str = "eidos/sprites";
const OBJECT_CODES: u16 = 48;
const OBJECT_TEXTURES: u16 = 49;
const ROW: usize = 28;
/// The game's own rows; a mod's added rows come after them.
const GAME_ROWS: usize = 799;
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
fn c_number(s: &str) -> Option<u32> {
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
    let Ok(text) = std::fs::read_to_string(project.root.join(FILE)) else {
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
    let Ok(text) = std::fs::read_to_string(project.root.join(FILE)) else {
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
    let path = project.root.join(FILE);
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

/// Where kenon keeps a code's picture.
fn sprite_path(code: u16) -> String {
    format!("{SPRITES}/{code:04x}.png")
}

// The sprite file (eidos sdk/ow_sprites.c `btx_parse`).

/// A sprite file: a BTX0 whose TEX0 holds 4-bit textures of one size.
struct Btx {
    frames: usize,
    cw: usize,
    ch: usize,
    /// Colour 0 is not drawn.
    see_through: bool,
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
        see_through: true,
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
        b.see_through &= (p >> 29) & 1 == 1;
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
/// see-through or fully drawn and at most 15 colours (16 when the template
/// draws colour 0), numbered as they appear.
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
    let mut used: Vec<u16> = if b.see_through { vec![0] } else { Vec::new() };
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
                            "pixel ({x}, {y}) uses palette entry {v}; a sprite has 16 colours (0 to 15)"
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
                        if !b.see_through {
                            return Err(format!(
                                "pixel ({x}, {y}) is see-through; the template draws every colour"
                            ));
                        }
                        0
                    } else {
                        let c = cut(p[0], p[1], p[2]);
                        let first = b.see_through as usize;
                        match used[first..].iter().position(|&u| u == c) {
                            Some(k) => (k + first) as u8,
                            None if used.len() == 16 => {
                                return Err(format!(
                                "more than {} colours; save it with fewer, or as palette colours",
                                if b.see_through { 15 } else { 16 }
                            ))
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
        Ok(Table { bytes, rows })
    }

    fn row(&self, r: usize) -> &[u8] {
        &self.bytes[4 + r * ROW..4 + (r + 1) * ROW]
    }

    fn code(&self, r: usize) -> u16 {
        rd16(self.row(r), 0).unwrap_or(0)
    }

    /// FLDMMDL_ObjCodeToTableIndex's three ranges.
    fn game_row(code: u16) -> Option<usize> {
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
        if let Some(r) = Self::game_row(code) {
            return (r < self.rows && self.code(r) == code).then_some(r);
        }
        if !(FIRST_NEW_CODE..=LAST_NEW_CODE).contains(&code) {
            return None;
        }
        (GAME_ROWS..self.rows).rev().find(|&r| self.code(r) == code)
    }

    fn draws_sprite(&self, r: usize) -> bool {
        self.row(r)[2] == 1
    }

    fn member(&self, r: usize) -> u16 {
        rd16(self.row(r), 0x10).unwrap_or(0)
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
                let bytes = std::fs::read(project.root.join(&l.png))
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
    let Some(file) = sprite(bridge, code)? else {
        return Ok(None);
    };
    let Some(b) = btx(&file) else {
        // A file eidos cannot change: drawn as kenon reads any texture.
        let block = crate::g3d::find_tex0(&file).into_iter().next();
        return Ok(block
            .and_then(crate::g3d::Tex0::parse)
            .and_then(|t| t.decode(index)));
    };
    if index >= b.frames {
        return Ok(None);
    }
    let (cells, colours) = cells(&file, &b);
    let per = b.cw * b.ch;
    let mut img = Rgba::new(b.cw, b.ch);
    for (i, &v) in cells[index * per..(index + 1) * per].iter().enumerate() {
        let [r, g, bl] = expand(colours[v as usize]);
        let a = if v == 0 && b.see_through { 0 } else { 255 };
        img.pixels[i * 4..i * 4 + 4].copy_from_slice(&[r, g, bl, a]);
    }
    Ok(Some(img))
}

/// A sheet as a 4-bit palette PNG: the frames left to right, colour 0
/// see-through when the sprite says so (eidos EIDOS_OW_EXPORT's layout).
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
        if b.see_through {
            enc.set_trns(vec![0u8]);
        }
        let mut writer = enc.write_header().expect("PNG header");
        writer.write_image_data(&data).expect("PNG data");
    }
    out
}

/// A code's sprite as a sheet to draw over: a 4-bit palette PNG.
pub fn sheet(bridge: &Bridge, code: u16) -> Result<Vec<u8>, Error> {
    let file = sprite(bridge, code)?
        .ok_or_else(|| bad(format!("character 0x{code:04X} is not a flat sprite")))?;
    let b = btx(&file).ok_or_else(|| bad("this sprite file cannot be changed"))?;
    let (cells, colours) = cells(&file, &b);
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
    /// "game", "row" (a row the mod appended to a/0/4/8) or "new" (a line).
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

/// Every character, the game's first, then the mod's rows and new codes.
pub fn list(bridge: &Bridge) -> Result<Vec<Character>, Error> {
    let table = Table::read(bridge)?;
    let made = applied(bridge)?;
    let lines: HashMap<u16, Line> = bridge
        .project()
        .map(|p| lines(p).into_iter().map(|l| (l.code, l)).collect())
        .unwrap_or_default();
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
        out.push(Character {
            code,
            name: line
                .map(|l| l.name.clone())
                .filter(|n| !n.is_empty())
                .or_else(|| crate::scriptnames::look_name(code).map(str::to_string)),
            kind: if r < GAME_ROWS { "game" } else { "row" },
            sprite: table.draws_sprite(drawn_from) && !is_variable(code),
            variable: is_variable(code),
            frames,
            width,
            height,
            like: line.and_then(|l| l.like),
            replaced: m.is_some_and(|m| m.result.is_ok()),
            problem: m.and_then(|m| m.result.clone().err()),
        });
    }
    for (code, l) in lines.iter().filter(|(c, _)| !listed.contains(c)) {
        let m = made.get(code);
        let (frames, width, height) = size(*code);
        out.push(Character {
            code: *code,
            name: Some(l.name.clone()).filter(|n| !n.is_empty()),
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
    out[listed.len()..].sort_by_key(|c| c.code);
    Ok(out)
}

/// The names the mod gives its characters.
pub fn names(project: &Project) -> Vec<(u16, String)> {
    lines(project)
        .into_iter()
        .filter(|l| !l.name.is_empty())
        .map(|l| (l.code, l.name))
        .collect()
}

// Changes.

fn project_of(bridge: &Bridge) -> Result<&Arc<Project>, Error> {
    bridge.project().ok_or_else(|| bad("open a project first"))
}

/// A PNG made into a sheet for a template: as it is when it fits eidos's
/// rules, else with its see-through and colours made to fit. A pixel at
/// least half opaque is drawn, and past 15 colours (16 when the template
/// draws colour 0) the colours are merged by median cut, as kenon does for
/// every picture it brings into the game.
fn fitted(b: &Btx, png: &[u8]) -> Result<Vec<u8>, Error> {
    let pic = read_png(png)?;
    let picture = match pic {
        Picture::Indexed { .. } => pic,
        Picture::Rgba(mut img) => {
            for px in img.pixels.as_chunks_mut::<4>().0 {
                px[3] = if px[3] >= 128 { 255 } else { 0 };
            }
            if !b.see_through && img.pixels.as_chunks::<4>().0.iter().any(|p| p[3] == 0) {
                return Err(bad(
                    "this character draws every colour, so the picture cannot have see-through pixels",
                ));
            }
            let cap = if b.see_through { 15 } else { 16 };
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
    let (cells, colours) = png_frames(&picture, b).map_err(bad)?;
    Ok(sheet_png(b, &cells, &colours))
}

/// The template sprite a code starts from: (its code, its file).
fn template(bridge: &Bridge, from: u16) -> Result<Btx, Error> {
    let table = Table::read(bridge)?;
    let r = table
        .row_of(from)
        .ok_or_else(|| bad(format!("there is no character 0x{from:04X}")))?;
    if !table.draws_sprite(r) {
        return Err(bad(format!(
            "character 0x{from:04X} is drawn as a 3D model, not a flat sprite"
        )));
    }
    let file = bridge.member(Member {
        arc: OBJECT_TEXTURES,
        index: table.member(r) as usize,
    })?;
    btx(&file).ok_or_else(|| bad("this character's sprite file cannot be changed"))
}

/// Removes a picture kenon wrote when no line uses it any more.
fn drop_picture(project: &Project, lines: &[Line], png: &str) -> Result<(), Error> {
    if png.starts_with(&format!("{SPRITES}/")) && !lines.iter().any(|l| l.png == png) {
        let path = project.root.join(png);
        if path.is_file() {
            std::fs::remove_file(path).map_err(io)?;
        }
    }
    Ok(())
}

fn save_picture(project: &Project, code: u16, sheet: &[u8]) -> Result<String, Error> {
    let png = sprite_path(code);
    let path = project.root.join(&png);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(io)?;
    }
    eidos_mod::manifest::write_atomic(&path, sheet).map_err(io)?;
    Ok(png)
}

/// Gives a character a new picture (a PNG with its frames).
pub fn set_sprite(bridge: &Bridge, code: u16, png: &[u8]) -> Result<(), Error> {
    let project = project_of(bridge)?;
    if is_variable(code) {
        return Err(bad(
            "the game picks this character's look from a script variable",
        ));
    }
    let mut all = lines(project);
    let at = all.iter().position(|l| l.code == code);
    let like = at.and_then(|i| all[i].like);
    if at.is_none() && Table::read(bridge)?.row_of(code).is_none() {
        return Err(bad(format!("there is no character 0x{code:04X}")));
    }
    let b = template(bridge, like.unwrap_or(code))?;
    let sheet = fitted(&b, png)?;
    let path = save_picture(project, code, &sheet)?;
    match at {
        Some(i) => {
            let old = std::mem::replace(&mut all[i].png, path);
            drop_picture(project, &all, &old)?;
        }
        None => all.push(Line {
            code,
            png: path,
            like: None,
            name: String::new(),
        }),
    }
    write(project, &all)?;
    bridge.invalidate();
    Ok(())
}

/// Adds a character that starts from `like`'s row and sprite, with its own
/// picture. Returns its code.
pub fn add(bridge: &Bridge, like: u16, png: &[u8], name: &str) -> Result<u16, Error> {
    let project = project_of(bridge)?;
    let mut all = lines(project);
    let table = Table::read(bridge)?;
    // A new code's row comes from the table, so a copy of one starts
    // from what it starts from.
    let like = match all.iter().find(|l| l.code == like) {
        Some(l) if table.row_of(like).is_none() => l
            .like
            .ok_or_else(|| bad(format!("character 0x{like:04X} has no row to copy")))?,
        _ => like,
    };
    if is_variable(like) {
        return Err(bad(
            "the game picks this character's look from a script variable",
        ));
    }
    let b = template(bridge, like)?;
    let new_lines = all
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
        .chain(all.iter().map(|l| l.code))
        .collect();
    let code = (FIRST_NEW_CODE..=LAST_NEW_CODE)
        .find(|c| !used.contains(c))
        .ok_or_else(|| bad("no character code is free"))?;
    let sheet = fitted(&b, png)?;
    let path = save_picture(project, code, &sheet)?;
    all.push(Line {
        code,
        png: path,
        like: Some(like),
        name: name.trim().to_string(),
    });
    write(project, &all)?;
    bridge.invalidate();
    Ok(code)
}

/// Gives a game character (or a row the mod appended) its own picture
/// back: drops its line.
pub fn restore(bridge: &Bridge, code: u16) -> Result<(), Error> {
    let project = project_of(bridge)?;
    if Table::read(bridge)?.row_of(code).is_none() {
        return Err(bad("a new character is removed, not restored"));
    }
    drop_line(bridge, project, code)
}

/// Removes a character the mod added with a line. Refused while a map
/// still places it.
pub fn remove(bridge: &Bridge, code: u16) -> Result<(), Error> {
    let project = project_of(bridge)?;
    if Table::read(bridge)?.row_of(code).is_some() {
        return Err(bad("only a new character can be removed"));
    }
    let places = crate::zonemap::zones_placing(bridge, code)?;
    if !places.is_empty() {
        return Err(bad(format!("still placed in: {}", places.join(", "))));
    }
    drop_line(bridge, project, code)
}

fn drop_line(bridge: &Bridge, project: &Project, code: u16) -> Result<(), Error> {
    let mut all = lines(project);
    let Some(i) = all.iter().position(|l| l.code == code) else {
        return Ok(());
    };
    let old = all.remove(i);
    drop_picture(project, &all, &old.png)?;
    write(project, &all)?;
    bridge.invalidate();
    Ok(())
}

/// Names a character the mod has a line for.
pub fn rename(bridge: &Bridge, code: u16, name: &str) -> Result<(), Error> {
    let project = project_of(bridge)?;
    let mut all = lines(project);
    let line = all
        .iter_mut()
        .find(|l| l.code == code)
        .ok_or_else(|| bad("only a character with the mod's own picture has a name here"))?;
    line.name = name.trim().to_string();
    write(project, &all)?;
    bridge.invalidate();
    Ok(())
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
        assert_eq!(Table::game_row(0xDE), Some(0xDE));
        assert_eq!(Table::game_row(0xDF), None);
        assert_eq!(Table::game_row(0x1000), Some(0xDF));
        assert_eq!(Table::game_row(0x1235), Some(0x314));
        assert_eq!(Table::game_row(0x2009), Some(798));
        assert_eq!(Table::game_row(0x3000), None);
    }
}
