//! Script commands that the mod adds, each a C function of the mod's code.
//!
//! A call is eidos's command 1000 (API v7): `u16 1000 | u16 L | u32 key |
//! u16 arg[]`. The key is FNV-1a 32 of `<namespace>:<name>`, the namespace
//! being the manifest's `state`, so the commands of two mods never clash. An
//! argument is read as the game reads a value: 16384 and up is a variable.
//! A result goes into a variable that the call names as its last argument.
//! Without the mod's code eidos steps over the call.
//!
//! Before eidos had command 1000, a call went through the game's command 1,
//! which does nothing, after `temp53` (a number of the mod), `temp54` (the
//! command) and `temp55` on (its values) were set. Those calls still read,
//! and are written as command 1000.
//!
//! In the text and the blocks a call reads like a command of the game. In the
//! tree it has a number from [`OWN`], which no file ever holds:
//! [`Commands::fold`] puts it there after reading, [`Commands::unfold`] takes
//! it out before writing.
//!
//! The commands are lines of the mod's `names.script.txt`:
//! `command | 1 | GivePrize place kind:item result | What it does`
//! (`41234:1` for a mod with calls of the old kind).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;

use serde::{Deserialize, Serialize};

use crate::bridge::{Bridge, Error};
use crate::codemod;
use crate::fieldscript::{Kind, OP_HAS_COMMAND, OP_MOD_COMMAND};
use crate::modcode;
use crate::scriptfiles;
use crate::scripthelp::{self, ArgHelp, Help};
use crate::scriptnames::names;
use crate::scripttext;
use crate::scripttree::{Part, Stmt, Tree, Value, What};

/// The numbers of the mod's commands in a tree start here.
pub const OWN: u16 = 0x8000;
const OP_NOTHING: u16 = 1;
const OP_SET_NUMBER: u16 = 40;
/// Sets a variable to a number, or to what another one holds.
const OP_SET: u16 = 42;
const MOD: u16 = 0x8055;
/// How many values a command has, with its result.
pub const MOST: usize = 8;
/// How many commands a mod has at most (eidos binds 64 for each mod).
pub const MOST_COMMANDS: usize = 64;
const GROUP: &str = "This mod";
const RESULT: &str = "result";
const WAITS: &str = "waits";
/// A line of the names file with another mod's command.
const OTHER: &str = "other";
/// What a value can stand for.
pub const MEANINGS: [&str; 13] = [
    "",
    "yesno",
    "species",
    "item",
    "move",
    "trainer",
    "flag",
    "zone",
    "character",
    "direction",
    "music",
    "sound",
    "script",
];

const HEADER: &str = "include/script_commands.h";
const GLUE: &str = "src/script_commands.c";
const FUNCTIONS: &str = "src/commands.c";
const START: &str = "script_commands_start";

/// The commands of a mod, by number from 1.
#[derive(Debug, Clone, Default)]
pub struct Commands {
    /// The mod's namespace, the first part of each key.
    state: String,
    /// The number in temp53 of the calls of the old kind, 0 for none.
    owner: u16,
    list: Vec<Help>,
    /// The commands that can take more than one frame.
    waits: BTreeSet<u16>,
    /// Other mods' commands that the scripts run, `namespace:Name` by key.
    others: BTreeMap<u32, String>,
}

/// A command as the page edits it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Own {
    /// 0 for a new one.
    pub number: u16,
    pub name: String,
    #[serde(default)]
    pub help: String,
    /// Label and meaning of each value.
    pub values: Vec<(String, String)>,
    pub result: bool,
    /// Can take more than one frame: the script waits until it is done.
    #[serde(default)]
    pub waits: bool,
}

/// A script that runs a command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Use {
    pub file: u16,
    pub part: String,
}

/// The variable of a value.
fn place(i: usize) -> u16 {
    MOD + 2 + i as u16
}

impl Commands {
    /// Reads the `command` lines of the names file.
    pub fn read(text: &str) -> Self {
        let mut all = Self::default();
        for line in text.lines() {
            let mut cells = line.splitn(4, '|').map(str::trim);
            match cells.next() {
                Some("command") => {}
                Some(OTHER) => {
                    if let Some((space, name)) = cells.next().and_then(|c| c.split_once(':')) {
                        all.others
                            .insert(key(space, name), format!("{space}:{name}"));
                    }
                    continue;
                }
                _ => continue,
            }
            let Some((key, usage)) = cells.next().zip(cells.next()) else {
                continue;
            };
            let (owner, number) = key.split_once(':').unwrap_or(("0", key));
            let (Ok(owner), Ok(number)) = (owner.parse(), number.parse::<u16>()) else {
                continue;
            };
            let mut words = usage.split_whitespace();
            let Some(name) = words.next().filter(|_| (1..OWN).contains(&number)) else {
                continue;
            };
            let mut own = Own {
                number,
                name: name.into(),
                help: cells.next().unwrap_or_default().into(),
                values: Vec::new(),
                result: false,
                waits: false,
            };
            for word in words {
                match word.split_once(':') {
                    None if word == RESULT => own.result = true,
                    None if word == WAITS => own.waits = true,
                    None => own.values.push((word.into(), String::new())),
                    Some((label, meaning)) => own.values.push((label.into(), meaning.into())),
                }
            }
            all.owner = all.owner.max(owner);
            if own.waits {
                all.waits.insert(OWN + own.number);
            }
            all.list.push(help_of(&own));
        }
        all.list.sort_by_key(|h| h.op);
        all
    }

    pub fn all(&self) -> &[Help] {
        &self.list
    }

    pub fn help(&self, op: u16) -> Option<&Help> {
        self.list.iter().find(|h| h.op == op)
    }

    pub fn by_name(&self, name: &str) -> Option<&Help> {
        self.list.iter().find(|h| h.name == name)
    }

    /// The key of a command of this mod.
    pub fn key(&self, name: &str) -> u32 {
        key(&self.state, name)
    }

    /// The command of this mod that has a key.
    pub fn by_key(&self, key: u32) -> Option<&Help> {
        self.list.iter().find(|h| self.key(&h.name) == key)
    }

    /// What the text calls the command of a key: `Name` of this mod,
    /// `namespace:Name` of another that a script named.
    pub fn key_name(&self, key: u32) -> Option<&str> {
        let own = self.by_key(key).map(|h| h.name.as_str());
        own.or_else(|| self.others.get(&key).map(String::as_str))
    }

    pub fn waits(&self, op: u16) -> bool {
        self.waits.contains(&op)
    }

    /// The commands as the page edits them.
    pub fn owns(&self) -> Vec<Own> {
        let all = self.list.iter();
        all.map(|h| own_of(h, self.waits(h.op))).collect()
    }

    /// Reads the statements of a call as one command.
    pub fn fold(&self, tree: &mut Tree) {
        if self.list.is_empty() {
            return;
        }
        for part in &mut tree.parts {
            if let Part::Code { body, .. } = part {
                self.fold_in(body);
            }
        }
    }

    fn fold_in(&self, stmts: &mut Vec<Stmt>) {
        for s in &mut *stmts {
            for inner in s.what.blocks_mut() {
                self.fold_in(inner);
            }
        }
        for s in stmts.iter_mut() {
            if let What::Command {
                op: OP_MOD_COMMAND,
                args,
            } = &s.what
            {
                if let Some((op, args)) = self.keyed(args) {
                    s.what = What::Command { op, args };
                }
            }
        }
        let mut at = 0;
        while at < stmts.len() {
            if let Some((first, op, args)) = self.call(stmts, at) {
                let mut call: Stmt = What::Command { op, args }.into();
                call.note = stmts[at].note.take();
                stmts.splice(first..=at, [call]);
                at = first;
            }
            at += 1;
        }
    }

    /// A call of this mod's command by its key: the command and its values.
    /// One with another number of values stays as it is.
    fn keyed(&self, args: &[Value]) -> Option<(u16, Vec<Value>)> {
        let (Value::Num(key), values) = args.split_first()? else {
            return None;
        };
        let help = self.by_key(*key)?;
        (values.len() == help.args.len()).then(|| (help.op, values.to_vec()))
    }

    /// The call of the old kind that ends at a statement: its first
    /// statement and the command.
    fn call(&self, stmts: &[Stmt], at: usize) -> Option<(usize, u16, Vec<Value>)> {
        match &stmts[at].what {
            What::Command { op: OP_NOTHING, .. } => {}
            _ => return None,
        }
        let value = |i: usize, op: u16, var: u16| match &stmts.get(i)?.what {
            What::Command { op: o, args } if *o == op && stmts[i].note.is_none() => match &args[..]
            {
                [Value::Num(to), value] if *to == u32::from(var) => Some(value.clone()),
                _ => None,
            },
            _ => None,
        };
        let owner = Value::Num(self.owner.into());
        let mine = |&first: &usize| value(first, OP_SET_NUMBER, MOD).as_ref() == Some(&owner);
        let first = (at.saturating_sub(MOST + 2)..at).rev().find(mine)?;
        let Value::Num(number) = value(first + 1, OP_SET_NUMBER, MOD + 1)? else {
            return None;
        };
        let help = self.help(OWN.checked_add(u16::try_from(number).ok()?)?)?;
        if first + 2 + help.args.len() != at {
            return None;
        }
        let args = help.args.iter().enumerate();
        let args = args.map(|(i, arg)| value(first + 2 + i, setter(arg), place(i)));
        Some((first, help.op, args.collect::<Option<_>>()?))
    }

    /// The tree as a file has it, with each call as its statements.
    pub fn unfold(&self, tree: &Tree) -> Tree {
        let mut tree = tree.clone();
        for part in &mut tree.parts {
            if let Part::Code { body, .. } = part {
                self.unfold_in(body);
            }
        }
        tree
    }

    fn unfold_in(&self, stmts: &mut Vec<Stmt>) {
        let mut out = Vec::with_capacity(stmts.len());
        for mut s in stmts.drain(..) {
            for inner in s.what.blocks_mut() {
                self.unfold_in(inner);
            }
            let (op, args) = match &s.what {
                What::Command { op, args } if *op >= OWN => (*op, args),
                _ => {
                    out.push(s);
                    continue;
                }
            };
            let what = match self.help(op) {
                Some(help) => What::Command {
                    op: OP_MOD_COMMAND,
                    args: std::iter::once(Value::Num(self.key(&help.name)))
                        .chain(args.iter().cloned())
                        .collect(),
                },
                // A command that is gone does nothing.
                None => What::Command {
                    op: OP_NOTHING,
                    args: Vec::new(),
                },
            };
            let mut call: Stmt = what.into();
            call.note = s.note;
            out.push(call);
        }
        *stmts = out;
    }
}

/// A result goes by its number, a value by what it holds.
fn setter(arg: &ArgHelp) -> u16 {
    if arg.kind == Kind::Var {
        OP_SET_NUMBER
    } else {
        OP_SET
    }
}

fn help_of(own: &Own) -> Help {
    let arg = |label: &str, kind, meaning: &str, usual| ArgHelp {
        label: label.into(),
        kind,
        meaning: (!meaning.is_empty()).then(|| meaning.into()),
        usual,
        choices: Vec::new(),
    };
    let mut args: Vec<_> = own
        .values
        .iter()
        .map(|(label, meaning)| arg(label, Kind::Value, meaning, None))
        .collect();
    if own.result {
        // A call that does not take the result gives 0 for the variable.
        args.push(arg(RESULT, Kind::Var, "", Some(0)));
    }
    Help {
        op: OWN + own.number,
        name: own.name.clone(),
        group: GROUP.into(),
        help: own.help.clone(),
        args,
    }
}

fn own_of(help: &Help, waits: bool) -> Own {
    let values = help.args.iter().filter(|a| a.kind != Kind::Var);
    Own {
        waits,
        number: help.op - OWN,
        name: help.name.clone(),
        help: help.help.clone(),
        values: values
            .map(|a| (a.label.clone(), a.meaning.clone().unwrap_or_default()))
            .collect(),
        result: help.result().is_some(),
    }
}

fn line_of(owner: u16, own: &Own) -> String {
    let mut usage = own.name.clone();
    for (label, meaning) in &own.values {
        usage += " ";
        usage += label;
        if !meaning.is_empty() {
            usage += ":";
            usage += meaning;
        }
    }
    if own.result {
        usage += " ";
        usage += RESULT;
    }
    if own.waits {
        usage += " ";
        usage += WAITS;
    }
    let number = match owner {
        0 => own.number.to_string(),
        owner => format!("{owner}:{}", own.number),
    };
    let line = format!("command | {number} | {usage} | {}", own.help);
    line.trim_end_matches([' ', '|']).to_string()
}

// What the page does.

/// The commands of the open project.
pub fn commands(bridge: &Bridge) -> Commands {
    let Some(project) = bridge.project() else {
        return Commands::default();
    };
    let mut all = Commands::read(&project.script_names().unwrap_or_default());
    all.state = modcode::read_settings(&project.root)
        .map(|s| namespace(&s))
        .unwrap_or_default();
    all
}

/// The commands of the open project as the page edits them.
pub fn list(bridge: &Bridge) -> Vec<Own> {
    commands(bridge).owns()
}

/// The key of a command: FNV-1a 32 of `<namespace>:<name>`.
pub fn key(namespace: &str, name: &str) -> u32 {
    let text = format!("{namespace}:{name}");
    text.bytes().fold(2_166_136_261, |key: u32, byte| {
        (key ^ u32::from(byte)).wrapping_mul(16_777_619)
    })
}

/// The namespace eidos gives a mod: its `state` when that is one, else the
/// one from its name (eidos sdk/mod_manifest.c).
pub fn namespace(settings: &modcode::ModSettings) -> String {
    match settings.state.as_deref().map(str::trim) {
        Some(state) if is_namespace(state) => state.into(),
        _ => namespace_of(&settings.name),
    }
}

/// Whether a namespace is one folder name: letters, digits, `-`, `_` and
/// `.`, 64 at most, no `.` or `..`, no name of a device.
fn is_namespace(ns: &str) -> bool {
    const DEVICES: [&str; 22] = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    let plain = ns
        .bytes()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'.'));
    if !plain || !(1..=64).contains(&ns.len()) || ns == "." || ns == ".." {
        return false;
    }
    // ASCII only from here, so a byte is a character.
    let stem = ns.split('.').next().unwrap_or_default();
    let stem = &stem[..stem.len().min(7)];
    !DEVICES.iter().any(|d| d.eq_ignore_ascii_case(stem))
}

/// The namespace from a mod's name: lower case, the first word, a dash,
/// and the rest joined. "Nuzlocke Soul Link" gives "nuzlocke-soullink".
fn namespace_of(name: &str) -> String {
    let mut out = String::new();
    let space = |c: &u8| matches!(c, b' ' | b'\t' | b'\r' | b'\n' | 0x0B | 0x0C);
    let mut words = 0;
    for word in name.as_bytes().split(space) {
        let mut w = String::new();
        for &c in word {
            let c = c.to_ascii_lowercase();
            let c = if c.is_ascii_alphanumeric() || c == b'_' {
                c
            } else {
                b'-'
            };
            if !(c == b'-' && w.ends_with('-')) {
                w.push(c as char);
            }
        }
        let w = w.trim_end_matches('-');
        if w.is_empty() {
            continue;
        }
        if words == 1 && out.len() < 64 {
            out.push('-');
        }
        let room = 64 - out.len();
        out.push_str(&w[..w.len().min(room)]);
        words += 1;
    }
    if out.is_empty() {
        out = "mod".into();
    }
    out
}

/// Whether the mod's code was not built after its last change, so that the
/// commands do not do what it says.
pub fn needs_build(bridge: &Bridge) -> bool {
    let Some(project) = bridge.project() else {
        return false;
    };
    let time = |rel: &str| fs::metadata(project.root.join(rel)).and_then(|m| m.modified());
    let built = time(&codemod::contract().output).ok();
    let sources = codemod::list_sources(&project.root);
    let last = sources.iter().filter_map(|f| time(&f.path).ok()).max();
    !commands(bridge).all().is_empty() && last > built
}

/// The script files of the mod, the only ones that can have a call.
fn files(bridge: &Bridge) -> Result<Vec<u16>, Error> {
    let all = scriptfiles::list(bridge)?.into_iter();
    Ok(all.filter(|f| f.changed).map(|f| f.file).collect())
}

fn calls(stmts: &[Stmt], op: u16) -> bool {
    stmts.iter().any(|s| {
        matches!(&s.what, What::Command { op: o, .. } if *o == op)
            || s.what.blocks().into_iter().any(|b| calls(b, op))
    })
}

/// The saved scripts that run a command.
pub fn uses(bridge: &Bridge, number: u16) -> Result<Vec<Use>, Error> {
    let known = commands(bridge);
    let mut found = Vec::new();
    for file in files(bridge)? {
        let mut tree = scriptfiles::tree_of(bridge, file)?;
        known.fold(&mut tree);
        for part in &tree.parts {
            if let Part::Code { name, body, .. } = part {
                if calls(body, OWN + number) {
                    let part = name.clone();
                    found.push(Use { file, part });
                }
            }
        }
    }
    Ok(found)
}

/// The words that a value of a C function cannot have for a name.
const C_WORDS: &str = "auto break case char const continue default do double else enum extern \
    float for goto if inline int long register restrict return short signed sizeof static struct \
    switch typedef union unsigned void volatile while result";

fn checked(known: &Commands, own: &Own) -> Result<(), Error> {
    let wrong = |m: String| Err(Error::Refused(m));
    let word = |w: &str| w.chars().all(|c| c.is_ascii_alphanumeric());
    if !own.name.starts_with(|c: char| c.is_ascii_uppercase()) || !word(&own.name) {
        return wrong("A name has only letters and numbers, and starts with a capital".into());
    }
    let game = scripthelp::by_name(&own.name).is_some();
    let other = known.by_name(&own.name);
    if game || other.is_some_and(|h| h.op != OWN + own.number) {
        return wrong(format!("There is a command {} already", own.name));
    }
    if own.number == 0 && known.list.len() >= MOST_COMMANDS {
        return wrong(format!("A mod has {MOST_COMMANDS} commands at most"));
    }
    if own.values.len() + usize::from(own.result) > MOST {
        return wrong(format!(
            "A command has {MOST} values at most, with its result"
        ));
    }
    if own.help.contains(['|', '\n']) || own.help.contains("*/") {
        return wrong("The description has no | and no */".into());
    }
    let mut seen = BTreeSet::new();
    for (label, meaning) in &own.values {
        if !label.starts_with(|c: char| c.is_ascii_lowercase()) || !word(label) {
            return wrong(format!(
                "\"{label}\": a value's name has only letters and numbers, and starts with a small letter"
            ));
        }
        if C_WORDS.split_whitespace().any(|w| w == label) {
            return wrong(format!("A value cannot have the name {label}"));
        }
        if !seen.insert(label) {
            return wrong(format!("Two values have the name {label}"));
        }
        if !MEANINGS.contains(&meaning.as_str()) {
            return wrong(format!("There is no kind of value {meaning}"));
        }
    }
    Ok(())
}

/// The values of a call after its command changed: by name, else the one
/// that was in its place and is gone by name, else 0.
fn moved(old: &Help, new: &Help, args: &[Value]) -> Vec<Value> {
    let has = |h: &Help, label: &str| h.args.iter().any(|a| a.label == label);
    let moved = new.args.iter().enumerate().map(|(i, arg)| {
        let same = old.args.iter().position(|a| a.label == arg.label);
        let was = old.args.get(i);
        let renamed = was.filter(|a| a.kind == arg.kind && !has(new, &a.label));
        let from = same.or(renamed.map(|_| i));
        from.and_then(|i| args.get(i))
            .cloned()
            .unwrap_or(Value::Num(0))
    });
    moved.collect()
}

fn change(stmts: &mut [Stmt], old: &Help, new: &Help) {
    for s in stmts {
        if let What::Command { op, args } = &mut s.what {
            if *op == old.op {
                *args = moved(old, new, args);
            }
        }
        for b in s.what.blocks_mut() {
            change(b, old, new);
        }
    }
}

/// What a change of a command did.
#[derive(Debug, Clone, Serialize)]
pub struct Put {
    pub number: u16,
    /// The file of the mod's code with its function.
    pub code: String,
    /// The open scripts with the change.
    pub texts: Vec<String>,
}

/// Adds or changes a command: its line, the calls in saved scripts and in
/// `texts` (open scripts: file and text), and the mod's code. A text that
/// does not read stays as it is.
pub fn put(bridge: &Bridge, own: Own, texts: Vec<(u16, String)>) -> Result<Put, Error> {
    let mut known = commands(bridge);
    checked(&known, &own)?;
    let project = bridge
        .project()
        .ok_or_else(|| Error::Refused("No project is open".into()))?;
    let failed = |e: std::io::Error| Error::Refused(e.to_string());
    let mut own = own;
    own.help = own.help.trim().into();
    let old = known.help(OWN + own.number).cloned();
    if old.is_none() {
        let last = known.list.last().map_or(0, |h| h.op - OWN);
        own.number = last + 1;
    }
    let new = help_of(&own);
    // The code first: it is the part that can refuse.
    let before = known.clone();
    known.list.retain(|h| h.op != new.op);
    known.list.push(new.clone());
    known.list.sort_by_key(|h| h.op);
    if own.waits {
        known.waits.insert(new.op);
    } else {
        known.waits.remove(&new.op);
    }
    codemod::new_code_mod(project).map_err(failed)?;
    known.state = pin_state(&project.root).map_err(failed)?;
    let was = old.as_ref().map(|old| (old, before.waits(old.op)));
    let code = write_code(&project.root, &known, was, &new).map_err(failed)?;

    let mut trees = Vec::new();
    if let Some(old) = old.as_ref().filter(|old| {
        own_of(old, false).values != own.values
            || old.result() != new.result()
            || old.name != new.name
    }) {
        for file in files(bridge)? {
            let mut tree = scriptfiles::tree_of(bridge, file)?;
            before.fold(&mut tree);
            let mut found = false;
            for part in &mut tree.parts {
                if let Part::Code { body, .. } = part {
                    found |= calls(body, old.op);
                    change(body, old, &new);
                }
            }
            if found {
                trees.push((file, tree));
            }
        }
    }
    let mut open = Vec::new();
    for (file, text) in texts {
        let tree = scripttext::parse(&text, &*names(bridge, file)?).ok();
        let tree = tree.zip(old.as_ref()).map(|((mut tree, _), old)| {
            for part in &mut tree.parts {
                if let Part::Code { body, .. } = part {
                    change(body, old, &new);
                }
            }
            tree
        });
        open.push((file, text, tree));
    }
    write_lines(bridge, &known)?;
    for (file, tree) in trees {
        scriptfiles::save_tree(bridge, file, &tree)?;
    }
    let again = |(file, text, tree): (u16, String, Option<Tree>)| match tree {
        Some(tree) => Ok(scripttext::print(&tree, &*names(bridge, file)?).text),
        None => Ok(text),
    };
    Ok(Put {
        number: own.number,
        code,
        texts: open.into_iter().map(again).collect::<Result<_, Error>>()?,
    })
}

/// The keys of the commands of mods that statements run or ask for.
fn keys(stmts: &[Stmt], out: &mut BTreeSet<u32>) {
    for s in stmts {
        if let What::Command {
            op: OP_MOD_COMMAND | OP_HAS_COMMAND,
            args,
        } = &s.what
        {
            if let Some(Value::Num(key)) = args.first() {
                out.insert(*key);
            }
        }
        for b in s.what.blocks() {
            keys(b, out);
        }
    }
}

/// Keeps the names of other mods' commands that a saved text has in
/// quotes, `"namespace:Name"`, so that the text shows them again. Only a
/// name whose key a call of the script has.
pub fn remember(bridge: &Bridge, text: &str, tree: &Tree) -> Result<(), Error> {
    let mut used = BTreeSet::new();
    for part in &tree.parts {
        if let Part::Code { body, .. } = part {
            keys(body, &mut used);
        }
    }
    let known = commands(bridge);
    let quoted = text.split('"').skip(1).step_by(2);
    let mut new = BTreeMap::new();
    for (space, name) in quoted.filter_map(|q| q.split_once(':')) {
        let k = key(space, name);
        if used.contains(&k) && known.key_name(k).is_none() {
            new.insert(k, format!("{OTHER} | {space}:{name}"));
        }
    }
    let Some(project) = bridge.project().filter(|_| !new.is_empty()) else {
        return Ok(());
    };
    let mut lines = project.script_names().unwrap_or_default();
    if !lines.is_empty() && !lines.ends_with('\n') {
        lines.push('\n');
    }
    lines.extend(new.into_values().map(|l| l + "\n"));
    project
        .write_script_names(Some(&lines))
        .map_err(|e| Error::Missing(e.to_string()))?;
    bridge.invalidate();
    Ok(())
}

/// Writes the namespace in the manifest when it has none, so that the keys
/// of the calls stay as they are when the mod's name changes.
fn pin_state(root: &std::path::Path) -> std::io::Result<String> {
    let mut settings = modcode::read_settings(root)?;
    let state = namespace(&settings);
    if settings.state.as_deref() != Some(state.as_str()) {
        settings.state = Some(state.clone());
        modcode::write_settings(root, &settings)?;
    }
    Ok(state)
}

/// Writes the calls of the old kind as command 1000, and the mod's code that
/// binds each command by its key. Once: the names file then has no number
/// of the old kind.
pub fn upgrade(bridge: &Bridge) -> Result<(), Error> {
    let mut known = commands(bridge);
    let Some(project) = bridge.project().filter(|_| known.owner != 0) else {
        return Ok(());
    };
    let failed = |e: std::io::Error| Error::Refused(e.to_string());
    known.state = pin_state(&project.root).map_err(failed)?;
    for file in files(bridge)? {
        let mut tree = scriptfiles::tree_of(bridge, file)?;
        let before = tree.clone();
        known.fold(&mut tree);
        if tree != before {
            scriptfiles::save_tree(bridge, file, &tree)?;
        }
    }
    known.owner = 0;
    glue(&project.root, &known).map_err(failed)?;
    write_lines(bridge, &known)
}

/// Writes the mod's code that binds the commands again when kenon writes it
/// another way now.
pub fn refresh(bridge: &Bridge) -> Result<(), Error> {
    let known = commands(bridge);
    match bridge.project() {
        Some(project) if !known.list.is_empty() => {
            glue(&project.root, &known).map_err(|e| Error::Refused(e.to_string()))
        }
        _ => Ok(()),
    }
}

/// Takes a command away that no saved script runs. Its function stays.
pub fn remove(bridge: &Bridge, number: u16) -> Result<(), Error> {
    if let Some(used) = uses(bridge, number)?.first() {
        return Err(Error::Refused(format!(
            "{} in script file {} runs it",
            used.part, used.file
        )));
    }
    let mut known = commands(bridge);
    known.list.retain(|h| h.op != OWN + number);
    if let Some(project) = bridge.project() {
        glue(&project.root, &known).map_err(|e| Error::Refused(e.to_string()))?;
    }
    write_lines(bridge, &known)
}

fn write_lines(bridge: &Bridge, known: &Commands) -> Result<(), Error> {
    let Some(project) = bridge.project() else {
        return Ok(());
    };
    let text = project.script_names().unwrap_or_default();
    let others = text.lines().filter(|l| {
        let first = l.split('|').next().unwrap_or_default();
        first.trim() != "command"
    });
    let mut lines: Vec<String> = others.map(String::from).collect();
    let own = known.owns().into_iter();
    lines.extend(own.map(|own| line_of(known.owner, &own)));
    let text = lines.join("\n") + "\n";
    project
        .write_script_names((!lines.is_empty()).then_some(text.as_str()))
        .map_err(|e| Error::Missing(e.to_string()))?;
    bridge.invalidate();
    Ok(())
}

// The C side.

/// `uint16_t GivePrize(uint16_t place, uint16_t kind)`. One that waits:
/// `int GivePrize(const EidosScriptCmd *cmd, uint16_t place, uint16_t kind,
/// uint16_t *result)`, giving 1 when it is done.
fn signature(h: &Help, waits: bool) -> String {
    let values = h.args.iter().filter(|a| a.kind != Kind::Var);
    let mut values: Vec<_> = values.map(|a| format!("uint16_t {}", a.label)).collect();
    let gives = h.result().is_some();
    if waits {
        values.insert(0, "const EidosScriptCmd *cmd".into());
        if gives {
            values.push(format!("uint16_t *{RESULT}"));
        }
        return format!("int {}({})", h.name, values.join(", "));
    }
    let gives = if gives { "uint16_t" } else { "void" };
    let values = if values.is_empty() {
        "void".into()
    } else {
        values.join(", ")
    };
    format!("{gives} {}({values})", h.name)
}

fn header(known: &Commands) -> String {
    let mut out = String::from(
        "/*\n * The script commands of this mod, as C functions.\n * kenon writes this file. Change the commands in the script editor.\n */\n\n\
         #ifndef SCRIPT_COMMANDS_H\n#define SCRIPT_COMMANDS_H\n\n#include \"eidos_wasm.h\"\n\n",
    );
    for h in &known.list {
        if !h.help.is_empty() {
            out += &format!("/* {} */\n", h.help);
        }
        if known.waits(h.op) {
            out += "/* Gives 1 when it is done, 0 to run again the next frame (cmd->call counts them). */\n";
        }
        out += &format!("{};\n", signature(h, known.waits(h.op)));
    }
    out += &format!("\n/* Call it in eidos_mod_start. */\nint32_t {START}(void);\n\n#endif\n");
    out
}

fn dispatch(known: &Commands) -> String {
    let mut out = String::from(
        "/*\n * Runs the C function of each script command of this mod.\n * kenon writes this file. Change the commands in the script editor.\n */\n\n\
         #include \"script_commands.h\"\n\n",
    );
    if known.list.iter().any(|h| h.result().is_some()) {
        out += "/* The variable the script named for the result, 0 for none. */\n\
                static void give(uint16_t variable, uint16_t result)\n{\n    if (variable != 0) {\n        eidos_work_set(variable, result);\n    }\n}\n\n";
    }
    for h in &known.list {
        let count = h.args.iter().filter(|a| a.kind != Kind::Var).count();
        let mut values: Vec<_> = (0..count).map(|i| format!("cmd->values[{i}]")).collect();
        let result = h.result().map(|i| format!("cmd->args[{i}]"));
        out += &format!("static int32_t run_{}(EidosScriptCmd *cmd)\n{{\n", h.name);
        if known.waits(h.op) {
            values.insert(0, "cmd".into());
            if result.is_some() {
                values.push(format!("&{RESULT}"));
                out += &format!("    uint16_t {RESULT} = 0;\n\n");
            }
            out += &format!(
                "    if (!{}({})) {{\n        return EIDOS_SCRIPT_CMD_WAIT;\n    }}\n",
                h.name,
                values.join(", ")
            );
            if let Some(to) = &result {
                out += &format!("    give({to}, {RESULT});\n");
            }
        } else {
            let call = format!("{}({})", h.name, values.join(", "));
            out += &match &result {
                Some(to) => format!("    give({to}, {call});\n"),
                None => format!("    {call};\n"),
            };
        }
        out += "    return EIDOS_SCRIPT_CMD_DONE;\n}\n\n";
    }
    out += &format!("int32_t {START}(void)\n{{\n    int32_t failed = 0;\n\n");
    for h in &known.list {
        out += &format!(
            "    failed |= eidos_script_command(\"{0}\", (uint32_t)(uintptr_t)run_{0}, {1});\n",
            h.name,
            h.args.len()
        );
    }
    out += "    return failed;\n}\n";
    out
}

/// The empty function of a new command.
fn empty(h: &Help, waits: bool) -> String {
    let mut out = String::from("\n");
    if !h.help.is_empty() {
        out += &format!("/* {} */\n", h.help);
    }
    out += &format!("{}\n{{\n", signature(h, waits));
    if waits {
        out += "    (void)cmd;\n";
    }
    for a in h.args.iter().filter(|a| a.kind != Kind::Var) {
        out += &format!("    (void){};\n", a.label);
    }
    match (waits, h.result().is_some()) {
        (true, true) => out += &format!("    *{RESULT} = 0;\n    return 1;\n"),
        (true, false) => out += "    return 1;\n",
        (false, true) => out += "    return 0;\n",
        (false, false) => {}
    }
    out + "}\n"
}

/// The files that follow from the list alone, and eidos's header that the
/// code of the commands needs (kenon's copy, which eidos only adds to).
fn glue(root: &std::path::Path, known: &Commands) -> std::io::Result<()> {
    let eidos = format!("{}/{}", codemod::INCLUDE_DIR, codemod::HEADER_NAME);
    let files = [
        (HEADER, header(known)),
        (GLUE, dispatch(known)),
        (eidos.as_str(), codemod::HEADER.to_string()),
    ];
    for (rel, text) in files {
        if fs::read_to_string(root.join(rel)).ok().as_deref() != Some(&text) {
            fs::write(root.join(rel), text)?;
        }
    }
    Ok(())
}

/// Writes the mod's code for its commands. Gives the file with the function.
fn write_code(
    root: &std::path::Path,
    known: &Commands,
    old: Option<(&Help, bool)>,
    new: &Help,
) -> std::io::Result<String> {
    let waits = known.waits(new.op);
    let sources = || {
        let all = codemod::list_sources(root).into_iter().map(|f| f.path);
        let eidos = format!("{}/{}", codemod::INCLUDE_DIR, codemod::HEADER_NAME);
        all.filter(move |p| p != HEADER && p != GLUE && *p != eidos && !p.starts_with("src/libc/"))
    };
    let mut started = false;
    let mut starts = None;
    let mut home = None;
    let mut changed = Vec::new();
    for path in sources() {
        let text = codemod::read_source(root, &path)?;
        started |= has_word(&text, START);
        if let Some(text) = with_start(&text) {
            starts = Some((path.clone(), text));
        }
        let mut next = text.clone();
        if let Some((old, was)) = old {
            next = next.replace(&signature(old, was), &signature(new, waits));
            if old.name != new.name {
                next = replace_word(&next, &old.name, &new.name);
            }
        }
        if has_word(&next, &new.name) && home.is_none() && path.ends_with(".c") {
            home = Some(path.clone());
        }
        if next != text {
            changed.push((path, next));
        }
    }
    if !started {
        let Some((path, text)) = starts else {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "The mod's code has no function eidos_mod_start",
            ));
        };
        codemod::write_source(root, &path, &text)?;
    }
    for (path, text) in changed {
        codemod::write_source(root, &path, &text)?;
    }
    let home = match home {
        Some(home) => home,
        None => {
            let path = root.join(FUNCTIONS);
            let mut text = fs::read_to_string(&path).unwrap_or_else(|_| {
                "/* What the script commands of this mod do. */\n\n#include \"script_commands.h\"\n"
                    .into()
            });
            text += &empty(new, waits);
            fs::write(&path, text)?;
            FUNCTIONS.into()
        }
    };
    glue(root, known)?;
    Ok(home)
}

/// The places of a word that is no part of a longer one.
fn places<'a>(text: &'a str, word: &'a str) -> impl Iterator<Item = usize> + 'a {
    let part = |c: char| c.is_ascii_alphanumeric() || c == '_';
    text.match_indices(word)
        .map(|(at, _)| at)
        .filter(move |&at| {
            !text[..at].ends_with(part) && !text[at + word.len()..].starts_with(part)
        })
}

fn has_word(text: &str, word: &str) -> bool {
    places(text, word).next().is_some()
}

fn replace_word(text: &str, old: &str, new: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    for at in places(text, old) {
        out += &text[from..at];
        out += new;
        from = at + old.len();
    }
    out + &text[from..]
}

/// The file with `eidos_mod_start`, when it calls the start of the commands
/// first.
fn with_start(text: &str) -> Option<String> {
    let at = places(text, "eidos_mod_start").find_map(|at| {
        let rest = &text[at..];
        let open = rest.find('{')?;
        // Not a call or a declaration.
        (!rest[..open].contains([';', '"'])).then_some(at + open + 1)
    })?;
    let include = text.find("#include")?;
    let line = include + text[include..].find('\n')? + 1;
    let (head, rest) = (&text[..line], &text[line..at]);
    let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
    Some(format!(
        "{head}#include \"script_commands.h\"{end}{rest}{end}    {START}();{}",
        &text[at..]
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scripttext::Names;
    use crate::scripttree;

    const LINES: &str = "flag | 2500 | Got the prize\n\
        command | 4123:1 | GivePrize place kind:item result | Gives a prize\n\
        command | 4123:2 | StartShow\n";

    fn names(text: &str) -> Names {
        names_in("test", text)
    }

    fn names_in(state: &str, text: &str) -> Names {
        let mut own = Commands::read(text);
        own.state = state.into();
        let mut names = Names::default();
        names.own = own.into();
        names
    }

    fn command(op: u16, args: &[u32]) -> Stmt {
        let args = args.iter().copied().map(Value::Num).collect();
        What::Command { op, args }.into()
    }

    fn body(tree: &Tree) -> &[Stmt] {
        match &tree.parts[0] {
            Part::Code { body, .. } => body,
            _ => panic!("no code"),
        }
    }

    #[test]
    fn a_call_reads_as_it_was_written() {
        let names = names(LINES);
        let text = "script 1 {\n    StartShow()\n    if flag 7 {\n        result = GivePrize(3, temp2) // The prize\n    }\n    GivePrize(1, 5)\n    end\n}\n";
        let (tree, _) = scripttext::parse(text, &names).unwrap();
        let file = names.own.unfold(&tree);
        let bytes = scripttree::write(&file).unwrap();
        let mut again = scripttree::read(&bytes).unwrap();
        names.own.fold(&mut again);
        let plain = text.replace(" // The prize", "");
        assert_eq!(
            scripttext::print(&again, &names).text.trim_end(),
            plain.trim_end()
        );
        // The note is kept in the mod's text, which has no names.
        let kept = scripttext::print(&file, &Names::default()).text;
        let (mut kept, _) = scripttext::parse(&kept, &Names::default()).unwrap();
        names.own.fold(&mut kept);
        assert_eq!(kept, tree);
    }

    #[test]
    fn another_mods_call_stays_as_it_is() {
        let (ours, theirs) = (names(LINES), names_in("other", LINES));
        let (tree, _) =
            scripttext::parse("script 1 {\n    StartShow()\n    end\n}\n", &theirs).unwrap();
        let file = theirs.own.unfold(&tree);
        let mut read = file.clone();
        ours.own.fold(&mut read);
        assert_eq!(read, file);
    }

    #[test]
    fn a_call_is_command_1000_with_its_key() {
        let names = names(LINES);
        let text = "script 1 {\n    result = GivePrize(3, temp2)\n    end\n}\n";
        let (tree, _) = scripttext::parse(text, &names).unwrap();
        let file = names.own.unfold(&tree);
        let key = key("test", "GivePrize");
        assert_eq!(
            body(&file)[0],
            command(OP_MOD_COMMAND, &[key, 3, 0x8022, 0x8010])
        );
        let bytes = scripttree::write(&file).unwrap();
        let at = bytes.windows(2).position(|w| w == [0xE8, 0x03]).unwrap();
        assert_eq!(&bytes[at + 2..at + 4], &[10, 0]);
        assert_eq!(&bytes[at + 4..at + 8], &key.to_le_bytes());
        // Another mod's command reads as ModCommand, with its key.
        let other = scripttext::print(&file, &names_in("other", LINES)).text;
        assert!(
            other.contains(&format!("ModCommand(0x{key:08X}, 3, temp2, result)")),
            "{other}"
        );
        let (again, _) = scripttext::parse(&other, &names_in("other", LINES)).unwrap();
        assert_eq!(again, file);
        let named =
            "script 1 {\n    ModCommand(\"test:GivePrize\", 3, temp2, result)\n    end\n}\n";
        let (named, _) = scripttext::parse(named, &Names::default()).unwrap();
        assert_eq!(named, file);
        // With a value too many it is no call of GivePrize.
        let mut more = file.clone();
        if let Part::Code { body, .. } = &mut more.parts[0] {
            body[0] = command(OP_MOD_COMMAND, &[key, 3, 0x8022, 0x8010, 1]);
        }
        let mut read = more.clone();
        names.own.fold(&mut read);
        assert_eq!(read, more);
    }

    #[test]
    fn a_call_of_the_old_kind_is_written_anew() {
        let names = names(LINES);
        let old = |stmts: Vec<Stmt>| {
            let mut tree = scripttext::parse("script 1 {\n    end\n}\n", &names)
                .unwrap()
                .0;
            if let Part::Code { body, .. } = &mut tree.parts[0] {
                body.splice(0..0, stmts);
            }
            tree
        };
        let mut tree = old(vec![
            command(OP_SET_NUMBER, &[0x8055, 4123]),
            command(OP_SET_NUMBER, &[0x8056, 2]),
            command(OP_NOTHING, &[]),
        ]);
        names.own.fold(&mut tree);
        assert_eq!(body(&tree)[0], command(OWN + 2, &[]));
        let file = names.own.unfold(&tree);
        let key = key("test", "StartShow");
        assert_eq!(body(&file)[0], command(OP_MOD_COMMAND, &[key]));
    }

    #[test]
    fn a_has_command_reads() {
        let names = names(LINES);
        let text = "script 1 {\n    temp0 = HasCommand(\"GivePrize\")\n    temp1 = HasCommand(\"henosis:SetCap\")\n    end\n}\n";
        let (tree, _) = scripttext::parse(text, &names).unwrap();
        let ours = key("test", "GivePrize");
        assert_eq!(body(&tree)[0], command(1001, &[ours, 0x8020]));
        let printed = scripttext::print(&tree, &names).text;
        let theirs = key("henosis", "SetCap");
        assert!(
            printed.contains("temp0 = HasCommand(\"GivePrize\")"),
            "{printed}"
        );
        assert!(
            printed.contains(&format!("temp1 = HasCommand(0x{theirs:08X})")),
            "{printed}"
        );
        let bytes = scripttree::write(&tree).unwrap();
        assert_eq!(scripttree::read(&bytes).unwrap(), tree);
        let wrong = "script 1 {\n    temp0 = HasCommand(\"Nothing\")\n    end\n}\n";
        assert!(scripttext::parse(wrong, &names).is_err());
        // A name the names file keeps shows again.
        let kept = names_in("test", &format!("{LINES}other | henosis:SetCap\n"));
        let printed = scripttext::print(&tree, &kept).text;
        assert!(
            printed.contains("temp1 = HasCommand(\"henosis:SetCap\")"),
            "{printed}"
        );
        assert_eq!(scripttext::parse(&printed, &kept).unwrap().0, tree);
    }

    #[test]
    fn values_and_variables_the_game_has() {
        let names = names(LINES);
        let parse = |line: &str| {
            let text = format!("script 1 {{\n    {line}\n    end\n}}\n");
            scripttext::parse(&text, &names).map(|_| ())
        };
        assert!(parse("save_413d = 1").is_ok());
        assert!(parse("save_413e = 1").is_err());
        assert!(parse("temp63 = 1").is_ok());
        assert!(parse("GivePrize(3, 16383)").is_ok());
        assert!(parse("GivePrize(3, 50000)").is_err());
        assert!(parse("ModCommand(\"a:b\", 50000)").is_err());
    }

    #[test]
    fn the_namespace_is_eidoss() {
        assert!(!is_namespace("Pokémon"));
        assert_eq!(key("", ""), 0x3F0C_B86D);
        assert_eq!(namespace_of("Nuzlocke Soul Link"), "nuzlocke-soullink");
        assert_eq!(namespace_of("Script test"), "script-test");
        assert_eq!(namespace_of("  Pokémon  Gold!! "), "pok-mon-gold");
        assert_eq!(namespace_of(" !! "), "mod");
        assert!(is_namespace("henosis"));
        assert!(!is_namespace("con.txt"));
        assert!(!is_namespace("a/b"));
        assert!(!is_namespace(".."));
    }

    #[test]
    fn lines_read_back() {
        let known = Commands::read(LINES);
        let lines: Vec<_> = known
            .all()
            .iter()
            .map(|h| line_of(known.owner, &own_of(h, known.waits(h.op))))
            .collect();
        assert_eq!(lines, LINES.lines().skip(1).collect::<Vec<_>>());
    }

    #[test]
    fn a_changed_command_keeps_its_values() {
        let one = |usage: &str| {
            let known = Commands::read(&format!("command | 5:1 | Show {usage}"));
            known.all()[0].clone()
        };
        let values = [Value::Num(1), Value::Num(2), Value::Num(0x8010)];
        let to = |usage: &str| moved(&one("a b result"), &one(usage), &values);
        let num = |n: &[u32]| n.iter().copied().map(Value::Num).collect::<Vec<_>>();
        assert_eq!(to("b a result"), num(&[2, 1, 0x8010]));
        assert_eq!(to("a c b result"), num(&[1, 0, 2, 0x8010]));
        assert_eq!(to("a count result"), num(&[1, 2, 0x8010]));
        assert_eq!(to("b"), num(&[2]));
    }

    #[test]
    fn the_start_is_called_once() {
        let text = eidos_mod::sdk::TEMPLATE_MOD;
        let with = with_start(text).unwrap();
        assert!(with.contains("int32_t eidos_mod_start(void)\n{\n    script_commands_start();\n"));
        assert_eq!(with.matches("script_commands.h").count(), 1);
        assert_eq!(
            replace_word("Show(ShowAll, Show)", "Show", "Hide"),
            "Hide(ShowAll, Hide)"
        );
    }
}
