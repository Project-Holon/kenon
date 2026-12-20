//! Script commands that the mod adds, each a C function of the mod's code.
//!
//! The game has no room for new command numbers, so a call goes through its
//! command 1, which does nothing and which no script of the game uses. The
//! variables `temp53` to `temp62`, which no script of the game uses either,
//! say what to run:
//!
//! | Variable | Holds |
//! |---|---|
//! | temp53 | The mod: a number that all its commands share |
//! | temp54 | The command |
//! | temp55 to temp62 | Its values, then the variable that takes its result |
//!
//! Without the mod's code a call does nothing. In the text and the blocks it
//! reads like a command of the game. In the tree it has a number from
//! [`OWN`], which no file ever holds: [`Commands::fold`] puts it there after
//! reading, [`Commands::unfold`] takes it out before writing.
//!
//! The commands are lines of the mod's `names.script.txt`:
//! `command | 41234:1 | GivePrize place kind:item result | What it does`.

use std::collections::BTreeSet;
use std::fs;

use serde::{Deserialize, Serialize};

use crate::bridge::{Bridge, Error};
use crate::codemod;
use crate::fieldscript::Kind;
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
const GROUP: &str = "This mod";
const RESULT: &str = "result";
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
    /// The number in temp53.
    owner: u16,
    list: Vec<Help>,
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
}

/// A script that runs a command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Use {
    pub file: u16,
    pub part: String,
}

fn set(op: u16, var: u16, value: Value) -> Stmt {
    What::Command {
        op,
        args: vec![Value::Num(var.into()), value],
    }
    .into()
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
            if cells.next() != Some("command") {
                continue;
            }
            let Some((key, usage)) = cells.next().zip(cells.next()) else {
                continue;
            };
            let Some((owner, number)) = key.split_once(':') else {
                continue;
            };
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
            };
            for word in words {
                match word.split_once(':') {
                    None if word == RESULT => own.result = true,
                    None => own.values.push((word.into(), String::new())),
                    Some((label, meaning)) => own.values.push((label.into(), meaning.into())),
                }
            }
            all.owner = owner;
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

    /// The call that ends at a statement: its first statement and the
    /// command.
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
            out.push(set(OP_SET_NUMBER, MOD, Value::Num(self.owner.into())));
            out.push(set(OP_SET_NUMBER, MOD + 1, Value::Num((op - OWN).into())));
            let known = self.help(op).map_or(&[][..], |h| &h.args);
            for (i, (arg, value)) in known.iter().zip(args).enumerate() {
                out.push(set(setter(arg), place(i), value.clone()));
            }
            let mut run: Stmt = What::Command {
                op: OP_NOTHING,
                args: Vec::new(),
            }
            .into();
            run.note = s.note;
            out.push(run);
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

fn own_of(help: &Help) -> Own {
    let values = help.args.iter().filter(|a| a.kind != Kind::Var);
    Own {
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
    let line = format!("command | {owner}:{} | {usage} | {}", own.number, own.help);
    line.trim_end_matches([' ', '|']).to_string()
}

// What the page does.

/// The commands of the open project.
pub fn commands(bridge: &Bridge) -> Commands {
    let text = bridge.project().and_then(|p| p.script_names());
    Commands::read(&text.unwrap_or_default())
}

/// The commands of the open project as the page edits them.
pub fn list(bridge: &Bridge) -> Vec<Own> {
    commands(bridge).all().iter().map(own_of).collect()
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
    if known.owner == 0 {
        known.owner = owner(&project.root.to_string_lossy());
    }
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
    codemod::new_code_mod(project).map_err(failed)?;
    let code = write_code(&project.root, &known, old.as_ref(), &new).map_err(failed)?;

    let mut trees = Vec::new();
    if let Some(old) = old
        .as_ref()
        .filter(|old| own_of(old).values != own.values || old.result() != new.result())
    {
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
    let own = known.list.iter().map(own_of);
    lines.extend(own.map(|own| line_of(known.owner, &own)));
    let text = lines.join("\n") + "\n";
    project
        .write_script_names((!lines.is_empty()).then_some(text.as_str()))
        .map_err(|e| Error::Missing(e.to_string()))?;
    bridge.invalidate();
    Ok(())
}

/// A number from 1 that tells this mod's calls from another's.
fn owner(root: &str) -> u16 {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |t| t.as_nanos());
    let bytes = now.to_le_bytes();
    let mut key: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in root.bytes().chain(bytes) {
        key = (key ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    }
    // Below the numbers that stand for variables.
    (key >> 32) as u16 % 0x3fff + 1
}

// The C side.

/// `uint16_t GivePrize(uint16_t place, uint16_t kind)`.
fn signature(h: &Help) -> String {
    let values = h.args.iter().filter(|a| a.kind != Kind::Var);
    let values: Vec<_> = values.map(|a| format!("uint16_t {}", a.label)).collect();
    let gives = if h.result().is_some() {
        "uint16_t"
    } else {
        "void"
    };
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
        out += &format!("{};\n", signature(h));
    }
    out += &format!("\n/* Call it in eidos_mod_start. */\nint32_t {START}(void);\n\n#endif\n");
    out
}

fn dispatch(known: &Commands) -> String {
    let mut out = format!(
        "/*\n * Runs the C function of each script command of this mod.\n * kenon writes this file. Change the commands in the script editor.\n */\n\n\
         #include \"script_commands.h\"\n\n\
         /* The game's command {OP_NOTHING} does nothing. A script sets these variables before it. */\n\
         enum {{ COMMAND = {OP_NOTHING}, OWNER = 0x{MOD:04x}, NUMBER, VALUES, THIS_MOD = {} }};\n\n\
         static uint16_t value(uint32_t variable)\n{{\n    uint16_t out = 0;\n    eidos_work_get(variable, &out);\n    return out;\n}}\n\n",
        known.owner
    );
    let gives = known.list.iter().any(|h| h.result().is_some());
    if gives {
        out += "static void give(uint16_t variable, uint16_t result)\n{\n    if (variable != 0) {\n        eidos_work_set(variable, result);\n    }\n}\n\n";
    }
    out += "static int32_t run(const void *command)\n{\n    (void)command;\n    if (value(OWNER) != THIS_MOD) {\n        return EIDOS_SCRIPT_CONTINUE;\n    }\n    switch (value(NUMBER)) {\n";
    for h in &known.list {
        let count = h.args.iter().filter(|a| a.kind != Kind::Var).count();
        let values: Vec<_> = (0..count)
            .map(|i| match i {
                0 => "value(VALUES)".to_string(),
                i => format!("value(VALUES + {i})"),
            })
            .collect();
        let call = format!("{}({})", h.name, values.join(", "));
        let call = match (h.result(), count) {
            (Some(_), 0) => format!("give(value(VALUES), {call})"),
            (Some(_), n) => format!("give(value(VALUES + {n}), {call})"),
            (None, _) => call,
        };
        out += &format!(
            "    case {}:\n        {call};\n        break;\n",
            h.op - OWN
        );
    }
    out += "    default:\n        return EIDOS_SCRIPT_CONTINUE;\n    }\n    return EIDOS_SCRIPT_REPLACE;\n}\n\n";
    out += &format!(
        "int32_t {START}(void)\n{{\n    return eidos_script(EIDOS_SCRIPT_VM_FIELD, COMMAND, (uint32_t)(uintptr_t)run);\n}}\n"
    );
    out
}

/// The empty function of a new command.
fn empty(h: &Help) -> String {
    let mut out = String::from("\n");
    if !h.help.is_empty() {
        out += &format!("/* {} */\n", h.help);
    }
    out += &format!("{}\n{{\n", signature(h));
    for a in h.args.iter().filter(|a| a.kind != Kind::Var) {
        out += &format!("    (void){};\n", a.label);
    }
    if h.result().is_some() {
        out += "    return 0;\n";
    }
    out + "}\n"
}

/// The two files that follow from the list alone.
fn glue(root: &std::path::Path, known: &Commands) -> std::io::Result<()> {
    for (rel, text) in [(HEADER, header(known)), (GLUE, dispatch(known))] {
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
    old: Option<&Help>,
    new: &Help,
) -> std::io::Result<String> {
    let sources = || {
        let all = codemod::list_sources(root).into_iter().map(|f| f.path);
        all.filter(|p| p != HEADER && p != GLUE && !p.starts_with("src/libc/"))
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
        if let Some(old) = old {
            next = next.replace(&signature(old), &signature(new));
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
            text += &empty(new);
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
        let mut names = Names::default();
        names.own = Commands::read(text).into();
        names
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
        let (ours, theirs) = (names(LINES), names(&LINES.replace("4123", "99")));
        let (tree, _) =
            scripttext::parse("script 1 {\n    StartShow()\n    end\n}\n", &theirs).unwrap();
        let file = theirs.own.unfold(&tree);
        let mut read = file.clone();
        ours.own.fold(&mut read);
        assert_eq!(read, file);
    }

    #[test]
    fn lines_read_back() {
        let known = Commands::read(LINES);
        let lines: Vec<_> = known
            .all()
            .iter()
            .map(|h| line_of(known.owner, &own_of(h)))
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
