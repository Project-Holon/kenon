//! The battle places of a folder of scenes as files of the ROM:
//! `battle_view OUT FIRST STORE SCENE...` writes the store and each scene's
//! file, FIRST on (`docs`: `maprender/battle.rs`).

use kenon_core::maprender::battle::{pack, place, Store};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (out, first, number) = (&a[1], a[2].parse::<usize>().unwrap(), &a[3]);
    let mut store = Store::default();
    for (i, f) in std::fs::read_to_string(&a[4]).unwrap().lines().enumerate() {
        match place(&std::fs::read(f).unwrap(), &mut store) {
            Ok(b) => {
                let b = pack(&b);
                println!("{f} {}", b.len());
                std::fs::write(format!("{out}/{}", first + i), b).unwrap();
            }
            Err(e) => println!("REFUSED {f} {e}"),
        }
    }
    std::fs::write(format!("{out}/{number}"), &store.data).unwrap();
    println!("store {}", store.data.len());
}
