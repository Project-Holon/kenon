//! The rules of a mod in an exported ROM (core/rom/rules.c). The files are
//! read here, and the ROM gets the steps: `struct Rule`, `Step` and `Node` of
//! core/rom/kenon.h. A rule goes in whole or not at all.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use std::path::Path;

use serde::Deserialize;

use crate::modopts::{Entry, OptionDecl, OptionKind};
use crate::project::Project;
use crate::romoptions::{Own, OWN};
use crate::translations::kv_lines;
use crate::{modcode, modopts, romeffects, starters, trainer_music};

const NO_NODE: u16 = 0xFFFF;

/// `struct Node`'s `op` (core/rom/rules.h).
const NUMBER: u8 = 0;
const EVENT: u8 = 1;
const STATE: u8 = 2;
const CELL: u8 = 3;
const SETTING: u8 = 4;
const TABLE: u8 = 5;
const NEG: u8 = 6;
const NOT: u8 = 7;
/// The operators between two values, from `OP_ADD` on.
const BETWEEN: [&str; 13] = [
    "+", "-", "*", "/", "%", "==", "!=", "<", "<=", ">", ">=", "&&", "||",
];
const FIELD_SIGNED: u8 = 0x80;
const FIELD_MON: u8 = 0x40;
/// `struct Step`'s `op` and `to`.
const ACTIONS: [&str; 13] = [
    "when", "refuse", "set", "add", "sub", "message", "release", "box", "withdraw", "give",
    "battle", "ask", "gift",
];
/// What `battle` does and how many values each has, in the order of
/// core/rom/rules.h's `DO_`. The battle events `field_add` answers follow.
const VERBS: [(&str, usize); 16] = [
    ("heal", 2),
    ("damage", 2),
    ("stat", 3),
    ("status", 3),
    ("cure", 2),
    ("types", 3),
    ("weather", 2),
    ("flinch", 2),
    ("counter", 3),
    ("item", 2),
    ("line", 3),
    ("banner", 2),
    ("field_add", 3),
    ("field_remove", 3),
    ("terrain", 4),
    ("terrain_end", 0),
];
/// A value of a message, and the unit of a text where the first one goes
/// (core/rom/message.c).
const VALUE: u8 = 21;
const PLACE: u16 = 0xE001;
const TO_EVENT: u8 = 0;
const TO_STATE: u8 = 1;
const TO_CELL: u8 = 2;

#[derive(Deserialize)]
struct Field {
    name: String,
    at: u32,
    size: u8,
    mon: bool,
    signed: bool,
}

#[derive(Deserialize)]
struct Event {
    name: String,
    id: u16,
    fields: Vec<Field>,
}

/// eidos's events and values, by `tools/rom-events.py`.
#[derive(Deserialize)]
struct Names {
    events: Vec<Event>,
    states: Vec<String>,
}

/// What the ROM's code knows of them, by `tools/rom-code.py`.
#[derive(Deserialize)]
struct Known {
    events: Vec<String>,
    reads: Vec<String>,
    writes: Vec<String>,
    actions: Vec<String>,
    /// Fields of the events, as `event.field`, that a rule cannot use in the
    /// ROM, and the ones it can only read.
    leaves: Vec<String>,
    fixed: Vec<String>,
}

fn names() -> &'static Names {
    static ALL: OnceLock<Names> = OnceLock::new();
    ALL.get_or_init(|| serde_json::from_str(include_str!("rom_events.json")).unwrap())
}

fn known() -> &'static Known {
    static ALL: OnceLock<Known> = OnceLock::new();
    ALL.get_or_init(|| serde_json::from_str(include_str!("rom_rules.json")).unwrap())
}

impl Rules {
    /// Fills in `species_base`: `next` has what each species evolves to, from 0.
    pub fn lines(&mut self, next: impl FnOnce() -> Vec<Vec<u16>>) {
        let Some(row) = self.stages else {
            return;
        };
        let mut before = BTreeMap::new();
        for (from, to) in next().into_iter().enumerate() {
            for to in to {
                before.entry(i32::from(to)).or_insert(from as i32);
            }
        }
        let first = self.values.len();
        for &species in before.keys() {
            let mut base = species;
            // A mod's line can go in a circle.
            for _ in 0..8 {
                base = before.get(&base).copied().unwrap_or(base);
            }
            self.values.push((species, base));
        }
        self.tables[row] = (first as u32, before.len() as u32, 0);
    }
}

/// The rules as the ROM has them: rows of `romtables::PARTS`, in its order.
#[derive(Default)]
pub(crate) struct Rules {
    rules: Vec<[u16; 4]>,
    steps: Vec<Step>,
    nodes: Vec<Node>,
    tables: Vec<(u32, u32, i32)>,
    values: Vec<(i32, i32)>,
    settings: Vec<(u32, i32)>,
    texts: Vec<u16>,
    /// The settings the rules read, for the Options screen.
    pub own: Vec<Own>,
    /// Names of the mod's settings that no rule here reads, and the files
    /// (tables and gift cards) that the rules do.
    pub unread: Vec<String>,
    pub used_files: Vec<String>,
    /// The row of `tables` for the first stage of each line, when a rule asks.
    stages: Option<usize>,
    /// Names of the texts in strings.txt that the rules show, and of the others.
    pub shown: Vec<String>,
    pub unshown: Vec<String>,
    /// Whether they are on battle.code, and whether they add effects to the
    /// field there.
    pub coded: bool,
    pub fields: bool,
    /// For the mod's own code: each setting's name in the save, each table's row.
    pub setting_names: Vec<(String, u32)>,
    pub table_names: Vec<(String, u32)>,
    /// The files that are in, and the ones left out with the reason.
    pub done: Vec<String>,
    pub left: Vec<(String, String)>,
}

#[derive(Clone, Copy)]
struct Step {
    op: u8,
    to: u8,
    size: u8,
    state: u8,
    value: u16,
    sub: u16,
    at: u32,
}

#[derive(Clone, Copy)]
struct Node {
    op: u8,
    more: u8,
    left: u16,
    value: i32,
}

impl Rules {
    pub(crate) fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }

    /// Each table's bytes and how many rows.
    pub(crate) fn rows(&self) -> [(Vec<u8>, u32); 7] {
        fn all<T: Copy>(rows: &[T], bytes: impl Fn(T) -> Vec<u8>) -> (Vec<u8>, u32) {
            (
                rows.iter().flat_map(|&r| bytes(r)).collect(),
                rows.len() as u32,
            )
        }
        let step = |s: Step| {
            let mut b = vec![s.op, s.to, s.size, s.state];
            b.extend(s.value.to_le_bytes());
            b.extend(s.sub.to_le_bytes());
            b.extend(s.at.to_le_bytes());
            b
        };
        let node = |n: Node| {
            let mut b = vec![n.op, n.more];
            b.extend(n.left.to_le_bytes());
            b.extend(n.value.to_le_bytes());
            b
        };
        let table =
            |t: (u32, u32, i32)| [t.0.to_le_bytes(), t.1.to_le_bytes(), t.2.to_le_bytes()].concat();
        [
            all(&self.rules, |r| r.map(u16::to_le_bytes).concat()),
            all(&self.steps, step),
            all(&self.nodes, node),
            all(&self.tables, table),
            all(&self.values, |v| {
                [v.0.to_le_bytes(), v.1.to_le_bytes()].concat()
            }),
            all(&self.settings, |s| {
                [s.0.to_le_bytes(), s.1.to_le_bytes()].concat()
            }),
            all(&self.texts, |u| u.to_le_bytes().to_vec()),
        ]
    }
}

/// A number's name in the save's store (core/rom/store.c). It stays the same
/// from one export to the next, so a save does too.
fn store_name(kind: &str, name: &str) -> u32 {
    let bytes = kind.bytes().chain(*b".").chain(name.bytes());
    let hash = bytes.fold(0x811C_9DC5_u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    });
    hash.max(1)
}

/// The lines of a rule file without comments: the first word and the rest.
fn lines(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in text.lines() {
        let body = line.split('#').next().unwrap_or("").trim();
        if !body.is_empty() {
            let (word, rest) = body.split_once(char::is_whitespace).unwrap_or((body, ""));
            out.push((word.into(), rest.trim().into()));
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Word(String),
    Number(i32),
    Text(String),
    /// A line of the strings files.
    Key(String),
    Sign(String),
    End,
}

/// The tokens of an expression that kenon's rule checker accepts.
fn tokens(text: &str) -> Vec<Token> {
    let c: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < c.len() {
        let from = i;
        let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
        if c[i].is_whitespace() {
            i += 1;
        } else if c[i].is_ascii_digit() {
            while i < c.len() && c[i].is_ascii_digit() {
                i += 1;
            }
            let digits: String = c[from..i].iter().collect();
            out.push(Token::Number(digits.parse().unwrap_or(i32::MAX)));
        } else if word(c[i]) {
            while i < c.len() && word(c[i]) {
                i += 1;
            }
            out.push(Token::Word(c[from..i].iter().collect()));
        } else if c[i] == '"' {
            i += 1;
            let mut words = String::new();
            while i < c.len() && c[i] != '"' {
                if c[i] == '\\' && i + 1 < c.len() {
                    i += 1;
                    words.push(if c[i] == 'n' { '\n' } else { c[i] });
                } else {
                    words.push(c[i]);
                }
                i += 1;
            }
            i += 1;
            out.push(Token::Text(words));
        } else if c[i] == '@' {
            i += 1;
            while i < c.len() && (word(c[i]) || c[i] == '.' || c[i] == '-') {
                i += 1;
            }
            out.push(Token::Key(c[from + 1..i].iter().collect()));
        } else {
            let two: String = c[i..c.len().min(i + 2)].iter().collect();
            let pair = ["==", "!=", "<=", ">=", "&&", "||"].contains(&two.as_str());
            let sign = if pair { two } else { c[i].to_string() };
            i += sign.len();
            out.push(Token::Sign(sign));
        }
    }
    out.push(Token::End);
    out
}

/// A text as the ROM's windows have it. In one of the strings files, `{1}` is
/// where a value goes and `{{` is a brace.
fn units(text: &str, filed: bool) -> Vec<u16> {
    let mut out = Vec::new();
    let mut rest = text.chars().peekable();
    while let Some(c) = rest.next() {
        match c {
            '\\' if filed => out.push(match rest.next() {
                Some('n') => 0xFFFE,
                other => other.map_or(u16::from(b'\\'), |c| c as u16),
            }),
            '{' if filed && rest.peek() == Some(&'{') => {
                rest.next();
                out.push(u16::from(b'{'));
            }
            '{' if filed => match rest.clone().take(2).collect::<Vec<_>>()[..] {
                [n @ '1'..='9', '}'] => {
                    out.push(PLACE + n as u16 - u16::from(b'1'));
                    rest.nth(1);
                }
                _ => out.push(u16::from(b'{')),
            },
            '\n' => out.push(0xFFFE),
            c => out.extend(c.encode_utf16(&mut [0; 2]).iter()),
        }
    }
    out.push(0xFFFF);
    out
}

/// A value on its way into the nodes: its row, and whether it is a Pokemon.
type Value = (u16, bool);

/// Why a rule stays out.
type Left<T> = Result<T, String>;

fn not_yet(what: &str) -> String {
    format!("`{what}` is not in the ROM yet.")
}

const ODD: &str = "kenon cannot read this rule.";

/// The mod's own tables by name: the rows, and the value for any other key.
type ModTables = BTreeMap<String, (Vec<(i32, i32)>, i32)>;

struct Reader<'a> {
    /// The mod's folder.
    root: &'a Path,
    out: &'a mut Rules,
    mod_tables: &'a ModTables,
    table_rows: &'a mut BTreeMap<String, i32>,
    options: &'a [OptionDecl],
    setting_rows: &'a mut BTreeMap<String, i32>,
    strings: &'a BTreeMap<String, String>,
    event: &'static Event,
    tokens: Vec<Token>,
    at: usize,
}

impl Reader<'_> {
    fn next(&mut self) -> Token {
        let t = self.tokens[self.at].clone();
        self.at = (self.at + 1).min(self.tokens.len() - 1);
        t
    }

    fn sign(&mut self, sign: &str) -> bool {
        let found = matches!(&self.tokens[self.at], Token::Sign(s) if s == sign);
        self.at += usize::from(found);
        found
    }

    fn word(&mut self) -> Left<String> {
        match self.next() {
            Token::Word(w) => Ok(w),
            _ => Err(ODD.into()),
        }
    }

    fn node(&mut self, op: u8, more: u8, left: u16, value: i32) -> Left<u16> {
        let row = self.out.nodes.len();
        if row >= NO_NODE as usize {
            return Err("The mod's rules are too long together.".into());
        }
        self.out.nodes.push(Node {
            op,
            more,
            left,
            value,
        });
        Ok(row as u16)
    }

    /// The operators of one level, the weakest first.
    fn level(&mut self, level: usize) -> Left<Value> {
        const LEVELS: [&[&str]; 5] = [
            &["||"],
            &["&&"],
            &["==", "!=", "<", "<=", ">", ">="],
            &["+", "-"],
            &["*", "/", "%"],
        ];
        let Some(signs) = LEVELS.get(level) else {
            return self.single();
        };
        if level == 2 && self.sign("!") {
            let (v, _) = self.level(level)?;
            return Ok((self.node(NOT, 0, v, 0)?, false));
        }
        let mut left = self.level(level + 1)?;
        while let Some(sign) = signs.iter().find(|s| self.sign(s)) {
            let right = self.level(level + 1)?;
            let op = BETWEEN.iter().position(|b| b == sign).unwrap() as u8 + NOT + 1;
            left = (self.node(op, 0, left.0, right.0 as i32)?, false);
            if level == 2 {
                break;
            }
        }
        Ok(left)
    }

    fn single(&mut self) -> Left<Value> {
        if self.sign("-") {
            let (v, _) = self.single()?;
            return Ok((self.node(NEG, 0, v, 0)?, false));
        }
        if self.sign("(") {
            let v = self.level(0)?;
            return if self.sign(")") {
                Ok(v)
            } else {
                Err(ODD.into())
            };
        }
        match self.next() {
            Token::Number(n) => Ok((self.node(NUMBER, 0, NO_NODE, n)?, false)),
            Token::Text(_) | Token::Key(_) => Err(not_yet("A text here")),
            Token::Word(w) if w == "true" || w == "false" => Ok((
                self.node(NUMBER, 0, NO_NODE, i32::from(w == "true"))?,
                false,
            )),
            Token::Word(w) => self.name(&w),
            _ => Err(ODD.into()),
        }
    }

    fn subscript(&mut self) -> Left<Option<Value>> {
        if !self.sign("[") {
            return Ok(None);
        }
        let v = self.level(0)?;
        if self.sign("]") {
            Ok(Some(v))
        } else {
            Err(ODD.into())
        }
    }

    fn dotted(&mut self) -> Left<String> {
        if self.sign(".") {
            self.word()
        } else {
            Err(ODD.into())
        }
    }

    fn field(&mut self, write: bool) -> Left<&'static Field> {
        let name = self.dotted()?;
        let full = format!("{}.{name}", self.event.name.replace('.', "_"));
        if known().leaves.contains(&full) || write && known().fixed.contains(&full) {
            let verb = if write { "Changing " } else { "" };
            return Err(format!("{verb}`event.{name}` is not in the ROM yet."));
        }
        let found = self.event.fields.iter().find(|f| f.name == name);
        found.ok_or_else(|| not_yet(&format!("event.{name}")))
    }

    fn name(&mut self, word: &str) -> Left<Value> {
        match word {
            "event" => {
                let f = self.field(false)?;
                let more = how(f);
                Ok((self.node(EVENT, more, NO_NODE, f.at as i32)?, f.mon))
            }
            "state" => {
                let name = store_name("state", &self.dotted()?);
                let key = self.subscript()?.map_or(NO_NODE, |v| v.0);
                Ok((self.node(CELL, 0, key, name as i32)?, false))
            }
            "setting" => {
                let mut key = self.dotted()?;
                while self.sign(".") {
                    key = format!("{key}.{}", self.word()?);
                }
                match self.setting(&key)? {
                    Some(row) => Ok((self.node(SETTING, 0, NO_NODE, row)?, false)),
                    // eidos answers -1 for one the mod does not have.
                    None => Ok((self.node(NUMBER, 0, NO_NODE, -1)?, false)),
                }
            }
            "table" => {
                let name = self.dotted()?;
                let (key, _) = self.subscript()?.ok_or(ODD)?;
                let row = self.table(&name)?;
                Ok((self.node(TABLE, 0, key, row)?, false))
            }
            // The export knows the lines: a species not in the table is its own first.
            "species_base" => {
                let (key, _) = self.subscript()?.ok_or(ODD)?;
                let row = *self.out.stages.get_or_insert(self.out.tables.len());
                if row == self.out.tables.len() {
                    self.out.tables.push((0, 0, 0));
                }
                let first = self.node(TABLE, 0, key, row as i32)?;
                let none = self.node(NOT, 0, first, 0)?;
                let own = self.node(NOT + 3, 0, none, i32::from(key))?;
                Ok((self.node(NOT + 1, 0, first, i32::from(own))?, false))
            }
            _ => {
                let state = self.state(word, &known().reads)?;
                let sub = self.subscript()?;
                let (left, mon) = sub.unwrap_or((NO_NODE, false));
                Ok((self.node(STATE, state, left, i32::from(mon))?, false))
            }
        }
    }

    fn state(&self, name: &str, can: &[String]) -> Left<u8> {
        let id = names().states.iter().position(|s| s == name);
        let id = id.filter(|_| can.iter().any(|c| c == name));
        id.map(|i| i as u8).ok_or_else(|| not_yet(name))
    }

    fn setting(&mut self, key: &str) -> Left<Option<i32>> {
        if let Some(&row) = self.setting_rows.get(key) {
            return Ok(Some(row));
        }
        let numeric = |o: &&OptionDecl| o.entry == Entry::Option && o.kind.numeric();
        let mut options = self.options.iter().filter(numeric);
        let Some(o) = options.find(|o| o.key == key) else {
            return Ok(None);
        };
        let last = match o.kind {
            OptionKind::Bool => 1,
            OptionKind::Choice => o.values.len() as i64 - 1,
            _ => i64::from(o.max),
        };
        let least = if o.kind == OptionKind::Int { o.min } else { 0 };
        let count = u16::try_from(last - i64::from(least) + 1);
        let count = count.map_err(|_| format!("The setting `{key}` has too many numbers."))?;
        if self.out.own.len() == OWN {
            return Err(format!("The Options screen has room for {OWN} settings."));
        }
        let store = store_name("setting", key);
        let mut help = self.options.iter().filter(|h| h.entry == Entry::Help);
        self.out.own.push(Own {
            label: o.label.clone(),
            help: help.find(|h| h.key == key).map_or("", |h| &h.label).into(),
            store,
            least,
            count,
            start: (o.default - least) as u16,
            names: o.values.clone(),
            switch: o.kind == OptionKind::Bool,
        });
        let row = self.out.settings.len() as i32;
        self.out.settings.push((store, o.default));
        self.setting_rows.insert(key.into(), row);
        Ok(Some(row))
    }

    fn table(&mut self, name: &str) -> Left<i32> {
        if let Some(&row) = self.table_rows.get(name) {
            return Ok(row);
        }
        let (rows, other) = self.mod_tables.get(name).ok_or(ODD)?;
        let first = self.out.values.len() as u32;
        self.out.values.extend(rows);
        let row = self.out.tables.len() as i32;
        self.out.tables.push((first, rows.len() as u32, *other));
        self.table_rows.insert(name.into(), row);
        Ok(row)
    }

    /// `message`: a text with values in it, or a number.
    fn message(&mut self, step: &mut Step) -> Left<()> {
        let (text, filed) = match self.tokens[self.at].clone() {
            Token::Text(t) => (t, false),
            Token::Key(k) => {
                let text = self.strings.get(&k).ok_or(ODD)?.clone();
                self.out.shown.push(k);
                (text, true)
            }
            _ => ("{1}".into(), true),
        };
        let mut values = Vec::new();
        if !matches!(self.tokens[self.at], Token::Text(_) | Token::Key(_)) {
            values.push(self.level(0)?.0);
        } else {
            self.next();
            if filed && self.sign("(") {
                while !self.sign(")") {
                    values.push(self.level(0)?.0);
                    if !self.sign(",")
                        && !matches!(&self.tokens[self.at], Token::Sign(s) if s == ")")
                    {
                        return Err(ODD.into());
                    }
                }
            }
        }
        step.at = self.out.texts.len() as u32;
        self.out.texts.extend(units(&text, filed));
        self.values(step, values)
    }

    /// Values of an action that has several, in a row.
    fn values(&mut self, step: &mut Step, values: Vec<u16>) -> Left<()> {
        step.size = values.len() as u8;
        for (i, v) in values.into_iter().enumerate() {
            let row = self.node(VALUE, 0, v, 0)?;
            if i == 0 {
                step.value = row;
            }
        }
        Ok(())
    }

    /// `battle <verb> <values>`.
    fn battle(&mut self, step: &mut Step) -> Left<()> {
        let name = self.word()?;
        let verb = VERBS.iter().position(|v| v.0 == name).ok_or(ODD)?;
        step.state = verb as u8;
        let mut values = Vec::new();
        for i in 0..VERBS[verb].1 {
            if i > 0 {
                self.sign(",");
            }
            values.push(self.level(0)?.0);
        }
        self.out.fields |= name.starts_with("field_");
        if name == "field_add" {
            while self.tokens[self.at] != Token::End {
                let event = romeffects::point(&self.word()?).ok_or(ODD)?;
                values.push(self.node(NUMBER, 0, NO_NODE, i32::from(event))?);
            }
        }
        self.values(step, values)
    }

    /// One `do` line behind its action's name.
    fn action(&mut self, name: &str) -> Left<Step> {
        let op = ACTIONS.iter().position(|a| *a == name);
        let op = op.filter(|_| known().actions.iter().any(|a| a == name));
        let mut step = Step {
            op: op.ok_or_else(|| not_yet(name))? as u8,
            to: 0,
            size: 0,
            state: 0,
            value: NO_NODE,
            sub: NO_NODE,
            at: 0,
        };
        if name == "refuse" {
            return Ok(step);
        }
        if name == "gift" {
            // The check has read it as a card already.
            let Token::Text(file) = self.next() else {
                return Err(ODD.into());
            };
            let card = std::fs::read(self.root.join(&file)).map_err(|e| e.to_string())?;
            self.out.used_files.push(file);
            step.at = self.out.texts.len() as u32;
            let units = card
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_le_bytes(*c));
            self.out.texts.extend(units);
            return Ok(step);
        }
        if ["message", "battle", "ask"].contains(&name) {
            if name == "battle" {
                self.battle(&mut step)?;
            } else {
                self.message(&mut step)?;
            }
            if name == "ask" && self.tokens[self.at] != Token::End {
                step.sub = self.level(0)?.0;
            }
            return Ok(step);
        }
        if ["release", "box", "withdraw", "give"].contains(&name) {
            let (row, mon) = self.level(0)?;
            (step.value, step.at) = (row, u32::from(mon));
            if name != "release" {
                step.sub = self.level(0)?.0;
            }
            return Ok(step);
        }
        let word = self.word()?;
        match word.as_str() {
            "event" => {
                let f = self.field(true)?;
                (step.to, step.size, step.at) = (TO_EVENT, how(f), f.at);
            }
            "state" => {
                (step.to, step.at) = (TO_CELL, store_name("state", &self.dotted()?));
                step.sub = self.subscript()?.map_or(NO_NODE, |v| v.0);
            }
            _ => {
                step.to = TO_STATE;
                step.state = self.state(&word, &known().writes)?;
                let sub = self.subscript()?;
                let (row, mon) = sub.unwrap_or((NO_NODE, false));
                (step.sub, step.at) = (row, u32::from(mon));
            }
        }
        step.value = self.level(0)?.0;
        Ok(step)
    }

    fn rule(&mut self, lines: &[(String, String)]) -> Left<()> {
        let first = self.out.steps.len();
        for (word, rest) in lines {
            let (action, rest) = match word.as_str() {
                "when" => ("when", rest.as_str()),
                "do" => rest
                    .split_once(char::is_whitespace)
                    .unwrap_or((rest.as_str(), "")),
                _ => continue,
            };
            (self.tokens, self.at) = (tokens(rest), 0);
            let step = if action == "when" {
                let value = self.level(0)?.0;
                Step {
                    op: 0,
                    to: 0,
                    size: 0,
                    state: 0,
                    value,
                    sub: NO_NODE,
                    at: 0,
                }
            } else {
                self.action(action)?
            };
            if self.tokens[self.at] != Token::End {
                return Err(ODD.into());
            }
            self.out.steps.push(step);
        }
        let count = self.out.steps.len() - first;
        let row = u16::try_from(first).map_err(|_| "The mod has too many rules.")?;
        let rule = [self.event.id, row, count as u16, 0];
        self.out.rules.push(rule);
        Ok(())
    }
}

fn how(f: &Field) -> u8 {
    match (f.mon, f.signed) {
        (true, _) => FIELD_MON,
        (_, true) => f.size | FIELD_SIGNED,
        _ => f.size,
    }
}

/// The rows of a table file by key, and the number for every other key.
fn table(text: &str) -> Left<(Vec<(i32, i32)>, i32)> {
    let number = |s: &str| {
        let (sign, body) = match s.strip_prefix('-') {
            Some(b) => (-1, b),
            None => (1, s.strip_prefix('+').unwrap_or(s)),
        };
        let hex = body.strip_prefix("0x").or_else(|| body.strip_prefix("0X"));
        let n = hex.map_or_else(|| body.parse(), |h| i64::from_str_radix(h, 16));
        n.ok().and_then(|n| i32::try_from(sign * n).ok())
    };
    let mut rows = BTreeMap::new();
    let mut other = 0;
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or("");
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let (key, value) = (key.trim(), value.trim());
        let v = number(value)
            .ok_or_else(|| format!("`{value}` in the table is not a number the ROM can take."))?;
        if key == "default" {
            other = v;
        } else if let Some(key) = number(key) {
            rows.insert(key, v);
        }
    }
    Ok((rows.into_iter().collect(), other))
}

/// Reads the rules the mod binds, in its order. The ones the exporter makes
/// in another way (`crate::starters`, `crate::trainer_music`) are not here.
pub(crate) fn read(project: &Project, language: &str, code: bool) -> Result<Rules, String> {
    let root = &project.root;
    let words = |e: std::io::Error| e.to_string();
    let mut out = Rules::default();
    let mut bound = Vec::new();
    for line in &project.manifest.other {
        let line = line.split('#').next().unwrap_or("");
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let parts: Vec<&str> = value.split_whitespace().collect();
        if let ("rule", [event, file]) = (key.trim(), &parts[..]) {
            bound.push((event.to_string(), file.replace('\\', "/")));
        }
    }
    let songs = trainer_music::in_force(project);
    let starter = starters::own_rule(project).is_some();
    bound.retain(|(_, f)| {
        !(songs && f == trainer_music::RULE_FILE || starter && f == starters::RULE_FILE)
    });
    if bound.is_empty() && !code {
        return Ok(out);
    }

    let mut mod_tables = BTreeMap::new();
    let mut bad_tables = BTreeMap::new();
    for t in modcode::list_tables(root).map_err(words)? {
        let text = std::fs::read_to_string(root.join(&t.path)).unwrap_or_default();
        match table(&text) {
            Ok(rows) => _ = mod_tables.insert(t.name, rows),
            Err(e) => _ = bad_tables.insert(t.name, e),
        }
    }
    let options = modopts::read_options_file(root).map_err(words)?.options;
    let sets = modcode::table_set(root).map_err(words)?;
    let settings = modopts::settings_ctx(root).map_err(words)?;
    // The first line of a key counts, and the language's own before the plain one.
    let mut strings = BTreeMap::new();
    for name in [format!("strings.{language}.txt"), "strings.txt".into()] {
        for (key, text) in kv_lines(&root.join(name)) {
            if !text.is_empty() {
                strings.entry(key).or_insert(text);
            }
        }
    }
    let (mut table_rows, mut setting_rows) = (BTreeMap::new(), BTreeMap::new());
    for (event, file) in bound {
        let coded = event == "battle.code";
        let result = (|| {
            let text = modcode::read_rule(root, &file).map_err(words)?;
            let context = modcode::RuleContext {
                tables: Some(&sets),
                settings: Some(&settings),
                root: Some(root),
                ..Default::default()
            };
            let found = modcode::check_rule_ctx(&text, Some(&event), context);
            let mut errors = found
                .iter()
                .filter(|d| d.severity == modcode::Severity::Error);
            if let Some(e) = errors.next() {
                return Err(format!("Line {}: {}.", e.line, e.message));
            }
            let used = event.replace('.', "_");
            let named = names().events.iter().find(|e| e.name == event);
            let named = named.filter(|_| known().events.contains(&used));
            let event = named.ok_or_else(|| not_yet(&event))?;
            if let Some((_, e)) = bad_tables
                .iter()
                .find(|(name, _)| text.contains(&format!("table.{name}[")))
            {
                return Err(e.clone());
            }
            let sizes = (
                out.steps.len(),
                out.nodes.len(),
                out.tables.len(),
                out.values.len(),
                out.settings.len(),
                out.texts.len(),
                out.shown.len(),
            );
            let before = (table_rows.clone(), setting_rows.clone());
            let mut reader = Reader {
                root,
                out: &mut out,
                mod_tables: &mod_tables,
                table_rows: &mut table_rows,
                options: &options,
                setting_rows: &mut setting_rows,
                strings: &strings,
                event,
                tokens: vec![Token::End],
                at: 0,
            };
            let done = reader.rule(&lines(&text));
            if done.is_err() {
                // Nothing of it stays.
                out.steps.truncate(sizes.0);
                out.nodes.truncate(sizes.1);
                out.tables.truncate(sizes.2);
                out.values.truncate(sizes.3);
                out.settings.truncate(sizes.4);
                out.own.truncate(sizes.4);
                out.texts.truncate(sizes.5);
                out.shown.truncate(sizes.6);
                (table_rows, setting_rows) = before;
            }
            done
        })();
        match result {
            Ok(()) => {
                out.coded |= coded;
                out.done.push(file);
            }
            Err(why) => out.left.push((file, why)),
        }
    }
    if code {
        // The mod's own code asks for them by name.
        let mut reader = Reader {
            root,
            out: &mut out,
            mod_tables: &mod_tables,
            table_rows: &mut table_rows,
            options: &options,
            setting_rows: &mut setting_rows,
            strings: &strings,
            event: &names().events[0],
            tokens: vec![Token::End],
            at: 0,
        };
        for o in options.iter().filter(|o| o.entry == Entry::Option) {
            reader.setting(&o.key)?;
        }
        for name in mod_tables.keys() {
            reader.table(name)?;
        }
        out.setting_names = setting_rows
            .iter()
            .map(|(k, &row)| (k.clone(), out.settings[row as usize].0))
            .collect();
        let rows = table_rows.iter();
        out.table_names = rows.map(|(k, &row)| (k.clone(), row as u32)).collect();
    }
    let unread = options.iter().filter(|o| o.entry == Entry::Option);
    let unread = unread.filter(|o| !setting_rows.contains_key(&o.key));
    out.unread = unread.map(|o| o.label.clone()).collect();
    let unshown = strings.into_keys().filter(|k| !out.shown.contains(k));
    out.unshown = unshown.collect();
    for t in modcode::list_tables(root).map_err(words)? {
        if table_rows.contains_key(&t.name) {
            out.used_files.push(t.path);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MOD: &str = "name = Rules\norder = 0\nstate = rules\nsettings = settings.txt\n\
        table = caps tables/caps.txt\n";

    /// A mod with these rules, `event file text`, as the ROM gets them.
    fn mod_with(name: &str, rules: &[(&str, &str)], language: &str) -> Rules {
        let root =
            std::env::temp_dir().join(format!("kenon-romrules-{name}-{}", std::process::id()));
        std::fs::create_dir_all(root.join("rules")).unwrap();
        std::fs::create_dir_all(root.join("tables")).unwrap();
        let mut manifest = MOD.to_string();
        for (i, (event, body)) in rules.iter().enumerate() {
            manifest += &format!("rule = {event} rules/r{i}.rule\n");
            let text = format!("language 1\nrule r{i} on {event}\n{body}");
            std::fs::write(root.join(format!("rules/r{i}.rule")), text).unwrap();
        }
        std::fs::write(root.join("eidos_mod.txt"), manifest).unwrap();
        std::fs::write(
            root.join("tables/caps.txt"),
            "0 = 14\n2 = 23\ndefault = 100\n",
        )
        .unwrap();
        std::fs::write(
            root.join("settings.txt"),
            "option rules.on bool \"On\" on\n",
        )
        .unwrap();
        std::fs::write(
            root.join("strings.txt"),
            "cap = Cap {1}, {{not {2}.\nspare = Nobody.\n",
        )
        .unwrap();
        std::fs::write(root.join("strings.fr.txt"), "cap = {2} et {1}\n").unwrap();
        let mut card = [0; 0xCC];
        (card[0], card[0xB0], card[0xB3]) = (1, 77, 2);
        std::fs::write(root.join("a.pgf"), card).unwrap();
        let project = Project::open(&root).unwrap();
        let out = read(&project, language, false).unwrap();
        std::fs::remove_dir_all(&root).unwrap();
        out
    }

    #[test]
    fn a_message_has_its_text_and_values() {
        let rule = [(
            "mon.exp",
            "when setting.rules.on == 1\ndo message @cap(table.caps[badges], 7)\n",
        )];
        let out = mod_with("message", &rule, "en");
        assert_eq!(out.left, []);
        assert_eq!(
            (out.shown, out.unshown),
            (vec!["cap".into()], vec!["spare".into()])
        );
        let step = out.steps[1];
        assert_eq!((step.op, step.size, step.at), (5, 2, 0));
        for i in 0..2 {
            assert_eq!(out.nodes[step.value as usize + i].op, VALUE);
        }
        let words = String::from_utf16_lossy(&out.texts);
        assert_eq!(words, "Cap \u{E001}, {not \u{E002}.\u{FFFF}");
        let french = mod_with("french", &rule, "fr").texts;
        assert_eq!(
            String::from_utf16_lossy(&french),
            "\u{E002} et \u{E001}\u{FFFF}"
        );
    }

    #[test]
    fn a_question_has_its_number_and_a_gift_its_card() {
        let rules = [
            ("save.load", "do ask \"Rain?\" 3\ndo ask @spare\n"),
            (
                "confirm.done",
                "when event.answer == 1\ndo gift \"a.pgf\"\n",
            ),
        ];
        let out = mod_with("ask", &rules, "en");
        assert_eq!(out.left, []);
        let (rain, spare, card) = (out.steps[0], out.steps[1], out.steps[3]);
        assert_eq!((rain.op, out.nodes[rain.sub as usize].value), (11, 3));
        assert_eq!((spare.op, spare.sub, spare.at), (11, NO_NODE, 6));
        let units = &out.texts[card.at as usize..];
        assert_eq!((card.op, units.len()), (12, 0xCC / 2));
        assert_eq!((units[0], units[0x58], units[0x59]), (1, 77, 0x200));
    }

    #[test]
    fn a_rule_the_rom_cannot_run_is_named_and_leaves_nothing() {
        let out = mod_with(
            "left",
            &[
                (
                    "battle.faint",
                    "when event.cause_damage > 5\ndo release event.mon\n",
                ),
                ("catch.attempt", "do set event.rate 9\n"),
                ("catch.attempt", "when event.rate < 9\ndo refuse\n"),
            ],
            "en",
        );
        assert_eq!(out.left.len(), 2);
        assert_eq!(out.left[0].1, "`event.cause_damage` is not in the ROM yet.");
        assert_eq!(
            out.left[1].1,
            "Changing `event.rate` is not in the ROM yet."
        );
        assert_eq!((out.rules.len(), out.steps.len()), (1, 2));
    }

    #[test]
    fn a_pokemon_goes_to_a_box() {
        let out = mod_with(
            "box",
            &[("battle.faint", "do box event.mon 23\ndo release 2\n")],
            "en",
        );
        assert_eq!(out.left, []);
        let (to, gone) = (out.steps[0], out.steps[1]);
        assert_eq!((to.op, to.at, out.nodes[to.sub as usize].value), (7, 1, 23));
        assert_eq!((gone.op, gone.at, gone.sub), (6, 0, NO_NODE));
    }
}
