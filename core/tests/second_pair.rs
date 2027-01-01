//! Black 2 and White 2 (`KENON_GAME2`: a ROM or a folder unpacked from one):
//! the tables and names read, and a mod's part for them goes where eidos
//! looks for it.

use std::sync::Arc;

use kenon_core::bridge::{Bridge, Member};
use kenon_core::pair::Pair;
use kenon_core::project::Project;
use kenon_core::tables::{self, Edit};

fn bridge(games: &[&str]) -> Option<(Bridge, tempfile::TempDir)> {
    let path = std::env::var_os("KENON_GAME2")?;
    let dir = tempfile::tempdir().unwrap();
    let mut project = Project::create(&dir.path().join("m"), "Test", None).unwrap();
    project.manifest.set_games(games);
    project.save_meta().unwrap();
    let project = Project::open(&project.root).unwrap().for_pair(Pair::Second);
    let source = kenon_core::source::open(path.as_ref()).1.expect("the game");
    let bridge = Bridge::new(source).with_project(Some(Arc::new(project)));
    Some((bridge, dir))
}

const ALL: [&str; 4] = ["black", "white", "black2", "white2"];

#[test]
fn every_table_reads() {
    let Some((b, _dir)) = bridge(&["black2", "white2"]) else {
        return;
    };
    assert_eq!(b.pair(), Pair::Second);
    for (id, at, name) in [
        ("species", 1, "Bulbasaur"),
        ("species", 646, "Kyurem"),
        ("moves", 400, "Night Slash"),
        ("items", 638, "Reveal Glass"),
        ("evolutions", 1, "Bulbasaur"),
        ("learnsets", 501, "Oshawott"),
        ("trainers", 1, ""),
        ("encounters", 0, ""),
        ("trades", 1, ""),
    ] {
        let list = tables::entries(&b, id).unwrap_or_else(|e| panic!("{id}: {e}"));
        let found = &list.iter().find(|e| e.index == at).unwrap().name;
        println!("{id}: {} entries, {at} {found}", list.len());
        assert!(found.contains(name), "{id} {at}: {found}");
        tables::record(&b, id, at, 0).unwrap_or_else(|e| panic!("{id} {at}: {e}"));
    }
}

#[test]
fn an_edit_goes_to_the_second_pairs_part() {
    for (games, folder) in [(&ALL[..], "games/bw2/"), (&ALL[2..], "")] {
        let Some((b, _dir)) = bridge(games) else {
            return;
        };
        let project = b.project().unwrap().clone();
        let mut edit = Edit::default();
        edit.values.insert("baseHp".into(), 200);
        tables::save(&b, "species", 501, &edit).unwrap();
        let file = project.root.join(format!("{folder}a/0/1/6/501"));
        let bytes = std::fs::read(&file).unwrap();
        assert_eq!((bytes.len(), bytes[0]), (76, 200));
        // trainers sit one archive earlier there
        let member = Member { arc: 92, index: 5 };
        let trainer = b.member(member).unwrap();
        project.write_member(92, 5, &trainer).unwrap();
        assert!(project.root.join(format!("{folder}a/0/9/1/5")).is_file());
        let paths: Vec<String> = project.changes().into_iter().map(|c| c.path).collect();
        assert_eq!(paths, ["a/0/1/6/501", "a/0/9/1/5"]);
    }
}

#[test]
fn new_entries_are_refused_for_now() {
    let Some((b, _dir)) = bridge(&ALL) else {
        return;
    };
    let e = kenon_core::content::add(&b, "moves", 1, "New").unwrap_err();
    assert!(e.to_string().contains("not in kenon yet"), "{e}");
}

#[test]
fn trainer_classes_have_their_songs() {
    let Some((b, _dir)) = bridge(&["black2", "white2"]) else {
        return;
    };
    let songs = kenon_core::trainer_music::class_songs(&b);
    assert_eq!(songs.len(), 236);
    let common = songs.iter().filter(|&&s| s == 0x46A).count();
    println!("{common} classes play the common song");
    assert!(common > 150, "{common}");
    // a Gym Leader's, the Champion's and N's song are some class's
    for song in [1132, 1137, 1262] {
        assert!(songs.contains(&song), "{song}");
    }
}

#[test]
fn trainers_a_hack_adds_are_listed() {
    let Some((b, _dir)) = bridge(&["black2"]) else {
        return;
    };
    let game = tables::entries(&b, "trainers").unwrap().len();
    let (arc, index) = (92, 5);
    let trainer = b.member(Member { arc, index }).unwrap();
    b.project()
        .unwrap()
        .write_member(92, game + 1, &trainer)
        .unwrap();
    b.invalidate();
    let list = tables::entries(&b, "trainers").unwrap();
    assert_eq!(list.len(), game + 2);
    tables::record(&b, "trainers", game + 1, 0).unwrap();
}

#[test]
fn a_table_rule_needs_the_eidos_that_runs_it() {
    use kenon_core::min_eidos::uses;
    use kenon_core::modcode;
    let dir = tempfile::tempdir().unwrap();
    for (games, needs) in [(&ALL[..2], false), (&ALL[2..], true), (&ALL[..], true)] {
        let root = dir.path().join(format!("{}{needs}", games.len()));
        let mut project = Project::create(&root, "Test", None).unwrap();
        project.manifest.set_games(games);
        project.save_meta().unwrap();
        modcode::new_table(&root, "caps").unwrap();
        let rule = "language 1\nrule cap on mon.exp\n    when level[event.mon] >= table.caps[badges]\n    do set event.amount 0\n";
        modcode::write_rule(&root, "rules/cap.rule", rule).unwrap();
        let used = uses(&Project::open(&root).unwrap());
        assert_eq!(
            used.iter().any(|u| u == "rules bw2 table"),
            needs,
            "{games:?}"
        );
    }
}
