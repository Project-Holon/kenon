//! What the script editor calls the things that a script has only numbers
//! for: flags, saved variables, people, shared scripts, subs and movement
//! lists.
//!
//! `script_names.txt` holds the names written by hand. The flag of an item
//! ball or hidden item is named by its item and place, a person by how they
//! look, and a movement list by its steps. The modder's own names come last
//! and win (`Project::script_names`).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ops::RangeInclusive;
use std::sync::{Arc, OnceLock};

use serde::Serialize;

use crate::bridge::{Bridge, Error};
use crate::fieldscript::{Arg, Item};
use crate::scripthelp::{self, Help};
use crate::scripts::ScriptUse;
use crate::scripttext::{self, Names};
use crate::scripttree::{Part, Stmt, Test, Tree, Value, What};
use crate::{catalog, scriptcode, scriptfiles, scripts, tables, world};

/// The game sets these to 0 when a map is entered, so each script file has
/// its own (SCRIPT_SYS_ClearLocalWork).
const MAP_FLAGS: RangeInclusive<u32> = 1..=99;
const MAP_VARS: RangeInclusive<u32> = 0x4000..=0x401F;
/// Flags that nothing in the game uses are looked for here: the save keeps
/// them, and they have no job of their own as the ranges below do.
const FREE_FLAGS: RangeInclusive<u32> = 2500..=2719;
/// The same for variables. The save has 0x13E of them.
const FREE_VARS: RangeInclusive<u32> = 0x40E8..=0x410F;
/// The game sets flag 1420 + n when trainer n is beaten
/// (EVENT_TRAINER_SetDefeatedFlag). The last is trainer 979's, the last one a
/// mod can add (content.rs).
const TRAINER_FLAGS: RangeInclusive<u32> = 1421..=2399;
/// The game clears these each day.
const DAILY_FLAGS: RangeInclusive<u32> = 2720..=2911;
/// A movement list's name has this many moves at most.
const MOST_MOVES: usize = 4;

/// Numbers with their names.
type ByHand = Vec<(u32, &'static str)>;

/// The names written by hand.
struct Table {
    /// By meaning and file (none for every file): number, name.
    lists: BTreeMap<(&'static str, Option<u16>), ByHand>,
    /// What a variable's numbers mean.
    help: BTreeMap<(Option<u16>, u32), &'static str>,
    looks: HashMap<u32, &'static str>,
    /// By `code_key`.
    subs: HashMap<u64, &'static str>,
}

/// The meanings a line of the table can have, with the number it names.
const MEANINGS: [&str; 9] = [
    "arrival",
    "flag",
    "variable",
    "script",
    "event",
    "file",
    "subway",
    "character",
    "sound",
];

/// `flag | 337 | name`, or `flag | 510:1 | name` for one script file.
fn line(text: &str) -> Option<(&str, Option<u16>, &str, &str, &str)> {
    let mut cells = text.split('|').map(str::trim);
    let (meaning, key, name) = (cells.next()?, cells.next()?, cells.next()?);
    let (file, number) = match key.split_once(':') {
        Some((file, number)) => (Some(file.parse().ok()?), number),
        None => (None, key),
    };
    Some((meaning, file, number, name, cells.next().unwrap_or("")))
}

fn table() -> &'static Table {
    static TABLE: OnceLock<Table> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut t = Table {
            lists: BTreeMap::new(),
            help: BTreeMap::new(),
            looks: HashMap::new(),
            subs: HashMap::new(),
        };
        for text in include_str!("script_names.txt").lines() {
            let Some((meaning, file, number, name, help)) = line(text) else {
                continue;
            };
            if meaning == "sub" {
                if let Ok(key) = u64::from_str_radix(number, 16) {
                    t.subs.insert(key, name);
                }
                continue;
            }
            let Some(n) = number_of(meaning, number) else {
                continue;
            };
            if meaning == "look" {
                t.looks.insert(n, name);
            } else if let Some(meaning) = MEANINGS.iter().find(|m| **m == meaning) {
                t.lists.entry((meaning, file)).or_default().push((n, name));
                if !help.is_empty() {
                    t.help.insert((file, n), help);
                }
            }
        }
        t
    })
}

/// Variables are in hex, as `save_4091` is.
fn number_of(meaning: &str, text: &str) -> Option<u32> {
    let base = if meaning == "variable" { 16 } else { 10 };
    u32::from_str_radix(text, base).ok()
}

// Names that a script file gives by itself. They are the same for the same
// bytes, so the mod has nothing to keep for them.

/// A number for what a sub does, the same wherever the sub lies: FNV-1a over
/// its commands. Jumps count from the start of the sub, and the lists and
/// subs it uses do not count.
pub(crate) fn code_key(items: &[&Item], place: impl Fn(u32) -> usize, start: usize) -> u64 {
    let mut key: u64 = 0xcbf2_9ce4_8422_2325;
    let mut add = |n: u64| {
        for byte in n.to_le_bytes() {
            key = (key ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
    };
    for item in items {
        let Item::Command { op, args } = item else {
            continue;
        };
        add(u64::from(*op));
        for arg in args {
            add(match arg {
                Arg::Num(n) => u64::from(*n),
                Arg::At(label) => match place(*label).checked_sub(start) {
                    Some(at) if at < items.len() => (1 << 32) + at as u64,
                    _ => 1 << 33,
                },
            });
        }
    }
    key
}

/// The name of a sub of the game.
pub(crate) fn sub_name(key: u64) -> Option<&'static str> {
    table().subs.get(&key).copied()
}

/// Where a step goes or looks, off the front of its name.
fn direction(name: &str) -> Option<(&'static str, &str)> {
    ["Up", "Down", "Left", "Right"]
        .into_iter()
        .zip(["up", "down", "left", "right"])
        .find_map(|(word, low)| Some((low, name.strip_prefix(word)?)))
}

/// `LockDirection` as `lock_direction`.
fn snake(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_uppercase() && !out.is_empty() {
            out.push('_');
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}

/// What a step does in a word, and where. None for a step that only waits or
/// sets something up.
fn step_words(name: &str) -> Option<(String, &'static str)> {
    let speed = |rest: &str| {
        let frames: String = rest.chars().take_while(char::is_ascii_digit).collect();
        match frames.parse().unwrap_or(8) {
            0..=6 => "fast_",
            7 | 8 => "",
            _ => "slow_",
        }
    };
    for (start, word) in [("WalkInPlace", "turn"), ("JumpInPlace", "jump")] {
        if let Some((to, _)) = name.strip_prefix(start).and_then(direction) {
            return Some((word.into(), to));
        }
    }
    for (start, word) in [("Walk", "walk"), ("Run", "run")] {
        if let Some((to, rest)) = name.strip_prefix(start).and_then(direction) {
            let speed = if word == "walk" { speed(rest) } else { "" };
            return Some((format!("{speed}{word}"), to));
        }
    }
    if let Some((to, _)) = name.strip_prefix("Jump").and_then(direction) {
        return Some(("jump".into(), to));
    }
    if let Some((to, "")) = name.strip_prefix("Face").and_then(direction) {
        return Some(("face".into(), to));
    }
    // One step that way, with the eyes somewhere else.
    for start in ["RunStep", "Step", "Hop"] {
        let Some((to, rest)) = name.strip_prefix(start).and_then(direction) else {
            continue;
        };
        let eyes = rest.strip_prefix("Face").and_then(direction);
        return eyes.map(|(eyes, _)| (format!("look_{eyes}_go"), to));
    }
    match name {
        _ if name.starts_with("Wait") || name.starts_with("Stop") => None,
        "LockDirection" | "UnlockDirection" | "PlayAnimation" | "ResetDrawOffset" => None,
        _ if name.starts_with("WalkInPlace") => Some(("walk_on_spot".into(), "")),
        _ if name.starts_with("Exclaim") => Some(("exclaim".into(), "")),
        _ if name.starts_with("AnimateDash") => Some(("dash".into(), "")),
        _ if name.starts_with("Hide") => Some(("hide".into(), "")),
        _ => Some((snake(name), "")),
    }
}

/// A movement list named by its steps: `walk_up_3_left_2_turn_down`.
pub(crate) fn moves_name(steps: impl Iterator<Item = (u16, u16)> + Clone) -> String {
    let mut moves: Vec<(String, &str, u32)> = Vec::new();
    for (action, count) in steps.clone() {
        let Some((word, to)) = step_words(&scripttext::step_name(action)) else {
            continue;
        };
        match moves.last_mut() {
            Some(last) if last.0 == word && last.1 == to => last.2 += u32::from(count),
            _ => moves.push((word, to, count.into())),
        }
    }
    let mut out = String::new();
    let mut before = "";
    for (word, to, count) in moves.iter().take(MOST_MOVES) {
        for part in [if word == before { "" } else { word }, to] {
            if !part.is_empty() {
                out.push_str(if out.is_empty() { "" } else { "_" });
                out.push_str(part);
            }
        }
        before = word;
        // Looking somewhere for longer is the same look.
        if *count > 1 && !matches!(word.as_str(), "turn" | "face") {
            out.push_str(&format!("_{count}"));
        }
    }
    if moves.len() > MOST_MOVES {
        out.push_str("_and_on");
    }
    if out.is_empty() {
        let waits = steps
            .clone()
            .any(|(a, _)| scripttext::step_name(a).starts_with("Wait"));
        let first = steps.map(|(a, _)| scripttext::step_name(a)).next();
        out = match first {
            _ if waits => "wait".into(),
            Some(name) => snake(&name),
            None => "no_steps".into(),
        };
    }
    out
}

/// `walk_up`, `walk_up_b`, `walk_up_c`: a number would look like a count.
pub(crate) fn lettered(name: &str, taken: impl Fn(&str) -> bool) -> String {
    let ending = |mut n: u32| {
        let mut letters = String::new();
        while n > 0 {
            letters.insert(0, char::from(b'a' + (n % 26) as u8));
            n /= 26;
        }
        letters
    };
    let more = (1..).map(|n| format!("{name}_{}", ending(n)));
    let mut all = std::iter::once(name.to_string()).chain(more);
    all.find(|n| !taken(n)).unwrap_or_default()
}

/// Whether a list has the name its steps give, so that the name follows when
/// the steps change.
pub(crate) fn named_by_steps(name: &str, steps: impl Iterator<Item = (u16, u16)> + Clone) -> bool {
    let own = moves_name(steps);
    let Some(rest) = name.strip_prefix(&own) else {
        return false;
    };
    let letters =
        |r: &str| !r.is_empty() && r.len() < 3 && r.chars().all(|c| c.is_ascii_lowercase());
    rest.is_empty() || rest.strip_prefix('_').is_some_and(letters)
}

// The names of one script file.

/// A list that every file uses is made once.
fn shared_names(bridge: &Bridge) -> Result<Arc<Names>, Error> {
    bridge.cached("script-names", || {
        let mut names = Names::default();
        for meaning in ["item", "species", "move"] {
            let list = tables::enum_values(bridge, meaning)?;
            names.add(meaning, (0..).zip(list.iter().cloned()));
        }
        let zones = world::zones(bridge)?;
        let maps = zones.iter().map(|z| (z.id as u32, z.name.as_str()));
        names.add("zone", numbered(maps.collect()));
        // Many trainers have the same name, so each has its number too.
        let trainers = tables::entries(bridge, "trainers")?;
        let trainers = trainers.iter().filter(|t| t.index > 0);
        let trainer = |n: usize, name: &str| (n as u32, format!("{name} ({n})"));
        names.add("trainer", trainers.map(|t| trainer(t.index, &t.name)));
        names.add("subway", by_hand("subway", None));
        names.add("script", shared_scripts().chain(by_hand("event", None)));
        names.add("look", looks(bridge));
        // One command takes both: a jingle can play as music.
        let sounds = sounds(bridge);
        names.add("music", sounds.iter().cloned());
        names.add("sound", sounds);
        let mut flags: BTreeMap<u32, String> = item_flags(bridge)?;
        flags.extend(by_hand("flag", None));
        flags.extend(own_names(bridge, "flag", None));
        names.add("flag", flags);
        let mut vars: BTreeMap<u32, String> = by_hand("variable", None).collect();
        vars.extend(own_names(bridge, "variable", None));
        names.add("variable", vars);
        Ok(names)
    })
}

/// What the scripts that every map can run do, by their number: the names by
/// hand, the trainer, or the item.
pub fn script_titles(bridge: &Bridge) -> Result<Arc<BTreeMap<u16, String>>, Error> {
    bridge.cached("script-titles", || {
        let mut titles = BTreeMap::new();
        let trainers = tables::entries(bridge, "trainers")?;
        for t in trainers.iter().filter(|t| t.index > 0) {
            for (first, how) in [(3000, ""), (5000, ", second of a pair")] {
                titles.insert(first + t.index as u16, format!("{}{how}", t.name));
            }
        }
        let items = tables::enum_values(bridge, "item")?;
        for id in crate::fielditems::item_scripts() {
            let item = crate::fielditems::event_item(bridge, id);
            if let Some(item) = item.and_then(|it| items.get(usize::from(it.item)).cloned()) {
                titles.insert(id, item);
            }
        }
        let named = shared_scripts().chain(by_hand("event", None));
        titles.extend(named.map(|(n, name)| (n as u16, name)));
        Ok(titles)
    })
}

/// What a file of scripts that every map can run is for, by its first number.
pub(crate) fn file_title(first: u16) -> Option<String> {
    by_hand("file", None)
        .find(|(n, _)| *n == u32::from(first))
        .map(|(_, name)| name)
}

pub(crate) fn subway_jobs() -> impl Iterator<Item = (u32, String)> {
    by_hand("subway", None)
}

/// What the numbers of a variable stand for: "1 the old man waits, 2 and 3
/// Keldeo came". None when it only counts something.
pub(crate) fn variable_answers(file: u16, n: u32) -> Option<crate::scripthelp::Answers> {
    let map = MAP_VARS.contains(&n);
    let help = table().help.get(&(map.then_some(file), n))?;
    if !help.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let mut answers = crate::scripthelp::Answers::new();
    let mut last: Vec<u32> = Vec::new();
    for each in help.split(", ") {
        let mut words = each.splitn(4, ' ');
        let first = words.next().and_then(|w| w.parse::<u32>().ok());
        let Some(first) = first else {
            // Still about the number before.
            for n in &last {
                if let Some(a) = answers.get_mut(n) {
                    a.push_str(", ");
                    a.push_str(each);
                }
            }
            continue;
        };
        let rest = each.split_once(' ').map_or("", |(_, rest)| rest);
        let range = match (words.next(), words.next().map(str::parse::<u32>)) {
            (Some("and" | "to"), Some(Ok(last))) => Some(last),
            _ => None,
        };
        let (last_one, told) = match range {
            Some(last) => (last, rest.splitn(3, ' ').nth(2).unwrap_or("")),
            None => (first, rest),
        };
        let told = told.strip_prefix("when ").unwrap_or(told);
        last = (first..=last_one).collect();
        answers.extend(last.iter().map(|&n| (n, told.to_string())));
    }
    answers.entry(0).or_insert_with(|| "not yet".into());
    Some(answers)
}

/// The scripts with a name that other scripts run.
pub fn shared_scripts() -> impl Iterator<Item = (u32, String)> {
    by_hand("script", None)
}

fn by_hand(meaning: &'static str, file: Option<u16>) -> impl Iterator<Item = (u32, String)> {
    let list = table().lists.get(&(meaning, file));
    let list = list.into_iter().flatten();
    list.map(|(n, name)| (*n, (*name).to_string()))
}

/// The names that the text of a script file can have for numbers.
pub fn names(bridge: &Bridge, file: u16) -> Result<Arc<Names>, Error> {
    bridge.cached(&format!("script-names/{file}"), || {
        let mut names = Names::clone(&*shared_names(bridge)?);
        for meaning in ["flag", "variable"] {
            let mut own: BTreeMap<u32, String> = by_hand(meaning, Some(file)).collect();
            own.extend(own_names(bridge, meaning, Some(file)));
            if !own.is_empty() {
                names.extend(meaning, own);
            }
        }
        names.add("character", people(bridge, file)?);
        names.own = Arc::new(scriptcode::commands(bridge));
        Ok(names)
    })
}

/// The flag of an item ball or hidden item, by what it gives and where.
fn item_flags(bridge: &Bridge) -> Result<BTreeMap<u32, String>, Error> {
    let items = tables::enum_values(bridge, "item")?;
    let mut found: BTreeMap<u32, String> = BTreeMap::new();
    for zone in world::zones(bridge)?.iter() {
        let people = scripts::people(bridge, zone.id).unwrap_or_default();
        let signs = scripts::sign_scripts(bridge, zone.id);
        for (id, flag) in people
            .iter()
            .map(|p| (p.script, p.flag))
            .chain(signs.into_iter().map(|id| (id, 0)))
        {
            let Some(it) = crate::fielditems::event_item(bridge, id) else {
                continue;
            };
            let Some(item) = items.get(usize::from(it.item)) else {
                continue;
            };
            let (flag, how) = match it.flag {
                Some(flag) => (flag, "Found hidden"),
                None => (flag, "Picked up"),
            };
            if flag > 0 {
                let name = format!("{how} {item}, {}", zone.place);
                found.entry(flag.into()).or_insert(name);
            }
        }
    }
    // The second Potion of a route is "Potion (2)".
    let mut count: HashMap<String, u32> = HashMap::new();
    for name in found.values_mut() {
        let n = count.entry(name.clone()).or_default();
        *n += 1;
        if let (2.., Some((item, place))) = (*n, name.split_once(", ")) {
            *name = format!("{item} ({n}), {place}");
        }
    }
    Ok(found)
}

/// The second of two with one name gets its number: "Policeman (4)".
fn numbered(named: Vec<(u32, &str)>) -> Vec<(u32, String)> {
    let mut count: HashMap<&str, u32> = HashMap::new();
    for (_, name) in &named {
        *count.entry(name).or_default() += 1;
    }
    let name = |(n, name): (u32, &str)| match count[name] {
        1 => (n, name.to_string()),
        _ => (n, format!("{name} ({n})")),
    };
    named.into_iter().map(name).collect()
}

/// A sound without a name by hand, from its name in the archive: `SE_W063_02`
/// is the second sound of move 63, `SE_FLD_12` the twelfth of the field.
fn sound_name(full: &str, moves: &[String]) -> String {
    let rest = full.trim_start_matches("SEQ_");
    let rest = rest.trim_start_matches("SE_").trim_start_matches("BE_SE_");
    let (group, n) = rest.split_once('_').unwrap_or((rest, ""));
    let n = n.trim_start_matches('0');
    let of_move = group.strip_prefix('W').and_then(|w| w.parse().ok());
    let of_move = of_move.and_then(|w: usize| moves.get(w));
    let group = match (group, of_move) {
        (_, Some(name)) => name,
        ("FLD", _) => "Field",
        ("SYS", _) => "System",
        ("MSCL", _) => "Musical effect",
        _ if full.contains("_BE_SE_") => {
            return format!("Battle effect {}", rest.trim_start_matches('0'))
        }
        _ => "",
    };
    // A word behind the move is Japanese for the sound: the number in the
    // list tells them apart.
    if group.is_empty() || (of_move.is_none() && n.is_empty()) {
        let words = rest.replace('_', " ");
        return words[..1].to_string() + &words[1..].to_lowercase();
    }
    let n = if n.parse::<u16>().is_ok() {
        n
    } else {
        "effect"
    };
    format!("{group} {n}")
}

/// The music, jingles and sounds. Most have the name of the sound archive.
fn sounds(bridge: &Bridge) -> Vec<(u32, String)> {
    let Some(sdat) = bridge.sdat() else {
        return Vec::new();
    };
    let by_hand: BTreeMap<u32, String> = by_hand("sound", None).collect();
    let moves = tables::enum_values(bridge, "move").unwrap_or_default();
    let name = |s: &catalog::SoundInfo| match by_hand.get(&s.index) {
        Some(name) => name.clone(),
        None => sound_name(&s.name, &moves),
    };
    let all = catalog::sounds(&sdat);
    let all: Vec<_> = all.iter().map(|s| (s.index, name(s))).collect();
    numbered(all.iter().map(|(n, name)| (*n, name.as_str())).collect())
}

/// A game look's name.
pub fn look_name(code: u16) -> Option<&'static str> {
    table().looks.get(&code.into()).copied()
}

/// The name of every look that has one: the game's, then over them the
/// names in the mod's overworld.txt (crate::overworld) and the mod's own
/// `look | code | name` lines.
pub fn look_names(bridge: &Bridge) -> HashMap<u32, String> {
    let mut all: HashMap<u32, String> = table()
        .looks
        .iter()
        .map(|(n, name)| (*n, name.to_string()))
        .collect();
    if let Some(project) = bridge.project() {
        for (code, name) in crate::overworld::names(project) {
            all.insert(code.into(), name);
        }
    }
    all.extend(own_names(bridge, "look", None));
    all
}

/// Names a look (an overworld character) for the project. An empty name
/// gives the game's name back.
pub fn set_look_name(bridge: &Bridge, code: u16, name: &str) -> Result<(), Error> {
    let name = name.trim();
    if name.contains(['|', '\n']) {
        return Err(Error::Refused("A name has no |".into()));
    }
    let project = bridge
        .project()
        .ok_or_else(|| Error::Refused("No project is open".into()))?;
    let text = project.script_names().unwrap_or_default();
    let keep = |l: &&str| {
        line(l)
            .is_none_or(|l| (l.0, l.1, number_of("look", l.2)) != ("look", None, Some(code.into())))
    };
    let mut lines: Vec<String> = text.lines().filter(keep).map(String::from).collect();
    if !name.is_empty() {
        lines.push(format!("look | {code} | {name}"));
    }
    lines.sort();
    let text = lines.join("\n") + "\n";
    project
        .write_script_names((!lines.is_empty()).then_some(text.as_str()))
        .map_err(|e| Error::Missing(e.to_string()))?;
    bridge.invalidate();
    Ok(())
}

/// Every look that has a name.
fn looks(bridge: &Bridge) -> Vec<(u32, String)> {
    let names = look_names(bridge);
    let mut all: Vec<_> = names.iter().map(|(n, name)| (*n, name.as_str())).collect();
    all.sort_unstable();
    numbered(all)
}

/// The people of a script file's maps by number, named by how they look.
fn people(bridge: &Bridge, file: u16) -> Result<Vec<(u32, String)>, Error> {
    // None when the maps of the file have different people.
    let mut looks: BTreeMap<u32, Option<u32>> = BTreeMap::new();
    let add = |looks: &mut BTreeMap<u32, Option<u32>>, who: u32, look: u32| {
        let known = looks.entry(who).or_insert(Some(look));
        if *known != Some(look) {
            *known = None;
        }
    };
    let own = |z: &usize| scripts::zone_script_file(bridge, *z).is_ok_and(|(f, _)| f == file);
    let zones = world::zones(bridge)?;
    let mut maps: BTreeSet<usize> = zones.iter().map(|z| z.id).filter(own).collect();
    if maps.is_empty() {
        // A shared file: the maps with an event that runs one of its scripts.
        let uses = scripts::script_uses(bridge)?;
        maps.extend(uses.iter().filter(|u| u.file == file).map(|u| u.zone));
    }
    for zone in maps {
        for p in scripts::people(bridge, zone)? {
            add(&mut looks, p.id.into(), p.look.into());
        }
    }
    // And those that only a script of the file brings in.
    let mut added: BTreeMap<u32, Option<u32>> = BTreeMap::new();
    if let Ok(tree) = scriptfiles::tree_of(bridge, file) {
        each_value(&tree, &mut |found| {
            let Use::Command { op, args } = found else {
                return;
            };
            let Some(help) = scripthelp::help(op).filter(|h| h.name == "AddCharacter") else {
                return;
            };
            let number = |meaning: &str| {
                let is = |a: &scripthelp::ArgHelp| a.meaning.as_deref() == Some(meaning);
                match args.get(help.args.iter().position(is)?) {
                    Some(Value::Num(n)) if !scripttext::is_variable(*n) => Some(*n),
                    _ => None,
                }
            };
            if let (Some(who), Some(look)) = (number("character"), number("look")) {
                if !looks.contains_key(&who) {
                    add(&mut added, who, look);
                }
            }
        });
    }
    let known = look_names(bridge);
    let name = |(who, look): (u32, Option<u32>)| Some((who, known.get(&look?)?.as_str()));
    let mut named: Vec<_> = looks.into_iter().filter_map(name).collect();
    for (who, look) in added {
        named.push(name((who, look)).unwrap_or((who, "Added person")));
    }
    let by_hand = table().lists.get(&("character", Some(file)));
    for (who, name) in by_hand.into_iter().flatten() {
        named.push((*who, name));
    }
    Ok(numbered(named))
}

// The modder's own names.

/// The flag and variable names of the project: `flag | 2500 | name` lines,
/// with the script file before the number for a map's own.
fn own_names(bridge: &Bridge, meaning: &str, file: Option<u16>) -> Vec<(u32, String)> {
    let Some(text) = bridge.project().and_then(|p| p.script_names()) else {
        return Vec::new();
    };
    let lines = text.lines().filter_map(line);
    lines
        .filter(|l| l.0 == meaning && l.1 == file)
        .filter_map(|l| Some((number_of(meaning, l.2)?, l.3.to_string())))
        .collect()
}

/// Names a flag or variable for the project. An empty name gives the game's
/// name back.
pub fn set_name(
    bridge: &Bridge,
    file: u16,
    meaning: &str,
    number: u32,
    name: &str,
) -> Result<(), Error> {
    let wrong = |m: &str| Err(Error::Refused(m.into()));
    let name = name.trim();
    let var = meaning == "variable";
    if !var && meaning != "flag" {
        return wrong("Only flags and variables have names");
    }
    if var && !name.is_empty() && !scripttext::can_name_variable(name) {
        return wrong("A variable's name has only a to z, 0 to 9 and _, and starts with a letter");
    }
    if name.contains(['"', '|', '\n']) {
        return wrong("A name has no \" and no |");
    }
    let known = names(bridge, file)?;
    if known.number(meaning, name).is_some_and(|n| n != number) {
        return wrong("Another one has this name");
    }
    let project = bridge
        .project()
        .ok_or_else(|| Error::Refused("No project is open".into()))?;
    let map = if var { MAP_VARS } else { MAP_FLAGS };
    let file = map.contains(&number).then_some(file);
    let text = project.script_names().unwrap_or_default();
    let keep = |l: &&str| {
        line(l).is_none_or(|l| (l.0, l.1, number_of(meaning, l.2)) != (meaning, file, Some(number)))
    };
    let mut lines: Vec<String> = text.lines().filter(keep).map(String::from).collect();
    if !name.is_empty() {
        let number = if var {
            format!("{number:04x}")
        } else {
            number.to_string()
        };
        let key = file.map_or(number.clone(), |f| format!("{f}:{number}"));
        lines.push(format!("{meaning} | {key} | {name}"));
    }
    lines.sort();
    let text = lines.join("\n") + "\n";
    project
        .write_script_names((!lines.is_empty()).then_some(text.as_str()))
        .map_err(|e| Error::Missing(e.to_string()))?;
    bridge.invalidate();
    Ok(())
}

// What the editor shows about them.

/// A flag or variable to pick.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Named {
    pub number: u32,
    pub name: String,
    /// What its numbers mean, or when the game clears it.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub help: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct NameLists {
    pub flags: Vec<Named>,
    pub variables: Vec<Named>,
    pub people: Vec<Named>,
    pub scripts: Vec<Named>,
    pub subway: Vec<Named>,
    /// The commands that the mod adds.
    pub commands: Vec<Help>,
    pub looks: Vec<Named>,
    pub sounds: Vec<Named>,
    /// Nothing uses these: for something new.
    pub free_flags: Vec<u32>,
    pub free_variables: Vec<u32>,
}

/// Everything a script file has names for.
pub fn lists(bridge: &Bridge, file: u16) -> Result<NameLists, Error> {
    let names = names(bridge, file)?;
    let list = |meaning: &str| -> Vec<Named> {
        let all = names.all(meaning).into_iter();
        all.map(|(number, name)| Named {
            number,
            name,
            help: help(meaning, file, number),
        })
        .collect()
    };
    let (flags, variables) = (used(bridge, "flag")?, used(bridge, "variable")?);
    let free = |meaning: &str, range: RangeInclusive<u32>, used: &HashSet<u32>| {
        let is = |n: &u32| !used.contains(n) && names.name(meaning, *n).is_none();
        range.filter(is).collect()
    };
    Ok(NameLists {
        flags: list("flag"),
        variables: list("variable"),
        people: list("character"),
        scripts: list("script"),
        subway: list("subway"),
        commands: names.own.all().to_vec(),
        looks: list("look"),
        sounds: list("sound"),
        free_flags: free("flag", FREE_FLAGS, &flags),
        free_variables: free("variable", FREE_VARS, &variables),
    })
}

fn help(meaning: &str, file: u16, n: u32) -> String {
    let map = match meaning {
        "flag" => MAP_FLAGS,
        "variable" => MAP_VARS,
        _ => return String::new(),
    }
    .contains(&n);
    let told = table().help.get(&(map.then_some(file), n));
    let when = if map {
        "Cleared when a map is entered"
    } else if meaning == "flag" && DAILY_FLAGS.contains(&n) {
        "Cleared each day"
    } else if meaning == "flag" && TRAINER_FLAGS.contains(&n) {
        "On when a trainer is beaten"
    } else {
        ""
    };
    let parts = told.copied().into_iter().chain([when]);
    let parts: Vec<_> = parts.filter(|p| !p.is_empty()).collect();
    parts.join(". ")
}

/// One place that uses a flag or variable.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct NameUse {
    /// The script file, or none for a person that the flag hides.
    pub file: Option<u16>,
    /// The script or sub, or the person.
    pub part: String,
    pub zone: Option<usize>,
    /// Whether it changes it: otherwise it is only read.
    pub writes: bool,
}

type Uses = HashMap<(&'static str, u32), Vec<NameUse>>;

/// The map that each `RunOnArrival` of a file is for, in the order of the
/// text: where the next warp goes, through the branches it is in.
pub(crate) fn arrivals_in(file: u16, tree: &Tree) -> Vec<(Option<u32>, Option<u32>)> {
    type Found = Vec<(Option<u32>, Option<u32>)>;
    /// `open` are the ones that still look for their warp.
    fn walk(body: &[Stmt], open: &mut Vec<usize>, out: &mut Found) {
        for s in body {
            if let What::Command { op, args } = &s.what {
                let Some(help) = scripthelp::help(*op) else {
                    continue;
                };
                let number = |meaning: &str| {
                    let is = |a: &scripthelp::ArgHelp| a.meaning.as_deref() == Some(meaning);
                    match args.get(help.args.iter().position(is)?) {
                        Some(Value::Num(n)) if !scripttext::is_variable(*n) => Some(*n),
                        _ => None,
                    }
                };
                if help.name == "RunOnArrival" {
                    open.push(out.len());
                    out.push((number("arrival"), None));
                } else if help.name.starts_with("Warp") {
                    if let Some(zone) = number("zone") {
                        open.drain(..).for_each(|i| out[i].1 = Some(zone));
                    }
                }
            }
            let before = open.clone();
            for b in s.what.blocks() {
                let mut inside = before.clone();
                walk(b, &mut inside, out);
                open.extend(inside.into_iter().filter(|i| !before.contains(i)));
            }
            open.retain(|&i| out[i].1.is_none());
        }
    }
    let mut out = Found::new();
    for part in &tree.parts {
        if let Part::Code { body, .. } = part {
            walk(body, &mut Vec::new(), &mut out);
        }
    }
    // The player can walk to the next map, which no command says.
    let walked = table().lists.get(&("arrival", Some(file)));
    for (n, zone) in &mut out {
        let by_hand = walked.into_iter().flatten().find(|w| Some(w.0) == *n);
        *zone = zone.or_else(|| by_hand?.1.parse().ok());
    }
    out
}

/// The scripts that another script picks for when the next map opens, with
/// the map it is left from.
pub(crate) fn arrivals(bridge: &Bridge) -> Result<Arc<Vec<ScriptUse>>, Error> {
    bridge.cached("script-arrivals", || {
        let mut out: Vec<ScriptUse> = Vec::new();
        for f in scriptfiles::list(bridge)? {
            let Ok(tree) = scriptfiles::tree_of(bridge, f.file) else {
                continue;
            };
            for (script, zone) in arrivals_in(f.file, &tree) {
                let Some(script) = script else {
                    continue;
                };
                // Without a warp the same map opens again.
                let from = f.zones.first().copied();
                let Some(to) = zone.map(|z| z as usize).or(from) else {
                    continue;
                };
                let Some((file, _, index)) = scripts::locate(bridge, to, script as u16)? else {
                    continue;
                };
                let one = ScriptUse {
                    file,
                    script: index,
                    kind: "arrival".into(),
                    zone: from.unwrap_or(to),
                    index: 0,
                    person: None,
                };
                if !out.contains(&one) {
                    out.push(one);
                }
            }
        }
        Ok(out)
    })
}

/// Every use of a flag or saved variable in the scripts and events.
fn all_uses(bridge: &Bridge) -> Result<Arc<Uses>, Error> {
    bridge.cached("script-name-uses", || {
        let mut uses: HashMap<(&'static str, u32), BTreeSet<NameUse>> = HashMap::new();
        for f in scriptfiles::list(bridge)? {
            let Ok(tree) = scriptfiles::tree_of(bridge, f.file) else {
                continue;
            };
            for part in &tree.parts {
                let Part::Code { name, body, .. } = part else {
                    continue;
                };
                let mut add = |meaning: &'static str, n: u32, writes: bool| {
                    uses.entry((meaning, n)).or_default().insert(NameUse {
                        file: Some(f.file),
                        part: name.clone(),
                        zone: f.zones.first().copied(),
                        writes,
                    });
                };
                each_stmt(body, &mut |u| uses_of(&u, &mut add));
            }
        }
        let looks = look_names(bridge);
        for zone in world::zones(bridge)?.iter() {
            for p in scripts::people(bridge, zone.id).unwrap_or_default() {
                if p.flag > 0 {
                    let name = looks.get(&p.look.into()).map(String::as_str);
                    uses.entry(("flag", p.flag.into()))
                        .or_default()
                        .insert(NameUse {
                            file: None,
                            part: name.unwrap_or("Someone").into(),
                            zone: Some(zone.id),
                            writes: false,
                        });
                }
            }
        }
        Ok(uses
            .into_iter()
            .map(|(k, v)| (k, v.into_iter().collect()))
            .collect())
    })
}

fn used(bridge: &Bridge, meaning: &str) -> Result<HashSet<u32>, Error> {
    let uses = all_uses(bridge)?;
    let keys = uses.keys().filter(|(m, _)| *m == meaning);
    Ok(keys.map(|(_, n)| *n).collect())
}

/// A flag with its name and every place that uses it.
#[derive(Debug, Clone, Serialize)]
pub struct Flag {
    #[serde(flatten)]
    pub named: Named,
    pub uses: Vec<NameUse>,
}

/// The flags scripts and people use or that have a name, and the free ones.
/// A flag a map clears means something else on each map, so it has no name
/// here.
pub fn flags(bridge: &Bridge) -> Result<(Vec<Flag>, Vec<u32>), Error> {
    // No file's own names: any past the last one.
    let lists = lists(bridge, u16::MAX)?;
    let uses = all_uses(bridge)?;
    let mut out: BTreeMap<u32, Flag> = BTreeMap::new();
    for named in lists.flags {
        let uses = Vec::new();
        out.insert(named.number, Flag { named, uses });
    }
    for ((_, n), list) in uses.iter().filter(|((m, _), _)| *m == "flag") {
        out.entry(*n)
            .or_insert_with(|| Flag {
                named: Named {
                    number: *n,
                    name: String::new(),
                    help: help("flag", u16::MAX, *n),
                },
                uses: Vec::new(),
            })
            .uses = list.clone();
    }
    Ok((out.into_values().collect(), lists.free_flags))
}

/// Names a flag or variable (`set_name`), and gives scripts that are open
/// with the new name: file and text. One that does not read stays as it is.
pub fn rename(
    bridge: &Bridge,
    file: u16,
    meaning: &str,
    number: u32,
    name: &str,
    texts: Vec<(u16, String)>,
) -> Result<Vec<String>, Error> {
    let mut open = Vec::new();
    for (file, text) in texts {
        let tree = scripttext::parse(&text, &*names(bridge, file)?);
        open.push((file, text, tree.ok()));
    }
    set_name(bridge, file, meaning, number, name)?;
    let again = |(file, text, tree): (u16, String, Option<(Tree, _)>)| match tree {
        Some((tree, _)) => Ok(scripttext::print(&tree, &*names(bridge, file)?).text),
        None => Ok(text),
    };
    open.into_iter().map(again).collect()
}

/// Where a flag or saved variable is used.
pub fn uses(bridge: &Bridge, file: u16, meaning: &str, number: u32) -> Result<Vec<NameUse>, Error> {
    let map = match meaning {
        "flag" => MAP_FLAGS,
        _ => MAP_VARS,
    }
    .contains(&number);
    let all = all_uses(bridge)?;
    let found = ["flag", "variable"]
        .into_iter()
        .find(|m| *m == meaning)
        .and_then(|m| all.get(&(m, number)));
    let found = found.into_iter().flatten();
    Ok(found
        .filter(|u| !map || u.file == Some(file))
        .cloned()
        .collect())
}

/// A statement with values in it.
enum Use<'a> {
    Command { op: u16, args: &'a [Value] },
    Run { script: u16, args: &'a [Value] },
    Test(&'a Test),
    Switch(u16),
}

fn each_value(tree: &Tree, f: &mut dyn FnMut(Use)) {
    for part in &tree.parts {
        if let Part::Code { body, .. } = part {
            each_stmt(body, f);
        }
    }
}

fn each_stmt(body: &[Stmt], f: &mut dyn FnMut(Use)) {
    for s in body {
        match &s.what {
            What::Command { op, args } => f(Use::Command { op: *op, args }),
            What::Run { script, args } => f(Use::Run {
                script: *script,
                args,
            }),
            What::If { test, .. } | What::While { test, .. } => f(Use::Test(test)),
            What::Switch { var, .. } => f(Use::Switch(*var)),
            _ => {}
        }
        for b in s.what.blocks() {
            each_stmt(b, f);
        }
    }
}

fn uses_of(u: &Use, add: &mut dyn FnMut(&'static str, u32, bool)) {
    use crate::scripttree::Side;
    let saved = |n: u32| (0x4000..0x8000).contains(&n);
    match u {
        Use::Command { op, args } => {
            let Some(help) = scripthelp::help(*op) else {
                return;
            };
            let reads_flag = help.name == "GetFlag";
            for (i, (value, arg)) in args.iter().zip(&help.args).enumerate() {
                let Value::Num(n) = *value else { continue };
                if saved(n) && scripttext::takes_variable(arg.kind) {
                    add("variable", n, help.result() == Some(i) || i == 0);
                } else if arg.meaning.as_deref() == Some("flag") && !scripttext::is_variable(n) {
                    add("flag", n, !reads_flag);
                }
            }
        }
        Use::Run { script, args } => {
            let known = scripthelp::shared(*script).map_or(&[][..], |h| &h.args);
            for (i, value) in args.iter().enumerate() {
                let Value::Num(n) = *value else { continue };
                let meaning = known.get(i).and_then(|a| a.meaning.as_deref());
                if saved(n) {
                    add("variable", n, false);
                } else if meaning == Some("flag") {
                    add("flag", n, true);
                }
            }
        }
        Use::Switch(var) if saved((*var).into()) => add("variable", (*var).into(), false),
        Use::Switch(_) => {}
        Use::Test(Test::Compare { left, right, .. }) => {
            for side in [left, right] {
                match side {
                    Side::Var(n) if saved((*n).into()) => add("variable", (*n).into(), false),
                    _ => {}
                }
            }
        }
        Use::Test(Test::Flag { flag, .. }) => {
            let n = u32::from(*flag);
            if saved(n) {
                add("variable", n, false);
            } else if !scripttext::is_variable(n) {
                add("flag", n, false);
            }
        }
        Use::Test(Test::And { left, right } | Test::Or { left, right }) => {
            uses_of(&Use::Test(left), add);
            uses_of(&Use::Test(right), add);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(steps: &[(&str, u16)]) -> String {
        let number = |s: &str| scripttext::step_number(s).unwrap();
        let steps: Vec<_> = steps.iter().map(|(s, n)| (number(s), *n)).collect();
        moves_name(steps.into_iter())
    }

    #[test]
    fn lists_are_named_by_their_steps() {
        assert_eq!(named(&[("WalkUp8F", 3)]), "walk_up_3");
        assert_eq!(named(&[("WalkUp8F", 1), ("WalkUp8F", 2)]), "walk_up_3");
        assert_eq!(
            named(&[("WalkDown8F", 4), ("WalkLeft8F", 2), ("WalkInPlaceUp8F", 1)]),
            "walk_down_4_left_2_turn_up"
        );
        assert_eq!(named(&[("WalkDown16F", 1)]), "slow_walk_down");
        assert_eq!(named(&[("Wait8F", 3), ("FaceLeft", 1)]), "face_left");
        assert_eq!(named(&[("Wait8F", 3)]), "wait");
        assert_eq!(named(&[]), "no_steps");
        let turns = ["FaceUp", "FaceLeft", "FaceDown", "FaceRight", "FaceUp"];
        assert_eq!(
            named(&turns.map(|t| (t, 1))),
            "face_up_left_down_right_and_on"
        );
    }

    #[test]
    fn the_second_of_a_name_has_a_letter() {
        let taken = ["walk_up", "walk_up_b"];
        assert_eq!(lettered("walk_up", |n| taken.contains(&n)), "walk_up_c");
        let up = [(scripttext::step_number("WalkUp8F").unwrap(), 1)];
        assert!(named_by_steps("walk_up", up.into_iter()));
        assert!(named_by_steps("walk_up_c", up.into_iter()));
        assert!(!named_by_steps("walk_up_2", up.into_iter()));
        assert!(!named_by_steps("guard", up.into_iter()));
    }

    /// Every line of the table is right, and no name stands for two things.
    #[test]
    fn the_table_reads() {
        let mut seen = HashSet::new();
        for text in include_str!("script_names.txt").lines() {
            if text.is_empty() || text.starts_with('#') {
                continue;
            }
            let (meaning, file, number, name, _) = line(text).unwrap_or_else(|| panic!("{text}"));
            assert!(!name.is_empty() && !name.contains('"'), "{text}");
            match meaning {
                "sub" => {
                    assert!(u64::from_str_radix(number, 16).is_ok(), "{text}");
                    assert!(scripttext::check_name(name).is_ok(), "{text}");
                    assert!(seen.insert((meaning, file, number.to_string())), "{text}");
                    continue;
                }
                "look" => assert!(seen.insert((meaning, file, number.to_string())), "{text}"),
                _ => assert!(MEANINGS.contains(&meaning), "{text}"),
            }
            let n = number_of(meaning, number).unwrap_or_else(|| panic!("{text}"));
            if meaning == "variable" {
                assert!(scripttext::can_name_variable(name), "{text}");
                assert_eq!(MAP_VARS.contains(&n), file.is_some(), "{text}");
            }
            if meaning == "flag" {
                assert_eq!(MAP_FLAGS.contains(&n), file.is_some(), "{text}");
            }
            if meaning != "look" {
                assert!(seen.insert((meaning, file, name.to_lowercase())), "{text}");
            }
        }
    }
}
