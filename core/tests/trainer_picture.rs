//! A trainer sprite's battle picture against the user's ROM. Set
//! `KENON_ROM` to run it; without it, it passes without doing anything.

use std::sync::Arc;

use kenon_core::bridge::{Bridge, Member};
use kenon_core::catalog;
use kenon_core::ncgr::Ncgr;
use kenon_core::project::Project;
use kenon_core::rom::Rom;
use kenon_core::trainer_picture::{follow, repair};

const fn member(index: usize) -> Member {
    Member { arc: 72, index }
}

#[test]
fn an_edited_trainer_changes_in_battle_too() {
    let Some(path) = std::env::var_os("KENON_ROM") else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let project = Arc::new(Project::create(&dir.path().join("m"), "Test", None).unwrap());
    let bridge = Bridge::new(Rom::open(path.as_ref()).unwrap()).with_project(Some(project.clone()));

    // Laid from the game's own sheets, every battle picture comes out as
    // the game's: nothing is written.
    let graphics = bridge.base_archive(72).unwrap().len() / 8;
    assert_eq!(graphics, 95);
    for g in 0..graphics {
        follow(&bridge, member(8 * g)).unwrap();
    }
    assert!(project.members(72).is_empty());

    // Tile 64 is the first of the second piece: column 8, row 0.
    let sheet = Ncgr::parse(&bridge.member(member(16)).unwrap()).unwrap();
    let mut tiles: Vec<Vec<u8>> = (0..sheet.tile_count())
        .map(|t| sheet.tile(t, false, false).to_vec())
        .collect();
    tiles[64] = vec![5; 64];
    catalog::save_sheet(&bridge, member(16), &tiles).unwrap();
    assert_eq!(project.members(72), [16, 17]);
    let battle = Ncgr::parse(&bridge.member(member(17)).unwrap()).unwrap();
    assert_eq!(battle.tile(8, false, false), [5; 64]);

    // A project with the sheet alone gets its battle picture.
    project.revert_member(72, 17).unwrap();
    bridge.invalidate();
    assert_eq!(repair(&bridge), 1);
    assert_eq!(project.members(72), [16, 17]);
    assert_eq!(repair(&bridge), 0);

    catalog::revert(&bridge, member(16)).unwrap();
    assert!(project.members(72).is_empty());

    // N is animated: his sheet leaves the battle picture alone.
    tiles[64] = vec![4; 64];
    catalog::save_sheet(&bridge, member(8 * 37), &tiles).unwrap();
    assert_eq!(project.members(72), [8 * 37]);
}
