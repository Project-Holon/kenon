"""Gives test commands to an exported ROM that runs in melonDS (core/rom/debug/debug.c).

    python tools/rom-debug.py <process id> <code.json> <ROM> <command>...

The ROM is exported with KENON_ROM_CODE=<code.json>, which `tools/rom-code.py
--debug` makes. The commands are eidos's test switches: `party=587:50,715:30`
(species[.form]:level), `moves=0:85,344,0,0` (member: moves), `items=17:5,27:3`,
`mon=0:0xA0:1` (member:param:value), `unlock`, `warp=389 12568 0 12072 0`,
`weather=2` and `season=3` (for battles until the next map),
`battle=wild 505.1 20 33,33,33,33` (species[.form], level, moves) and
`battle=trainer 33`. In a battle, `use=0,1,0` uses those moves of the first
Pokemon, one a turn (up to eight; none forgets the rest), and `wait` ends when the menu is back. Each
waits until the game has taken the one before.
"""

import ctypes
import json
import re
import struct
import sys
import time
from ctypes import wintypes

WILD, TRAINER, PARTY, MOVES, ITEM, UNLOCK, WARP, MON, SKY = range(1, 10)
RAM, SIZE = 0x02000000, 0x400000
# The start of the main program that is never packed: ROM 0x4000 is RAM 0x4000.
AT = 0x1000


class Region(ctypes.Structure):
    _fields_ = [("base", ctypes.c_ulonglong), ("first", ctypes.c_ulonglong), ("asked", wintypes.DWORD), ("part", wintypes.DWORD),
                ("size", ctypes.c_ulonglong), ("state", wintypes.DWORD), ("protect", wintypes.DWORD), ("kind", wintypes.DWORD), ("rest", wintypes.DWORD)]


class Memory:
    """The DS's main memory in the emulator."""

    def __init__(self, process, rom, mark):
        self.dll = ctypes.windll.kernel32
        self.dll.OpenProcess.restype = wintypes.HANDLE
        self.dll.VirtualQueryEx.argtypes = [wintypes.HANDLE, ctypes.c_void_p, ctypes.c_void_p, ctypes.c_size_t]
        for f in (self.dll.ReadProcessMemory, self.dll.WriteProcessMemory):
            f.argtypes = [wintypes.HANDLE, ctypes.c_void_p, ctypes.c_void_p, ctypes.c_size_t, ctypes.c_void_p]
        self.handle = self.dll.OpenProcess(0x438, 0, process)
        with open(rom, "rb") as f:
            f.seek(0x4000 + AT)
            key = f.read(64)
        found, at, r = [], 0, Region()
        while self.dll.VirtualQueryEx(self.handle, at, ctypes.byref(r), ctypes.sizeof(r)):
            if r.state == 0x1000 and r.protect & 0x66 and SIZE <= r.size < 0x20000000:
                data, i = self.get(r.base, r.size), -1
                while (i := data.find(key, i + 1)) >= 0:
                    start = i - 0x4000 - AT
                    if start >= 0 and data[start + mark - RAM:][:4] == b"KENN":
                        found.append(r.base + start)
            at = r.base + r.size
        if len(set(found)) != 1:
            sys.exit(f"The game's memory was found {len(set(found))} times.")
        self.base = found[0] - RAM

    def get(self, at, size):
        b, n = ctypes.create_string_buffer(size), ctypes.c_size_t()
        self.dll.ReadProcessMemory(self.handle, at, b, size, ctypes.byref(n))
        return b.raw[:n.value]

    def words(self, at, count):
        return struct.unpack(f"<{count}i", self.get(self.base + at, count * 4))

    def put(self, at, words):
        b = struct.pack(f"<{len(words)}i", *words)
        if not self.dll.WriteProcessMemory(self.handle, self.base + at, b, len(b), None):
            sys.exit("The command could not be written.")


def number(text):
    return int(text, 0)


def mon(text):
    species, _, form = text.partition(".")
    return number(species), number(form or "0")


def orders(command):
    """The mailbox's words for a command, up to eight each."""
    name, _, text = command.partition("=")
    if name == "party":
        for slot, one in enumerate(text.split(",")):
            who, _, level = one.partition(":")
            species, form = mon(who)
            if species:
                yield PARTY, slot, species, number(level or "50"), form
    elif name == "moves":
        slot, _, moves = text.partition(":")
        yield (MOVES, number(slot), *map(number, moves.split(",")))
    elif name == "items":
        for one in text.split(","):
            item, _, count = one.partition(":")
            yield ITEM, number(item), number(count or "1")
    elif name == "mon":
        yield (MON, *map(number, text.split(":")))
    elif name == "unlock":
        yield (UNLOCK,)
    elif name == "weather":
        yield SKY, number(text), -1
    elif name == "season":
        yield SKY, -1, number(text)
    elif name == "warp":
        zone, x, y, z, turn = text.split()
        yield (WARP, number(zone), *(int(float(v) * 4096) for v in (x, y, z)), number(turn))
    elif name == "battle" and (m := re.fullmatch(r"trainer (\d+)", text)):
        yield TRAINER, number(m[1])
    elif name == "battle" and (m := re.fullmatch(r"wild ([\d.]+) (\d+)(?: ([\d,]+))?", text)):
        species, form = mon(m[1])
        yield (WILD, species, number(m[2]), form, *map(number, (m[3] or "0").split(",")))
    else:
        sys.exit(f"No such command: {command}")


def main():
    process, code, rom = sys.argv[1:4]
    todo = [o for c in sys.argv[4:] for o in ([c] if c == "wait" or c.startswith("use=") else orders(c))]
    with open(rom, "rb") as f:
        f.seek(12)
        cart = f.read(4).decode()
    with open(code, encoding="utf-8") as f:
        ours = json.load(f)[cart]
    mailbox = int(ours["places"]["mailbox"], 16)
    memory = Memory(int(process), rom, int(ours["base"], 16))
    turns = int(ours["places"]["turns"], 16)
    for order in todo:
        if order == "wait":
            end = time.time() + 90
            while memory.words(turns, 2) != (0, 1):
                if time.time() > end:
                    sys.exit("The battle did not come back to its menu.")
                time.sleep(0.05)
            continue
        if isinstance(order, str):
            memory.put(turns, [sum(int(m) + 1 << 4 * i for i, m in enumerate(filter(None, order[4:].split(",")))), 0])
            continue
        words = list(order) + [0] * (8 - len(order))
        memory.put(mailbox + 4, words[1:])
        memory.put(mailbox, words[:1])
        end = time.time() + 20
        while memory.words(mailbox, 1)[0]:
            if time.time() > end:
                memory.put(mailbox, [0])
                sys.exit(f"The game did not take {order}. Is the player free to walk?")
            time.sleep(0.05)
    print("done", len(todo))


main()
