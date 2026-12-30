//! The finished places as members of the ROM's archive, with the list of
//! zones, the ground effects and the weather's tables. Kept places stay good
//! when only this changes (`build.rs`).

use std::collections::HashSet;

use super::*;

/// `struct Tables` in core/rom/weather.c: how the field's snow, rain and sand
/// move, from its overlays. They load at one address a game, and the tables are
/// at the same place in each.
pub(super) fn weather(bridge: &Bridge) -> Option<Vec<u8>> {
    let code = bridge.code()?;
    let mut out = Vec::new();
    for (overlay, at, size) in [(25, 0x101C, 392), (26, 0x15C8, 180), (27, 0x408, 64)] {
        let part = code.bytes(Image::Overlay(overlay)).ok()?;
        // (The last of a table can be the last of its overlay.)
        let end = part.len().min(at + size);
        let from = out.len();
        out.extend(part.get(at..end)?);
        out.resize(from + size, 0);
    }
    Some(out)
}

/// How far forward the parts of a battle sprite lie, for the line where it
/// meets the ground (eidos, engine/world/sunk/depth.c): species, form, side, a
/// sum over its cell header, then its sheet's cells, row by row.
pub(super) const DEPTH: &str =
    include_str!("../../scene/src/engine/world/sunk/battle_depth_tsv.inc");

/// The file of `core/rom/splash.c`: the sheet of pictures, u32 how many
/// sprites, for each u16 species, u8 form, u8 1 for its back and u32 sum, then
/// 512 bytes each: a cell's depth from 1 to 32, 0 when there is none.
pub(super) fn ground(splash: &[u8]) -> Vec<u8> {
    let mut out = splash.to_vec();
    let mut all = Vec::new();
    for line in DEPTH.lines().filter_map(|l| l.strip_prefix('"')) {
        let words: Vec<&str> = line.split(r"\t").collect();
        let [species, form, side, sum, cells] = words[..] else {
            continue;
        };
        let (Ok(species), Ok(form)) = (species.parse::<u16>(), form.parse::<u8>()) else {
            continue;
        };
        let Ok(sum) = u32::from_str_radix(sum, 16) else {
            continue;
        };
        let mut levels = [0u8; 512];
        let cells = cells.split(r"\n").next().unwrap_or("");
        for (y, row) in cells.split('/').enumerate().take(16) {
            for (x, c) in row.bytes().enumerate().take(32) {
                levels[y * 32 + x] = match c {
                    b'0'..=b'9' => c - b'0' + 1,
                    b'a'..=b'v' => c - b'a' + 11,
                    _ => 0,
                };
            }
        }
        all.push((species, form, (side == "back") as u8, sum, levels));
    }
    out.extend((all.len() as u32).to_le_bytes());
    for (species, form, back, sum, _) in &all {
        out.extend(species.to_le_bytes());
        out.extend([*form, *back]);
        out.extend(sum.to_le_bytes());
    }
    all.iter().for_each(|a| out.extend(a.4));
    out
}

/// The records of a view, the first of them at `at` or after the others.
/// `told`: what the story says, and the record that is its. Returns the number
/// of the first.
pub(super) fn lay(
    records: &mut Vec<Vec<u8>>,
    at: Option<usize>,
    view: &View,
    told: ([u16; 2], usize),
) -> usize {
    let spare = records.len();
    let numbers: Vec<usize> = match at {
        Some(at) => [at]
            .into_iter()
            .chain(spare..)
            .take(view.stands.len())
            .collect(),
        None => (spare..spare + view.stands.len()).collect(),
    };
    let most = numbers.iter().max().map_or(0, |&n| n + 1);
    records.resize(most.max(spare), Vec::new());
    let ([work, value], told) = told;
    for (&number, (model, at)) in numbers.iter().zip(&view.stands) {
        debug_assert_eq!(at.len(), REAL_MAP);
        let season = view.season.map(|s| numbers[s] as u16);
        let words = season.into_iter().chain([work, value, told as u16, 0]);
        let mut record: Vec<u8> = words.flat_map(u16::to_le_bytes).collect();
        record.extend((*model as u32).to_le_bytes());
        record.extend(at);
        debug_assert_eq!(record.len(), VIEW);
        records[number] = record;
    }
    numbers[0]
}

/// The views of an area that go in, and its letters for them: a tile whose view
/// does not go in gets the nearest that does, one that faces the same way first.
fn fitting(area: &Area, whole: impl Fn(usize) -> bool) -> (Vec<usize>, Vec<u8>) {
    let kept: Vec<usize> = (0..area.views.len()).filter(|&k| whole(k)).collect();
    let at: Vec<[i64; 3]> = area
        .views
        .iter()
        .map(|v| {
            let mut n = v.split(' ').skip(1).filter_map(|w| w.parse().ok());
            std::array::from_fn(|_| n.next().unwrap_or(0))
        })
        .collect();
    let far =
        |a: [i64; 3], b: [i64; 3]| (a[2] != b[2], (a[0] - b[0]).pow(2) + (a[1] - b[1]).pow(2));
    let letters = area.letters.iter().map(|&l| {
        let from = at[l as usize];
        // (views can stand on one spot: its own is the nearest)
        let best = (0..kept.len()).min_by_key(|&i| (kept[i] != l as usize, far(at[kept[i]], from)));
        best.unwrap_or(0) as u8
    });
    let letters = letters.collect();
    (kept, letters)
}

/// The files of the ROM: the list of zones, the pictures, a file a zone, then
/// the places.
pub(super) fn files(
    areas: &[Area],
    kept: Vec<Batch>,
    mut left: Vec<(String, String)>,
    first: usize,
    weather: Option<Vec<u8>>,
) -> Places {
    let zones: BTreeSet<u16> = areas.iter().map(|a| a.zone).collect();
    let mut next = first + 2 + zones.len();
    let mut store = Store::default();
    let mut members = Vec::new();
    let mut views: HashMap<String, View> = HashMap::new();
    let mut same: HashMap<Vec<u8>, usize> = HashMap::new();
    let splash = kept.iter().find(|b| !b.splash.is_empty());
    let ground = splash.map(|b| ground(&b.splash));
    for batch in kept {
        let mut numbers = Vec::new();
        for mut place in batch.places {
            battle::move_pictures(&mut place, &batch.store, &mut store);
            let place = battle::pack(&place);
            // Two views can be one place.
            let number = *same.entry(place.clone()).or_insert_with(|| {
                members.push((next, place));
                next += 1;
                next - 1
            });
            numbers.push(number);
        }
        for (name, mut view) in batch.views {
            view.stands.iter_mut().for_each(|s| s.0 = numbers[s.0]);
            views.insert(name, view);
        }
        left.extend(batch.refused);
    }
    let refused: BTreeSet<&String> = left.iter().map(|(name, _)| name).collect();
    let mut there: HashSet<String> = HashSet::new();
    let mut index = vec![0u16; zones.last().map_or(0, |&z| z as usize + 1)];
    for (i, &zone) in zones.iter().enumerate() {
        // (one the story changes needs both its views)
        let rows: Vec<(&Area, Vec<usize>, Vec<u8>)> = areas
            .iter()
            .filter(|a| a.zone == zone)
            .map(|a| {
                let (kept, letters) = fitting(a, |k| {
                    let name = format!("{}_{k}", a.id);
                    views.contains_key(&name) && !refused.contains(&format!("{name}~"))
                });
                (a, kept, letters)
            })
            .filter(|(_, kept, _)| !kept.is_empty())
            .collect();
        there.extend(rows.iter().map(|(a, ..)| a.id.clone()));
        // The first of each view, in the rows' order, then those the seasons and
        // the story put in their place (`struct View`).
        let count: usize = rows.iter().map(|(_, kept, _)| kept.len()).sum();
        let mut records = vec![Vec::new(); count];
        let names = rows
            .iter()
            .flat_map(|(a, kept, _)| kept.iter().map(|k| format!("{}_{k}", a.id)));
        for (i, name) in names.enumerate() {
            let told = views.get(&format!("{name}~"));
            let told = told.map(|v| (v.story, lay(&mut records, None, v, ([0; 2], 0))));
            lay(
                &mut records,
                Some(i),
                &views[&name],
                told.unwrap_or_default(),
            );
        }
        let count = records.len();
        let mut out = Vec::new();
        let mut put = |n: i64, size: usize| out.extend(&n.to_le_bytes()[..size]);
        put(rows.len() as i64, 2);
        put(count as i64, 2);
        let (mut view, mut letters) = (0, 4 + ROW * rows.len() + VIEW * count);
        for (a, kept, own) in &rows {
            let [x, z, way, range, trainer, trainers, ..] = a.n;
            put(a.wild as i64, 1);
            put(way, 1);
            put(range, 2);
            put(x, 2);
            put(z, 2);
            put(trainer.max(0), 4);
            put(trainers.max(1), 2);
            put(view as i64, 2);
            for n in &a.n[6..] {
                put(*n, 2);
            }
            for n in a.grid {
                put(n, 2);
            }
            put(0, 2);
            put(letters as i64, 4);
            view += kept.len();
            letters += own.len();
        }
        out.extend(records.concat());
        for (_, _, letters) in &rows {
            out.extend(letters);
        }
        index[zone as usize] = (first + 2 + i) as u16;
        members.push((first + 2 + i, out));
    }
    // After the zones: the file of what Pokémon do to the ground, or 0.
    // Then the weather's tables.
    let zones = index.len() as u16;
    for file in [ground, weather] {
        index.push(if file.is_some() { next as u16 } else { 0 });
        if let Some(bytes) = file {
            members.push((next, bytes));
            next += 1;
        }
    }
    let list = [zones].into_iter().chain(index);
    members.push((first, list.flat_map(u16::to_le_bytes).collect()));
    members.push((first + 1, store.data));
    let mut why: [BTreeMap<String, BTreeSet<u16>>; 2] = Default::default();
    for (view, reason) in left {
        let id = view.rsplit_once('_').map_or(&*view, |v| v.0);
        let zone = areas.iter().find(|a| a.id == id).map(|a| a.zone);
        let some = there.contains(id) as usize;
        why[some].entry(reason).or_default().extend(zone);
    }
    let list = |zones: BTreeSet<u16>| {
        let zones: Vec<String> = zones.iter().map(u16::to_string).collect();
        zones.join(", ")
    };
    let told = |all: BTreeMap<String, BTreeSet<u16>>| -> BTreeMap<String, String> {
        all.into_iter().map(|(w, z)| (w, list(z))).collect()
    };
    let [left, moved] = why.map(told);
    Places {
        members,
        left,
        moved,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tile_takes_the_nearest_view_that_fits() {
        let area = Area {
            id: "T1".into(),
            zone: 1,
            wild: false,
            n: [0; 10],
            grid: [0; 5],
            views: ["9 0 0 0", "9 16 0 0", "9 64 0 0", "9 16 0 16384"]
                .map(String::from)
                .to_vec(),
            letters: vec![0, 1, 2, 3],
        };
        // The second is out: its tile goes to the first, not to the one that
        // stands there and faces another way.
        let (kept, letters) = fitting(&area, |k| k != 1);
        assert_eq!((kept, letters), (vec![0, 2, 3], vec![0, 0, 1, 2]));
        assert!(fitting(&area, |_| false).0.is_empty());
    }

    #[test]
    fn views_on_one_spot_keep_their_own_tiles() {
        let area = Area {
            id: "T1".into(),
            zone: 1,
            wild: false,
            n: [0; 10],
            grid: [0; 5],
            views: ["9 8 8 0", "8 8 8 0", "7 8 8 0"].map(String::from).to_vec(),
            letters: vec![2, 1, 0, 0],
        };
        assert_eq!(fitting(&area, |_| true).1, vec![2, 1, 0, 0]);
        assert_eq!(fitting(&area, |k| k != 1).1, vec![1, 0, 0, 0]);
    }
}
