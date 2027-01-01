//! A mod's history: one straight line of its states, each made after a save.
//! Behind it is a git repository in kenon's own folder (git's object format,
//! written here, so nobody needs git installed and `git log` can read it).
//! Going back writes the files of an older state and adds that as the newest
//! one: nothing of the line is ever lost.
//!
//! The mod's folder holds only `~history.kenon`, which names its repository
//! and stays out of packages.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use flate2::{read::ZlibDecoder, write::ZlibEncoder, Compression};
use serde::{Deserialize, Serialize};

const MARK: &str = "~history.kenon";
/// Saves of one page within this time are one state.
const TOGETHER: u64 = 5 * 60;

type Id = [u8; 20];

/// A state of the mod.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct State {
    pub id: String,
    /// Seconds since 1970.
    pub time: u64,
    /// What was saved: the page's name.
    pub label: String,
    /// How many files differ from the state before.
    pub files: usize,
}

/// A file that differs from the state before.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Changed {
    pub path: String,
    /// "added", "changed" or "removed".
    pub how: &'static str,
}

pub struct History {
    git: PathBuf,
    root: PathBuf,
}

/// Each file's size and time when it was read last, so an unchanged one is
/// not read again.
#[derive(Default, Serialize, Deserialize)]
struct Seen(HashMap<String, (u64, u64, String)>);

fn bad(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("history: {what}"))
}

fn hex(id: &Id) -> String {
    id.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(s: &str) -> io::Result<Id> {
    let s = s.trim();
    let mut id = [0; 20];
    if s.len() != 40 || !s.is_ascii() {
        return Err(bad("not an id"));
    }
    for (i, b) in id.iter_mut().enumerate() {
        *b = u8::from_str_radix(&s[2 * i..2 * i + 2], 16).map_err(|_| bad("not an id"))?;
    }
    Ok(id)
}

/// Writes a file whole or not at all.
fn put(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    eidos_mod::manifest::write_atomic(path, bytes)
}

#[derive(Debug)]
struct Commit {
    tree: Id,
    parent: Option<Id>,
    time: u64,
    label: String,
    files: usize,
}

impl History {
    /// The history of the mod in `root`, kept below `home`.
    pub fn open(home: &Path, root: &Path) -> io::Result<Self> {
        let mark = root.join(MARK);
        let there = root.to_string_lossy().to_string();
        let name = fs::read_to_string(&mark).ok().map(|s| s.trim().to_string());
        if let Some(name) =
            name.filter(|n| n.len() == 40 && n.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            let git = home.join(&name);
            let owner = fs::read_to_string(git.join("kenon-mod")).unwrap_or_default();
            // A copied mod starts a line of its own; a moved one keeps its.
            let copied = owner != there
                && !owner.is_empty()
                && fs::read_to_string(Path::new(&owner).join(MARK)).is_ok_and(|s| s.trim() == name);
            if git.is_dir() && !copied {
                if owner != there {
                    put(&git.join("kenon-mod"), there.as_bytes())?;
                }
                return Ok(Self {
                    git,
                    root: root.into(),
                });
            }
        }
        let now = std::time::SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let name = sha1_smol::Sha1::from(format!("{there}\n{now}"))
            .digest()
            .to_string();
        let git = home.join(&name);
        for dir in ["objects", "refs/heads"] {
            fs::create_dir_all(git.join(dir))?;
        }
        put(&git.join("HEAD"), b"ref: refs/heads/main\n")?;
        put(
            &git.join("config"),
            b"[core]\n\trepositoryformatversion = 0\n\tbare = true\n",
        )?;
        put(&git.join("kenon-mod"), there.as_bytes())?;
        put(&mark, name.as_bytes())?;
        Ok(Self {
            git,
            root: root.into(),
        })
    }

    fn object(&self, id: &str) -> PathBuf {
        self.git.join("objects").join(&id[..2]).join(&id[2..])
    }

    fn write(&self, kind: &str, body: &[u8]) -> io::Result<Id> {
        let head = format!("{kind} {}\0", body.len());
        let mut sha = sha1_smol::Sha1::new();
        sha.update(head.as_bytes());
        sha.update(body);
        let id = sha.digest().bytes();
        let path = self.object(&hex(&id));
        if !path.exists() {
            let mut z = ZlibEncoder::new(Vec::new(), Compression::fast());
            z.write_all(head.as_bytes())?;
            z.write_all(body)?;
            put(&path, &z.finish()?)?;
        }
        Ok(id)
    }

    fn read(&self, id: &Id, kind: &str) -> io::Result<Vec<u8>> {
        let mut all = Vec::new();
        ZlibDecoder::new(fs::File::open(self.object(&hex(id)))?).read_to_end(&mut all)?;
        let end = all
            .iter()
            .position(|b| *b == 0)
            .ok_or_else(|| bad("a broken object"))?;
        if !all[..end].starts_with(format!("{kind} ").as_bytes()) {
            return Err(bad("another kind of object"));
        }
        Ok(all.split_off(end + 1))
    }

    fn head(&self) -> Option<Id> {
        unhex(&fs::read_to_string(self.git.join("refs/heads/main")).ok()?).ok()
    }

    fn commit(&self, id: &Id) -> io::Result<Commit> {
        let text =
            String::from_utf8(self.read(id, "commit")?).map_err(|_| bad("a broken state"))?;
        let (head, message) = text
            .split_once("\n\n")
            .ok_or_else(|| bad("a broken state"))?;
        let line = |k: &str| head.lines().find_map(|l| l.strip_prefix(k));
        let mut lines = message.lines();
        Ok(Commit {
            tree: unhex(line("tree ").unwrap_or_default())?,
            parent: line("parent ").map(unhex).transpose()?,
            time: line("committer ")
                .and_then(|l| l.rsplit(' ').nth(1)?.parse().ok())
                .unwrap_or(0),
            label: lines.next().unwrap_or_default().to_string(),
            files: lines
                .find_map(|l| l.strip_prefix("Files: ")?.parse().ok())
                .unwrap_or(0),
        })
    }

    /// The files of a state, by path.
    fn files(&self, tree: &Id) -> io::Result<BTreeMap<String, Id>> {
        let mut out = BTreeMap::new();
        let mut todo = vec![(String::new(), *tree)];
        while let Some((dir, id)) = todo.pop() {
            let b = self.read(&id, "tree")?;
            let mut at = 0;
            while at < b.len() {
                let end = at
                    + b[at..]
                        .iter()
                        .position(|c| *c == 0)
                        .ok_or_else(|| bad("a broken folder"))?;
                let line = String::from_utf8_lossy(&b[at..end]);
                let (mode, name) = line.split_once(' ').ok_or_else(|| bad("a broken folder"))?;
                let sub: Id = b
                    .get(end + 1..end + 21)
                    .and_then(|s| s.try_into().ok())
                    .ok_or_else(|| bad("a broken folder"))?;
                let path = format!("{dir}{name}");
                if mode == "40000" {
                    todo.push((path + "/", sub));
                } else {
                    out.insert(path, sub);
                }
                at = end + 21;
            }
        }
        Ok(out)
    }

    /// The folders of `files`, whose names begin at `cut`.
    fn tree(&self, files: &[(&str, Id)], cut: usize) -> io::Result<Id> {
        // Git's order: a folder sorts as its name with a slash.
        let mut items: Vec<(String, bool, Id)> = Vec::new();
        let mut i = 0;
        while i < files.len() {
            let rest = &files[i].0[cut..];
            match rest.split_once('/') {
                None => {
                    items.push((rest.to_string(), false, files[i].1));
                    i += 1;
                }
                Some((dir, _)) => {
                    let head = &files[i].0[..cut + dir.len() + 1];
                    let n = files[i..]
                        .iter()
                        .take_while(|f| f.0.starts_with(head))
                        .count();
                    let id = self.tree(&files[i..i + n], head.len())?;
                    items.push((dir.to_string(), true, id));
                    i += n;
                }
            }
        }
        items.sort_by_key(|(n, dir, _)| if *dir { format!("{n}/") } else { n.clone() });
        let mut b = Vec::new();
        for (name, dir, id) in items {
            b.extend_from_slice(if dir { b"40000 " } else { b"100644 " });
            b.extend_from_slice(name.as_bytes());
            b.push(0);
            b.extend_from_slice(&id);
        }
        self.write("tree", &b)
    }

    /// The mod's files now, as objects.
    fn now(&self) -> io::Result<BTreeMap<String, Id>> {
        let index = self.git.join("kenon-seen");
        let old: Seen = fs::read(&index)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let mut seen = Seen::default();
        let mut out = BTreeMap::new();
        let mut dirs = vec![self.root.clone()];
        while let Some(dir) = dirs.pop() {
            for e in fs::read_dir(&dir)?.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                let kind = e.file_type()?;
                // The notes of templates belong to the mod's state; other
                // names with a ~ are files being written.
                if name.starts_with('.') || (name.starts_with('~') && name != "~templates.kenon") {
                    continue;
                }
                if kind.is_dir() {
                    dirs.push(e.path());
                    continue;
                }
                if !kind.is_file() {
                    continue;
                }
                let path = e.path();
                let Ok(rel) = path.strip_prefix(&self.root) else {
                    continue;
                };
                let rel = rel.to_string_lossy().replace('\\', "/");
                let meta = e.metadata()?;
                let time = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_nanos() as u64);
                let id = match old.0.get(&rel) {
                    Some((size, at, id)) if (*size, *at) == (meta.len(), time) => unhex(id)?,
                    _ => self.write("blob", &fs::read(&path)?)?,
                };
                seen.0.insert(rel.clone(), (meta.len(), time, hex(&id)));
                out.insert(rel, id);
            }
        }
        put(&index, &serde_json::to_vec(&seen)?)?;
        Ok(out)
    }

    /// Adds the mod's state to the line, unless nothing changed. `now` is the
    /// time in seconds.
    pub fn record(&self, label: &str, now: u64) -> io::Result<Option<String>> {
        let files = self.now()?;
        let list: Vec<(&str, Id)> = files.iter().map(|(p, id)| (p.as_str(), *id)).collect();
        let tree = self.tree(&list, 0)?;
        let label = label.lines().next().unwrap_or_default().trim();
        let mut parent = self.head();
        if let Some(head) = parent {
            let last = self.commit(&head)?;
            if last.tree == tree {
                return Ok(None);
            }
            // More of the same page's edits join it. The first state stays:
            // it is the mod as it was.
            if last.label == label
                && last.parent.is_some()
                && now.saturating_sub(last.time) < TOGETHER
            {
                parent = last.parent;
            }
        }
        let was = match parent {
            Some(p) => self.files(&self.commit(&p)?.tree)?,
            None => BTreeMap::new(),
        };
        let n = compare(&was, &files).len();
        let mut text = format!("tree {}\n", hex(&tree));
        if let Some(p) = parent {
            text += &format!("parent {}\n", hex(&p));
        }
        text += &format!(
            "author kenon <kenon@localhost> {now} +0000\ncommitter kenon <kenon@localhost> {now} +0000\n\n{label}\n\nFiles: {n}\n"
        );
        let id = self.write("commit", text.as_bytes())?;
        put(
            &self.git.join("refs/heads/main"),
            format!("{}\n", hex(&id)).as_bytes(),
        )?;
        Ok(Some(hex(&id)))
    }

    /// The states, the newest first.
    pub fn list(&self) -> io::Result<Vec<State>> {
        let mut out = Vec::new();
        let mut at = self.head();
        while let Some(id) = at {
            let c = self.commit(&id)?;
            out.push(State {
                id: hex(&id),
                time: c.time,
                label: c.label,
                files: c.files,
            });
            at = c.parent;
        }
        Ok(out)
    }

    /// What a state changed.
    pub fn changed(&self, id: &str) -> io::Result<Vec<Changed>> {
        let c = self.commit(&unhex(id)?)?;
        let was = match c.parent {
            Some(p) => self.files(&self.commit(&p)?.tree)?,
            None => BTreeMap::new(),
        };
        Ok(compare(&was, &self.files(&c.tree)?))
    }

    /// Writes the mod as it was at a state. What it is now joins the line
    /// first, and the older state comes as the newest one.
    pub fn back(&self, id: &str, now: u64) -> io::Result<()> {
        let c = self.commit(&unhex(id)?)?;
        self.record("Before going back", now)?;
        let (have, want) = (self.now()?, self.files(&c.tree)?);
        // Every file has to be there before the first one is written.
        for blob in want.iter().filter(|(p, b)| have.get(*p) != Some(b)) {
            self.read(blob.1, "blob")?;
        }
        for (path, blob) in &want {
            if have.get(path) != Some(blob) {
                put(&self.root.join(path), &self.read(blob, "blob")?)?;
            }
        }
        for path in have.keys().filter(|p| !want.contains_key(*p)) {
            let path = self.root.join(path);
            fs::remove_file(&path)?;
            // Folders it leaves empty go too.
            let mut dir = path.parent();
            while let Some(d) = dir.filter(|d| *d != self.root) {
                if fs::remove_dir(d).is_err() {
                    break;
                }
                dir = d.parent();
            }
        }
        self.record(&format!("Back to {}", c.label), now)?;
        Ok(())
    }
}

fn compare(was: &BTreeMap<String, Id>, now: &BTreeMap<String, Id>) -> Vec<Changed> {
    let mut out: Vec<Changed> = now
        .iter()
        .filter(|(p, id)| was.get(*p) != Some(id))
        .map(|(p, _)| Changed {
            path: p.clone(),
            how: if was.contains_key(p) {
                "changed"
            } else {
                "added"
            },
        })
        .chain(
            was.keys()
                .filter(|p| !now.contains_key(*p))
                .map(|p| Changed {
                    path: p.clone(),
                    how: "removed",
                }),
        )
        .collect();
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(root: &Path, path: &str, text: &str) {
        let p = root.join(path);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }

    #[test]
    fn a_line_of_states_and_back() {
        let dir = tempfile::tempdir().unwrap();
        let (home, root) = (dir.path().join("home"), dir.path().join("mod"));
        write(&root, "eidos_mod.txt", "name = A\n");
        write(&root, "a/0/2/1", "moves");
        // Git's order has `a.txt` before the folder `a`.
        write(&root, "a.txt", "text");
        let h = History::open(&home, &root).unwrap();
        h.record("Start", 1000).unwrap().unwrap();
        assert!(h.record("Start", 1001).unwrap().is_none(), "no change");
        write(&root, "a/0/2/1", "moves 2");
        let moves = h.record("Moves", 2000).unwrap().unwrap();
        // The same page again soon: one state.
        write(&root, "eidos/tables/types.txt", "17 = Fairy");
        let moves2 = h.record("Moves", 2100).unwrap().unwrap();
        assert_ne!(moves, moves2);
        fs::remove_file(root.join("a.txt")).unwrap();
        h.record("Items", 2200).unwrap().unwrap();
        let list = h.list().unwrap();
        let say: Vec<_> = list.iter().map(|s| (s.label.as_str(), s.files)).collect();
        assert_eq!(say, [("Items", 1), ("Moves", 2), ("Start", 3)]);
        assert_eq!(h.changed(&list[0].id).unwrap()[0].how, "removed");
        // Git itself reads it, where there is one.
        if let Ok(o) = std::process::Command::new("git")
            .arg("--git-dir")
            .arg(&h.git)
            .args(["fsck", "--strict", "--no-dangling"])
            .output()
        {
            assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        }

        write(&root, "a/0/2/1", "not saved in the line yet");
        h.back(&list[2].id, 3000).unwrap();
        assert_eq!(fs::read_to_string(root.join("a/0/2/1")).unwrap(), "moves");
        assert_eq!(fs::read_to_string(root.join("a.txt")).unwrap(), "text");
        assert!(!root.join("eidos").exists());
        let labels: Vec<_> = h.list().unwrap().into_iter().map(|s| s.label).collect();
        assert_eq!(
            labels,
            [
                "Back to Start",
                "Before going back",
                "Items",
                "Moves",
                "Start"
            ]
        );

        // A moved mod keeps its line, a copied one starts its own.
        let moved = dir.path().join("moved");
        fs::rename(&root, &moved).unwrap();
        assert_eq!(
            History::open(&home, &moved).unwrap().list().unwrap().len(),
            5
        );
        let copy = dir.path().join("copy");
        write(&copy, MARK, &fs::read_to_string(moved.join(MARK)).unwrap());
        assert!(History::open(&home, &copy)
            .unwrap()
            .list()
            .unwrap()
            .is_empty());
    }
}
