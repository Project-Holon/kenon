//! The text of a field script file (docs/script-editor.md): `print` writes a
//! `scripttree::Tree` as text in one fixed form, and `parse` reads text back.
//!
//! ```text
//! script 3 {
//!     LockCharacters()
//!     if flag 615 and temp0 > 2 {     // a comment
//!         result = HasItem("Liberty Pass")
//!     }
//!     Say(4)
//!     end
//! }
//! ```
//!
//! Both give the line of every part, list row and statement, in reading
//! order, so that a statement of the block view finds its place in the text.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write;
use std::sync::Arc;

use serde::Serialize;

use crate::fieldscript::{Kind, MOD_ARGS, OP_MOD_COMMAND};
use crate::scriptcode::{self, Commands};
use crate::scripthelp::{self, Answers, ArgHelp, Help};
use crate::scripttree::{Case, Part, Row, Side, Stmt, Test, Tree, Value, What, COMPARES, OWN_TEXT};

const KEYWORDS: [&str; 23] = [
    "script", "sub", "moves", "warps", "unused", "if", "else", "while", "switch", "case",
    "default", "section", "leave", "break", "continue", "goto", "call", "end", "return", "and",
    "or", "not", "flag",
];
const OP_END: u16 = 2;
const OP_CALL: u16 = 4;
const OP_RETURN: u16 = 5;
const OP_RUN: u16 = 28;
pub(crate) const OP_SET_NUMBER: u16 = 40;
const OP_COPY: u16 = 41;
/// Commands with a sign of their own: variable, sign, value.
const SIGNS: [(u16, &str); 7] = [
    (38, "+="),
    (39, "-="),
    (43, "*="),
    (44, "/="),
    (45, "%="),
    (18, "&="),
    (19, "|="),
];
/// Commands that `if`, `goto` and `leave` stand for.
const JUMPS: [u16; 2] = [30, 31];
/// The numbers of an argument that names a variable.
const VARIABLES: std::ops::Range<u32> = 0x4000..0xC000;
/// Words for numbers, by meaning.
const WORDS: [(&str, &str, u32); 8] = [
    ("direction", "up", 0),
    ("direction", "down", 1),
    ("direction", "left", 2),
    ("direction", "right", 3),
    ("yesno", "no", 0),
    ("yesno", "yes", 1),
    ("character", "player", 255),
    ("bank", "zoneText", scripthelp::ZONE_TEXT),
];
const INDENT: &str = "    ";

/// The numbers of one script body: "1 to 615, 620".
pub(crate) fn script_numbers(numbers: &[u16]) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut rest = numbers;
    while let [first, ..] = *rest {
        let run = (first..).zip(rest).take_while(|(n, k)| n == *k).count();
        // Two are as short one by one.
        if run > 2 {
            out.push(format!("{first} to {}", rest[run - 1]));
            rest = &rest[run..];
        } else {
            out.push(first.to_string());
            rest = &rest[1..];
        }
    }
    out.join(", ")
}

/// Names for numbers: the game's, with the mod's changes.
#[derive(Default, Clone)]
pub struct Names {
    /// By meaning (item, species...).
    lists: HashMap<&'static str, Arc<NameList>>,
    /// The commands that the mod adds.
    pub own: Arc<Commands>,
}

#[derive(Default, Clone)]
struct NameList {
    names: BTreeMap<u32, String>,
    /// The numbers of the names that only one number has.
    numbers: HashMap<String, u32>,
}

impl Names {
    pub fn add(&mut self, meaning: &'static str, names: impl IntoIterator<Item = (u32, String)>) {
        let plain = |name: &String| !name.is_empty() && !name.contains(['"', '{', '\n']);
        let names: BTreeMap<u32, String> =
            names.into_iter().filter(|(_, name)| plain(name)).collect();
        let mut numbers = HashMap::new();
        let mut twice = BTreeSet::new();
        for (n, name) in &names {
            let name = name.to_lowercase();
            if numbers.insert(name.clone(), *n).is_some() {
                twice.insert(name);
            }
        }
        numbers.retain(|name, _| !twice.contains(name));
        let list = NameList { names, numbers };
        self.lists.insert(meaning, Arc::new(list));
    }

    /// More names of a meaning. They win over the ones that are there.
    pub fn extend(
        &mut self,
        meaning: &'static str,
        names: impl IntoIterator<Item = (u32, String)>,
    ) {
        let known = self.lists.get(meaning);
        let mut all = known.map(|l| l.names.clone()).unwrap_or_default();
        all.extend(names);
        self.add(meaning, all);
    }

    /// What is known of a command, the game's or the mod's.
    pub fn help(&self, op: u16) -> Option<&Help> {
        scripthelp::help(op).or_else(|| self.own.help(op))
    }

    /// What is known of a call: `ModCommand` has as many values as it is
    /// given.
    pub fn help_for(&self, op: u16, args: &[Value]) -> Option<&Help> {
        match op {
            OP_MOD_COMMAND => scripthelp::mod_command(args.len().saturating_sub(1)),
            _ => self.help(op),
        }
    }

    /// What the results of a command stand for.
    pub fn gives(&self, op: u16, job: u32) -> Option<Answers> {
        match self.own.help(op) {
            Some(h) => scripthelp::asks(&h.name).then(scripthelp::yes_or_no),
            None => scripthelp::gives(op, job).cloned(),
        }
    }

    pub fn name(&self, meaning: &str, number: u32) -> Option<&str> {
        let list = self.lists.get(meaning)?;
        let name = list.names.get(&number)?;
        list.numbers
            .contains_key(&name.to_lowercase())
            .then_some(name)
    }

    pub fn number(&self, meaning: &str, name: &str) -> Option<u32> {
        let list = self.lists.get(meaning)?;
        list.numbers.get(&name.to_lowercase()).copied()
    }

    /// Every name of a meaning that stands for one number.
    pub fn all(&self, meaning: &str) -> Vec<(u32, String)> {
        let list = self.lists.get(meaning);
        let names = list.into_iter().flat_map(|l| &l.names);
        names
            .filter(|(n, _)| self.name(meaning, **n).is_some())
            .map(|(n, name)| (*n, name.clone()))
            .collect()
    }

    /// A variable as the text has it.
    pub fn var(&self, id: u16) -> String {
        match self.name("variable", id.into()) {
            Some(name) => name.into(),
            None => var_name(id),
        }
    }

    pub(crate) fn var_id(&self, name: &str) -> Option<u16> {
        // A name never looks like one of the others (`can_name_variable`).
        var_id(name).or_else(|| Some(self.number("variable", name)? as u16))
    }
}

/// The first and last line of something.
pub type Span = [u32; 2];

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Text {
    pub text: String,
    /// The first and last line (from 1) of every part, list row and
    /// statement, in reading order: a statement, then the ones inside it.
    pub lines: Vec<Span>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Error {
    /// From 1.
    pub line: u32,
    pub message: String,
}

// The names of things.

fn var_name(id: u16) -> String {
    match id {
        0x8010 => "result".into(),
        0x8011 => "speaker".into(),
        0x8000..=0x800F => format!("arg{}", id - 0x8000),
        0x8020..=0x805F => format!("temp{}", id - 0x8020),
        0x4000..=0x7FFF => format!("save_{id:04x}"),
        _ => format!("var_{id:04x}"),
    }
}

fn var_id(name: &str) -> Option<u16> {
    var_form(name).filter(|&id| is_game_variable(id))
}

/// Whether the game has a variable: the saved ones and the script's own.
/// The others read and write past the game's arrays.
pub fn is_game_variable(id: u16) -> bool {
    matches!(id, 0x4000..=0x413D | 0x8000..=0x805F)
}

/// The number a variable's name has, a variable of the game or not.
fn var_form(name: &str) -> Option<u16> {
    let after = |start: &str, radix| u16::from_str_radix(name.strip_prefix(start)?, radix).ok();
    let id = match name {
        "result" => 0x8010,
        "speaker" => 0x8011,
        _ => after("arg", 10)
            .filter(|n| *n < 16)
            .map(|n| n + 0x8000)
            .or_else(|| after("temp", 10).filter(|n| *n < 64).map(|n| n + 0x8020))
            .or_else(|| after("save_", 16))
            .or_else(|| after("var_", 16))?,
    };
    // The others are no variables for the game.
    VARIABLES.contains(&id.into()).then_some(id)
}

/// Whether the text can have this name for a saved variable.
pub fn can_name_variable(name: &str) -> bool {
    let lower = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
    name.starts_with(|c: char| c.is_ascii_lowercase())
        && name.chars().all(lower)
        && !KEYWORDS.contains(&name)
        && var_form(name).is_none()
        && !WORDS.iter().any(|w| w.1 == name)
}

/// Whether an argument can be a variable.
pub(crate) fn takes_variable(kind: Kind) -> bool {
    matches!(kind, Kind::Value | Kind::Var)
}

/// How many of a number are 1 in the text, for the meanings with a point.
fn scale(meaning: &str) -> Option<f64> {
    match meaning {
        "fixed" => Some(4096.0),
        "angle" => Some(65536.0 / 360.0),
        _ => None,
    }
}

fn signed(n: u32, kind: Kind) -> i64 {
    if kind == Kind::U32 {
        i64::from(n as i32)
    } else {
        i64::from(n as u16 as i16)
    }
}

/// The shortest decimal that gives the number back.
fn decimal(n: i64, scale: f64) -> String {
    let exact = n as f64 / scale;
    (0..12)
        .map(|digits| format!("{exact:.digits$}"))
        .find(|s| {
            s.parse::<f64>()
                .is_ok_and(|x| (x * scale).round() as i64 == n)
        })
        .unwrap_or_else(|| exact.to_string())
}

// Single things of a text, for the block view.

pub(crate) fn is_variable(n: u32) -> bool {
    VARIABLES.contains(&n)
}

pub(crate) fn value_text(value: &Value, arg: &ArgHelp, names: &Names) -> String {
    match value {
        Value::Num(n) => {
            let meaning = arg.meaning.as_deref().unwrap_or("");
            Printer::new(names).value(*n, arg.kind, meaning)
        }
        Value::Name(name) => name.clone(),
    }
}

/// The name, test, variable or comment of a statement.
pub(crate) fn head(what: &What, names: &Names) -> String {
    match what {
        What::If { test, .. } | What::While { test, .. } => test_text(test, names, false),
        What::Switch { var, .. } => names.var(*var),
        What::Section { name, .. } | What::Leave { name } | What::Continues { name } => {
            name.clone()
        }
        What::Comment { text } => text.clone(),
        _ => String::new(),
    }
}

pub(crate) fn step_name(action: u16) -> String {
    let name = scripthelp::steps().get(usize::from(action));
    name.cloned().unwrap_or_else(|| format!("Step_{action}"))
}

pub(crate) fn step_number(name: &str) -> Result<u16, String> {
    let steps = scripthelp::steps();
    let known = steps.iter().position(|s| s == name).map(|n| n as u16);
    known
        .or_else(|| name.strip_prefix("Step_")?.parse().ok())
        .ok_or_else(|| {
            let near = nearest(name, steps.iter().map(String::as_str));
            format!("There is no step {name}{near}")
        })
}

/// Reads a piece of a file: what it uses can be outside of it.
pub(crate) fn parse_piece(text: &str, names: &Names) -> Result<(Tree, Vec<Span>), Error> {
    parse_with(text, names, true)
}

pub(crate) fn parse_value(text: &str, arg: &ArgHelp, names: &Names) -> Result<Value, Error> {
    let meaning = arg.meaning.as_deref().unwrap_or("");
    Parser::only(text, names, |p| p.value(arg.kind, meaning))
}

pub(crate) fn parse_run_value(text: &str, arg: &ArgHelp, names: &Names) -> Result<Value, Error> {
    let meaning = arg.meaning.as_deref().unwrap_or("");
    Parser::only(text, names, |p| p.run_value(meaning))
}

pub(crate) fn parse_test(text: &str, names: &Names) -> Result<Test, Error> {
    Parser::only(text, names, Parser::test)
}

pub(crate) fn parse_variable(text: &str, names: &Names) -> Result<u16, Error> {
    Parser::only(text, names, |p| match p.peek().cloned() {
        Some(Token::Word(w)) => {
            let id = p.variable(&w, 1)?;
            p.at += 1;
            Ok(id)
        }
        _ => p.unexpected("A variable"),
    })
}

/// Whether a word can name a part or section.
pub(crate) fn check_name(text: &str) -> Result<String, Error> {
    Parser::only(text, &Names::default(), Parser::own_name)
}

// From the tree to text.

struct Printer<'a> {
    names: &'a Names,
    out: String,
    line: u32,
    lines: Vec<Span>,
    depth: usize,
}

impl<'a> Printer<'a> {
    fn new(names: &'a Names) -> Self {
        Printer {
            names,
            out: String::new(),
            line: 1,
            lines: Vec::new(),
            depth: 0,
        }
    }
}

/// Writes the tree as text.
pub fn print(tree: &Tree, names: &Names) -> Text {
    let mut p = Printer::new(names);
    for (i, part) in tree.parts.iter().enumerate() {
        let before = i.checked_sub(1).map(|i| &tree.parts[i]);
        if !matches!(before, None | Some(Part::Comment { .. } | Part::Blank))
            && *part != Part::Blank
        {
            p.put("", None);
        }
        let n = p.mark();
        p.part(part);
        p.done(n);
    }
    Text {
        text: p.out,
        lines: p.lines,
    }
}

impl Printer<'_> {
    /// One line of text.
    fn put(&mut self, text: &str, note: Option<&str>) {
        if !text.is_empty() || note.is_some() {
            self.out.push_str(&INDENT.repeat(self.depth));
        }
        self.out.push_str(text);
        if let Some(note) = note {
            let space = if text.is_empty() { "" } else { " " };
            let _ = write!(self.out, "{space}//");
            if !note.is_empty() {
                let _ = write!(self.out, " {note}");
            }
        }
        self.out.push('\n');
        self.line += 1;
    }

    /// Starts something at this line; `done` ends it.
    fn mark(&mut self) -> usize {
        self.lines.push([self.line; 2]);
        self.lines.len() - 1
    }

    fn done(&mut self, n: usize) {
        self.lines[n][1] = self.line - 1;
    }

    fn part(&mut self, part: &Part) {
        let open = match part {
            Part::Code { name, numbers, .. } => match numbers.as_slice() {
                [] => format!("sub {name} {{"),
                &[first, ..] => {
                    let list = script_numbers(numbers);
                    if *name == format!("script_{first}") {
                        format!("script {list} {{")
                    } else {
                        format!("script {list} {name} {{")
                    }
                }
            },
            Part::Moves { name, .. } => format!("moves {name} {{"),
            Part::Warps { name, .. } => format!("warps {name} {{"),
            Part::Unused { .. } => "unused {".into(),
            Part::Comment { text } => return self.put("", Some(text)),
            Part::Blank => return self.put("", None),
        };
        self.put(&open, None);
        self.depth += 1;
        match part {
            Part::Code { body, .. } => body.iter().for_each(|s| self.stmt(s)),
            Part::Moves { steps, end, .. } => {
                for row in steps {
                    let n = self.mark();
                    let text = row.row.map(|(action, count)| {
                        let name = step_name(action);
                        if count == 1 {
                            name
                        } else {
                            format!("{name} {count}")
                        }
                    });
                    self.put(&text.unwrap_or_default(), row.note.as_deref());
                    self.done(n);
                }
                if *end != 0 {
                    self.put(&format!("end {end}"), None);
                }
            }
            Part::Warps { rows, .. } => {
                for row in rows {
                    let n = self.mark();
                    let text = row.row.map(|r| r.map(|n| n.to_string()).join(", "));
                    self.put(&text.unwrap_or_default(), row.note.as_deref());
                    self.done(n);
                }
            }
            Part::Unused { bytes } => {
                for run in bytes.chunks(16) {
                    let hex: Vec<_> = run.iter().map(|b| format!("{b:02x}")).collect();
                    self.put(&hex.join(" "), None);
                }
            }
            Part::Comment { .. } | Part::Blank => {}
        }
        self.depth -= 1;
        self.put("}", None);
    }

    fn block(&mut self, stmts: &[Stmt]) {
        self.depth += 1;
        stmts.iter().for_each(|s| self.stmt(s));
        self.depth -= 1;
    }

    fn stmt(&mut self, stmt: &Stmt) {
        let n = self.mark();
        self.stmt_text(stmt);
        self.done(n);
    }

    fn stmt_text(&mut self, stmt: &Stmt) {
        let note = stmt.note.as_deref();
        match &stmt.what {
            What::Command { op, args } => {
                let text = self.command(*op, args);
                self.put(&text, note);
            }
            What::Run { script, args } => {
                let mut list = vec![self.value(u32::from(*script), Kind::U16, "script")];
                let meanings = run_meanings(*script);
                list.extend(args.iter().zip(meanings).map(|(a, m)| match a {
                    Value::Num(n) => self.value(*n, Kind::Value, m),
                    Value::Name(n) => n.clone(),
                }));
                let name = scripthelp::help(OP_RUN).map_or("", |h| &h.name);
                self.put(&format!("{name}({})", list.join(", ")), note);
            }
            What::If { .. } => self.if_stmt(stmt, "if"),
            What::While { test, body } => {
                self.put(
                    &format!("while {} {{", test_text(test, self.names, false)),
                    note,
                );
                self.block(body);
                self.put("}", None);
            }
            What::Switch {
                var,
                cases,
                default,
            } => {
                self.put(&format!("switch {} {{", self.names.var(*var)), note);
                self.depth += 1;
                for case in cases {
                    let values: Vec<_> = case.values.iter().map(u16::to_string).collect();
                    self.put(&format!("case {} {{", values.join(", ")), None);
                    self.block(&case.body);
                    self.put("}", None);
                }
                if let Some(default) = default {
                    self.put("default {", None);
                    self.block(default);
                    self.put("}", None);
                }
                self.depth -= 1;
                self.put("}", None);
            }
            What::Section { name, body } => {
                self.put(&format!("section {name} {{"), note);
                self.block(body);
                self.put("}", None);
            }
            What::Leave { name } => self.put(&format!("leave {name}"), note),
            What::Break => self.put("break", note),
            What::Continue => self.put("continue", note),
            What::Continues { name } => self.put(&format!("goto {name}"), note),
            What::Comment { text } => self.put("", Some(text)),
            What::Blank => self.put("", None),
        }
    }

    /// An `if`, whose line starts with `start`.
    fn if_stmt(&mut self, stmt: &Stmt, start: &str) {
        let What::If { test, then, els } = &stmt.what else {
            return;
        };
        let open = format!("{start} {} {{", test_text(test, self.names, false));
        self.put(&open, stmt.note.as_deref());
        self.block(then);
        match els.as_deref() {
            Some([one]) if matches!(one.what, What::If { .. }) => {
                let n = self.mark();
                self.if_stmt(one, "} else if");
                self.done(n);
                return;
            }
            Some(els) => {
                self.put("} else {", None);
                self.block(els);
            }
            None => {}
        }
        self.put("}", None);
    }

    fn command(&self, op: u16, args: &[Value]) -> String {
        let num = |i: usize| match args.get(i) {
            Some(Value::Num(n)) => Some(*n),
            _ => None,
        };
        match (op, args) {
            (OP_END, []) => return "end".into(),
            (OP_RETURN, []) => return "return".into(),
            (OP_CALL, [Value::Name(name)]) => return format!("call {name}"),
            _ => {}
        }
        let var = |i: usize| num(i).map(|n| self.names.var(n as u16));
        if let (Some(to), Some(n), 2) = (var(0), num(1), args.len()) {
            let value = || self.value(n, Kind::Value, "");
            if op == OP_SET_NUMBER {
                return format!("{to} = {n}");
            }
            if op == OP_COPY && VARIABLES.contains(&n) {
                return format!("{to} = {}", value());
            }
            if let Some((_, sign)) = SIGNS.iter().find(|s| s.0 == op) {
                return format!("{to} {sign} {}", value());
            }
        }
        let Some(help) = self.names.help_for(op, args) else {
            return format!("Command_{op}()");
        };
        // 0 for a result is no variable: the command gives none.
        let result = help
            .result()
            .filter(|&i| num(i).is_some_and(|n| VARIABLES.contains(&n)));
        let mut list = Vec::new();
        let mut named = Vec::new();
        for (i, (value, arg)) in args.iter().zip(&help.args).enumerate() {
            if Some(i) == result {
                continue;
            }
            let text = match value {
                Value::Num(n) => self.value(*n, arg.kind, arg.meaning.as_deref().unwrap_or("")),
                Value::Name(name) => name.clone(),
            };
            match arg.usual {
                Some(usual) if num(i) == Some(usual) => {}
                Some(_) => named.push(format!("{}: {text}", arg.label)),
                None => list.push(text),
            }
        }
        list.extend(named);
        let call = format!("{}({})", help.name, list.join(", "));
        match result.and_then(var) {
            Some(to) => format!("{to} = {call}"),
            None => call,
        }
    }

    fn value(&self, n: u32, kind: Kind, meaning: &str) -> String {
        if meaning == "command" {
            return match self.names.own.key_name(n) {
                Some(name) => format!("\"{name}\""),
                None => format!("0x{n:08X}"),
            };
        }
        if takes_variable(kind) && VARIABLES.contains(&n) {
            return self.names.var(n as u16);
        }
        if let Some(word) = WORDS.iter().find(|w| w.0 == meaning && w.2 == n) {
            return word.1.into();
        }
        if let Some(name) = self.names.name(meaning, n) {
            return format!("\"{name}\"");
        }
        if let Some(scale) = scale(meaning) {
            return decimal(signed(n, kind), scale);
        }
        if meaning == "signed" {
            return signed(n, kind).to_string();
        }
        n.to_string()
    }
}

/// A value of a mod's command: the game reads 16384 and up as a variable,
/// so a number stops at 16383.
fn mod_value(value: &Value, line: u32) -> Result<(), Error> {
    match value {
        Value::Num(n) if *n >= VARIABLES.end => error(
            line,
            "A value of a mod's command is a variable or a number up to 16383",
        ),
        _ => Ok(()),
    }
}

/// What the values for a shared script stand for, as far as that is known.
fn run_meanings(script: u16) -> impl Iterator<Item = &'static str> {
    let args = scripthelp::shared(script).map_or(&[][..], |h| &h.args);
    args.iter()
        .map(|a| a.meaning.as_deref().unwrap_or(""))
        .chain(std::iter::repeat(""))
}

fn number_or_var(n: u16, names: &Names) -> String {
    if VARIABLES.contains(&n.into()) {
        names.var(n)
    } else {
        n.to_string()
    }
}

pub(crate) fn side_text(side: Side, names: &Names) -> String {
    match side {
        Side::Num(n) => n.to_string(),
        Side::Var(n) => number_or_var(n, names),
    }
}

/// The flag of a test. It can be the flag of a variable's number.
pub(crate) fn flag_text(flag: u16, names: &Names) -> String {
    match names.name("flag", flag.into()) {
        Some(name) => format!("\"{name}\""),
        None => number_or_var(flag, names),
    }
}

/// A test; `inside` another one, `and` and `or` get brackets.
fn test_text(test: &Test, names: &Names, inside: bool) -> String {
    let (left, word, right) = match test {
        Test::Compare { left, how, right } => {
            let how = COMPARES.get(usize::from(*how)).unwrap_or(&"?");
            let side = |side: &Side| side_text(*side, names);
            return format!("{} {how} {}", side(left), side(right));
        }
        Test::Flag { flag, set } => {
            let not = if *set { "" } else { "not " };
            return format!("{not}flag {}", flag_text(*flag, names));
        }
        Test::And { left, right } => (left, "and", right),
        Test::Or { left, right } => (left, "or", right),
    };
    // The same word again on the right needs none: it is read that way.
    let same = matches!(
        (test, right.as_ref()),
        (Test::And { .. }, Test::And { .. }) | (Test::Or { .. }, Test::Or { .. })
    );
    let text = format!(
        "{} {word} {}",
        test_text(left, names, true),
        test_text(right, names, !same)
    );
    if inside {
        format!("({text})")
    } else {
        text
    }
}

// From text to the tree.

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Word(String),
    /// A number as written, without its sign.
    Number(String),
    Name(String),
    Sign(&'static str),
    Comment(String),
    /// The bytes of an `unused` part, up to its end.
    Bytes(Vec<u8>),
    Line,
}

fn error<T>(line: u32, message: impl Into<String>) -> Result<T, Error> {
    Err(Error {
        line,
        message: message.into(),
    })
}

const TOKEN_SIGNS: [&str; 24] = [
    "+=", "-=", "*=", "/=", "%=", "&=", "|=", "==", "!=", "<=", ">=", "<", ">", "=", "(", ")", "{",
    "}", ",", ":", "-", "+", "@", ";",
];

fn tokens(text: &str) -> Result<Vec<(Token, u32)>, Error> {
    let mut out: Vec<(Token, u32)> = Vec::new();
    let mut unused: Option<(Vec<u8>, u32)> = None;
    for (line, full) in (1..).zip(text.lines()) {
        if let Some((bytes, _)) = &mut unused {
            let rest = full.trim();
            if !rest.starts_with('}') {
                if rest.contains("//") {
                    return error(line, "Comments cannot be between the bytes");
                }
                for pair in rest.split_whitespace() {
                    match u8::from_str_radix(pair, 16) {
                        Ok(b) if pair.len() == 2 => bytes.push(b),
                        _ => return error(line, format!("{pair} is not a byte in hex")),
                    }
                }
                continue;
            }
            let (bytes, _) = unused.take().unwrap_or_default();
            out.push((Token::Bytes(bytes), line));
        }
        let mut rest = full.trim_start();
        while !rest.is_empty() {
            let (token, after) = token(rest).map_err(|message| Error { line, message })?;
            out.push((token, line));
            rest = after.trim_start();
        }
        out.push((Token::Line, line));
        if let [.., (Token::Word(w), _), (Token::Sign("{"), _), (Token::Line, _)] = out.as_slice() {
            let first = out.len() == 3 || out[out.len() - 4].0 == Token::Line;
            if w == "unused" && first {
                unused = Some((Vec::new(), line));
            }
        }
    }
    if let Some((_, line)) = unused {
        return error(line, "This has no } at its end");
    }
    Ok(out)
}

/// The first token of a line's rest, and what is after it.
fn token(rest: &str) -> Result<(Token, &str), String> {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    if let Some(comment) = rest.strip_prefix("//") {
        let comment = comment.strip_prefix(' ').unwrap_or(comment).trim_end();
        return Ok((Token::Comment(comment.to_string()), ""));
    }
    if let Some(name) = rest.strip_prefix('"') {
        let (name, after) = name
            .split_once('"')
            .ok_or("This name has no \" at its end")?;
        return Ok((Token::Name(name.to_string()), after));
    }
    if rest.starts_with(|c: char| c.is_ascii_digit()) {
        let end = rest.find(|c| !word(c) && c != '.').unwrap_or(rest.len());
        return Ok((Token::Number(rest[..end].to_string()), &rest[end..]));
    }
    if rest.starts_with(word) {
        let end = rest.find(|c| !word(c)).unwrap_or(rest.len());
        return Ok((Token::Word(rest[..end].to_string()), &rest[end..]));
    }
    match TOKEN_SIGNS.iter().find(|s| rest.starts_with(**s)) {
        Some(sign) => Ok((Token::Sign(sign), &rest[sign.len()..])),
        None => Err(format!(
            "{} does not belong here",
            rest.chars().next().unwrap_or(' ')
        )),
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Target {
    Code,
    List,
}

struct Parser<'a> {
    names: &'a Names,
    tokens: Vec<(Token, u32)>,
    at: usize,
    lines: Vec<Span>,
    /// The names used for parts, to look up when every part is read.
    uses: Vec<(u32, String, Target)>,
    sections: Vec<String>,
    loops: usize,
    /// Reads a piece of a file: what it uses can be outside of it.
    piece: bool,
}

/// Reads text into a tree, and gives the lines of every part, list row and
/// statement.
pub fn parse(text: &str, names: &Names) -> Result<(Tree, Vec<Span>), Error> {
    parse_with(text, names, false)
}

fn parse_with(text: &str, names: &Names, piece: bool) -> Result<(Tree, Vec<Span>), Error> {
    let mut p = Parser::new(text, names, piece)?;
    let mut parts = Vec::new();
    let mut known: BTreeMap<String, Target> = BTreeMap::new();
    let mut numbers = BTreeSet::new();
    let mut blank = false;
    while let Some((token, line)) = p.tokens.get(p.at).cloned() {
        match token {
            Token::Line => {
                p.at += 1;
                blank = true;
                continue;
            }
            Token::Comment(text) => {
                p.at += 1;
                if blank && matches!(parts.last(), Some(Part::Comment { .. })) {
                    p.lines.push([line - 1; 2]);
                    parts.push(Part::Blank);
                }
                p.lines.push([line; 2]);
                parts.push(Part::Comment { text });
                p.end_line()?;
            }
            _ => {
                if blank && matches!(parts.last(), Some(Part::Comment { .. })) {
                    p.lines.push([line - 1; 2]);
                    parts.push(Part::Blank);
                }
                let n = p.mark(line);
                let part = p.part()?;
                p.done(n);
                let target = match &part {
                    Part::Code {
                        name, numbers: own, ..
                    } => {
                        for n in own {
                            if !numbers.insert(*n) {
                                return error(line, format!("Script {n} is there twice"));
                            }
                        }
                        Some((name, Target::Code))
                    }
                    Part::Moves { name, .. } | Part::Warps { name, .. } => {
                        Some((name, Target::List))
                    }
                    _ => None,
                };
                if let Some((name, target)) = target {
                    if known.insert(name.clone(), target).is_some() {
                        return error(line, format!("There are two parts named {name}"));
                    }
                }
                parts.push(part);
                if let Some((Token::Comment(text), line)) = p.tokens.get(p.at).cloned() {
                    p.at += 1;
                    p.lines.push([line; 2]);
                    parts.push(Part::Comment { text });
                }
                p.end_line()?;
            }
        }
        blank = false;
    }
    if piece {
        return Ok((Tree { parts }, p.lines));
    }
    let last = p.tokens.last().map_or(1, |t| t.1);
    if let Some((n, _)) = (1..).zip(&numbers).find(|(n, k)| n != *k) {
        return error(
            last,
            format!("There is no script {n}. The numbers have no gaps"),
        );
    }
    for (line, name, target) in &p.uses {
        match known.get(name) {
            None => {
                let near = nearest(name, known.keys().map(String::as_str));
                return error(*line, format!("Nothing is named {name}{near}"));
            }
            Some(t) if t != target => {
                let what = if *target == Target::Code {
                    "a script or sub"
                } else {
                    "a list"
                };
                return error(*line, format!("{name} is not {what}"));
            }
            Some(_) => {}
        }
    }
    Ok((Tree { parts }, p.lines))
}

/// The known word that a wrong one is closest to, as the end of a message.
fn nearest<'a>(wrong: &str, known: impl Iterator<Item = &'a str>) -> String {
    let wrong = wrong.to_lowercase();
    let limit = wrong.len() / 3 + 1;
    known
        .map(|k| (distance(&wrong, &k.to_lowercase()), k))
        .min_by_key(|(d, _)| *d)
        .filter(|(d, _)| *d <= limit)
        .map(|(_, k)| format!(". Did you mean {k}?"))
        .unwrap_or_default()
}

/// How many letters have to change to make one word of the other.
fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut corner = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let change = corner + usize::from(x != *y);
            corner = row[j + 1];
            row[j + 1] = change.min(row[j] + 1).min(corner + 1);
        }
    }
    row[b.len()]
}

/// Takes the blank lines off the start and the end.
fn trim<T>(list: &mut Vec<T>, blank: impl Fn(&T) -> bool) {
    while list.last().is_some_and(&blank) {
        list.pop();
    }
}

impl<'a> Parser<'a> {
    fn new(text: &str, names: &'a Names, piece: bool) -> Result<Self, Error> {
        Ok(Parser {
            names,
            tokens: tokens(text)?,
            at: 0,
            lines: Vec::new(),
            uses: Vec::new(),
            sections: Vec::new(),
            loops: 0,
            piece,
        })
    }

    /// Starts something at a line; `done` ends it at the last token taken.
    fn mark(&mut self, line: u32) -> usize {
        self.lines.push([line; 2]);
        self.lines.len() - 1
    }

    fn done(&mut self, n: usize) {
        self.lines[n][1] = self.tokens[self.at.max(1) - 1].1;
    }

    /// Reads all of a short text as one thing.
    fn only<T>(
        text: &str,
        names: &'a Names,
        read: impl FnOnce(&mut Self) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let mut p = Parser::new(text, names, true)?;
        let got = read(&mut p)?;
        p.finish()?;
        Ok(got)
    }

    /// Nothing but blank lines is left.
    fn finish(&mut self) -> Result<(), Error> {
        self.skip_lines();
        match self.peek() {
            None => Ok(()),
            _ => self.unexpected("Nothing more"),
        }
    }

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.at).map(|t| &t.0)
    }

    fn line(&self) -> u32 {
        let t = self.tokens.get(self.at).or(self.tokens.last());
        t.map_or(1, |t| t.1)
    }

    fn fail<T>(&self, message: impl Into<String>) -> Result<T, Error> {
        error(self.line(), message)
    }

    /// Fails at the token there is now.
    fn unexpected<T>(&self, wanted: &str) -> Result<T, Error> {
        let found = match self.peek() {
            Some(Token::Word(w) | Token::Number(w)) => format!(", not {w}"),
            Some(Token::Name(n)) => format!(", not \"{n}\""),
            Some(Token::Sign(s)) => format!(", not {s}"),
            Some(Token::Comment(_)) => ", not a comment".into(),
            _ => String::new(),
        };
        self.fail(format!("{wanted} belongs here{found}"))
    }

    fn sign(&mut self, sign: &str) -> bool {
        let yes = matches!(self.peek(), Some(Token::Sign(s)) if *s == sign);
        self.at += usize::from(yes);
        yes
    }

    fn need(&mut self, sign: &str) -> Result<(), Error> {
        if self.sign(sign) {
            Ok(())
        } else {
            self.unexpected(sign)
        }
    }

    fn word(&mut self, word: &str) -> bool {
        let yes = matches!(self.peek(), Some(Token::Word(w)) if w == word);
        self.at += usize::from(yes);
        yes
    }

    /// The name of a part or section.
    fn own_name(&mut self) -> Result<String, Error> {
        match self.peek() {
            Some(Token::Word(w)) if !KEYWORDS.contains(&w.as_str()) => {
                let w = w.clone();
                self.at += 1;
                Ok(w)
            }
            _ => self.unexpected("A name"),
        }
    }

    /// A whole number from 0 to `max`.
    fn whole(&mut self, max: u32) -> Result<u32, Error> {
        let minus = self.sign("-");
        let Some(Token::Number(text)) = self.peek() else {
            return self.unexpected("A number");
        };
        let value = match text.strip_prefix("0x") {
            Some(hex) => i64::from_str_radix(hex, 16).ok(),
            None => text.parse::<i64>().ok(),
        };
        let Some(n) = value else {
            return self.fail(format!("{text} is not a whole number"));
        };
        // -1 is the highest number, as the game counts.
        let n = if minus { i64::from(max) + 1 - n } else { n };
        let smallest = if minus { i64::from(max / 2) } else { 0 };
        if n < smallest || n > i64::from(max) {
            return self.fail(format!("{text} does not fit. The highest is {max}"));
        }
        self.at += 1;
        Ok(n as u32)
    }

    fn u16(&mut self) -> Result<u16, Error> {
        Ok(self.whole(0xFFFF)? as u16)
    }

    /// The end of a line, or a comment before it, which is not taken.
    fn end_line(&mut self) -> Result<(), Error> {
        match self.peek() {
            Some(Token::Line) => {
                self.at += 1;
                Ok(())
            }
            None => Ok(()),
            _ => self.unexpected("A new line"),
        }
    }

    fn note(&mut self) -> Option<String> {
        let Some(Token::Comment(c)) = self.peek() else {
            return None;
        };
        let c = c.clone();
        self.at += 1;
        Some(c)
    }

    /// Opens a block: `{`, and a comment beside it.
    fn open(&mut self) -> Result<Option<String>, Error> {
        self.need("{")?;
        let note = self.note();
        self.end_line()?;
        Ok(note)
    }

    fn part(&mut self) -> Result<Part, Error> {
        let start = self.line();
        if self.word("script") {
            let mut numbers = Vec::new();
            loop {
                let first = self.u16()?;
                let to = matches!(self.peek(), Some(Token::Word(w)) if w == "to")
                    && matches!(self.tokens.get(self.at + 1), Some((Token::Number(_), _)));
                let last = if to && self.word("to") {
                    self.u16()?
                } else {
                    first
                };
                if last < first {
                    return error(start, format!("{first} to {last} goes down"));
                }
                numbers.extend(first..=last);
                if !self.sign(",") {
                    break;
                }
            }
            if numbers.contains(&0) {
                return error(start, "Scripts are counted from 1");
            }
            let name = if matches!(self.peek(), Some(Token::Sign("{"))) {
                format!("script_{}", numbers[0])
            } else {
                self.own_name()?
            };
            let body = self.body(start)?;
            return Ok(Part::Code {
                name,
                numbers,
                body,
            });
        }
        if self.word("sub") {
            let name = self.own_name()?;
            let body = self.body(start)?;
            return Ok(Part::Code {
                name,
                numbers: Vec::new(),
                body,
            });
        }
        if self.word("moves") {
            let name = self.own_name()?;
            let mut end = 0;
            let steps = self.rows(start, |p| {
                if p.word("end") {
                    end = p.u16()?;
                    return Ok(None);
                }
                let Some(Token::Word(w)) = p.peek().cloned() else {
                    return p.unexpected("A step");
                };
                let action = step_number(&w).or_else(|e| p.fail(e))?;
                p.at += 1;
                let count = match p.peek() {
                    Some(Token::Number(_)) => p.u16()?,
                    _ => 1,
                };
                Ok(Some((action, count)))
            })?;
            return Ok(Part::Moves { name, steps, end });
        }
        if self.word("warps") {
            let name = self.own_name()?;
            let rows = self.rows(start, |p| {
                let mut row = [0; 5];
                for (i, n) in row.iter_mut().enumerate() {
                    if i > 0 {
                        p.need(",")?;
                    }
                    *n = p.u16()?;
                }
                if row[0] == 0xFFFF {
                    return p.fail("65535 is the end of the list, not a message");
                }
                Ok(Some(row))
            })?;
            return Ok(Part::Warps { name, rows });
        }
        if self.word("unused") {
            self.open()?;
            let Some(Token::Bytes(bytes)) = self.peek().cloned() else {
                return self.unexpected("A byte in hex");
            };
            self.at += 1;
            self.need("}")?;
            return Ok(Part::Unused { bytes });
        }
        self.unexpected("script, sub, moves or warps")
    }

    /// The statements of a script or sub.
    fn body(&mut self, start: u32) -> Result<Vec<Stmt>, Error> {
        let note = self.open()?;
        self.block(start, note)
    }

    /// The lines of a list, up to its end. `read` gives None for a line
    /// that is no row.
    fn rows<T>(
        &mut self,
        start: u32,
        mut read: impl FnMut(&mut Self) -> Result<Option<T>, Error>,
    ) -> Result<Vec<Row<T>>, Error> {
        let mut rows: Vec<Row<T>> = Vec::new();
        if let Some(note) = self.open()? {
            self.lines.push([start; 2]);
            rows.push(Row {
                row: None,
                note: Some(note),
            });
        }
        loop {
            let line = self.line();
            match self.peek() {
                None => return error(start, "This has no } at its end"),
                Some(Token::Sign("}")) => {
                    self.at += 1;
                    let before = rows.len();
                    trim(&mut rows, |r| r.row.is_none() && r.note.is_none());
                    self.lines
                        .truncate(self.lines.len() - (before - rows.len()));
                    return Ok(rows);
                }
                Some(Token::Line) => {
                    self.at += 1;
                    let last = rows.last();
                    if last.is_some_and(|r| r.row.is_some() || r.note.is_some()) {
                        self.lines.push([line; 2]);
                        rows.push(Row {
                            row: None,
                            note: None,
                        });
                    }
                }
                Some(Token::Comment(_)) => {
                    self.lines.push([line; 2]);
                    let note = self.note();
                    rows.push(Row { row: None, note });
                    self.end_line()?;
                }
                Some(_) => {
                    let row = read(self)?;
                    let note = self.note();
                    if row.is_some() || note.is_some() {
                        self.lines.push([line; 2]);
                        rows.push(Row { row, note });
                    }
                    self.end_line()?;
                }
            }
        }
    }

    /// The statements up to the `}` that closes them, which is taken.
    /// `first` is a comment beside the `{`.
    fn block(&mut self, start: u32, first: Option<String>) -> Result<Vec<Stmt>, Error> {
        let mut out: Vec<Stmt> = Vec::new();
        if let Some(text) = first {
            self.lines.push([start; 2]);
            out.push(What::Comment { text }.into());
        }
        loop {
            let line = self.line();
            match self.peek() {
                None => return error(start, "This has no } at its end"),
                Some(Token::Sign("}")) => {
                    self.at += 1;
                    let before = out.len();
                    trim(&mut out, |s| s.what == What::Blank);
                    self.lines.truncate(self.lines.len() - (before - out.len()));
                    return Ok(out);
                }
                Some(Token::Line) => {
                    self.at += 1;
                    if out.last().is_some_and(|s| s.what != What::Blank) {
                        self.lines.push([line; 2]);
                        out.push(What::Blank.into());
                    }
                }
                Some(Token::Comment(text)) => {
                    let text = text.clone();
                    self.at += 1;
                    self.lines.push([line; 2]);
                    out.push(What::Comment { text }.into());
                    self.end_line()?;
                }
                Some(_) => {
                    let n = self.mark(line);
                    let mut stmt = self.stmt()?;
                    self.done(n);
                    let blocks = !stmt.what.blocks_mut().is_empty();
                    let after = self.line();
                    match self.note() {
                        Some(text) if blocks => {
                            out.push(stmt);
                            self.lines.push([after; 2]);
                            out.push(What::Comment { text }.into());
                        }
                        note => {
                            if !blocks {
                                stmt.note = note;
                            }
                            out.push(stmt);
                        }
                    }
                    self.end_line()?;
                }
            }
        }
    }

    fn stmt(&mut self) -> Result<Stmt, Error> {
        let line = self.line();
        let Some(Token::Word(word)) = self.peek().cloned() else {
            return self.unexpected("A command");
        };
        self.at += 1;
        let command = |op, args| What::Command { op, args }.into();
        Ok(match word.as_str() {
            "if" => return self.if_stmt(line),
            "while" => {
                let test = self.test()?;
                let note = self.open()?;
                self.loops += 1;
                let body = self.block(line, None)?;
                self.loops -= 1;
                Stmt {
                    note,
                    what: What::While { test, body },
                }
            }
            "switch" => return self.switch(line),
            "section" => {
                let name = self.own_name()?;
                let note = self.open()?;
                self.sections.push(name.clone());
                let body = self.block(line, None)?;
                self.sections.pop();
                Stmt {
                    note,
                    what: What::Section { name, body },
                }
            }
            "leave" => {
                let name = self.own_name()?;
                if !self.piece && !self.sections.contains(&name) {
                    return error(line, format!("There is no section {name} around this"));
                }
                What::Leave { name }.into()
            }
            "break" | "continue" => {
                if !self.piece && self.loops == 0 {
                    return error(line, format!("{word} works only in a while"));
                }
                if word == "break" {
                    What::Break.into()
                } else {
                    What::Continue.into()
                }
            }
            "goto" => {
                let name = self.target(Target::Code)?;
                What::Continues { name }.into()
            }
            "call" => {
                let name = self.target(Target::Code)?;
                command(OP_CALL, vec![Value::Name(name)])
            }
            "end" => command(OP_END, Vec::new()),
            "return" => command(OP_RETURN, Vec::new()),
            w if KEYWORDS.contains(&w) => {
                self.at -= 1;
                return self.unexpected("A command");
            }
            _ => match self.peek() {
                Some(Token::Sign("(")) => self.command(&word, None)?.into(),
                Some(Token::Sign("=")) => {
                    let to = self.variable(&word, line)?;
                    self.at += 1;
                    self.assign(to)?.into()
                }
                Some(Token::Sign(s)) => {
                    let Some((op, _)) = SIGNS.iter().find(|x| x.1 == *s) else {
                        return self.unexpected("(");
                    };
                    let to = self.variable(&word, line)?;
                    self.at += 1;
                    let value = self.value(Kind::Value, "")?;
                    command(*op, vec![Value::Num(to.into()), value])
                }
                _ => return self.unexpected("( or ="),
            },
        })
    }

    /// The rest of an `if`, after the word.
    fn if_stmt(&mut self, line: u32) -> Result<Stmt, Error> {
        let test = self.test()?;
        let note = self.open()?;
        let then = self.block(line, None)?;
        // The else can stand on a line of its own.
        let here = self.at;
        while matches!(self.peek(), Some(Token::Line)) {
            self.at += 1;
        }
        let line = self.line();
        let els = if !self.word("else") {
            self.at = here;
            None
        } else if self.word("if") {
            let n = self.mark(line);
            let inner = self.if_stmt(line)?;
            self.done(n);
            Some(vec![inner])
        } else {
            let note = self.open()?;
            Some(self.block(line, note)?)
        };
        Ok(Stmt {
            note,
            what: What::If { test, then, els },
        })
    }

    fn switch(&mut self, line: u32) -> Result<Stmt, Error> {
        let Some(Token::Word(word)) = self.peek().cloned() else {
            return self.unexpected("A variable");
        };
        let var = self.variable(&word, line)?;
        self.at += 1;
        let note = self.open()?;
        let mut cases: Vec<Case> = Vec::new();
        let mut default = None;
        // Comments between the cases go into the next one.
        let mut loose: Vec<Stmt> = Vec::new();
        loop {
            let here = self.line();
            match self.peek().cloned() {
                None => return error(line, "This has no } at its end"),
                Some(Token::Line) => self.at += 1,
                Some(Token::Comment(text)) => {
                    self.at += 1;
                    self.lines.push([here; 2]);
                    loose.push(What::Comment { text }.into());
                    self.end_line()?;
                }
                Some(Token::Sign("}")) => {
                    self.at += 1;
                    break;
                }
                Some(Token::Word(w)) if w == "case" && default.is_none() => {
                    self.at += 1;
                    let mut values = vec![self.u16()?];
                    while self.sign(",") {
                        values.push(self.u16()?);
                    }
                    let first = self.open()?;
                    let mut body = std::mem::take(&mut loose);
                    body.extend(self.block(here, first)?);
                    cases.push(Case { values, body });
                }
                Some(Token::Word(w)) if w == "default" && default.is_none() => {
                    self.at += 1;
                    let first = self.open()?;
                    let mut body = std::mem::take(&mut loose);
                    body.extend(self.block(here, first)?);
                    default = Some(body);
                }
                Some(_) if default.is_some() => {
                    return self.fail("The default is the last one in a switch");
                }
                Some(_) => return self.unexpected("case or default"),
            }
        }
        if cases.is_empty() {
            return error(line, "A switch has at least one case");
        }
        if let Some(last) = default.as_mut().or(cases.last_mut().map(|c| &mut c.body)) {
            last.append(&mut loose);
        }
        Ok(Stmt {
            note,
            what: What::Switch {
                var,
                cases,
                default,
            },
        })
    }

    fn target(&mut self, target: Target) -> Result<String, Error> {
        let line = self.line();
        let name = self.own_name()?;
        self.uses.push((line, name.clone(), target));
        Ok(name)
    }

    fn variable(&self, word: &str, line: u32) -> Result<u16, Error> {
        if let Some(id) = self.names.var_id(word) {
            return Ok(id);
        }
        let list = self.names.lists.get("variable");
        let known = list.into_iter().flat_map(|l| l.names.values());
        let near = match nearest(word, known.map(String::as_str)).as_str() {
            "" => {
                ". Variables are result, temp0 to temp63, arg0 to arg15 and the saved ones, save_4000 to save_413d".into()
            }
            near => near.to_string(),
        };
        error(line, format!("{word} is not a variable{near}"))
    }

    /// What comes after `variable =`.
    fn assign(&mut self, to: u16) -> Result<What, Error> {
        let next = self.tokens.get(self.at + 1).map(|t| &t.0);
        match (self.peek().cloned(), next) {
            (Some(Token::Word(name)), Some(Token::Sign("("))) => {
                self.at += 1;
                self.command(&name, Some(to))
            }
            (Some(Token::Word(name)), _) => {
                let from = self.variable(&name, self.line())?;
                self.at += 1;
                Ok(What::Command {
                    op: OP_COPY,
                    args: vec![Value::Num(to.into()), Value::Num(from.into())],
                })
            }
            _ => Ok(What::Command {
                op: OP_SET_NUMBER,
                args: vec![Value::Num(to.into()), Value::Num(self.u16()?.into())],
            }),
        }
    }

    /// The arguments of a command, from the `(`. `to` takes its result.
    fn command(&mut self, name: &str, to: Option<u16>) -> Result<What, Error> {
        let line = self.line();
        let names = self.names;
        let Some(help) = scripthelp::by_name(name).or_else(|| names.own.by_name(name)) else {
            let mut all: Vec<&str> = scripthelp::all().map(|h| h.name.as_str()).collect();
            all.extend(names.own.all().iter().map(|h| h.name.as_str()));
            let near = nearest(name, all.into_iter());
            return error(line, format!("There is no command {name}{near}"));
        };
        if JUMPS.contains(&help.op) {
            return error(line, "Use if, goto or leave in place of a jump");
        }
        self.need("(")?;
        if help.op == OP_RUN || help.op == OP_MOD_COMMAND {
            if to.is_some() {
                return error(line, format!("{name} gives no result"));
            }
            return match help.op {
                OP_RUN => self.run(),
                _ => self.mod_call(),
            };
        }
        let mut args: Vec<Option<Value>> = vec![None; help.args.len()];
        let result = help.result();
        if let Some(to) = to {
            let Some(i) = result else {
                return error(line, format!("{name} gives no result"));
            };
            args[i] = Some(Value::Num(to.into()));
        }
        // The ones that have to be there, in their order.
        let plain: Vec<usize> = (0..args.len())
            .filter(|&i| args[i].is_none() && help.args[i].usual.is_none())
            .collect();
        let mut plain = plain.into_iter();
        let mut named = false;
        self.skip_lines();
        while !self.sign(")") {
            let label = match (self.peek(), self.tokens.get(self.at + 1)) {
                (Some(Token::Word(w)), Some((Token::Sign(":"), _))) => Some(w.clone()),
                _ => None,
            };
            let i = if let Some(label) = label {
                let Some(i) = help.args.iter().position(|a| a.label == label) else {
                    return self.fail(format!("{} has no {label}", usage(help, to)));
                };
                if args[i].is_some() {
                    return self.fail(format!("{label} is there twice"));
                }
                self.at += 2;
                named = true;
                i
            } else {
                match plain.next().filter(|&i| !named && args[i].is_none()) {
                    Some(i) => i,
                    None => return self.fail(format!("Too much for {}", usage(help, to))),
                }
            };
            let ArgHelp { kind, meaning, .. } = &help.args[i];
            args[i] = Some(self.value(*kind, meaning.as_deref().unwrap_or(""))?);
            self.skip_lines();
            if !self.sign(",") {
                self.need(")")?;
                break;
            }
            self.skip_lines();
        }
        let args = args
            .into_iter()
            .zip(&help.args)
            .map(|(value, arg)| value.or(arg.usual.map(Value::Num)))
            .collect::<Option<Vec<_>>>();
        match args {
            Some(args) if help.op >= scriptcode::OWN => {
                let values = args.iter().zip(&help.args);
                for (value, _) in values.filter(|(_, a)| a.kind == Kind::Value) {
                    mod_value(value, line)?;
                }
                Ok(What::Command { op: help.op, args })
            }
            Some(args) => Ok(What::Command { op: help.op, args }),
            None => error(line, format!("Too little for {}", usage(help, to))),
        }
    }

    /// The arguments of `ModCommand`: a command and its values.
    fn mod_call(&mut self) -> Result<What, Error> {
        self.skip_lines();
        let mut args = vec![self.value(Kind::U32, "command")?];
        self.skip_lines();
        while self.sign(",") {
            self.skip_lines();
            if args.len() > MOD_ARGS {
                return self.fail(format!(
                    "A command of a mod takes {MOD_ARGS} values at most"
                ));
            }
            let line = self.line();
            let value = self.value(Kind::Value, "")?;
            mod_value(&value, line)?;
            args.push(value);
            self.skip_lines();
        }
        self.need(")")?;
        Ok(What::Command {
            op: OP_MOD_COMMAND,
            args,
        })
    }

    /// A command of a mod: `"Name"` of this mod, `"namespace:Name"` of
    /// another, or its key.
    fn command_key(&mut self) -> Result<Value, Error> {
        let Some(Token::Name(name)) = self.peek().cloned() else {
            return Ok(Value::Num(self.whole(u32::MAX)?));
        };
        let key = match name.split_once(':') {
            Some((space, command)) if !space.is_empty() && !command.is_empty() => {
                scriptcode::key(space, command)
            }
            Some(_) => return self.fail(format!("\"{name}\" is no command of a mod")),
            None => match self.names.own.by_name(&name) {
                Some(_) => self.names.own.key(&name),
                None => return self.fail(format!("This mod has no command {name}")),
            },
        };
        self.at += 1;
        Ok(Value::Num(key))
    }

    /// The arguments of `RunScript`: a script number and its values.
    fn run(&mut self) -> Result<What, Error> {
        self.skip_lines();
        let Value::Num(script) = self.value(Kind::U16, "script")? else {
            return self.unexpected("A script");
        };
        let script = script as u16;
        let mut args = Vec::new();
        self.skip_lines();
        while self.sign(",") {
            self.skip_lines();
            if args.len() == 16 {
                return self.fail("A shared script takes 16 values at most");
            }
            let meaning = run_meanings(script).nth(args.len()).unwrap_or("");
            args.push(self.run_value(meaning)?);
            self.skip_lines();
        }
        self.need(")")?;
        Ok(What::Run { script, args })
    }

    fn run_value(&mut self, meaning: &str) -> Result<Value, Error> {
        if self.word(OWN_TEXT) {
            Ok(Value::Name(OWN_TEXT.into()))
        } else {
            self.value(Kind::Value, meaning)
        }
    }

    /// New lines inside brackets do not end the statement.
    fn skip_lines(&mut self) {
        while matches!(self.peek(), Some(Token::Line)) {
            self.at += 1;
        }
    }

    fn value(&mut self, kind: Kind, meaning: &str) -> Result<Value, Error> {
        if meaning == "command" {
            return self.command_key();
        }
        let line = self.line();
        let max = match kind {
            Kind::U8 => 0xFF,
            Kind::U32 => u32::MAX,
            Kind::Value | Kind::Var | Kind::U16 => 0xFFFF,
            Kind::Code => return Ok(Value::Name(self.target(Target::Code)?)),
            Kind::Data => return Ok(Value::Name(self.target(Target::List)?)),
        };
        match self.peek().cloned() {
            Some(Token::Name(name)) => {
                let list = self.names.lists.get(meaning);
                let found = list.and_then(|l| l.numbers.get(&name.to_lowercase()));
                let Some(&n) = found else {
                    return match list {
                        Some(l) => {
                            let near = nearest(&name, l.names.values().map(String::as_str));
                            self.fail(format!("No {meaning} is named {name}{near}"))
                        }
                        None => self.unexpected("A number"),
                    };
                };
                self.at += 1;
                Ok(Value::Num(n))
            }
            Some(Token::Word(word)) => {
                let known = WORDS.iter().find(|w| w.0 == meaning && w.1 == word);
                if let Some(known) = known {
                    self.at += 1;
                    return Ok(Value::Num(known.2));
                }
                if !takes_variable(kind) {
                    return match self.names.var_id(&word) {
                        Some(_) => self.fail("A variable does not work here, only a number"),
                        None => self.unexpected("A number"),
                    };
                }
                let id = u32::from(self.variable(&word, line)?);
                self.at += 1;
                Ok(Value::Num(id))
            }
            _ => {
                let n = match scale(meaning) {
                    Some(scale) => self.scaled(scale, kind)?,
                    None => self.whole(max)?,
                };
                if takes_variable(kind) && VARIABLES.contains(&n) {
                    return error(line, "Numbers from 16384 to 49151 stand for variables here");
                }
                Ok(Value::Num(n))
            }
        }
    }

    /// A number that can have a point.
    fn scaled(&mut self, scale: f64, kind: Kind) -> Result<u32, Error> {
        let minus = self.sign("-");
        let Some(Token::Number(text)) = self.peek() else {
            return self.unexpected("A number");
        };
        let Ok(x) = text.parse::<f64>() else {
            return self.fail(format!("{text} is not a number"));
        };
        let n = (if minus { -x } else { x } * scale).round();
        let (low, high) = if kind == Kind::U32 {
            (f64::from(i32::MIN), f64::from(u32::MAX))
        } else {
            (f64::from(i16::MIN), f64::from(u16::MAX))
        };
        if n < low || n > high {
            return self.fail(format!("{text} does not fit"));
        }
        self.at += 1;
        let n = n as i64;
        Ok(if kind == Kind::U32 {
            n as u32
        } else {
            u32::from(n as u16)
        })
    }

    fn test(&mut self) -> Result<Test, Error> {
        let left = self.both()?;
        if !self.word("or") {
            return Ok(left);
        }
        Ok(Test::Or {
            left: Box::new(left),
            right: Box::new(self.test()?),
        })
    }

    fn both(&mut self) -> Result<Test, Error> {
        let left = self.one_test()?;
        if !self.word("and") {
            return Ok(left);
        }
        Ok(Test::And {
            left: Box::new(left),
            right: Box::new(self.both()?),
        })
    }

    fn one_test(&mut self) -> Result<Test, Error> {
        if self.sign("(") {
            let test = self.test()?;
            self.need(")")?;
            return Ok(test);
        }
        let not = self.word("not");
        if self.word("flag") {
            let Value::Num(flag) = self.value(Kind::Value, "flag")? else {
                return self.unexpected("A flag");
            };
            return Ok(Test::Flag {
                flag: flag as u16,
                set: !not,
            });
        }
        if not {
            return self.unexpected("flag");
        }
        let left = self.side()?;
        let how = match self.peek() {
            Some(Token::Sign(s)) => COMPARES.iter().position(|c| c == s),
            _ => None,
        };
        let Some(how) = how else {
            return self.unexpected("==, !=, <, >, <= or >=");
        };
        self.at += 1;
        Ok(Test::Compare {
            left,
            how: how as u16,
            right: self.side()?,
        })
    }

    fn side(&mut self) -> Result<Side, Error> {
        match self.peek().cloned() {
            Some(Token::Word(w)) if !KEYWORDS.contains(&w.as_str()) => {
                let id = self.variable(&w, self.line())?;
                self.at += 1;
                Ok(Side::Var(id))
            }
            _ => Ok(Side::Num(self.u16()?)),
        }
    }
}

/// How a command is written: `HasItem(item, count: 1)`.
fn usage(help: &Help, to: Option<u16>) -> String {
    let result = help.result().filter(|_| to.is_some());
    let args: Vec<_> = help
        .args
        .iter()
        .enumerate()
        .filter(|(i, _)| Some(*i) != result)
        .map(|(_, a)| match a.usual {
            Some(u) => format!("{}: {u}", a.label),
            None => a.label.clone(),
        })
        .collect();
    format!("{}({})", help.name, args.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scripttree;

    fn names() -> Names {
        let mut n = Names::default();
        let list = ["-", "Master Ball", "Potion", "Twin", "Twin"];
        n.add("item", (0..).zip(list.map(str::to_string)));
        n.add("flag", [(615, "Met the guard".to_string())]);
        n.add("variable", [(0x4091, "garden_story".to_string())]);
        n.add("script", [(2800, "Give an item once".to_string())]);
        n
    }

    fn tree(text: &str) -> Tree {
        let (tree, lines) = parse(text, &names()).unwrap();
        let again = print(&tree, &names());
        let (same, more) = parse(&again.text, &names()).unwrap();
        assert_eq!(same, tree, "{}", again.text);
        assert_eq!(more, again.lines, "{}", again.text);
        assert_eq!(lines.len(), again.lines.len());
        tree
    }

    fn message(text: &str) -> (u32, String) {
        let e = parse(text, &names()).unwrap_err();
        (e.line, e.message)
    }

    const FULL: &str = r#"// What this file is for.

// The guard.
script 1 Guard {
    LockCharacters()
    result = HasItem("Potion") // one is enough

    // Two ways in.
    if result == 1 or (flag "Met the guard" and not flag arg2) {
        Say(4)
    } else if temp0 > 65535 {
        PlaceCharacter(player, 4, -2, 5, up)
    } else {
        // Nothing here.
    }
    while temp1 < 3 { // three times
        temp1 += 1
        if speaker != 2 {
            break
        }
        continue
    }
    switch result {
        case 0, 1 {
            temp2 = garden_story
            RunScript("Give an item once", "Master Ball", temp2, ownText)
        }
        default {
            section done {
                leave done
            }
        }
    }
    MoveCamera(53.22, -3.52, 237, 1.5, 0, -0.25, 30)
    MoveCharacter(player, walk)
    WildBattle(555, 50, kind: 2)
    goto other
}

script 2, 3 {
    end
}

sub other {
    return
}

moves walk {
    // Out of the way.
    WalkUp8F 2
    Wait16F // a beat

    FaceDown
}

unused {
    1e 00 ff
}
"#;

    #[test]
    fn text_stays() {
        let t = tree(FULL);
        assert_eq!(print(&t, &names()).text, FULL);
        let bytes = scripttree::write(&t).unwrap();
        let again = scripttree::read(&bytes).unwrap();
        assert_eq!(scripttree::write(&again).unwrap(), bytes);
    }

    #[test]
    fn other_forms_read() {
        tree("script 1 {\n\n\n  Say(\n 4)\n\n  temp0 = 0x10\n\n}\n");
    }

    #[test]
    fn numbers_have_ranges() {
        assert_eq!(script_numbers(&[1, 2, 3, 7, 5, 6]), "1 to 3, 7, 5, 6");
        assert_eq!(script_numbers(&[1, 2]), "1, 2");
        let t = tree("script 1 to 3, 5 to {\n    end\n}\n\nscript 4 {\n    end\n}\n");
        let Part::Code { numbers, name, .. } = &t.parts[0] else {
            panic!("not a script");
        };
        assert_eq!(
            (numbers.as_slice(), name.as_str()),
            (&[1, 2, 3, 5][..], "to")
        );
        assert!(parse("script 3 to 1 {\n    end\n}\n", &names()).is_err());
    }

    #[test]
    fn lines_are_found() {
        let (t, lines) = parse(FULL, &names()).unwrap();
        assert_eq!(print(&t, &names()).lines, lines);
        // The comment, the blank line, the comment, the part, its first two
        // statements.
        assert_eq!(
            lines[..6],
            [[1, 1], [2, 2], [3, 3], [4, 38], [5, 5], [6, 6]]
        );
    }

    #[test]
    fn mistakes_have_a_line() {
        let script = |body: &str| format!("script 1 {{\n    {body}\n    end\n}}\n");
        for (body, part) in [
            ("Sayy(4)", "There is no command Sayy. Did you mean Say?"),
            ("Say()", "Too little for Say("),
            ("Say(1, 2)", "Too much for Say("),
            ("Say(1, window: 2, window: 3)", "window is there twice"),
            ("result = HasItem(\"Poton\")", "Did you mean Potion?"),
            ("result = HasItem(\"Twin\")", "No item is named Twin"),
            ("leave done", "no section done"),
            ("break", "only in a while"),
            ("call nothing", "Nothing is named nothing"),
            ("hello = 4", "hello is not a variable. Variables are"),
            ("garden_stori = 4", "Did you mean garden_story?"),
            ("SetFlag(\"Met the gard\")", "Did you mean Met the guard?"),
            ("Wait(result)", "only a number"),
            ("result = AddItem(20000)", "stand for variables"),
            ("if result 4 {", "== "),
            ("temp0 = 70000", "does not fit"),
        ] {
            let (line, text) = message(&script(body));
            assert_eq!(line, 2, "{body}: {text}");
            assert!(text.contains(part.trim()), "{body}: {text}");
        }
        assert_eq!(message("script 1 {\n    end\n").0, 1);
        assert!(message("script 2 {\n}\n").1.contains("no script 1"));
        assert!(message("sub a {\n}\nsub a {\n}\n").1.contains("two parts"));
    }
}
