//! Following Pokemon: `eidos/tables/followers.txt` and its pictures, on the
//! real game (KENON_ROM).

use std::sync::Arc;

use kenon_core::bridge::{encode_png, Bridge};
use kenon_core::followers::{self, Air, Key, Sex, FILE};
use kenon_core::image::Rgba;
use kenon_core::min_eidos::{need, Features};
use kenon_core::project::Project;
use kenon_core::rom::Rom;

fn bridge() -> Option<(Bridge, tempfile::TempDir)> {
    let path = std::env::var_os("KENON_ROM")?;
    let dir = tempfile::tempdir().unwrap();
    let project = Arc::new(Project::create(&dir.path().join("m"), "Test", None).unwrap());
    let bridge = Bridge::new(Rom::open(path.as_ref()).unwrap()).with_project(Some(project));
    Some((bridge, dir))
}

fn key(species: u16) -> Key {
    Key {
        species,
        form: 0,
        sex: Sex::Any,
        shiny: false,
    }
}

/// A sheet of plain squares, one shade per frame.
fn sheet(width: usize, height: usize) -> Vec<u8> {
    let mut img = Rgba::new(width, height);
    for y in 4..height {
        for x in 0..width {
            if x % 32 > 3 {
                let c = [((x / 32) * 24) as u8, 80, 160, 255];
                img.pixels[(y * width + x) * 4..][..4].copy_from_slice(&c);
            }
        }
    }
    encode_png(&img)
}

fn file(b: &Bridge) -> String {
    std::fs::read_to_string(b.project().unwrap().root.join(FILE)).unwrap_or_default()
}

#[test]
fn the_games_own_are_listed() {
    let Some((b, _dir)) = bridge() else { return };
    let all = followers::list(&b).unwrap();
    assert!(!all.on);
    assert_eq!(all.list.len(), 649);
    for f in &all.list {
        assert_eq!(f.sprites.is_empty(), f.species > 493, "{}", f.species);
        for s in &f.sprites {
            assert!(s.frames == 6 || s.frames == 8, "{}", f.species);
        }
    }
    assert_eq!(all.list.iter().filter(|f| f.later).count(), 53);
    assert!(followers::frame(&b, key(7), 2).unwrap().is_some());
    assert!(followers::frame(&b, key(501), 2).unwrap().is_none());
}

#[test]
fn a_sprite_is_added_and_taken_away() {
    let Some((b, _dir)) = bridge() else { return };
    let root = b.project().unwrap().root.clone();
    followers::set_sprite(&b, key(501), &sheet(192, 32)).unwrap();
    followers::set_on(&b, true).unwrap();
    let large = Key {
        form: 1,
        sex: Sex::Female,
        shiny: true,
        ..key(521)
    };
    followers::set_sprite(&b, large, &sheet(384, 64)).unwrap();
    followers::set_sprite(&b, key(1), &sheet(256, 32)).unwrap();
    let text = file(&b);
    assert!(text.contains("\nfollowing = on\n"), "{text}");
    assert!(
        text.contains("\n501 = eidos/sprites/follow/501.png\n"),
        "{text}"
    );
    assert!(
        text.contains("\n521 form 1 female shiny = eidos/sprites/follow/521-form1-female-shiny.png like 0x10EF\n"),
        "{text}"
    );
    let all = followers::list(&b).unwrap();
    assert!(all.on && all.bad_lines.is_empty());
    let s = &all.list[500].sprites[0];
    assert_eq!((s.source, s.frames, s.width), ("mod", 6, 32));
    assert!(s.problem.is_none());
    let bulbasaur = &all.list[0].sprites[0];
    assert!(bulbasaur.over_game && bulbasaur.source == "mod");
    assert_eq!(all.list[520].sprites[0].width, 64);
    // The manifest asks for the eidos that reads the file.
    let features = Features::load(None).unwrap();
    let n = need(b.project().unwrap(), &features);
    assert_eq!(
        format!("{:?}", n).matches("[0, 3, 1]").count().min(1),
        1,
        "{n:?}"
    );
    // What it says about flying stays with a new picture.
    followers::set_air(&b, large, Air::Flies).unwrap();
    followers::set_sprite(&b, large, &sheet(384, 64)).unwrap();
    assert!(file(&b).contains("female-shiny.png like 0x10EF flies\n"));
    assert_eq!(
        followers::list(&b).unwrap().list[520].sprites[0].air,
        Air::Flies
    );
    followers::set_air(&b, large, Air::Auto).unwrap();
    assert!(file(&b).contains("female-shiny.png like 0x10EF\n"));
    assert!(followers::set_air(&b, key(7), Air::Walks).is_err());
    // Away again: the game's shows, the pictures go.
    for k in [key(501), large, key(1)] {
        followers::remove_sprite(&b, k).unwrap();
    }
    assert!(!root.join("eidos/sprites/follow/501.png").exists());
    assert_eq!(
        followers::list(&b).unwrap().list[0].sprites[0].source,
        "game"
    );
    followers::set_on(&b, false).unwrap();
    assert!(!root.join(FILE).exists());
}

#[test]
fn a_wrong_sheet_is_refused_and_a_bad_line_shown() {
    let Some((b, _dir)) = bridge() else { return };
    let e = followers::set_sprite(&b, key(501), &sheet(160, 32)).unwrap_err();
    assert!(e.to_string().contains("160x32"), "{e}");
    let root = b.project().unwrap().root.clone();
    std::fs::create_dir_all(root.join("eidos/tables")).unwrap();
    std::fs::write(
        root.join(FILE),
        "# mine\n25 = gone.png\n502 = 0x101A   # like Pikachu\nnonsense\n",
    )
    .unwrap();
    b.invalidate();
    let all = followers::list(&b).unwrap();
    assert_eq!(all.bad_lines.len(), 1);
    assert_eq!(all.bad_lines[0].0, 4);
    assert!(all.list[24].sprites.iter().any(|s| s.problem.is_some()));
    assert_eq!(all.list[501].sprites[0].source, "mod");
    // What kenon does not write stays.
    followers::set_stays(&b, 143, true).unwrap();
    assert!(followers::list(&b).unwrap().list[142].stays);
    followers::set_stays(&b, 143, false).unwrap();
    assert_eq!(
        file(&b),
        "# mine\n25 = gone.png\n502 = 0x101A   # like Pikachu\nnonsense\n"
    );
}

#[test]
fn a_removed_species_takes_its_lines_along() {
    let Some((b, _dir)) = bridge() else { return };
    let p = b.project().unwrap().clone();
    std::fs::create_dir_all(p.root.join("eidos/tables")).unwrap();
    std::fs::write(
        p.root.join(FILE),
        "715 = 0x1000\n716 form 2 = 0x1001 # b\n716 form 3 = 0x1002\n25 = 0x1003\n",
    )
    .unwrap();
    followers::remove_form(&p, 716, 2).unwrap();
    followers::remove_species(&p, 715).unwrap();
    assert_eq!(file(&b), "715 form 2 = 0x1002\n25 = 0x1003\n");
}
