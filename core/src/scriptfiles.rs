//! The field script files of a game or mod for the script editor: the list
//! of them, opening one as text, checking text, and saving it.
//!
//! The mod keeps a script's text beside the script (`a/0/5/7/72` and
//! `a/0/5/7/72.script.txt`), as the script has no place for comments and
//! names. The kept text has numbers where the editor shows item, Pokémon and
//! move names, so a new name in the mod does not change a script.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use serde::Serialize;

use crate::bridge::{Bridge, Error, Member};
use crate::fieldscript::{self, ARCHIVE};
use crate::project::SCRIPT_TEXT;
use crate::scriptcode;
use crate::scripthelp::{self, ArgHelp, Help};
use crate::scriptnames::{self, names};
use crate::scripts::{self, ScriptUse};
use crate::scripttext::{self, Names};
use crate::scripttree::{self, Part, Stmt, Tree, Value, What, OWN_TEXT};
use crate::scriptview::{self, Edit, Edited, Node};
use crate::{catalog, tables, world};

/// A message number that stands for none.
const NO_MESSAGE: u32 = 65535;

/// The archive of the story text.
const STORY_TEXT: u16 = 3;

/// A script file in the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScriptFile {
    pub file: u16,
    /// The text bank its messages come from.
    pub bank: u16,
    /// The zones whose own file it is.
    pub zones: Vec<usize>,
    /// The first and last ids of a file that every zone can run.
    pub shared: Vec<(u16, u16)>,
    /// What a file that every zone can run is for.
    pub name: Option<String>,
    /// The mod changes it.
    pub changed: bool,
}

/// An opened script file.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Opened {
    #[serde(flatten)]
    pub about: ScriptFile,
    pub text: String,
    /// The mod's script is not what its kept text gives: something else
    /// changed it, and the comments and names are lost.
    pub foreign: bool,
    /// The messages of the bank.
    pub messages: Vec<String>,
    /// Who runs the scripts of the file.
    pub uses: Vec<ScriptUse>,
    /// What a script does, by its number in the file, when every zone can run
    /// the file.
    pub titles: BTreeMap<u16, String>,
}

/// What the text of the editor gives.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Checked {
    pub parts: Vec<Node>,
    pub error: Option<scripttext::Error>,
    /// The size of the script file, in bytes.
    pub size: usize,
}

/// What the editor knows of the commands, for completion and the pickers.
#[derive(Debug, Clone, Serialize)]
pub struct Catalogue {
    pub commands: Vec<Help>,
    pub shared: Vec<Help>,
    pub steps: &'static [String],
}

pub fn catalogue() -> Catalogue {
    Catalogue {
        commands: scripthelp::all().cloned().collect(),
        shared: scripthelp::all_shared().cloned().collect(),
        steps: scripthelp::steps(),
    }
}

fn member(file: u16) -> Member {
    Member {
        arc: ARCHIVE,
        index: file.into(),
    }
}

/// Every script file, the zones' own first.
pub fn list(bridge: &Bridge) -> Result<Vec<ScriptFile>, Error> {
    let mut files: BTreeMap<u16, ScriptFile> = BTreeMap::new();
    let changed = |file: u16| {
        let project = bridge.project();
        project.is_some_and(|p| p.member(ARCHIVE, file.into()).is_some())
    };
    for zone in world::zones(bridge)?.iter().filter(|z| !z.unused) {
        let (file, bank) = scripts::zone_script_file(bridge, zone.id)?;
        let about = files.entry(file).or_insert_with(|| ScriptFile {
            file,
            bank,
            zones: Vec::new(),
            shared: Vec::new(),
            name: None,
            changed: changed(file),
        });
        about.zones.push(zone.id);
    }
    let mut out: Vec<_> = files.into_values().collect();
    for (file, bank, first, last) in scripts::shared_files(bridge).into_iter().rev() {
        if let Some(known) = out.iter_mut().find(|f| f.file == file) {
            known.shared.push((first, last));
            continue;
        }
        out.push(ScriptFile {
            file,
            bank,
            zones: Vec::new(),
            shared: vec![(first, last)],
            name: scriptnames::file_title(first),
            changed: changed(file),
        });
    }
    out.retain(|f| {
        let bytes = bridge.member(member(f.file));
        bytes.is_ok_and(|b| fieldscript::is_script(&b))
    });
    Ok(out)
}

fn about(bridge: &Bridge, file: u16) -> Result<ScriptFile, Error> {
    let all = bridge.cached("script-files", || list(bridge))?;
    let found = all.iter().find(|f| f.file == file);
    found
        .cloned()
        .ok_or_else(|| Error::Missing(format!("script file {file}")))
}

/// The text the mod keeps for a file, when it still gives the mod's script.
fn kept(bridge: &Bridge, file: u16, bytes: &[u8]) -> Option<scripttree::Tree> {
    let text = bridge
        .project()?
        .side_text(ARCHIVE, file.into(), SCRIPT_TEXT)?;
    let (tree, _) = scripttext::parse(&text, &Names::default()).ok()?;
    (scripttree::write(&tree).ok()? == bytes).then_some(tree)
}

/// Opens a script file as text.
pub fn open(bridge: &Bridge, file: u16) -> Result<Opened, Error> {
    let about = about(bridge, file)?;
    let bytes = bridge.member(member(file))?;
    let kept = kept(bridge, file, &bytes);
    let own_text = bridge
        .project()
        .is_some_and(|p| p.side_text(ARCHIVE, file.into(), SCRIPT_TEXT).is_some());
    let foreign = about.changed && own_text && kept.is_none();
    let tree = match kept {
        Some(tree) => tree,
        None => scripttree::read(&bytes).map_err(Error::Format)?,
    };
    let names = names(bridge, file)?;
    let mut tree = tree;
    names.own.fold(&mut tree);
    let uses = scripts::script_uses(bridge)?;
    let mut titles = BTreeMap::new();
    for (first, last) in &about.shared {
        let named = scriptnames::script_titles(bridge)?;
        let named = named.range(first..=last);
        for (id, name) in named {
            titles.entry(id - first + 1).or_insert_with(|| name.clone());
        }
    }
    Ok(Opened {
        titles,
        text: scripttext::print(&tree, &names).text,
        foreign,
        messages: catalog::text_bank(bridge, STORY_TEXT, about.bank.into()).unwrap_or_default(),
        uses: uses
            .iter()
            .chain(scriptnames::arrivals(bridge)?.iter())
            .filter(|u| u.file == file)
            .cloned()
            .collect(),
        about,
    })
}

/// Reads text for both views: the blocks, or the first problem.
pub fn check(bridge: &Bridge, file: u16, text: &str) -> Result<Checked, Error> {
    let names = names(bridge, file)?;
    let bank = about(bridge, file)?.bank;
    let fail = |error| Checked {
        parts: Vec::new(),
        error: Some(error),
        size: 0,
    };
    let (tree, lines) = match scripttext::parse(text, &names) {
        Ok(x) => x,
        Err(e) => return Ok(fail(e)),
    };
    let size = match scripttree::write(&names.own.unfold(&tree)) {
        Ok(b) => b.len(),
        Err(message) => return Ok(fail(scripttext::Error { line: 1, message })),
    };
    let zones = world::zones(bridge)?;
    let trainers = tables::entries(bridge, "trainers")?;
    let own = about(bridge, file).ok();
    let known = RefCell::new(BTreeMap::new());
    let answers = |var: u32| {
        let mut known = known.borrow_mut();
        let all = known.entry(var);
        all.or_insert_with(|| scriptnames::variable_answers(file, var).map(Rc::new))
            .clone()
    };
    let look = |meaning: &str, n: u32, text_bank: Option<u32>| -> Option<String> {
        let i = n as usize;
        match meaning {
            "message" => {
                let given = text_bank.filter(|b| *b != scripthelp::ZONE_TEXT);
                let bank = given.unwrap_or(bank.into());
                let all = bridge.cached(&format!("script-bank/{bank}"), || {
                    catalog::text_bank(bridge, STORY_TEXT, bank as usize)
                });
                all.ok()?.get(i).cloned()
            }
            "trainer" if n > 0 => trainers
                .iter()
                .find(|t| t.index == i)
                .map(|t| t.name.clone()),
            // Here the second number is the variable's value.
            "variable" => answers(n)?.get(&text_bank?).cloned(),
            "zone" => zones.get(i).map(|z| z.name.clone()),
            "script" => scripthelp::shared(n as u16).map(|h| h.help.clone()),
            // A shared script, or one of the map that the warp goes to. Without
            // a warp the same map opens again.
            "arrival" => match scriptnames::script_titles(bridge).ok()?.get(&(n as u16)) {
                Some(title) => Some(title.clone()),
                None => {
                    let own = || own.as_ref()?.zones.first().copied();
                    let zone = zones.get(text_bank.map(|z| z as usize).or_else(own)?)?;
                    Some(format!("Script {n} of {}", zone.name))
                }
            },
            _ => None,
        }
    };
    let parts = scriptview::view(file, &tree, &lines, &names, &look);
    Ok(Checked {
        parts,
        error: None,
        size,
    })
}

/// Does a change of the block view on the text.
pub fn edit(bridge: &Bridge, file: u16, text: &str, edit: &Edit) -> Result<Edited, String> {
    let names = names(bridge, file).map_err(|e| e.to_string())?;
    scriptview::edit(text, &names, edit).map_err(|e| {
        if e.line == 0 {
            e.message
        } else {
            format!("Line {}: {}", e.line, e.message)
        }
    })
}

/// Saves text as a script file, and keeps the text beside it. `lines` are
/// messages to write too: bank, number, text.
pub fn save(
    bridge: &Bridge,
    file: u16,
    text: &str,
    lines: &[(usize, usize, String)],
) -> Result<(), Error> {
    let wrong = |e: scripttext::Error| Error::Refused(format!("Line {}: {}", e.line, e.message));
    let names = names(bridge, file)?;
    let (tree, _) = scripttext::parse(text, &names).map_err(wrong)?;
    // Nothing is written when the script has a problem.
    scripttree::write(&names.own.unfold(&tree)).map_err(Error::Refused)?;
    if !lines.is_empty() {
        catalog::set_text_lines(bridge, STORY_TEXT, lines)?;
    }
    scriptcode::remember(bridge, text, &tree)?;
    save_tree(bridge, file, &tree)
}

pub(crate) fn save_tree(bridge: &Bridge, file: u16, tree: &Tree) -> Result<(), Error> {
    let tree = &scriptcode::commands(bridge).unfold(tree);
    let bytes = scripttree::write(tree).map_err(Error::Refused)?;
    catalog::write_member(bridge, member(file), &bytes)?;
    // The text the script itself gives has nothing to keep.
    let plain = scripttree::read(&bytes).is_ok_and(|read| read == *tree);
    let text = scripttext::print(tree, &Names::default()).text;
    let project = bridge
        .project()
        .ok_or_else(|| Error::Refused("No project is open".into()))?;
    project
        .write_side_text(
            ARCHIVE,
            file.into(),
            SCRIPT_TEXT,
            (!plain).then_some(text.as_str()),
        )
        .map_err(|e| Error::Missing(e.to_string()))?;
    bridge.invalidate();
    scriptcode::refresh(bridge)
}

// A script of its own for one person, sign or trigger.

/// A new script in a zone's own file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NewScript {
    pub file: u16,
    /// The id that an event of the zone names it by.
    pub id: u16,
    /// Messages whose number is only known in the game, in commands that
    /// cannot name a text bank: they come from the zone's bank now.
    pub loose: usize,
    /// The trainer of a copied trainer script. The game finds a trainer who
    /// looks for the player by the script id, so this one only battles when
    /// the player talks to them.
    pub trainer: Option<u16>,
}

/// The file of a zone as a tree, and the number its next script gets.
fn own_file(bridge: &Bridge, zone: usize) -> Result<(u16, u16, Tree, u16), Error> {
    let (file, bank) = scripts::zone_script_file(bridge, zone)?;
    about(bridge, file)?;
    let tree = tree_of(bridge, file)?;
    let last = tree.parts.iter().filter_map(|p| match p {
        Part::Code { numbers, .. } => numbers.iter().max().copied(),
        _ => None,
    });
    let next = last.max().unwrap_or(0) + 1;
    Ok((file, bank, tree, next))
}

pub(crate) fn tree_of(bridge: &Bridge, file: u16) -> Result<Tree, Error> {
    let bytes = bridge.member(member(file))?;
    match kept(bridge, file, &bytes) {
        Some(tree) => Ok(tree),
        None => scripttree::read(&bytes).map_err(Error::Format),
    }
}

fn add_parts(tree: &mut Tree, parts: Vec<Part>) {
    if tree.parts.last().is_some_and(|p| *p != Part::Blank) {
        tree.parts.push(Part::Blank);
    }
    tree.parts.extend(parts);
}

/// Adds a script to a zone's file. `text` is what is inside its braces.
pub fn add_script(bridge: &Bridge, zone: usize, text: &str) -> Result<NewScript, Error> {
    let (file, _, mut tree, id) = own_file(bridge, zone)?;
    let wrong = |e: scripttext::Error| Error::Refused(e.message);
    let text = format!("script {id} {{\n{text}\n}}\n");
    let (piece, _) = scripttext::parse_piece(&text, &*names(bridge, file)?).map_err(wrong)?;
    add_parts(&mut tree, piece.parts);
    save_tree(bridge, file, &tree)?;
    Ok(NewScript {
        file,
        id,
        loose: 0,
        trainer: None,
    })
}

/// Copies the script an event runs into the zone's own file, with the subs
/// and lists it uses and its messages, so that a change to the copy changes
/// nothing else. The event keeps its old id until it is given the new one.
pub fn copy_script(bridge: &Bridge, zone: usize, id: u16) -> Result<NewScript, Error> {
    copy_script_to(bridge, zone, id, zone)
}

/// The same into the file of another zone, `zone`: script `id` as an event of
/// `home` runs it.
pub fn copy_script_to(
    bridge: &Bridge,
    home: usize,
    id: u16,
    zone: usize,
) -> Result<NewScript, Error> {
    let gone = || Error::Missing(format!("script {id}"));
    let (from, from_bank, index) = scripts::locate(bridge, home, id)?.ok_or_else(gone)?;
    let source = tree_of(bridge, from)?;
    let (file, bank, mut tree, new) = own_file(bridge, zone)?;
    let number = index as u16 + 1;
    let first = source
        .parts
        .iter()
        .position(|p| matches!(p, Part::Code { numbers, .. } if numbers.contains(&number)));

    // Every part the script reaches, by name.
    let mut wanted = vec![first.ok_or_else(gone)?];
    let mut seen = 0;
    while let Some(&part) = wanted.get(seen) {
        seen += 1;
        let Part::Code { body, .. } = &source.parts[part] else {
            continue;
        };
        for name in uses(body) {
            let at = source.parts.iter().position(|p| p.name() == Some(&name));
            wanted.extend(at.filter(|at| !wanted.contains(at)));
        }
    }
    let first = wanted[0];
    wanted.sort_unstable();

    let mut taken: Vec<String> = tree
        .parts
        .iter()
        .filter_map(Part::name)
        .map(String::from)
        .collect();
    let mut new_names = BTreeMap::new();
    for &part in &wanted {
        if let Some(name) = source.parts[part].name() {
            // A script without a name of its own is named by its number.
            let wish = match &source.parts[part] {
                Part::Code { numbers, .. } if is_plain(name, numbers) => {
                    if part == first {
                        format!("script_{new}")
                    } else {
                        name.replace("script", "part")
                    }
                }
                _ => name.to_string(),
            };
            let free = (1..)
                .map(|n| match n {
                    1 => wish.clone(),
                    n => format!("{wish}_{n}"),
                })
                .find(|n| !taken.contains(n))
                .unwrap_or_default();
            taken.push(free.clone());
            new_names.insert(name.to_string(), free);
        }
    }

    let trainer = scripts::trainer_of(id);
    let old_lines = catalog::text_bank(bridge, STORY_TEXT, from_bank.into())?;
    let mut mover = Mover {
        names: &new_names,
        trainer,
        from: from_bank,
        next: catalog::text_bank(bridge, STORY_TEXT, bank.into())?.len(),
        moved: BTreeMap::new(),
        loose: 0,
    };
    let mut parts = Vec::new();
    for &at in &wanted {
        let mut part = source.parts[at].clone();
        match &mut part {
            Part::Code {
                name,
                numbers,
                body,
            } => {
                *numbers = if at == first { vec![new] } else { Vec::new() };
                name.clone_from(&new_names[name]);
                mover.stmts(body);
            }
            Part::Moves { name, .. } | Part::Warps { name, .. } => {
                name.clone_from(&new_names[name]);
            }
            _ => {}
        }
        if !parts.is_empty() {
            parts.push(Part::Blank);
        }
        parts.push(part);
    }
    let lines: Vec<_> = mover
        .moved
        .iter()
        .map(|(&old, &new)| {
            let text = old_lines.get(old as usize).cloned().unwrap_or_default();
            (usize::from(bank), new as usize, text)
        })
        .collect();
    let loose = mover.loose;
    add_parts(&mut tree, parts);
    if !lines.is_empty() {
        catalog::set_text_lines(bridge, STORY_TEXT, &lines)?;
    }
    save_tree(bridge, file, &tree)?;
    Ok(NewScript {
        file,
        id: new,
        loose,
        trainer,
    })
}

fn is_plain(name: &str, numbers: &[u16]) -> bool {
    numbers
        .first()
        .is_some_and(|n| *name == format!("script_{n}"))
}

/// The parts that statements name.
fn uses(body: &[Stmt]) -> Vec<String> {
    let mut out = Vec::new();
    for s in body {
        match &s.what {
            What::Command { args, .. } => out.extend(args.iter().filter_map(|a| match a {
                Value::Name(n) => Some(n.clone()),
                Value::Num(_) => None,
            })),
            What::Continues { name } => out.push(name.clone()),
            _ => {}
        }
        for b in s.what.blocks() {
            out.extend(uses(b));
        }
    }
    out
}

/// Makes the statements of a script right for another file.
struct Mover<'a> {
    names: &'a BTreeMap<String, String>,
    trainer: Option<u16>,
    from: u16,
    /// The next free line of the new bank.
    next: usize,
    /// Old line, new line.
    moved: BTreeMap<u32, u32>,
    loose: usize,
}

impl Mover<'_> {
    fn stmts(&mut self, body: &mut [Stmt]) {
        for s in body {
            match &mut s.what {
                What::Command { op, args } => self.command(op, args),
                What::Run { script, args } => {
                    if let Some(help) = scripthelp::shared(*script) {
                        self.messages(&help.args, args, &Value::Name(OWN_TEXT.into()));
                    }
                }
                What::Continues { name } => {
                    if let Some(new) = self.names.get(name) {
                        name.clone_from(new);
                    }
                }
                _ => {}
            }
            for b in s.what.blocks_mut() {
                self.stmts(b);
            }
        }
    }

    fn command(&mut self, op: &mut u16, args: &mut Vec<Value>) {
        for a in args.iter_mut() {
            if let Value::Name(n) = a {
                if let Some(new) = self.names.get(n) {
                    n.clone_from(new);
                }
            }
        }
        let Some(help) = scripthelp::help(*op) else {
            return;
        };
        // The game works this out from the script id.
        if let (Some(trainer), "GetOwnTrainer") = (self.trainer, help.name.as_str()) {
            *op = scripttext::OP_SET_NUMBER;
            *args = vec![args[0].clone(), Value::Num(trainer.into())];
            return;
        }
        self.messages(&help.args, args, &Value::Num(scripthelp::ZONE_TEXT));
    }

    /// Moves the messages of a call that takes them from its own bank.
    fn messages(&mut self, known: &[ArgHelp], args: &mut [Value], own: &Value) {
        let is = |i: usize, meaning: &str| known[i].meaning.as_deref() == Some(meaning);
        let count = known.len().min(args.len());
        let bank = (0..count).find(|&i| is(i, "bank"));
        if bank.is_some_and(|b| args[b] != *own) {
            return;
        }
        let all: Vec<_> = (0..count).filter(|&i| is(i, "message")).collect();
        let open = |a: &Value| !matches!(a, Value::Num(n) if !scripttext::is_variable(*n));
        if let (true, Some(b)) = (all.iter().any(|&i| open(&args[i])), bank) {
            // Only the game knows the number, so the old bank stays.
            args[b] = Value::Num(self.from.into());
            return;
        }
        for i in all {
            match &mut args[i] {
                Value::Num(NO_MESSAGE) => {}
                Value::Num(n) if !scripttext::is_variable(*n) => {
                    let next = &mut self.next;
                    *n = *self.moved.entry(*n).or_insert_with(|| {
                        *next += 1;
                        *next as u32 - 1
                    });
                }
                _ => self.loose += 1,
            }
        }
    }
}
