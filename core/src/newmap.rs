//! Maps a mod adds: copies of a game interior that a door leads to.
//!
//! The game reads a zone's header straight from its row of a/0/1/2 member 0
//! (aletheia `arm9/zonedata.c`, `ZONEDATA_GetHeader`) and never checks the
//! row count, so a longer table is all a new zone needs. A copy has its own
//! matrix (a/0/0/9), map chunks (a/0/0/8), event file (a/1/2/5), script
//! files (a/0/5/7) and story text bank (a/0/0/3), written past the end of
//! the game's archives, and shares the area (textures, models, light).
//!
//! Row 427 stays unused: 0x1AB is the value `ZONEDATA_Init` gives the header
//! cache for "nothing read yet", so a save standing there would load an
//! empty header.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use crate::bridge::{Bridge, Error, Member};
use crate::project::Project;
use crate::{catalog, world, zonemap};

const ZONE_HEADERS: u16 = 12;
const RECORD: usize = 48;
const MATRICES: u16 = 9;
const CHUNKS: u16 = 8;
const EVENT_FILES: u16 = 125;
const SCRIPTS: u16 = 57;
const STORY_TEXT: u16 = 3;
/// The first zone id a mod can add.
pub const FIRST: usize = 428;
/// Zone ids are 11 bits in the game's packed zone tables.
const LAST: usize = 2047;
/// The names of the added maps, `<zone> = <name>`: kenon's own list.
const NAMES: &str = "kenon_maps.txt";

fn io(e: std::io::Error) -> Error {
    Error::Missing(e.to_string())
}

fn project(bridge: &Bridge) -> Result<&Arc<Project>, Error> {
    bridge
        .project()
        .ok_or_else(|| Error::Missing("no project is open".into()))
}

/// The added maps of the open project by zone id.
pub fn names(bridge: &Bridge) -> BTreeMap<usize, String> {
    let text = bridge
        .project()
        .and_then(|p| std::fs::read_to_string(p.root.join(NAMES)).ok())
        .unwrap_or_default();
    text.lines()
        .filter_map(|l| l.split_once(" = "))
        .filter_map(|(id, name)| Some((id.trim().parse().ok()?, name.trim().to_string())))
        .collect()
}

fn write_names(bridge: &Bridge, names: &BTreeMap<usize, String>) -> Result<(), Error> {
    let path = project(bridge)?.root.join(NAMES);
    if names.is_empty() {
        if path.exists() {
            std::fs::remove_file(path).map_err(io)?;
        }
    } else {
        let mut text = String::from("# Written by kenon: <map> = <name>.\n");
        for (id, name) in names {
            text += &format!("{id} = {name}\n");
        }
        std::fs::write(path, text).map_err(io)?;
    }
    bridge.invalidate();
    Ok(())
}

/// Renames an added map.
pub fn rename(bridge: &Bridge, zone: usize, name: &str) -> Result<(), Error> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut all = names(bridge);
    if name.is_empty() || !all.contains_key(&zone) {
        return Err(Error::BadPath("give an added map a name".into()));
    }
    all.insert(zone, name);
    write_names(bridge, &all)
}

fn put16(b: &mut [u8], at: usize, v: usize) {
    b[at..at + 2].copy_from_slice(&(v as u16).to_le_bytes());
}

fn get16(b: &[u8], at: usize) -> usize {
    u16::from_le_bytes([b[at], b[at + 1]]) as usize
}

/// The first index past the game's archive and the mod's own members.
fn free_member(bridge: &Bridge, arc: u16) -> Result<usize, Error> {
    let game = bridge.base_archive(arc)?.len();
    let own = project(bridge)?.last_member(arc).map_or(0, |i| i + 1);
    Ok(game.max(own))
}

/// The header of an id no map uses: the game's first map with the event file
/// no map has (member 427, an empty one).
fn unused_row(table: &[u8]) -> Vec<u8> {
    let mut row = table[..RECORD].to_vec();
    put16(&mut row, 0x16, world::GAME_ZONES);
    row
}

/// Copies a member (the mod's version when it has one) to a free index,
/// with its text lines.
fn copy_member(bridge: &Bridge, arc: u16, from: usize) -> Result<usize, Error> {
    let bytes = bridge.member_base(Member { arc, index: from })?;
    let to = free_member(bridge, arc)?;
    catalog::write_member(bridge, Member { arc, index: to }, &bytes)?;
    let p = project(bridge)?;
    let lines = p.msg_lines(arc, from);
    if !lines.is_empty() {
        p.write_msg_lines(arc, to, &lines).map_err(io)?;
    }
    Ok(to)
}

/// Makes a map of its own from the interior `source`, for a building of the
/// map `outside`. Returns the new zone id.
pub fn copy_zone(bridge: &Bridge, source: usize, outside: usize) -> Result<usize, Error> {
    let headers = Member {
        arc: ZONE_HEADERS,
        index: 0,
    };
    let mut table = bridge.member(headers)?;
    if (source + 1) * RECORD > table.len() || (outside + 1) * RECORD > table.len() {
        return Err(Error::Missing(format!("map {source}")));
    }
    let mut row = table[source * RECORD..(source + 1) * RECORD].to_vec();
    let out_row = table[outside * RECORD..(outside + 1) * RECORD].to_vec();
    let mut matrix = bridge.member(Member {
        arc: MATRICES,
        index: get16(&row, 4),
    })?;
    if matrix.len() < 8 || get16(&matrix, 0) == 1 {
        return Err(Error::BadPath(
            "this map is a part of the outside world: only interiors can be copied".into(),
        ));
    }
    let mut all = names(bridge);
    let zone = (FIRST..=LAST)
        .find(|z| !all.contains_key(z))
        .ok_or_else(|| Error::BadPath("the mod holds the most maps".into()))?;

    // The map: every chunk the matrix names, once each.
    let cells = get16(&matrix, 4) * get16(&matrix, 6);
    let mut copied: HashMap<u32, u32> = HashMap::new();
    for i in 0..cells {
        let at = 8 + i * 4;
        let Some(b) = matrix.get(at..at + 4) else {
            return Err(Error::Format(format!("matrix of map {source}")));
        };
        let chunk = u32::from_le_bytes(b.try_into().unwrap());
        if chunk == u32::MAX {
            continue;
        }
        let new = match copied.get(&chunk) {
            Some(&n) => n,
            None => {
                let n = copy_member(bridge, CHUNKS, chunk as usize)? as u32;
                copied.insert(chunk, n);
                n
            }
        };
        matrix[at..at + 4].copy_from_slice(&new.to_le_bytes());
    }
    let index = free_member(bridge, MATRICES)?;
    catalog::write_member(
        bridge,
        Member {
            arc: MATRICES,
            index,
        },
        &matrix,
    )?;
    put16(&mut row, 0x04, index);

    // Its scripts, start-up scripts, text and events.
    for (at, arc) in [
        (0x06, SCRIPTS),
        (0x08, SCRIPTS),
        (0x0A, STORY_TEXT),
        (0x16, EVENT_FILES),
    ] {
        let from = get16(&row, at);
        if from < bridge.base_archive(arc)?.len() || project(bridge)?.member(arc, from).is_some() {
            let to = copy_member(bridge, arc, from)?;
            put16(&mut row, at, to);
        }
    }
    // It belongs to the map its door is on: that map's place name, and the
    // zone the game takes as "outside" for it.
    put16(&mut row, 0x18, outside);
    let place = (get16(&row, 0x1A) & !0x3FF) | (get16(&out_row, 0x1A) & 0x3FF);
    put16(&mut row, 0x1A, place);

    // A row between the game's last one and this one that no map uses: the
    // game's first map without events.
    while table.len() < zone * RECORD {
        let row = unused_row(&table);
        table.extend_from_slice(&row);
    }
    if table.len() == zone * RECORD {
        table.extend_from_slice(&row);
    } else {
        table[zone * RECORD..(zone + 1) * RECORD].copy_from_slice(&row);
    }
    let from_name = world::zones(bridge)?
        .get(source)
        .map(world::inner_name)
        .unwrap_or_default();
    catalog::write_member(bridge, headers, &table)?;
    all.insert(
        zone,
        if from_name.is_empty() {
            "Interior".into()
        } else {
            from_name
        },
    );
    write_names(bridge, &all)?;
    Ok(zone)
}

/// The zone and arrival warp a warp leads to.
fn leads_to(map: &zonemap::ZoneMap, warp: usize) -> Result<(usize, usize), Error> {
    let ev = map
        .events
        .iter()
        .find(|e| e.kind == "warp" && e.index == warp)
        .ok_or_else(|| Error::Missing(format!("warp {warp}")))?;
    let v = |k: &str| {
        ev.values
            .iter()
            .find(|v| v.key == k)
            .map_or(0, |v| v.value as usize)
    };
    Ok((v("zoneId"), v("exitId")))
}

/// Gives a door an interior of its own: a copy of the map it leads to,
/// whose exit comes back to this door.
pub fn own_interior(bridge: &Bridge, zone: usize, warp: usize) -> Result<usize, Error> {
    let (source, arrival) = leads_to(&zonemap::zone_map(bridge, zone)?, warp)?;
    let new = copy_zone(bridge, source, zone)?;
    let set = |z: usize, w: usize, to: usize, exit: usize| {
        let values = HashMap::from([
            ("zoneId".to_string(), to as i64),
            ("exitId".to_string(), exit as i64),
        ]);
        zonemap::save_event(bridge, z, "warp", w, &values)
    };
    set(new, arrival, zone, warp)?;
    set(zone, warp, new, arrival)?;
    Ok(new)
}

/// Removes an added map that no warp leads to any more.
pub fn remove(bridge: &Bridge, zone: usize) -> Result<(), Error> {
    let mut all = names(bridge);
    if !all.contains_key(&zone) {
        return Err(Error::BadPath("only added maps can be deleted".into()));
    }
    for z in world::zones(bridge)?.iter() {
        if z.id == zone || (z.id >= world::GAME_ZONES && !all.contains_key(&z.id)) {
            continue;
        }
        let used = zonemap::zone_map(bridge, z.id)
            .is_ok_and(|m| m.events.iter().any(|e| e.to_zone == Some(zone as u16)));
        if used {
            return Err(Error::BadPath(format!("{} still leads here", z.name)));
        }
    }
    let headers = Member {
        arc: ZONE_HEADERS,
        index: 0,
    };
    let mut table = bridge.member(headers)?;
    let row = table[zone * RECORD..(zone + 1) * RECORD].to_vec();
    let matrix = get16(&row, 4);
    let bytes = bridge.member(Member {
        arc: MATRICES,
        index: matrix,
    })?;
    let mut gone: Vec<(u16, usize)> = vec![
        (MATRICES, matrix),
        (SCRIPTS, get16(&row, 0x06)),
        (SCRIPTS, get16(&row, 0x08)),
        (STORY_TEXT, get16(&row, 0x0A)),
        (EVENT_FILES, get16(&row, 0x16)),
    ];
    gone.extend(
        bytes[8..]
            .as_chunks::<4>()
            .0
            .iter()
            .take(get16(&bytes, 4) * get16(&bytes, 6))
            .map(|b| u32::from_le_bytes(*b))
            .filter(|&c| c != u32::MAX)
            .map(|c| (CHUNKS, c as usize)),
    );
    all.remove(&zone);
    // The table ends with the last map that is left. A gap names no
    // deleted file.
    let row = unused_row(&table);
    table[zone * RECORD..(zone + 1) * RECORD].copy_from_slice(&row);
    let rows = all
        .keys()
        .last()
        .map_or(world::GAME_ZONES, |&last| last + 1);
    table.truncate(rows * RECORD);
    catalog::write_member(bridge, headers, &table)?;
    for (arc, index) in gone {
        if index >= bridge.base_archive(arc)?.len() {
            let p = project(bridge)?;
            p.write_msg_lines(arc, index, &BTreeMap::new())
                .map_err(io)?;
            catalog::revert(bridge, Member { arc, index })?;
        }
    }
    write_names(bridge, &all)
}
