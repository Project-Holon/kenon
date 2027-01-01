//! The flags page's list against the user's ROM (`KENON_ROM`).
use kenon_core::{bridge::Bridge, rom::Rom, scriptnames};

#[test]
fn flags_with_their_uses() {
    let Some(path) = std::env::var_os("KENON_ROM") else {
        return;
    };
    let b = Bridge::new(Rom::open(path.as_ref()).unwrap());
    let (flags, free) = scriptnames::flags(&b).unwrap();
    let of = |n: u32| flags.iter().find(|f| f.named.number == n);
    let nurse = of(100).unwrap();
    assert_eq!(nurse.named.name, "Talked to a Pokémon Center nurse");
    assert!(nurse.uses.iter().any(|u| u.writes));
    // A map's own flags mean something else on each map: no name.
    let map: Vec<_> = flags.iter().filter(|f| f.named.number <= 99).collect();
    assert!(!map.is_empty() && map.iter().all(|f| f.named.name.is_empty()));
    assert!(map[0].named.help.contains("Cleared when a map is entered"));
    // A script that takes its flag from a variable names no flag, and the
    // ones it works out are named by hand.
    assert!(flags.iter().all(|f| f.named.number < 2912));
    assert!((156..=161).chain(296..=299).all(|n| of(n).is_some()));
    assert!(!free.is_empty() && free.iter().all(|n| of(*n).is_none()));
    println!("{} flags, {} free", flags.len(), free.len());
}
