//! Every field script of the user's ROM through core/src/fieldscript.rs. Set
//! `KENON_ROM` to run them; without it they pass without doing anything.

use kenon_core::bridge::{Bridge, Member};
use kenon_core::fieldscript::{self, Arg, Item, Script, ARCHIVE};
use kenon_core::rom::Rom;
use kenon_core::scripttext::{self, Names};
use kenon_core::scripttree;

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
