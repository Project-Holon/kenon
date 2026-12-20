//! The numbers a variable can hold at each statement of a script, followed
//! through every branch. The block view uses it to show the messages of
//! `Say(temp0)`, and to say what the number a result is compared with stands
//! for: an answer, a weekday, a line of a menu. A variable that
//! anything else may have changed has no numbers here.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::fieldscript::{Kind, OP_MOD_COMMAND};
use crate::scripthelp;
use crate::scripttext::{is_variable, Names};
use crate::scripttree::{Part, Side, Stmt, Test, Tree, Value, What};

const OP_CALL: u16 = 4;
const OP_RETURN: u16 = 5;
const OP_SET: u16 = 40;
const OP_COPY: u16 = 41;
const OP_VALUE: u16 = 42;
/// `OpenMenu` and the two others: the fifth argument takes the result.
const OP_MENUS: [u16; 3] = [173, 174, 178];
const MENU_RESULT: usize = 4;
const OP_MENU_ITEM: u16 = 175;
/// The place of the state for the variable of the menu that is being made.
const MENU: u16 = 0;

/// What a variable holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Held {
    Numbers(BTreeSet<u32>),
    /// What a command gave, with the job of `SubwayTool`.
    Result {
        op: u16,
        job: u32,
    },
    /// The line of a menu: the message of each number it can give.
    Menu(BTreeMap<u32, u32>),
}

/// What is known at a place; `None` when no path gets there.
type State = Option<BTreeMap<u16, Held>>;

#[derive(Debug, Default)]
pub struct Facts {
    /// The numbers an argument that is a variable can have: the statement,
    /// the argument.
    pub values: HashMap<(Vec<usize>, usize), Vec<u32>>,
    /// What the variable of a comparison holds, when it is no number the
    /// script set: the statement, the place in its test. A switch has one.
    pub answers: HashMap<(Vec<usize>, usize), Held>,
}

struct Flow<'a> {
    tree: &'a Tree,
    names: &'a Names,
    facts: Facts,
    /// Where `leave` goes, by section.
    sections: Vec<(String, State)>,
    /// What `break` and `continue` carry out of the loops around.
    breaks: Vec<State>,
    continues: Vec<State>,
    /// What holds where a sub starts, from everywhere that calls it.
    entries: HashMap<String, State>,
    /// What holds at the `return` of the part that is read now.
    returned: State,
    /// What a sub leaves behind, whatever held before. None while it is read.
    left: HashMap<String, State>,
}

pub fn facts(tree: &Tree, names: &Names) -> Facts {
    let mut flow = Flow {
        tree,
        names,
        facts: Facts::default(),
        sections: Vec::new(),
        breaks: Vec::new(),
        continues: Vec::new(),
        entries: HashMap::new(),
        returned: None,
        left: HashMap::new(),
    };
    let mut used = BTreeSet::new();
    for part in &tree.parts {
        if let Part::Code { body, .. } = part {
            names_in(body, &mut used);
        }
    }
    // Anything can hold where the game starts a script.
    for part in &tree.parts {
        if let Part::Code { name, numbers, .. } = part {
            if !numbers.is_empty() || !used.contains(name.as_str()) {
                flow.entries.insert(name.clone(), Some(BTreeMap::new()));
            }
        }
    }
    // A sub is read again when one more caller brings something else. Each
    // round knows less than the one before, so there is an end.
    loop {
        let before = flow.entries.clone();
        for (i, part) in tree.parts.iter().enumerate() {
            if let Part::Code { name, body, .. } = part {
                let state = flow.entries.get(name).cloned().flatten();
                if state.is_some() {
                    flow.list(&[i], body, state);
                }
            }
        }
        if flow.entries == before {
            return flow.facts;
        }
    }
}

/// The parts that statements name.
fn names_in<'a>(body: &'a [Stmt], out: &mut BTreeSet<&'a str>) {
    for s in body {
        match &s.what {
            What::Command { args, .. } => out.extend(args.iter().filter_map(|a| match a {
                Value::Name(name) => Some(name.as_str()),
                Value::Num(_) => None,
            })),
            What::Continues { name } => {
                out.insert(name);
            }
            _ => {}
        }
        for b in s.what.blocks() {
            names_in(b, out);
        }
    }
}

/// What holds on both ways.
fn join(a: State, b: State) -> State {
    let (a, b) = match (a, b) {
        (Some(a), Some(b)) => (a, b),
        (a, b) => return a.or(b),
    };
    let mut out = BTreeMap::new();
    for (var, held) in a {
        match (held, b.get(&var)) {
            (Held::Numbers(mut x), Some(Held::Numbers(y))) => {
                x.extend(y);
                out.insert(var, Held::Numbers(x));
            }
            (Held::Menu(mut x), Some(Held::Menu(y))) => {
                x.extend(y);
                out.insert(var, Held::Menu(x));
            }
            (held, Some(same)) if held == *same => {
                out.insert(var, held);
            }
            _ => {}
        }
    }
    Some(out)
}

/// Variables that a script keeps for itself while it runs a shared one.
fn is_temporary(var: u16) -> bool {
    (0x8020..=0x805F).contains(&var)
}

impl Flow<'_> {
    fn list(&mut self, path: &[usize], body: &[Stmt], mut state: State) -> State {
        for (i, s) in body.iter().enumerate() {
            let at: Vec<_> = path.iter().copied().chain([i]).collect();
            state = self.stmt(&at, &s.what, state);
        }
        state
    }

    fn block(&mut self, path: &[usize], i: usize, body: &[Stmt], state: State) -> State {
        let at: Vec<_> = path.iter().copied().chain([i]).collect();
        self.list(&at, body, state)
    }

    fn stmt(&mut self, path: &[usize], what: &What, state: State) -> State {
        match what {
            What::Command { op, args } => self.command(path, *op, args, state),
            What::Run { args, .. } => {
                // The first argument of the statement is the script's number.
                self.uses(
                    path,
                    args.iter().enumerate().map(|(i, a)| (i + 1, a)),
                    &state,
                );
                let mut state = state?;
                state.retain(|&v, _| is_temporary(v));
                Some(state)
            }
            What::If { test, then, els } => {
                self.test(path, test, &state);
                let yes = self.block(path, 0, then, state.clone());
                let no = match els {
                    Some(els) => self.block(path, 1, els, state),
                    None => state,
                };
                join(yes, no)
            }
            What::While { test, body } => {
                // Until another round adds nothing: the numbers are those
                // the script writes, so there is an end.
                let mut top = state;
                loop {
                    self.breaks.push(None);
                    self.continues.push(None);
                    let end = self.block(path, 0, body, top.clone());
                    let out = self.breaks.pop().flatten();
                    let again = join(end, self.continues.pop().flatten());
                    let next = join(top.clone(), again);
                    if next == top {
                        self.test(path, test, &top);
                        return join(top, out);
                    }
                    top = next;
                }
            }
            What::Switch {
                cases,
                default,
                var,
            } => {
                self.compared(path, 0, *var, &state);
                let mut out = None;
                for (i, case) in cases.iter().enumerate() {
                    let end = self.block(path, i, &case.body, state.clone());
                    out = join(out, end);
                }
                let rest = match default {
                    Some(body) => self.block(path, cases.len(), body, state),
                    None => state,
                };
                join(out, rest)
            }
            What::Section { name, body } => {
                self.sections.push((name.clone(), None));
                let end = self.block(path, 0, body, state);
                let left = self.sections.pop().and_then(|(_, s)| s);
                join(end, left)
            }
            What::Leave { name } => {
                let section = self.sections.iter_mut().rev().find(|(n, _)| n == name);
                if let Some((_, out)) = section {
                    *out = join(out.take(), state);
                }
                None
            }
            What::Break => {
                if let Some(out) = self.breaks.last_mut() {
                    *out = join(out.take(), state);
                }
                None
            }
            What::Continue => {
                if let Some(out) = self.continues.last_mut() {
                    *out = join(out.take(), state);
                }
                None
            }
            What::Continues { name } => {
                self.enter(name, &state);
                // What the other part does before its `return` is not followed.
                if state.is_some() {
                    self.returned = Some(BTreeMap::new());
                }
                None
            }
            What::Comment { .. } | What::Blank => state,
        }
    }

    fn command(&mut self, path: &[usize], op: u16, args: &[Value], state: State) -> State {
        self.uses(path, args.iter().enumerate(), &state);
        let mut state = state?;
        let known = |state: &BTreeMap<u16, Held>, n: u32| match state.get(&(n as u16)) {
            _ if !is_variable(n) => Some(Held::Numbers([n].into())),
            held => held.cloned(),
        };
        match (op, args) {
            (OP_SET, &[Value::Num(var), Value::Num(n)]) => {
                state.insert(var as u16, Held::Numbers([n].into()));
            }
            (OP_COPY | OP_VALUE, &[Value::Num(var), Value::Num(n)]) => {
                match known(&state, n) {
                    Some(held) => state.insert(var as u16, held),
                    None => state.remove(&(var as u16)),
                };
            }
            (OP_MENU_ITEM, &[Value::Num(message), _, Value::Num(n)]) => {
                let menu = match state.get(&MENU) {
                    Some(Held::Numbers(all)) => all.first().copied(),
                    _ => None,
                };
                if let Some(Held::Menu(items)) = menu.and_then(|v| state.get_mut(&(v as u16))) {
                    if !is_variable(message) && !is_variable(n) {
                        items.insert(n, message);
                    }
                }
            }
            (OP_CALL, [Value::Name(name)]) => {
                self.enter(name, &Some(state.clone()));
                let mut seen = BTreeSet::new();
                self.forget(name, &mut state, &mut seen);
                state.extend(self.left_by(name));
            }
            _ => {
                for a in args {
                    if let Value::Name(name) = a {
                        self.enter(name, &Some(BTreeMap::new()));
                    }
                }
                match self.names.help_for(op, args) {
                    Some(help) if help.help.starts_with("Ends the script") => return None,
                    Some(help) => {
                        for (a, known) in args.iter().zip(&help.args) {
                            let writes = known.kind == Kind::Var || op == OP_MOD_COMMAND;
                            if let (Value::Num(n), true) = (a, writes) {
                                state.remove(&(*n as u16));
                            }
                        }
                    }
                    None => state.clear(),
                }
                self.given(op, args, &mut state);
                if op == OP_RETURN {
                    self.returned = join(self.returned.take(), Some(state));
                    return None;
                }
                // The two ends.
                if matches!(op, 2 | 29) {
                    return None;
                }
            }
        }
        Some(state)
    }

    /// Notes what holds where a part is called from.
    fn enter(&mut self, name: &str, state: &State) {
        let known = self.entries.entry(name.to_string()).or_default();
        *known = join(known.take(), state.clone());
    }

    /// What holds after a sub, whatever held before it.
    fn left_by(&mut self, name: &str) -> BTreeMap<u16, Held> {
        if let Some(known) = self.left.get(name) {
            return known.clone().unwrap_or_default();
        }
        self.left.insert(name.to_string(), None);
        let tree = self.tree;
        let body = tree.parts.iter().find_map(|p| match p {
            Part::Code { name: n, body, .. } if n == name => Some(body),
            _ => None,
        });
        // Read apart from the rest: this round has nothing to note.
        let mut apart = Flow {
            tree,
            names: self.names,
            facts: Facts::default(),
            sections: Vec::new(),
            breaks: Vec::new(),
            continues: Vec::new(),
            entries: HashMap::new(),
            returned: None,
            left: std::mem::take(&mut self.left),
        };
        if let Some(body) = body {
            apart.list(&[], body, Some(BTreeMap::new()));
        }
        self.left = apart.left;
        self.left.insert(name.to_string(), apart.returned.clone());
        apart.returned.unwrap_or_default()
    }

    /// Notes what a command gives, when that stands for something.
    fn given(&self, op: u16, args: &[Value], state: &mut BTreeMap<u16, Held>) {
        let var = |i: usize| match args.get(i) {
            Some(Value::Num(n)) if is_variable(*n) => Some(*n as u16),
            _ => None,
        };
        if OP_MENUS.contains(&op) {
            if let Some(var) = var(MENU_RESULT) {
                state.insert(var, Held::Menu(BTreeMap::new()));
                state.insert(MENU, Held::Numbers([var.into()].into()));
            }
            return;
        }
        let job = match args.first() {
            Some(Value::Num(n)) if op == scripthelp::OP_SUBWAY => *n,
            _ => 0,
        };
        let result = self.names.help(op).and_then(scripthelp::Help::result);
        if let Some(var) = result.and_then(var) {
            if self.names.gives(op, job).is_some() {
                state.insert(var, Held::Result { op, job });
            }
        }
    }

    /// Drops what a sub can change, and the subs it calls.
    fn forget(&self, name: &str, state: &mut BTreeMap<u16, Held>, seen: &mut BTreeSet<String>) {
        if !seen.insert(name.to_string()) {
            return;
        }
        let body = self.tree.parts.iter().find_map(|p| match p {
            Part::Code { name: n, body, .. } if n == name => Some(body),
            _ => None,
        });
        match body {
            Some(body) => self.forget_in(body, state, seen),
            None => state.clear(),
        }
    }

    fn forget_in(
        &self,
        body: &[Stmt],
        state: &mut BTreeMap<u16, Held>,
        seen: &mut BTreeSet<String>,
    ) {
        for s in body {
            match &s.what {
                What::Command { op, args } => match (*op, args.as_slice()) {
                    (OP_CALL, [Value::Name(name)]) => self.forget(name, state, seen),
                    _ => match self.names.help_for(*op, args) {
                        Some(help) => {
                            for (a, known) in args.iter().zip(&help.args) {
                                let writes = known.kind == Kind::Var || *op == OP_MOD_COMMAND;
                                if let (Value::Num(n), true) = (a, writes) {
                                    state.remove(&(*n as u16));
                                }
                            }
                        }
                        None => state.clear(),
                    },
                },
                What::Run { .. } => state.retain(|&v, _| is_temporary(v)),
                What::Continues { name } => self.forget(name, state, seen),
                _ => {}
            }
            for b in s.what.blocks() {
                self.forget_in(b, state, seen);
            }
        }
    }

    /// Notes what the variables among the arguments hold here.
    fn uses<'v>(
        &mut self,
        path: &[usize],
        args: impl Iterator<Item = (usize, &'v Value)>,
        state: &State,
    ) {
        let Some(state) = state else { return };
        for (i, a) in args {
            let Value::Num(n) = a else { continue };
            let key = (path.to_vec(), i);
            match state.get(&(*n as u16)).filter(|_| is_variable(*n)) {
                Some(Held::Numbers(all)) => {
                    let all = all.iter().copied().collect();
                    self.facts.values.insert(key, all);
                }
                // A later round of a loop can take it back.
                _ => {
                    self.facts.values.remove(&key);
                }
            }
        }
    }

    fn test(&mut self, path: &[usize], test: &Test, state: &State) {
        fn each(test: &Test, at: &mut usize, use_it: &mut impl FnMut(usize, Side)) {
            match test {
                Test::And { left, right } | Test::Or { left, right } => {
                    each(left, at, use_it);
                    each(right, at, use_it);
                }
                Test::Compare { left, .. } => {
                    use_it(*at, *left);
                    *at += 1;
                }
                Test::Flag { .. } => *at += 1,
            }
        }
        each(test, &mut 0, &mut |i, side| {
            let Side::Var(var) = side else { return };
            self.compared(path, i, var, state);
        });
    }

    fn compared(&mut self, path: &[usize], i: usize, var: u16, state: &State) {
        let Some(state) = state else { return };
        let key = (path.to_vec(), i);
        match state.get(&var) {
            Some(held @ (Held::Result { .. } | Held::Menu(_))) => {
                self.facts.answers.insert(key, held.clone());
            }
            // A later round of a loop can take it back.
            _ => {
                self.facts.answers.remove(&key);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scripttext::{parse, Names};

    fn of(body: &str) -> Facts {
        let text = format!("script 1 {{\n{body}\nend\n}}\nsub change {{\ntemp0 = 9\nreturn\n}}\n");
        let (tree, _) = parse(&text, &Names::default()).unwrap();
        facts(&tree, &Names::default())
    }

    /// The numbers of the message of the statement at a path.
    fn said(body: &str, path: &[usize]) -> Option<Vec<u32>> {
        of(body).values.remove(&(path.to_vec(), 1))
    }

    #[test]
    fn branches_join() {
        let two = "temp0 = 0\nif flag 3 {\ntemp0 = 3\n} else {\ntemp0 = 6\n}\nSay(temp0)";
        assert_eq!(said(two, &[0, 2]), Some(vec![3, 6]));
        let one = "temp0 = 1\nif flag 3 {\ntemp0 = 3\n}\nSay(temp0)";
        assert_eq!(said(one, &[0, 2]), Some(vec![1, 3]));
        let left = "temp0 = 1\nif flag 3 {\ntemp0 = 3\nend\n}\nSay(temp0)";
        assert_eq!(said(left, &[0, 2]), Some(vec![1]));
    }

    #[test]
    fn changes_elsewhere_are_not_known() {
        let called = said("temp0 = 1\ncall change\nSay(temp0)", &[0, 2]);
        assert_eq!(called, Some(vec![9]));
        assert_eq!(
            said("temp1 = 1\ncall change\nSay(temp1)", &[0, 2]),
            Some(vec![1])
        );
        assert_eq!(
            said("temp0 = 1\ntemp0 = GetSeason()\nSay(temp0)", &[0, 2]),
            None
        );
        assert_eq!(
            said("temp0 = 1\nRunScript(2001)\nSay(temp0)", &[0, 2]),
            Some(vec![1])
        );
        assert_eq!(
            said("result = 1\nRunScript(2001)\nSay(result)", &[0, 2]),
            None
        );
    }

    #[test]
    fn loops_go_round() {
        let body = "temp0 = 1\nwhile flag 3 {\nSay(temp0)\ntemp0 = 2\n}\nSay(temp0)";
        assert_eq!(said(body, &[0, 1, 0, 0]), Some(vec![1, 2]));
        assert_eq!(said(body, &[0, 2]), Some(vec![1, 2]));
        let body = "temp0 = 1\nwhile flag 3 {\nSay(temp0)\ntemp0 += 1\n}";
        assert_eq!(said(body, &[0, 1, 0, 0]), None);
        let body = "section a {\ntemp0 = 1\nif flag 3 {\nleave a\n}\ntemp0 = 2\n}\nSay(temp0)";
        assert_eq!(said(body, &[0, 1]), Some(vec![1, 2]));
    }

    /// The message of the sub, with what two scripts give it.
    #[test]
    fn subs_know_their_callers() {
        let text = "script 1 {\ntemp0 = 1\ncall tell\nend\n}\nscript 2 {\ntemp0 = 2\ncall tell\nend\n}\nsub tell {\nSay(temp0)\nreturn\n}\n";
        let of = |text: &str| {
            facts(
                &parse(text, &Names::default()).unwrap().0,
                &Names::default(),
            )
        };
        let key = (vec![2, 0], 1);
        assert_eq!(of(text).values.get(&key), Some(&vec![1, 2]));
        // A third one that says nothing about it.
        let more = format!("{text}script 3 {{\ncall tell\nend\n}}\n");
        assert_eq!(of(&more).values.get(&key), None);
        let asks = "script 1 {\ncall ask\nif result == 0 {\n}\nend\n}\nsub ask {\nresult = AskYesNo()\nreturn\n}\n";
        let yes = Held::Result { op: 71, job: 0 };
        assert_eq!(of(asks).answers.get(&(vec![0, 1], 0)), Some(&yes));
    }

    #[test]
    fn answers_are_found() {
        let facts = of(
            "result = AskYesNo()\nif flag 1 and result == 0 {\n}\nresult = 1\nif result == 1 {\n}",
        );
        let yes = Held::Result { op: 71, job: 0 };
        assert_eq!(facts.answers, HashMap::from([((vec![0, 1], 1), yes)]));
        let facts = of("temp0 = OpenMenuRight(31, 1, 0, yes)\nAddMenuItem(7, 0)\nAddMenuItem(9, 2)\nShowMenu()\nswitch temp0 {\ncase 0 {\n}\n}");
        let menu = Held::Menu([(0, 7), (2, 9)].into());
        assert_eq!(facts.answers, HashMap::from([((vec![0, 4], 0), menu)]));
    }
}
