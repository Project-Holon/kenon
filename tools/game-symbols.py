"""Writes link files with the addresses of the game's functions and tables, so
C code compiled for the DS can call the game.

    python tools/game-symbols.py <aletheia checkout> <output folder> [--roms FOLDER]

A build tool for tests. kenon itself does not use the files and the app has no
way to reach them. Code linked with them has never run.

The output is <folder>/<cartridge>/<region>.s: names, addresses and the kind of
each (Thumb function, ARM function, data), no game bytes. There is one file per
region (arm9, itcm, ov093 ...) because overlays share memory: a program is
linked with the files of the regions that are loaded while it runs, and a call
into another overlay then fails to link instead of jumping into other code.

Where the addresses come from, all in the aletheia checkout:

- English Black: layout/function_addrs.tsv, and the "symbols:" lists in the
  files of src/game for the tables.
- White and the European cartridges: the same, moved by layout/langmap.
- Japanese: the symbols of aletheia's own links, build/gamelink_data/
  <region>_<cartridge>/ov.elf. Those are build output, so they exist only after
  a Japanese build.

A name with no address in a cartridge is left out, never guessed. So is a name
that stands for two things in one region, and a static function.

--roms compares every function with the English one: the folder holds
black.nds, white_fr.nds and so on. Functions that share less than half their
halfwords are listed. The files are still written. It also adds overlay 95,
which langmap does not have.
"""

import argparse
import collections
import csv
import os
import re
import struct
import subprocess
import sys

MAPPED = ["white", "black_de", "white_de", "black_es", "white_es",
          "black_fr", "white_fr", "black_it", "white_it"]
JAPANESE = ["black_ja", "white_ja"]
REGION = {"arm9_main": "arm9", "arm9_autoload0_ITCM": "itcm"}
ITCM = 0x01FF8000

# {region: {name: (address, "thumb" | "arm" | "data", size)}}


def region_of(name):
    return REGION.get(name, name)


def windows(root):
    """The memory of each region: {region: (start, end)}, bss included."""
    y9 = open(os.path.join(root, "extract", "y9.bin"), "rb").read()
    out = {"itcm": (ITCM, ITCM + 0x820), "arm9": (0x02004000, 0x021542C0)}
    for k in range(len(y9) // 32):
        number, start, size, bss = struct.unpack_from("<4I", y9, k * 32)
        out[f"ov{number:03d}"] = (start, start + size + bss)
    return out


def english(root):
    where = windows(root)
    seen = collections.defaultdict(lambda: collections.defaultdict(set))
    with open(os.path.join(root, "layout", "function_addrs.tsv"), encoding="utf-8") as f:
        for r in csv.DictReader(f, delimiter="\t"):
            kind = r["isa"] if r["static"] == "no" else "static"
            seen[region_of(r["region"])][r["name"]].add((int(r["address"], 16), kind, int(r["size"])))
    line = re.compile(r"^ \*   (\w+)\s+0x([0-9A-Fa-f]{8})\s+data\b\s*(ov\d+)?")
    files = subprocess.run(["git", "-C", root, "ls-files", "src/game"], capture_output=True, text=True, check=True)
    for path in files.stdout.split():
        if not path.endswith(".c"):
            continue
        own = path.split("/")[2]
        with open(os.path.join(root, path), encoding="utf-8", errors="replace") as f:
            text = f.read()
        for name, address, overlay in (m.groups() for m in map(line.match, text.split("\n")) if m):
            address = int(address, 16)
            places = [overlay] if overlay else [own, "arm9"]
            region = next((p for p in places if p in where and where[p][0] <= address < where[p][1]), None)
            if region and not any(k != "data" for _, k, _ in seen[region].get(name, ())):
                seen[region][name].add((address, "data", 0))
    return pick(seen)


def pick(seen):
    """Names with one address, without the static functions."""
    out, twice = {}, 0
    for region, names in seen.items():
        keep = {}
        for name, places in names.items():
            if len({a for a, _, _ in places}) > 1:
                twice += 1
            elif all(k != "static" for _, k, _ in places):
                keep[name] = next(iter(places))
        out[region] = keep
    out.pop("twl", None)  # the DSi's own code
    return out, twice


def moved(root, eng, target):
    runs = collections.defaultdict(list)
    with open(os.path.join(root, "layout", "langmap", target + ".tsv"), encoding="utf-8") as f:
        for r in csv.DictReader(f, delimiter="\t"):
            if r["owner"] == r["region"]:
                runs[region_of(r["region"])].append(
                    tuple(int(r[k], 16) for k in ("english_start", "english_end", "target_start")))
    out = {}
    for region, names in eng.items():
        # langmap keeps the ITCM block with the ARM9
        rows = runs["arm9" if region == "itcm" else region]
        out[region] = {}
        for name, (a, kind, size) in names.items():
            to = {t + a - s for s, e, t in rows if s <= a < e}
            if len(to) == 1:
                out[region][name] = (to.pop(), kind, size)
    return out


def elf_symbols(path):
    d = open(path, "rb").read()
    shoff, = struct.unpack_from("<I", d, 0x20)
    size, count = struct.unpack_from("<HH", d, 0x2E)
    sections = [struct.unpack_from("<10I", d, shoff + i * size) for i in range(count)]
    for s in sections:
        if s[1] != 2:
            continue
        names = sections[s[6]][4]
        for at in range(s[4], s[4] + s[5], 16):
            name, value, _, info, _, section = struct.unpack_from("<IIIBBH", d, at)
            if info >> 4 == 1 and 0 < section < 0xFF00:
                end = d.index(b"\0", names + name)
                yield d[names + name:end].decode("ascii", "replace"), value


def linked(root, eng, target):
    out = {}
    for region, names in eng.items():
        folder = "arm9_main" if region in ("arm9", "itcm") else region
        path = os.path.join(root, "build", "gamelink_data", f"{folder}_{target}", "ov.elf")
        if not os.path.exists(path):
            if region == "arm9":
                return None
            continue
        there = dict(elf_symbols(path))
        out[region] = {n: (there[n] & ~1 if k == "thumb" else there[n], k, s)
                       for n, (_, k, s) in names.items() if n in there}
    return out


def write(folder, table):
    os.makedirs(folder, exist_ok=True)
    for region, names in table.items():
        if not names:
            continue
        with open(os.path.join(folder, region + ".s"), "w", newline="\n") as f:
            f.write("@ made by tools/game-symbols.py\n.syntax unified\n")
            for name, (address, kind, _) in sorted(names.items()):
                what = "object" if kind == "data" else "function"
                f.write(f".globl {name}\n.type {name}, %{what}\n"
                        f".set {name}, {address | (kind == 'thumb'):#010x}\n")


# Comparing with the cartridges


def unpack(b):
    """The game's compressed code (MIi_UncompressBackward)."""
    size = len(b)
    head, grow = struct.unpack_from("<II", b, size - 8)
    if not grow:
        return bytes(b)
    stop, src, dst = size - (head & 0xFFFFFF), size - (head >> 24), size + grow
    b = bytearray(b) + bytearray(grow)
    while src > stop:
        src -= 1
        flags = b[src]
        for bit in range(8):
            if src <= stop:
                break
            if flags & 0x80 >> bit:
                token = b[src - 1] << 8 | b[src - 2]
                src -= 2
                for _ in range((token >> 12) + 3):
                    dst -= 1
                    b[dst] = b[dst + (token & 0xFFF) + 3]
            else:
                src -= 1
                dst -= 1
                b[dst] = b[src]
    return bytes(b)


def images(path):
    """{region: (start, code)} of a cartridge."""
    with open(path, "rb") as f:
        def part(at, n):
            f.seek(at)
            return f.read(n)
        h = part(0, 0x200)
        word = lambda at: struct.unpack_from("<I", h, at)[0]
        arm9, base = bytearray(part(word(0x20), word(0x2C))), word(0x28)
        params = next(i for i in range(0, 0x4000, 4) if arm9[i:i + 8] == bytes.fromhex("2106c0dedec00621")) - 0x1C
        first, _, start, _, _, packed = struct.unpack_from("<6I", arm9, params)
        code = unpack(arm9[:packed - base]) if packed else bytes(arm9)
        place, size = struct.unpack_from("<II", code, first - base)
        out = {"arm9": (base, code), "itcm": (place, code[start - base:start - base + size])}
        fat, y9 = part(word(0x48), word(0x4C)), part(word(0x50), word(0x54))
        for k in range(len(y9) // 32):
            number, ram, _, _, _, _, file, flags = struct.unpack_from("<8I", y9, k * 32)
            a, b = struct.unpack_from("<II", fat, file * 8)
            raw = part(a, b - a)
            out[f"ov{number:03d}"] = (ram, unpack(raw) if flags >> 24 & 1 else raw)
        return out


def compare(eng, table, old, new):
    """(functions compared, [(share, region, name)] of the ones that differ most)."""
    count, bad = 0, []
    for region, names in table.items():
        if region not in old or region not in new:
            continue
        (b0, d0), (b1, d1) = old[region], new[region]
        for name, (address, kind, size) in names.items():
            if kind == "data" or size < 8:
                continue
            a = d0[eng[region][name][0] - b0:][:size]
            b = d1[address - b1:][:size]
            same = sum(a[i:i + 2] == b[i:i + 2] for i in range(0, size - 1, 2)) / (size // 2)
            count += 1
            if same < 0.5:
                bad.append((round(same, 2), region, name))
    return count, sorted(bad)


def stay(eng, table, old, new):
    """langmap has no rows for the overlay in video memory (95). Its names
    stay where they are when the overlay has the same place and length there
    and nine tenths of its halfwords are the same. This is an assumption:
    aletheia's own links confirm it for White and French Black only."""
    if table.get("ov095"):
        return
    (b0, d0), (b1, d1) = old["ov095"], new["ov095"]
    same = sum(d0[i:i + 2] == d1[i:i + 2] for i in range(0, len(d0), 2))
    if (b0, len(d0)) == (b1, len(d1)) and same * 20 >= len(d0) * 9:
        table["ov095"] = dict(eng["ov095"])


def main():
    p = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    p.add_argument("aletheia")
    p.add_argument("out")
    p.add_argument("--roms")
    p.add_argument("--only", help="one cartridge, for example black")
    args = p.parse_args()
    eng, twice = english(args.aletheia)
    total = sum(map(len, eng.values()))
    print(f"English: {total} names, {twice} names left out that stand for two things")
    old = images(os.path.join(args.roms, "black.nds")) if args.roms else None
    failed = False
    for target in ["black"] + MAPPED + JAPANESE:
        if args.only and target != args.only:
            continue
        table = eng if target == "black" else \
            moved(args.aletheia, eng, target) if target in MAPPED else linked(args.aletheia, eng, target)
        if table is None:
            print(f"{target}: no link in aletheia's build folder, not written")
            failed = True
            continue
        if args.roms:
            new = images(os.path.join(args.roms, target + ".nds"))
            stay(eng, table, old, new)
        write(os.path.join(args.out, target), table)
        text = f"{target}: {sum(map(len, table.values()))} of {total} names"
        if args.roms:
            count, bad = compare(eng, table, old, new)
            text += f", {count} functions compared, {len(bad)} share less than half"
            for share, region, name in bad[:8]:
                text += f"\n    {share:.2f} {region} {name}"
        print(text, flush=True)
    return failed


if __name__ == "__main__":
    sys.exit(main())
