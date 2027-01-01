"""Adds to core/src/addresses.json the functions a ROM hack import can read
back into the mod's own settings (core/src/hackcode.rs), for every cartridge.

    python tools/code-spots.py <aletheia checkout> <epigonoi checkout>

Run it after code-addresses.py and code-addresses2.py. Each function is found
by its English code, with the calls and the addresses it loads left open, and
has to be there exactly once. A function in an overlay is written
"<overlay>:<address>".
"""

import csv
import json
import os
import re
import struct
import sys

# the name in addresses.json: the game's function
SPOTS = {
    "fn_shiny_check": "POKE_TOOL_IsShinyOtIdPersonality",
    "fn_personality_roll": "POKE_TOOL_CreatePersonalRnd",
    "fn_hm_check": "FILE_UTIL_IsHmMove",
    "fn_triple_kick": "HAND_WAZA_TripleKickRaisePower",
    "fn_trainer_song": "ENCEFF_SelectEffectAndBgmForTrainer",
    "fn_trainer_field": "TPOKE_DATA_GetRecordField",
    "fn_trainer_type": "TPOKE_DATA_FindTrainerType",
    "fn_trainer_kind": "TPOKE_DATA_GetTrainerKind",
}
ENDINGS = {"O": "", "F": "_fr", "D": "_de", "I": "_it", "S": "_es", "J": "_ja"}


def rows(path):
    with open(path, encoding="utf-8", newline="") as f:
        return list(csv.DictReader(f, delimiter="\t"))


def image(folder, overlay):
    """The ARM9 or an overlay, unpacked: (address, bytes)."""
    if overlay is None:
        return 0x02004000, open(os.path.join(folder, "arm9_dec.bin"), "rb").read()
    y9 = open(os.path.join(folder, "y9.bin"), "rb").read()
    dec = os.path.join(folder, "overlays_dec")
    name = next(n for n in os.listdir(dec) if int(n[-8:-4]) == overlay)
    return struct.unpack_from("<I", y9, overlay * 32 + 4)[0], open(os.path.join(dec, name), "rb").read()


def pattern(code):
    """The Thumb function as a search pattern: calls and literals are open."""
    known = [True] * len(code)
    i = 0
    while i + 4 <= len(code):
        a, b = struct.unpack_from("<2H", code, i)
        if a & 0xF800 == 0xF000 and b & 0xC000 == 0xC000:
            known[i : i + 4] = [False] * 4
            i += 4
            continue
        if a & 0xF800 == 0x4800:
            at = ((i + 4) & ~3) + (a & 255) * 4
            if at + 4 <= len(code):
                known[at : at + 4] = [False] * 4
        i += 2
    return re.compile(b"".join(re.escape(bytes([c])) if k else b"." for c, k in zip(code, known)), re.S)


def first_pair(aletheia):
    path = os.path.join(aletheia, "layout", "function_addrs.tsv")
    places = {}
    with open(path, encoding="utf-8") as f:
        head = f.readline().rstrip("\n").lstrip("#").strip().split("\t")
        for line in f:
            r = dict(zip(head, line.rstrip("\n").split("\t")))
            name = r.get("name") or r.get("function")
            if name in SPOTS.values():
                region = r["region"]
                places[name] = (None if region.startswith("arm9") else int(region[2:]), int(r.get("address") or r["addr"], 16), int(r["size"], 0))
    folders = {f"IR{g}{c}": os.path.join(aletheia, "extract" + (f"_{n}{e}" if g == "A" or e else "")) for g, n in (("B", "black"), ("A", "white")) for c, e in ENDINGS.items()}
    return places, folders, "IRBO"


def second_pair(epigonoi):
    layout = os.path.join(epigonoi, "layout", "black2", "functions.tsv")
    places = {r["name"]: (None if r["module"] == "main" else int(r["module"][2:]), int(r["address"], 16), int(r["size"])) for r in rows(layout) if r["name"] in SPOTS.values()}
    with open(os.path.join(epigonoi, "local.json"), encoding="utf-8") as f:
        extract = json.load(f)["extract"]
    folders = {f"IR{g}{c}": extract[n + e] for g, n in (("E", "black2"), ("D", "white2")) for c, e in ENDINGS.items() if c != "J"}
    return places, folders, "IREO"


def main():
    path = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "core", "src", "addresses.json")
    with open(path, encoding="utf-8") as f:
        out = json.load(f)
    for places, folders, english in (first_pair(sys.argv[1]), second_pair(sys.argv[2])):
        for key, name in SPOTS.items():
            overlay, address, size = places[name]
            base, data = image(folders[english], overlay)
            find = pattern(data[address - base : address - base + size])
            for game, folder in folders.items():
                base, data = image(folder, overlay)
                hits = [m.start() for m in find.finditer(data) if m.start() % 2 == 0]
                if len(hits) != 1:
                    print(f"{game}: {name} is there {len(hits)} times, left out")
                    continue
                where = "" if overlay is None else f"{overlay}:"
                out[game][key] = f"{where}0x{base + hits[0]:08X}"
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        json.dump(out, f, indent=1)
        f.write("\n")


main()
