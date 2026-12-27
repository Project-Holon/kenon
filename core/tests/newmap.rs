//! Maps a mod adds, against the user's ROM. Set `KENON_ROM` to run it.

use std::path::Path;
use std::sync::Arc;

use kenon_core::bridge::Bridge;
use kenon_core::project::Project;
use kenon_core::rom::Rom;
use kenon_core::{changes, fielditems, newmap, scripts, world, zonemap};

/// Accumula Town and its Pokemon Center's door.
const TOWN: usize = 397;
const CENTER: usize = 398;

fn open(rom: &Path, root: &Path) -> Bridge {
    let project = Project::open(root).unwrap();
    Bridge::new(Rom::open(rom).unwrap()).with_project(Some(Arc::new(project)))
}

fn warp(b: &Bridge, zone: usize, index: usize) -> (i64, i64) {
    let map = zonemap::zone_map(b, zone).unwrap();
    let ev = map
        .events
        .iter()
        .find(|e| e.kind == "warp" && e.index == index)
        .unwrap();
    let v = |k: &str| ev.values.iter().find(|v| v.key == k).unwrap().value;
    (v("zoneId"), v("exitId"))
}

#[test]
fn a_door_gets_its_own_interior() {
    let Some(rom) = std::env::var_os("KENON_ROM") else {
        return;
    };
    let root = std::env::temp_dir().join(format!("kenon-newmap-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    Project::create(&root, "New map", None).unwrap();
    let b = open(rom.as_ref(), &root);
    assert_eq!(world::zones(&b).unwrap().len(), world::GAME_ZONES);

    let new = newmap::own_interior(&b, TOWN, 0).unwrap();
    assert_eq!(new, newmap::FIRST);
    assert_eq!(warp(&b, TOWN, 0), (new as i64, 0));
    assert_eq!(warp(&b, new, 0), (TOWN as i64, 0));
    let zones = world::zones(&b).unwrap();
    assert!(zones[new].added && zones[world::GAME_ZONES].unused);
    assert_eq!(zones[new].name, zones[CENTER].name);
    // Its own files: a tile changed in the copy leaves the game's map alone.
    let before = zonemap::zone_map(&b, CENTER).unwrap();
    zonemap::set_tile(&b, new, 6, 10, 0, 129).unwrap();
    let after = zonemap::zone_map(&b, CENTER).unwrap();
    assert_eq!(before.flags, after.flags);
    assert_ne!(zonemap::zone_map(&b, new).unwrap().flags, after.flags);
    assert_ne!(zones[new].text_bank, zones[CENTER].text_bank);

    // A second one, then the first is deleted: its id is free again.
    let second = newmap::own_interior(&b, TOWN, 0).unwrap();
    assert_eq!(second, new + 1);
    assert!(
        newmap::remove(&b, second).is_err(),
        "a door still leads there"
    );
    newmap::remove(&b, new).unwrap();
    assert!(world::zones(&b).unwrap()[new].unused);
    // With an unused row in the middle, the lists over all maps still work
    // and do not show it.
    let uses = scripts::script_uses(&b).unwrap();
    assert!(uses.iter().any(|u| u.zone == second));
    assert!(uses
        .iter()
        .all(|u| u.zone != new && u.zone != world::GAME_ZONES));
    fielditems::free_hidden_script(&b).unwrap();
    let place = world::place(&b, TOWN).unwrap();
    assert!(place.iter().any(|z| z.zone.id == second));
    assert!(place.iter().all(|z| !z.zone.unused));
    assert!(!changes::describe_all(&b).is_empty());
    assert_eq!(newmap::own_interior(&b, TOWN, 0).unwrap(), new);

    // The outside world is no interior.
    assert!(newmap::copy_zone(&b, TOWN, TOWN).is_err());
    std::fs::remove_dir_all(&root).unwrap();
}
