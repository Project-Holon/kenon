//! The block view of a script's text (docs/script-editor.md): `view` gives
//! every statement with its values already written out, and `edit` does what
//! a click on a block does to the text. The text stays the one thing both
//! views change, so they share one undo history and one form.
//!
//! A path names a thing in a file: the part, then the statement in it, then
//! the block of that statement, the statement in that, and so on. `[2, 0, 1,
//! 3]` is part 2, its first statement, the second block of it (an `else`),
//! and the fourth statement there.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::fieldscript::Kind;
use crate::scriptflow::{self, Facts, Held};
use crate::scripthelp::{self, ArgHelp};
use crate::scriptnames;
use crate::scripttext::{self, Error, Names, Span};
use crate::scripttree::{Case, Part, Row, Stmt, Test, Tree, Value, What, COMPARES};

/// What a number stands for, for showing only: the text of a message, the
/// name of a trainer or a zone. The second number is the text bank.
pub type Lookup<'a> = dyn Fn(&str, u32, Option<u32>) -> Option<String> + 'a;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Node {
    pub path: Vec<usize>,
    pub lines: Span,
    pub kind: &'static str,
    /// The name, test, variable or comment.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub head: String,
    /// The test of an if or while, when it is no mix of `and` and `or`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub test: Option<TestView>,
    /// The number of the command or the shared script.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub op: Option<u16>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<Field>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub blocks: Vec<Block>,
}

/// Comparisons with one word between them, each as the text has it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TestView {
    /// `and` or `or`, with more than one.
    pub join: &'static str,
    pub items: Vec<TestItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum TestItem {
    Compare {
        left: String,
        how: &'static str,
        right: String,
        /// What the number stands for: an answer.
        #[serde(skip_serializing_if = "Option::is_none")]
        means: Option<String>,
        /// Every answer there can be.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        answers: Vec<(u32, String)>,
    },
    Flag {
        /// As the text has it.
        flag: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        number: Option<u16>,
        set: bool,
    },
}

fn test_view(test: &Test, names: &Names) -> Option<TestView> {
    fn collect(
        test: &Test,
        names: &Names,
        join: &mut &'static str,
        out: &mut Vec<TestItem>,
    ) -> Option<()> {
        let (left, word, right) = match test {
            Test::Compare { left, how, right } => {
                out.push(TestItem::Compare {
                    left: scripttext::side_text(*left, names),
                    how: COMPARES.get(usize::from(*how))?,
                    right: scripttext::side_text(*right, names),
                    means: None,
                    answers: Vec::new(),
                });
                return Some(());
            }
            Test::Flag { flag, set } => {
                out.push(TestItem::Flag {
                    flag: scripttext::flag_text(*flag, names),
                    number: (!scripttext::is_variable((*flag).into())).then_some(*flag),
                    set: *set,
                });
                return Some(());
            }
            Test::And { left, right } => (left, "and", right),
            Test::Or { left, right } => (left, "or", right),
        };
        if !join.is_empty() && *join != word {
            return None;
        }
        *join = word;
        collect(left, names, join, out)?;
        collect(right, names, join, out)
    }
    let (mut join, mut items) = ("", Vec::new());
    collect(test, names, &mut join, &mut items)?;
    Some(TestView { join, items })
}

/// A value of a statement, as the text has it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Field {
    pub label: String,
    pub text: String,
    pub kind: Kind,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub meaning: String,
    /// The text leaves this one out.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub usual: bool,
    /// The variable that takes the result.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub result: bool,
    /// The text of the message, the name of the trainer...
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shown: Option<String>,
    /// The number, when it is one and no variable.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub number: Option<u32>,
    /// The numbers a variable can hold here, with what they stand for, when
    /// the script itself sets them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<(u32, Option<String>)>,
    /// What each number does, for a value that picks from a short list.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<(u32, String)>,
    /// The text bank of a message.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bank: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Block {
    pub path: Vec<usize>,
    /// `then`, `else`, `case`, `default` or `body`.
    pub kind: &'static str,
    /// The values of a case.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub head: String,
    /// What the values of a case stand for.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub means: String,
    pub nodes: Vec<Node>,
}

/// A change in the block view.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "edit", rename_all = "camelCase")]
pub enum Edit {
    /// Writes a value of a statement or list row.
    Field {
        path: Vec<usize>,
        field: usize,
        text: String,
    },
    /// Writes the name, test, variable or comment, or the values of the case
    /// whose block the path names.
    Head {
        path: Vec<usize>,
        text: String,
    },
    /// Writes the comment beside a statement; none takes it off.
    Note {
        path: Vec<usize>,
        text: Option<String>,
    },
    /// Puts text in: parts, statements or list rows. The last number of the
    /// path is the place it gets.
    Insert {
        path: Vec<usize>,
        text: String,
    },
    Remove {
        paths: Vec<Vec<usize>>,
    },
    /// `to` is a place in the file as it is before.
    Move {
        from: Vec<usize>,
        to: Vec<usize>,
    },
    /// Puts a second one of something at a place.
    Copy {
        from: Vec<usize>,
        to: Vec<usize>,
    },
    /// Adds an else part, a case, or a default.
    AddBlock {
        path: Vec<usize>,
        kind: String,
    },
    RemoveBlock {
        path: Vec<usize>,
    },
}

/// What an edit gives: the new text, and what to select in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Edited {
    pub text: String,
    pub select: Option<Vec<usize>>,
}

/// What a menu gives when the player backs out of it.
const MENU_LEFT: u32 = 65534;
/// The story steps that have words go up to here.
const MOST_STEPS: u32 = 256;

// Showing.

struct Viewer<'a> {
    facts: Facts,
    names: &'a Names,
    look: &'a Lookup<'a>,
    lines: std::iter::Copied<std::slice::Iter<'a, Span>>,
}

/// Every part of a text, with what is inside.
pub fn view<'a>(
    tree: &Tree,
    lines: &'a [Span],
    names: &'a Names,
    look: &'a Lookup<'a>,
) -> Vec<Node> {
    let mut v = Viewer {
        facts: scriptflow::facts(tree),
        names,
        look,
        lines: lines.iter().copied(),
    };
    let parts = tree.parts.iter().enumerate();
    parts.map(|(i, p)| v.part(vec![i], p)).collect()
}

/// `path` and one number more.
fn under(path: &[usize], i: usize) -> Vec<usize> {
    path.iter().copied().chain([i]).collect()
}

impl Viewer<'_> {
    fn node(&mut self, path: &[usize], kind: &'static str) -> Node {
        Node {
            path: path.to_vec(),
            lines: self.lines.next().unwrap_or_default(),
            kind,
            head: String::new(),
            test: None,
            op: None,
            fields: Vec::new(),
            note: None,
            blocks: Vec::new(),
        }
    }

    fn part(&mut self, path: Vec<usize>, part: &Part) -> Node {
        let kind = match part {
            Part::Code { numbers, .. } if numbers.is_empty() => "sub",
            Part::Code { .. } => "script",
            Part::Moves { .. } => "moves",
            Part::Warps { .. } => "warps",
            Part::Unused { .. } => "unused",
            Part::Comment { .. } => "comment",
            Part::Blank => "blank",
        };
        let mut node = self.node(&path, kind);
        let mut nodes = Vec::new();
        match part {
            Part::Code {
                name,
                numbers,
                body,
            } => {
                node.head.clone_from(name);
                if !numbers.is_empty() {
                    let list = scripttext::script_numbers(numbers);
                    node.fields.push(plain("numbers", list));
                }
                nodes = self.stmts(&path, body);
            }
            Part::Moves { name, steps, .. } => {
                node.head.clone_from(name);
                for (i, row) in steps.iter().enumerate() {
                    let values = row.row.map(|(action, count)| {
                        let step = scripttext::step_name(action);
                        vec![plain("step", step), plain("times", count.to_string())]
                    });
                    nodes.push(self.row(under(&path, i), "step", values, row.note.as_ref()));
                }
            }
            Part::Warps { name, rows } => {
                node.head.clone_from(name);
                for (i, row) in rows.iter().enumerate() {
                    let values = row.row.map(|r| {
                        let labels = ["message", "zone", "x", "y", "z"];
                        let mut f: Vec<_> = r
                            .iter()
                            .zip(labels)
                            .map(|(n, label)| plain(label, n.to_string()))
                            .collect();
                        f[1].shown = (self.look)("zone", r[1].into(), None);
                        f
                    });
                    nodes.push(self.row(under(&path, i), "warp", values, row.note.as_ref()));
                }
            }
            Part::Unused { bytes } => node.head = bytes.len().to_string(),
            Part::Comment { text } => node.head.clone_from(text),
            Part::Blank => {}
        }
        if matches!(kind, "sub" | "script" | "moves" | "warps") {
            node.blocks.push(Block {
                path,
                kind: "body",
                head: String::new(),
                means: String::new(),
                nodes,
            });
        }
        node
    }

    fn row(
        &mut self,
        path: Vec<usize>,
        kind: &'static str,
        values: Option<Vec<Field>>,
        note: Option<&String>,
    ) -> Node {
        let kind = match (&values, note) {
            (Some(_), _) => kind,
            (None, Some(_)) => "comment",
            (None, None) => "blank",
        };
        let mut node = self.node(&path, kind);
        if values.is_none() {
            node.head = note.cloned().unwrap_or_default();
        } else {
            node.note = note.cloned();
        }
        node.fields = values.unwrap_or_default();
        node
    }

    fn stmts(&mut self, path: &[usize], stmts: &[Stmt]) -> Vec<Node> {
        let mut nodes = Vec::with_capacity(stmts.len());
        for (i, s) in stmts.iter().enumerate() {
            let mut node = self.stmt(under(path, i), s);
            // Which map's script this is depends on the warp after it.
            for f in node.fields.iter_mut().filter(|f| f.meaning == "arrival") {
                f.shown = f
                    .number
                    .and_then(|n| (self.look)("arrival", n, scriptnames::warp_after(stmts, i)));
            }
            nodes.push(node);
        }
        nodes
    }

    fn stmt(&mut self, path: Vec<usize>, stmt: &Stmt) -> Node {
        let mut node = self.node(&path, stmt.what.kind());
        node.note.clone_from(&stmt.note);
        node.head = scripttext::head(&stmt.what, self.names);
        if let What::If { test, .. } | What::While { test, .. } = &stmt.what {
            node.test = test_view(test, self.names);
            for (i, item) in node.test.iter_mut().flat_map(|t| &mut t.items).enumerate() {
                if let TestItem::Compare {
                    left,
                    right,
                    means,
                    answers,
                    ..
                } = item
                {
                    let all = self.answers(&path, i, self.names.var_id(left));
                    *means = right.parse().ok().and_then(|n| all.get(&n).cloned());
                    *answers = all.into_iter().collect();
                }
            }
        }
        match &stmt.what {
            What::Command { op, args } => {
                node.op = Some(*op);
                if let Some(help) = scripthelp::help(*op) {
                    let result = help.result().filter(|&i| {
                        let Some(Value::Num(n)) = args.get(i) else {
                            return false;
                        };
                        scripttext::is_variable(*n)
                    });
                    let bank = help
                        .args
                        .iter()
                        .position(|a| a.meaning.as_deref() == Some("bank"));
                    let bank = bank.and_then(|i| args.get(i));
                    for (i, (value, arg)) in args.iter().zip(&help.args).enumerate() {
                        let mut f = self.field(value, arg, bank);
                        f.result = Some(i) == result;
                        // A step of the story: `garden_story = 1`.
                        if let (40, 1, Some(n), Some(Value::Num(var))) =
                            (*op, i, f.number, args.first())
                        {
                            f.shown = (self.look)("variable", *var, Some(n));
                        }
                        self.choices(&path, i, &mut f, bank);
                        node.fields.push(f);
                    }
                }
            }
            What::Run { script, args } => {
                node.op = Some(*script);
                let number = Value::Num((*script).into());
                node.fields.push(self.field(&number, &script_arg(), None));
                for (i, value) in args.iter().enumerate() {
                    let known = scripthelp::shared(*script).and_then(|h| h.args.get(i));
                    let arg = known.cloned().unwrap_or(ArgHelp {
                        label: format!("arg{i}"),
                        kind: Kind::Value,
                        meaning: None,
                        usual: None,
                        choices: Vec::new(),
                    });
                    let mut f = self.field(value, &arg, None);
                    self.choices(&path, i + 1, &mut f, None);
                    node.fields.push(f);
                }
            }
            What::If { then, els, .. } => {
                let nodes = self.stmts(&under(&path, 0), then);
                node.blocks.push(block(under(&path, 0), "then", nodes));
                if let Some(els) = els {
                    let nodes = self.stmts(&under(&path, 1), els);
                    node.blocks.push(block(under(&path, 1), "else", nodes));
                }
            }
            What::While { body, .. } | What::Section { body, .. } => {
                let nodes = self.stmts(&under(&path, 0), body);
                node.blocks.push(block(under(&path, 0), "body", nodes));
            }
            What::Switch {
                var,
                cases,
                default,
            } => {
                let all = self.answers(&path, 0, Some(*var));
                for (i, case) in cases.iter().enumerate() {
                    let nodes = self.stmts(&under(&path, i), &case.body);
                    let mut b = block(under(&path, i), "case", nodes);
                    let means = case.values.iter().filter_map(|&n| all.get(&n.into()));
                    b.means = means.cloned().collect::<Vec<_>>().join(", ");
                    let values: Vec<_> = case.values.iter().map(u16::to_string).collect();
                    b.head = values.join(", ");
                    node.blocks.push(b);
                }
                if let Some(body) = default {
                    let at = under(&path, cases.len());
                    let nodes = self.stmts(&at, body);
                    node.blocks.push(block(at, "default", nodes));
                }
            }
            _ => {}
        }
        node
    }

    /// What the numbers that a variable is compared with stand for.
    fn answers(&self, path: &[usize], i: usize, var: Option<u16>) -> BTreeMap<u32, String> {
        match self.facts.answers.get(&(path.to_vec(), i)) {
            Some(Held::Result { op, job }) => {
                scripthelp::gives(*op, *job).cloned().unwrap_or_default()
            }
            Some(Held::Menu(items)) => {
                let item = |(n, m): (&u32, &u32)| {
                    let text = (self.look)("message", *m, Some(scripthelp::ZONE_TEXT))?;
                    Some((*n, text))
                };
                let mut all: BTreeMap<_, _> = items.iter().filter_map(item).collect();
                if !all.is_empty() {
                    all.entry(MENU_LEFT).or_insert_with(|| "Cancel".into());
                }
                all
            }
            _ => {
                let Some(var) = var else {
                    return BTreeMap::new();
                };
                let told = |n| Some((n, (self.look)("variable", var.into(), Some(n))?));
                (0..MOST_STEPS).filter_map(told).collect()
            }
        }
    }

    /// The numbers a variable can have here.
    fn choices(&self, path: &[usize], i: usize, f: &mut Field, bank: Option<&Value>) {
        if f.number.is_some() || f.result || f.meaning.is_empty() {
            return;
        }
        let Some(numbers) = self.facts.values.get(&(path.to_vec(), i)) else {
            return;
        };
        if f.meaning == "message" {
            f.bank = match bank {
                None => Some(scripthelp::ZONE_TEXT),
                Some(Value::Num(b)) if !scripttext::is_variable(*b) => Some(*b),
                Some(_) => return,
            };
        }
        let all = numbers.iter();
        f.choices = all
            .map(|&n| (n, (self.look)(&f.meaning, n, f.bank)))
            .collect();
    }

    fn field(&self, value: &Value, arg: &ArgHelp, bank: Option<&Value>) -> Field {
        let meaning = arg.meaning.clone().unwrap_or_default();
        let mut f = Field {
            label: arg.label.clone(),
            text: scripttext::value_text(value, arg, self.names),
            kind: arg.kind,
            meaning,
            usual: false,
            result: false,
            shown: None,
            number: None,
            choices: Vec::new(),
            options: arg.choices.clone(),
            bank: None,
        };
        if let Value::Num(n) = value {
            let plain = matches!(arg.kind, Kind::Value | Kind::Var);
            f.usual = arg.usual == Some(*n);
            if !(plain && scripttext::is_variable(*n)) {
                f.number = Some(*n);
                if f.meaning == "message" {
                    f.bank = match bank {
                        None => Some(scripthelp::ZONE_TEXT),
                        Some(Value::Num(b)) if !scripttext::is_variable(*b) => Some(*b),
                        // Only known when the game runs.
                        Some(_) => None,
                    };
                }
                if f.meaning != "message" || f.bank.is_some() {
                    f.shown = (self.look)(&f.meaning, *n, f.bank);
                }
                if let Some((_, words)) = f.options.iter().find(|(v, _)| v == n) {
                    f.shown = Some(words.clone());
                }
            }
        }
        f
    }
}

fn block(path: Vec<usize>, kind: &'static str, nodes: Vec<Node>) -> Block {
    Block {
        path,
        kind,
        head: String::new(),
        means: String::new(),
        nodes,
    }
}

/// The first value of a `RunScript`.
fn script_arg() -> ArgHelp {
    ArgHelp {
        label: "script".into(),
        kind: Kind::U16,
        meaning: Some("script".into()),
        usual: None,
        choices: Vec::new(),
    }
}

/// A value that is only text.
fn plain(label: &str, text: String) -> Field {
    Field {
        label: label.into(),
        number: text.parse().ok(),
        text,
        kind: Kind::U16,
        meaning: if label == "step" || label == "zone" {
            label.into()
        } else {
            String::new()
        },
        usual: false,
        result: false,
        shown: None,
        choices: Vec::new(),
        options: Vec::new(),
        bank: None,
    }
}

impl What {
    fn kind(&self) -> &'static str {
        match self {
            What::Command { .. } => "command",
            What::Run { .. } => "run",
            What::If { .. } => "if",
            What::While { .. } => "while",
            What::Switch { .. } => "switch",
            What::Section { .. } => "section",
            What::Leave { .. } => "leave",
            What::Break => "break",
            What::Continue => "continue",
            What::Continues { .. } => "goto",
            What::Comment { .. } => "comment",
            What::Blank => "blank",
        }
    }
}

// Editing.

const GONE: &str = "The script has changed. Try again";

/// The list that holds the statement of a path, and its place there.
fn list<'a>(tree: &'a mut Tree, path: &[usize]) -> Option<(&'a mut Vec<Stmt>, usize)> {
    let (&part, rest) = path.split_first()?;
    let (&at, between) = rest.split_last()?;
    let Part::Code { body, .. } = tree.parts.get_mut(part)? else {
        return None;
    };
    let mut body = body;
    for pair in between.chunks(2) {
        let &[stmt, block] = pair else { return None };
        body = body
            .get_mut(stmt)?
            .what
            .blocks_mut()
            .into_iter()
            .nth(block)?;
    }
    Some((body, at))
}

fn stmt<'a>(tree: &'a mut Tree, path: &[usize]) -> Option<&'a mut Stmt> {
    let (list, at) = list(tree, path)?;
    list.get_mut(at)
}

/// What can be cut out of one place and put in another.
enum Piece {
    Part(Part),
    Stmt(Stmt),
    Step(Row<(u16, u16)>),
    Warp(Row<[u16; 5]>),
}

fn take(tree: &mut Tree, path: &[usize]) -> Option<Piece> {
    if let &[at] = path {
        return (at < tree.parts.len()).then(|| Piece::Part(tree.parts.remove(at)));
    }
    if let &[part, at] = path {
        match tree.parts.get_mut(part)? {
            Part::Moves { steps, .. } => {
                return (at < steps.len()).then(|| Piece::Step(steps.remove(at)));
            }
            Part::Warps { rows, .. } => {
                return (at < rows.len()).then(|| Piece::Warp(rows.remove(at)));
            }
            _ => {}
        }
    }
    let (list, at) = list(tree, path)?;
    (at < list.len()).then(|| Piece::Stmt(list.remove(at)))
}

/// Puts pieces at a place. None when they do not belong there.
fn put(tree: &mut Tree, path: &[usize], pieces: Vec<Piece>) -> Option<()> {
    fn all<T>(pieces: Vec<Piece>, f: impl Fn(Piece) -> Option<T>) -> Option<Vec<T>> {
        pieces.into_iter().map(f).collect()
    }
    fn splice<T>(list: &mut Vec<T>, at: usize, new: Vec<T>) {
        let at = at.min(list.len());
        list.splice(at..at, new);
    }
    if let &[at] = path {
        let new = all(pieces, |p| match p {
            Piece::Part(p) => Some(p),
            _ => None,
        })?;
        splice(&mut tree.parts, at, new);
        return Some(());
    }
    if let &[part, at] = path {
        match tree.parts.get_mut(part)? {
            Part::Moves { steps, .. } => {
                let new = all(pieces, |p| match p {
                    Piece::Step(s) => Some(s),
                    _ => None,
                })?;
                splice(steps, at, new);
                return Some(());
            }
            Part::Warps { rows, .. } => {
                let new = all(pieces, |p| match p {
                    Piece::Warp(r) => Some(r),
                    _ => None,
                })?;
                splice(rows, at, new);
                return Some(());
            }
            _ => {}
        }
    }
    let (list, at) = list(tree, path)?;
    let new = all(pieces, |p| match p {
        Piece::Stmt(s) => Some(s),
        _ => None,
    })?;
    splice(list, at, new);
    Some(())
}

/// A path as it is once the thing at `gone` is out.
fn after_removal(path: &[usize], gone: &[usize]) -> Vec<usize> {
    let mut path = path.to_vec();
    if let Some((&at, before)) = gone.split_last() {
        if path.len() > before.len() && path.starts_with(before) && path[before.len()] > at {
            path[before.len()] -= 1;
        }
    }
    path
}

/// Does an edit, and writes the whole text again.
pub fn edit(text: &str, names: &Names, edit: &Edit) -> Result<Edited, Error> {
    let (mut tree, _) = scripttext::parse(text, names)?;
    let follows = named_by_steps(&tree, edit);
    let select = change(&mut tree, names, edit).map_err(|message| Error { line: 0, message })?;
    if let Some(at) = follows {
        name_by_steps(&mut tree, at);
    }
    let text = scripttext::print(&tree, names).text;
    Ok(Edited { text, select })
}

/// The movement list whose steps an edit changes, when the steps gave it its
/// name: `walk_up_3` with a step more is no `walk_up_3`.
fn named_by_steps(tree: &Tree, edit: &Edit) -> Option<usize> {
    let path = match edit {
        Edit::Field { path, .. } | Edit::Insert { path, .. } => path,
        Edit::Remove { paths } => paths.first()?,
        Edit::Move { from, to } | Edit::Copy { from, to } if from.first() == to.first() => to,
        _ => return None,
    };
    let &[at, _] = path.as_slice() else {
        return None;
    };
    let Part::Moves { name, steps, .. } = tree.parts.get(at)? else {
        return None;
    };
    let steps = steps.iter().filter_map(|r| r.row);
    scriptnames::named_by_steps(name, steps).then_some(at)
}

fn name_by_steps(tree: &mut Tree, at: usize) {
    let Some(Part::Moves { name, steps, .. }) = tree.parts.get(at) else {
        return;
    };
    let old = name.clone();
    let new = scriptnames::moves_name(steps.iter().filter_map(|r| r.row));
    let taken = |n: &str| {
        let mut others = tree.parts.iter().enumerate().filter(|(i, _)| *i != at);
        others.any(|(_, p)| p.name() == Some(n))
    };
    let new = scriptnames::lettered(&new, taken);
    for part in &mut tree.parts {
        if let Part::Code { body, .. } = part {
            rename(body, &old, &new);
        }
    }
    if let Some(Part::Moves { name, .. }) = tree.parts.get_mut(at) {
        *name = new;
    }
}

fn change(tree: &mut Tree, names: &Names, edit: &Edit) -> Result<Option<Vec<usize>>, String> {
    let gone = || GONE.to_string();
    let same = |path: &[usize]| Ok(Some(path.to_vec()));
    match edit {
        Edit::Field { path, field, text } => {
            set_field(tree, names, path, *field, text)?;
            same(path)
        }
        Edit::Head { path, text } => {
            set_head(tree, names, path, text.trim())?;
            same(path)
        }
        Edit::Note { path, text } => {
            let text = text.as_deref().map(str::trim).filter(|t| !t.is_empty());
            let text = text.map(|t| t.replace('\n', " "));
            if let &[part, at] = path.as_slice() {
                match tree.parts.get_mut(part) {
                    Some(Part::Moves { steps, .. }) => {
                        steps.get_mut(at).ok_or_else(gone)?.note = text;
                        return same(path);
                    }
                    Some(Part::Warps { rows, .. }) => {
                        rows.get_mut(at).ok_or_else(gone)?.note = text;
                        return same(path);
                    }
                    _ => {}
                }
            }
            stmt(tree, path).ok_or_else(gone)?.note = text;
            same(path)
        }
        Edit::Insert { path, text } => {
            let list = match path.as_slice() {
                [_] => "",
                &[part, _] => match tree.parts.get(part) {
                    Some(Part::Moves { .. }) => "moves",
                    Some(Part::Warps { .. }) => "warps",
                    _ => "sub",
                },
                _ => "sub",
            };
            let (piece, _) = if list.is_empty() {
                scripttext::parse_piece(text, names)
            } else {
                scripttext::parse_piece(&format!("{list} piece {{\n{text}\n}}\n"), names)
            }
            .map_err(|e| e.message)?;
            let pieces = if list.is_empty() {
                piece.parts.into_iter().map(Piece::Part).collect()
            } else {
                match piece.parts.into_iter().next() {
                    Some(Part::Code { body, .. }) => body.into_iter().map(Piece::Stmt).collect(),
                    Some(Part::Moves { steps, .. }) => steps.into_iter().map(Piece::Step).collect(),
                    Some(Part::Warps { rows, .. }) => rows.into_iter().map(Piece::Warp).collect(),
                    _ => Vec::new(),
                }
            };
            put(tree, path, pieces).ok_or("That does not belong here")?;
            same(path)
        }
        Edit::Remove { paths } => {
            // From the last to the first, so that the places still hold.
            let mut paths = paths.clone();
            paths.sort();
            for path in paths.iter().rev() {
                take(tree, path).ok_or_else(gone)?;
            }
            Ok(None)
        }
        Edit::Move { from, to } => {
            if to.starts_with(from) {
                return Err("A block cannot go into itself".into());
            }
            let piece = take(tree, from).ok_or_else(gone)?;
            let to = after_removal(to, from);
            put(tree, &to, vec![piece]).ok_or("That does not belong here")?;
            Ok(Some(to))
        }
        Edit::Copy { from, to } => {
            let piece = take(&mut tree.clone(), from).ok_or_else(gone)?;
            put(tree, to, vec![piece]).ok_or("That does not belong here")?;
            same(to)
        }
        Edit::AddBlock { path, kind } => {
            let stmt = stmt(tree, path).ok_or_else(gone)?;
            match (&mut stmt.what, kind.as_str()) {
                (What::If { els, .. }, "else") if els.is_none() => *els = Some(Vec::new()),
                (What::Switch { default, .. }, "default") if default.is_none() => {
                    *default = Some(Vec::new());
                }
                (What::Switch { cases, .. }, "case") => {
                    let used = |n: &u16| cases.iter().any(|c| c.values.contains(n));
                    let free = (0..).find(|n| !used(n)).unwrap_or_default();
                    cases.push(Case {
                        values: vec![free],
                        body: Vec::new(),
                    });
                }
                _ => return Err(gone()),
            }
            same(path)
        }
        Edit::RemoveBlock { path } => {
            let (&block, own) = path.split_last().ok_or_else(gone)?;
            let stmt = stmt(tree, own).ok_or_else(gone)?;
            match &mut stmt.what {
                What::If { els, .. } if block == 1 => *els = None,
                What::Switch { cases, default, .. } => {
                    if block == cases.len() {
                        *default = None;
                    } else if cases.len() > 1 && block < cases.len() {
                        cases.remove(block);
                    } else {
                        return Err("A switch has at least one case".into());
                    }
                }
                _ => return Err(gone()),
            }
            same(own)
        }
    }
}

/// Numbers with commas between them, one at least.
fn numbers(text: &str) -> Result<Vec<u16>, String> {
    let wrong = |n: &str| format!("{n} is not a number from 0 to 65535");
    let one = |n: &str| n.trim().parse::<u16>().map_err(|_| wrong(n.trim()));
    let mut out = Vec::new();
    for each in text.split(',') {
        let (first, last) = each.split_once(" to ").unwrap_or((each, each));
        out.extend(one(first)?..=one(last)?);
    }
    if out.is_empty() {
        return Err(wrong(text));
    }
    Ok(out)
}

fn set_field(
    tree: &mut Tree,
    names: &Names,
    path: &[usize],
    field: usize,
    text: &str,
) -> Result<(), String> {
    let gone = || GONE.to_string();
    match *path {
        [part] => {
            let Some(Part::Code { numbers: own, .. }) = tree.parts.get_mut(part) else {
                return Err(gone());
            };
            *own = numbers(text)?;
            return Ok(());
        }
        [part, at] => match tree.parts.get_mut(part) {
            Some(Part::Moves { steps, .. }) => {
                let row = steps.get_mut(at).and_then(|r| r.row.as_mut());
                let row = row.ok_or_else(gone)?;
                if field == 0 {
                    row.0 = scripttext::step_number(text.trim())?;
                } else {
                    row.1 = numbers(text)?[0];
                }
                return Ok(());
            }
            Some(Part::Warps { rows, .. }) => {
                let row = rows.get_mut(at).and_then(|r| r.row.as_mut());
                let value = row.and_then(|r| r.get_mut(field)).ok_or_else(gone)?;
                *value = numbers(text)?[0];
                return Ok(());
            }
            _ => {}
        },
        _ => {}
    }
    let stmt = stmt(tree, path).ok_or_else(gone)?;
    match &mut stmt.what {
        What::Command { op, args } => {
            let help = scripthelp::help(*op).ok_or_else(gone)?;
            let arg = help.args.get(field).ok_or_else(gone)?;
            let value = args.get_mut(field).ok_or_else(gone)?;
            *value = scripttext::parse_value(text, arg, names).map_err(|e| e.message)?;
        }
        What::Run { script, args } => {
            let Some(at) = field.checked_sub(1) else {
                let arg = script_arg();
                let value = scripttext::parse_value(text, &arg, names).map_err(|e| e.message)?;
                let Value::Num(n) = value else {
                    return Err(gone());
                };
                *script = n as u16;
                // A known script has its own number of values.
                if let Some(known) = scripthelp::shared(*script) {
                    args.resize(known.args.len(), Value::Num(0));
                }
                return Ok(());
            };
            let known = scripthelp::shared(*script).and_then(|h| h.args.get(at));
            let plain = ArgHelp {
                label: String::new(),
                kind: Kind::Value,
                meaning: None,
                usual: None,
                choices: Vec::new(),
            };
            let arg = known.unwrap_or(&plain);
            let value = args.get_mut(at).ok_or_else(gone)?;
            *value = scripttext::parse_run_value(text, arg, names).map_err(|e| e.message)?;
        }
        _ => return Err(gone()),
    }
    Ok(())
}

fn set_head(tree: &mut Tree, names: &Names, path: &[usize], text: &str) -> Result<(), String> {
    let gone = || GONE.to_string();
    let name = || scripttext::check_name(text).map_err(|e| e.message);
    let line = text.replace('\n', " ");
    if path.len() > 2 && path.len() % 2 == 1 {
        let (&block, own) = path.split_last().ok_or_else(gone)?;
        let values = numbers(text)?;
        let Some(What::Switch { cases, .. }) = stmt(tree, own).map(|s| &mut s.what) else {
            return Err(gone());
        };
        cases.get_mut(block).ok_or_else(gone)?.values = values;
        return Ok(());
    }
    if let &[at] = path {
        let old = match tree.parts.get_mut(at).ok_or_else(gone)? {
            Part::Comment { text } => {
                *text = line;
                return Ok(());
            }
            Part::Code { name: own, .. }
            | Part::Moves { name: own, .. }
            | Part::Warps { name: own, .. } => std::mem::replace(own, name()?),
            Part::Unused { .. } | Part::Blank => return Err(gone()),
        };
        // Everything that uses the part follows.
        for part in &mut tree.parts {
            if let Part::Code { body, .. } = part {
                rename(body, &old, text);
            }
        }
        return Ok(());
    }
    if let &[part, at] = path {
        let note = match tree.parts.get_mut(part) {
            Some(Part::Moves { steps, .. }) => steps.get_mut(at).map(|r| &mut r.note),
            Some(Part::Warps { rows, .. }) => rows.get_mut(at).map(|r| &mut r.note),
            _ => None,
        };
        if let Some(note) = note {
            *note = Some(line);
            return Ok(());
        }
    }
    let stmt = stmt(tree, path).ok_or_else(gone)?;
    match &mut stmt.what {
        What::If { test, .. } | What::While { test, .. } => {
            *test = scripttext::parse_test(text, names).map_err(|e| e.message)?;
        }
        What::Switch { var, .. } => {
            *var = scripttext::parse_variable(text, names).map_err(|e| e.message)?;
        }
        What::Section { name: own, body } => {
            let old = std::mem::replace(own, name()?);
            rename_leaves(body, &old, text);
        }
        What::Leave { name: own } | What::Continues { name: own } => *own = name()?,
        What::Comment { text } => *text = line,
        _ => return Err(gone()),
    }
    Ok(())
}

/// Gives a part its new name wherever statements use it.
fn rename(stmts: &mut [Stmt], old: &str, new: &str) {
    for s in stmts {
        match &mut s.what {
            What::Command { args, .. } => {
                for a in args {
                    if matches!(a, Value::Name(n) if n == old) {
                        *a = Value::Name(new.into());
                    }
                }
            }
            What::Continues { name } if name == old => *name = new.into(),
            _ => {}
        }
        for b in s.what.blocks_mut() {
            rename(b, old, new);
        }
    }
}

fn rename_leaves(stmts: &mut [Stmt], old: &str, new: &str) {
    for s in stmts {
        match &mut s.what {
            What::Leave { name } if name == old => *name = new.into(),
            // A section of the same name inside has its own.
            What::Section { name, .. } if name == old => continue,
            _ => {}
        }
        for b in s.what.blocks_mut() {
            rename_leaves(b, old, new);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "script 1 {
    Say(4)
    if result == 1 {
        call other
    } else {
        MoveCharacter(player, walk)
    }
    switch temp0 {
        case 0 {
            end
        }
    }
    end
}

sub other {
    return
}

moves walk {
    WalkUp8F
    FaceDown
}
";

    fn nodes(text: &str) -> Vec<Node> {
        let names = Names::default();
        let (tree, lines) = scripttext::parse(text, &names).unwrap();
        let look = |meaning: &str, n: u32, bank: Option<u32>| {
            (meaning == "message").then(|| format!("{n} of {bank:?}"))
        };
        view(&tree, &lines, &names, &look)
    }

    fn after(e: Edit) -> String {
        let names = Names::default();
        let done = edit(TEXT, &names, &e).unwrap();
        // What an edit gives reads again as it is.
        let (tree, _) = scripttext::parse(&done.text, &names).unwrap();
        assert_eq!(scripttext::print(&tree, &names).text, done.text);
        done.text
    }

    #[test]
    fn blocks_show_the_text() {
        let all = nodes(TEXT);
        let body = &all[0].blocks[0].nodes;
        assert_eq!(body[0].lines, [2, 2]);
        assert_eq!(body[0].fields[1].shown.as_deref(), Some("4 of Some(1024)"));
        assert!(body[0].fields[0].usual);
        assert_eq!(body[1].lines, [3, 7]);
        assert_eq!(body[1].head, "result == 1");
        assert_eq!(body[1].blocks[1].nodes[0].path, [0, 1, 1, 0]);
        assert_eq!(body[1].blocks[1].nodes[0].fields[0].text, "player");
        assert_eq!(body[2].blocks[0].head, "0");
        assert_eq!(all[2].blocks[0].nodes[0].fields[0].text, "WalkUp8F");
    }

    #[test]
    fn edits_change_the_text() {
        let s = |t: &str| t.to_string();
        let t = after(Edit::Field {
            path: vec![0, 0],
            field: 1,
            text: s("temp3"),
        });
        assert!(t.contains("    Say(temp3)\n"));
        let t = after(Edit::Head {
            path: vec![1],
            text: s("help"),
        });
        assert!(t.contains("call help\n") && t.contains("sub help {"));
        let t = after(Edit::Head {
            path: vec![0, 1],
            text: s("flag 3 and temp0 > 2"),
        });
        assert!(t.contains("if flag 3 and temp0 > 2 {"));
        let t = after(Edit::Move {
            from: vec![0, 0],
            to: vec![0, 1, 1, 1],
        });
        assert!(t.contains("walk)\n        Say(4)\n    }"), "{t}");
        let t = after(Edit::Insert {
            path: vec![0, 1, 0, 0],
            text: s("if result == 2 {\n}"),
        });
        assert!(t.contains("{\n        if result == 2 {\n        }\n        call other"));
        let t = after(Edit::Insert {
            path: vec![2, 1],
            text: s("Wait16F 2"),
        });
        assert!(t.contains("WalkUp8F\n    Wait16F 2\n    FaceDown"));
        let t = after(Edit::AddBlock {
            path: vec![0, 2],
            kind: s("case"),
        });
        assert!(t.contains("case 1 {\n        }"));
        let t = after(Edit::RemoveBlock {
            path: vec![0, 1, 1],
        });
        assert!(!t.contains("else"));
        let t = after(Edit::Remove {
            paths: vec![vec![0, 0], vec![0, 2]],
        });
        assert!(!t.contains("Say") && !t.contains("switch") && t.contains("if result"));
    }

    #[test]
    fn wrong_edits_say_why() {
        let names = Names::default();
        let why = |e: Edit| edit(TEXT, &names, &e).unwrap_err().message;
        assert!(why(Edit::Move {
            from: vec![0, 1],
            to: vec![0, 1, 0, 0],
        })
        .contains("itself"));
        assert!(why(Edit::Move {
            from: vec![2, 0],
            to: vec![0, 0],
        })
        .contains("belong"));
        assert!(why(Edit::RemoveBlock {
            path: vec![0, 2, 0],
        })
        .contains("at least one case"));
        assert!(why(Edit::Head {
            path: vec![1],
            text: "if".into(),
        })
        .contains("name"));
    }
}
