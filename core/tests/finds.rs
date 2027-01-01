//! What a player finds, read from the code of Black or White (`KENON_ROM`).

use kenon_core::bridge::Bridge;
use kenon_core::finds;
use kenon_core::rom::Rom;

#[test]
fn what_a_player_finds() {
    let Some(path) = std::env::var_os("KENON_ROM") else {
        return;
    };
    let bridge = Bridge::new(Rom::open(path.as_ref()).unwrap());
    let game = finds::game(&bridge);
    println!("{game:?}");
    assert_eq!((game.pickup_common.len(), game.pickup_rare.len()), (18, 11));
    assert_eq!((game.dust_rare.len(), game.dust_last.len()), (10, 1));
    assert_eq!(game.dust[0], 548);
    assert_eq!(game.shadow.len(), 6);
    assert_eq!((game.spot_steps, game.spot_chance), (None, None));
    assert!(game.grottoes.is_empty());
}
