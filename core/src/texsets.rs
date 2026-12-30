//! What the 3D texture sets are for: the places, seasons and effects that
//! show each member of a texture archive, in words for the lists of the
//! editor.
//!
//! - Map sets (`a/0/1/4`) and animated sets (`a/0/7/0`): a zone header names
//!   an area, an area record (`a/0/1/3`, 10 bytes) its set at +2 and its
//!   animated set at +5. Areas 2 to 209 have a record per season.
//! - Building sets (`a/1/7/6` outdoors, `a/1/7/7` indoors): the member comes
//!   from the area number (aletheia `FIELD_BUILDMODEL_GetArchiveMemberIndex`).
//! - Battle backgrounds (`a/0/1/1`): a zone header names a row of
//!   `a/1/5/2` member 0, and the row a backdrop and a floor for each kind of
//!   ground the player stands on, which members 1 and 2 turn into files, one
//!   per season (aletheia `BTLV_EFFECT_Init`, `BTLV_FIELD_Create`,
//!   `BTLV_STAGE_Create`).
//! - Field effects (`a/0/7/5`): the file numbers in the game's code of each
//!   effect (aletheia `ov021/fldeff_*.c`) and what the pictures show.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde::Serialize;

use crate::bridge::{Bridge, Error, Member};
use crate::g3d::{find_tex0, Tex0};
use crate::{terrain, world};

const BATTLE: u16 = 11;
const ZONE_HEADERS: u16 = 12;
const MAP_SETS: u16 = 14;
const ANIMATED_SETS: u16 = 70;
const EFFECTS: u16 = 75;
const BATTLE_TABLES: u16 = 152;
const OUTDOOR_SETS: u16 = 176;
const INDOOR_SETS: u16 = 177;

/// The file `BTLV_STAGE_Create` takes for battle mode 3.
const ROTATION_FLOOR: usize = 86;

pub const SEASONS: [&str; 4] = ["Spring", "Summer", "Autumn", "Winter"];

/// The members of the field effects, by the last one of each run.
const EFFECT_NAMES: &[(usize, &str)] = &[
    (10, "Leaves when walking in grass"),
    (18, "Grass in front of the player"),
    (22, "Footprints in sand"),
    (28, "Bike tracks in sand"),
    (32, "Footprints in snow"),
    (38, "Bike tracks in deep ground"),
    (44, "Bike tracks in snow"),
    (46, "Ripples"),
    (47, "Shadow of a character"),
    (48, "Dust at the feet"),
    (49, "Surfing Pokémon"),
    (53, "Emote bubble"),
    (54, "Wake when surfing"),
    (55, "Wave"),
    (59, "Waterfall spray"),
    (67, "Rustling grass"),
    (71, "Tall grass"),
    (74, "Rippling water spot"),
    (75, "Shadow of a flying Pokémon"),
    (76, "Dust cloud"),
    (77, "Rock Smash"),
    (79, "Light beam"),
    (80, "Sparks"),
    (81, "Shadow of a floating stone"),
    (82, "Cut"),
    (83, "Bubbles"),
    (84, "Fishing line"),
    (92, "Subway train"),
    (93, "Moving pile of earth"),
    (94, "Moving grass"),
    (95, "Splash"),
];

fn rd16(b: &[u8], at: usize) -> Option<u16> {
    b.get(at..at + 2).map(|x| u16::from_le_bytes([x[0], x[1]]))
}

/// A map that shows a set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MapUse {
    pub zone: usize,
    pub name: String,
    pub place: String,
}

/// A member of a texture archive.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextureSet {
    pub index: usize,
    /// What it is, when that is not told by its places ("Backdrop").
    pub what: String,
    pub maps: Vec<MapUse>,
    /// 0 to 3, for a set only one season shows.
    pub season: Option<usize>,
    /// The first of the sets that are this one in other seasons.
    pub family: usize,
    /// How many textures it holds.
    pub textures: usize,
    /// Block and number of a texture few other sets have, for a picture in
    /// the list.
    pub sample: Option<(usize, usize)>,
}

impl TextureSet {
    /// Its places, each once.
    pub fn places(&self) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        for m in &self.maps {
            if !out.contains(&m.place.as_str()) {
                out.push(&m.place);
            }
        }
        out
    }

    /// "Accumula Town, Route 2 and 3 more, spring".
    pub fn title(&self) -> String {
        let places = self.places();
        let mut out = match places.len() {
            0 => String::new(),
            1..=3 => places.join(", "),
            n => format!("{}, {} and {} more", places[0], places[1], n - 2),
        };
        if !self.what.is_empty() {
            out = if out.is_empty() {
                self.what.clone()
            } else {
                format!("{}: {out}", self.what)
            };
        }
        if out.is_empty() {
            out = "Not used by a map".into();
        }
        if let Some(s) = self.season {
            out = format!("{out}, {}", SEASONS[s].to_lowercase());
        }
        out
    }
}

/// The area records of an area: one, or one per season.
fn records(area: usize) -> Vec<usize> {
    let n = if (2..0xD2).contains(&area) { 4 } else { 1 };
    (area..area + n)
        .map(|a| if a < 282 { a } else { 0 })
        .collect()
}

/// The building set of an area.
fn building_member(area: usize, count: usize) -> usize {
    let member = match area {
        0xD2.. => area - 0xD2,
        2.. => (area - 2) / 4,
        _ => 0,
    };
    if member < count {
        member
    } else {
        0
    }
}

/// What a battle is fought on, by the place in a row of the battle table: the
/// game finds it from the tile's kind (`MAP_ATTR_GetBattleBackground`, aletheia
/// ov021/map_attr.c). Places no named tile kind leads to are left out.
const GROUNDS: [(usize, &str); 13] = [
    (1, "deep sand"),
    (2, "puddles"),
    (3, "mud"),
    (4, "plain ground"),
    (5, "grass"),
    (6, "water"),
    (7, "snow"),
    (8, "sand"),
    (9, "splashing water"),
    (10, "cave floor"),
    (11, "rippling water"),
    (12, "splashing water"),
    (13, "ice"),
];

/// "Floor for grass, sand".
fn on_grounds(what: &str, grounds: &BTreeSet<&str>) -> String {
    match grounds.len() {
        0 => what.into(),
        1..=3 => {
            let list: Vec<&str> = grounds.iter().copied().collect();
            format!("{what} for {}", list.join(", "))
        }
        n => format!("{what} for {n} kinds of ground"),
    }
}

/// A file of a battle background.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct BattleFile {
    what: &'static str,
    /// The place in the row that leads to it.
    ground: usize,
    file: usize,
    /// The season, and the file of the first one.
    season: Option<(usize, usize)>,
}

/// The files a row of the battle table leads to.
fn battle_files(bridge: &Bridge, row: usize) -> Option<Vec<BattleFile>> {
    let table = |index| {
        bridge.member(Member {
            arc: BATTLE_TABLES,
            index,
        })
    };
    let (rows, fields, floors) = (table(0).ok()?, table(1).ok()?, table(2).ok()?);
    let r = rows.get(row * 36..row * 36 + 36)?;
    let file = |t: &[u8], at: usize| {
        t.get(at..at + 4)
            .map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    let mut out = BTreeSet::new();
    for k in 0..17 {
        for (what, id, t, size, head) in [
            ("Backdrop", r[2 + k], &fields, 64, 0),
            ("Floor", r[19 + k], &floors, 68, 4),
        ] {
            let at = id as usize * size + head;
            let Some(all) = (0..4)
                .map(|v| file(t, at + v * 4))
                .collect::<Option<Vec<i32>>>()
            else {
                continue;
            };
            let seasons = r[1] != 0 && all[1..].iter().any(|&f| f >= 0);
            for (v, &f) in all.iter().enumerate() {
                if let (Ok(file), true) = (usize::try_from(f), v == 0 || seasons) {
                    let season = seasons.then_some((v, all[0] as usize));
                    out.insert(BattleFile {
                        what,
                        ground: k,
                        file,
                        season,
                    });
                }
            }
        }
    }
    Some(out.into_iter().collect())
}

/// A texture's block and number, its name and its pixels.
type Held = ((usize, usize), String, usize);

/// The sets of a texture archive that hold textures.
pub fn sets(bridge: &Bridge, arc: u16) -> Result<Arc<Vec<TextureSet>>, Error> {
    bridge.cached(&format!("texture-sets/{arc}"), || {
        let count = bridge.base_archive(arc)?.len();
        // Name and size of every texture, by set.
        let mut held: Vec<Vec<Held>> = Vec::new();
        let mut all: Vec<TextureSet> = (0..count)
            .map(|index| {
                let mut s = TextureSet {
                    index,
                    family: index,
                    ..TextureSet::default()
                };
                let bytes = bridge.member(Member { arc, index }).unwrap_or_default();
                let mut mine = Vec::new();
                for (b, t) in find_tex0(&bytes).into_iter().enumerate() {
                    let Some(t) = Tex0::parse(t) else { continue };
                    s.textures += t.textures.len();
                    for (i, t) in t.textures.iter().enumerate() {
                        mine.push(((b, i), t.name.clone(), t.width * t.height));
                    }
                }
                held.push(mine);
                s
            })
            .collect();
        // Its picture is a texture few other sets have, the largest of them.
        let mut spread: BTreeMap<&str, usize> = BTreeMap::new();
        for (_, name, _) in held.iter().flatten() {
            *spread.entry(name).or_default() += 1;
        }
        for (s, mine) in all.iter_mut().zip(&held) {
            s.sample = mine
                .iter()
                .min_by_key(|(_, name, size)| (spread[name.as_str()], usize::MAX - size))
                .map(|x| x.0);
        }
        if arc == EFFECTS {
            for s in &mut all {
                let named = EFFECT_NAMES.iter().find(|(last, _)| s.index <= *last);
                s.what = named.map(|n| n.1.to_string()).unwrap_or_default();
            }
        }
        if arc == BATTLE {
            let mut grounds: BTreeMap<usize, BTreeSet<&str>> = BTreeMap::new();
            for row in 0.. {
                let Some(files) = battle_files(bridge, row) else {
                    break;
                };
                for f in files {
                    if let Some(s) = all.get_mut(f.file) {
                        s.what = f.what.into();
                        let on = grounds.entry(f.file).or_default();
                        on.extend(GROUNDS.iter().find(|g| g.0 == f.ground).map(|g| g.1));
                        if let Some((season, first)) = f.season {
                            s.season = Some(season);
                            s.family = first;
                        }
                    }
                }
            }
            for (file, on) in grounds {
                all[file].what = on_grounds(&all[file].what, &on);
            }
            if let Some(s) = all.get_mut(ROTATION_FLOOR) {
                s.what = "Floor of Rotation Battles".into();
            }
        }
        let headers = bridge.member(Member {
            arc: ZONE_HEADERS,
            index: 0,
        })?;
        let areas = terrain::area_file(bridge)?;
        // The seasons as the game has them: a mod may give an area others.
        let game = bridge
            .source()
            .read(terrain::AREAS)
            .unwrap_or_else(|_| areas.clone());
        let set_of = |f: &[u8], r: usize| rd16(f, r * 10 + 2).map(usize::from);
        for z in world::zones(bridge)?.iter().filter(|z| !z.unused) {
            let area = rd16(&headers, z.id * 48 + 2).unwrap_or(0) as usize;
            let recs = records(area);
            let mut found: Vec<usize> = Vec::new();
            match arc {
                MAP_SETS => {
                    found.extend(recs.iter().filter_map(|&r| set_of(&areas, r)));
                    let own: Vec<usize> = recs.iter().filter_map(|&r| set_of(&game, r)).collect();
                    let once: BTreeSet<usize> = own.iter().copied().collect();
                    if once.len() == 4 {
                        for (season, &set) in own.iter().enumerate() {
                            if let Some(s) = all.get_mut(set) {
                                s.season = Some(season);
                                s.family = own[0];
                            }
                        }
                    }
                }
                ANIMATED_SETS => found.extend(
                    recs.iter()
                        .filter_map(|&r| areas.get(r * 10 + 5).map(|&v| v as usize)),
                ),
                OUTDOOR_SETS | INDOOR_SETS => {
                    let outdoors = areas.get(area * 10 + 6).is_some_and(|&v| v != 0);
                    if outdoors == (arc == OUTDOOR_SETS) {
                        found.push(building_member(area, count));
                    }
                }
                BATTLE => {
                    let row = rd16(&headers, z.id * 48 + 0x1E).unwrap_or(0) as usize >> 5 & 31;
                    let files = bridge.cached(&format!("battle-files/{row}"), || {
                        Ok(battle_files(bridge, row).unwrap_or_default())
                    })?;
                    found.extend(files.iter().map(|f| f.file));
                }
                _ => {}
            }
            found.sort();
            found.dedup();
            for set in found {
                if let Some(s) = all.get_mut(set) {
                    s.maps.push(MapUse {
                        zone: z.id,
                        name: z.name.clone(),
                        place: z.place.clone(),
                    });
                }
            }
        }
        all.retain(|s| s.textures > 0);
        Ok(all)
    })
}

/// What a member of a texture archive is, for a list of changes.
pub fn title(bridge: &Bridge, m: Member) -> Option<String> {
    if ![
        BATTLE,
        MAP_SETS,
        ANIMATED_SETS,
        EFFECTS,
        OUTDOOR_SETS,
        INDOOR_SETS,
    ]
    .contains(&m.arc)
    {
        return None;
    }
    let sets = sets(bridge, m.arc).ok()?;
    sets.iter().find(|s| s.index == m.index).map(|s| s.title())
}
