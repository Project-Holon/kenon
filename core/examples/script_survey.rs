//! Writes what is known about the flags, variables and scripts as JSON:
//! `script_survey <rom> <out.json>`.

use kenon_core::bridge::Bridge;
use kenon_core::rom::Rom;
use kenon_core::{catalog, scriptfiles, scripts, tables, world, zonemap};
use serde_json::json;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let bridge = Bridge::new(Rom::open(a[1].as_ref()).unwrap());
    let zones = world::zones(&bridge).unwrap();
    let mut events = Vec::new();
    for zone in zones.iter() {
        let map = zonemap::zone_map(&bridge, zone.id);
        let all = map.map(|m| m.events).unwrap_or_default();
        let ran = scripts::zone_scripts(&bridge, zone.id).ok();
        let items = scripts::event_scripts(&bridge, zone.id).unwrap_or_default();
        events.push(json!({
            "zone": zone.id, "place": zone.place, "bank": zone.text_bank,
            "events": all,
            "items": items.iter().filter_map(|e| Some(json!({
                "kind": e.kind, "index": e.index, "id": e.script_id, "item": e.item.as_ref()?,
            }))).collect::<Vec<_>>(),
            "map": ran.iter().flat_map(|r| &r.map_scripts).map(|m| json!({
                "kind": m.kind, "script": m.script_id, "work": m.work, "value": m.value,
            })).collect::<Vec<_>>(),
        }));
    }
    let files = scriptfiles::list(&bridge).unwrap();
    let texts: Vec<_> = files
        .iter()
        .map(|f| catalog::text_bank(&bridge, 3, f.bank.into()).unwrap_or_default())
        .collect();
    let list = |id: &str| tables::enum_values(&bridge, id).unwrap().to_vec();
    let trainers: Vec<_> = tables::entries(&bridge, "trainers")
        .unwrap()
        .iter()
        .map(|t| (t.index, t.name.clone()))
        .collect();
    let out = json!({
        "zones": events, "files": files, "texts": texts,
        "uses": *scripts::script_uses(&bridge).unwrap(),
        "items": list("item"), "species": list("species"), "trainers": trainers,
    });
    std::fs::write(&a[2], out.to_string()).unwrap();
}
