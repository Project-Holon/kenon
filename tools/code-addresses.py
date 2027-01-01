"""Finds the code tables kenon reads in every Pokemon Black and White cartridge.

kenon reads a few tables straight from the game's code (ARM9 and overlay 10).
Their addresses move between versions and languages. This tool finds each table
in each cartridge's unpacked code and writes core/src/addresses.json.

    python tools/code-addresses.py <aletheia checkout>

It needs aletheia's extracted cartridges (extract/, extract_white/,
extract_black_fr/ and so on: see aletheia docs/ROMS.md). Each table is found by
its English content, or else through the code that points at it (the literal
that loads its address), or else at a fixed distance from a neighbour that was
found. A table that cannot be found is left out for that cartridge, and kenon
does without it.
"""

import json
import os
import struct
import sys

# name, overlay (None: ARM9), English address, length in bytes, neighbour, offset
TABLES = [
    ("type_palette", None, 0x0209FCF8, 18, None, 0),
    ("move_kind_palette", None, 0x0209FCEC, 3, "type_palette", -0xC),
    ("text_speed", None, 0x0209DFB0, 5, None, 0),
    ("trainer_graphic", None, 0x020A023C, 106, None, 0),
    ("item_icons", None, 0x0209EB6C, 627 * 4, None, 0),
    ("icon_palette", None, 0x0209E474, 700, None, 0),
    ("cursor_tile", None, 0x0209E8CC, 32, None, 0),
    ("packed_chars", None, 0x0209E864, 0x32 * 2, None, 0),
    ("timezone_light", None, 0x0209DF10, 20, None, 0),
    ("machine_moves", None, 0x0209EAA0, 202, None, 0),
    # Poke Balls: 25 pairs {u16 item, u16 ball id} (sItemBallIdTable,
    # ITEM_LookupBallIdPair); the ball id picks a ball's particle files.
    ("ball_items", None, 0x0209E904, 25 * 4, None, 0),
    ("script_ranges", 10, 0x021701A8, 460, None, 0),
    # Battle (overlay 93): the type chart, 17 x 17 effectiveness bytes
    # (gBtlCalcTypeAffinityTable), and the handler registries that give
    # moves, abilities and held items their coded effects: rows of
    # {u16 id, u16 pad, u32 handler getter} (gWazaHandlerRegistry,
    # gAbilityHandlerRegistry, gItemHandlerRegistry).
    ("type_chart", 93, 0x021F047C, 17 * 17, None, 0),
    ("move_handlers", 93, 0x021F3030, 0x102 * 8, None, 0),
    ("ability_handlers", 93, 0x021F0E74, 0x9E * 8, None, 0),
    ("item_handlers", 93, 0x021F1EA4, 0xAC * 8, None, 0),
    # Pickup's items by level (overlay 92, EVENT_BATTLE_RETURN).
    ("pickup_common", 92, 0x021B9D6E, 18 * 2, None, 0),
    ("pickup_rare", 92, 0x021B9D58, 11 * 2, None, 0),
    # Shops (overlay 21; eidos docs/game-tables.md): the 26 Poke Mart lists
    # (pointers to u16 item lists, one count byte each) and the 3 Battle
    # Subway prize lists (pointers to {u32 item, u32 price} rows).
    ("shop_counts", 21, 0x021D95DE, 26, None, 0),
    # The main clerk's list by badge count (0..8 badges, then padding).
    ("shop_tiers", 21, 0x021D946C, 12, None, 0),
    ("shop_lists", 21, 0x021DE1A8, 26 * 4, "shop_counts", "rebase"),
    ("bp_counts", 21, 0x021D9430, 3, None, 0),
    ("bp_lists", 21, 0x021DE164, 3 * 4, "bp_counts", "rebase"),
    # Battle music of a trainer: rows of {class:7, kind:4, group:5} give a
    # trainer class its kind (gTpokeDataTrainerKindTable), and a kind below 11
    # its battle song (ENCEFF_SelectEffectAndBgmForTrainer).
    ("trainer_kinds", None, 0x0209FEE4, 28 * 2, None, 0),
    ("trainer_music", 21, 0x021DB7E0, 11 * 2, None, 0),
    # What the scene code of the real-map battles reads (core/scene,
    # sdk/game_addr.h): the kinds of special zones and the light of each
    # weather, the slopes of tiles, the lifts of Driftveil Gym.
    ("zone_kinds", None, 0x0209E026, 20 * 2, None, 0),
    ("weather_lights", None, 0x0209E054, 16 * 4, None, 0),
    ("tile_normals", 21, 0x021DB9A0, 0x7B8, None, 0),
    ("tile_dists", 21, 0x021DC158, 0x400, None, 0),
    ("lift_anims", 43, 0x021F4308, 16, None, 0),
    ("lift_flip", 43, 0x021F4328, 6 * 4, None, 0),
    ("lift_zones", 43, 0x021F4480, 6 * 24, None, 0),
    ("lift_areas", 43, 0x021F4510, 8 * 20, None, 0),
]


def pointer_table(eng, imgs, ov, addr, count, eng_counts, entry):
    """A table of `count` pointers to lists whose contents are the same in
    every language (shop item lists): each English list's bytes are found
    in the target, and the table is the one run of words that points at
    one copy of each, in order. `entry` is the bytes per list entry."""
    ebase, edata = eng[ov]
    base, data = imgs[ov]
    ptrs = struct.unpack_from(f"<{count}I", edata, addr - ebase)
    counts = edata[eng_counts - ebase:eng_counts - ebase + count]
    # Every place each list's bytes occur in the target.
    places = []
    for p, n in zip(ptrs, counts):
        body = edata[p - ebase:p - ebase + n * entry]
        places.append({base + h for h in find_all(data, body)} if body else None)
    # A word-aligned run whose i-th word is one of list i's places.
    hits = []
    for i in range(0, len(data) - count * 4, 4):
        words = struct.unpack_from(f"<{count}I", data, i)
        if all(pl is None or w in pl for w, pl in zip(words, places)) and any(pl for pl in places):
            hits.append(base + i)
    return hits[0] if len(hits) == 1 else None


def rebased(eng, imgs, ov, addr, length, eng_near, near):
    """A table of pointers into data that moved with a neighbour: the English
    pointers shifted by the neighbour's move, found once in the target."""
    delta = near - eng_near
    words = struct.unpack_from(f"<{length // 4}I", at(eng, ov, addr, length))
    want = struct.pack(f"<{len(words)}I", *[w + delta for w in words])
    base, data = imgs[ov]
    hits = find_all(data, want)
    return base + hits[0] if len(hits) == 1 else None

# game code: extraction folder in the aletheia checkout
TARGETS = {
    "IRBO": "extract", "IRAO": "extract_white",
    "IRBF": "extract_black_fr", "IRAF": "extract_white_fr",
    "IRBD": "extract_black_de", "IRAD": "extract_white_de",
    "IRBI": "extract_black_it", "IRAI": "extract_white_it",
    "IRBS": "extract_black_es", "IRAS": "extract_white_es",
    "IRBJ": "extract_black_ja", "IRAJ": "extract_white_ja",
}


def images(folder):
    """The ARM9 image and every overlay: {overlay or None: (address, bytes)}."""
    out = {None: (0x02004000, open(os.path.join(folder, "arm9_dec.bin"), "rb").read())}
    y9 = open(os.path.join(folder, "y9.bin"), "rb").read()
    dec = os.path.join(folder, "overlays_dec")
    for name in os.listdir(dec):
        n = int(name[-8:-4])
        out[n] = (struct.unpack_from("<I", y9, n * 32 + 4)[0], open(os.path.join(dec, name), "rb").read())
    return out


def at(imgs, ov, addr, length):
    base, data = imgs[ov]
    return data[addr - base:addr - base + length]


def find_all(data, needle):
    hits, i = [], data.find(needle)
    while i >= 0:
        hits.append(i)
        i = data.find(needle, i + 1)
    return hits


def by_literal(eng, imgs, ov, addr):
    """The address the target loads where English code loads `addr`."""
    found = set()
    lit = struct.pack("<I", addr)
    for base, data in eng.values():
        for i in find_all(data, lit):
            if i % 4 or i < 12:
                continue
            ctx = data[i - 12:i]
            for tbase, tdata in imgs.values():
                for k in find_all(tdata, ctx):
                    found.add(struct.unpack_from("<I", tdata, k + 12)[0])
    found = {a for a in found if imgs[ov][0] <= a < imgs[ov][0] + len(imgs[ov][1])}
    return found.pop() if len(found) == 1 else None


def main():
    root = sys.argv[1]
    eng = images(os.path.join(root, TARGETS["IRBO"]))
    out = {}
    for code, folder in TARGETS.items():
        imgs = images(os.path.join(root, folder))
        found = {}
        for name, ov, addr, length, near, off in TABLES:
            if off == "rebase":
                eng_near = next(a for n, o, a, *_ in TABLES if n == near)
                guess = rebased(eng, imgs, ov, addr, length, eng_near, found[near]) if near in found else None
                if guess is None:
                    # Lists laid out differently (Italian, Japanese): find the
                    # table by what its pointers point at.
                    entry = 2 if name == "shop_lists" else 8
                    guess = pointer_table(eng, imgs, ov, addr, length // 4, eng_near, entry)
                if guess is not None:
                    found[name] = guess
                else:
                    print(f"{code}: {name} not found", file=sys.stderr)
                continue
            want = at(eng, ov, addr, length)
            base, data = imgs[ov]
            hits = find_all(data, want)
            if len(hits) == 1:
                found[name] = base + hits[0]
                continue
            if near and near in found:
                guess = found[near] + off
                if at(imgs, ov, guess, length) == want:
                    found[name] = guess
                    continue
            guess = by_literal(eng, imgs, ov, addr)
            if guess is not None:
                found[name] = guess
                continue
            # The table's first 40 bytes, when they occur once.
            hits = find_all(data, want[:40]) if length >= 40 else []
            if len(hits) == 1:
                found[name] = base + hits[0]
                continue
            print(f"{code}: {name} not found", file=sys.stderr)
        out[code] = {k: f"0x{v:08X}" for k, v in found.items()}
    path = os.path.join(os.path.dirname(__file__), "..", "core", "src", "addresses.json")
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        json.dump(out, f, indent=1)
        f.write("\n")


if __name__ == "__main__":
    main()
