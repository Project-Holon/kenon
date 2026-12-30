//! A trainer's battle music: the table and the rule kenon writes, what it
//! leaves alone, and the songs against the user's ROM. The parts that need
//! the game read `KENON_ROM`. Without it they pass without doing anything.

use std::collections::BTreeMap;
use std::sync::Arc;

use kenon_core::bridge::{Bridge, Member};
use kenon_core::min_eidos::{need, uses, Features};
use kenon_core::modcode::{self, RuleContext};
use kenon_core::project::Project;
use kenon_core::rom::Rom;
use kenon_core::sdat::Kind;
use kenon_core::trainer_music::{
    change_path, class_songs, describe, needs, rule_text, set, songs, split_changes, stored,
    table_text, Kept, Stored, BATTLE_SONGS, EVENT, FEATURE, RULE_FILE, TABLE, TABLE_FILE,
};
use kenon_core::{changes, tables};

const CHAMPION: u16 = 1136;
/// Alder: trainer 407, class 89.
const ALDER: usize = 407;

struct Mod {
    _dir: tempfile::TempDir,
    project: Arc<Project>,
    bridge: Bridge,
}

impl Mod {
    /// The project as the app opens it again after a change.
    fn again(&self) -> Project {
        Project::open(&self.project.root).unwrap()
    }

    /// The rule and table lines of the manifest.
    fn lines(&self) -> Vec<String> {
        let mut lines = self.again().manifest.other;
        lines.retain(|l| l.starts_with("rule") || l.starts_with("table"));
        lines.sort();
        lines
    }

    fn write(&self, path: &str, text: &str) {
        modcode::write_rule(&self.project.root, path, text).unwrap();
    }

    fn write_table(&self, name: &str, text: &str) {
        modcode::new_table(&self.project.root, name).unwrap();
        modcode::write_table(&self.project.root, name, text).unwrap();
    }

    fn read(&self, path: &str) -> String {
        std::fs::read_to_string(self.project.root.join(path)).unwrap()
    }

    fn has(&self, path: &str) -> bool {
        self.project.root.join(path).exists()
    }

    fn stored(&self, trainer: usize) -> Stored {
        stored(&self.bridge, trainer).unwrap()
    }

    fn song(&self, trainer: usize) -> Option<u16> {
        self.stored(trainer).song
    }

    /// Every file of the mod with its bytes.
    fn files(&self) -> BTreeMap<String, Vec<u8>> {
        let mut out: BTreeMap<_, _> = self
            .project
            .changes()
            .into_iter()
            .map(|c| (c.path.clone(), self.read(&c.path).into_bytes()))
            .collect();
        out.insert("manifest".into(), self.lines().join("\n").into_bytes());
        out
    }

    /// Nothing of the battle music is left, in the folder or the manifest.
    fn assert_clean(&self) {
        assert!(self.lines().is_empty(), "{:?}", self.lines());
        assert!(self.project.changes().is_empty());
    }
}

fn new_mod() -> Option<Mod> {
    let path = std::env::var_os("KENON_ROM")?;
    let dir = tempfile::tempdir().unwrap();
    let project = Arc::new(Project::create(&dir.path().join("m"), "Test", None).unwrap());
    let bridge = Bridge::new(Rom::open(path.as_ref()).unwrap()).with_project(Some(project.clone()));
    Some(Mod {
        _dir: dir,
        project,
        bridge,
    })
}

/// The rule beside a table the checker loads itself, with another target.
fn check(target: &str, event: &str) -> Vec<modcode::Diagnostic> {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("m");
    Project::create(&root, "Test", None).unwrap();
    let table = table_text(&BTreeMap::from([
        (11, Kept::Game(1133)),
        (12, Kept::Added("SEQ_BGM_MINE".into())),
        (ALDER, Kept::Game(CHAMPION)),
    ]));
    assert_eq!(modcode::check_table(&table), []);
    modcode::new_table(&root, TABLE).unwrap();
    assert_eq!(modcode::write_table(&root, TABLE, &table).unwrap(), []);
    let tables = modcode::table_set(&root).unwrap();
    let text = rule_text()
        .replace("do set event.music", &format!("do set {target}"))
        .replace(EVENT, event);
    let ctx = RuleContext {
        tables: Some(&tables),
        root: Some(&root),
        ..RuleContext::default()
    };
    modcode::check_rule_ctx(&text, Some(event), ctx)
}

#[test]
fn the_checker_objects_to_nothing_but_the_new_field() {
    assert_eq!(modcode::rule_event(&rule_text()).as_deref(), Some(EVENT));
    // The same rule with a target the checker knows on this event is clean.
    assert_eq!(check("money", EVENT), []);
    // One complaint until eidos-mod has eidos's new field, none after.
    let found = check("event.music", EVENT);
    let line = rule_text()
        .lines()
        .position(|l| l.contains("event.music"))
        .unwrap() as u32
        + 1;
    assert!(found.len() <= 1, "{found:?}");
    assert!(found.iter().all(|d| d.line == line), "{found:?}");
}

#[test]
fn a_field_can_be_set_from_a_table() {
    // `do set event.<field> table.<name>[..]` on an event that has a
    // writable field now.
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("m");
    Project::create(&root, "Test", None).unwrap();
    modcode::new_table(&root, TABLE).unwrap();
    let tables = modcode::table_set(&root).unwrap();
    let text = rule_text()
        .replace(EVENT, "encounter.wild")
        .replace("event.trainer_id", "badges")
        .replace("event.music", "event.level");
    let found = modcode::check_rule_in(&text, Some("encounter.wild"), Some(&tables));
    assert_eq!(found, [], "{text}");
}

#[test]
fn set_and_back_to_the_class() {
    let Some(m) = new_mod() else { return };
    set(&m.bridge, 11, Some(CHAMPION)).unwrap();
    set(&m.bridge, 12, Some(1133)).unwrap();
    set(&m.bridge, 11, Some(1139)).unwrap();
    assert_eq!(
        [11, 12, 13].map(|t| m.song(t)),
        [Some(1139), Some(1133), None]
    );
    assert_eq!(
        m.lines(),
        [
            format!("rule = {EVENT} {RULE_FILE}"),
            format!("table = {TABLE} {TABLE_FILE}")
        ]
    );
    assert_eq!(m.read(RULE_FILE), rule_text());
    assert_eq!(
        m.read(TABLE_FILE),
        table_text(&BTreeMap::from([
            (11, Kept::Game(1139)),
            (12, Kept::Game(1133))
        ]))
    );

    set(&m.bridge, 11, None).unwrap();
    assert_eq!([11, 12].map(|t| m.song(t)), [None, Some(1133)]);
    assert_eq!(m.lines().len(), 2);
    // Nothing to remove is no error.
    set(&m.bridge, 11, None).unwrap();
    // The last one takes the rule, the table and their lines.
    set(&m.bridge, 12, None).unwrap();
    m.assert_clean();
    set(&m.bridge, 12, None).unwrap();
}

#[test]
fn refuses_what_is_not_there() {
    let Some(m) = new_mod() else { return };
    for trainer in [0, 5000, 70_000] {
        assert!(set(&m.bridge, trainer, Some(CHAMPION)).is_err());
    }
    assert!(set(&m.bridge, 11, Some(9999)).is_err());
    assert!(set(&m.bridge, 11, Some(0)).is_err());
    m.assert_clean();
}

#[test]
fn the_users_rules_stay() {
    let Some(m) = new_mod() else { return };
    // A rule of the user's for trainer 12, one for some, one that only reads.
    let own = "language 1\nrule mine on encounter.trainer\n    when event.trainer_id == 12 # Cilan\n    do set event.music 1133\n";
    let some = "language 1\nrule some on encounter.trainer\n    when badges > 3\n    do set event.music 1134\n";
    let reads = "language 1\nrule reads on encounter.trainer\n    do set money 5\n";
    set(&m.bridge, 12, Some(CHAMPION)).unwrap();
    m.write("rules/mine.rule", own);
    m.write("rules/some.rule", some);
    m.write("rules/reads.rule", reads);
    m.write_table("caps", "0 = 12 # mine\n");
    let s = m.stored(12);
    assert_eq!(s.own_rule.as_deref(), Some("rules/mine.rule"));
    let e = set(&m.bridge, 12, Some(1133)).unwrap_err().to_string();
    assert!(e.contains("rules/mine.rule"), "{e}");
    let s = m.stored(13);
    assert_eq!((s.own_rule, s.blocked), (None, None));
    assert_eq!(s.other_rules, ["rules/some.rule"]);
    // Beside the user's rule, kenon's song can go and theirs stays.
    set(&m.bridge, 13, Some(CHAMPION)).unwrap();
    set(&m.bridge, 12, None).unwrap();
    set(&m.bridge, 13, None).unwrap();
    assert!(!m.has(RULE_FILE) && !m.has(TABLE_FILE));
    assert_eq!(m.lines().len(), 4);
    assert_eq!(m.read("rules/mine.rule"), own);
    assert_eq!(m.read("rules/some.rule"), some);
    assert_eq!(m.read("rules/reads.rule"), reads);
    assert_eq!(m.read("tables/caps.txt"), "0 = 12 # mine\n");
}

/// The path that is in the way, after checking that nothing is written.
fn blocked(m: &Mod) -> String {
    let before = m.files();
    let path = m.stored(11).blocked.expect("blocked");
    for song in [Some(1133), None] {
        let e = set(&m.bridge, 11, song).unwrap_err().to_string();
        assert!(e.contains(&path), "{e}");
    }
    assert_eq!(m.files(), before);
    path
}

#[test]
fn files_edited_by_hand_stay() {
    // kenon's rule or table, changed by the user.
    let Some(m) = new_mod() else { return };
    set(&m.bridge, 11, Some(CHAMPION)).unwrap();
    m.write(RULE_FILE, &(rule_text() + "    do set money 0\n"));
    assert_eq!(blocked(&m), RULE_FILE);
    m.write(RULE_FILE, &rule_text());
    assert_eq!(m.song(11), Some(CHAMPION));
    let edited = m.read(TABLE_FILE) + "12 = 1133 # mine\n";
    modcode::write_table(&m.project.root, TABLE, &edited).unwrap();
    assert_eq!(blocked(&m), TABLE_FILE);
    // A line added in kenon's own form loses nothing, so it is taken.
    let added = edited.replace(" # mine", "");
    modcode::write_table(&m.project.root, TABLE, &added).unwrap();
    assert_eq!([11, 12].map(|t| m.song(t)), [Some(CHAMPION), Some(1133)]);

    // A table of that name the user made.
    let Some(m) = new_mod() else { return };
    m.write_table(TABLE, "1 = 2\n");
    assert_eq!(blocked(&m), TABLE_FILE);
    // The name in the manifest with another file.
    let Some(m) = new_mod() else { return };
    m.write_table("caps", "1 = 2\n");
    let manifest = m.project.root.join("eidos_mod.txt");
    let text = std::fs::read_to_string(&manifest).unwrap();
    std::fs::write(
        &manifest,
        text.replace("table = caps", "table = trainer_music"),
    )
    .unwrap();
    assert_eq!(blocked(&m), "tables/caps.txt");
}

#[test]
fn another_rule_can_read_the_table() {
    let Some(m) = new_mod() else { return };
    set(&m.bridge, 11, Some(CHAMPION)).unwrap();
    let mine = "language 1\nrule mine on encounter.trainer\n    when table.trainer_music[event.trainer_id] == 1136\n    do set money 5\n";
    m.write("rules/mine.rule", mine);
    // The table it needs stays, without songs.
    set(&m.bridge, 11, None).unwrap();
    assert!(!m.has(RULE_FILE));
    assert_eq!(m.read(TABLE_FILE), table_text(&BTreeMap::new()));
    assert_eq!(m.lines().len(), 2);
    assert_eq!(m.read("rules/mine.rule"), mine);
}

#[test]
fn half_a_pair_is_written_again() {
    // The rule or the table deleted in the mod code editor, or a manifest
    // line gone: no song is in force, and none comes back with the next.
    for part in 0..4 {
        let Some(m) = new_mod() else { return };
        set(&m.bridge, 11, Some(CHAMPION)).unwrap();
        let root = &m.project.root;
        match part {
            0 => modcode::delete_rule(root, RULE_FILE).unwrap(),
            1 => modcode::delete_table(root, TABLE).unwrap(),
            n => {
                let manifest = root.join("eidos_mod.txt");
                let text = std::fs::read_to_string(&manifest).unwrap();
                let key = ["rule = ", "table = "][n - 2];
                let kept: Vec<&str> = text.lines().filter(|l| !l.starts_with(key)).collect();
                std::fs::write(&manifest, kept.join("\n") + "\n").unwrap();
            }
        }
        assert_eq!(m.song(11), None, "{part}");
        // What is left is listed as the file it is.
        let list = changes::describe_all(&m.bridge);
        assert!(!list.is_empty());
        assert!(list.iter().all(|c| !c.path.contains('#')), "{part}");
        set(&m.bridge, 12, Some(1133)).unwrap();
        assert_eq!([11, 12].map(|t| m.song(t)), [None, Some(1133)], "{part}");
        set(&m.bridge, 12, None).unwrap();
        m.assert_clean();
    }
}

#[test]
fn more_trainers_than_eidos_has_rules() {
    let Some(m) = new_mod() else { return };
    for n in 1..=100 {
        set(&m.bridge, n, Some(CHAMPION)).unwrap();
    }
    assert_eq!(m.lines().len(), 2);
    assert!((1..=100).all(|n| m.song(n) == Some(CHAMPION)));
}

#[test]
fn listed_and_undone_by_trainer() {
    let Some(m) = new_mod() else { return };
    // Chili, a Gym Leader.
    set(&m.bridge, 11, Some(CHAMPION)).unwrap();
    // A song that is not a battle song has its own name.
    set(&m.bridge, ALDER, Some(1060)).unwrap();
    let list = changes::describe_all(&m.bridge);
    let paths: Vec<&str> = list.iter().map(|c| &*c.path).collect();
    assert_eq!(paths, [change_path(11), change_path(ALDER)]);
    assert_eq!(split_changes(&m.again(), m.project.changes()).len(), 2);
    let c = &list[0];
    assert_eq!(c.category, "Trainers");
    assert!(c.title.starts_with("Trainers: Chili"), "{}", c.title);
    let shown = |i: usize| {
        let l = &list[i].lines[0];
        [&*l.label, &*l.old, &*l.new]
    };
    assert_eq!(shown(0), ["Battle music", "Gym Leader", "Champion"]);
    assert_eq!(shown(1), ["Battle music", "Champion", "Pokecen"]);
    // Undo takes one trainer, the last one takes the files.
    changes::revert(&m.bridge, &list[0].path).unwrap();
    assert_eq!([11, ALDER].map(|t| m.song(t)), [None, Some(1060)]);
    assert_eq!(changes::describe_all(&m.bridge).len(), 1);
    changes::revert(&m.bridge, &list[1].path).unwrap();
    m.assert_clean();
}

#[test]
fn the_users_table_is_undone_with_its_line() {
    let Some(m) = new_mod() else { return };
    m.write_table("caps", "0 = 12\n");
    let list = changes::describe_all(&m.bridge);
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].path, "tables/caps.txt");
    changes::revert(&m.bridge, "tables/caps.txt").unwrap();
    m.assert_clean();
}

#[test]
fn asks_for_the_eidos_that_plays_it() {
    let Some(m) = new_mod() else { return };
    let features = Features::load(None).unwrap();
    assert_eq!(need(&m.again(), &features).version, None);
    set(&m.bridge, 11, Some(CHAMPION)).unwrap();
    assert!(uses(&m.again()).iter().any(|u| u == FEATURE));
    let n = need(&m.again(), &features);
    assert_eq!(n.version.map(|v| v.to_string()), needs());
    assert_eq!(n.because, [FEATURE]);
    // A field named only in a comment is not used.
    let text = "language 1\nrule x on encounter.trainer # event.music\n    do set money 1\n";
    set(&m.bridge, 11, None).unwrap();
    m.write("rules/x.rule", text);
    assert!(!uses(&m.again()).iter().any(|u| u == FEATURE));
}

#[test]
fn a_trainer_past_the_games() {
    let Some(m) = new_mod() else { return };
    let count = m.bridge.base_archive(92).unwrap().len();
    assert!(set(&m.bridge, count, Some(CHAMPION)).is_err());
    let alder = Member {
        arc: 92,
        index: ALDER,
    };
    let record = m.bridge.member(alder).unwrap();
    m.project.write_member(92, count, &record).unwrap();
    m.bridge.invalidate();
    set(&m.bridge, count, Some(CHAMPION)).unwrap();
    assert_eq!(m.song(count), Some(CHAMPION));
    assert!(describe(&m.bridge, &change_path(count)).is_some());
    // With the trainer gone its song can still be undone.
    changes::revert(&m.bridge, &format!("a/0/9/2/{count}")).unwrap();
    changes::revert(&m.bridge, &change_path(count)).unwrap();
    m.assert_clean();
}

#[test]
fn the_games_songs() {
    let Some(m) = new_mod() else { return };
    let sdat = m.bridge.sdat().unwrap();
    for &(id, name, label) in BATTLE_SONGS {
        assert_eq!(sdat.name(Kind::Seq, u32::from(id)), Some(name), "{label}");
    }
    // Each class's song, by the names of the classes and of their trainers.
    let by_class = class_songs(&m.bridge);
    let song = |class: usize| {
        BATTLE_SONGS
            .iter()
            .find(|b| b.0 == by_class[class])
            .unwrap()
            .2
    };
    let classes = tables::enum_values(&m.bridge, "trainerClass").unwrap();
    for (class, name) in classes.iter().enumerate() {
        match name.as_str() {
            "Leader" => assert_eq!(song(class), "Gym Leader"),
            "Elite Four" => assert_eq!(song(class), "Elite Four"),
            "Champion" => assert_eq!(song(class), "Champion"),
            "Youngster" | "Lass" | "Subway Boss" => assert_eq!(song(class), "Trainer"),
            _ => {}
        }
    }
    let list = songs(&m.bridge).unwrap();
    assert_eq!(list.len(), 179);
    let users = |label: &str| {
        let s = list.iter().find(|s| s.label.as_deref() == Some(label));
        s.unwrap().trainers.join(", ")
    };
    assert_eq!(users("Champion"), "Alder");
    assert_eq!(users("Rival"), "Cheren, Bianca");
    assert_eq!(users("Cynthia"), "Cynthia");
    assert_eq!(users("Ghetsis"), "Ghetsis");
    assert_eq!(users("N"), "N");
    assert_eq!(users("N, final battle"), "N");
    assert_eq!(users("Trainer"), "");
    let leaders = users("Gym Leader");
    for name in ["Cilan", "Chili", "Cress", "Lenora", "Burgh", "Clay", "Iris"] {
        assert!(leaders.contains(name), "{leaders}");
    }
    // The two trainers of "N, final battle" have Reshiram or Zekrom.
    for trainer in [586, 587] {
        let record = Member {
            arc: 92,
            index: trainer,
        };
        assert_eq!(
            by_class[usize::from(m.bridge.member(record).unwrap()[1])],
            1138
        );
        let party = std::cell::RefCell::new(Vec::new());
        tables::remap_member(&m.bridge, "trainerParties", trainer, "species", &|v| {
            party.borrow_mut().push(v);
            tables::Remap::Keep
        })
        .unwrap();
        assert!(party.borrow().iter().any(|&v| v == 643 || v == 644));
    }
    // The battle songs come first, in the order of the list.
    let first: Vec<u16> = list.iter().take(BATTLE_SONGS.len()).map(|s| s.id).collect();
    let order: Vec<u16> = BATTLE_SONGS.iter().map(|b| b.0).collect();
    assert_eq!(first, order);
    assert!(list.iter().all(|s| !s.added));
}

/// A second of 16-bit silence at 8000 Hz.
fn wav() -> Vec<u8> {
    let data = vec![0u8; 16_000];
    let mut out = b"RIFF".to_vec();
    out.extend((36 + data.len() as u32).to_le_bytes());
    out.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    out.extend(8000u32.to_le_bytes());
    out.extend(16_000u32.to_le_bytes());
    out.extend(b"\x02\0\x10\0data");
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(data);
    out
}

#[test]
fn a_song_of_the_mods_own() {
    let Some(m) = new_mod() else { return };
    let made = kenon_core::sound_add::add_music(&m.bridge, "My theme", &wav()).unwrap();
    let id = u16::try_from(made.id).unwrap();
    let list = songs(&m.bridge).unwrap();
    let added: Vec<&_> = list.iter().filter(|s| s.added).collect();
    assert_eq!(added.len(), 1);
    assert_eq!(added[0].id, id);
    // Right after the battle songs.
    assert_eq!(list[BATTLE_SONGS.len()].id, id);
    set(&m.bridge, 11, Some(id)).unwrap();
    // Kept by its name, never by its number.
    let s = m.stored(11);
    assert_eq!((s.song, s.added.as_deref()), (Some(id), Some(&*made.name)));
    let table = m.read(TABLE_FILE);
    assert!(table.contains(&made.name) && !table.contains(&id.to_string()));
    let entries: Vec<&str> = table.lines().filter(|l| !l.starts_with('#')).collect();
    assert_eq!(entries, ["default = 0", &format!("11 = {}", made.name)]);
    let song_name = |m: &Mod| {
        uses(&m.again())
            .iter()
            .any(|u| u == "manifest table.song_name")
    };
    assert!(song_name(&m));
    // Beside one of the game's.
    set(&m.bridge, 12, Some(CHAMPION)).unwrap();
    assert_eq!(m.song(11), Some(id));
    let shown = describe(&m.bridge, &change_path(11)).unwrap().2;
    assert_eq!(shown, "My theme");
    set(&m.bridge, 11, Some(CHAMPION)).unwrap();
    assert!(!song_name(&m));
    set(&m.bridge, 11, Some(id)).unwrap();
    // With the sound gone the choice is still there, and can be undone.
    changes::revert(&m.bridge, "wb_sound_data.sdat").unwrap();
    let s = m.stored(11);
    assert_eq!((s.song, s.added), (None, Some(made.name)));
    changes::revert(&m.bridge, &change_path(11)).unwrap();
    set(&m.bridge, 12, None).unwrap();
    m.assert_clean();
}
