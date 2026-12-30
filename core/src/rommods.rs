//! A mod's own code in an exported ROM. The mod's C is compiled for the DS
//! with the Zig that builds its `mod.wasm`, and linked with what gives the
//! mod the calls of `eidos_wasm.h` (core/rom/mods/, compiled beforehand by
//! tools/rom-code.py into `rom_mods.json`).
//!
//! The code stands at a fixed address in the block (`crate::romblock`), which
//! is known only when the size is: so it is linked twice.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use serde::Deserialize;

use crate::codemod::{self, BuildSeverity, INCLUDE_DIR, SRC_DIR};
use crate::modcode;
use crate::project::Project;
use crate::romblock::{self, unhex};
use crate::scriptcode;

/// The compiler, and the folder for what it keeps between builds.
#[derive(Clone, Copy)]
pub struct Compiler<'a> {
    pub zig: &'a Path,
    pub cache: &'a Path,
}

#[derive(Deserialize)]
struct Mods {
    /// The calls that have nothing to work with in a ROM.
    fails: BTreeSet<String>,
    objects: BTreeMap<String, String>,
}

fn mods() -> &'static Mods {
    static ALL: OnceLock<Mods> = OnceLock::new();
    ALL.get_or_init(|| serde_json::from_str(include_str!("rom_mods.json")).expect("rom_mods.json"))
}

/// The DS's processor, and code as tools/rom-code.py makes it.
const FLAGS: [&str; 13] = [
    "cc",
    "-target",
    "thumb-freestanding-eabi",
    "-mcpu=arm946e_s",
    "-mthumb",
    "-Os",
    "-fsigned-char",
    "-fno-short-enums",
    "-ffunction-sections",
    "-fdata-sections",
    "-ffreestanding",
    "-fno-builtin",
    "-w",
];
/// What a mod's own allocator is called: the ROM's, over the game's heap,
/// takes its place.
const ALLOCATOR: [&str; 6] = [
    "malloc",
    "calloc",
    "realloc",
    "free",
    "mod_alloc",
    "mod_free",
];
/// Where the DS's fast memory ends.
const FAST_END: u32 = 0x0200_0000;
/// Any address in the main memory gives the size.
const SOMEWHERE: u32 = 0x0230_0000;

/// A mod's code, ready to be linked at an address.
pub(crate) struct ModCode {
    root: PathBuf,
    zig: PathBuf,
    cache: PathBuf,
    /// What is linked.
    dir: tempfile::TempDir,
    /// The first free byte of the fast memory, and the sections there: the
    /// biggest of the mod's tables that start empty.
    fast: (u32, Vec<String>),
    /// Bytes it takes in the main memory.
    pub size: usize,
    /// The calls it makes, without `eidos_`.
    pub calls: BTreeSet<String>,
}

/// Whether the project has code to compile.
pub(crate) fn has_code(project: &Project) -> bool {
    !codemod::c_files(&project.root).is_empty()
}

/// The name each setting and table has in the ROM's own tables.
pub(crate) type Names = [(String, u32)];

impl ModCode {
    pub(crate) fn build(
        project: &Project,
        game: &str,
        compiler: Compiler,
        settings: &Names,
        tables: &Names,
    ) -> Result<Self, String> {
        let words = |e: std::io::Error| format!("The mod's code: {e}");
        let root = project.root.clone();
        let dir = tempfile::tempdir().map_err(words)?;
        for (name, bytes) in &mods().objects {
            fs::write(dir.path().join(format!("{name}.o")), unhex(bytes)).map_err(words)?;
        }
        let namespace = scriptcode::namespace(&modcode::read_settings(&root).map_err(words)?);
        let mut own = format!("const char kenon_mod_name[] = \"{namespace}\";\n");
        own.push_str("struct Name { const char *name; unsigned value; };\n");
        for (list, rows) in [("settings", settings), ("tables", tables)] {
            let _ = writeln!(own, "const struct Name kenon_mod_{list}[] = {{");
            for (name, value) in rows {
                // Keys have letters, digits, `_`, `-` and `.` only.
                let _ = writeln!(own, "{{\"{name}\", {value}u}},");
            }
            own.push_str("{0, 0}};\n");
        }
        fs::write(dir.path().join("names.c"), own).map_err(words)?;
        let mut game_names = ".syntax unified\n".to_string();
        for (name, (at, code)) in romblock::for_mods(game)? {
            let kind = if *code { "function" } else { "object" };
            let _ = writeln!(
                game_names,
                ".globl kenon_{name}\n.type kenon_{name}, %{kind}\n.set kenon_{name}, {at}"
            );
        }
        fs::write(dir.path().join("game.s"), game_names).map_err(words)?;

        let mut made = ModCode {
            root,
            zig: compiler.zig.into(),
            cache: compiler.cache.into(),
            dir,
            fast: (romblock::fast(game)?, Vec::new()),
            size: 0,
            calls: BTreeSet::new(),
        };
        made.compile()?;
        let (_, names) = made.at(SOMEWHERE)?;
        made.fast.1 = made.fast_tables(&names)?;
        let (image, _) = made.at(SOMEWHERE)?;
        made.size = image.len();
        let calls = names.iter().filter_map(|n| n.strip_prefix("eidos_"));
        made.calls = calls
            .filter(|n| !n.starts_with("mod_st"))
            .map(Into::into)
            .collect();
        Ok(made)
    }

    /// The calls it makes that do nothing in a ROM.
    pub(crate) fn missing(&self) -> Vec<&str> {
        let missing = self.calls.intersection(&mods().fails);
        missing.map(String::as_str).collect()
    }

    /// Whether it keeps numbers in the save.
    pub(crate) fn keeps(&self) -> bool {
        self.calls.contains("state_store") || self.calls.contains("setting_get")
    }

    /// Its bytes for an address. The first are `struct Mods` (core/rom/mods.h).
    pub(crate) fn link(&self, at: u32) -> Result<Vec<u8>, String> {
        let (image, _) = self.at(at)?;
        if image.len() > self.size {
            return Err("The mod's code changed its size with its address.".into());
        }
        Ok(image)
    }

    /// The mod's own files as one object, `mod.o`.
    fn compile(&self) -> Result<(), String> {
        let words = |e: std::io::Error| format!("The mod's code: {e}");
        let object = self.dir.path().join("mod.o");
        // The mod's own steps back for the ROM's, and is not built into the
        // functions that call it.
        let weak = self.dir.path().join("weak.h");
        let lines = ALLOCATOR.map(|name| format!("#pragma weak {name}\n"));
        fs::write(&weak, lines.concat()).map_err(words)?;
        self.zig(|run| {
            run.arg("-include")
                .arg(&weak)
                .arg(format!("-I{INCLUDE_DIR}"))
                .arg(format!("-I{SRC_DIR}"))
                .arg("-r")
                .args(codemod::c_files(&self.root))
                .arg("-o")
                .arg(&object)
        })
    }

    /// The sections of `mod.o` for the fast memory, the biggest first as long
    /// as they fit. `used` are the names the linker kept.
    fn fast_tables(&self, used: &BTreeSet<String>) -> Result<Vec<String>, String> {
        let elf = fs::read(self.dir.path().join("mod.o")).map_err(|e| e.to_string())?;
        let mut tables = empty_sections(&elf).ok_or("Zig's file for the DS does not read.")?;
        tables.retain(|(_, name)| {
            let own = name.strip_prefix(".bss.");
            own.is_some_and(|name| used.contains(name))
        });
        tables.sort_by(|a, b| b.cmp(a));
        let mut room = FAST_END - self.fast.0 - 8;
        let fits = tables.into_iter().filter(|(size, _)| {
            let fits = *size <= room;
            room -= if fits { *size } else { 0 };
            fits
        });
        Ok(fits.map(|(_, name)| name).collect())
    }

    /// The bytes, and the names of what is in.
    fn at(&self, at: u32) -> Result<(Vec<u8>, BTreeSet<String>), String> {
        let words = |e: std::io::Error| format!("The mod's code: {e}");
        let own = |name: &str| self.dir.path().join(name);
        let (script, out) = (own("link.ld"), own("out.elf"));
        let (fast, tables) = &self.fast;
        let tables: String = tables.iter().map(|name| format!("*({name}) ")).collect();
        fs::write(
            &script,
            format!(
                "ENTRY(kenon_mods) kenon_mod_fast = {fast:#x}; SECTIONS {{ . = {fast:#x}; .fast (NOLOAD) : ALIGN(8) {{ {tables}}} \
                 . = {at:#x}; .all : {{ \
                 KEEP(*(.rodata.kenon_mods)) *(.rodata*) *(.text*) *(.data*) *(.bss* COMMON) }} \
                 /DISCARD/ : {{ *(.ARM.*) *(.comment) *(.note*) }} }}"
            ),
        )
        .map_err(words)?;
        self.zig(|run| {
            run.args(["-g1", "-nostartfiles", "-Wl,--gc-sections", "-T"])
                .arg(&script)
                .args([own("mod.o"), own("names.c"), own("game.s")])
                .args(mods().objects.keys().map(|n| own(&format!("{n}.o"))))
                .arg("-o")
                .arg(&out)
        })?;
        let elf = fs::read(&out).map_err(words)?;
        read_elf(&elf, at).ok_or_else(|| "Zig's file for the DS does not read.".into())
    }

    /// Runs the compiler in the project's folder.
    fn zig(&self, arguments: impl FnOnce(&mut Command) -> &mut Command) -> Result<(), String> {
        let mut run = codemod::command(&self.zig);
        arguments(run.args(FLAGS))
            .current_dir(&self.root)
            .env("ZIG_GLOBAL_CACHE_DIR", &self.cache)
            .env("ZIG_LOCAL_CACHE_DIR", &self.cache);
        fs::create_dir_all(&self.cache).map_err(|e| e.to_string())?;
        let done = run
            .output()
            .map_err(|e| format!("Zig does not start: {e}"))?;
        if !done.status.success() {
            let log = String::from_utf8_lossy(&done.stderr);
            let found = codemod::parse_diagnostics(&log, &self.root);
            let first = found.iter().find(|d| d.severity == BuildSeverity::Error);
            return Err(match first {
                Some(d) if !d.file.is_empty() => {
                    format!("The mod's code, {}, line {}: {}", d.file, d.line, d.message)
                }
                Some(d) => format!("The mod's code: {}", d.message),
                None => format!("The mod's code does not build for the DS: {log}"),
            });
        }
        Ok(())
    }
}

/// The memory from `at` on, and the names of the functions and variables.
fn read_elf(elf: &[u8], at: u32) -> Option<(Vec<u8>, BTreeSet<String>)> {
    let half = |i: usize| Some(u16::from_le_bytes(elf.get(i..i + 2)?.try_into().ok()?) as usize);
    let word = |i: usize| Some(u32::from_le_bytes(elf.get(i..i + 4)?.try_into().ok()?));
    let programs = word(28)? as usize;
    let mut image = None;
    for i in 0..half(44)? {
        let h = programs + i * 32;
        if word(h)? == 1 && word(h + 8)? == at {
            let (from, filed, whole) = (word(h + 4)?, word(h + 16)?, word(h + 20)?);
            let mut bytes = elf.get(from as usize..)?.get(..filed as usize)?.to_vec();
            bytes.resize(whole as usize, 0);
            image = Some(bytes);
        }
    }
    let names = symbols(elf)?.into_iter();
    let own = names.filter(|(at, _)| elf[at + 12] & 15 <= 2 && half(at + 14) != Some(0));
    Some((image?, own.map(|(_, name)| name).collect()))
}

/// Where each symbol of an ELF file is written, and its name.
fn symbols(elf: &[u8]) -> Option<Vec<(usize, String)>> {
    let half = |i: usize| Some(u16::from_le_bytes(elf.get(i..i + 2)?.try_into().ok()?) as usize);
    let word = |i: usize| Some(u32::from_le_bytes(elf.get(i..i + 4)?.try_into().ok()?) as usize);
    let sections = word(32)?;
    let mut all = Vec::new();
    for h in (0..half(48)?).map(|i| sections + i * 40) {
        if word(h + 4)? != 2 {
            continue;
        }
        let texts = word(sections + word(h + 24)? * 40 + 16)?;
        let (from, size) = (word(h + 16)?, word(h + 20)?);
        elf.get(from..from + size)?;
        for symbol in (from..from + size).step_by(16) {
            let name = elf
                .get(texts + word(symbol)?..)?
                .split(|b| *b == 0)
                .next()?;
            all.push((symbol, String::from_utf8_lossy(name).into_owned()));
        }
    }
    Some(all)
}

/// The sections of an ELF file that start as zeros: size with the space
/// before the next one, and name.
fn empty_sections(elf: &[u8]) -> Option<Vec<(u32, String)>> {
    let word = |i: usize| Some(u32::from_le_bytes(elf.get(i..i + 4)?.try_into().ok()?));
    let half = |i: usize| Some(u16::from_le_bytes(elf.get(i..i + 2)?.try_into().ok()?) as usize);
    let section = |i: usize| Some(word(32)? as usize + i * 40);
    let texts = word(section(half(50)?)? + 16)? as usize;
    let mut all = Vec::new();
    for i in 0..half(48)? {
        let h = section(i)?;
        if word(h + 4)? == 8 {
            let name = elf
                .get(texts + word(h)? as usize..)?
                .split(|b| *b == 0)
                .next()?;
            let size = word(h + 20)?.checked_add(7)? & !7;
            all.push((size, String::from_utf8_lossy(name).into_owned()));
        }
    }
    Some(all)
}
