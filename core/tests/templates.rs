//! Templates against the user's ROM (`KENON_ROM`): a small one made here.

use std::collections::BTreeSet;
use std::sync::Arc;

use kenon_core::bridge::{Bridge, Member};
use kenon_core::project::Project;
use kenon_core::rom::Rom;
use kenon_core::templates::{apply, notes, plan, Picks, Ref, Template};
use kenon_core::{catalog, content, evolutions, gimmicks, species_abilities, species_add};

const SMALL: &str = r#"{
 "format": 1, "id": "small", "name": "Small",
 "types": [{"key": "fairy", "name": {"en": "Fairy", "fr": "Fée"}, "attack": {"15": 8}, "defend": {"15": 0}, "color": "F7B5F7"}],
 "items": [{"key": "venusaurite", "id": 641, "name": {"en": "Venusaurite"}, "text": {"en": "A stone."}, "like": 72, "values": {"price": 0}}],
 "abilities": [{"key": "pixilate", "id": 182, "name": {"en": "Pixilate"}, "text": {"en": "Fairy moves."}, "effect": "pixilate"},
  {"key": "far", "id": 300, "name": {"en": "Far"}, "text": {"en": "A far one."}, "effect": "code damaged", "rules": ["    when event.point == 75 && battle_value[4] == event.owner\n    do battle stat event.owner, 2, 1"]}],
 "moves": [{"key": "moonblast", "id": 585, "name": {"en": "Moonblast", "fr": "Pouvoir Lunaire"}, "text": {"en": "Borrows the power of the moon."}, "like": 296, "values": {"power": 95, "pp": 15}, "refs": {"type": "fairy"}}],
 "species": [{"key": "sylveon", "id": 765, "number": 700, "name": {"en": "Sylveon", "fr": "Nymphali"}, "kind": {"en": "Intertwining Pokémon"}, "text": {"en": "It walks with its Trainer."}, "like": 133,
  "values": {"baseHp": 95, "baseSpeed": 60, "baseSpAttack": 110}, "refs": {"type1": "fairy", "type2": "fairy", "ability1": 56, "ability2": 0, "hiddenAbility": "far"},
  "level": [["moonblast", 1], [33, 5]], "machine": [63], "egg": [45], "from": {"species": 133, "when": "level happiness=160 knows_type={fairy}"}}],
 "forms": [{"key": "venusaur-mega", "id": 1300, "species": 3, "kind": "mega", "name": {"en": "Mega Venusaur"}, "values": {"baseHp": 80, "baseAttack": 100}, "refs": {"type1": 11, "type2": 3, "ability1": 47, "ability2": 0, "hiddenAbility": 0}, "item": "venusaurite"}]
}"#;

fn bridge(root: &std::path::Path) -> Option<Bridge> {
    let path = std::env::var_os("KENON_ROM")?;
    let project = if root.join("eidos_mod.txt").exists() {
        Project::open(root).unwrap()
    } else {
        Project::create(root, "Test", None).unwrap()
    };
    Some(Bridge::new(Rom::open(path.as_ref()).unwrap()).with_project(Some(Arc::new(project))))
}

fn picks() -> Picks {
    Picks {
        species: BTreeSet::from(["sylveon".to_string()]),
        forms: BTreeSet::from([Ref::Game(3)]),
        ..Picks::default()
    }
}

/// The template's walking sprites for the game's Pokemon: where the mod has
/// none, and only when asked for.
#[test]
fn walking_sprites_of_the_games_pokemon() {
    let dir = tempfile::tempdir().unwrap();
    let Some(b) = bridge(&dir.path().join("mod")) else {
        return;
    };
    let mut t = Template::parse(SMALL.as_bytes()).unwrap();
    let key = |species, shiny| kenon_core::followers::Key {
        species,
        form: 0,
        sex: kenon_core::followers::Sex::Any,
        shiny,
    };
    t.walking = vec![key(494, false), key(494, true), key(501, false)];
    let sheet = |v: u8| {
        let mut rgba = vec![0; 192 * 32 * 4];
        rgba[..4].copy_from_slice(&[v, 0, 0, 255]);
        kenon_core::image::encode_png(&kenon_core::image::Rgba {
            width: 192,
            height: 32,
            pixels: rgba,
        })
    };
    let own = sheet(8);
    kenon_core::followers::set_sprite(&b, key(501, false), &own).unwrap();
    let before = b.project().unwrap().data.join("eidos/tables/followers.txt");
    let picks = Picks {
        walking: true,
        ..Picks::default()
    };
    assert_eq!(plan(&b, &t, &Picks::default()).unwrap().walking, 0);
    assert_eq!(plan(&b, &t, &picks).unwrap().walking, 2);
    let mut asked = Vec::new();
    let r = apply(&b, &t, &picks, &mut |_, _, _| {}, &mut |k, f| {
        asked.push(format!("{k}/{f}"));
        Some(sheet(200))
    })
    .unwrap();
    assert_eq!((r.walking, &r.notes[..]), (2, &[][..]));
    assert_eq!(asked, ["walking/494.png", "walking/494-shiny.png"]);
    let text = std::fs::read_to_string(before).unwrap();
    assert!(
        text.contains("\n494 shiny = eidos/sprites/follow/494-shiny.png"),
        "{text}"
    );
    assert_eq!(text.matches("501 =").count(), 1);
}

#[test]
fn a_pokemon_comes_with_what_it_needs_at_its_numbers() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("m");
    let Some(b) = bridge(&root) else { return };
    let t = Template::parse(SMALL.as_bytes()).unwrap();
    let p = plan(&b, &t, &picks()).unwrap();
    assert!(p.refused.is_empty() && p.conflicts.is_empty());
    assert!(p.picks.moves.contains("moonblast") && p.picks.types.contains("fairy"));
    assert!(p.picks.items.contains("venusaurite") && p.picks.abilities.contains("far"));
    let r = apply(&b, &t, &picks(), &mut |_, _, _| {}, &mut |_, _| None).unwrap();
    assert_eq!((r.added.len(), r.forms.len()), (5, 1), "{r:?}");
    assert!(r.moved.is_empty());

    let b = bridge(&root).unwrap();
    let project = b.project().unwrap();
    assert_eq!(species_add::layout(&b).species, BTreeSet::from([765]));
    assert_eq!(content::added(&b, "moves").unwrap().ids, vec![585]);
    let rec = b
        .member(Member {
            arc: 16,
            index: 765,
        })
        .unwrap();
    assert_eq!(
        (rec[0], rec[3], rec[4], rec[6], rec[7]),
        (95, 60, 110, 17, 17)
    );
    // The hidden ability is past the record's range: in the table.
    assert_eq!(rec[26], 0);
    assert_eq!(species_abilities::of(&b, 765), Some([56, 0, 300]));
    let level = b
        .member(Member {
            arc: 18,
            index: 765,
        })
        .unwrap();
    assert_eq!(level[..8], [73, 2, 1, 0, 33, 0, 5, 0]);
    assert_eq!(catalog::text_bank(&b, 2, 70).unwrap()[765], "Sylveon");
    assert_eq!(project.msg_lines_in(2, 70, Some("fr"))[&765], "Nymphali");
    assert_eq!(
        evolutions::all(project),
        vec![(
            (133, None),
            (765, None),
            "level happiness=160 knows_type=fairy".to_string()
        )]
    );
    // The Mega Evolution: a form with its own record, and its stone.
    assert_eq!(species_add::form_slot(&b, 3, 1), Some(1300));
    assert_eq!(
        b.member(Member {
            arc: 16,
            index: 1300
        })
        .unwrap()[1],
        100
    );
    let mega = gimmicks::read(project, "mega").unwrap();
    assert_eq!(
        (mega.rows[0].species, mega.rows[0].target, mega.rows[0].item),
        (3, Some(1), Some(641))
    );
    let rule = std::fs::read_to_string(root.join("rules/far.rule")).unwrap();
    assert!(
        rule.contains("event.id == 300 && event.kind == 4"),
        "{rule}"
    );

    // Again: nothing is added twice.
    let r = apply(&b, &t, &picks(), &mut |_, _, _| {}, &mut |_, _| None).unwrap();
    assert!(r.added.is_empty() && r.forms.is_empty(), "{r:?}");

    // Removing an entry forgets its number and its rule.
    content::remove(&b, "abilities", 300).unwrap();
    let b = bridge(&root).unwrap();
    assert!(!notes(b.project().unwrap())["abilities"].contains_key("far"));
    assert!(!root.join("rules/far.rule").exists());
    assert_eq!(species_abilities::of(&b, 765), None);
}

#[test]
fn what_the_mod_has_already_is_a_conflict() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("m");
    let Some(b) = bridge(&root) else { return };
    content::add(&b, "moves", 85, "Moonblast").unwrap();
    let b = bridge(&root).unwrap();
    // A Pokemon of the mod's own at Sylveon's number.
    let own = species_add::New {
        id: Some(765),
        from: 25,
        name: "Voltwing".into(),
        sprite: None,
    };
    species_add::add_all(&b, &[own]).unwrap();
    let b = bridge(&root).unwrap();
    let t = Template::parse(SMALL.as_bytes()).unwrap();
    let p = plan(&b, &t, &picks()).unwrap();
    let met: Vec<(&str, usize, bool)> = p
        .conflicts
        .iter()
        .map(|c| (c.key.as_str(), c.number, c.same_name))
        .collect();
    assert_eq!(met, vec![("moonblast", 560, true), ("sylveon", 765, false)]);
    let r = apply(&b, &t, &picks(), &mut |_, _, _| {}, &mut |_, _| None).unwrap();
    // The mod's own Moonblast is used; Sylveon goes elsewhere.
    assert_eq!(r.moved.len(), 1);
    let b = bridge(&root).unwrap();
    let id = notes(b.project().unwrap())["species"]["sylveon"];
    assert_ne!(id, 765);
    let level = b.member(Member { arc: 18, index: id }).unwrap();
    assert_eq!(level[..2], 560u16.to_le_bytes());
    // Thunderbolt's power: the mod's own stays as it was.
    assert_eq!(
        b.member(Member {
            arc: 21,
            index: 560
        })
        .unwrap()[3],
        95
    );
}

#[test]
fn a_template_cannot_bring_lines_of_its_own() {
    for (from, to) in [
        ("\"key\": \"far\"", "\"key\": \"../far\""),
        (
            "\"effect\": \"pixilate\"",
            "\"effect\": \"pixilate\\n1 = 2\"",
        ),
        ("\"format\": 1", "\"format\": 2"),
    ] {
        let bad = SMALL.replace(from, to);
        assert!(Template::parse(bad.as_bytes()).is_err(), "{to}");
    }
}

/// A gimmick line comes with the item it names, and the item brings its move.
#[test]
fn gimmick_lines_of_the_items_picked() {
    let dir = tempfile::tempdir().unwrap();
    let Some(b) = bridge(&dir.path().join("mod")) else {
        return;
    };
    let mut t = Template::parse(SMALL.as_bytes()).unwrap();
    let line = |table: &str, line: &str| kenon_core::templates::Line {
        table: table.into(),
        line: line.into(),
    };
    t.lines = vec![
        line(
            "z_moves",
            "type {fairy} = item={venusaurite} zmove={moonblast}",
        ),
        line(
            "z_moves",
            "{venusaur-mega@} = item={venusaurite} move=33 zmove={moonblast}",
        ),
        line("gimmick_items", "{venusaurite} = tera={fairy}"),
        line("tera", "{venusaurite}"),
    ];
    t.moves[0].animation = Some("variant @v0\n@v0:\n    EndScript".into());
    let picks = Picks {
        items: BTreeSet::from(["venusaurite".to_string()]),
        ..Picks::default()
    };
    let go = |p: &Picks| apply(&b, &t, p, &mut |_, _, _| {}, &mut |_, _| None).unwrap();
    go(&picks);
    let project = b.project().unwrap();
    let text = |f: &str| {
        std::fs::read_to_string(project.data.join("eidos/tables").join(f)).unwrap_or_default()
    };
    let fairy = 17;
    let first = format!("type {fairy} = item=641 zmove=585");
    assert!(
        text("z_moves.txt").contains(&first),
        "{}",
        text("z_moves.txt")
    );
    // The form is not there yet.
    assert!(!text("z_moves.txt").contains("move=33"));
    assert!(text("gimmick_items.txt").contains(&format!("641 = tera={fairy}")));
    assert!(gimmicks::read(project, "tera").unwrap().on);
    assert!(kenon_core::move_anims::has_own(project, 585));
    gimmicks::put(project, "z", "3.1 = item=641 move=33 zmove=585").unwrap();
    gimmicks::put(project, "z", "3.1 = item=641 move=33 zmove=586").unwrap();
    assert_eq!(gimmicks::read(project, "z").unwrap().rows.len(), 2);
}

/// A drawn footprint becomes the Pokemon's own; one without gets none.
#[test]
fn footprints_of_new_pokemon() {
    let dir = tempfile::tempdir().unwrap();
    let Some(b) = bridge(&dir.path().join("mod")) else {
        return;
    };
    let mut t = Template::parse(SMALL.as_bytes()).unwrap();
    t.species[0].entry.pictures = vec!["footprint.png".into()];
    // One dot, at x 9, y 2.
    let mut pixels = vec![0; 16 * 16 * 4];
    pixels[(2 * 16 + 9) * 4 + 3] = 255;
    let png = kenon_core::image::encode_png(&kenon_core::image::Rgba {
        width: 16,
        height: 16,
        pixels,
    });
    let r = apply(&b, &t, &picks(), &mut |_, _, _| {}, &mut |_, f| {
        (f == "footprint.png").then(|| png.clone())
    })
    .unwrap();
    assert!(
        r.notes.iter().all(|n| !n.contains("footprint")),
        "{:?}",
        r.notes
    );
    // Read back as the game reads it, and the filler beside it is the game's.
    let print = kenon_core::footprints::print(&b, 765).unwrap();
    let pressed: Vec<usize> = (0..256).filter(|&i| print[i] != 0).collect();
    assert_eq!(pressed, [2 * 16 + 9]);
    let file = |index| b.member(Member { arc: 167, index }).unwrap();
    assert_eq!(
        file(765 + 5)[0x30 + 64..][..64],
        file(1 + 5)[0x30 + 64..][..64]
    );
    assert_eq!(file(765 + 5)[0x30 + 5 * 32 + 2 * 4], 0x40);
    // Pikachu has one, Onix and one that is taken away have none.
    assert!(kenon_core::footprints::print(&b, 25).is_some());
    assert!(kenon_core::footprints::print(&b, 95).is_none());
    kenon_core::template_pictures::no_footprint(&b, 765).unwrap();
    assert!(kenon_core::footprints::print(&b, 765).is_none());
}
