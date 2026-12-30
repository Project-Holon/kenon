//! Makes a batch of battle places for an export (`battle_places::run_worker`),
//! for the tests: in kenon the app itself does it.

fn main() {
    let args: Vec<String> = std::env::args().skip(2).collect();
    std::process::exit(kenon_core::battle_places::run_worker(&args));
}
