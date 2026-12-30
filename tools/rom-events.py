"""Writes the events and values of eidos's rules for the code of an exported
ROM: core/rom/events.h, and core/src/rom_events.json for the exporter
(core/src/romrules.rs).

    python tools/rom-events.py <eidos checkout>

An event's fields sit where eidos has them, so a mod's code can read them too.
"""

import glob
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
CORE = os.path.join(HERE, "..", "core")
SIGNED = {"s8", "s16", "s32", "int"}


def main():
    apis = glob.glob(os.path.join(sys.argv[1], "sdk", "api", "v*"))
    api = max(apis, key=lambda p: int(os.path.basename(p)[1:]))
    load = lambda name: json.load(open(os.path.join(api, name), encoding="utf-8"))
    events, rules = load("events.json")["events"], load("rules.json")

    header = ["/* Written by tools/rom-events.py from eidos's tables. */", "#ifndef EVENTS_H", "#define EVENTS_H", "",
              '#include "kenon.h"', "", "typedef signed char s8;", "typedef signed short s16;", "typedef signed int s32;",
              "", "struct MonRef {", "    u32 handle; /* 0: found by the place */", "    u8 place, side, box, slot;", "};",
              "enum { MON_PARTY, MON_BOX, MON_BATTLE, MON_WILD };", "",
              "struct EventHead {", "    u32 size, kind;", "};", ""]
    out = []
    for e in events:
        name = e["name"].replace(".", "_")
        header += [f"#define EVENT_{name} {e['id']}", f"struct Event_{name} {{", "    struct EventHead head;"]
        fields = []
        for f in e["fields"]:
            kind = f["c_type"].replace("BwMonRef", "struct MonRef")
            if kind.startswith("Bw") or kind not in ("struct MonRef", "u8", "u16", "u32", "s8", "s16", "s32"):
                sys.exit(f"{e['name']}.{f['name']} is a {f['c_type']}")
            header.append(f"    {kind} {f['name']}" + (f"[{f['count']}];" if f["count"] else ";"))
            mon = f["c_type"] == "BwMonRef"
            if f["rule_name"] and not f["count"]:
                fields.append({"name": f["rule_name"], "at": f["offset"], "size": f["size"], "mon": mon,
                               "signed": f["c_type"] in SIGNED, "writable": f["writable"]})
        header += ["};", f"CHECK(event_{name}, sizeof(struct Event_{name}) == {e['size']});", ""]
        out.append({"name": e["name"], "id": e["id"], "fields": fields})
    states = [s["name"] for s in rules["state_fields"]]
    header += ["/* the values a rule reads and writes, `state` in rules.json */", "enum {"]
    header += [f"    STATE_{s}," for s in states] + ["    STATES", "};", "", "#endif", ""]
    with open(os.path.join(CORE, "rom", "events.h"), "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(header))
    with open(os.path.join(CORE, "src", "rom_events.json"), "w", encoding="utf-8", newline="\n") as f:
        json.dump({"events": out, "states": states}, f, indent=1)
        f.write("\n")
    print(len(out), "events,", len(states), "values")


main()
