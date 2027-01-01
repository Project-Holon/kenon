//! What each page of the editor reads, tried on a game: `pages <rom or folder>`.

use kenon_core::bridge::Bridge;
use kenon_core::{
    catalog, followers, machines, overworld, scriptfiles, shops, spa, starters, world,
};
use kenon_core::{meshedit, source, tables, zonemap};

fn main() {
    let path = std::env::args()
        .nth(1)
        .expect("usage: pages <rom or folder>");
    let b = Bridge::new(source::open(path.as_ref()).1.expect("a game"));
    let say = |name: &str, r: Result<String, String>| match r {
        Ok(s) => println!("ok   {name}: {s}"),
        Err(e) => println!("FAIL {name}: {e}"),
    };
    for arc in [
        4, 5, 7, 11, 14, 25, 26, 27, 30, 35, 40, 54, 56, 70, 71, 72, 73, 75, 76, 78, 83, 85, 88,
        95, 99, 100, 116, 118, 155, 159, 167, 176, 177,
    ] {
        let own = b.pair().archive_path(arc).unwrap_or("none".into());
        let named = catalog::named_sheets(&b, arc).map(|n| n.as_ref().as_ref().map(|v| v.len()));
        let r = catalog::members(&b, arc)
            .map(|m| format!("{own} {} members, named {named:?}", m.len()));
        say(&format!("archive {arc}"), r.map_err(|e| e.to_string()));
    }
    macro_rules! page {
        ($name:expr, $call:expr) => {
            say($name, $call.map_err(|e| e.to_string()));
        };
    }
    page!(
        "followers",
        followers::list(&b).map(|f| {
            let with = f.list.iter().filter(|x| !x.sprites.is_empty()).count();
            format!("{with} with a sprite")
        })
    );
    page!(
        "characters",
        overworld::list(&b).map(|c| {
            format!(
                "{} ({} drawn)",
                c.len(),
                c.iter().filter(|x| x.frames > 0).count()
            )
        })
    );
    page!(
        "machines",
        machines::list(&b).map(|m| format!("{}", m.len()))
    );
    page!(
        "shops",
        shops::current(&b).map(|s| format!("{} marts", s.marts.len()))
    );
    page!(
        "starters",
        starters::current(&b).map(|s| format!("{:?} {}", s.species, s.level))
    );
    page!("particles", spa::list(&b).map(|s| format!("{}", s.len())));
    page!(
        "scripts",
        scriptfiles::list(&b).map(|s| format!("{}", s.len()))
    );
    page!(
        "models",
        meshedit::list(&b, 176).map(|s| format!("{}", s.len()))
    );
    page!(
        "zones",
        world::zones(&b).map(|z| {
            let named = z.iter().filter(|z| !z.place.is_empty()).count();
            format!("{} ({named} named), 120 is {}", z.len(), z[120].place)
        })
    );
    page!(
        "a map",
        zonemap::zone_map(&b, 120).map(|_| "read".to_string())
    );
    for e in [
        "type",
        "ability",
        "nature",
        "trainerClass",
        "species",
        "move",
        "item",
    ] {
        page!(
            e,
            tables::enum_values(&b, e).map(|v| { format!("{} {:?}", v.len(), v.get(3..6)) })
        );
    }
    page!(
        "sounds",
        b.sdat()
            .ok_or("none")
            .map(|s| format!("{}", catalog::sounds(&s).len()))
    );
    page!(
        "text 90",
        catalog::text_bank(&b, 2, b.pair().text_bank(70)).map(|v| v[501].clone())
    );
}
