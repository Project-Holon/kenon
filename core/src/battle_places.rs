//! Battles on the real map in an exported ROM: which place each battle
//! stands on (`scene/plan.txt`, worked out ahead of time), and every place as
//! files of the ROM. eidos's scene code (`scene/`) builds them from the
//! project's maps, in processes of their own: it keeps its work in globals,
//! and a crash there costs one batch. Finished batches are kept, each with the
//! game files that went into it.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::ffi::{c_char, c_int, CString};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use flate2::{read::ZlibDecoder, write::ZlibEncoder, Compression};

use crate::addresses;
use crate::bridge::{Bridge, Error, Member};
use crate::code::Image;
use crate::maprender::battle::{self, Store};
use crate::{lz, narc, terrain};

mod files;

/// The first word of a worker's command line (`run_worker`).
pub const WORKER: &str = "--battle-places";
/// The battle sceneries, where the places go too.
pub(crate) const ARCHIVE: u16 = 0xB;
/// The code that makes the places, as a number (`build.rs`).
const CODE: &str = env!("KENON_PLACES_CODE");
/// Views in a batch: a minute or so of work.
const BATCH: usize = 16;
/// `struct Row`, `struct View` and `struct RealMap` in core/rom.
const ROW: usize = 40;
const VIEW: usize = 148;
const REAL_MAP: usize = 128;
/// Their buildings come from the player's save: Black City, White Forest.
const FROM_THE_SAVE: [u16; 2] = [0, 424];
/// The zone headers.
const ZONES: u16 = 12;
/// The archives the scene code reads.
const ARCHIVES: [&str; 37] = [
    "a/0/0/8", "a/0/0/9", "a/0/1/0", "a/0/1/2", "a/0/1/4", "a/0/4/8", "a/0/4/9", "a/0/1/6",
    "a/0/6/0", "a/0/6/1", "a/0/6/2", "a/0/6/9", "a/0/7/0", "a/0/7/5", "a/0/7/9", "a/0/8/1",
    "a/0/9/2", "a/0/9/7", "a/0/9/8", "a/1/0/7", "a/1/0/9", "a/1/1/0", "a/1/2/1", "a/1/2/2",
    "a/1/2/5", "a/1/3/5", "a/1/3/8", "a/1/4/9", "a/1/5/3", "a/1/5/4", "a/1/5/6", "a/1/6/0",
    "a/1/6/2", "a/1/7/6", "a/1/7/7", "a/2/2/9", "a/2/3/0",
];
/// And the overlays.
const OVERLAYS: [u16; 3] = [21, 28, 43];
/// The tables of the game's code it reads, by the addresses of English Black
/// (`sdk/game_addr.h`), and how long they are.
const TABLES: [(&str, usize); 9] = [
    ("timezone_light", 20),
    ("zone_kinds", 40),
    ("weather_lights", 64),
    ("tile_normals", 0x7B8),
    ("tile_dists", 0x400),
    ("lift_anims", 16),
    ("lift_flip", 24),
    ("lift_zones", 144),
    ("lift_areas", 160),
];
/// Where English Black loads the images they are in.
const LOADED: [(Image, u32); 3] = [
    (Image::Arm9, 0x0200_4000),
    (Image::Overlay(21), 0x0218_7F00),
    (Image::Overlay(43), 0x021F_36C0),
];

extern "C" {
    fn scene_bake(root: *const c_char, dir: *const c_char, list: *const c_char) -> c_int;
}

/// How the places are made: `worker` is a program that hands its arguments to
/// `run_worker`, `cache` a folder of kenon's own.
#[derive(Clone, Copy)]
pub struct Baker<'a> {
    pub worker: &'a Path,
    pub cache: &'a Path,
    /// Views done, and all of them.
    pub progress: &'a (dyn Fn(usize, usize) + Sync),
}

/// An area of the plan: a trainer's or a wild one.
struct Area {
    id: String,
    zone: u16,
    wild: bool,
    /// As the ROM's row has them: trainer's tile, way, range, number, count,
    /// then the box.
    n: [i64; 10],
    /// Where the letters are for: x, z, wide, high, step.
    grid: [i64; 5],
    /// Its views, as the scene code takes them.
    views: Vec<String>,
    letters: Vec<u8>,
}

fn plan() -> Vec<Area> {
    let mut all: Vec<Area> = Vec::new();
    for line in include_str!("../scene/plan.txt").lines() {
        let mut words = line.split_whitespace();
        let kind = words.next();
        if kind == Some("R") {
            let id = words.next().unwrap_or_default().to_string();
            let zone = words.next().and_then(|w| w.parse().ok()).unwrap_or(0);
            let wild = words.next() == Some("A");
            let n: Vec<i64> = words.filter_map(|w| w.parse().ok()).collect();
            all.push(Area {
                id,
                zone,
                wild,
                n: n.try_into().unwrap_or_default(),
                grid: Default::default(),
                views: Vec::new(),
                letters: Vec::new(),
            });
            continue;
        }
        let Some(area) = all.last_mut() else { continue };
        match kind {
            Some("L") => {
                let n: Vec<i64> = words.filter_map(|w| w.parse().ok()).collect();
                area.grid = n.try_into().unwrap_or_default();
            }
            Some("V") => area.views.push(words.collect::<Vec<_>>().join(" ")),
            Some("M") => {
                area.letters = words
                    .next()
                    .unwrap_or("")
                    .bytes()
                    .map(|b| b - b'A')
                    .collect()
            }
            _ => {}
        }
    }
    all.retain(|a| !a.letters.is_empty() && !FROM_THE_SAVE.contains(&a.zone));
    all
}

/// A finished view.
struct View {
    /// Which of `stands` it is in each season.
    season: [usize; 4],
    /// Its places, each with `struct RealMap`.
    stands: Vec<(usize, Vec<u8>)>,
    /// For a view as the story leaves it (`NAME~`): the event work and its
    /// value that say so.
    story: [u16; 2],
}

/// A batch as a worker leaves it.
#[derive(Default)]
struct Batch {
    /// The game's files that went into it, with their sums.
    reads: Vec<(String, u64)>,
    views: BTreeMap<String, View>,
    /// Views that do not go into a ROM, and why.
    refused: Vec<(String, String)>,
    places: Vec<Vec<u8>>,
    /// The pictures of its places.
    store: Vec<u8>,
    /// The pictures of what Pokémon do to water, snow and sand.
    splash: Vec<u8>,
}

fn sum(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xCBF2_9CE4_8422_2325, |h, &b| {
        (h ^ b as u64).wrapping_mul(0x100_0000_01B3)
    })
}

impl Batch {
    fn write(&self, to: &Path) -> std::io::Result<()> {
        fn put(out: &mut Vec<u8>, b: &[u8]) {
            out.extend((b.len() as u32).to_le_bytes());
            out.extend(b);
        }
        let mut out = Vec::new();
        out.extend((self.reads.len() as u32).to_le_bytes());
        for (name, sum) in &self.reads {
            put(&mut out, name.as_bytes());
            out.extend(sum.to_le_bytes());
        }
        out.extend((self.views.len() as u32).to_le_bytes());
        for (name, view) in &self.views {
            put(&mut out, name.as_bytes());
            out.extend(view.season.map(|s| s as u8));
            out.extend(view.story.iter().flat_map(|s| s.to_le_bytes()));
            out.extend((view.stands.len() as u32).to_le_bytes());
            for (place, at) in &view.stands {
                out.extend((*place as u32).to_le_bytes());
                put(&mut out, at);
            }
        }
        out.extend((self.refused.len() as u32).to_le_bytes());
        for (name, why) in &self.refused {
            put(&mut out, name.as_bytes());
            put(&mut out, why.as_bytes());
        }
        out.extend((self.places.len() as u32).to_le_bytes());
        for place in &self.places {
            put(&mut out, place);
        }
        put(&mut out, &self.store);
        put(&mut out, &self.splash);
        let tmp = to.with_extension("part");
        let mut file = ZlibEncoder::new(fs::File::create(&tmp)?, Compression::fast());
        std::io::Write::write_all(&mut file, &out)?;
        file.finish()?;
        fs::rename(tmp, to)
    }

    fn read(from: &Path) -> Option<Batch> {
        struct In<'a>(&'a [u8]);
        impl In<'_> {
            fn take(&mut self, n: usize) -> Option<Vec<u8>> {
                let (a, b) = self.0.split_at_checked(n)?;
                self.0 = b;
                Some(a.to_vec())
            }
            fn word(&mut self) -> Option<usize> {
                let b = self.take(4)?;
                Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
            }
            fn bytes(&mut self) -> Option<Vec<u8>> {
                let n = self.word()?;
                self.take(n)
            }
            fn text(&mut self) -> Option<String> {
                String::from_utf8(self.bytes()?).ok()
            }
        }
        let mut all = Vec::new();
        let file = fs::File::open(from).ok()?;
        std::io::Read::read_to_end(&mut ZlibDecoder::new(file), &mut all).ok()?;
        let mut b = In(&all);
        let mut out = Batch::default();
        for _ in 0..b.word()? {
            let name = b.text()?;
            let sum = b.take(8)?.try_into().ok()?;
            out.reads.push((name, u64::from_le_bytes(sum)));
        }
        for _ in 0..b.word()? {
            let name = b.text()?;
            let season: [u8; 4] = b.take(4)?.try_into().ok()?;
            let season = season.map(usize::from);
            let story = b.word()?;
            let mut stands = Vec::new();
            for _ in 0..b.word()? {
                stands.push((b.word()?, b.bytes()?));
            }
            let view = View {
                season,
                stands,
                story: [story as u16, (story >> 16) as u16],
            };
            out.views.insert(name, view);
        }
        for _ in 0..b.word()? {
            out.refused.push((b.text()?, b.text()?));
        }
        for _ in 0..b.word()? {
            out.places.push(b.bytes()?);
        }
        out.store = b.bytes()?;
        out.splash = b.bytes()?;
        Some(out)
    }
}

/// The game's files with the project's changes, laid out for the scene code.
struct Game {
    sums: HashMap<String, Vec<u64>>,
    code: u64,
}

impl Game {
    fn lay_out(bridge: &Bridge, root: &Path) -> Result<Game, String> {
        let io = |e: std::io::Error| format!("The maps could not be laid out: {e}");
        let fail = |e: Error| format!("The maps could not be read: {e}");
        let put = |to: PathBuf, bytes: &[u8]| -> std::io::Result<()> {
            if fs::read(&to).is_ok_and(|old| old == bytes) {
                return Ok(());
            }
            fs::create_dir_all(to.parent().unwrap_or(root))?;
            fs::write(to, bytes)
        };
        let code = bridge.code().ok_or("The ROM's code could not be read.")?;
        let mut parts = Vec::new();
        for (image, name) in OVERLAYS
            .iter()
            .map(|&n| (Image::Overlay(n), format!("overlays_dec/y9_{n:04}.bin")))
            .chain([(Image::Arm9, "arm9_dec.bin".to_string())])
        {
            let bytes = code
                .bytes(image)
                .map_err(|e| format!("The ROM's code: {e}"))?;
            let mut bytes = bytes.to_vec();
            for (table, size) in TABLES {
                let Some((_, to)) = addresses::lookup(addresses::DEFAULT_GAME_CODE, table)
                    .filter(|(at, _)| *at == image)
                else {
                    continue;
                };
                let from = code
                    .table(table, size)
                    .ok_or("This game's code has no battle place tables.")?;
                let base = LOADED.iter().find(|(at, _)| *at == image);
                let to = (to - base.map_or(to, |b| b.1)) as usize;
                if bytes.len() < to + size {
                    bytes.resize(to + size, 0);
                }
                bytes[to..to + size].copy_from_slice(from);
            }
            put(root.join(name), &bytes).map_err(io)?;
            parts.extend(sum(&bytes).to_le_bytes());
        }
        let mut sums = HashMap::new();
        let areas = terrain::area_file(bridge).map_err(fail)?;
        put(root.join("data").join(terrain::AREAS), &areas).map_err(io)?;
        sums.insert("area".into(), areas.chunks(10).map(sum).collect());
        for path in ARCHIVES {
            let digits: Vec<u16> = path.split('/').filter_map(|p| p.parse().ok()).collect();
            let arc = digits.iter().fold(0, |a, d| a * 10 + d);
            let count = bridge.member_count(arc).map_err(fail)?;
            let mut members = Vec::with_capacity(count);
            for index in 0..count {
                // Numbers nobody fills are empty, as in the ROM.
                members.push(match bridge.member_raw(Member { arc, index }) {
                    Err(Error::Missing(_)) => Vec::new(),
                    member => member.map_err(fail)?,
                });
            }
            if arc == ZONES {
                // The parts of a zone's header the scene code reads.
                let read = |h: &[u8]| sum(&[&h[2..6], &h[0x16..0x18], &h[0x1C..0x20]].concat());
                let headers = lz::decompress_if_compressed(&members[0]);
                let headers = headers.as_chunks::<48>().0;
                sums.insert("zone".into(), headers.iter().map(|h| read(h)).collect());
            }
            sums.insert(path.to_string(), members.iter().map(|m| sum(m)).collect());
            let members: Vec<&[u8]> = members.iter().map(Vec::as_slice).collect();
            put(root.join("data").join(path), &narc::build(&members)).map_err(io)?;
        }
        Ok(Game {
            sums,
            code: sum(&parts),
        })
    }

    /// The sum of what a batch read: a file ("a/0/0/8 12"), or a record of a
    /// table ("zone 12").
    fn sum(&self, name: &str) -> Option<u64> {
        let (arc, member) = name.split_once(' ')?;
        let member: usize = member.parse().ok()?;
        // A file that is not there is as good as an empty one.
        Some(self.sums.get(arc)?.get(member).copied().unwrap_or(0))
    }
}

/// A worker's part: `args` are what follows `WORKER` on its command line, the
/// cache's folder and the batch's name. Returns its exit code.
pub fn run_worker(args: &[String]) -> i32 {
    let [cache, name] = args else { return 2 };
    // The scene code gets short names: it could not open all others.
    if std::env::set_current_dir(cache).is_err() {
        return 2;
    }
    let dir = PathBuf::from(format!("{name}.work"));
    let done = fs::create_dir_all(&dir)
        .map_err(|e| e.to_string())
        .and_then(|()| work(name, &dir));
    let _ = fs::remove_dir_all(&dir);
    match done {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}

fn work(name: &str, dir: &Path) -> Result<(), String> {
    let text = |e: std::io::Error| e.to_string();
    let list = format!("{name}.txt");
    let c = |name: String| CString::new(name).map_err(|e| e.to_string());
    let (to, from) = (c(format!("{name}.work"))?, c(list.clone())?);
    // SAFETY: three strings that outlive the call; the process does nothing
    // else meanwhile.
    if unsafe { scene_bake(c"game/data".as_ptr(), to.as_ptr(), from.as_ptr()) } != 0 {
        return Err("The scene code failed.".into());
    }
    let mut batch = Batch::default();
    let mut store = Store::default();
    let reads = fs::read_to_string(dir.join("reads.txt")).map_err(text)?;
    batch.reads = reads.lines().map(|l| (l.to_string(), 0)).collect();
    let list = fs::read_to_string(&list).map_err(text)?;
    let names = list.lines().skip(1);
    let names = names.filter_map(|l| l.split_whitespace().next());
    let told = |name: &str| dir.join(format!("{name}~.year")).exists();
    let names: Vec<String> = names
        .flat_map(|n| {
            [n.to_string()]
                .into_iter()
                .chain(told(n).then(|| format!("{n}~")))
        })
        .collect();
    for name in &names {
        let Ok(year) = fs::read_to_string(dir.join(format!("{name}.year"))) else {
            let why = "the scene code has no map for it";
            batch.refused.push((name.into(), why.into()));
            continue;
        };
        if year.starts_with("heavy") {
            batch
                .refused
                .push((name.into(), "too heavy for the DS".into()));
            continue;
        }
        let year: Vec<usize> = year
            .split_whitespace()
            .filter_map(|w| w.parse().ok())
            .collect();
        let mut own: Vec<usize> = Vec::new();
        let mut stands = Vec::new();
        let mut why = None;
        for &season in year.iter().take(4) {
            if own.contains(&season) {
                continue;
            }
            let file = match season {
                0 => format!("{name}.kbs"),
                s => format!("{name}.{s}.kbs"),
            };
            let scene = fs::read(dir.join(&file)).map_err(text)?;
            let at = fs::read(dir.join(format!("{file}.row"))).map_err(text)?;
            match battle::place(&scene, &mut store) {
                Ok(place) => {
                    own.push(season);
                    stands.push((batch.places.len(), at));
                    batch.places.push(place);
                }
                Err(e) => why = Some(e.to_string()),
            }
        }
        match (why, <[usize; 6]>::try_from(year)) {
            (None, Ok([a, b, c, d, work, value])) => {
                let season = [a, b, c, d].map(|s| own.iter().position(|&o| o == s).unwrap_or(0));
                let view = View {
                    season,
                    stands,
                    story: [work as u16, value as u16],
                };
                batch.views.insert(name.into(), view);
            }
            (why, _) => {
                let why = why.unwrap_or_else(|| "the scene code gave no seasons".into());
                batch.refused.push((name.into(), why));
            }
        }
    }
    batch.store = store.data;
    batch.splash = fs::read(dir.join("splash.bin")).map_err(text)?;
    batch
        .write(Path::new(&format!("{name}.places")))
        .map_err(text)
}

/// The places as files of the ROM.
pub(crate) struct Places {
    /// Members of the sceneries' archive.
    pub members: Vec<(usize, Vec<u8>)>,
    /// Why places keep the game's own scenery, and in which zones.
    pub left: BTreeMap<String, String>,
    /// The same for those that use another view of their area.
    pub moved: BTreeMap<String, String>,
}

/// One batch of work: its lines, and the file its result is kept in.
struct Job {
    name: String,
    list: PathBuf,
    kept: PathBuf,
    views: usize,
    /// It stopped before and runs a second time.
    again: bool,
}

pub(crate) fn make(bridge: &Bridge, baker: Baker, first: usize) -> Result<Places, String> {
    let io = |e: std::io::Error| format!("The battle places could not be kept: {e}");
    let mut areas = plan();
    // For quick tests: only the places of these zones.
    #[cfg(debug_assertions)]
    if let Ok(some) = std::env::var("KENON_PLACES_ZONES") {
        let some: Vec<u16> = some.split(' ').filter_map(|z| z.parse().ok()).collect();
        areas.retain(|a| some.contains(&a.zone));
    }
    fs::create_dir_all(baker.cache).map_err(io)?;
    // One export at a time: they share the folder.
    let lock = fs::File::create(baker.cache.join("lock")).map_err(io)?;
    if lock.try_lock().is_err() {
        return Err("Another export is still running.".into());
    }
    // What other code made is no use any more.
    let made_by = baker.cache.join("code");
    if fs::read_to_string(&made_by).ok().as_deref() != Some(CODE) {
        for file in fs::read_dir(baker.cache).map_err(io)?.flatten() {
            if file.path().extension().is_some_and(|e| e == "places") {
                let _ = fs::remove_file(file.path());
            }
        }
        fs::write(&made_by, CODE).map_err(io)?;
    }
    let game = Game::lay_out(bridge, &baker.cache.join("game"))?;

    let white = bridge
        .code()
        .is_some_and(|c| c.game_code().starts_with("IRA"));
    // A batch stays within a zone, whose files all its views read.
    let mut zones: BTreeMap<u16, Vec<String>> = BTreeMap::new();
    for area in &areas {
        let lines = area.views.iter().enumerate();
        let lines = lines.map(|(i, v)| format!("{}_{i} {v}\n", area.id));
        zones.entry(area.zone).or_default().extend(lines);
    }
    let all = zones.values().map(Vec::len).sum();
    let (mut kept, mut jobs) = (Vec::new(), VecDeque::new());
    for lines in zones.values().flat_map(|l| l.chunks(BATCH)) {
        let text = format!("white {}\n{}", white as u8, lines.concat());
        let name = format!(
            "{:016x}",
            sum(format!("{CODE} {:x} {text}", game.code).as_bytes())
        );
        let job = Job {
            list: baker.cache.join(format!("{name}.txt")),
            kept: baker.cache.join(format!("{name}.places")),
            views: lines.len(),
            name,
            again: false,
        };
        let whole = Batch::read(&job.kept).filter(|b| {
            b.reads
                .iter()
                .all(|(name, sum)| game.sum(name) == Some(*sum))
        });
        match whole {
            Some(batch) => kept.push(batch),
            None => {
                fs::write(&job.list, text).map_err(io)?;
                jobs.push_back(job);
            }
        }
    }
    let mut done = all - jobs.iter().map(|j| j.views).sum::<usize>();
    (baker.progress)(done, all);
    let most = std::thread::available_parallelism().map_or(2, |n| (n.get() / 2).max(1));
    let mut running: Vec<(Job, Child)> = Vec::new();
    let stop = |running: &mut Vec<(Job, Child)>| {
        for (_, child) in running {
            let _ = child.kill();
            let _ = child.wait();
        }
    };
    let mut left = Vec::new();
    while !jobs.is_empty() || !running.is_empty() {
        while running.len() < most {
            let Some(job) = jobs.pop_front() else { break };
            let mut command = Command::new(baker.worker);
            command.arg(WORKER).arg(baker.cache).arg(&job.name);
            command
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            #[cfg(windows)]
            std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
            match command.spawn() {
                Ok(child) => running.push((job, child)),
                Err(e) => {
                    stop(&mut running);
                    return Err(format!("The battle places could not be made: {e}"));
                }
            }
        }
        let mut i = 0;
        while i < running.len() {
            let Some(status) = running[i].1.try_wait().map_err(io)? else {
                i += 1;
                continue;
            };
            let (mut job, _) = running.swap_remove(i);
            let batch = status.success().then(|| Batch::read(&job.kept)).flatten();
            if let Some(mut batch) = batch {
                for (name, sum) in &mut batch.reads {
                    *sum = game.sum(name).unwrap_or(0);
                }
                batch.write(&job.kept).map_err(io)?;
                kept.push(batch);
            } else if !job.again {
                // One that stops once can be the computer's fault, not a map's.
                eprintln!("battle places: {} stopped ({status}), once more", job.name);
                job.again = true;
                jobs.push_back(job);
                continue;
            } else {
                let lines = fs::read_to_string(&job.list).unwrap_or_default();
                let names = lines.lines().skip(1);
                let names = names.filter_map(|l| l.split_whitespace().next());
                let why = format!("the scene code stopped on it ({status})");
                left.extend(names.map(|n| (n.to_string(), why.clone())));
            }
            let _ = fs::remove_file(&job.list);
            done += job.views;
            (baker.progress)(done, all);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let weather = files::weather(bridge);
    Ok(files::files(&areas, kept, left, first, weather))
}

#[cfg(test)]
mod tests {
    use super::files::{ground, lay, DEPTH};
    use super::*;

    #[test]
    fn the_depths_are_read() {
        let file = ground(&[]);
        let count = u32::from_le_bytes(file[..4].try_into().unwrap()) as usize;
        assert_eq!(count, DEPTH.lines().filter(|l| l.starts_with('"')).count());
        assert_eq!(file.len(), 4 + count * (8 + 512));
        assert_eq!(file[4..12], [108, 0, 0, 0, 0x1E, 0x1F, 0x61, 0xA8]);
    }

    #[test]
    fn the_plan_is_whole() {
        let areas = plan();
        assert_eq!(areas.len(), 790 - 21);
        for a in &areas {
            let [_, _, wide, high, step] = a.grid;
            assert!(step > 0, "{}", a.id);
            assert_eq!(a.letters.len() as i64, wide * high * 4, "{}", a.id);
            let most = a.letters.iter().copied().max().unwrap_or(0) as usize;
            assert!(most < a.views.len(), "{}", a.id);
        }
    }

    #[test]
    fn a_batch_comes_back() {
        let dir = tempfile::tempdir().unwrap();
        let view = View {
            season: [0, 0, 0, 1],
            stands: vec![(0, vec![7; REAL_MAP]), (1, vec![8; REAL_MAP])],
            story: [0x4031, 5],
        };
        let batch = Batch {
            reads: vec![("a/0/0/8 1".into(), 5)],
            views: [("A1_0".to_string(), view)].into(),
            refused: vec![("A1_1".into(), "why".into())],
            places: vec![vec![1, 2], vec![3]],
            store: vec![9; 40],
            splash: vec![4],
        };
        let path = dir.path().join("x.places");
        batch.write(&path).unwrap();
        let back = Batch::read(&path).unwrap();
        assert_eq!(back.reads, batch.reads);
        assert_eq!(back.places, batch.places);
        assert_eq!(back.store, batch.store);
        assert_eq!(back.refused, batch.refused);
        assert_eq!(back.splash, batch.splash);
        let view = &back.views["A1_0"];
        assert_eq!(view.season, [0, 0, 0, 1]);
        assert_eq!(view.story, [0x4031, 5]);
        assert_eq!(view.stands, batch.views["A1_0"].stands);
    }

    #[test]
    fn seasons_and_story_get_their_own_records() {
        let view = |model| View {
            season: [0, 0, 0, 1],
            stands: vec![(model, vec![0; REAL_MAP]), (model + 1, vec![1; REAL_MAP])],
            story: [0; 2],
        };
        let mut records = vec![Vec::new(); 2];
        let told = lay(&mut records, None, &view(70), ([0; 2], 0));
        assert_eq!((told, records.len()), (2, 4));
        assert_eq!(lay(&mut records, Some(1), &view(80), ([9, 8], told)), 1);
        assert_eq!(records.len(), 5);
        let words = |r: &[u8]| -> Vec<u16> {
            let pairs = r[..20].chunks(2);
            pairs.map(|p| u16::from_le_bytes([p[0], p[1]])).collect()
        };
        assert_eq!(words(&records[1]), [1, 1, 1, 4, 9, 8, 2, 0, 80, 0]);
        assert_eq!(words(&records[4]), [1, 1, 1, 4, 9, 8, 2, 0, 81, 0]);
        assert_eq!(words(&records[3]), [2, 2, 2, 3, 0, 0, 0, 0, 71, 0]);
    }
}
