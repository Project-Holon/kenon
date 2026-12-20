//! The field script files of a game or mod for the script editor: the list
//! of them, opening one as text, checking text, and saving it.
//!
//! The mod keeps a script's text beside the script (`a/0/5/7/72` and
//! `a/0/5/7/72.script.txt`), as the script has no place for comments and
//! names. The kept text has numbers where the editor shows item, Pokémon and
//! move names, so a new name in the mod does not change a script.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde::Serialize;

use crate::bridge::{Bridge, Error, Member};
use crate::fieldscript::{self, ARCHIVE};
use crate::project::SCRIPT_TEXT;
use crate::scripthelp::{self, Help};
use crate::scripts::{self, ScriptUse};
use crate::scripttext::{self, Names};
use crate::scripttree;
use crate::scriptview::{self, Edit, Edited, Node};
use crate::{catalog, tables, world};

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

/// The names that text can have in place of numbers.
pub fn names(bridge: &Bridge) -> Result<Arc<Names>, Error> {
    bridge.cached("script-names", || {
        let mut names = Names::default();
        for meaning in ["item", "species", "move"] {
            names.add(meaning, tables::enum_values(bridge, meaning)?.to_vec());
        }
        Ok(names)
    })
}

/// Every script file, the zones' own first.
pub fn list(bridge: &Bridge) -> Result<Vec<ScriptFile>, Error> {
    let mut files: BTreeMap<u16, ScriptFile> = BTreeMap::new();
    let changed = |file: u16| {
        let project = bridge.project();
        project.is_some_and(|p| p.member(ARCHIVE, file.into()).is_some())
    };
    for zone in world::zones(bridge)?.iter() {
        let (file, bank) = scripts::zone_script_file(bridge, zone.id)?;
        let about = files.entry(file).or_insert_with(|| ScriptFile {
            file,
            bank,
            zones: Vec::new(),
            shared: Vec::new(),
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
    let uses = scripts::script_uses(bridge)?;
    Ok(Opened {
        text: scripttext::print(&tree, &*names(bridge)?).text,
        foreign,
        messages: catalog::text_bank(bridge, STORY_TEXT, about.bank.into()).unwrap_or_default(),
        uses: uses.iter().filter(|u| u.file == file).cloned().collect(),
        about,
    })
}

/// Reads text for both views: the blocks, or the first problem.
pub fn check(bridge: &Bridge, bank: u16, text: &str) -> Result<Checked, Error> {
    let names = names(bridge)?;
    let fail = |error| Checked {
        parts: Vec::new(),
        error: Some(error),
        size: 0,
    };
    let (tree, lines) = match scripttext::parse(text, &names) {
        Ok(x) => x,
        Err(e) => return Ok(fail(e)),
    };
    let size = match scripttree::write(&tree) {
        Ok(b) => b.len(),
        Err(message) => return Ok(fail(scripttext::Error { line: 1, message })),
    };
    let zones = world::zones(bridge)?;
    let trainers = tables::entries(bridge, "trainers")?;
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
            "zone" => zones.get(i).map(|z| z.place.clone()),
            "script" => scripthelp::shared(n as u16).map(|h| h.help.clone()),
            _ => None,
        }
    };
    let parts = scriptview::view(&tree, &lines, &names, &look);
    Ok(Checked {
        parts,
        error: None,
        size,
    })
}

/// Does a change of the block view on the text.
pub fn edit(bridge: &Bridge, text: &str, edit: &Edit) -> Result<Edited, String> {
    let names = names(bridge).map_err(|e| e.to_string())?;
    scriptview::edit(text, &names, edit).map_err(|e| {
        if e.line == 0 {
            e.message
        } else {
            format!("Line {}: {}", e.line, e.message)
        }
    })
}

/// Saves text as a script file, and keeps the text beside it.
pub fn save(bridge: &Bridge, file: u16, text: &str) -> Result<(), Error> {
    let wrong = |e: scripttext::Error| Error::BadPath(format!("Line {}: {}", e.line, e.message));
    let (tree, _) = scripttext::parse(text, &*names(bridge)?).map_err(wrong)?;
    let bytes = scripttree::write(&tree).map_err(Error::BadPath)?;
    catalog::write_member(bridge, member(file), &bytes)?;
    // The text the script itself gives has nothing to keep.
    let plain = scripttree::read(&bytes).is_ok_and(|read| read == tree);
    let text = scripttext::print(&tree, &Names::default()).text;
    let project = bridge
        .project()
        .ok_or_else(|| Error::BadPath("no project is open".into()))?;
    project
        .write_side_text(
            ARCHIVE,
            file.into(),
            SCRIPT_TEXT,
            (!plain).then_some(text.as_str()),
        )
        .map_err(|e| Error::Missing(e.to_string()))?;
    bridge.invalidate();
    Ok(())
}
