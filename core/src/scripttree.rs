//! A field script file as nested statements: the one form that the script
//! editor's text and blocks both show and both change
//! (docs/script-editor.md). `lift` makes it from the instructions of
//! `fieldscript`, and `lower` turns it back.
//!
//! The game's scripts were compiled from structured source, so the jumps
//! have a fixed layout, which both directions follow:
//!
//! ```text
//! if          test, 31 to the else part; then part; 30 to the end; else part
//! while       test, 31 to the end; body; 30 to the test
//! switch      for each case: 25 (compare) and 31 to its body for each of its
//!             values; 30 to the next case; body; 30 to the end
//! leave       30 to the end of the section
//! ```
//!
//! A call of a shared script (28) saves the variables it gives values to,
//! and takes them back after: `RunScript` is all of that in one statement.
//!
//! A section has no bytes of its own. It stands for the jumps that a script
//! wrote by hand: they all go forward, to an ending that branches share.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::fieldscript::{self, Arg, Item, Kind, Label, Script, STEPS_END};
use crate::scriptnames;

const OP_HALT: u16 = 2;
const OP_CALL: u16 = 4;
const OP_RETURN: u16 = 5;
const OP_PUSH_NUMBER: u16 = 8;
const OP_PUSH_VAR: u16 = 9;
const OP_POP: u16 = 10;
const OP_PUSH_FLAG: u16 = 16;
const OP_COMPARE: u16 = 17;
const OP_COMPARE_CASE: u16 = 25;
const OP_RUN: u16 = 28;
const OP_JUMP: u16 = 30;
const OP_IF_JUMP: u16 = 31;
const OP_IF_CALL: u16 = 32;
const OP_SET: u16 = 42;
const OP_GET_BANK: u16 = 204;
/// The first of the variables that a shared script takes its values from.
pub const FIRST_ARG: u16 = 0x8000;
/// The value of a `RunScript` that stands for the text bank of this script.
pub const OWN_TEXT: &str = "ownText";
/// The condition of 31 that takes the value a test left on the stack, and
/// jumps when the test is not true.
const IF_NOT: u32 = 255;
/// The condition of 31 after 25: jumps when the two are equal.
const IF_EQUAL: u32 = 1;
const OR: u32 = 6;
const AND: u32 = 7;

/// How 17 compares: its argument is the place in this list.
pub const COMPARES: [&str; 6] = ["<", "==", ">", "<=", ">=", "!="];

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tree {
    /// In file order.
    pub parts: Vec<Part>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "part", rename_all = "camelCase")]
pub enum Part {
    /// A script, or a sub that scripts of the file call.
    Code {
        name: String,
        /// The script's numbers, from 1; none for a sub.
        numbers: Vec<u16>,
        body: Vec<Stmt>,
    },
    /// A movement list: what to do, and how many times. The end is not in it.
    Moves {
        name: String,
        steps: Vec<Row<(u16, u16)>>,
        /// The count beside the end, which nothing reads.
        #[serde(default, skip_serializing_if = "is_zero")]
        end: u16,
    },
    /// A warp list: menu message, zone, x, y, z.
    Warps {
        name: String,
        rows: Vec<Row<[u16; 5]>>,
    },
    /// Bytes no script reaches.
    Unused {
        bytes: Vec<u8>,
    },
    Comment {
        text: String,
    },
    /// Keeps the comment above it apart from what follows.
    Blank,
}

impl Part {
    pub fn name(&self) -> Option<&str> {
        match self {
            Part::Code { name, .. } | Part::Moves { name, .. } | Part::Warps { name, .. } => {
                Some(name.as_str())
            }
            _ => None,
        }
    }
}

fn is_zero(n: &u16) -> bool {
    *n == 0
}

/// A line of a list. Without `row` it is a comment, or a blank line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Row<T> {
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub row: Option<T>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

fn none<T>() -> Option<T> {
    None
}

impl<T> From<T> for Row<T> {
    fn from(row: T) -> Self {
        Row {
            row: Some(row),
            note: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stmt {
    /// A comment on the statement's line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(flatten)]
    pub what: What,
}

impl From<What> for Stmt {
    fn from(what: What) -> Self {
        Stmt { note: None, what }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "what", rename_all = "camelCase")]
pub enum What {
    Command {
        op: u16,
        args: Vec<Value>,
    },
    /// Runs a shared script with values for its first variables, and comes
    /// back.
    Run {
        script: u16,
        args: Vec<Value>,
    },
    If {
        test: Test,
        then: Vec<Stmt>,
        #[serde(default, rename = "else", skip_serializing_if = "Option::is_none")]
        els: Option<Vec<Stmt>>,
    },
    While {
        test: Test,
        body: Vec<Stmt>,
    },
    Switch {
        var: u16,
        cases: Vec<Case>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        default: Option<Vec<Stmt>>,
    },
    /// Statements that `Leave` can end early.
    Section {
        name: String,
        body: Vec<Stmt>,
    },
    Leave {
        name: String,
    },
    Break,
    Continue,
    /// Goes on with another script or sub, and does not come back.
    Continues {
        name: String,
    },
    Comment {
        text: String,
    },
    Blank,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Case {
    pub values: Vec<u16>,
    pub body: Vec<Stmt>,
}

/// An argument: a number as the file holds it (a variable is one too), or
/// the name of a sub or a list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Value {
    Num(u32),
    Name(String),
}

/// One side of a comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Side {
    Num(u16),
    Var(u16),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "test", rename_all = "camelCase")]
pub enum Test {
    /// `how` is a place in `COMPARES`.
    Compare {
        left: Side,
        how: u16,
        right: Side,
    },
    Flag {
        flag: u16,
        set: bool,
    },
    // The game works out both sides of these, always.
    And {
        left: Box<Test>,
        right: Box<Test>,
    },
    Or {
        left: Box<Test>,
        right: Box<Test>,
    },
}

// From instructions to statements.

/// What `block` made of a run of commands.
#[derive(Default)]
struct Block {
    stmts: Vec<Found>,
    /// Jumps that fit no statement. Of two readings with the same bytes, the
    /// one with fewer is what the source said.
    loose: usize,
}

struct Found {
    at: usize,
    stmt: Stmt,
    /// The places its `Leave`s go to that no section around them ends at.
    leaves: BTreeSet<usize>,
}

impl Block {
    fn leaves(&self) -> BTreeSet<usize> {
        self.stmts.iter().flat_map(|f| &f.leaves).copied().collect()
    }

    fn push(&mut self, at: usize, what: What, inner: Vec<Block>) {
        self.loose += inner.iter().map(|b| b.loose).sum::<usize>();
        self.stmts.push(Found {
            at,
            stmt: what.into(),
            leaves: inner.iter().flat_map(Block::leaves).collect(),
        });
    }

    fn take(&mut self) -> Vec<Stmt> {
        self.stmts
            .iter_mut()
            .map(|f| std::mem::replace(&mut f.stmt, What::Blank.into()))
            .collect()
    }

    /// Puts a section around the statements from the first jump to a place
    /// in this block up to that place.
    fn sections(&mut self, end: usize) {
        for to in self.leaves() {
            let last = self.stmts.iter().position(|f| f.at == to);
            let last = last.or((to == end).then_some(self.stmts.len()));
            let first = self.stmts.iter().position(|f| f.leaves.contains(&to));
            let (Some(first), Some(last)) = (first, last) else {
                continue;
            };
            if first >= last {
                continue;
            }
            let inside: Vec<_> = self.stmts.drain(first..last).collect();
            let mut leaves: BTreeSet<_> = inside.iter().flat_map(|f| &f.leaves).copied().collect();
            leaves.remove(&to);
            self.stmts.insert(
                first,
                Found {
                    at: inside[0].at,
                    stmt: What::Section {
                        name: place_name(to),
                        body: inside.into_iter().map(|f| f.stmt).collect(),
                    }
                    .into(),
                    leaves,
                },
            );
        }
    }
}

/// The name of a section until every section is known.
fn place_name(at: usize) -> String {
    format!("@{at}")
}

struct Lifter<'a> {
    /// The items without the labels.
    items: Vec<&'a Item>,
    /// Label: the item it stands before.
    places: BTreeMap<Label, usize>,
    /// The names of the parts, by their first item.
    names: BTreeMap<usize, String>,
    /// Where a jump goes that fits no statement: a part must start there.
    split: Cell<Option<usize>>,
}

impl<'a> Lifter<'a> {
    fn command(&self, at: usize) -> Option<(u16, &'a [Arg])> {
        match self.items.get(at)? {
            Item::Command { op, args } => Some((*op, args)),
            _ => None,
        }
    }

    /// Where the command at `at` jumps, if it is a plain jump.
    fn jump(&self, at: usize) -> Option<usize> {
        match self.command(at)? {
            (OP_JUMP, [Arg::At(to)]) => Some(self.places[to]),
            _ => None,
        }
    }

    /// A test at `at`: the place after its 31, where that jumps, and the test.
    fn test(&self, mut at: usize) -> Option<(usize, usize, Test)> {
        enum On {
            Side(Side),
            Flag(u16),
            Test(Test),
        }
        let mut stack = Vec::new();
        loop {
            match self.command(at)? {
                (OP_PUSH_NUMBER, &[Arg::Num(n)]) => stack.push(On::Side(Side::Num(n as u16))),
                (OP_PUSH_VAR, &[Arg::Num(n)]) => stack.push(On::Side(Side::Var(n as u16))),
                (OP_PUSH_FLAG, &[Arg::Num(n)]) => stack.push(On::Flag(n as u16)),
                (OP_COMPARE, &[Arg::Num(how)]) => {
                    let right = stack.pop()?;
                    let left = stack.pop()?;
                    stack.push(On::Test(match (left, right) {
                        (On::Side(left), On::Side(right)) if how < OR => Test::Compare {
                            left,
                            how: how as u16,
                            right,
                        },
                        (On::Flag(flag), On::Side(Side::Num(set @ 0..=1))) if how == 1 => {
                            Test::Flag {
                                flag,
                                set: set == 1,
                            }
                        }
                        (On::Test(left), On::Test(right)) if how == OR || how == AND => {
                            let (left, right) = (Box::new(left), Box::new(right));
                            if how == OR {
                                Test::Or { left, right }
                            } else {
                                Test::And { left, right }
                            }
                        }
                        _ => return None,
                    }));
                }
                (OP_IF_JUMP, &[Arg::Num(IF_NOT), Arg::At(to)]) => {
                    let Some(On::Test(test)) = stack.pop() else {
                        return None;
                    };
                    return stack.is_empty().then(|| (at + 1, self.places[&to], test));
                }
                _ => return None,
            }
            at += 1;
        }
    }

    /// The statements of the items from `a` to `b`. `around` is the loop
    /// around them: its test and its end.
    fn block(&self, a: usize, b: usize, around: Option<(usize, usize)>) -> Result<Block, String> {
        let mut out = Block::default();
        let mut at = a;
        while at < b {
            if let Some((body, to, test)) = self.test(at) {
                at = self.branch(at, body, to, b, test, around, &mut out)?;
                continue;
            }
            if let Some(end) = self.switch(at, b, around, &mut out)? {
                at = end;
                continue;
            }
            let Some((op, args)) = self.command(at) else {
                return Err(format!("item {at} is not a command"));
            };
            let what = match self.jump(at) {
                Some(to) if around.is_some_and(|l| to == l.0) => What::Continue,
                Some(to) if around.is_some_and(|l| to == l.1) => What::Break,
                Some(to) if self.names.contains_key(&to) => What::Continues {
                    name: self.names[&to].clone(),
                },
                Some(to) if to > at => {
                    out.loose += 1;
                    out.push(
                        at,
                        What::Leave {
                            name: place_name(to),
                        },
                        Vec::new(),
                    );
                    if let Some(f) = out.stmts.last_mut() {
                        f.leaves.insert(to);
                    }
                    at += 1;
                    continue;
                }
                Some(to) => {
                    self.split.set(Some(to));
                    return Err(format!("the jump at item {at} goes back"));
                }
                None if op == OP_IF_JUMP => {
                    return Err(format!("the test at item {at} has a form of its own"));
                }
                None => What::Command {
                    op,
                    args: args
                        .iter()
                        .map(|a| match a {
                            Arg::Num(n) => Value::Num(*n),
                            Arg::At(to) => Value::Name(self.names[&self.places[to]].clone()),
                        })
                        .collect(),
                },
            };
            out.push(at, what, Vec::new());
            at += 1;
        }
        if at != b {
            return Err(format!("item {at} lies past the end of its block"));
        }
        out.sections(b);
        Ok(out)
    }

    /// The `if` or `while` whose test is at `at`, up to `b`; returns its end.
    #[allow(clippy::too_many_arguments)]
    fn branch(
        &self,
        at: usize,
        body: usize,
        to: usize,
        b: usize,
        test: Test,
        around: Option<(usize, usize)>,
        out: &mut Block,
    ) -> Result<usize, String> {
        if to < body || to > b {
            return Err(format!("the test at item {at} jumps out of its block"));
        }
        let last = to - 1;
        let over = if last >= body { self.jump(last) } else { None };
        if over == Some(at) {
            let mut inner = self.block(body, last, Some((at, to)))?;
            let what = What::While {
                test,
                body: inner.take(),
            };
            out.push(at, what, vec![inner]);
            return Ok(to);
        }
        let plain = || self.block(body, to, around).map(|then| (to, then, None));
        let both = |end| -> Result<_, String> {
            let then = self.block(body, last, around)?;
            Ok((end, then, Some(self.block(to, end, around)?)))
        };
        let loose = |x: &(usize, Block, Option<Block>)| {
            x.1.loose + x.2.as_ref().map_or(0, |e: &Block| e.loose)
        };
        // A jump at the end of the first part can skip the else part, or it
        // can close the last case of a switch in it.
        let (end, mut then, mut els) = match over.filter(|&e| e >= to && e <= b) {
            None => plain()?,
            Some(end) => {
                let (first, second) = if end > to {
                    (both(end), None)
                } else {
                    (plain(), Some(end))
                };
                match first {
                    Ok(x) if loose(&x) == 0 => x,
                    first => {
                        let other = match second {
                            Some(end) => both(end),
                            None => plain(),
                        };
                        match (first, other) {
                            (Ok(x), Ok(y)) => {
                                if loose(&y) < loose(&x) {
                                    y
                                } else {
                                    x
                                }
                            }
                            (Ok(x), Err(_)) | (Err(_), Ok(x)) => x,
                            (Err(e), Err(_)) => return Err(e),
                        }
                    }
                }
            }
        };
        let what = What::If {
            test,
            then: then.take(),
            els: els.as_mut().map(Block::take),
        };
        out.push(at, what, std::iter::once(then).chain(els).collect());
        Ok(end)
    }

    /// The switch at `at`, up to `b`; returns its end.
    fn switch(
        &self,
        at: usize,
        b: usize,
        around: Option<(usize, usize)>,
        out: &mut Block,
    ) -> Result<Option<usize>, String> {
        // One `25 var value, 31 to the body`.
        let value = |at| match (self.command(at)?, self.command(at + 1)?) {
            (
                (OP_COMPARE_CASE, &[Arg::Num(var), Arg::Num(value)]),
                (OP_IF_JUMP, &[Arg::Num(IF_EQUAL), Arg::At(to)]),
            ) => Some((var as u16, value as u16, self.places[&to])),
            _ => None,
        };
        let Some((var, ..)) = value(at) else {
            return Ok(None);
        };
        let wrong = || format!("the switch at item {at} has a form of its own");
        let mut next = at;
        let mut end = None;
        let mut cases = Vec::new();
        let mut inner = Vec::new();
        let mut default = None;
        while Some(next) != end {
            let mut over = next;
            let mut values = Vec::new();
            let mut bodies = BTreeSet::new();
            while let Some((_, value, to)) = value(over).filter(|v| v.0 == var) {
                values.push(value);
                bodies.insert(to);
                over += 2;
            }
            if values.is_empty() {
                let end = end.ok_or_else(wrong)?;
                let mut block = self.block(next, end, around)?;
                default = Some(block.take());
                inner.push(block);
                break;
            }
            let body = over + 1;
            let after = self.jump(over).ok_or_else(wrong)?;
            let last = after
                .checked_sub(1)
                .filter(|&l| l >= body)
                .ok_or_else(wrong)?;
            let to = self.jump(last).ok_or_else(wrong)?;
            if bodies != BTreeSet::from([body]) || end.is_some_and(|e| e != to) || to > b {
                return Err(wrong());
            }
            end = Some(to);
            let mut block = self.block(body, last, around)?;
            cases.push(Case {
                values,
                body: block.take(),
            });
            inner.push(block);
            next = after;
        }
        out.push(
            at,
            What::Switch {
                var,
                cases,
                default,
            },
            inner,
        );
        Ok(end)
    }
}

/// Makes the statements of a script file.
pub fn lift(script: &Script) -> Result<Tree, String> {
    // A part that only a `goto` reaches shows when the jump to it does not
    // fit: then the file is read again with a part there.
    let mut split = BTreeSet::new();
    loop {
        let mut more = None;
        match lift_with(script, &split, &mut more) {
            Err(_) if more.is_some_and(|at| split.insert(at)) => {}
            done => return done,
        }
    }
}

fn lift_with(
    script: &Script,
    split: &BTreeSet<usize>,
    more: &mut Option<usize>,
) -> Result<Tree, String> {
    let mut items = Vec::new();
    let mut places = BTreeMap::new();
    let mut starts = BTreeSet::new();
    for item in &script.items {
        if let Item::Label { id, list } = item {
            places.insert(*id, items.len());
            if *list {
                starts.insert(items.len());
            }
        } else {
            items.push(item);
        }
    }
    let mut numbers: BTreeMap<usize, Vec<u16>> = BTreeMap::new();
    for (e, number) in script.entries.iter().zip(1..) {
        numbers.entry(places[e]).or_default().push(number);
    }
    starts.extend(numbers.keys());
    starts.extend(split);
    for item in &items {
        if let Item::Command {
            op: OP_CALL | OP_IF_CALL,
            args,
        } = item
        {
            starts.extend(args.iter().filter_map(|a| match a {
                Arg::At(to) => Some(places[to]),
                Arg::Num(_) => None,
            }));
        }
    }
    for (at, item) in items.iter().enumerate() {
        match item {
            Item::Bytes(_) => starts.extend([at, at + 1]),
            // Commands that only a jump goes over can follow a list.
            Item::WarpsEnd
            | Item::Step {
                action: STEPS_END, ..
            } => {
                starts.insert(at + 1);
            }
            _ => {}
        }
    }
    starts.remove(&items.len());

    let (mut subs, mut warps) = (0, 0);
    let mut names = BTreeMap::new();
    let mut taken = BTreeSet::new();
    let ends = starts.iter().skip(1).copied().chain([items.len()]);
    for (&at, end) in starts.iter().zip(ends) {
        let run = &items[at..end];
        let name = match (run[0], numbers.get(&at)) {
            (Item::Command { .. }, Some(n)) => format!("script_{}", n[0]),
            (Item::Command { .. }, None) => {
                subs += 1;
                let key = scriptnames::code_key(run, |l| places[&l], at);
                let known = scriptnames::sub_name(key);
                let wish = known.map_or_else(|| format!("sub_{subs}"), String::from);
                let more = (2..).map(|n| format!("{wish}_{n}"));
                let mut all = std::iter::once(wish.clone()).chain(more);
                all.find(|n| !taken.contains(n)).unwrap_or_default()
            }
            (Item::Step { .. }, _) => {
                let steps = run.iter().filter_map(|i| match i {
                    Item::Step { action, count } if *action != STEPS_END => Some((*action, *count)),
                    _ => None,
                });
                scriptnames::lettered(&scriptnames::moves_name(steps), |n| taken.contains(n))
            }
            (Item::Warp(_) | Item::WarpsEnd, _) => {
                warps += 1;
                format!("floors_{warps}")
            }
            _ => continue,
        };
        taken.insert(name.clone());
        names.insert(at, name);
    }
    let lifter = Lifter {
        items,
        places,
        names,
        split: Cell::new(None),
    };

    let mut parts = Vec::new();
    let ends = starts.iter().skip(1).copied().chain([lifter.items.len()]);
    for (&at, end) in starts.iter().zip(ends) {
        let name = || lifter.names[&at].clone();
        let run = &lifter.items[at..end];
        parts.push(match run[0] {
            Item::Command { .. } => {
                let block = lifter
                    .block(at, end, None)
                    .and_then(|b| match b.leaves().first() {
                        Some(to) => {
                            lifter.split.set(Some(*to));
                            Err(format!("a jump goes to item {to}"))
                        }
                        None => Ok(b),
                    });
                let mut block = block.map_err(|e| {
                    *more = lifter.split.get();
                    format!("{}: {e}", name())
                })?;
                let mut body = block.take();
                name_sections(&mut body, &mut BTreeMap::new());
                find_runs(&mut body);
                if !ended(&body) {
                    let next = lifter.names.get(&end).ok_or("the last script has no end")?;
                    body.push(What::Continues { name: next.clone() }.into());
                }
                Part::Code {
                    name: name(),
                    numbers: numbers.remove(&at).unwrap_or_default(),
                    body,
                }
            }
            Item::Step { .. } => {
                let mut steps: Vec<_> = run
                    .iter()
                    .map(|i| match i {
                        Item::Step { action, count } => Ok(Row::from((*action, *count))),
                        _ => Err(format!("{} is not only steps", name())),
                    })
                    .collect::<Result<_, _>>()?;
                let Some((STEPS_END, end)) = steps.pop().and_then(|s| s.row) else {
                    return Err(format!("{} has no end", name()));
                };
                Part::Moves {
                    name: name(),
                    steps,
                    end,
                }
            }
            Item::Warp(_) | Item::WarpsEnd => Part::Warps {
                name: name(),
                rows: run
                    .iter()
                    .filter_map(|i| match i {
                        Item::Warp(row) => Some(Row::from(*row)),
                        _ => None,
                    })
                    .collect(),
            },
            Item::Bytes(bytes) => Part::Unused {
                bytes: bytes.clone(),
            },
            Item::Label { .. } => unreachable!("the labels are left out"),
        });
    }
    Ok(Tree { parts })
}

/// Whether a command ends the script or sub, or goes somewhere else.
fn stops(op: u16) -> bool {
    matches!(op, OP_HALT | OP_RETURN | 27 | 29 | OP_JUMP)
}

/// Whether nothing goes past the last of these statements. After a block
/// something always can: that is where its jumps go.
fn ended(stmts: &[Stmt]) -> bool {
    let mut real = stmts.iter().rev().map(|s| &s.what);
    match real.find(|w| !matches!(w, What::Comment { .. } | What::Blank)) {
        Some(What::Command { op, .. }) => stops(*op),
        Some(What::Continues { .. } | What::Leave { .. } | What::Break | What::Continue) => true,
        _ => false,
    }
}

/// Names the sections of a script `end_1`, `end_2`... in reading order.
fn name_sections(stmts: &mut [Stmt], names: &mut BTreeMap<String, String>) {
    for s in stmts {
        let rename = |name: &mut String, names: &mut BTreeMap<String, String>| {
            let next = format!("end_{}", names.len() + 1);
            *name = names.entry(name.clone()).or_insert(next).clone();
        };
        match &mut s.what {
            What::Section { name, .. } | What::Leave { name } => rename(name, names),
            _ => {}
        }
        for inner in s.what.blocks_mut() {
            name_sections(inner, names);
        }
    }
}

/// The statements that run a shared script, as one: 9 for each variable, 42
/// for each, 28, and 10 for each from the last to the first.
fn find_runs(stmts: &mut Vec<Stmt>) {
    for s in &mut *stmts {
        for inner in s.what.blocks_mut() {
            find_runs(inner);
        }
    }
    let mut at = 0;
    while at < stmts.len() {
        let command = |i: usize| match &stmts.get(i)?.what {
            What::Command { op, args } => Some((*op, args.as_slice())),
            _ => None,
        };
        let Some((OP_RUN, &[Value::Num(script)])) = command(at) else {
            at += 1;
            continue;
        };
        let var = |i: usize| Value::Num(u32::from(FIRST_ARG) + i as u32);
        let pops = (at + 1..)
            .take_while(|&i| matches!(command(i), Some((OP_POP, _))))
            .count();
        // The pops after it may belong to something else, so the longest
        // run that fits on both sides counts.
        let found = (0..=pops).rev().find_map(|n| {
            let first = at.checked_sub(2 * n)?;
            let mut args = Vec::new();
            for i in 0..n {
                let pushed = command(first + i)? == (OP_PUSH_VAR, &[var(i)][..]);
                let popped = command(at + n - i)? == (OP_POP, &[var(i)][..]);
                args.push(match command(first + n + i)? {
                    (OP_SET, [to, value]) if *to == var(i) => value.clone(),
                    (OP_GET_BANK, [to]) if *to == var(i) => Value::Name(OWN_TEXT.into()),
                    _ => return None,
                });
                if !pushed || !popped {
                    return None;
                }
            }
            Some((first, n, args))
        });
        let Some((first, n, args)) = found else {
            at += 1;
            continue;
        };
        let run = What::Run {
            script: script as u16,
            args,
        };
        stmts.splice(first..=at + n, [run.into()]);
        at = first + 1;
    }
}

impl What {
    /// The statement lists inside.
    pub fn blocks(&self) -> Vec<&Vec<Stmt>> {
        match self {
            What::If { then, els, .. } => std::iter::once(then).chain(els).collect(),
            What::While { body, .. } | What::Section { body, .. } => vec![body],
            What::Switch { cases, default, .. } => {
                cases.iter().map(|c| &c.body).chain(default).collect()
            }
            _ => Vec::new(),
        }
    }

    pub fn blocks_mut(&mut self) -> Vec<&mut Vec<Stmt>> {
        match self {
            What::If { then, els, .. } => std::iter::once(then).chain(els).collect(),
            What::While { body, .. } | What::Section { body, .. } => vec![body],
            What::Switch { cases, default, .. } => {
                let cases = cases.iter_mut().map(|c| &mut c.body);
                cases.chain(default).collect()
            }
            _ => Vec::new(),
        }
    }
}

// From statements to instructions.

#[derive(Default)]
struct Lowerer {
    items: Vec<Item>,
    labels: Label,
    /// The parts' labels, by name.
    names: BTreeMap<String, Label>,
    /// The sections around the statement, and where `Leave` goes.
    sections: Vec<(String, Label)>,
    /// The loops around it: test and end.
    loops: Vec<(Label, Label)>,
}

impl Lowerer {
    fn label(&mut self) -> Label {
        self.labels += 1;
        self.labels
    }

    fn put(&mut self, id: Label, list: bool) {
        self.items.push(Item::Label { id, list });
    }

    fn command(&mut self, op: u16, args: &[Arg]) {
        self.items.push(Item::Command {
            op,
            args: args.to_vec(),
        });
    }

    fn jump(&mut self, to: Label) {
        self.command(OP_JUMP, &[Arg::At(to)]);
    }

    fn side(&mut self, side: Side) {
        match side {
            Side::Num(n) => self.command(OP_PUSH_NUMBER, &[Arg::Num(n.into())]),
            Side::Var(n) => self.command(OP_PUSH_VAR, &[Arg::Num(n.into())]),
        }
    }

    fn test(&mut self, test: &Test) {
        let how = match test {
            Test::Compare { left, how, right } => {
                self.side(*left);
                self.side(*right);
                u32::from(*how)
            }
            Test::Flag { flag, set } => {
                self.command(OP_PUSH_FLAG, &[Arg::Num((*flag).into())]);
                self.side(Side::Num((*set).into()));
                1
            }
            Test::And { left, right } | Test::Or { left, right } => {
                self.test(left);
                self.test(right);
                if matches!(test, Test::And { .. }) {
                    AND
                } else {
                    OR
                }
            }
        };
        self.command(OP_COMPARE, &[Arg::Num(how)]);
    }

    /// A test, and the jump to `to` when it is not true.
    fn unless(&mut self, test: &Test, to: Label) {
        self.test(test);
        self.command(OP_IF_JUMP, &[Arg::Num(IF_NOT), Arg::At(to)]);
    }

    fn part(&self, name: &str) -> Result<Label, String> {
        let l = self.names.get(name);
        l.copied().ok_or_else(|| format!("nothing is named {name}"))
    }

    fn block(&mut self, stmts: &[Stmt]) -> Result<(), String> {
        stmts.iter().try_for_each(|s| self.stmt(&s.what))
    }

    fn stmt(&mut self, what: &What) -> Result<(), String> {
        match what {
            What::Command { op, args } => {
                let args = args
                    .iter()
                    .map(|a| match a {
                        Value::Num(n) => Ok(Arg::Num(*n)),
                        Value::Name(name) => self.part(name).map(Arg::At),
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                self.command(*op, &args);
            }
            What::Run { script, args } => {
                let var = |i: usize| Arg::Num(u32::from(FIRST_ARG) + i as u32);
                for i in 0..args.len() {
                    self.command(OP_PUSH_VAR, &[var(i)]);
                }
                for (i, a) in args.iter().enumerate() {
                    match a {
                        Value::Num(n) => self.command(OP_SET, &[var(i), Arg::Num(*n)]),
                        Value::Name(n) if n == OWN_TEXT => self.command(OP_GET_BANK, &[var(i)]),
                        Value::Name(n) => return Err(format!("a shared script cannot use {n}")),
                    }
                }
                self.command(OP_RUN, &[Arg::Num((*script).into())]);
                for i in (0..args.len()).rev() {
                    self.command(OP_POP, &[var(i)]);
                }
            }
            What::If { test, then, els } => {
                let (over, end) = (self.label(), self.label());
                self.unless(test, over);
                self.block(then)?;
                if let Some(els) = els {
                    self.jump(end);
                    self.put(over, false);
                    self.block(els)?;
                    self.put(end, false);
                } else {
                    self.put(over, false);
                }
            }
            What::While { test, body } => {
                let (top, end) = (self.label(), self.label());
                self.put(top, false);
                self.unless(test, end);
                self.loops.push((top, end));
                self.block(body)?;
                self.loops.pop();
                self.jump(top);
                self.put(end, false);
            }
            What::Switch {
                var,
                cases,
                default,
            } => {
                let end = self.label();
                for case in cases {
                    let (body, next) = (self.label(), self.label());
                    if case.values.is_empty() {
                        return Err("a case has no value".into());
                    }
                    for &value in &case.values {
                        let args = [Arg::Num((*var).into()), Arg::Num(value.into())];
                        self.command(OP_COMPARE_CASE, &args);
                        self.command(OP_IF_JUMP, &[Arg::Num(IF_EQUAL), Arg::At(body)]);
                    }
                    self.jump(next);
                    self.put(body, false);
                    self.block(&case.body)?;
                    self.jump(end);
                    self.put(next, false);
                }
                self.block(default.as_deref().unwrap_or_default())?;
                self.put(end, false);
            }
            What::Section { name, body } => {
                let end = self.label();
                self.sections.push((name.clone(), end));
                self.block(body)?;
                self.sections.pop();
                self.put(end, false);
            }
            What::Leave { name } => {
                let around = self.sections.iter().rev().find(|s| s.0 == *name);
                let to = around.ok_or_else(|| format!("no section {name} around leave"))?;
                self.jump(to.1);
            }
            What::Break | What::Continue => {
                let word = if *what == What::Break {
                    "break"
                } else {
                    "continue"
                };
                let &(top, end) = self
                    .loops
                    .last()
                    .ok_or_else(|| format!("{word} outside a loop"))?;
                self.jump(if *what == What::Break { end } else { top });
            }
            What::Continues { name } => {
                let to = self.part(name)?;
                self.jump(to);
            }
            What::Comment { .. } | What::Blank => {}
        }
        Ok(())
    }
}

/// Turns the statements back into instructions.
pub fn lower(tree: &Tree) -> Result<Script, String> {
    let mut low = Lowerer::default();
    let mut scripts = BTreeMap::new();
    for part in &tree.parts {
        let (Part::Code { name, .. } | Part::Moves { name, .. } | Part::Warps { name, .. }) = part
        else {
            continue;
        };
        let label = low.label();
        if low.names.insert(name.clone(), label).is_some() {
            return Err(format!("two parts are named {name}"));
        }
        if let Part::Code { numbers, .. } = part {
            for &n in numbers {
                if scripts.insert(n, label).is_some() {
                    return Err(format!("script {n} is there twice"));
                }
            }
        }
    }
    if let Some((n, _)) = (1..).zip(scripts.keys()).find(|(n, k)| n != *k) {
        return Err(format!("there is no script {n}"));
    }

    for (k, part) in tree.parts.iter().enumerate() {
        match part {
            Part::Code {
                name,
                numbers,
                body,
            } => {
                low.put(low.names[name], false);
                // A script that goes on with the next one needs no jump.
                let next = tree.parts[k + 1..].iter().find_map(|p| match p {
                    Part::Comment { .. } | Part::Blank => None,
                    Part::Code { name, .. } => Some(Some(name)),
                    _ => Some(None),
                });
                let real = |s: &Stmt| !matches!(s.what, What::Comment { .. } | What::Blank);
                let last = body.iter().rposition(real).filter(|&i| {
                    matches!(&body[i].what, What::Continues { name } if next.flatten() == Some(name))
                });
                let rest = &body[..last.unwrap_or(body.len())];
                low.block(rest).map_err(|e| format!("{name}: {e}"))?;
                // The end of the braces is the end of the script.
                if last.is_none() && !ended(rest) {
                    let op = if numbers.is_empty() {
                        OP_RETURN
                    } else {
                        OP_HALT
                    };
                    low.command(op, &[]);
                }
            }
            Part::Moves { name, steps, end } => {
                low.put(low.names[name], true);
                let last = (STEPS_END, *end);
                for (action, count) in steps.iter().filter_map(|s| s.row).chain([last]) {
                    low.items.push(Item::Step { action, count });
                }
            }
            Part::Warps { name, rows } => {
                low.put(low.names[name], true);
                low.items
                    .extend(rows.iter().filter_map(|r| r.row).map(Item::Warp));
                low.items.push(Item::WarpsEnd);
            }
            Part::Unused { bytes } => low.items.push(Item::Bytes(bytes.clone())),
            Part::Comment { .. } | Part::Blank => {}
        }
    }
    Ok(Script {
        entries: scripts.into_values().collect(),
        items: low.items,
    })
}

/// Reads a script file into statements.
pub fn read(b: &[u8]) -> Result<Tree, String> {
    lift(&fieldscript::decode(b)?)
}

/// Writes statements as a script file.
pub fn write(tree: &Tree) -> Result<Vec<u8>, String> {
    check_args(tree)?;
    fieldscript::encode(&lower(tree)?)
}

/// A list used as a sub, or a sub as a list.
fn check_args(tree: &Tree) -> Result<(), String> {
    let lists: BTreeSet<&str> = tree
        .parts
        .iter()
        .filter_map(|p| match p {
            Part::Moves { name, .. } | Part::Warps { name, .. } => Some(name.as_str()),
            _ => None,
        })
        .collect();
    fn walk(stmts: &[Stmt], lists: &BTreeSet<&str>) -> Result<(), String> {
        for s in stmts {
            match &s.what {
                What::Command { op, args } => {
                    let info = fieldscript::command(*op).ok_or(format!("no command {op}"))?;
                    for (v, (_, kind)) in args.iter().zip(&info.args) {
                        let Value::Name(n) = v else { continue };
                        if lists.contains(n.as_str()) != (*kind == Kind::Data) {
                            return Err(format!("{} cannot use {n}", info.name));
                        }
                    }
                }
                What::If { then, els, .. } => {
                    walk(then, lists)?;
                    walk(els.as_deref().unwrap_or_default(), lists)?;
                }
                What::While { body, .. } | What::Section { body, .. } => walk(body, lists)?,
                What::Switch { cases, default, .. } => {
                    for c in cases {
                        walk(&c.body, lists)?;
                    }
                    walk(default.as_deref().unwrap_or_default(), lists)?;
                }
                _ => {}
            }
        }
        Ok(())
    }
    tree.parts.iter().try_for_each(|p| match p {
        Part::Code { body, .. } => walk(body, &lists),
        _ => Ok(()),
    })
}
