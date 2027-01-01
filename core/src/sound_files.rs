//! A mod's sounds in their own files: the folder `wb_sound_data.sdat` with
//! its `sdat.txt`, put into the game's sound archive (eidos sdk/vfs_sdat.h
//! has the format and docs/game-tables.md, "Replaced sounds"). The numbers
//! new sounds get and the order replacements go in are eidos's for one mod.

use std::collections::BTreeMap;
use std::path::Path;

use crate::audio_import::swar_replace;
use crate::bridge::Error;
use crate::project::Project;
use crate::sdat::{Kind, Sdat};
use crate::sound_add::{append, put32, rd32, Entry};

pub(crate) const LIST: &str = "sdat.txt";
/// The wave archives of the game's cries, and the most a cry has room for.
const LAST_CRY: u32 = 650;
const CRY_BYTES: usize = 0x5C30;
/// What a player's heap keeps for itself (eidos sdk/vfs_sdat.c).
const PLAYER_HEAD: usize = 0x100;

/// The sound archive with a mod's files in it.
pub(crate) struct Merged {
    pub bytes: Vec<u8>,
    /// The new sequences, by the name eidos gives them (`<mod>:<name>`).
    pub named: BTreeMap<String, u32>,
    /// Lines that are left out, and why.
    pub wrong: Vec<String>,
    /// Sound effects larger than the DS's memory for them.
    pub large: Vec<String>,
}

/// Whether the project has sounds in their own files.
pub(crate) fn has(project: &Project) -> bool {
    project
        .data
        .join(project.pair.sound_archive())
        .join(LIST)
        .is_file()
}

/// The project's sounds in `old`.
pub(crate) fn of(old: &Sdat, project: &Project) -> Result<Merged, String> {
    merge(
        old,
        &project.data.join(project.pair.sound_archive()),
        &project.manifest.name,
    )
}

/// A mod's name in front of its sounds' names.
pub(crate) fn key(name: &str) -> String {
    let fine = |c: char| c.is_ascii_alphanumeric() || "_-.".contains(c);
    // eidos goes byte by byte.
    let key: String = name
        .bytes()
        .map(|b| if fine(b as char) { b as char } else { '_' })
        .take(63)
        .collect();
    if key.is_empty() {
        "mod".into()
    } else {
        key
    }
}

/// A name as the archive has it: the mod in front of the last `:` as a key.
pub(crate) fn plain(name: &str) -> String {
    match name.rsplit_once(':') {
        Some((of, name)) => format!("{}:{name}", key(of)),
        None => name.into(),
    }
}

enum Line {
    New {
        kind: Kind,
        name: String,
        file: String,
        /// The wave archives of a bank, or the bank of a sequence.
        of: Vec<String>,
        /// volume, cpr, ppr, player
        values: [u8; 4],
    },
    Replace {
        kind: Kind,
        wave: Option<usize>,
        of: String,
        file: String,
    },
}

/// The words of a line without its comment. A `#` starts one at the start or
/// after a space, but `#1351` as the third word of a replace line is an entry.
fn words(line: &str) -> Vec<&str> {
    let mut words = Vec::new();
    for word in line.split_whitespace() {
        let entry = words.len() == 2
            && words[0] == "replace"
            && word[1..].starts_with(|c: char| c.is_ascii_digit());
        if word.starts_with('#') && !entry {
            break;
        }
        words.push(word);
    }
    words
}

fn kind_of(word: &str) -> Result<Kind, String> {
    match word {
        "wavarc" => Ok(Kind::WaveArc),
        "bank" => Ok(Kind::Bank),
        "seq" => Ok(Kind::Seq),
        _ => Err(format!("unknown kind {word}")),
    }
}

fn read_line(words: &[&str]) -> Result<Line, String> {
    if words[0] == "replace" {
        let [_, kind, of, "=", file] = words else {
            return Err("expected `replace <kind> <original> = <file>`".into());
        };
        let (kind, of, wave) = if *kind == "wave" {
            let split = of.rsplit_once(':');
            let split = split.and_then(|(of, n)| Some((of, n.parse().ok()?)));
            let (of, wave) = split.ok_or("expected `<wavarc>:<index>`")?;
            (Kind::WaveArc, of, Some(wave))
        } else {
            (kind_of(kind)?, *of, None)
        };
        return Ok(Line::Replace {
            kind,
            wave,
            of: of.into(),
            file: (*file).into(),
        });
    }
    let [kind, name, "=", file, settings @ ..] = words else {
        return Err("expected `<kind> <name> = <file>`".into());
    };
    let kind = kind_of(kind)?;
    if name.len() > 63 || key(name) != *name {
        return Err(format!("bad name {name}"));
    }
    let mut of = Vec::new();
    let mut values = [127, 64, 64, 0];
    for setting in settings {
        let (word, value) = setting.split_once('=').ok_or("expected key=value")?;
        let place = ["volume", "cpr", "ppr", "player"].iter();
        match (word, kind, place.clone().position(|p| *p == word)) {
            ("wavarc", Kind::Bank, _) => of.extend(value.split(',').map(str::to_owned)),
            ("bank", Kind::Seq, _) => of = vec![value.into()],
            (_, Kind::Seq, Some(i)) => {
                let most = if i == 3 { 7 } else { 127 };
                let number = value.parse().ok().filter(|v| *v <= most);
                values[i] = number.ok_or_else(|| format!("{word} goes from 0 to {most}"))?;
            }
            _ => return Err(format!("{word} is not for this kind")),
        }
    }
    let most = if kind == Kind::Bank { 4 } else { 1 };
    if kind != Kind::WaveArc && !(1..=most).contains(&of.len()) || of.iter().any(String::is_empty) {
        return Err("a bank needs wavarc= (1 to 4), a sequence needs bank=".into());
    }
    Ok(Line::New {
        kind,
        name: (*name).into(),
        file: (*file).into(),
        of,
        values,
    })
}

struct Added {
    kind: Kind,
    name: String,
    id: u32,
}

/// What a file costs a player's heap.
fn cost(size: usize) -> usize {
    (size + 0x20).next_multiple_of(0x20) + 0x40
}

/// The wave in a SWAV file, as a wave archive has it: its samples up to the
/// loop and the loop, counted in words, follow 12 bytes.
fn wave_of(file: &[u8]) -> Option<&[u8]> {
    let wave = file.strip_prefix(b"SWAV").and_then(|f| f.get(0x14..))?;
    let start = u16::from_le_bytes(wave.get(6..8)?.try_into().ok()?);
    let length = u32::from_le_bytes(wave.get(8..12)?.try_into().ok()?);
    wave.get(..12 + (usize::from(start) + length as usize) * 4)
}

/// `old` with the sounds of `folder` in it. `name` is the mod's.
fn merge(old: &Sdat, folder: &Path, name: &str) -> Result<Merged, String> {
    let bad = |e: Error| e.to_string();
    let list = std::fs::read(folder.join(LIST)).map_err(|e| format!("{LIST}: {e}"))?;
    let list = String::from_utf8_lossy(&list);
    let mut lines = Vec::new();
    for (i, line) in list.trim_start_matches('\u{feff}').lines().enumerate() {
        let words = words(line);
        if !words.is_empty() {
            // One such line and eidos loads none of them.
            let line = read_line(&words).map_err(|e| format!("{LIST} line {}: {e}", i + 1))?;
            lines.push((i + 1, line));
        }
    }
    let file = |name: &str| -> Result<Vec<u8>, String> {
        std::fs::read(folder.join(name)).map_err(|_| format!("{name} is not there"))
    };
    let of_kind = |bytes: &[u8], kind| {
        let head: &[u8] = match kind {
            Kind::Seq => b"SSEQ",
            Kind::Bank => b"SBNK",
            _ => b"SWAR",
        };
        bytes.len() >= 16 && bytes.starts_with(head)
    };

    // The new entries' numbers follow the game's, by kind.
    let key = key(name);
    let mut added: Vec<Added> = Vec::new();
    let mut files: Vec<Vec<u8>> = Vec::new();
    for (at, line) in &lines {
        let Line::New {
            kind,
            name,
            file: from,
            ..
        } = line
        else {
            continue;
        };
        let bytes = file(from).map_err(|e| format!("{LIST} line {at}: {e}"))?;
        if !of_kind(&bytes, *kind) {
            return Err(format!(
                "{LIST} line {at}: {from} is not a file of that kind"
            ));
        }
        let before = added.iter().filter(|a| a.kind == *kind);
        if before.clone().any(|a| a.name == *name) {
            return Err(format!("{LIST} line {at}: {name} is there twice"));
        }
        let id = old.count(*kind) + before.count() as u32;
        added.push(Added {
            kind: *kind,
            name: name.clone(),
            id,
        });
        files.push(bytes);
    }
    let find = |added: &[Added], kind: Kind, word: &str| -> Option<u32> {
        let count = |k: Kind| added.iter().filter(|a| a.kind == k).count() as u32;
        if let Some(number) = word.strip_prefix('#') {
            let number = number.parse().ok();
            return number.filter(|n| *n < old.count(kind) + count(kind));
        }
        let own = match word.rsplit_once(':') {
            Some((of, name)) if self::key(of) == key => name,
            Some(_) => return None,
            None => word,
        };
        let mine = added.iter().find(|a| a.kind == kind && a.name == own);
        let id = mine.map(|a| a.id);
        id.or_else(|| old.find(kind, word).filter(|_| !word.contains(':')))
    };
    let first_file = old.file_count();
    let mut entries = Vec::new();
    let new = lines.iter().filter_map(|(at, l)| match l {
        Line::New { of, values, .. } => Some((at, of, values)),
        Line::Replace { .. } => None,
    });
    for (i, (at, of, values)) in new.enumerate() {
        let kind = added[i].kind;
        let needs = if kind == Kind::Bank {
            Kind::WaveArc
        } else {
            Kind::Bank
        };
        let of = of.iter().map(|w| {
            find(&added, needs, w).ok_or_else(|| format!("{LIST} line {at}: there is no {w}"))
        });
        let of = of.collect::<Result<Vec<u32>, _>>()?;
        let mut record = (first_file + i as u32).to_le_bytes().to_vec();
        match kind {
            Kind::Bank => {
                let slot = |k: usize| of.get(k).map_or(0xFFFF, |v| *v as u16);
                record.extend((0..4).flat_map(|k| slot(k).to_le_bytes()));
            }
            Kind::Seq => {
                record.extend((of[0] as u16).to_le_bytes());
                record.extend(values);
                record.extend([0; 2]);
            }
            _ => {}
        }
        entries.push(Entry {
            kind,
            name: format!("{key}:{}", added[i].name),
            record,
        });
    }

    // Whole files first, then single waves on top of them.
    let mut wrong = Vec::new();
    let mut replaced: BTreeMap<(u8, u32), Vec<u8>> = BTreeMap::new();
    for waves in [false, true] {
        for (at, line) in &lines {
            let Line::Replace {
                kind,
                wave,
                of,
                file: from,
            } = line
            else {
                continue;
            };
            if wave.is_some() != waves {
                continue;
            }
            let take = || -> Result<(u32, Vec<u8>), String> {
                let id = match of.strip_prefix('#') {
                    Some(n) => n.parse().ok().filter(|n| *n < old.count(*kind)),
                    None => old.find(*kind, of),
                };
                let id = id.ok_or_else(|| format!("the game has no {of}"))?;
                let game = match kind {
                    Kind::Seq => old.seq_file(id),
                    Kind::Bank => old.bank_file(id),
                    _ => old.wave_archive_file(id),
                };
                let game = game.ok_or_else(|| format!("{of} is empty in the game"))?;
                let mut bytes = file(from)?;
                if let Some(wave) = wave {
                    let whole = replaced.get(&(*kind as u8, id)).map_or(game, |b| b);
                    let record = wave_of(&bytes).ok_or_else(|| format!("{from} is not a wave"))?;
                    bytes = swar_replace(whole, *wave, record)
                        .map_err(|_| format!("{of} has no wave {wave}"))?;
                } else if !of_kind(&bytes, *kind) {
                    return Err(format!("{from} is not a file of that kind"));
                }
                let cry = *kind == Kind::WaveArc && (1..=LAST_CRY).contains(&id);
                if cry && bytes.len() > CRY_BYTES {
                    return Err(format!("a cry has {CRY_BYTES} bytes at most"));
                }
                Ok((id, bytes))
            };
            match take() {
                Ok((id, bytes)) => {
                    replaced.insert((*kind as u8, id), bytes);
                }
                Err(e) => wrong.push(format!("line {at}: {e}")),
            }
        }
    }
    let first_replaced = first_file as usize + files.len();
    let ids: Vec<_> = replaced.keys().copied().collect();
    files.extend(replaced.into_values());
    let mut bytes = append(old.bytes(), &files, &entries).map_err(bad)?;
    let info = rd32(&bytes, 0x18).map_err(bad)?;
    for (i, (kind, id)) in ids.iter().enumerate() {
        let table = rd32(&bytes, info + 8 + *kind as usize * 4).map_err(bad)?;
        let record = info + rd32(&bytes, info + table + 4 + *id as usize * 4).map_err(bad)?;
        // A wave archive's has flags in the top byte.
        let flags = rd32(&bytes, record).map_err(bad)?
            & if *kind == Kind::WaveArc as u8 {
                0xFF00_0000
            } else {
                0
            };
        put32(&mut bytes, record, flags | (first_replaced + i));
    }
    let new = Sdat::parse(bytes).map_err(|e| e.to_string())?;

    // Sound effects play out of their player's own memory.
    let size = |file: Option<&[u8]>| cost(file.map_or(0, <[u8]>::len));
    let mut large = Vec::new();
    let mut named = BTreeMap::new();
    for id in 0..new.count(Kind::Seq) {
        let mine = id >= old.count(Kind::Seq);
        let Some(seq) = new.seq_record(id) else {
            continue;
        };
        let bank = new.bank_record(seq.bank.into());
        let waves: Vec<u32> = bank.map_or(vec![], |b| {
            let used = b.wave_arcs.into_iter().filter(|w| *w != 0xFFFF);
            used.map(u32::from).collect()
        });
        let new_file = |kind: Kind, id: u32| ids.contains(&(kind as u8, id));
        let touched = mine
            || new_file(Kind::Seq, id)
            || new_file(Kind::Bank, seq.bank.into())
            || waves.iter().any(|w| new_file(Kind::WaveArc, *w));
        let heap = new
            .player_record(seq.player.into())
            .map_or(0, |p| p.heap_size as usize);
        let name = new.name(Kind::Seq, id).unwrap_or_default().to_owned();
        if touched && heap != 0 {
            let need = PLAYER_HEAD
                + size(new.seq_file(id))
                + size(new.bank_file(seq.bank.into()))
                + waves
                    .iter()
                    .map(|w| size(new.wave_archive_file(*w)))
                    .sum::<usize>();
            if need > heap {
                large.push(name.clone());
            }
        }
        if mine {
            named.insert(name, id);
        }
    }
    Ok(Merged {
        bytes: new.bytes().to_vec(),
        named,
        wrong,
        large,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::SOUND_ARCHIVE;
    use crate::rom::Rom;

    #[test]
    fn lines() {
        let read = |l: &str| read_line(&words(l));
        assert_eq!(words("replace bank #1351 = a.sbnk # softer").len(), 5);
        assert!(words("  # replace").is_empty());
        assert!(read("replace wave WAVE_SE:0 = a.swav").is_ok());
        assert!(read("replace wave WAVE_SE = a.swav").is_err());
        assert!(read("seq zap = a.sseq bank=#12 volume=128").is_err());
        assert!(read("bank zap = a.sbnk").is_err());
        assert_eq!(key("Fairy Type"), "Fairy_Type");
        assert_eq!(plain("Fairy Type:zap"), "Fairy_Type:zap");
    }

    #[test]
    fn new_and_replaced_sounds_land_where_the_game_looks() {
        let Some(rom) = std::env::var_os("KENON_ROM") else {
            return;
        };
        let rom = Rom::open(rom.as_ref()).unwrap();
        let old = Sdat::parse(rom.file(SOUND_ARCHIVE).unwrap()).unwrap();
        let folder = tempfile::tempdir().unwrap();
        let write =
            |name: &str, bytes: &[u8]| std::fs::write(folder.path().join(name), bytes).unwrap();
        // The game's own files, under other numbers.
        let seq = old.find(Kind::Seq, "SEQ_SE_DECIDE1").unwrap_or(1351);
        let bank = old.seq_record(seq).unwrap().bank.into();
        let waves = old.bank_record(bank).unwrap().wave_arcs[0].into();
        write("a.sseq", old.seq_file(seq).unwrap());
        write("a.sbnk", old.bank_file(bank).unwrap());
        write("a.swar", old.wave_archive_file(waves).unwrap());
        write("cry.swar", old.wave_archive_file(25).unwrap());
        write(
            LIST,
            b"seq zap = a.sseq bank=zap player=2 volume=90\n\
              bank zap = a.sbnk wavarc=zap\n\
              wavarc zap = a.swar\n\
              replace wavarc #1 = cry.swar\n\
              replace seq #99999 = a.sseq\n",
        );
        let m = merge(&old, folder.path(), "My mod").unwrap();
        let new = Sdat::parse(m.bytes).unwrap();
        let id = m.named["My_mod:zap"];
        assert_eq!(id, old.count(Kind::Seq));
        let s = new.seq_record(id).unwrap();
        assert_eq!((s.volume, s.player), (90, 2));
        assert_eq!(new.seq_file(id), old.seq_file(seq));
        assert_eq!(new.bank_file(s.bank.into()), old.bank_file(bank));
        let of = new.bank_record(s.bank.into()).unwrap().wave_arcs;
        assert_eq!(of[1..], [0xFFFF; 3]);
        assert_eq!(
            new.wave_archive_file(of[0].into()),
            old.wave_archive_file(waves)
        );
        // One cry changed, and the other entries are what they were.
        assert_eq!(new.wave_archive_file(1), old.wave_archive_file(25));
        for i in 2..old.count(Kind::WaveArc) {
            assert!(new.wave_archive_file(i) == old.wave_archive_file(i), "{i}");
        }
        assert_eq!(m.wrong, ["line 5: the game has no #99999"]);
        assert!(m.large.is_empty());
    }
}
