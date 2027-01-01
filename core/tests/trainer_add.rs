//! New trainers against the user's ROM (`KENON_ROM`).
use std::sync::Arc;

use kenon_core::bridge::{Bridge, Member};
use kenon_core::{content, project::Project, rom::Rom, scripts, tables, trainer_text};

#[test]
fn a_new_trainer_has_all_of_its_own() {
    let Some(path) = std::env::var_os("KENON_ROM") else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let project = Arc::new(Project::create(&dir.path().join("m"), "Test", None).unwrap());
    let b = Bridge::new(Rom::open(path.as_ref()).unwrap()).with_project(Some(project));
    let said = |n: u16| {
        let lines = trainer_text::trainer_lines(&b, n).unwrap();
        lines
            .into_iter()
            .map(|l| (l.kind, l.text))
            .collect::<Vec<_>>()
    };
    let every: Vec<_> = (1..=615).map(said).collect();
    let first = content::add(&b, "trainers", 20, "Wendy").unwrap();
    let second = content::add(&b, "trainers", 7, "Max").unwrap();
    assert_eq!((first, second), (616, 617));
    let party = |index: usize| b.member(Member { arc: 93, index }).unwrap();
    assert_eq!(party(616), party(20));
    assert_eq!(said(616), said(20));
    assert_eq!(said(617), said(7));
    assert!(!said(616).is_empty());
    let names = tables::entries(&b, "trainers").unwrap();
    assert!(names[616].name.starts_with("Wendy"), "{}", names[616].name);
    // Its script is the one of every other trainer.
    let of = |id: u16| {
        let info = scripts::script_info(&b, 389, id).unwrap().unwrap();
        (info.file, info.complete, info.calls)
    };
    assert_eq!(of(3000 + 617), of(3000 + 20));
    // Nobody else's speech changed, also after the first one goes.
    let now: Vec<_> = (1..=615).map(said).collect();
    assert!(now == every);
    content::remove(&b, "trainers", 616).unwrap();
    let now: Vec<_> = (1..=615).map(said).collect();
    assert!(now == every);
    assert_eq!(said(617), said(7));
    assert_eq!(content::added(&b, "trainers").unwrap().ids, [617]);
    // Its number is used again, with the new one's speech.
    assert_eq!(content::add(&b, "trainers", 7, "Again").unwrap(), 618);
}

/// The flags that say a new trainer is beaten are nobody else's: no script
/// or person of the game uses one, and none has a name.
#[test]
fn new_trainers_flags_are_free() {
    let Some(path) = std::env::var_os("KENON_ROM") else {
        return;
    };
    let b = Bridge::new(Rom::open(path.as_ref()).unwrap());
    let last = content::added(&b, "trainers").unwrap().ceiling as u32;
    let used = kenon_core::scriptnames::flags(&b).unwrap().0;
    let used: Vec<_> = used
        .iter()
        .map(|f| f.named.number)
        .filter(|n| (1420 + 616..=1420 + last).contains(n))
        .collect();
    assert!(used.is_empty(), "{used:?}");
}
