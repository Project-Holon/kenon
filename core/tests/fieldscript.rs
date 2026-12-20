//! Every field script of the user's ROM through core/src/fieldscript.rs. Set
//! `KENON_ROM` to run them; without it they pass without doing anything.

use kenon_core::bridge::{Bridge, Member};
use kenon_core::fieldscript::{self, Arg, Item, Script, ARCHIVE};
use kenon_core::project::Project;
use kenon_core::rom::Rom;
use kenon_core::scriptfiles;
use kenon_core::scripttext::{self, Names};
use kenon_core::scripttree::{self, Case, Part, Side, Stmt, Test, Tree, Value, What};
use kenon_core::scriptview::{self, Edit, Node};

/// Every script file, by member number.
fn files() -> Option<Vec<(usize, Vec<u8>)>> {
    let path = std::env::var_os("KENON_ROM")?;
    let bridge = Bridge::new(Rom::open(path.as_ref()).unwrap());
    let files: Vec<_> = (0..)
        .map_while(|index| {
            let m = Member {
                arc: ARCHIVE,
                index,
            };
            bridge.member(m).ok().map(|b| (index, b))
        })
        .filter(|(_, b)| fieldscript::is_script(b))
        .collect();
    assert_eq!(files.len(), 471);
    Some(files)
}

#[test]
fn every_script_reads_back() {
    let Some(files) = files() else { return };
    let (mut scripts, mut commands, mut loose) = (0, 0, 0);
    for (i, b) in &files {
        let s = fieldscript::decode(b).unwrap_or_else(|e| panic!("file {i}: {e}"));
        assert!(
            fieldscript::encode(&s).unwrap() == *b,
            "file {i} is not the same"
        );
        scripts += s.entries.len();
        for item in &s.items {
            match item {
                Item::Command { .. } => commands += 1,
                Item::Bytes(run) => loose += run.len(),
                _ => {}
            }
        }
    }
    assert_eq!(scripts, 3206);
    println!("{scripts} scripts, {commands} commands, {loose} bytes no script reaches");
}

/// A run of loose bytes may end in zeros that cannot be told from padding.
fn trim(mut s: Script) -> Script {
    for item in &mut s.items {
        if let Item::Bytes(run) = item {
            while run.last() == Some(&0) {
                run.pop();
            }
        }
    }
    s.items
        .retain(|i| !matches!(i, Item::Bytes(run) if run.is_empty()));
    s
}

/// A distance taken for a plain number reads back too, but points to the
/// wrong place once something moves. So one command is added at the start of
/// the first script, and everything else has to stay what it was.
#[test]
fn every_script_can_grow() {
    let Some(files) = files() else { return };
    // 0 does nothing (2 bytes); 76 is 3 bytes long, so lists have to be aligned again.
    for (op, args) in [(0, vec![]), (76, vec![Arg::Num(0)])] {
        for (i, b) in &files {
            let before = fieldscript::decode(b).unwrap();
            let Some(&first) = before.entries.first() else {
                continue;
            };
            let at = 1 + before
                .items
                .iter()
                .position(|x| matches!(x, Item::Label { id, .. } if *id == first))
                .unwrap();
            let mut grown = before.clone();
            grown.items.insert(
                at,
                Item::Command {
                    op,
                    args: args.clone(),
                },
            );
            let bytes = fieldscript::encode(&grown).unwrap();
            let mut again = fieldscript::decode(&bytes).unwrap_or_else(|e| panic!("file {i}: {e}"));
            again.items.remove(at);
            assert!(trim(again) == trim(before), "file {i} changed");
        }
    }
}

/// Every script as nested statements, and back to the same bytes.
#[test]
fn every_script_nests() {
    let Some(files) = files() else { return };
    let mut wrong = Vec::new();
    let (mut sections, mut empty_else) = (0, 0);
    for (i, b) in &files {
        let tree = match scripttree::read(b) {
            Ok(t) => t,
            Err(e) => {
                wrong.push(format!("file {i}: {e}"));
                continue;
            }
        };
        let json = serde_json::to_string(&tree).unwrap();
        sections += json.matches("\"what\":\"section\"").count();
        empty_else += json.matches("\"else\":[]").count();
        assert!(serde_json::from_str::<scripttree::Tree>(&json).unwrap() == tree);
        match scripttree::write(&tree) {
            Ok(again) if again == *b => {}
            Ok(_) => wrong.push(format!("file {i}: not the same bytes")),
            Err(e) => wrong.push(format!("file {i}: {e}")),
        }
    }
    println!("{sections} sections, {empty_else} empty else parts");
    assert!(
        wrong.is_empty(),
        "{} files:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

/// Every script as text, and back to the same tree and bytes.
#[test]
fn every_script_is_text() {
    let Some(files) = files() else { return };
    let names = Names::default();
    let mut wrong = Vec::new();
    let mut lines = 0;
    let out = std::env::var_os("KENON_SCRIPT_TEXT").map(std::path::PathBuf::from);
    for (i, b) in &files {
        let tree = scripttree::read(b).unwrap();
        let text = scripttext::print(&tree, &names);
        lines += text.text.lines().count();
        if let Some(dir) = &out {
            std::fs::write(dir.join(format!("{i}.txt")), &text.text).unwrap();
        }
        match scripttext::parse(&text.text, &names) {
            Ok((again, places)) => {
                if again != tree {
                    wrong.push(format!("file {i}: another tree"));
                } else if places != text.lines {
                    wrong.push(format!("file {i}: other lines"));
                } else if scripttree::write(&again).as_ref() != Ok(b) {
                    wrong.push(format!("file {i}: other bytes"));
                }
            }
            Err(e) => wrong.push(format!("file {i}, line {}: {}", e.line, e.message)),
        }
    }
    println!("{lines} lines");
    assert!(
        wrong.is_empty(),
        "{} files:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

/// A small generator of numbers, the same ones every time.
struct Dice(u64);

impl Dice {
    fn up_to(&mut self, n: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) as usize % n.max(1)
    }
}

/// How many statement lists there are in a list, itself too.
fn lists(stmts: &mut [Stmt]) -> usize {
    let inner = stmts.iter_mut().flat_map(|s| s.what.blocks_mut());
    1 + inner.map(|b| lists(b)).sum::<usize>()
}

/// Edits the list number `n`. `around`: it is in a loop, and in a section.
fn edit(
    stmts: &mut Vec<Stmt>,
    n: &mut usize,
    in_loop: bool,
    sections: &mut Vec<String>,
    names: &[String],
    dice: &mut Dice,
) {
    if *n > 0 {
        *n -= 1;
        for s in stmts {
            let in_loop = in_loop || matches!(s.what, What::While { .. });
            let section = match &s.what {
                What::Section { name, .. } => Some(name.clone()),
                _ => None,
            };
            let more = section.is_some();
            sections.extend(section);
            for b in s.what.blocks_mut() {
                let size = lists(b);
                if *n < size {
                    return edit(b, n, in_loop, sections, names, dice);
                }
                *n -= size;
            }
            if more {
                sections.pop();
            }
        }
        return;
    }
    let at = dice.up_to(stmts.len() + 1);
    let op = |op, args| What::Command { op, args };
    let test = || Test::Or {
        left: Box::new(Test::Flag {
            flag: 7,
            set: false,
        }),
        right: Box::new(Test::Compare {
            left: Side::Var(0x8010),
            how: 1,
            right: Side::Num(3),
        }),
    };
    let goto = What::Continues {
        name: names[dice.up_to(names.len())].clone(),
    };
    let only = |what: What| vec![Stmt::from(what)];
    let new = match dice.up_to(14) {
        0 => op(0, vec![]),
        1 => op(76, vec![Value::Num(1)]),
        2 => op(2, vec![]),
        3 => op(4, vec![Value::Name(names[dice.up_to(names.len())].clone())]),
        4 => goto,
        5 => What::If {
            test: test(),
            then: only(goto),
            els: None,
        },
        6 => What::If {
            test: test(),
            then: vec![],
            els: Some(only(goto)),
        },
        7 => What::Section {
            name: "empty".into(),
            body: vec![],
        },
        8 if in_loop => What::If {
            test: test(),
            then: only(What::Break),
            els: Some(only(What::Continue)),
        },
        9 if !sections.is_empty() => What::If {
            test: test(),
            then: only(What::Leave {
                name: sections[dice.up_to(sections.len())].clone(),
            }),
            els: None,
        },
        10 if at < stmts.len() => {
            stmts.remove(at);
            return;
        }
        // The rest of the list goes into a block.
        kind => {
            let body: Vec<Stmt> = stmts.drain(at..).collect();
            match kind {
                11 => What::While { test: test(), body },
                12 => What::Section {
                    name: format!("part_{}", sections.len()),
                    body,
                },
                13 => What::Switch {
                    var: 0x8020,
                    cases: vec![
                        Case {
                            values: vec![1, 2],
                            body,
                        },
                        Case {
                            values: vec![3],
                            body: only(op(0, vec![])),
                        },
                    ],
                    default: None,
                },
                _ => What::If {
                    test: test(),
                    then: body,
                    els: Some(only(op(0, vec![]))),
                },
            }
        }
    };
    stmts.insert(at.min(stmts.len()), new.into());
}

/// Scripts the compiler never made: what the editor writes, it reads.
#[test]
fn edited_scripts_read_back() {
    let Some(files) = files() else { return };
    let names = Names::default();
    let mut dice = Dice(20);
    let mut wrong = Vec::new();
    let mut tried = 0;
    for (i, b) in &files {
        let mut tree: Tree = scripttree::read(b).unwrap();
        let parts: Vec<String> = tree
            .parts
            .iter()
            .filter_map(|p| match p {
                Part::Code { name, .. } => Some(name.clone()),
                _ => None,
            })
            .collect();
        if parts.is_empty() {
            continue;
        }
        // Each edit stays, so the scripts get stranger.
        for step in 0..12 {
            let pick = dice.up_to(parts.len());
            let body = tree.parts.iter_mut().filter_map(|p| match p {
                Part::Code { body, .. } => Some(body),
                _ => None,
            });
            let body = body.into_iter().nth(pick).unwrap();
            let mut n = dice.up_to(lists(body));
            edit(body, &mut n, false, &mut Vec::new(), &parts, &mut dice);
            tried += 1;
            let text = scripttext::print(&tree, &names);
            match scripttext::parse(&text.text, &names) {
                Ok((t, lines)) if t == tree && lines == text.lines => {}
                Ok(_) => wrong.push(format!("file {i}, edit {step}: another text")),
                Err(e) => wrong.push(format!("file {i}, edit {step}: {e:?}")),
            }
            let bytes = match scripttree::write(&tree) {
                Ok(b) => b,
                Err(e) => {
                    wrong.push(format!("file {i}, edit {step}: {e}"));
                    break;
                }
            };
            let again = scripttree::read(&bytes).and_then(|t| scripttree::write(&t));
            match again {
                Ok(b) if b == bytes => {}
                Ok(b) => {
                    let at = b.iter().zip(&bytes).position(|(x, y)| x != y);
                    if let Some(dir) = std::env::var_os("KENON_SCRIPT_TEXT") {
                        let dir = std::path::PathBuf::from(dir);
                        std::fs::write(dir.join(format!("bad{i}.txt")), &text.text).unwrap();
                        let read = scripttree::read(&bytes).unwrap();
                        let read = scripttext::print(&read, &names).text;
                        std::fs::write(dir.join(format!("bad{i}.read.txt")), read).unwrap();
                    }
                    wrong.push(format!(
                        "file {i}, edit {step}: other bytes at {at:x?}, {} for {}",
                        b.len(),
                        bytes.len()
                    ));
                }
                Err(e) => wrong.push(format!("file {i}, edit {step}: not read: {e}")),
            }
        }
    }
    println!("{tried} edits, {} wrong", wrong.len());
    wrong.truncate(25);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Every node of a view, with the ones inside.
fn all_nodes<'a>(nodes: &'a [Node], out: &mut Vec<&'a Node>) {
    for n in nodes {
        out.push(n);
        for b in &n.blocks {
            all_nodes(&b.nodes, out);
        }
    }
}

/// With the game's own names, and through the block view: a block given its
/// own values, or taken out and put back from its own text, changes nothing.
#[test]
fn blocks_and_text_agree() {
    let Some(path) = std::env::var_os("KENON_ROM") else {
        return;
    };
    let bridge = Bridge::new(Rom::open(path.as_ref()).unwrap());
    let names = scriptfiles::names(&bridge).unwrap();
    let mut dice = Dice(11);
    let (mut wrong, mut edits, mut blocks) = (Vec::new(), 0, 0);
    let list = scriptfiles::list(&bridge).unwrap();
    for about in &list {
        let file = about.file;
        let opened = scriptfiles::open(&bridge, file).unwrap();
        let text = &opened.text;
        let bytes = bridge
            .member(Member {
                arc: ARCHIVE,
                index: file.into(),
            })
            .unwrap();
        let (tree, _) = scripttext::parse(text, &names).unwrap();
        if scripttree::write(&tree).unwrap() != *bytes {
            wrong.push(format!("file {file}: other bytes with names"));
        }
        let checked = scriptfiles::check(&bridge, about.bank, text).unwrap();
        if let Some(e) = checked.error {
            wrong.push(format!("file {file}, line {}: {}", e.line, e.message));
            continue;
        }
        assert_eq!(checked.size, bytes.len());
        let mut nodes = Vec::new();
        all_nodes(&checked.parts, &mut nodes);
        blocks += nodes.len();
        let lines: Vec<_> = text.lines().collect();
        for _ in 0..8 {
            let Some(n) = nodes.get(dice.up_to(nodes.len().max(1))) else {
                break;
            };
            let mut tries = vec![];
            for (field, f) in n.fields.iter().enumerate() {
                tries.push(Edit::Field {
                    path: n.path.clone(),
                    field,
                    text: f.text.clone(),
                });
            }
            let named = !matches!(n.kind, "unused" | "blank");
            if named && !n.head.is_empty() {
                tries.push(Edit::Head {
                    path: n.path.clone(),
                    text: n.head.clone(),
                });
            }
            for e in &tries {
                edits += 1;
                match scriptview::edit(text, &names, e) {
                    Ok(done) if done.text == *text => {}
                    Ok(_) => wrong.push(format!("file {file}: {e:?} changes the text")),
                    Err(why) => wrong.push(format!("file {file}: {e:?}: {}", why.message)),
                }
            }
            if n.path.len() == 1 {
                continue;
            }
            edits += 1;
            let own = lines[n.lines[0] as usize - 1..n.lines[1] as usize].join("\n");
            // The if of an else if starts inside its line.
            let own = own.trim_start().trim_start_matches("} else ").to_string();
            let remove = Edit::Remove {
                paths: vec![n.path.clone()],
            };
            let insert = Edit::Insert {
                path: n.path.clone(),
                text: own,
            };
            // Taking out a goto or leave can leave a part or section unused.
            let Ok(out) = scriptview::edit(text, &names, &remove) else {
                continue;
            };
            match scriptview::edit(&out.text, &names, &insert) {
                Ok(done) if done.text == *text => {}
                Ok(_) => wrong.push(format!("file {file}: {:?} comes back changed", n.path)),
                // Without the statement the text has another problem.
                Err(e) if e.line > 0 => {}
                Err(e) => wrong.push(format!("file {file}: {:?}: {}", n.path, e.message)),
            }
        }
    }
    println!("{} files, {blocks} blocks, {edits} edits", list.len());
    let listed: std::collections::BTreeSet<usize> = list.iter().map(|f| f.file.into()).collect();
    let all: Vec<usize> = files().unwrap().into_iter().map(|f| f.0).collect();
    assert_eq!(list.len(), listed.len(), "a file is listed twice");
    assert!(
        all.iter().all(|f| listed.contains(f)),
        "a file is not listed"
    );
    let first: Vec<_> = wrong.iter().take(20).cloned().collect();
    assert!(
        wrong.is_empty(),
        "{} wrong:\n{}",
        wrong.len(),
        first.join("\n")
    );
}

/// Saving keeps comments and names, and a script put back as the game has it
/// is no change.
#[test]
fn saved_scripts_open_again() {
    let Some(path) = std::env::var_os("KENON_ROM") else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let project = Project::create(&dir.path().join("mod"), "Mod", None).unwrap();
    let rom = Rom::open(path.as_ref()).unwrap();
    let bridge = Bridge::new(rom).with_project(Some(project.into()));
    let file = scriptfiles::list(&bridge).unwrap()[0].file;
    let before = scriptfiles::open(&bridge, file).unwrap();
    assert!(!before.about.changed);

    let text = before
        .text
        .replacen("{\n", "{\n    // Mine\n    Wait(30)\n", 1);
    scriptfiles::save(&bridge, file, &text, &[]).unwrap();
    let after = scriptfiles::open(&bridge, file).unwrap();
    assert!(after.about.changed && !after.foreign);
    assert_eq!(after.text, text);

    scriptfiles::save(&bridge, file, &before.text, &[]).unwrap();
    let back = scriptfiles::open(&bridge, file).unwrap();
    assert!(!back.about.changed);
    assert_eq!(back.text, before.text);
    assert!(bridge.project().unwrap().changes().is_empty());
}

/// The messages a script shows with a fixed number, as text, in order.
fn said(bridge: &Bridge, about: &scriptfiles::ScriptFile, text: &str, script: u16) -> Vec<String> {
    let checked = scriptfiles::check(bridge, about.bank, text).unwrap();
    assert_eq!(checked.error, None);
    let is = |n: &&Node| {
        n.fields.iter().any(|f| {
            f.label == "numbers" && { f.text.split(", ").any(|t| t == script.to_string()) }
        })
    };
    let mut nodes = Vec::new();
    all_nodes(
        &checked.parts.iter().find(is).unwrap().blocks[0].nodes,
        &mut nodes,
    );
    let fields = nodes.iter().flat_map(|n| &n.fields);
    fields
        .filter(|f| f.meaning == "message")
        .filter_map(|f| f.shown.clone())
        .collect()
}

/// A copy in the zone's own file says the same, and the old script and its
/// messages stay.
#[test]
fn scripts_can_be_copied() {
    let Some(path) = std::env::var_os("KENON_ROM") else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let project = Project::create(&dir.path().join("mod"), "Mod", None).unwrap();
    let rom = Rom::open(path.as_ref()).unwrap();
    let bridge = Bridge::new(rom).with_project(Some(project.into()));
    let mut dice = Dice(5);
    let uses = kenon_core::scripts::script_uses(&bridge).unwrap();
    let zones = kenon_core::world::zones(&bridge).unwrap().len();
    let (mut copies, mut lines, mut loose) = (0, 0, 0);
    for _ in 0..60 {
        let from = &uses[dice.up_to(uses.len())];
        // For the event's own zone, or for another one by a shared id.
        let events = kenon_core::scripts::event_scripts(&bridge, from.zone).unwrap();
        let event = events
            .iter()
            .find(|e| e.kind == from.kind && e.index == from.index);
        let Some(id) = event.and_then(|e| e.script_id) else {
            continue;
        };
        let zone = if id >= 2800 {
            dice.up_to(zones)
        } else {
            from.zone
        };
        let Some((file, _, index)) = kenon_core::scripts::locate(&bridge, zone, id).unwrap() else {
            continue;
        };
        let before = scriptfiles::open(&bridge, file).unwrap();
        let new = scriptfiles::copy_script(&bridge, zone, id).unwrap();
        let after = scriptfiles::open(&bridge, new.file).unwrap();
        if new.file != file {
            assert_eq!(scriptfiles::open(&bridge, file).unwrap().text, before.text);
        }
        let old_text = said(&bridge, &before.about, &before.text, index as u16 + 1);
        let new_text = said(&bridge, &after.about, &after.text, new.id);
        assert_eq!(old_text, new_text, "zone {zone}, script {id}");
        assert!(after.about.changed && !after.foreign);
        let found = kenon_core::scripts::locate(&bridge, zone, new.id)
            .unwrap()
            .unwrap();
        assert_eq!((found.0, found.2), (new.file, new.id as usize - 1));
        copies += 1;
        lines += new_text.len();
        loose += new.loose;
    }
    println!("{copies} copies, {lines} messages, {loose} loose");
    let zone = 0;
    let new = scriptfiles::add_script(&bridge, zone, "Say(0)\nend").unwrap();
    let text = scriptfiles::open(&bridge, new.file).unwrap().text;
    assert!(
        text.ends_with(&format!("script {} {{\n    Say(0)\n    end\n}}\n", new.id)),
        "{text}"
    );
}
