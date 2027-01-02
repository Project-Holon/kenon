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
fn new_entries_and_species_work_in_bw2() {
    let Some((b, _dir)) = bridge(&["black2", "white2"]) else {
        return;
    };
    let mv = kenon_core::content::add(&b, "moves", 1, "Moonblast").unwrap();
    assert_eq!(mv, 560);
    let item = kenon_core::content::add(&b, "items", 1, "Pixie Plate").unwrap();
    assert_eq!(item, 639);
    let ab = kenon_core::content::add(&b, "abilities", 1, "Pixilate").unwrap();
    assert_eq!(ab, 165);
    let ty = kenon_core::types::add(&b, "Fairy", 0).unwrap();
    assert_eq!(ty, 17);
    let mon = kenon_core::species_add::add(&b, 25, "Sylveon", None).unwrap();
    assert_eq!(mon, 754);
    assert!(kenon_core::species_add::layout(&b).species.contains(&754));
    let tr = kenon_core::content::add(&b, "trainers", 1, "New Trainer").unwrap();
    assert_eq!(tr, 814);
    let st = kenon_core::starters::game(&b).unwrap();
    assert_eq!(st.species, [495, 498, 501]);
    assert_eq!(st.level, 5);
    kenon_core::starters::set(
        &b,
        &kenon_core::starters::Starters {
            species: [1, 4, 7],
            level: 10,
        },
    )
    .unwrap();
    let st2 = kenon_core::starters::current(&b).unwrap();
    assert_eq!(st2.species, [1, 4, 7]);
    assert_eq!(st2.level, 10);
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
    // Unused slot `game` between vanilla trainers and `game + 1` is skipped.
    assert_eq!(list.len(), game + 1);
    assert!(list.iter().any(|e| e.index == game + 1));
    tables::record(&b, "trainers", game + 1, 0).unwrap();
}

#[test]
fn templates_work_in_bw2() {
    let Some((b, _dir)) = bridge(&["black2", "white2"]) else {
        return;
    };
    let path = std::path::Path::new(r"F:\dev\kenon-templates\gen6.json");
    if !path.is_file() {
        return;
    }
    let t = kenon_core::templates::Template::parse(&std::fs::read(path).unwrap()).unwrap();
    let mut picks = kenon_core::templates::Picks::default();
    picks.species.insert("sylveon".into());
    picks.update_types = true;
    let plan = kenon_core::templates::plan(&b, &t, &picks).unwrap();
    assert!(plan.refused.is_empty(), "{:?}", plan.refused);
    let report = kenon_core::templates::apply(&b, &t, &picks, &mut |_, _, _| {}, &mut |_, _| None)
        .unwrap();
    assert!(report.added.iter().any(|(_, _, n)| n == "Sylveon"));
    assert_eq!(report.updated_types, 25);
    assert!(kenon_core::species_add::layout(&b).species.iter().all(|&id| id >= 754));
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

#[test]
fn what_a_player_finds() {
    use kenon_core::finds;
    let Some((b, _dir)) = bridge(&["black2", "white2"]) else {
        return;
    };
    let game = finds::game(&b);
    println!("{game:?}");
    assert_eq!((game.pickup_common[0], game.pickup_rare[2]), (17, 221));
    assert_eq!((game.dust[0], game.dust.len()), (548, 17));
    assert_eq!(
        (game.dust_rare[9], game.dust_last.as_slice()),
        (110, &[229][..])
    );
    assert_eq!(
        (game.shadow.len(), game.shadow_rare.as_slice()),
        (6, &[571][..])
    );
    assert_eq!((game.spot_steps, game.spot_chance), (None, None));
    assert_eq!(
        (game.grotto_steps, game.grotto_chance),
        (Some(256), Some(5))
    );
    assert_eq!(game.grottoes.len(), 20);
    let weights = [1, 4, 15, 1, 4, 10, 25, 1, 4, 10, 25];
    assert!(game.grottoes.values().all(|w| *w == weights));

    // What the mod changes, and only that, goes into its tables.
    let mut mine = game.clone();
    mine.pickup_common[2] = 288;
    mine.dust = vec![72, 73, 73];
    (mine.spot_steps, mine.spot_chance) = (Some(0), Some(100));
    mine.grotto_steps = Some(1);
    mine.grotto_all = vec![1, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0];
    finds::write(&b, &mine).unwrap();
    assert_eq!(finds::read(&b), mine);
    let text = |t| std::fs::read_to_string(b.project().unwrap().table_path(t)).unwrap();
    assert_eq!(text("pickup"), "# Written by kenon.\ncommon.3 = 288\n");
    assert_eq!(
        text("special_spots"),
        "# Written by kenon.\nsteps = 0\nchance = 100\ndust = 72 73 73\n"
    );
    assert_eq!(
        text("grottoes"),
        "# Written by kenon.\nsteps = 1\nall = 1 1 1 0 0 0 0 0 0 0 0\n"
    );
    finds::write(&b, &game).unwrap();
    assert!(!b.project().unwrap().table_path("pickup").exists());
}

#[test]
fn trainer_front_and_back_sprites_can_be_added_in_bw2() {
    let Some((b, _dir)) = bridge(&["bw2"]) else {
        return;
    };

    let before_front = kenon_core::catalog::named_sheets(&b, 72)
        .expect("front sheets")
        .as_deref()
        .expect("some")
        .len();
    let new_front = kenon_core::trainer_picture::add_sprite(&b, 72, Some(0)).expect("add front");
    assert_eq!(new_front, before_front);
    let after_front = kenon_core::catalog::named_sheets(&b, 72)
        .expect("front sheets after")
        .as_deref()
        .expect("some")
        .len();
    assert_eq!(after_front, before_front + 1);

    let before_back = kenon_core::catalog::named_sheets(&b, 73)
        .expect("back sheets")
        .as_deref()
        .expect("some")
        .len();
    let new_back = kenon_core::trainer_picture::add_sprite(&b, 73, Some(0)).expect("add back");
    assert_eq!(new_back, before_back);
    let after_back = kenon_core::catalog::named_sheets(&b, 73)
        .expect("back sheets after")
        .as_deref()
        .expect("some")
        .len();
    assert_eq!(after_back, before_back + 1);
}
