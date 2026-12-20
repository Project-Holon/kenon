//! What the script editor calls each field script command, its arguments and
//! each step of a movement list. `script_help.txt` is written by hand for the
//! common commands. The others take their names from `script_commands.json`.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use serde::Serialize;

use crate::fieldscript::{self, Kind};

/// The text bank number that stands for the zone's own text.
pub const ZONE_TEXT: u32 = 1024;

#[derive(Debug, Clone, Serialize)]
pub struct Help {
    pub op: u16,
    pub name: String,
    pub group: String,
    pub help: String,
    pub args: Vec<ArgHelp>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ArgHelp {
    pub label: String,
    pub kind: Kind,
    /// What the number stands for: item, species, direction...
    #[serde(skip_serializing_if = "Option::is_none")]
    pub meaning: Option<String>,
    /// The value that the text leaves out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub usual: Option<u32>,
    /// What each number does, for one that picks from a short list.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub choices: Choices,
}

impl Help {
    /// The place of the argument a command gives its result in, when it has
    /// one variable only.
    pub fn result(&self) -> Option<usize> {
        let mut vars = (0..self.args.len()).filter(|&i| self.args[i].kind == Kind::Var);
        vars.next().filter(|_| vars.next().is_none())
    }
}

struct Table {
    /// By command number.
    all: Vec<Option<Help>>,
    names: BTreeMap<String, u16>,
    /// The shared scripts that `RunScript` calls, by number.
    shared: BTreeMap<u16, Help>,
    /// What results stand for, by command and Battle Subway job.
    gives: BTreeMap<(u16, u32), Answers>,
}

/// What the numbers of a result stand for.
pub type Answers = BTreeMap<u32, String>;
/// Numbers to pick from, each with its words.
pub type Choices = Vec<(u32, String)>;

/// The command of the Battle Subway, with its job as the first value.
pub const OP_SUBWAY: u16 = 346;

pub(crate) fn yes_or_no() -> Answers {
    [(0, "No".into()), (1, "Yes".into())].into()
}

/// `IsEgg` gives yes or no, `Issue` would not.
pub(crate) fn asks(name: &str) -> bool {
    ["Is", "Has", "Can", "Won", "Knows", "Needs", "Was"]
        .iter()
        .filter_map(|w| name.strip_prefix(w))
        .any(|rest| rest.starts_with(|c: char| c == ' ' || c.is_ascii_uppercase()))
}

/// Every line `gives name job | 0 words | 1 words`.
fn all_gives(names: &BTreeMap<String, u16>) -> BTreeMap<(u16, u32), Answers> {
    let mut gives = BTreeMap::new();
    for (name, &op) in names {
        if asks(name) {
            gives.insert((op, 0), yes_or_no());
        }
    }
    for (job, name) in crate::scriptnames::subway_jobs() {
        if asks(&name) {
            gives.insert((OP_SUBWAY, job), yes_or_no());
        }
    }
    for line in include_str!("script_help.txt").lines() {
        let Some(line) = line.strip_prefix("gives ") else {
            continue;
        };
        let mut cells = line.split('|').map(str::trim);
        let name = cells.next().unwrap_or_default();
        let (name, jobs) = name.split_once(' ').unwrap_or((name, "0"));
        let answers: Answers = numbered_words(cells).collect();
        for job in jobs.split(' ').filter_map(|j| j.parse().ok()) {
            if let Some(&op) = names.get(name) {
                gives.insert((op, job), answers.clone());
            }
        }
    }
    gives
}

fn table() -> &'static Table {
    static TABLE: OnceLock<Table> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut all: Vec<Option<Help>> = fieldscript::commands()
            .iter()
            .map(|c| {
                c.as_ref().map(|c| {
                    let (group, name) = split_name(&c.name);
                    let mut used = BTreeSet::new();
                    let args = c
                        .args
                        .iter()
                        .map(|(arg, kind)| {
                            let arg = arg.as_deref().unwrap_or("value");
                            let (mut label, meaning) = word_of(arg);
                            if !used.insert(label.clone()) {
                                label = (2..)
                                    .map(|n| format!("{label}{n}"))
                                    .find(|l| used.insert(l.clone()))
                                    .unwrap_or_default();
                            }
                            ArgHelp {
                                usual: (meaning == Some("bank")).then_some(ZONE_TEXT),
                                label,
                                kind: *kind,
                                meaning: meaning.map(str::to_string),
                                choices: Vec::new(),
                            }
                        })
                        .collect();
                    Help {
                        op: c.op,
                        name,
                        group,
                        help: String::new(),
                        args,
                    }
                })
            })
            .collect();
        // The commands of mods, after the game's.
        all.resize(usize::from(fieldscript::OP_HAS_COMMAND) + 1, None);
        let mut own = BTreeSet::new();
        for line in include_str!("script_help.txt").lines() {
            if let Some(h) = by_hand(line) {
                let op = usize::from(h.op);
                own.insert(h.op);
                all[op] = Some(h);
            }
        }
        for (names, arg, words) in include_str!("script_help.txt").lines().filter_map(choice) {
            for h in all.iter_mut().flatten() {
                if names.contains(&h.name.as_str()) {
                    for a in h.args.iter_mut().filter(|a| a.label == arg) {
                        a.choices.clone_from(&words);
                    }
                }
            }
        }
        let mut count: BTreeMap<String, usize> = BTreeMap::new();
        for h in all.iter().flatten() {
            *count.entry(h.name.clone()).or_default() += 1;
        }
        for h in all.iter_mut().flatten().filter(|h| !own.contains(&h.op)) {
            if count[&h.name] > 1 {
                if let Some(c) = fieldscript::command(h.op) {
                    h.name.clone_from(&c.name);
                }
            }
        }
        let names: BTreeMap<_, _> = all
            .iter()
            .flatten()
            .map(|h| (h.name.clone(), h.op))
            .collect();
        let shared = include_str!("script_help.txt").lines();
        // Those with only a name take no values.
        let plain = crate::scriptnames::shared_scripts().map(|(n, _)| Help {
            op: n as u16,
            name: "RunScript".into(),
            group: "Shared scripts".into(),
            help: String::new(),
            args: Vec::new(),
        });
        let shared = plain.chain(shared.filter_map(shared_script));
        Table {
            all,
            gives: all_gives(&names),
            names,
            shared: shared.map(|h| (h.op, h)).collect(),
        }
    })
}

/// One line of `script_help.txt`.
fn by_hand(line: &str) -> Option<Help> {
    let line = line.split_once('#').map_or(line, |(l, _)| l);
    let mut cells = line.split('|').map(str::trim);
    let op = cells.next()?.parse().ok()?;
    let kinds = &fieldscript::command(op)?.args;
    let (name, group, args) = (cells.next()?, cells.next()?, cells.next()?);
    let kinds = kinds.iter().map(|(_, kind)| *kind);
    let args = args.split_whitespace().zip(kinds);
    let args = args.map(|(arg, kind)| arg_help(arg, kind)).collect();
    Some(Help {
        op,
        name: name.to_string(),
        group: group.to_string(),
        help: cells.next().unwrap_or_default().to_string(),
        args,
    })
}

/// `label:meaning=usual`.
fn arg_help(arg: &str, kind: Kind) -> ArgHelp {
    let (arg, usual) = arg
        .split_once('=')
        .map_or((arg, None), |(a, u)| (a, u.parse().ok()));
    let (label, meaning) = arg
        .split_once(':')
        .map_or((arg, None), |(l, m)| (l, Some(m.to_string())));
    ArgHelp {
        label: label.to_string(),
        kind,
        meaning,
        usual,
        choices: Vec::new(),
    }
}

/// `| 0 words | 1 words`.
fn numbered_words<'a>(
    cells: impl Iterator<Item = &'a str> + 'a,
) -> impl Iterator<Item = (u32, String)> + 'a {
    cells
        .filter_map(|c| c.split_once(' '))
        .filter_map(|(n, words)| Some((n.parse().ok()?, words.to_string())))
}

/// `choice names argument | 0 words | 1 words`.
fn choice(line: &str) -> Option<(Vec<&str>, &str, Choices)> {
    let mut cells = line.strip_prefix("choice ")?.split('|').map(str::trim);
    let (names, arg) = cells.next()?.rsplit_once(' ')?;
    Some((
        names.split(' ').collect(),
        arg,
        numbered_words(cells).collect(),
    ))
}

/// A line of `script_help.txt` about a shared script.
fn shared_script(line: &str) -> Option<Help> {
    let mut cells = line.strip_prefix("run ")?.split('|').map(str::trim);
    Some(Help {
        op: cells.next()?.parse().ok()?,
        name: "RunScript".into(),
        group: "Shared scripts".into(),
        help: cells.next()?.to_string(),
        args: cells
            .next()?
            .split_whitespace()
            .map(|a| arg_help(a, Kind::Value))
            .collect(),
    })
}

/// The group and the short name in a name of aletheia:
/// `SCRCMD_MSGWIN_CmdBgWinMsg` is `BgWinMsg` of Msgwin.
fn split_name(name: &str) -> (String, String) {
    let upper = |p: &&str| {
        !p.is_empty()
            && p.chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
    };
    let parts: Vec<&str> = name.split('_').collect();
    let first = parts.iter().take_while(|p| upper(p)).count();
    let first = first.min(parts.len() - 1);
    let mut short = parts[first..].join("_");
    for word in ["ScrCmd", "Cmd", "Script"] {
        if let Some(rest) = short.strip_prefix(word) {
            if rest.starts_with(|c: char| c.is_ascii_uppercase()) {
                short = rest.to_string();
                break;
            }
        }
    }
    let group = parts[..first]
        .iter()
        .find(|p| !matches!(**p, "SCRCMD" | "SCRIPT" | "WORK" | "PROC" | "FLD"))
        .map_or("Other".to_string(), |p| {
            p[..1].to_string() + &p[1..].to_lowercase()
        });
    (group, short)
}

/// The label and meaning of an argument's name in aletheia.
fn word_of(arg: &str) -> (String, Option<&'static str>) {
    let (label, meaning) = match arg {
        "itemNo" | "itemId" | "item" => ("item", "item"),
        "species" | "monsno" | "monsNo" => ("species", "species"),
        "moveNo" | "moveId" | "wazaNo" => ("move", "move"),
        "trainerId" => ("trainer", "trainer"),
        "flagId" | "flagNo" => ("flag", "flag"),
        "objId" => ("character", "character"),
        "zoneId" => ("zone", "zone"),
        "msgId" => ("message", "message"),
        "msgFileId" => ("bank", "bank"),
        "dir" | "direction" => ("direction", "direction"),
        "partyIndex" | "partyPos" | "pokeIndex" => ("place", "party"),
        "result" | "resultVar" | "resultPtr" | "workPtr" | "outPtr" => {
            return ("result".into(), None)
        }
        _ => {
            let word = arg
                .strip_suffix("Ptr")
                .or_else(|| arg.strip_suffix("Var"))
                .unwrap_or(arg);
            return (word.to_string(), None);
        }
    };
    (label.to_string(), Some(meaning))
}

/// What the results of a command stand for. The job is that of `SubwayTool`,
/// 0 for the others.
pub fn gives(op: u16, job: u32) -> Option<&'static Answers> {
    table().gives.get(&(op, job)).filter(|a| !a.is_empty())
}

/// Every command the game has.
pub fn all() -> impl Iterator<Item = &'static Help> {
    table().all.iter().flatten()
}

pub fn help(op: u16) -> Option<&'static Help> {
    table().all.get(usize::from(op))?.as_ref()
}

/// `ModCommand` with `count` values after its command.
pub fn mod_command(count: usize) -> Option<&'static Help> {
    static ALL: OnceLock<Vec<Help>> = OnceLock::new();
    let all = ALL.get_or_init(|| {
        let Some(base) = help(fieldscript::OP_MOD_COMMAND) else {
            return Vec::new();
        };
        let mut all = vec![base.clone()];
        for n in 1..=fieldscript::MOD_ARGS {
            let mut next = all[n - 1].clone();
            next.args.push(ArgHelp {
                label: format!("value{n}"),
                kind: Kind::Value,
                meaning: None,
                usual: None,
                choices: Vec::new(),
            });
            all.push(next);
        }
        all
    });
    all.get(count)
}

/// What is known of a shared script.
pub fn shared(script: u16) -> Option<&'static Help> {
    table().shared.get(&script)
}

pub fn all_shared() -> impl Iterator<Item = &'static Help> {
    table().shared.values()
}

pub fn by_name(name: &str) -> Option<&'static Help> {
    help(*table().names.get(name)?)
}

/// The steps a movement list can have, by number.
pub fn steps() -> &'static [String] {
    static STEPS: OnceLock<Vec<String>> = OnceLock::new();
    STEPS.get_or_init(|| {
        serde_json::from_str(include_str!("script_steps.json")).expect("a list of names")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_command_has_one_name() {
        let t = table();
        // With ModCommand and HasCommand.
        let known = fieldscript::commands().iter().flatten().count() + 2;
        assert_eq!(t.all.iter().flatten().count(), known);
        assert_eq!(t.names.len(), known);
        for h in all() {
            let word = |s: &str| {
                s.starts_with(|c: char| c.is_ascii_alphabetic())
                    && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            };
            assert!(word(&h.name), "{}", h.name);
            assert!(h.args.iter().all(|a| word(&a.label)), "{h:?}");
            let labels: BTreeSet<_> = h.args.iter().map(|a| &a.label).collect();
            assert_eq!(labels.len(), h.args.len(), "{h:?}");
            assert_eq!(h.args.len(), fieldscript::command(h.op).unwrap().args.len());
        }
        let steps: BTreeSet<_> = steps().iter().collect();
        assert_eq!(steps.len(), 189);
    }

    /// Every line of the file that looks like a command is one.
    #[test]
    fn the_help_file_reads() {
        for line in include_str!("script_help.txt").lines() {
            if line.trim().is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(gives) = line.strip_prefix("gives ") {
                let name = gives.split([' ', '|']).next().unwrap();
                assert!(table().names.contains_key(name), "{line}");
                continue;
            }
            if let Some((names, arg, words)) = choice(line) {
                for name in names {
                    let h = by_name(name).unwrap_or_else(|| panic!("{line}"));
                    let a = h.args.iter().find(|a| a.label == arg).expect(line);
                    assert_eq!(
                        (&a.choices, words.len() > 1 || name == "HasGiftRecord"),
                        (&words, true)
                    );
                }
                continue;
            }
            if line.starts_with("run ") {
                assert!(shared_script(line).is_some(), "{line}");
                continue;
            }
            let h = by_hand(line).unwrap_or_else(|| panic!("{line}"));
            let cells = line.split('|').nth(3).unwrap().split_whitespace().count();
            assert_eq!(cells, h.args.len(), "{line}");
            assert_eq!(line.split('|').count(), 5, "{line}");
        }
    }
}
