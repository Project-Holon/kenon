//! Ready-made entries for a mod: types, abilities, moves and Pokemon of the
//! later games, in lists kept outside kenon (a template file).
//!
//! A template's entries name each other by key ("moonblast") and the game's
//! by number. Adding some of them to a mod gives each a free number there,
//! through the same functions the pages use, and brings along the types,
//! abilities and moves they name. The numbers are kept in a file of the
//! mod folder, so the same entry is never added twice; an entry the mod
//! already has under the same name is used as it is.
//!
//! A template is data from elsewhere: it holds no code, no rules and no
//! paths, and everything it says goes through the checks of the pages.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::bridge::{Bridge, Error, Member};
use crate::project::{Project, LANGUAGES};
use crate::template_pictures::FOOTPRINT;
use crate::{
    catalog, content, followers, gimmicks, handlers, machines, species_add, tables, translations,
    types,
};

/// The version of the file's format this kenon reads.
pub const FORMAT: u32 = 1;
/// The mod's own numbers of the entries it has from templates. The name is
/// one that packages leave out.
const NOTES: &str = "~templates.kenon";

/// The most rules an entry's battle code has.
const RULES: usize = 16;

type Text = BTreeMap<String, String>;

/// An entry another one names: the game's by number, the template's by key.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Ref {
    Game(usize),
    Key(String),
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TypeEntry {
    pub key: String,
    pub name: Text,
    /// Its moves against each type it does not do normal damage to: 0, 2, 8.
    pub attack: BTreeMap<String, u8>,
    /// Each type's moves against it.
    pub defend: BTreeMap<String, u8>,
    pub color: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    pub key: String,
    /// Its number, the same in every mod.
    pub id: usize,
    pub name: Text,
    pub text: Text,
    /// The game's entry it starts as a copy of.
    pub like: usize,
    pub values: HashMap<String, i64>,
    pub refs: BTreeMap<String, Ref>,
    pub kinds: Vec<String>,
    /// What it does in battle, as eidos writes it; `{key}` is an entry.
    pub effect: Option<String>,
    /// Which of its pictures the template has (crate::template_pictures).
    pub pictures: Vec<String>,
    /// The rules of its battle code (an `effect` with a `code` part): the
    /// lines after the rule's name, `{key}` as in `effect`.
    pub rules: Vec<String>,
    /// Lines of eidos's own tables its battle code needs ("weathers",
    /// "battle_text"). One that is there already, for another entry, stays.
    pub tables: Vec<Line>,
    /// A move's own animation, as text (crate::effscript). None: the one of
    /// the move it starts as.
    pub animation: Option<String>,
    /// What it should do and no effect of eidos does yet.
    pub todo: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Evolution {
    pub species: Ref,
    /// One of the game's own ways to evolve.
    pub method: Option<i64>,
    pub param: Option<Ref>,
    /// Or a line of eidos's evolutions table, after the target.
    pub when: Option<String>,
    /// Or neither: what it asks for.
    pub todo: Option<String>,
    /// An easier way, used only when the modder asks for it: words of
    /// eidos's evolutions table.
    #[serde(default)]
    pub easy: Option<String>,
}

/// An evolution from or into one form of a Pokemon.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FormEvolution {
    pub from: Ref,
    /// A form of the template; none: the Pokemon as it is.
    #[serde(default)]
    pub from_form: Option<String>,
    pub to: Ref,
    #[serde(default)]
    pub to_form: Option<String>,
    /// Words of eidos's evolutions table.
    #[serde(default)]
    pub when: Option<String>,
    #[serde(default)]
    pub todo: Option<String>,
    #[serde(default)]
    pub easy: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Species {
    #[serde(flatten)]
    pub entry: Entry,
    pub number: usize,
    pub kind: Text,
    pub level: Vec<(Ref, i64)>,
    /// Moves it learns from a TM, an HM or a tutor, when there is one.
    pub machine: Vec<Ref>,
    pub egg: Vec<Ref>,
    pub from: Option<Evolution>,
}

/// A form of a Pokemon of the game or the template. Picking a Pokemon's
/// forms takes all of them: a form's number is its place among them.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Form {
    /// `id` is the first number of the Pokemon's forms.
    #[serde(flatten)]
    pub entry: Entry,
    pub species: Ref,
    /// "mega", "gmax", "region" or "form".
    pub kind: String,
    /// Its own level-up moves and TMs; none: the Pokemon's.
    #[serde(default)]
    pub level: Vec<(Ref, i64)>,
    #[serde(default)]
    pub machine: Vec<Ref>,
    /// The item, or the move, it Mega Evolves with.
    #[serde(default)]
    pub item: Option<Ref>,
    #[serde(default, rename = "move")]
    pub mv: Option<Ref>,
    /// A Gigantamax form's own move, in place of the Max Move of its type.
    #[serde(default)]
    pub gmax: Option<GMax>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GMax {
    #[serde(rename = "type")]
    pub ty: Ref,
    #[serde(rename = "move")]
    pub mv: Ref,
}

/// A line of one of eidos's gimmick tables, `{key}` an entry and `{key@}` a
/// form (`<species>.<form>`). It goes in the mod once all it names is there.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Line {
    /// "z_moves", "max_moves", "gimmick_items", or "tera": the line names the
    /// item that turns Terastallization on.
    pub table: String,
    pub line: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Chart {
    pub name: String,
    /// Attacking type, defending type, 0 / 2 / 4 / 8.
    pub cells: Vec<(usize, usize, u8)>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Template {
    pub format: u32,
    pub id: String,
    pub name: String,
    pub types: Vec<TypeEntry>,
    /// A change to the game's own type chart, offered on its own.
    pub chart: Option<Chart>,
    pub items: Vec<Entry>,
    pub abilities: Vec<Entry>,
    pub moves: Vec<Entry>,
    pub species: Vec<Species>,
    pub forms: Vec<Form>,
    /// In the order eidos is to try them.
    pub evolutions: Vec<FormEvolution>,
    /// Walking sprites for Pokemon of the game that have none, in the
    /// template's `walking` pictures.
    pub walking: Vec<followers::Key>,
    pub lines: Vec<Line>,
    /// Optional Gen 1-5 updates for the game's own Pokemon and moves in this
    /// pack's generation. Kept inside format 1 so older kenon versions ignore it.
    pub updates: GameUpdates,
}

/// Optional updates to the game's own Gen 1-5 Pokemon and moves.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GameUpdates {
    /// Gen 1-5 Pokemon whose types changed (species 1..=649).
    pub species_types: Vec<SpeciesTypeUpdate>,
    /// Gen 1-5 moves whose type changed (move 1..=559).
    pub move_types: Vec<MoveTypeUpdate>,
    /// Gen 1-5 Pokemon whose level-up, TM/HM, or egg movesets changed.
    pub movesets: Vec<MovesetUpdate>,
    /// Gen 1-5 Pokemon whose evolution conditions changed (e.g. Gen 8 stone
    /// evolutions for Leafeon, Glaceon, Magnezone, Probopass).
    pub evolutions: Vec<FormEvolution>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeciesTypeUpdate {
    pub species: usize,
    pub type1: Ref,
    pub type2: Ref,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MoveTypeUpdate {
    #[serde(rename = "move")]
    pub mv: usize,
    #[serde(rename = "type")]
    pub ty: Ref,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MovesetUpdate {
    pub species: usize,
    #[serde(default)]
    pub level: Vec<(Ref, i64)>,
    #[serde(default)]
    pub machine: Vec<Ref>,
    #[serde(default)]
    pub egg: Vec<Ref>,
}

impl Template {
    pub fn parse(bytes: &[u8]) -> Result<Self, Error> {
        let t: Template =
            serde_json::from_slice(bytes).map_err(|e| Error::Format(format!("template: {e}")))?;
        if t.format != FORMAT {
            return Err(Error::Format(format!(
                "this template has format {}; this kenon reads format {FORMAT}",
                t.format
            )));
        }
        t.check()?;
        Ok(t)
    }

    /// Refuses a file whose words could be more than names: keys become file
    /// names, and lines of the mod's files are made from the rest.
    fn check(&self) -> Result<(), Error> {
        let bad = |what: &str| Error::Format(format!("template: {what}"));
        let key = |k: &str| {
            !k.is_empty()
                && k.len() < 60
                && k.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        };
        let line = |s: &str| !s.contains(['\n', '\r']);
        let texts = |t: &Text| t.iter().all(|(l, s)| key(l) && line(s));
        let entries = self
            .items
            .iter()
            .chain(&self.abilities)
            .chain(&self.moves)
            .chain(self.species.iter().map(|s| &s.entry))
            .chain(self.forms.iter().map(|f| &f.entry));
        for e in entries {
            if !key(&e.key) {
                return Err(bad(&format!("{:?} is not a key", e.key)));
            }
            let fits = texts(&e.name)
                && texts(&e.text)
                && e.effect.as_deref().is_none_or(line)
                && e.rules.len() <= RULES
                && e.tables.iter().all(|l| {
                    ["weathers", "battle_text"].contains(&l.table.as_str())
                        && line(&l.line)
                        && l.line.contains('=')
                })
                && e.pictures.iter().all(|p| {
                    [
                        crate::template_pictures::CRY,
                        crate::template_pictures::FOOTPRINT,
                    ]
                    .contains(&p.as_str())
                        || crate::template_pictures::FILES.contains(&p.as_str())
                });
            if !fits {
                return Err(bad(&format!("{} has a line kenon does not take", e.key)));
            }
            if let Some(Err(why)) = e.animation.as_deref().map(crate::effscript::assemble) {
                return Err(bad(&format!("the animation of {}: {why}", e.key)));
            }
        }
        let fits = self.types.iter().all(|t| key(&t.key) && texts(&t.name))
            && self.lines.iter().all(|l| line(&l.line))
            && self.species.iter().all(|s| {
                texts(&s.kind)
                    && s.from.as_ref().is_none_or(|f| {
                        f.when.as_deref().is_none_or(line) && f.easy.as_deref().is_none_or(line)
                    })
            })
            && self
                .evolutions
                .iter()
                .all(|e| e.when.as_deref().is_none_or(line) && e.easy.as_deref().is_none_or(line));
        if fits {
            Ok(())
        } else {
            Err(bad("a line kenon does not take"))
        }
    }

    /// A list's keys and English names, in the template's order.
    fn order(&self, kind: Kind) -> Vec<(&str, &str)> {
        fn pair<'a>(k: &'a str, n: &'a Text) -> (&'a str, &'a str) {
            (k, n.get("en").map_or("", String::as_str))
        }
        match kind {
            Kind::Types => self.types.iter().map(|e| pair(&e.key, &e.name)).collect(),
            Kind::Items => self.items.iter().map(|e| pair(&e.key, &e.name)).collect(),
            Kind::Abilities => self
                .abilities
                .iter()
                .map(|e| pair(&e.key, &e.name))
                .collect(),
            Kind::Moves => self.moves.iter().map(|e| pair(&e.key, &e.name)).collect(),
            Kind::Species => self
                .species
                .iter()
                .map(|e| pair(&e.entry.key, &e.entry.name))
                .collect(),
        }
    }

    /// A list's fixed numbers. Types have none: they are one run.
    fn numbers(&self, kind: Kind) -> BTreeMap<&str, usize> {
        match kind {
            Kind::Types => BTreeMap::new(),
            Kind::Items => self.items.iter().map(|e| (e.key.as_str(), e.id)).collect(),
            Kind::Abilities => self
                .abilities
                .iter()
                .map(|e| (e.key.as_str(), e.id))
                .collect(),
            Kind::Moves => self.moves.iter().map(|e| (e.key.as_str(), e.id)).collect(),
            Kind::Species => self
                .species
                .iter()
                .map(|s| (s.entry.key.as_str(), s.entry.id))
                .collect(),
        }
    }

    fn names(&self, kind: Kind) -> BTreeMap<&str, &str> {
        self.order(kind).into_iter().collect()
    }
}

/// The lists of a template, in the order they are added.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Types,
    Items,
    Abilities,
    Moves,
    Species,
}

const KINDS: [Kind; 5] = [
    Kind::Types,
    Kind::Items,
    Kind::Abilities,
    Kind::Moves,
    Kind::Species,
];

impl Kind {
    /// The word of the notes file, and the table's id.
    fn table(self) -> &'static str {
        match self {
            Kind::Types => "types",
            Kind::Items => "items",
            Kind::Abilities => "abilities",
            Kind::Moves => "moves",
            Kind::Species => "species",
        }
    }
    fn label(self) -> &'static str {
        match self {
            Kind::Types => "types",
            Kind::Items => "items",
            Kind::Abilities => "abilities",
            Kind::Moves => "moves",
            Kind::Species => "Pokémon",
        }
    }
    fn name_bank(self) -> usize {
        match self {
            Kind::Types => 199,
            Kind::Items => 54,
            Kind::Abilities => 182,
            Kind::Moves => 203,
            Kind::Species => 70,
        }
    }
}

/// What to add: keys of each list, and the template's type chart change.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Picks {
    pub types: BTreeSet<String>,
    pub items: BTreeSet<String>,
    pub abilities: BTreeSet<String>,
    pub moves: BTreeSet<String>,
    pub species: BTreeSet<String>,
    /// Pokemon whose forms come too, by key or by the game's number.
    pub forms: BTreeSet<Ref>,
    pub chart: bool,
    /// Evolutions no device or single player can do get an easier way.
    pub easy: bool,
    /// The template's walking sprites for the game's own Pokemon.
    #[serde(default)]
    pub walking: bool,
    /// Update Gen 1-5 Pokemon and move types (e.g. Fairy) to this pack's generation.
    #[serde(default)]
    pub update_types: bool,
    /// Update Gen 1-5 Pokemon movesets (level-up, TMs, egg moves) to this pack's generation.
    #[serde(default)]
    pub update_movesets: bool,
    /// Update Gen 1-5 Pokemon evolution conditions (e.g. Gen 8+ stone evolutions).
    #[serde(default)]
    pub update_evolutions: bool,
    /// Write the entries the mod already has from a template again.
    pub update: bool,
    /// Entries of the mod's own, under the same name as a template's, that
    /// the template's take the place of: list and key.
    pub replace: BTreeSet<(Kind, String)>,
}

impl Picks {
    fn of(&self, kind: Kind) -> &BTreeSet<String> {
        match kind {
            Kind::Types => &self.types,
            Kind::Items => &self.items,
            Kind::Abilities => &self.abilities,
            Kind::Moves => &self.moves,
            Kind::Species => &self.species,
        }
    }
    fn of_mut(&mut self, kind: Kind) -> &mut BTreeSet<String> {
        match kind {
            Kind::Types => &mut self.types,
            Kind::Items => &mut self.items,
            Kind::Abilities => &mut self.abilities,
            Kind::Moves => &mut self.moves,
            Kind::Species => &mut self.species,
        }
    }
}

/// The entries a mod has from templates: list to key to number.
type Notes = BTreeMap<String, BTreeMap<String, usize>>;

fn notes_path(project: &Project) -> PathBuf {
    project.data.join(NOTES)
}

/// The mod's entries that came from templates: list to key to number.
pub fn notes(project: &Project) -> Notes {
    std::fs::read(notes_path(project))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn write_notes(project: &Project, n: &Notes) -> Result<(), Error> {
    let path = notes_path(project);
    let gone = |e: std::io::Error| Error::Missing(e.to_string());
    if n.values().all(BTreeMap::is_empty) {
        return match std::fs::remove_file(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(gone(e)),
            _ => Ok(()),
        };
    }
    let json = serde_json::to_vec_pretty(n).map_err(|e| Error::Format(e.to_string()))?;
    eidos_mod::manifest::write_atomic(&path, &json).map_err(gone)
}

/// Keeps the numbers of entries just added.
fn note(project: &Project, kind: Kind, new: &[(&str, &str, usize)]) -> Result<(), Error> {
    let mut all = notes(project);
    let list = all.entry(kind.table().into()).or_default();
    list.extend(new.iter().map(|(k, _, id)| (k.to_string(), *id)));
    write_notes(project, &all)
}

/// After an added entry is removed from `table`: it is no template's any
/// more. A removed type moves the later ones down one.
pub fn removed(project: &Project, table: &str, id: usize) -> Result<(), Error> {
    let mut all = notes(project);
    let Some(list) = all.get_mut(table) else {
        return Ok(());
    };
    let before = list.clone();
    // The rules of its battle code go with it.
    if let Some(kind) = handlers::kind_of(table) {
        let head = rule_head(kind, id);
        for key in list.iter().filter(|(_, v)| **v == id).map(|(k, _)| k) {
            for i in 0..RULES {
                let path = format!("rules/{}.rule", rule_word(key, i));
                let ours = std::fs::read_to_string(project.root.join(&path)).is_ok_and(|t| {
                    // (of an effect it leaves on a Pokemon or a side: its number)
                    let left = format!("event.id == {id} ");
                    t.lines().any(|l| {
                        l.trim_end() == head || l.contains("event.kind ==") && l.contains(&left)
                    })
                });
                if ours {
                    eidos_mod::modcode::delete_rule(&project.root, &path)
                        .map_err(|e| Error::Missing(e.to_string()))?;
                }
            }
        }
    }
    list.retain(|_, v| *v != id);
    if table == "types" {
        for v in list.values_mut().filter(|v| **v > id) {
            *v -= 1;
        }
    }
    if *list == before {
        return Ok(());
    }
    write_notes(project, &all)
}

/// What an add will do, before it writes anything.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub picks: Picks,
    /// New entries per list: (its name, how many, free numbers).
    pub new: Vec<(String, usize, usize)>,
    /// Names the mod already has, left as they are.
    pub there: Vec<String>,
    pub conflicts: Vec<Conflict>,
    /// How many walking sprites for the game's own Pokemon.
    pub walking: usize,
    /// How many Gen 1-5 Pokemon/move type updates will be applied.
    pub update_types: usize,
    /// How many Gen 1-5 Pokemon moveset updates will be applied.
    pub update_movesets: usize,
    /// How many Gen 1-5 evolution condition updates will be applied.
    pub update_evolutions: usize,
    /// Reasons it cannot be added.
    pub refused: Vec<String>,
}

/// A picked entry that meets one of the mod's own.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Conflict {
    pub kind: Kind,
    pub key: String,
    pub name: String,
    /// The mod's own entry it meets, and its name.
    pub number: usize,
    pub with: String,
    /// The two have the same name: the mod's own is used, or replaced.
    /// Otherwise its number is taken and it gets another.
    pub same_name: bool,
}

/// What an add did.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    /// How many walking sprites for the game's own Pokemon.
    pub walking: usize,
    /// How many Gen 1-5 Pokemon/move types were updated.
    pub updated_types: usize,
    /// How many Gen 1-5 Pokemon movesets were updated.
    pub updated_movesets: usize,
    /// How many Gen 1-5 evolution conditions were updated.
    pub updated_evolutions: usize,
    /// Entries added: (list, number, name).
    pub added: Vec<(Kind, usize, String)>,
    /// Forms added, by name.
    pub forms: Vec<String>,
    pub updated: Vec<String>,
    pub there: Vec<String>,
    /// Entries that could not have their number: the mod's differs from the
    /// other mods' with the same entry.
    pub moved: Vec<(Kind, String, usize)>,
    /// Entries whose effect is not there yet, or not all of it: name and
    /// what is missing.
    pub todo: Vec<(String, String)>,
    /// What could not be carried over, with the reason.
    pub notes: Vec<String>,
}

fn project_of(bridge: &Bridge) -> Result<&std::sync::Arc<Project>, Error> {
    bridge
        .project()
        .ok_or_else(|| Error::BadPath("no project is open: templates need a mod to go in".into()))
}

/// The entries a pick needs: the types, abilities and moves its entries name.
fn with_needs(t: &Template, picks: &Picks) -> Picks {
    let mut p = picks.clone();
    // A Pokemon that evolves from a form of another needs that form, and a
    // form's evolutions need what they name.
    for e in &t.evolutions {
        let to = match (&e.to, &e.to_form) {
            (Ref::Key(k), None) => picks.species.contains(k),
            (r, _) => picks.forms.contains(r),
        };
        if !to {
            continue;
        }
        if e.from_form.is_some() && e.to_form.is_none() {
            p.forms.insert(e.from.clone());
        }
        let way = if p.easy {
            e.easy.as_ref().or(e.when.as_ref())
        } else {
            e.when.as_ref()
        };
        for (kind, key) in way.iter().flat_map(|w| effect_keys(t, w)) {
            p.of_mut(kind).insert(key);
        }
    }
    let first = p.forms.clone();
    for f in t.forms.iter().filter(|f| first.contains(&f.species)) {
        if let Ref::Key(k) = &f.species {
            p.species.insert(k.clone());
        }
        let mut need = |kind: Kind, r: &Ref| {
            if let Ref::Key(k) = r {
                p.of_mut(kind).insert(k.clone());
            }
        };
        for (name, r) in &f.entry.refs {
            need(ref_kind(name), r);
        }
        for r in f
            .level
            .iter()
            .map(|(r, _)| r)
            .chain(&f.machine)
            .chain(&f.mv)
        {
            need(Kind::Moves, r);
        }
        if let Some(r) = &f.item {
            need(Kind::Items, r);
        }
        if let Some(g) = &f.gmax {
            need(Kind::Types, &g.ty);
            need(Kind::Moves, &g.mv);
        }
    }
    // An item that a gimmick line names brings the line's moves. Dynamax
    // needs a Max Move of every type.
    let dynamax = p.items.contains("dynamax-band")
        || t.forms
            .iter()
            .any(|f| f.gmax.is_some() && first.contains(&f.species));
    for l in &t.lines {
        let keys = effect_keys(t, &l.line);
        let item = keys
            .iter()
            .any(|(kind, k)| *kind == Kind::Items && p.items.contains(k));
        if item || (dynamax && l.table == "max_moves") {
            for (kind, k) in keys {
                if matches!(kind, Kind::Moves | Kind::Types) {
                    p.of_mut(kind).insert(k);
                }
            }
        }
    }
    let picks = &p.clone();
    let mut need = |kind: Kind, r: &Ref| {
        if let Ref::Key(k) = r {
            p.of_mut(kind).insert(k.clone());
        }
    };
    for s in t
        .species
        .iter()
        .filter(|s| picks.species.contains(&s.entry.key))
    {
        for (f, r) in &s.entry.refs {
            need(ref_kind(f), r);
        }
        for r in s
            .level
            .iter()
            .map(|(r, _)| r)
            .chain(&s.machine)
            .chain(&s.egg)
        {
            need(Kind::Moves, r);
        }
        if let Some(e) = &s.from {
            match (e.method, &e.param) {
                (Some(m), Some(r)) if ITEM_METHODS.contains(&m) => need(Kind::Items, r),
                (Some(21), Some(r)) => need(Kind::Moves, r),
                _ => {}
            }
            let easy = e.easy.iter().filter(|_| picks.easy);
            for (kind, key) in e.when.iter().chain(easy).flat_map(|w| effect_keys(t, w)) {
                need(kind, &Ref::Key(key));
            }
        }
    }
    let moves = p.moves.clone();
    let mut need = |kind: Kind, r: &Ref| {
        if let Ref::Key(k) = r {
            p.of_mut(kind).insert(k.clone());
        }
    };
    for m in t.moves.iter().filter(|m| moves.contains(&m.key)) {
        for (f, r) in &m.refs {
            need(ref_kind(f), r);
        }
    }
    let abilities = p.abilities.clone();
    for e in t
        .abilities
        .iter()
        .filter(|e| abilities.contains(&e.key))
        .chain(t.moves.iter().filter(|m| moves.contains(&m.key)))
        .chain(t.items.iter().filter(|e| picks.items.contains(&e.key)))
    {
        for (kind, key) in e.effect.iter().flat_map(|e| effect_keys(t, e)) {
            p.of_mut(kind).insert(key);
        }
    }
    if picks.update_types {
        for u in &t.updates.species_types {
            for r in [&u.type1, &u.type2] {
                if let Ref::Key(k) = r {
                    p.types.insert(k.clone());
                }
            }
        }
        for u in &t.updates.move_types {
            if let Ref::Key(k) = &u.ty {
                p.types.insert(k.clone());
            }
        }
    }
    if picks.update_movesets {
        for u in &t.updates.movesets {
            for r in u
                .level
                .iter()
                .map(|(r, _)| r)
                .chain(&u.machine)
                .chain(&u.egg)
            {
                if let Ref::Key(k) = r {
                    p.moves.insert(k.clone());
                }
            }
        }
    }
    if picks.update_evolutions {
        for e in &t.updates.evolutions {
            if let Some(w) = &e.when {
                for (kind, key) in effect_keys(t, w) {
                    p.of_mut(kind).insert(key);
                }
            }
        }
    }
    p
}

/// The game's ways to evolve that name an item.
const ITEM_METHODS: [i64; 6] = [6, 8, 17, 18, 19, 20];

/// The list a field's entry is in: type1 is a type, ability2 an ability.
fn ref_kind(field: &str) -> Kind {
    if field.to_ascii_lowercase().contains("ability") {
        Kind::Abilities
    } else {
        Kind::Types
    }
}

/// The entries an effect line names as `{key}`.
fn effect_keys(t: &Template, line: &str) -> Vec<(Kind, String)> {
    line.split('{')
        .skip(1)
        .filter_map(|p| p.split_once('}'))
        .filter_map(|(k, _)| {
            KINDS
                .into_iter()
                .find(|kind| t.names(*kind).contains_key(k))
                .map(|kind| (kind, k.to_string()))
        })
        .collect()
}

/// Forms in the templates that already exist natively in Black 2 and White 2.
const BW2_NATIVE_FORMS: [&str; 6] = [
    "tornadus-therian",
    "thundurus-therian",
    "landorus-therian",
    "kyurem-white",
    "kyurem-black",
    "keldeo-resolute",
];

fn is_bw2_native_form(bridge: &Bridge, key: &str) -> bool {
    bridge.pair() == crate::pair::Pair::Second && BW2_NATIVE_FORMS.contains(&key)
}

/// The first number the mod's own entries have, how many entries the list
/// has now, and how many it can have.
fn room(bridge: &Bridge, kind: Kind) -> Result<(usize, usize, usize), Error> {
    Ok(match kind {
        Kind::Types => (types::GAME_TYPES, types::count(bridge), types::CEILING + 1),
        Kind::Species => {
            let n = species_add::added(bridge).len();
            let first = bridge.pair().first_new_species();
            (first, first + n, species_add::CEILING + 1)
        }
        _ => {
            let k = content::kind(kind.table()).expect("a list new entries go in");
            let first = k.last_for(bridge) + 1;
            let n = content::present(bridge, k)?.len();
            (first, first + n, k.ceiling + 1)
        }
    })
}

/// What holds a number in the mod, by name; None when it is free.
fn holder(bridge: &Bridge, kind: Kind, id: usize) -> Result<Option<String>, Error> {
    let taken = match kind {
        Kind::Types => false,
        Kind::Species => {
            let l = species_add::layout(bridge);
            l.species.contains(&id) || l.form_at(id).is_some()
        }
        _ => {
            let k = content::kind(kind.table()).expect("a list new entries go in");
            content::present(bridge, k)?.contains(&id)
        }
    };
    if !taken {
        return Ok(None);
    }
    let name = project_of(bridge)?
        .msg_lines(2, bridge.pair().text_bank(kind.name_bank()))
        .remove(&id)
        .unwrap_or_else(|| format!("number {id}"));
    Ok(Some(name))
}

/// The mod's numbers of the template's entries: those noted, and the mod's
/// own entries of the same name.
fn known(bridge: &Bridge, t: &Template, kind: Kind) -> Result<BTreeMap<String, usize>, Error> {
    let project = project_of(bridge)?;
    let have: BTreeSet<usize> = match kind {
        Kind::Types => (types::GAME_TYPES..types::count(bridge)).collect(),
        Kind::Species => species_add::layout(bridge).species,
        _ => content::present(
            bridge,
            content::kind(kind.table()).expect("a list new entries go in"),
        )?,
    };
    let mut out: BTreeMap<String, usize> = notes(project)
        .remove(kind.table())
        .unwrap_or_default()
        .into_iter()
        .filter(|(_, id)| have.contains(id))
        .collect();
    let lines = project.msg_lines(2, bridge.pair().text_bank(kind.name_bank()));
    for (key, name) in t.names(kind) {
        if out.contains_key(key) || name.is_empty() {
            continue;
        }
        let same = lines
            .iter()
            .filter(|(i, _)| have.contains(i))
            .find(|(_, l)| l.to_lowercase() == name.to_lowercase());
        if let Some((id, _)) = same {
            out.insert(key.to_string(), *id);
        }
    }
    Ok(out)
}

/// What adding `picks` will do, and whether it fits.
pub fn plan(bridge: &Bridge, t: &Template, picks: &Picks) -> Result<Plan, Error> {
    let mut out = Plan {
        picks: with_needs(t, picks),
        ..Plan::default()
    };
    if picks.walking {
        out.walking = followers::missing(bridge, &t.walking).len();
    }
    if picks.update_types {
        out.update_types = t.updates.species_types.len() + t.updates.move_types.len();
    }
    if picks.update_movesets {
        out.update_movesets = t.updates.movesets.len();
    }
    if picks.update_evolutions {
        out.update_evolutions = t.updates.evolutions.len();
    }
    for kind in KINDS {
        let names = t.names(kind);
        if let Some(k) = out
            .picks
            .of(kind)
            .iter()
            .find(|k| !names.contains_key(k.as_str()))
        {
            return Err(Error::BadPath(format!(
                "the template has no {k} in its {}",
                kind.label()
            )));
        }
        let known = known(bridge, t, kind)?;
        let noted = notes(project_of(bridge)?)
            .remove(kind.table())
            .unwrap_or_default();
        let numbers = t.numbers(kind);
        for (key, name) in t.order(kind) {
            if !out.picks.of(kind).contains(key) || noted.contains_key(key) {
                continue;
            }
            let (number, with, same_name) = match (known.get(key), numbers.get(key)) {
                (Some(&id), _) => (id, name.to_string(), true),
                (None, Some(&id)) => match holder(bridge, kind, id)? {
                    Some(with) => (id, with, false),
                    None => continue,
                },
                _ => continue,
            };
            out.conflicts.push(Conflict {
                kind,
                key: key.into(),
                name: name.into(),
                number,
                with,
                same_name,
            });
        }
        let (_, count, ceiling) = room(bridge, kind)?;
        let free = ceiling.saturating_sub(count);
        let (there, new): (Vec<_>, Vec<_>) = out
            .picks
            .of(kind)
            .iter()
            .partition(|k| known.contains_key(*k));
        out.there
            .extend(there.iter().map(|k| names[k.as_str()].to_string()));
        if new.len() > free {
            out.refused.push(format!(
                "{} new {}, and the mod has room for {free}",
                new.len(),
                kind.label()
            ));
        }
        out.new.push((kind.label().into(), new.len(), free));
    }
    Ok(out)
}

/// The pictures adding `picks` needs: key and file, for the entries the mod
/// does not have yet (or writes again).
pub fn pictures(
    bridge: &Bridge,
    t: &Template,
    picks: &Picks,
) -> Result<Vec<(String, String)>, Error> {
    let have = known(bridge, t, Kind::Species)?;
    let items = known(bridge, t, Kind::Items)?;
    let forms = notes(project_of(bridge)?)
        .remove("forms")
        .unwrap_or_default();
    let wanted = |k: &String| {
        !have.contains_key(k) || picks.update || picks.replace.contains(&(Kind::Species, k.clone()))
    };
    let species = t
        .species
        .iter()
        .map(|s| &s.entry)
        .filter(|e| picks.species.contains(&e.key) && wanted(&e.key));
    let forms = t
        .forms
        .iter()
        .filter(|f| picks.forms.contains(&f.species) && !forms.contains_key(&f.entry.key))
        .map(|f| &f.entry);
    let items = t.items.iter().filter(|e| {
        picks.items.contains(&e.key)
            && (!items.contains_key(&e.key)
                || picks.update
                || picks.replace.contains(&(Kind::Items, e.key.clone())))
    });
    let walking = if picks.walking {
        followers::missing(bridge, &t.walking)
    } else {
        Vec::new()
    };
    Ok(species
        .chain(forms)
        .chain(items)
        .flat_map(|e| e.pictures.iter().map(|p| (e.key.clone(), p.clone())))
        .chain(walking.iter().map(|k| (WALKING.to_string(), k.file())))
        .collect())
}

/// The template's entries as the mod numbers them.
struct Ids(BTreeMap<Kind, BTreeMap<String, usize>>);

impl Ids {
    fn get(&self, kind: Kind, r: &Ref) -> Option<usize> {
        match r {
            Ref::Game(n) => Some(*n),
            Ref::Key(k) => self.0.get(&kind)?.get(k).copied(),
        }
    }
}

/// Breaks texts into lines as the game does: no wider than its own widest
/// line, no more lines than its longest text.
struct Wrap {
    font: std::sync::Arc<crate::nftr::Font>,
    limits: BTreeMap<usize, (u32, usize)>,
}

impl Wrap {
    fn new(bridge: &Bridge) -> Result<Self, Error> {
        Ok(Wrap {
            font: bridge.font(Member { arc: 23, index: 0 })?,
            limits: BTreeMap::new(),
        })
    }
    fn width(&self, s: &str) -> u32 {
        self.font.measure(&s.encode_utf16().collect::<Vec<_>>())
    }
    /// The text in lines, and whether all of it fits.
    fn fit(
        &mut self,
        bridge: &Bridge,
        bank: usize,
        game: usize,
        text: &str,
    ) -> Result<(String, bool), Error> {
        if let std::collections::btree_map::Entry::Vacant(e) = self.limits.entry(bank) {
            let all = catalog::text_bank(bridge, 2, bridge.pair().text_bank(bank))?;
            let measure = |s: &str| self.font.measure(&s.encode_utf16().collect::<Vec<_>>());
            let (mut w, mut n) = (0, 1);
            for s in all.iter().take(game) {
                let lines: Vec<&str> = s.split("\\n").collect();
                n = n.max(lines.len());
                w = lines
                    .iter()
                    .filter(|l| !l.contains('{'))
                    .map(|l| measure(l))
                    .fold(w, u32::max);
            }
            e.insert((w, n));
        }
        let (width, most) = self.limits[&bank];
        let mut lines: Vec<String> = vec![String::new()];
        for word in text.split_whitespace() {
            let last = lines.last_mut().expect("one line at least");
            let longer = if last.is_empty() {
                word.to_string()
            } else {
                format!("{last} {word}")
            };
            if last.is_empty() || self.width(&longer) <= width {
                *last = longer;
            } else {
                lines.push(word.to_string());
            }
        }
        let fits = lines.len() <= most;
        Ok((lines.join("\\n"), fits))
    }
}

/// The language of the mod's plain text files.
fn language(project: &Project) -> String {
    let fresh = Project::open(&project.root);
    let other = fresh
        .as_ref()
        .map_or(&project.manifest.other, |p| &p.manifest.other);
    other
        .iter()
        .filter_map(|l| l.split('#').next()?.split_once('='))
        .find(|(k, _)| k.trim() == "lang")
        .map_or("en".into(), |(_, v)| v.trim().to_string())
}

/// The last number of each list kept for templates, which give an entry the
/// same number in every mod (room for the generations after the ninth).
fn kept(table: &str) -> usize {
    match table {
        "moves" => 1199,
        "items" => 1699,
        "abilities" => 499,
        _ => 1899,
    }
}

/// The number a new entry of the mod's own gets when `next` is the first
/// one past those in use: past the templates' numbers in a mod that has
/// some of them in this list.
pub fn next_free(project: &Project, table: &str, next: usize) -> usize {
    if notes(project).get(table).is_some_and(|n| !n.is_empty()) {
        next.max(kept(table) + 1)
    } else {
        next
    }
}

/// Where the walking sprites of the game's own Pokemon are, beside the
/// entries' pictures.
const WALKING: &str = "walking";

/// Gets a picture of an entry: its key and the file's name.
pub type Pictures<'a> = dyn FnMut(&str, &str) -> Option<Vec<u8>> + 'a;

/// Adds the picked entries and what they need. Checks that all of it fits
/// before writing. The caller reloads the project after it.
pub fn apply(
    bridge: &Bridge,
    t: &Template,
    picks: &Picks,
    progress: &mut dyn FnMut(&str, usize, usize),
    picture: &mut Pictures<'_>,
) -> Result<Report, Error> {
    let plan = plan(bridge, t, picks)?;
    if !plan.refused.is_empty() {
        return Err(Error::Refused(plan.refused.join("; ")));
    }
    let picks = plan.picks;
    let project = project_of(bridge)?;
    let lang = language(project);
    let mut report = Report {
        there: plan.there,
        ..Report::default()
    };
    let total = KINDS.iter().map(|k| picks.of(*k).len()).sum::<usize>() * 2;
    let mut done = 0;

    // First every entry gets its number, so they can name each other.
    let mut ids = Ids(BTreeMap::new());
    let mut fill: BTreeMap<Kind, BTreeSet<String>> = BTreeMap::new();
    for kind in KINDS {
        let mut have = known(bridge, t, kind)?;
        let noted = notes(project);
        let numbers = t.numbers(kind);
        // Key, English name, number.
        let mut new: Vec<(&str, &str, usize)> = Vec::new();
        let mut species = Vec::new();
        for (key, name) in t.order(kind) {
            if !picks.of(kind).contains(key) {
                continue;
            }
            progress(name, done, total);
            done += 1;
            if have.contains_key(key) {
                // Only an entry a template made is written again.
                let ours = noted.get(kind.table()).is_some_and(|n| n.contains_key(key));
                let over = picks.replace.contains(&(kind, key.to_string()));
                if over && !ours {
                    note(project, kind, &[(key, name, have[key])])?;
                }
                if (picks.update && ours) || over {
                    fill.entry(kind).or_default().insert(key.into());
                    report.updated.push(name.to_string());
                }
                continue;
            }
            // Its fixed number, or the next free one when that is taken.
            let want = numbers.get(key).copied().filter(|n| *n > 0);
            let at = match want {
                Some(id) if holder(bridge, kind, id)?.is_none() => Some(id),
                _ => None,
            };
            let own = |n: &Text| n.get(&lang).cloned().unwrap_or_else(|| name.to_string());
            let id = match kind {
                Kind::Types => {
                    let e = find(&t.types, |e| &e.key, key);
                    let id = types::add(bridge, &own(&e.name), 0)?;
                    let fill = crate::type_pictures::from_hex(&e.color);
                    if let Err(e) = crate::type_pictures::create(bridge, id, 0, &own(&e.name), fill)
                    {
                        report.notes.push(format!("{name}: no type icon ({e})"));
                    }
                    id
                }
                Kind::Items => {
                    let e = find(&t.items, |e| &e.key, key);
                    content::add_at(bridge, "items", at, e.like.max(1), &own(&e.name))?
                }
                Kind::Abilities => {
                    let e = find(&t.abilities, |e| &e.key, key);
                    content::add_at(bridge, "abilities", at, e.like.max(1), &own(&e.name))?
                }
                Kind::Moves => {
                    let e = find(&t.moves, |e| &e.key, key);
                    content::add_at(bridge, "moves", at, e.like.max(1), &own(&e.name))?
                }
                // All at once, below: each add writes every slot.
                Kind::Species => {
                    let e = &find(&t.species, |e| &e.entry.key, key).entry;
                    species.push((
                        key,
                        name,
                        species_add::New {
                            id: at,
                            from: e.like.max(1),
                            name: own(&e.name),
                            sprite: None,
                        },
                    ));
                    continue;
                }
            };
            // Kept after each, so a stopped run goes on where it was.
            note(project, kind, &[(key, name, id)])?;
            new.push((key, name, id));
        }
        if !species.is_empty() {
            let list: Vec<_> = species.iter().map(|(_, _, n)| n.clone()).collect();
            let ids = species_add::add_all(bridge, &list)?;
            new = species
                .iter()
                .zip(ids)
                .map(|((k, n, _), id)| (*k, *n, id))
                .collect();
            note(project, kind, &new)?;
        }
        for (key, name, id) in new {
            if numbers.get(key).is_some_and(|n| *n > 0 && *n != id) {
                report.moved.push((kind, name.into(), id));
            }
            have.insert(key.into(), id);
            fill.entry(kind).or_default().insert(key.into());
            report.added.push((kind, id, name.into()));
        }
        ids.0.insert(kind, have);
    }

    // Then what each one is.
    let mut w = Writer {
        bridge,
        project,
        lang,
        ids,
        wrap: Wrap::new(bridge)?,
        easy: picks.easy,
        words: crate::type_pictures::key_names(project)
            .into_iter()
            .map(|(_, w)| w)
            .collect(),
        lines: BTreeMap::new(),
        report,
    };
    let empty = BTreeSet::new();
    let of = |k: Kind| fill.get(&k).unwrap_or(&empty);
    if !of(Kind::Types).is_empty() || picks.chart {
        let list: Vec<&TypeEntry> = t
            .types
            .iter()
            .filter(|e| of(Kind::Types).contains(&e.key))
            .collect();
        w.types(&list, t.chart.as_ref().filter(|_| picks.chart))?;
    }
    for e in t.items.iter().filter(|e| of(Kind::Items).contains(&e.key)) {
        progress(english(&e.name), done, total);
        done += 1;
        w.item(e)?;
        if e.pictures.iter().any(|p| p == "icon.png") {
            let id = w.ids.0[&Kind::Items][&e.key];
            let set = picture(&e.key, "icon.png")
                .ok_or_else(|| Error::Missing("icon.png did not come".into()))
                .and_then(|png| content::set_item_icon(bridge, id, &png));
            if let Err(why) = set {
                w.report.notes.push(format!("{}: {why}", english(&e.name)));
            }
        }
    }
    if !of(Kind::Items).is_empty() {
        content::sync_battle_pockets(bridge)?;
    }
    for e in t
        .abilities
        .iter()
        .filter(|e| of(Kind::Abilities).contains(&e.key))
    {
        progress(english(&e.name), done, total);
        done += 1;
        w.ability(e)?;
    }
    for e in t.moves.iter().filter(|e| of(Kind::Moves).contains(&e.key)) {
        progress(english(&e.name), done, total);
        done += 1;
        w.mv(e)?;
    }
    for s in t
        .species
        .iter()
        .filter(|s| of(Kind::Species).contains(&s.entry.key))
    {
        progress(english(&s.entry.name), done, total);
        done += 1;
        w.species(s)?;
        let id = w.ids.0[&Kind::Species][&s.entry.key];
        w.pictures(&s.entry, id, id, 0, picture);
        if s.entry.pictures.iter().any(|p| p == FOOTPRINT) {
            let put = picture(&s.entry.key, FOOTPRINT)
                .ok_or_else(|| Error::Missing(format!("{FOOTPRINT} did not come")))
                .and_then(|png| crate::template_pictures::footprint(bridge, id, &png));
            if let Err(why) = put {
                w.report
                    .notes
                    .push(format!("{}: {why}", english(&s.entry.name)));
            }
        }
    }
    w.cries(t, of(Kind::Species), picture)?;
    w.forms(t, &picks, picture)?;
    w.form_evolutions(t, &picks)?;
    let changed = |k: &str| fill.values().any(|s| s.contains(k));
    w.gimmick_lines(t, &changed)?;
    if picks.update_types {
        progress("Gen 1-5 types", total, total);
        w.apply_type_updates(t)?;
    }
    if picks.update_movesets {
        progress("Gen 1-5 movesets", total, total);
        w.apply_moveset_updates(t)?;
    }
    if picks.update_evolutions {
        progress("Gen 1-5 evolutions", total, total);
        w.apply_evolution_updates(t)?;
    }
    if picks.walking {
        let keys = followers::missing(bridge, &t.walking);
        progress("Walking sprites", total, total);
        let found: Vec<_> = keys
            .iter()
            .filter_map(|k| Some((*k, picture(WALKING, &k.file())?)))
            .collect();
        if found.len() < keys.len() {
            let n = keys.len() - found.len();
            w.report
                .notes
                .push(format!("{n} walking sprites did not come"));
        }
        let (added, wrong) = followers::add_all(bridge, found)?;
        w.report.walking = added;
        w.report.notes.extend(wrong);
    }
    w.write_lines()?;
    bridge.invalidate();
    Ok(w.report)
}

fn english(n: &Text) -> &str {
    n.get("en").map_or("", String::as_str)
}

fn find<'a, T>(list: &'a [T], key: impl Fn(&T) -> &String, want: &str) -> &'a T {
    list.iter()
        .find(|e| key(e) == want)
        .expect("the plan checked the keys")
}

/// The name of rule `i` of a template entry.
fn rule_word(key: &str, i: usize) -> String {
    let word = key.replace('-', "_");
    if i == 0 {
        word
    } else {
        format!("{word}_{}", i + 1)
    }
}

/// The guard that ties a rule to an entry's battle code.
fn rule_head(kind: &str, id: usize) -> String {
    let n = match kind {
        "move" => 0,
        "ability" => 4,
        _ => 5,
    };
    format!("    when event.id == {id} && event.kind == {n}")
}

struct Writer<'a> {
    bridge: &'a Bridge,
    project: &'a std::sync::Arc<Project>,
    lang: String,
    ids: Ids,
    wrap: Wrap,
    /// Easier evolutions where the template has one (Picks::easy).
    easy: bool,
    /// The words the files have for the mod's types.
    words: Vec<String>,
    /// Text lines to write at the end: (bank, language) to lines. None is
    /// the mod's own language.
    lines: Lines,
    report: Report,
}

type Lines = BTreeMap<(usize, Option<String>), Vec<(usize, String)>>;

/// The move tutors, in the order of their bits (the schema's note).
const TUTORS: [usize; 7] = [520, 519, 518, 338, 307, 308, 434];

impl Writer<'_> {
    /// Queues a name in the mod's other languages.
    fn names(&mut self, bank: usize, id: usize, names: &Text) {
        for (l, n) in names {
            if *l != self.lang && LANGUAGES.contains(&l.as_str()) {
                self.lines
                    .entry((bank, Some(l.clone())))
                    .or_default()
                    .push((id, n.clone()));
            }
        }
    }

    /// Queues a text in every language, in lines as wide as the bank's.
    /// `game` is how many of the bank's texts are the game's.
    fn text(
        &mut self,
        who: &str,
        bank: usize,
        game: usize,
        id: usize,
        text: &Text,
    ) -> Result<(), Error> {
        for (l, s) in text {
            let own = *l == self.lang;
            if !own && !LANGUAGES.contains(&l.as_str()) {
                continue;
            }
            let (s, fits) = self.wrap.fit(self.bridge, bank, game, s)?;
            if !fits {
                self.report
                    .notes
                    .push(format!("{who}: its text ({l}) has too many lines"));
            }
            self.lines
                .entry((bank, (!own).then(|| l.clone())))
                .or_default()
                .push((id, s));
        }
        Ok(())
    }

    fn write_lines(&mut self) -> Result<(), Error> {
        let pair = self.bridge.pair();
        for ((bank, lang), lines) in std::mem::take(&mut self.lines) {
            let mapped = pair.text_bank(bank);
            match lang {
                Some(l) => translations::set(self.project, 2, mapped, &l, &lines)?,
                None => {
                    let lines: Vec<_> = lines.into_iter().map(|(i, s)| (mapped, i, s)).collect();
                    catalog::set_text_lines(self.bridge, 2, &lines)?;
                }
            }
        }
        Ok(())
    }

    fn types(&mut self, list: &[&TypeEntry], chart: Option<&Chart>) -> Result<(), Error> {
        let mut all = types::chart(self.bridge)?;
        let n = all.len();
        let side = |ids: &Ids, k: &str| -> Option<usize> {
            let r = k
                .parse()
                .map_or_else(|_| Ref::Key(k.to_string()), Ref::Game);
            ids.get(Kind::Types, &r).filter(|t| *t < n)
        };
        for e in list {
            let id = self.ids.0[&Kind::Types][&e.key];
            all[id].fill(4);
            for row in &mut all {
                row[id] = 4;
            }
            for (k, v) in &e.attack {
                if let Some(t) = side(&self.ids, k) {
                    all[id][t] = *v;
                }
            }
            for (k, v) in &e.defend {
                if let Some(t) = side(&self.ids, k) {
                    all[t][id] = *v;
                }
            }
            self.names(199, id, &e.name);
        }
        for &(a, d, v) in chart.map_or(&[][..], |c| &c.cells) {
            if a < n && d < n {
                all[a][d] = v;
            }
        }
        types::set_chart(self.bridge, &all)
    }

    /// Sets what an entry does in battle.
    fn effect(&mut self, kind: &str, id: usize, e: &Entry) -> Result<(), Error> {
        let name = english(&e.name).to_string();
        if let Some(todo) = &e.todo {
            self.report.todo.push((name.clone(), todo.clone()));
        }
        let Some(line) = &e.effect else {
            return Ok(());
        };
        for l in &e.tables {
            self.table_line(l)?;
        }
        let line = self.numbered(line);
        for (i, body) in e.rules.iter().enumerate() {
            let body = self.numbered(body);
            // (Commander without Dondozo: eidos refuses a rule with a gap)
            let gap = body.split_once('{').and_then(|(_, b)| b.split_once('}'));
            if let Some((other, _)) = gap {
                let note = format!("{name}: its effect needs {other}, add it too");
                if !self.report.notes.contains(&note) {
                    self.report.notes.push(note);
                }
                continue;
            }
            self.rule(kind, id, &e.key, i, &name, &body)?;
        }
        let mut params =
            handlers::params(kind, crate::data_root::eidos_handler_params().as_deref())
                .map_err(Error::Missing)?;
        params.add_types(&self.words);
        let set = handlers::parse_row(&line)
            .ok_or_else(|| format!("{line} is not an effect"))
            .and_then(|row| handlers::set(self.project, kind, &params, id, Some(row)));
        if let Err(why) = set {
            self.report.notes.push(format!("{name}: {why}"));
        }
        Ok(())
    }

    fn item(&mut self, e: &Entry) -> Result<(), Error> {
        let id = self.ids.0[&Kind::Items][&e.key];
        let values = self.values(e);
        tables::save(
            self.bridge,
            "items",
            id,
            &tables::Edit {
                values,
                ..Default::default()
            },
        )?;
        self.names(54, id, &e.name);
        self.text(english(&e.name), 53, 627, id, &e.text)?;
        self.effect("item", id, e)
    }

    /// Adds the picked Pokemon's forms: numbers first, then what each is.
    fn forms(
        &mut self,
        t: &Template,
        picks: &Picks,
        picture: &mut Pictures<'_>,
    ) -> Result<(), Error> {
        let mut by: BTreeMap<&Ref, Vec<&Form>> = BTreeMap::new();
        for f in t
            .forms
            .iter()
            .filter(|f| picks.forms.contains(&f.species) && !is_bw2_native_form(self.bridge, &f.entry.key))
        {
            by.entry(&f.species).or_default().push(f);
        }
        let noted = notes(self.project).remove("forms").unwrap_or_default();
        let mut new = Vec::new();
        let mut lists = Vec::new();
        for (species, list) in by {
            // Those the mod has not, in order: a later template may have
            // more of them.
            let missing: Vec<&Form> = list
                .iter()
                .filter(|f| !noted.contains_key(&f.entry.key))
                .copied()
                .collect();
            let Some(id) = self.ids.get(Kind::Species, species) else {
                continue;
            };
            let Some(first) = missing.first() else {
                continue;
            };
            new.push(species_add::NewForms {
                species: id,
                count: missing.len(),
                first: first.entry.id,
            });
            lists.push(missing);
        }
        if new.is_empty() {
            return Ok(());
        }
        let at = species_add::add_forms(self.bridge, &new)?;
        let layout = species_add::layout(self.bridge);
        for ((n, list), start) in new.iter().zip(lists).zip(at) {
            let start = match start {
                Ok(s) => s,
                Err(e) => {
                    for f in list {
                        self.report
                            .notes
                            .push(format!("{}: {e}", english(&f.entry.name)));
                    }
                    continue;
                }
            };
            let run = layout
                .forms
                .get(&n.species)
                .or_else(|| layout.game.get(&n.species))
                .cloned()
                .unwrap_or_default();
            for (k, f) in list.iter().enumerate() {
                let form = start + k;
                let slot = run[form - 1];
                self.form(f, n.species, form, slot)?;
                self.pictures(&f.entry, slot, n.species, form, picture);
                let mut all = notes(self.project);
                all.entry("forms".into())
                    .or_default()
                    .insert(f.entry.key.clone(), slot);
                write_notes(self.project, &all)?;
                self.report.forms.push(english(&f.entry.name).to_string());
            }
        }
        Ok(())
    }

    /// Gives the new Pokemon their cries.
    fn cries(
        &mut self,
        t: &Template,
        keys: &BTreeSet<String>,
        get: &mut Pictures<'_>,
    ) -> Result<(), Error> {
        use crate::template_pictures::CRY;
        let (mut ids, mut wavs) = (Vec::new(), Vec::new());
        for s in &t.species {
            let e = &s.entry;
            if !keys.contains(&e.key) || !e.pictures.iter().any(|p| p == CRY) {
                continue;
            }
            match get(&e.key, CRY) {
                Some(wav) => {
                    ids.push((self.ids.0[&Kind::Species][&e.key], english(&e.name)));
                    wavs.push((e.key.replace('-', "_"), wav));
                }
                None => self
                    .report
                    .notes
                    .push(format!("{}: its cry did not come", english(&e.name))),
            }
        }
        if wavs.is_empty() {
            return Ok(());
        }
        let mut rows = Vec::new();
        for ((species, name), made) in ids
            .into_iter()
            .zip(crate::sound_add::add_cries(self.bridge, &wavs)?)
        {
            match made {
                Ok(cry) => rows.push((crate::cries::Key { species, form: 0 }, cry)),
                Err(e) => self.report.notes.push(format!("{name}: no cry ({e})")),
            }
        }
        crate::cries::set_all(self.project, &rows).map_err(Error::Missing)
    }

    /// Lays an entry's pictures into its slot.
    fn pictures(
        &mut self,
        e: &Entry,
        slot: usize,
        species: usize,
        form: usize,
        get: &mut Pictures<'_>,
    ) {
        use crate::template_pictures as tp;
        let name = english(&e.name);
        let p = tp::Pictures::read(|f| {
            if !e.pictures.iter().any(|x| x == f) {
                return None;
            }
            let got = get(&e.key, f);
            if got.is_none() {
                self.report.notes.push(format!("{name}: {f} did not come"));
            }
            got
        });
        for why in tp::put(self.bridge, slot, species, form, &p) {
            self.report.notes.push(format!("{name}: {why}"));
        }
    }

    fn form(&mut self, f: &Form, species: usize, form: usize, slot: usize) -> Result<(), Error> {
        let name = english(&f.entry.name).to_string();
        let mut values = self.values(&f.entry);
        if !f.machine.is_empty() {
            self.machine(&f.machine, &mut values)?;
        }
        tables::save(
            self.bridge,
            "species",
            slot,
            &tables::Edit {
                values,
                ..Default::default()
            },
        )?;
        if !f.level.is_empty() {
            self.level(&name, slot, &f.level)?;
        }
        let line = species_add::dex_line_for(self.bridge.pair(), slot);
        if let Some(own) = f.entry.name.get(&self.lang) {
            self.lines
                .entry((244, None))
                .or_default()
                .push((line, own.clone()));
        }
        self.names(244, line, &f.entry.name);
        if let Some(g) = &f.gmax {
            let ty = self.ids.get(Kind::Types, &g.ty);
            let mv = self.ids.get(Kind::Moves, &g.mv);
            if let (Some(ty), Some(mv)) = (ty, mv) {
                let text = format!("{species} = gmax={form} type={ty} move={mv}");
                gimmicks::put(self.project, "max", &text).map_err(Error::Missing)?;
            }
        }
        if f.kind != "mega" {
            return Ok(());
        }
        let item = f.item.as_ref().and_then(|r| self.ids.get(Kind::Items, r));
        let mv = f.mv.as_ref().and_then(|r| self.ids.get(Kind::Moves, r));
        if item.is_none() && mv.is_none() {
            self.report
                .notes
                .push(format!("{name}: no item or move it Mega Evolves with"));
            return Ok(());
        }
        let mut table = gimmicks::read(self.project, "mega").map_err(Error::Missing)?;
        table
            .rows
            .retain(|r| !(usize::from(r.species) == species && r.target == Some(form as u8)));
        table.rows.push(gimmicks::Row {
            species: species as u16,
            form: Some(0),
            target: Some(form as u8),
            item: item.map(|i| i as u16),
            mv: mv.map(|m| m as u16),
            ..Default::default()
        });
        gimmicks::write(self.project, "mega", &table).map_err(Error::Missing)
    }

    /// The gimmick tables' lines that name something this added and all of
    /// whose entries the mod has.
    fn gimmick_lines(&mut self, t: &Template, added: &dyn Fn(&str) -> bool) -> Result<(), Error> {
        let noted = notes(self.project).remove("forms").unwrap_or_default();
        let layout = species_add::layout(self.bridge);
        let form = |key: &str| -> Option<String> {
            let slot = noted.get(key)?;
            let (s, run) = layout
                .forms
                .iter()
                .chain(&layout.game)
                .find(|(_, run)| run.contains(slot))?;
            Some(format!("{s}.{}", run.iter().position(|x| x == slot)? + 1))
        };
        for l in &t.lines {
            let names: Vec<&str> = l
                .line
                .split('{')
                .skip(1)
                .filter_map(|p| p.split('}').next())
                .collect();
            if !names
                .iter()
                .any(|n| added(n) || self.report.forms.iter().any(|f| f == n))
            {
                continue;
            }
            let mut line = l.line.clone();
            for n in names.iter().filter(|n| n.ends_with('@')) {
                if let Some(f) = form(n.trim_end_matches('@')) {
                    line = line.replace(&format!("{{{n}}}"), &f);
                }
            }
            let line = self.numbered(&line);
            if line.contains('{') {
                continue;
            }
            match l.table.as_str() {
                "z_moves" => gimmicks::put(self.project, "z", &line),
                "max_moves" => gimmicks::put(self.project, "max", &line),
                "tera" => gimmicks::tera_on(self.project),
                "gimmick_items" => {
                    let Some((item, effect)) = line.split_once('=') else {
                        continue;
                    };
                    let Ok(item) = item.trim().parse() else {
                        continue;
                    };
                    gimmicks::set_item(self.bridge, item, &gimmicks::parse_item(effect))
                }
                _ => Ok(()),
            }
            .map_err(Error::Missing)?;
        }
        Ok(())
    }

    /// A line with the entries it names as `{key}` by their numbers.
    fn numbered(&self, line: &str) -> String {
        let mut line = line.to_string();
        for list in self.ids.0.values() {
            for (k, v) in list {
                if line.contains('{') {
                    line = line.replace(&format!("{{{k}}}"), &v.to_string());
                }
            }
        }
        line
    }

    /// Puts a line in one of eidos's tables unless its name has one.
    fn table_line(&self, l: &Line) -> Result<(), Error> {
        let io = |e: std::io::Error| Error::Missing(e.to_string());
        let path = self.project.table_path(&l.table);
        let old = std::fs::read_to_string(&path).unwrap_or_default();
        let name = |line: &str| {
            let (name, _) = line.split('#').next()?.split_once('=')?;
            Some(name.trim().to_string())
        };
        if old.lines().any(|o| name(o) == name(&l.line)) {
            return Ok(());
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(io)?;
        }
        let sep = if old.is_empty() || old.ends_with('\n') {
            ""
        } else {
            "\n"
        };
        let text = format!("{old}{sep}{}\n", l.line.trim());
        eidos_mod::manifest::write_atomic(&path, text.as_bytes()).map_err(io)
    }

    /// Writes one rule of an entry's battle code, as the editor's own.
    fn rule(
        &mut self,
        kind: &str,
        id: usize,
        key: &str,
        i: usize,
        name: &str,
        body: &str,
    ) -> Result<(), Error> {
        use eidos_mod::modcode;
        let io = |e: std::io::Error| Error::Missing(e.to_string());
        // A rule of a weather has the weather's name: two moves may bring it.
        let shared = body.trim_start().strip_prefix("# rule ");
        let word = match shared.and_then(|s| s.lines().next()) {
            Some(word) => word.trim().to_string(),
            None => rule_word(key, i),
        };
        let path = format!("rules/{word}.rule");
        if !self.project.root.join(&path).is_file() {
            modcode::new_rule(&self.project.root, &word, "battle.code").map_err(io)?;
        }
        // (one for an effect it leaves on a Pokemon or a side says which itself)
        let head = match body.contains("event.kind ==") {
            true => String::new(),
            false => rule_head(kind, id) + "\n",
        };
        let text = format!(
            "language 1\nrule {word} on battle.code\n{}{}\n",
            head,
            body.trim_end()
        );
        for d in modcode::write_rule(&self.project.root, &path, &text).map_err(io)? {
            self.report.notes.push(format!("{name}: {}", d.message));
        }
        Ok(())
    }

    fn ability(&mut self, e: &Entry) -> Result<(), Error> {
        let id = self.ids.0[&Kind::Abilities][&e.key];
        self.names(182, id, &e.name);
        self.text(english(&e.name), 183, 165, id, &e.text)?;
        self.effect("ability", id, e)
    }

    /// A record's values, the entries it names as numbers.
    fn values(&mut self, e: &Entry) -> HashMap<String, i64> {
        let mut out = e.values.clone();
        for (f, r) in &e.refs {
            match self.ids.get(ref_kind(f), r) {
                Some(id) => {
                    out.insert(f.clone(), id as i64);
                }
                None => self
                    .report
                    .notes
                    .push(format!("{}: no {f} ({r:?})", english(&e.name))),
            }
        }
        out
    }

    fn mv(&mut self, e: &Entry) -> Result<(), Error> {
        let id = self.ids.0[&Kind::Moves][&e.key];
        let values = self.values(e);
        tables::save(
            self.bridge,
            "moves",
            id,
            &tables::Edit {
                values,
                ..Default::default()
            },
        )?;
        self.names(203, id, &e.name);
        self.text(english(&e.name), 202, 560, id, &e.text)?;
        crate::move_kinds::set(self.project, id, &e.kinds)?;
        self.effect("move", id, e)?;
        if let Some(text) = &e.animation {
            crate::move_anims::set_script(self.bridge, id, text)?;
            return crate::move_anims::set(self.project, id, None).map_err(Error::Missing);
        }
        crate::move_anims::set(self.project, id, Some(e.like.max(1) as u16)).map_err(Error::Missing)
    }

    fn species(&mut self, s: &Species) -> Result<(), Error> {
        let e = &s.entry;
        let name = english(&e.name).to_string();
        let id = self.ids.0[&Kind::Species][&e.key];
        let mut values = self.values(e);

        self.machine(&s.machine, &mut values)?;
        tables::save(
            self.bridge,
            "species",
            id,
            &tables::Edit {
                values,
                ..Default::default()
            },
        )?;

        self.level(&name, id, &s.level)?;
        let egg: Vec<Vec<i64>> = s
            .egg
            .iter()
            .filter_map(|r| self.ids.get(Kind::Moves, r))
            .map(|m| vec![m as i64])
            .collect();
        self.rows("eggMoves", id, egg)?;

        crate::template_pictures::no_footprint(self.bridge, id)?;
        self.names(70, id, &e.name);
        self.text(&name, 260, 650, id, &s.kind)?;
        for bank in [235, 236] {
            self.text(&name, bank, 650, id, &e.text)?;
        }
        if let Some(v) = &s.from {
            self.evolution(&name, id, v)?;
        }
        Ok(())
    }

    fn apply_type_updates(&mut self, t: &Template) -> Result<(), Error> {
        for u in &t.updates.species_types {
            let (Some(t1), Some(t2)) = (
                self.ids.get(Kind::Types, &u.type1),
                self.ids.get(Kind::Types, &u.type2),
            ) else {
                continue;
            };
            let mut values = HashMap::new();
            values.insert("type1".into(), t1 as i64);
            values.insert("type2".into(), t2 as i64);
            tables::save(
                self.bridge,
                "species",
                u.species,
                &tables::Edit {
                    values,
                    ..Default::default()
                },
            )?;
            self.report.updated_types += 1;
        }
        for u in &t.updates.move_types {
            let Some(ty) = self.ids.get(Kind::Types, &u.ty) else {
                continue;
            };
            let mut values = HashMap::new();
            values.insert("type".into(), ty as i64);
            tables::save(
                self.bridge,
                "moves",
                u.mv,
                &tables::Edit {
                    values,
                    ..Default::default()
                },
            )?;
            self.report.updated_types += 1;
        }
        Ok(())
    }

    fn apply_moveset_updates(&mut self, t: &Template) -> Result<(), Error> {
        for u in &t.updates.movesets {
            let name = format!("Pokemon {}", u.species);
            if !u.machine.is_empty() {
                let mut values = HashMap::new();
                self.machine(&u.machine, &mut values)?;
                tables::save(
                    self.bridge,
                    "species",
                    u.species,
                    &tables::Edit {
                        values,
                        ..Default::default()
                    },
                )?;
            }
            if !u.level.is_empty() {
                self.level(&name, u.species, &u.level)?;
            }
            if !u.egg.is_empty() {
                let egg: Vec<Vec<i64>> = u
                    .egg
                    .iter()
                    .filter_map(|r| self.ids.get(Kind::Moves, r))
                    .map(|m| vec![m as i64])
                    .collect();
                self.rows("eggMoves", u.species, egg)?;
            }
            self.report.updated_movesets += 1;
        }
        Ok(())
    }

    fn apply_evolution_updates(&mut self, t: &Template) -> Result<(), Error> {
        for e in &t.updates.evolutions {
            let (Some(from), Some(to)) = (
                self.ids.get(Kind::Species, &e.from),
                self.ids.get(Kind::Species, &e.to),
            ) else {
                continue;
            };
            let Some(when) = &e.when else {
                continue;
            };
            let when = self.numbered(when);
            if when.contains('{') {
                continue;
            }
            crate::evolutions::set(self.project, (from, None), (to, None), Some(&when))
                .map_err(Error::Missing)?;
            self.report.updated_evolutions += 1;
        }
        Ok(())
    }

    /// Sets the TMs, HMs and tutors of a record: those of its moves the mod
    /// has one for.
    fn machine(&self, list: &[Ref], values: &mut HashMap<String, i64>) -> Result<(), Error> {
        let learns: BTreeSet<usize> = list
            .iter()
            .filter_map(|r| self.ids.get(Kind::Moves, r))
            .collect();
        let mut bits = [0u32; 4];
        for (i, m) in machines::moves(self.bridge)?.iter().enumerate() {
            if i < 128 && learns.contains(&(*m as usize)) {
                bits[i / 32] |= 1 << (i % 32);
            }
        }
        for (i, b) in bits.iter().enumerate() {
            values.insert(format!("tmFlags{}", i + 1), i64::from(*b));
        }
        let tutor = TUTORS
            .iter()
            .enumerate()
            .filter(|(_, m)| learns.contains(m))
            .fold(0i64, |a, (i, _)| a | 1 << i);
        values.insert("tutorFlags".into(), tutor);
        Ok(())
    }

    fn level(&mut self, name: &str, id: usize, list: &[(Ref, i64)]) -> Result<(), Error> {
        let mut level: Vec<Vec<i64>> = Vec::new();
        for (r, l) in list {
            if let Some(m) = self.ids.get(Kind::Moves, r) {
                level.push(vec![m as i64, *l]);
            }
        }
        if level.len() > tables::LEVEL_MOVES {
            // The ones learned first of the moves it starts with go.
            let over = level.len() - tables::LEVEL_MOVES;
            self.report.notes.push(format!(
                "{name}: {over} of its first moves left out (a list holds {})",
                tables::LEVEL_MOVES
            ));
            level.drain(..over);
        }
        self.rows("learnsets", id, level)
    }

    fn rows(&self, table: &str, id: usize, rows: Vec<Vec<i64>>) -> Result<(), Error> {
        tables::save(
            self.bridge,
            table,
            id,
            &tables::Edit {
                lists: HashMap::from([("rows".to_string(), rows)]),
                ..Default::default()
            },
        )
    }

    /// A line's condition with the entries it names as the mod has them:
    /// types by their word, the rest by number.
    fn condition(&self, when: &str) -> String {
        let types = crate::type_pictures::key_names(self.project);
        let mut out = when.to_string();
        for (kind, list) in &self.ids.0 {
            for (k, n) in list {
                let word = match kind {
                    Kind::Types => types
                        .iter()
                        .find(|(t, _)| t == n)
                        .map_or(n.to_string(), |(_, w)| w.clone()),
                    _ => n.to_string(),
                };
                out = out.replace(&format!("{{{k}}}"), &word);
            }
        }
        out
    }

    /// The evolutions from and into forms: after the forms have their
    /// numbers.
    fn form_evolutions(&mut self, t: &Template, picks: &Picks) -> Result<(), Error> {
        let slots = notes(self.project).remove("forms").unwrap_or_default();
        let layout = species_add::layout(self.bridge);
        let species: BTreeMap<&str, &str> = t.names(Kind::Species);
        for e in &t.evolutions {
            let picked = match (&e.to, &e.to_form) {
                (Ref::Key(k), None) => picks.species.contains(k),
                (r, _) => picks.forms.contains(r),
            };
            if !picked {
                continue;
            }
            let name = match (&e.to_form, &e.to) {
                (Some(f), _) => t
                    .forms
                    .iter()
                    .find(|x| x.entry.key == *f)
                    .map_or(f.clone(), |x| english(&x.entry.name).to_string()),
                (None, Ref::Key(k)) => species.get(k.as_str()).unwrap_or(&"").to_string(),
                (None, Ref::Game(n)) => format!("number {n}"),
            };
            let end = |r: &Ref, form: &Option<String>| -> Option<crate::evolutions::Id> {
                let s = self.ids.get(Kind::Species, r)?;
                match form {
                    None => Some((s, None)),
                    Some(k) => layout.form_at(*slots.get(k)?).map(|(s, f)| (s, Some(f))),
                }
            };
            let (Some(from), Some(to)) = (end(&e.from, &e.from_form), end(&e.to, &e.to_form))
            else {
                self.report.notes.push(format!(
                    "{name}: the Pokémon it evolves from is not in the mod"
                ));
                continue;
            };
            let way = e.when.as_ref().or(e.easy.as_ref().filter(|_| self.easy));
            let Some(way) = way else {
                self.report.notes.push(format!(
                    "{name}: no evolution ({})",
                    e.todo.as_deref().unwrap_or("not known")
                ));
                continue;
            };
            let when = self.condition(way);
            crate::evolutions::set(self.project, from, to, Some(&when)).map_err(Error::Missing)?;
        }
        Ok(())
    }

    /// The Pokemon it evolves from gets a row for it.
    fn evolution(&mut self, name: &str, id: usize, v: &Evolution) -> Result<(), Error> {
        let Some(from) = self.ids.get(Kind::Species, &v.species) else {
            self.report.notes.push(format!(
                "{name}: the Pokémon it evolves from is not in the mod"
            ));
            return Ok(());
        };
        let when = v.when.as_ref().or(v.easy.as_ref().filter(|_| self.easy));
        if let Some(when) = when {
            let when = self.condition(when);
            return crate::evolutions::set(self.project, (from, None), (id, None), Some(&when))
                .map_err(Error::Missing);
        }
        // (one from a form of it: form_evolutions)
        if v.method.is_none() && v.todo.is_none() {
            return Ok(());
        }
        let (Some(method), Some(param)) = (v.method, &v.param) else {
            self.report.notes.push(format!(
                "{name}: no evolution ({})",
                v.todo.as_deref().unwrap_or("not known")
            ));
            return Ok(());
        };
        // Method 21 names a move, 22 a Pokemon.
        let param = match method {
            m if ITEM_METHODS.contains(&m) => self.ids.get(Kind::Items, param),
            22 => self.ids.get(Kind::Species, param),
            _ => self.ids.get(Kind::Moves, param),
        };
        let Some(param) = param else {
            self.report
                .notes
                .push(format!("{name}: what it evolves with is not in the mod"));
            return Ok(());
        };
        let m = Member {
            arc: 19,
            index: from,
        };
        let mut bytes = self.bridge.member(m)?;
        bytes.resize(bytes.len().max(42), 0);
        let word = |b: &[u8], i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
        let row = (0..7)
            .map(|i| i * 6)
            .find(|&i| word(&bytes, i + 4) as usize == id)
            .or_else(|| (0..7).map(|i| i * 6).find(|&i| word(&bytes, i) == 0));
        let Some(at) = row else {
            self.report.notes.push(format!(
                "{name}: the Pokémon it evolves from has no free row"
            ));
            return Ok(());
        };
        for (k, v) in [method as u16, param as u16, id as u16].iter().enumerate() {
            bytes[at + 2 * k..at + 2 * k + 2].copy_from_slice(&v.to_le_bytes());
        }
        catalog::write_member(self.bridge, m, &bytes)
    }
}
