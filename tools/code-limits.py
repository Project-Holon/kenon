"""Finds where the game's code holds its count of Pokemon, items and moves, for
core/src/limits.json (core/src/romcode.rs raises them in an exported ROM).

    python tools/code-limits.py <aletheia checkout> <folder with the ROMs>

The uses come from aletheia's source (SPECIES_LAST, ITEM_LAST, MOVE_LAST). Each
is looked up in the machine code of every cartridge:

- "word": the number is a word after the function, read by "ldr rX, [pc]".
- "shift": the number is made by "movs rX, #n" and "lsls rX, rY, #s".

The lists of battle effects ("effects") are 8-byte rows of a number and a
function. For each: the words that point at it, and its count.

"types" is for new types: the places where 17 is "no type" (aletheia's
POKETYPE_NONE), each a cmp or movs of one byte, and the words that point at the
tables with a row per type.

A place is written only when the number there is the one the source says, and
when every instruction that reads a word is counted for by the source. Anything
else is printed and left out.
"""

import collections
import importlib.util
import json
import os
import re
import struct
import subprocess
import sys

import capstone

HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("gs", os.path.join(HERE, "game-symbols.py"))
gs = importlib.util.module_from_spec(spec)
spec.loader.exec_module(gs)

LAST = {"SPECIES_LAST": 649, "ITEM_LAST": 626, "MOVE_LAST": 559}
NAME = {"SPECIES_LAST": "species", "ITEM_LAST": "items", "MOVE_LAST": "moves"}
CARTS = {"black": "IRBO", "white": "IRAO", "black_de": "IRBD", "white_de": "IRAD",
         "black_es": "IRBS", "white_es": "IRAS", "black_fr": "IRBF", "white_fr": "IRAF",
         "black_it": "IRBI", "white_it": "IRAI", "black_ja": "IRBJ", "white_ja": "IRAJ"}
# The Pokedex keeps one bit per species in the save: these go with the larger save.
DEX = ("ZUKAN_",)
# What the export's loader calls and where it goes (core/src/romblock.rs).
BOOT = ["OS_InitAlloc", "OS_SetArenaHi", "FS_LoadOverlay", "FS_WriteFile"]
WORDS = "|".join(LAST)
# The lists in overlay 93 that say which function a move, ability or item runs,
# their rows and the one function that looks an id up.
EFFECTS = {"move": ("move_handlers", 0x102, "HAND_WAZA_AddMoveHandler"),
           "ability": ("ability_handlers", 0x9E, "HAND_TOKUSEI_AddAbilityHandlers"),
           "item": ("item_handlers", 0xAC, "HAND_ITEM_AddFactor")}

# {region: {function: how often it has 17 for "no type"}}. The functions our
# own code replaces (tools/rom-code.py) are not here.
NO_TYPE = {"ov093": {"BTL_POKEPARAM_Create": 1, "BTL_POKEPARAM_ResetMoveHistory": 1, "BTL_POKEPARAM_GetTypes": 5,
                     "BTL_POKEPARAM_HasType": 1, "BTL_POKEPARAM_Transform": 1, "BTL_SERVER_FLOW_CalcMoveDamage": 1,
                     "BTL_SERVER_FLOW_GetMoveParam": 1, "BTL_SERVER_FLOW_CalcTypeEffectiveness": 1,
                     "HAND_TOKUSEI_ColorChangeOnDamage": 1, "HAND_WAZA_Conversion2ChangeType": 2},
           "ov206": {"ZUKAN_INFO_LayoutFormPair": 7, "ZUKAN_INFO_SetDrawEnable": 2}}
# Its movs of 17 is another number.
ONLY_CMP = ["BTL_SERVER_FLOW_CalcMoveDamage"]
TYPE_TABLES = {"buttons": ("ov094", "d_0220A5F0"), "particles": ("ov180", "gHallOfFameEffectArchives"),
               "palettes": ("ov180", "gHallOfFameTrainerPaletteIds")}


def uses(root):
    """{(region, function): {(name, added, doubled): times}}"""
    found = subprocess.run(["git", "grep", "-n", "-w", "-E", WORDS, "--", "src/game"],
                           cwd=root, capture_output=True, encoding="utf-8").stdout
    out = collections.OrderedDict()
    text = {}
    for line in found.splitlines():
        path, number, code = line.split(":", 2)
        if path.endswith(".h") or "define " in code or code.strip().startswith(("*", "/*")):
            continue
        if path not in text:
            text[path] = open(os.path.join(root, path), encoding="utf-8").read().split("\n")
        for k in range(int(number) - 1, -1, -1):
            m = re.match(r"^(?!#|/|\s|\}|typedef|return)[\w\s\*]*?\b(\w+)\s*\(", text[path][k])
            if m and not text[path][k].rstrip().endswith(";"):
                break
        place = out.setdefault((path.split("/")[2], m[1]), collections.Counter())
        for name, _, plus, double in re.findall(rf"\b({WORDS})\b(\s*\+\s*(\d))?\)?(\s*\*\s*(?:2|sizeof\(u16\)))?", code):
            place[(name, int(plus or 0), bool(double))] += 1
    return out


def search(image, address, size, want):
    """Every place in a function that makes one of the numbers."""
    base, data = image[:2]
    md = capstone.Cs(capstone.CS_ARCH_ARM, capstone.CS_MODE_THUMB)
    md.skipdata = True
    code = data[address - base:address - base + size]
    held, places = {}, collections.OrderedDict()
    for i in md.disasm(code, address):
        m = re.match(r"(r\d), \[pc, #(\w+)\]", i.op_str)
        if i.mnemonic == "ldr" and m:
            at = ((i.address + 4) & ~3) + int(m[2], 0)
            if at - base + 4 <= len(data):
                value = struct.unpack_from("<I", data, at - base)[0]
                if value in want:
                    places.setdefault((at, "word", value, 0), []).append(i.address)
        m = re.match(r"(r\d), #(\w+)$", i.op_str)
        if i.mnemonic == "movs" and m:
            held[m[1]] = (int(m[2], 0), i.address)
        m = re.match(r"(r\d), (r\d), #(\w+)$", i.op_str)
        if i.mnemonic == "lsls" and m and m[2] in held:
            number, at = held[m[2]]
            if number << int(m[3], 0) in want:
                places.setdefault((at, "shift", number << int(m[3], 0), int(m[3], 0)), []).append(i.address)
    return places


def effects(image, addresses, table, sizes):
    base, data = image[:2]
    md = capstone.Cs(capstone.CS_ARCH_ARM, capstone.CS_MODE_THUMB)
    md.skipdata = True
    out = {}
    for kind, (name, rows, function) in EFFECTS.items():
        at = int(addresses[name], 16)
        start, size = table[function][0] & ~1, table[function][2] or sizes[function][2]
        words = [(base + i, struct.unpack_from("<I", data, i)[0]) for i in range(0, len(data) & ~3, 4)]
        points = [(a, w - at) for a, w in words if at <= w < at + rows * 8]
        assert sorted(o for _, o in points) == [0, 4], (function, points)
        assert all(start < a < start + size + 16 for a, _ in points), function
        counts = [["byte", f"0x{i.address:08X}"] for i in md.disasm(data[start - base:start - base + size], start)
                  if i.mnemonic == "cmp" and re.fullmatch(rf"r\d, #{rows:#x}", i.op_str)]
        counts += [["word", f"0x{a:08X}"] for a, w in words if start < a < start + size + 16 and w == rows]
        assert len(counts) == 1, (function, counts)
        out[kind] = {"rows": rows, "points": [[f"0x{a:08X}", o] for a, o in points], "count": counts[0]}
    return out


def save(image, table, sizes, main):
    """Where the save's layout is (core/src/romsave.rs): the table of its areas,
    the sizes of the main heaps, and the size of the heap it is kept in."""
    base, data = image[:2]

    def one(*words):
        raw = struct.pack(f"<{len(words)}I", *words)
        found = [m.start() for m in re.finditer(re.escape(raw), data) if m.start() % 4 == 0]
        assert len(found) == 1, (words, found)
        return base + found[0]
    start = table["GFL_USE_InitSystem"][0] & ~1
    size = table["GFL_USE_InitSystem"][2] or sizes["GFL_USE_InitSystem"][2]
    # movs r2, #0x25; movs r0, #1; movs r1, #7; lsls r2, r2, #12
    raw = struct.pack("<4H", 0x2225, 0x2001, 0x2107, 0x0312)
    code = data[start - base:start - base + size]
    assert code.count(raw) == 1
    return {"areas": f"0x{one(0x45, 0, 0x24000, 0x24000, 0x31053527) - 4:08X}",
            "heaps": f"0x{one(0x6000, 0, main, 0):08X}", "main": f"0x{main:X}",
            "work": f"0x{start + code.index(raw):08X}"}



def types(images, table, sizes):
    md = capstone.Cs(capstone.CS_ARCH_ARM, capstone.CS_MODE_THUMB)
    md.skipdata = True
    none, tables = [], {}
    for region, functions in NO_TYPE.items():
        base, data = images[region][:2]
        for function, count in functions.items():
            at, size = table[region][function][0] & ~1, table[region][function][2] or sizes[region][function][2]
            found = [[region, f"0x{i.address:08X}"] for i in md.disasm(data[at - base:at - base + size], at)
                     if i.mnemonic in ("cmp", "movs") and re.fullmatch(r"r\d, #0x11", i.op_str)
                     and not (i.mnemonic == "movs" and function in ONLY_CMP)]
            assert len(found) == count, (function, found)
            none += found
    for name, (region, symbol) in TYPE_TABLES.items():
        base, data = images[region][:2]
        at = table[region][symbol][0]
        words = [base + i for i in range(0, len(data) & ~3, 4) if struct.unpack_from("<I", data, i)[0] == at]
        assert len(words) == 1, (symbol, words)
        tables[name] = [region, f"0x{at:08X}", f"0x{words[0]:08X}"]
    return {"none": none, **tables}


def main():
    root, roms = sys.argv[1:3]
    english, _ = gs.english(root)
    wanted = uses(root)
    with open(os.path.join(HERE, "..", "core", "src", "addresses.json"), encoding="utf-8") as f:
        addresses = json.load(f)
    out = {}
    for cart, code in CARTS.items():
        path = os.path.join(roms, cart + ".nds")
        table = english if cart == "black" else (gs.linked if cart.endswith("_ja") else gs.moved)(root, english, cart)
        images = gs.images(path)
        rows, missing = [], []
        for (region, function), names in wanted.items():
            region = gs.region_of(region)
            entry = table.get(region, {}).get(function)
            if not entry:
                missing.append(f"{function}: no address")
                continue
            values = {}
            for (name, plus, double), times in names.items():
                values[(LAST[name] + plus) * (2 if double else 1)] = (name, plus, double)
            size = entry[2] or english[region][function][2]
            places = search(images[region], entry[0] & ~1, size, values)
            seen = {p[2] for p in places}
            for value, (name, plus, double) in values.items():
                if value not in seen:
                    missing.append(f"{function}: no place for {name}+{plus}{' x2' if double else ''}")
            for (at, how, value, shift), readers in places.items():
                name, plus, double = values[value]
                if len(readers) > sum(t for k, t in names.items() if k[0] == name):
                    missing.append(f"{function}: {value} is read {len(readers)} times, check it")
                rows.append({"image": region, "at": f"0x{at:08X}", "how": how, "then": f"0x{readers[0]:08X}", "shift": shift, "is": value,
                             "limit": NAME[name], "plus": plus, "times": 2 if double else 1,
                             "dex": function.startswith(DEX), "in": function})
        boot = {n: f"0x{table['arm9'][n][0] & ~1:08X}" for n in BOOT}
        out[code] = (boot, save(images["arm9"], table["arm9"], english["arm9"], 0x199000 if cart.endswith("_ja") else 0x199500), effects(images["ov093"], addresses[code], table["ov093"], english["ov093"]), types(images, table, english), rows)
        print(cart, len(rows), "places", *missing, sep="\n    ")
    with open(os.path.join(HERE, "..", "core", "src", "limits.json"), "w", encoding="utf-8", newline="\n") as f:
        f.write("{\n" + ",\n".join(
            f' "{c}": {{\n  "boot": {json.dumps(b)},\n  "save": {json.dumps(s)},\n  "effects": {json.dumps(e)},\n  "types": {json.dumps(t)},\n  "places": [\n' + ",\n".join("   " + json.dumps(r) for r in rows)
            + "\n  ]\n }" for c, (b, s, e, t, rows) in out.items()) + "\n}\n")


main()
