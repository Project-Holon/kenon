//! kenon's core: every game file format and the data folder rules.
//!
//! This crate has no Tauri dependency, so tests and command-line tools can
//! use it directly. The front end never parses game formats; it asks the
//! app, and the app asks this crate.

pub mod addresses;
pub mod arm;
pub mod audio_import;
pub mod balls;
pub mod battle;
pub mod battle_places;
pub mod battle_terrains;
pub mod blank_sprite;
pub mod blz_pack;
pub mod bridge;
pub mod catalog;
pub mod changes;
pub mod characters;
pub mod code;
pub mod codemod;
pub mod codenames;
pub mod codeview;
pub mod content;
pub mod cries;
pub mod data_root;
pub mod dex_search;
pub mod effect_pictures;
pub mod effscript;
pub mod evolutions;
pub mod fielditems;
pub mod fieldscript;
pub mod flipbook;
pub mod followers;
pub mod footprints;
pub mod g3d;
pub mod gimmicks;
pub mod grid;
pub mod handlers;
pub mod history;
pub mod import;
pub mod item_heal;
pub mod machines;
// (Set here: the text of maprender and its files is part of the key of the
// baked battle maps, so an edit there makes every export bake them again.)
pub mod finds;
pub mod hackcode;
#[allow(clippy::needless_range_loop)]
pub mod maprender;
mod meshbuild;
pub mod meshcopy;
pub mod meshedit;
pub mod meshexport;
pub mod meshimport;
pub mod min_eidos;
pub mod move_anims;
pub mod move_kinds;
pub mod nanr;
pub mod newmap;
pub mod nftr;
pub mod nsbmd;
pub mod nsbmd_write;
pub mod overworld;
pub mod pair;
pub mod particle_limits;
pub mod preview;
pub mod project;
pub mod props;
pub mod reference;
pub mod regional_dex;
pub mod rig;
pub(crate) mod romblock;
mod romcode;
mod romdex;
mod romeffects;
pub mod romexport;
mod romforms;
mod romgimmicks;
pub mod romhack;
pub mod rommods;
pub mod romoptions;
mod romrules;
mod romsave;
mod romsheets;
pub mod romstarters;
mod romtables;
mod romtypes;
pub mod scriptcode;
pub mod scriptfiles;
pub mod scriptflow;
pub mod scripthelp;
pub mod scriptnames;
pub mod scripts;
pub mod scripttext;
pub mod scripttree;
pub mod scriptview;
pub mod sdat;
pub mod shops;
pub mod sound_add;
mod sound_files;
pub mod source;
pub mod spa;
pub mod species_abilities;
pub mod species_add;
pub mod starters;
pub mod tables;
pub mod template_pictures;
pub mod templates;
pub mod terrain;
pub mod test_options;
pub mod texedit;
pub mod texsets;
pub mod text_from;
pub mod thumb;
pub mod trainer_add;
pub mod trainer_mons;
pub mod trainer_music;
pub mod trainer_picture;
pub mod trainer_text;
pub mod translations;
pub mod type_items;
pub mod type_pictures;
pub mod types;
pub mod wild_forms;
pub mod world;
pub mod zonemap;

// Mod folders without game data live in morphe (eidos-mod).
pub use eidos_mod::{modcode, modopts, package};

// The cartridge reader and the 2D formats live in morphe's `nds` crate.
pub use nds::{blz, image, lz, msg, narc, ncer, ncgr, nclr, nitro, nscr, rom};
