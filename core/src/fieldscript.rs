//! The game's field scripts (a/0/5/7) as instructions with labels: the form
//! the script editor's text and blocks are both made from
//! (docs/script-editor.md).
//!
//! A file is `u32` distances, one per script, each counted from the end of
//! its own field, then `u16` 0xFD13, then the code. A command is a `u16`
//! number and its arguments (`script_commands.json`). The jumps (30, 31) and
//! calls (4, 32) hold a distance to code, 100 one to a movement list and 459
//! one to a warp list, each counted from the end of the command. Here every
//! distance is a label, so commands can be added or removed anywhere.
//!
//! The lists start on a multiple of 4, as the game reads their halfwords in
//! place, and a file's size is a multiple of 4: `encode` adds the zero bytes
//! for both, and `decode` leaves them out. A command after a `Return` inside a
//! block is never reached either, but a jump goes over it, so it is read as a
//! command (the compiler closed the block there). Other bytes no script reaches are
//! kept as they are, so every file of the game reads back byte for byte.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

/// The archive of the field scripts.
pub const ARCHIVE: u16 = 57;

const COMMANDS: &str = include_str!("script_commands.json");
/// A command of a mod (eidos API v7): `u16 1000 |
/// u16 L | u32 key | u16 arg[(L - 4) / 2]`. The key names the command; the
/// arguments are read as the game reads a value.
pub const OP_MOD_COMMAND: u16 = 1000;
/// Whether a loaded mod has a command: `u16 1001 | u32 key | u16 var`.
pub const OP_HAS_COMMAND: u16 = 1001;
/// The most arguments of a command of a mod.
pub const MOD_ARGS: usize = 32;
const HEADER_END: u16 = 0xFD13;
/// The movement action that ends a list.
pub const STEPS_END: u16 = 0xFE;
const WARPS_END: u16 = 0xFFFF;
const ALIGN: usize = 4;

const OP_HALT: u16 = 2;
const OP_CALL: u16 = 4;
const OP_RETURN: u16 = 5;
const OP_CHANGE_SCRIPT: u16 = 27;
const OP_END: u16 = 29;
const OP_JUMP: u16 = 30;
const OP_IF_JUMP: u16 = 31;
const OP_IF_CALL: u16 = 32;
const OP_WARP_LIST: u16 = 459;

/// What an argument is in the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// A number, or a variable read for its value.
    Value,
    /// A variable the command uses, usually for its result.
    Var,
    U8,
    U16,
    U32,
    /// A distance to code.
    Code,
    /// A distance to a movement or warp list.
    Data,
}

impl Kind {
    fn size(self) -> usize {
        match self {
            Kind::U8 => 1,
            Kind::Value | Kind::Var | Kind::U16 => 2,
            Kind::U32 | Kind::Code | Kind::Data => 4,
        }
    }
}

/// A command of the game, as `tools/script-commands.py` read it from aletheia.
#[derive(Debug, Clone, Deserialize)]
pub struct CommandInfo {
    pub op: u16,
    pub name: String,
    /// The arguments in the order the game reads them; the name is the
    /// source's, when it has one.
    pub args: Vec<(Option<String>, Kind)>,
}

impl CommandInfo {
    /// The bytes of the arguments.
    pub fn size(&self) -> usize {
        self.args.iter().map(|(_, k)| k.size()).sum()
    }
}

/// The 609 places of the game's command table, `None` for the nine empty ones.
pub fn commands() -> &'static [Option<CommandInfo>] {
    static LIST: OnceLock<Vec<Option<CommandInfo>>> = OnceLock::new();
    LIST.get_or_init(|| serde_json::from_str(COMMANDS).expect("script_commands.json"))
}

/// The command of a number.
pub fn command(op: u16) -> Option<&'static CommandInfo> {
    static MOD: OnceLock<[CommandInfo; 2]> = OnceLock::new();
    let key = || (Some("key".to_string()), Kind::U32);
    let of_mods = || {
        [
            CommandInfo {
                op: OP_MOD_COMMAND,
                name: "ModCommand".into(),
                args: vec![key()],
            },
            CommandInfo {
                op: OP_HAS_COMMAND,
                name: "HasCommand".into(),
                args: vec![key(), (Some("var".into()), Kind::Var)],
            },
        ]
    };
    match op {
        OP_MOD_COMMAND | OP_HAS_COMMAND => MOD
            .get_or_init(of_mods)
            .get(usize::from(op - OP_MOD_COMMAND)),
        _ => commands().get(op as usize)?.as_ref(),
    }
}

/// A place in a file, numbered in file order by `decode`.
pub type Label = u32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arg {
    Num(u32),
    At(Label),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    /// Names the place of the next item. `list`: a movement or warp list
    /// starts here.
    Label {
        id: Label,
        list: bool,
    },
    Command {
        op: u16,
        args: Vec<Arg>,
    },
    /// One entry of a movement list; `STEPS_END` ends it.
    Step {
        action: u16,
        count: u16,
    },
    /// One entry of a warp list: menu message, zone, x, y, z.
    Warp([u16; 5]),
    WarpsEnd,
    /// Bytes no script reaches.
    Bytes(Vec<u8>),
}

impl Item {
    fn size(&self) -> usize {
        match self {
            Item::Label { .. } => 0,
            // The length, the key and the arguments.
            Item::Command {
                op: OP_MOD_COMMAND,
                args,
            } => 8 + 2 * args.len().saturating_sub(1),
            Item::Command { op, .. } => 2 + command(*op).map_or(0, CommandInfo::size),
            Item::Step { .. } => 4,
            Item::Warp(_) => 10,
            Item::WarpsEnd => 2,
            Item::Bytes(b) => b.len(),
        }
    }
}

/// A script file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Script {
    /// Where each script starts. Script `n` of a zone is entry `n - 1`.
    pub entries: Vec<Label>,
    pub items: Vec<Item>,
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes([*b.get(at)?, *b.get(at + 1)?]))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// The place `distance` bytes after `from`.
fn target(from: usize, distance: u32) -> Option<usize> {
    from.checked_add_signed(distance as i32 as isize)
}

/// Whether running goes on to the next command.
fn falls_through(op: u16) -> bool {
    !matches!(
        op,
        OP_HALT | OP_RETURN | OP_CHANGE_SCRIPT | OP_END | OP_JUMP
    )
}

/// Whether a script file runs a command of a mod or asks for one.
pub fn uses_mod_commands(b: &[u8]) -> bool {
    decode(b).is_ok_and(|s| {
        s.items.iter().any(|i| {
            matches!(
                i,
                Item::Command {
                    op: OP_MOD_COMMAND | OP_HAS_COMMAND,
                    ..
                }
            )
        })
    })
}

/// Whether an archive member is a script file (the others are the zones'
/// side tables).
pub fn is_script(b: &[u8]) -> bool {
    entry_places(b).is_some()
}

/// The places the header names, and where the code starts.
fn entry_places(b: &[u8]) -> Option<(Vec<usize>, usize)> {
    let mut entries = Vec::new();
    for at in (0..).step_by(4) {
        if u16_at(b, at)? == HEADER_END {
            return Some((entries, at + 2));
        }
        entries.push(target(at + 4, u32_at(b, at)?)?);
    }
    None
}

/// The items found so far, by place, and the places that need a label.
#[derive(Default, Clone)]
struct Found {
    items: BTreeMap<usize, Item>,
    /// Place: whether a list starts there.
    labels: BTreeMap<usize, bool>,
    /// Where scripts and subs start.
    starts: BTreeSet<usize>,
}

impl Found {
    /// Reads one path of commands from `at`; returns the places it jumps to
    /// and the lists it uses (with the command that uses them).
    fn path(
        &mut self,
        b: &[u8],
        mut at: usize,
        todo: &mut Vec<usize>,
        lists: &mut Vec<(usize, u16)>,
    ) -> Result<(), String> {
        while !self.items.contains_key(&at) {
            let short = || format!("the script runs past the end of the file at {at:#x}");
            let op = u16_at(b, at).ok_or_else(short)?;
            if op == OP_MOD_COMMAND {
                let length = u16_at(b, at + 2).ok_or_else(short)? as usize;
                let count = length.wrapping_sub(4) / 2;
                if length < 4 || !length.is_multiple_of(2) || count > MOD_ARGS {
                    return Err(format!("a command of a mod at {at:#x} has length {length}"));
                }
                let mut args = vec![Arg::Num(u32_at(b, at + 4).ok_or_else(short)?)];
                for i in 0..count {
                    let n = u16_at(b, at + 8 + 2 * i).ok_or_else(short)?;
                    args.push(Arg::Num(n.into()));
                }
                self.items.insert(at, Item::Command { op, args });
                at += 4 + length;
                continue;
            }
            let info = command(op).ok_or_else(|| format!("no command {op} (at {at:#x})"))?;
            let end = at + 2 + info.size();
            let mut pos = at + 2;
            let mut args = Vec::with_capacity(info.args.len());
            for &(_, kind) in &info.args {
                let n = match kind.size() {
                    1 => b.get(pos).map(|&v| u32::from(v)),
                    2 => u16_at(b, pos).map(u32::from),
                    _ => u32_at(b, pos),
                }
                .ok_or_else(short)?;
                pos += kind.size();
                if !matches!(kind, Kind::Code | Kind::Data) {
                    args.push(Arg::Num(n));
                    continue;
                }
                let place = target(end, n)
                    .filter(|&p| p < b.len())
                    .ok_or_else(|| format!("command {op} at {at:#x} points outside the file"))?;
                // The label's number is set once every place is known.
                args.push(Arg::At(place as u32));
                let list = self.labels.entry(place).or_default();
                if kind == Kind::Data {
                    *list = true;
                    lists.push((place, op));
                } else {
                    todo.push(place);
                    if matches!(op, OP_CALL | OP_IF_CALL) {
                        self.starts.insert(place);
                    }
                }
            }
            self.items.insert(at, Item::Command { op, args });
            if !falls_through(op) {
                break;
            }
            at = end;
        }
        Ok(())
    }

    /// The first place that no path reached, but that a jump of the same
    /// script goes over.
    fn jumped_over(&self, tried: &BTreeSet<usize>) -> Option<usize> {
        let ends = self.starts.iter().skip(1).copied().chain([usize::MAX]);
        self.starts.iter().zip(ends).find_map(|(&start, end)| {
            let (mut at, mut far) = (start, start);
            // No script has a list in its middle.
            while at < end && self.labels.get(&at) != Some(&true) {
                let Some(item) = self.items.get(&at) else {
                    return (at < far && !tried.contains(&at)).then_some(at);
                };
                if let Item::Command { op, args } = item {
                    if let (OP_JUMP | OP_IF_JUMP, Some(Arg::At(to))) = (*op, args.last()) {
                        far = far.max(*to as usize);
                    }
                }
                at += item.size();
            }
            None
        })
    }

    /// Whether no two items share a byte, and no command goes on into a list.
    fn apart(&self) -> bool {
        let next = self.items.keys().skip(1);
        let mut pairs = self.items.iter().zip(next);
        pairs.all(|((at, item), next)| {
            let end = at + item.size();
            let goes_on = matches!(item, Item::Command { op, .. } if falls_through(*op));
            let list = end.next_multiple_of(ALIGN) == *next && self.labels.get(next) == Some(&true);
            end <= *next && !(goes_on && list)
        })
    }

    /// Reads a movement or warp list.
    fn list(&mut self, b: &[u8], mut at: usize, op: u16) -> Result<(), String> {
        let start = at;
        while !self.items.contains_key(&at) {
            let short = || format!("the list at {start:#x} has no end");
            let first = u16_at(b, at).ok_or_else(short)?;
            let item = if op != OP_WARP_LIST {
                Item::Step {
                    action: first,
                    count: u16_at(b, at + 2).ok_or_else(short)?,
                }
            } else if first == WARPS_END {
                Item::WarpsEnd
            } else {
                let mut row = [0; 5];
                for (k, v) in row.iter_mut().enumerate() {
                    *v = u16_at(b, at + 2 * k).ok_or_else(short)?;
                }
                Item::Warp(row)
            };
            let last = matches!(
                item,
                Item::WarpsEnd
                    | Item::Step {
                        action: STEPS_END,
                        ..
                    }
            );
            let size = item.size();
            self.items.insert(at, item);
            if last {
                break;
            }
            at += size;
        }
        Ok(())
    }
}

/// Drops the zero bytes `encode` puts back before a multiple of 4.
fn drop_padding(run: &[u8]) -> &[u8] {
    let zeros = run.iter().rev().take_while(|&&v| v == 0).count();
    &run[..run.len() - zeros.min(ALIGN - 1)]
}

/// Reads a script file.
pub fn decode(b: &[u8]) -> Result<Script, String> {
    let (entries, base) = entry_places(b).ok_or("not a script file")?;
    let mut found = Found::default();
    let mut lists = Vec::new();
    let mut todo = entries.clone();
    for &e in &entries {
        found.labels.entry(e).or_default();
    }
    found.starts.extend(&entries);
    while let Some(at) = todo.pop() {
        found.path(b, at, &mut todo, &mut lists)?;
    }
    for (at, op) in lists.drain(..) {
        found.list(b, at, op)?;
    }
    let mut tried = BTreeSet::new();
    while let Some(at) = found.jumped_over(&tried) {
        tried.insert(at);
        let mut more = found.clone();
        let mut todo = vec![at];
        let mut read = Ok(());
        while let (Ok(()), Some(at)) = (&read, todo.pop()) {
            read = more.path(b, at, &mut todo, &mut lists);
        }
        for (at, op) in lists.drain(..) {
            read = read.and_then(|()| more.list(b, at, op));
        }
        // What does not read as commands stays bytes.
        if read.is_ok() && more.apart() {
            found = more;
        }
    }

    let number: BTreeMap<usize, Label> = found.labels.keys().copied().zip(0..).collect();
    let mut items = Vec::new();
    let mut at = base;
    while at < b.len() {
        if let Some(&list) = found.labels.get(&at) {
            items.push(Item::Label {
                id: number[&at],
                list,
            });
        }
        // The next item, or the bytes up to it.
        let next = match found.items.remove(&at) {
            Some(mut item) => {
                if let Item::Command { args, .. } = &mut item {
                    for a in args {
                        if let Arg::At(place) = a {
                            *place = number[&(*place as usize)];
                        }
                    }
                }
                let next = at + item.size();
                items.push(item);
                next
            }
            None => {
                let next = found.items.keys().next().copied().unwrap_or(b.len());
                let padded = next == b.len() || found.labels.get(&next) == Some(&true);
                let run = &b[at..next];
                let run = if padded && next % ALIGN == 0 {
                    drop_padding(run)
                } else {
                    run
                };
                if !run.is_empty() {
                    items.push(Item::Bytes(run.to_vec()));
                }
                next
            }
        };
        if found.items.range(..next).next().is_some() {
            return Err(format!("two commands share the bytes before {next:#x}"));
        }
        at = next;
    }
    Ok(Script {
        entries: entries.iter().map(|e| number[e]).collect(),
        items,
    })
}

/// The zero bytes from `at` to a multiple of 4.
fn padding(at: usize) -> usize {
    at.next_multiple_of(ALIGN) - at
}

/// Writes a script file.
pub fn encode(s: &Script) -> Result<Vec<u8>, String> {
    let base = 4 * s.entries.len() + 2;
    let mut places = BTreeMap::new();
    let mut at = base;
    for item in &s.items {
        if let Item::Label { id, list } = item {
            if *list {
                at += padding(at);
            }
            if places.insert(*id, at).is_some() {
                return Err(format!("label {id} is there twice"));
            }
        }
        at += item.size();
    }
    let distance = |from: usize, to: Label| -> Result<[u8; 4], String> {
        let to = *places.get(&to).ok_or(format!("no label {to}"))?;
        Ok((to as i64 - from as i64).to_le_bytes()[..4]
            .try_into()
            .expect("four bytes"))
    };

    let mut b = Vec::with_capacity(at + ALIGN);
    for &e in &s.entries {
        let from = b.len() + 4;
        b.extend(distance(from, e)?);
    }
    b.extend(HEADER_END.to_le_bytes());
    for item in &s.items {
        match item {
            Item::Label { list, .. } => {
                if *list {
                    b.resize(b.len() + padding(b.len()), 0);
                }
            }
            Item::Command {
                op: OP_MOD_COMMAND,
                args,
            } => {
                let numbers: Option<Vec<u32>> = args
                    .iter()
                    .map(|a| match a {
                        Arg::Num(n) => Some(*n),
                        Arg::At(_) => None,
                    })
                    .collect();
                let Some((key, values)) = numbers.as_deref().and_then(<[u32]>::split_first) else {
                    return Err("a command of a mod has no key".into());
                };
                if values.len() > MOD_ARGS || values.iter().any(|v| v >> 16 != 0) {
                    return Err("a command of a mod has a wrong argument".into());
                }
                b.extend(OP_MOD_COMMAND.to_le_bytes());
                b.extend((4 + 2 * values.len() as u16).to_le_bytes());
                b.extend(key.to_le_bytes());
                values
                    .iter()
                    .for_each(|&v| b.extend((v as u16).to_le_bytes()));
            }
            Item::Command { op, args } => {
                let info = command(*op).ok_or(format!("no command {op}"))?;
                if args.len() != info.args.len() {
                    return Err(format!(
                        "{} takes {} arguments, not {}",
                        info.name,
                        info.args.len(),
                        args.len()
                    ));
                }
                let end = b.len() + item.size();
                b.extend(op.to_le_bytes());
                for (arg, &(_, kind)) in args.iter().zip(&info.args) {
                    let bytes = match (*arg, kind) {
                        (Arg::At(to), Kind::Code | Kind::Data) => distance(end, to)?,
                        (
                            Arg::Num(n),
                            Kind::Value | Kind::Var | Kind::U8 | Kind::U16 | Kind::U32,
                        ) => {
                            let bits = 8 * kind.size() as u32;
                            if bits < 32 && n >> bits != 0 {
                                return Err(format!(
                                    "{n} does not fit an argument of {}",
                                    info.name
                                ));
                            }
                            n.to_le_bytes()
                        }
                        _ => return Err(format!("{} has a wrong argument", info.name)),
                    };
                    b.extend(&bytes[..kind.size()]);
                }
            }
            Item::Step { action, count } => {
                b.extend(action.to_le_bytes());
                b.extend(count.to_le_bytes());
            }
            Item::Warp(row) => row.iter().for_each(|v| b.extend(v.to_le_bytes())),
            Item::WarpsEnd => b.extend(WARPS_END.to_le_bytes()),
            Item::Bytes(run) => b.extend(run),
        }
    }
    b.resize(b.len() + padding(b.len()), 0);
    Ok(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmd(op: u16, args: &[Arg]) -> Item {
        Item::Command {
            op,
            args: args.to_vec(),
        }
    }

    /// Script 1 moves character 1 if flag 5 is set, then ends.
    fn sample() -> Script {
        let label = |id, list| Item::Label { id, list };
        Script {
            entries: vec![0],
            items: vec![
                label(0, false),
                cmd(16, &[Arg::Num(5)]),
                cmd(31, &[Arg::Num(255), Arg::At(1)]),
                cmd(100, &[Arg::Num(1), Arg::At(2)]),
                label(1, false),
                cmd(2, &[]),
                label(2, true),
                Item::Step {
                    action: 12,
                    count: 3,
                },
                Item::Step {
                    action: STEPS_END,
                    count: 0,
                },
            ],
        }
    }

    #[test]
    fn reads_back() {
        let s = sample();
        let b = encode(&s).unwrap();
        assert_eq!(decode(&b).unwrap(), s);
        assert_eq!(encode(&decode(&b).unwrap()).unwrap(), b);
    }

    #[test]
    fn lists_stay_aligned() {
        // BufferPlayerName is 3 bytes long, so everything after it moves by 3.
        let mut s = sample();
        for _ in 0..4 {
            s.items.insert(1, cmd(76, &[Arg::Num(0)]));
            let b = encode(&s).unwrap();
            assert_eq!(b.len() % 4, 0);
            let list = b.windows(4).position(|w| w == [12, 0, 3, 0]).unwrap();
            assert_eq!(list % 4, 0);
            assert_eq!(decode(&b).unwrap(), s);
        }
    }

    #[test]
    fn mistakes_are_named() {
        let with = |item| {
            let mut s = sample();
            s.items.insert(1, item);
            encode(&s).unwrap_err()
        };
        assert_eq!(with(cmd(30, &[Arg::At(9)])), "no label 9");
        assert!(with(cmd(76, &[Arg::Num(256)])).contains("does not fit"));
        assert!(with(cmd(76, &[])).contains("takes 1 arguments, not 0"));
        assert!(decode(&[0; 8]).is_err());
    }
}
