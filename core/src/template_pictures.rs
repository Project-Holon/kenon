//! The pictures of a template's Pokemon, laid into the slot the mod gave
//! it: the moving battle sprites in both colourings, the party icon and the
//! walking sprites. A template says where its pictures are; kenon gets only
//! those of the entries that are added.

use crate::bridge::{encode_png, Bridge, Error, Member};
use crate::catalog::{self, Layout};
use crate::flipbook::{self, Frame, Side};
use crate::followers;
use crate::image::Rgba;
use crate::import::{decode_png, import_picture, PaletteMode};
use crate::species_add;

/// One Pokemon's (or form's) pictures, as files.
#[derive(Debug, Clone, Default)]
pub struct Pictures {
    /// GIF, or one PNG.
    pub front: Option<Vec<u8>>,
    pub back: Option<Vec<u8>>,
    pub front_shiny: Option<Vec<u8>>,
    pub back_shiny: Option<Vec<u8>>,
    /// Two frames, one above the other.
    pub icon: Option<Vec<u8>>,
    /// A sheet the walking sprites page takes.
    pub walk: Option<Vec<u8>>,
    pub walk_shiny: Option<Vec<u8>>,
}

/// An entry's cry (crate::sound_add::add_cries).
pub const CRY: &str = "cry.wav";
/// A Pokemon's footprint, for those that have one.
pub const FOOTPRINT: &str = "footprint.png";

/// The files of [`Pictures`], in its order.
pub const FILES: [&str; 7] = [
    "front.gif",
    "back.gif",
    "front-shiny.gif",
    "back-shiny.gif",
    "icon.png",
    "walk.png",
    "walk-shiny.png",
];

impl Pictures {
    /// From the files `get` finds, by name.
    pub fn read(mut get: impl FnMut(&str) -> Option<Vec<u8>>) -> Self {
        let [front, back, front_shiny, back_shiny, icon, walk, walk_shiny] = FILES.map(&mut get);
        Pictures {
            front,
            back,
            front_shiny,
            back_shiny,
            icon,
            walk,
            walk_shiny,
        }
    }
}

const ICONS: u16 = 7;
/// Icons of species n start here; the three files before are theirs all.
const FIRST_ICON: usize = 7;

/// A side of battle sprites from its two GIFs. The shiny one is played at
/// the normal one's times: the two are drawn at the same size.
fn side(normal: &[u8], shiny: Option<&Vec<u8>>) -> Result<Side, Error> {
    let read = |b: &[u8]| -> Result<Vec<Frame>, Error> {
        if b.starts_with(b"GIF8") {
            flipbook::decode_gif(b)
        } else {
            Ok(vec![Frame {
                picture: decode_png(b)?,
                shiny: None,
                ticks: flipbook::DEFAULT_TICKS,
                own: false,
            }])
        }
    };
    let mut frames = read(normal)?;
    if let Some(other) = shiny.map(|s| read(s)).transpose()? {
        let size = |f: &[Frame]| (f[0].picture.width, f[0].picture.height);
        if size(&other) != size(&frames) {
            return Err(Error::Format(
                "its shiny picture has another size".to_string(),
            ));
        }
        // The frame of `other` that shows when frame i starts.
        let (mut at, mut k, mut end) = (0u32, 0, u32::from(other[0].ticks));
        for f in &mut frames {
            while at >= end && k + 1 < other.len() {
                k += 1;
                end += u32::from(other[k].ticks);
            }
            f.shiny = Some(other[k].picture.clone());
            at += u32::from(f.ticks);
        }
    }
    Ok(Side { frames, lift: 0 })
}

/// The party icon in the colours of the game's icons: the palette of the
/// game's that comes closest.
fn icon(bridge: &Bridge, slot: usize, png: &[u8]) -> Result<(), Error> {
    let chr = Member {
        arc: ICONS,
        index: FIRST_ICON + 2 * slot,
    };
    let pal = Member {
        arc: ICONS,
        index: 0,
    };
    let layout = Layout::Cells {
        cer: [ICONS as usize, FIRST_ICON - 5],
    };
    let sheet = catalog::sheet_data(bridge, chr, pal, &layout)?;
    let src = decode_png(png)?;
    let Some(&[_, _, w, h]) = sheet.frames.first() else {
        return Err(Error::Format("the icon's file has no frames".into()));
    };
    if src.width != w || src.height % h != 0 {
        return Err(Error::Format(format!(
            "an icon is {w} wide, its frames {h} high"
        )));
    }
    let n = src.height / h;
    // The frames where the game's sheet has them. A picture's first pixel
    // is its background.
    let mut img = Rgba::new(sheet.width, sheet.height);
    let px = |x: usize, y: usize| -> [u8; 4] {
        let i = (y * src.width + x) * 4;
        src.pixels[i..i + 4].try_into().expect("four bytes")
    };
    let back = px(0, 0);
    for (k, &[fx, fy, _, _]) in sheet.frames.iter().enumerate() {
        for y in 0..h {
            for x in 0..w {
                let p = px(x, (k % n) * h + y);
                if p[3] >= 128 && p != back {
                    let i = ((fy + y) * img.width + fx + x) * 4;
                    img.pixels[i..i + 4].copy_from_slice(&p);
                }
            }
        }
    }
    let far = |row: usize| -> Option<u64> {
        let colours = sheet.colors.get(row * 16 + 1..row * 16 + 16)?;
        // An unused palette is one colour.
        if colours.iter().all(|c| c == &colours[0]) {
            return None;
        }
        Some(
            img.pixels
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[3] > 0)
                .map(|p| {
                    colours
                        .iter()
                        .map(|c| {
                            [16, 8, 0]
                                .iter()
                                .zip(p)
                                .map(|(s, &v)| {
                                    ((c >> s & 0xFF) as i64 - i64::from(v)).pow(2) as u64
                                })
                                .sum()
                        })
                        .min()
                        .unwrap_or(0)
                })
                .sum::<u64>(),
        )
    };
    let row = (0..sheet.colors.len() / 16)
        .filter_map(|r| Some((far(r)?, r)))
        .min()
        .map_or(0, |(_, r)| r);
    import_picture(
        bridge,
        chr,
        pal,
        &layout,
        &encode_png(&img),
        PaletteMode::Keep,
        row as u8,
    )?;
    species_add::set_icon_palette(bridge, slot, row as u8, row as u8)
}

/// The footprints: species n's at n + 5.
const FOOTPRINTS: u16 = 167;

/// Takes the footprint of the Pokemon it was made from away: the games
/// after the fifth generation have none, as some Pokemon here.
pub fn no_footprint(bridge: &Bridge, slot: usize) -> Result<(), Error> {
    let at = |n: usize| Member {
        arc: FOOTPRINTS,
        index: n + 5,
    };
    // Past its two headers: the picture.
    const PICTURE: usize = 48;
    let empty = (1..=species_add::LAST_GAME).find_map(|n| {
        bridge.game_member(at(n)).ok().filter(|b| {
            b.get(PICTURE..)
                .is_some_and(|p| p.iter().take(256).all(|&v| v == 0))
        })
    });
    match empty {
        Some(bytes) => catalog::write_member(bridge, at(slot), &bytes),
        None => Ok(()),
    }
}

/// Gives a Pokemon a footprint from a 16x16 picture: what is opaque is the
/// print, one colour.
pub fn footprint(bridge: &Bridge, slot: usize, png: &[u8]) -> Result<(), Error> {
    let img = crate::import::decode_png(png)?;
    if (img.width, img.height) != (16, 16) {
        return Err(Error::Format("a footprint is 16x16".into()));
    }
    let at = |n: usize| Member {
        arc: FOOTPRINTS,
        index: n + 5,
    };
    let mut file = bridge.game_member(at(1))?;
    // Past the headers, four tiles of 8x8 with four bits a dot.
    const PICTURE: usize = 48;
    const INK: u8 = 4;
    let dots = file
        .get_mut(PICTURE..PICTURE + 128)
        .ok_or_else(|| Error::Format("the game's footprints are not as expected".into()))?;
    dots.fill(0);
    for y in 0..16 {
        for x in 0..16 {
            if img.pixels[(y * 16 + x) * 4 + 3] > 127 {
                let tile = y / 8 * 2 + x / 8;
                dots[tile * 32 + y % 8 * 4 + x % 8 / 2] |= INK << (x % 2 * 4);
            }
        }
    }
    catalog::write_member(bridge, at(slot), &file)
}

/// Lays the pictures into `slot`, which `species` and `form` are. Returns
/// what could not be used, with the reason.
pub fn put(bridge: &Bridge, slot: usize, species: usize, form: usize, p: &Pictures) -> Vec<String> {
    let mut left = Vec::new();
    let mut said = |what: &str, r: Result<(), Error>| {
        if let Err(e) = r {
            left.push(format!("{what}: {e}"));
        }
    };
    let sides = || -> Result<(), Error> {
        let front = p
            .front
            .as_ref()
            .map(|b| side(b, p.front_shiny.as_ref()))
            .transpose()?;
        let back = p
            .back
            .as_ref()
            .map(|b| side(b, p.back_shiny.as_ref()))
            .transpose()?;
        if front.is_some() || back.is_some() {
            flipbook::apply(bridge, slot, front.as_ref(), back.as_ref())?;
        }
        Ok(())
    };
    said("battle sprites", sides());
    if let Some(b) = &p.icon {
        said("icon", icon(bridge, slot, b));
    }
    for (shiny, b) in [(false, &p.walk), (true, &p.walk_shiny)] {
        if let Some(b) = b {
            let key = followers::Key {
                species: species as u16,
                form: form as u16,
                sex: followers::Sex::Any,
                shiny,
            };
            said("walking sprite", followers::set_sprite(bridge, key, b));
        }
    }
    left
}
