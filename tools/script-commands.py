#!/usr/bin/env python3
"""Makes core/src/script_commands.json and script_steps.json: the field script
commands of the game (a/0/5/7), their names and arguments, and the steps of
their movement lists, read from the aletheia tree.

  python tools/script-commands.py <aletheia folder> [--check] [--show NAME...]

The command table is the 609 handler pointers at 0x0217062C of overlay 10.
A handler's name and source file come from layout/function_addrs.tsv, and its
arguments from the order it fetches them in, following helper functions of
the same file. The fetches:

  SCRIPT_WORK_ReadWorkValue    u16   a number, or a variable read for its value
  SCRIPT_WORK_ReadWorkPointer  u16   a variable the command writes (or reads)
  VM_ReadU16, VM_GetU32              a plain number
  a byte read off vm->pc       u8    a plain number

MANUAL holds the commands whose fetches are not in one straight line; each
was read by hand. Every command's argument bytes must add up to the size
core/src/scripts.rs walks the game's scripts with (OPERAND_BYTES), or the
tool stops."""
import json
import os
import re
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "..", "core", "src", "script_commands.json")
TABLE = 0x0217062C
COUNT = 609
# Overlay 21: for each movement step, the list of functions that run it. The first one is its name.
STEPS_OUT = os.path.join(HERE, "..", "core", "src", "script_steps.json")
STEPS = 0x021D5F58
STEP_COUNT = 189
# What a step is called here, by the start of its name in aletheia.
STEP_WORDS = [
    ("DirPauseOn", "LockDirection"),
    ("DirPauseOff", "UnlockDirection"),
    ("AnimePauseOn", "StopAnimation"),
    ("AnimePauseOff", "PlayAnimation"),
    ("VanishOn", "Hide"),
    ("VanishOff", "Show"),
    ("MarkGyoe", "Exclaim"),
    ("Mark", "Icon"),
    ("Dir", "Face"),
    ("StayWalk", "WalkInPlace"),
    ("StayJump", "JumpInPlace"),
    ("StayStop", "Stop"),
    ("AnimeWait", "WaitAnimation"),
    ("Anime", "Animate"),
    ("Dash", "Run"),
]
WIDTH = {"value": 2, "var": 2, "u16": 2, "u32": 4, "u8": 1, "code": 4, "data": 4}
FETCH = {
    "SCRIPT_WORK_ReadWorkValue": "value",
    "SCRIPT_WORK_ReadWorkPointer": "var",
    "VM_ReadU16": "u16",
    "VM_GetU32": "u32",
    "ScriptVm_ReadU8": "u8",
    "ReadByte": "u8",
    "ReadScriptByte": "u8",
}
# Command number: its arguments, where the handler's text does not give them.
MANUAL = {
    # Jumps and calls: the distance from the end of the command.
    4: [["target", "code"]],
    30: [["target", "code"]],
    31: [["condition", "u8"], ["target", "code"]],
    32: [["condition", "u8"], ["target", "code"]],
    # One helper opens the window for both frames: message, then place.
    56: [["msgId", "value"], ["posKind", "u8"]],
    74: [["msgId", "value"], ["posKind", "u8"]],
    # Read through a pointer to vm->pc.
    69: [["msgId", "u16"], ["x", "u8"], ["y", "u8"], ["frameType", "u16"]],
    # White takes the first message, Black the second.
    73: [["msgFileId", "value"], ["whiteMsgId", "value"], ["blackMsgId", "value"], ["objId", "value"],
         ["windowKind", "value"], ["winType", "value"]],
    # A movement list, the distance from the end of the command.
    100: [["objId", "value"], ["movement", "data"]],
    # A work number read plainly, then looked up as the result.
    173: [["x", "u8"], ["y", "u8"], ["cursorPos", "value"], ["cancelable", "u8"], ["result", "var"]],
    174: [["x", "u8"], ["y", "u8"], ["cursorPos", "value"], ["cancelable", "u8"], ["result", "var"]],
    178: [["x", "u8"], ["y", "u8"], ["cursorPos", "value"], ["cancelable", "u8"], ["result", "var"]],
    # The wait step reads it, once the save is done.
    311: [["result", "var"]],
    # A warp list (WarpEntry, 10 bytes each, 0xFFFF ends it), as a distance.
    459: [["warps", "data"]],
    # A work number read plainly, then looked up as the result.
    346: [["cmd", "u16"], ["operand1", "value"], ["operand2", "value"], ["result", "var"]],
    449: [["mode", "u8"], ["result", "var"]],
}


def sizes():
    src = open(os.path.join(HERE, "..", "core", "src", "scripts.rs"), encoding="utf8").read()
    table = re.search(r"OPERAND_BYTES: \[u8; 609\] = \[(.*?)\];", src, re.S).group(1)
    return [int(x) for x in re.findall(r"\d+", table)]


def functions(path, cache={}):
    """name: body, for each function defined in a source file."""
    if path not in cache:
        text = re.sub(r"/\*.*?\*/", " ", open(path, encoding="utf8", errors="replace").read(), flags=re.S)
        cache[path] = {
            m.group(1): m.group(2) if m.group(2) is not None else m.group(3)
            for m in re.finditer(r"^[A-Za-z][\w \*]*?\b(\w+)\s*\([^;{}]*\)\s*\{(?:([^\n]*)\}\s*$|(.*?)^\})", text, re.M | re.S)
        }
    return cache[path]


ASSIGN = r"(?:\b(\w+)\s*=\s*(?:\([\w \*]+\)\s*)*)?"
RAW = r"\*\s*(?:\([\w ]+\*\)\s*)?vm->pc\b"


def fetches(body, funcs, depth=0):
    """The fetches of a body in text order: [argument name or None, kind]."""
    names = "|".join(list(FETCH) + [f for f in funcs if f not in FETCH])
    out = []
    for m in re.finditer(ASSIGN + r"(?:\b(" + names + r")\s*\((?=([^;]*))|(" + RAW + "))", body):
        into, call, rest, raw = m.groups()
        if raw:
            out.append([into, "u8"])
        elif call in FETCH:
            out.append([into, FETCH[call]])
        elif depth < 3 and re.match(r"\s*(?:\(\w+ \*\)\s*)?vm\b", rest):
            inner = fetches(funcs[call], funcs, depth + 1)
            if len(inner) == 1 and into:
                inner = [[into, inner[0][1]]]
            out += inner
    return out


def overlay(root, number):
    """Reads a word of an overlay by its address."""
    blob = open(os.path.join(root, f"extract/overlays_dec/y9_{number:04}.bin"), "rb").read()
    layout = json.load(open(os.path.join(root, "layout/layout.json")))

    def find(o):
        if isinstance(o, dict):
            if o.get("id") == number and "ram_start" in o:
                return o["ram_start"]
            o = list(o.values())
        if isinstance(o, list):
            for v in o:
                r = find(v)
                if r:
                    return r
        return None

    base = find(layout)
    return lambda a: struct.unpack_from("<I", blob, a - base)[0]


def addresses(root):
    """address: each function there, as (module, name, source)."""
    at = {}
    for line in open(os.path.join(root, "layout/function_addrs.tsv"), encoding="utf8"):
        f = line.rstrip("\n").split("\t")
        if len(f) > 5 and f[1].startswith("0x"):
            at.setdefault(int(f[1], 16), []).append((f[0], f[2], f[5]))
    return at


def steps(root):
    word, at = overlay(root, 21), addresses(root)
    out = []
    for n in range(STEP_COUNT):
        first = word(word(STEPS + 4 * n)) & ~1
        name = next(x[1] for x in at[first] if x[0] == "ov021").removeprefix("FLDMMDL_ACMD_")
        name = re.sub("Init$", "", name)
        for old, new in STEP_WORDS:
            if name.startswith(old):
                name = new + name[len(old):]
                break
        out.append(name if name not in out else f"{name}_{n}")
    return out


def handlers(root):
    word, at = overlay(root, 10), addresses(root)
    for op in range(COUNT):
        a = word(TABLE + 4 * op) & ~1
        if not a:
            yield op, None, None
            continue
        both = at[a]
        own = [x for x in both if x[0] in ("arm9", "itcm", "ov010", "ov021")] or both
        yield op, own[0][1], own[0][2]


def main():
    root = sys.argv[1]
    size = sizes()
    rows, wrong = [], []
    alias = re.compile(r"&\s*\w+->pc\b|=\s*(?:\([\w \*]+\)\s*)?\w+->pc\s*;")
    for op, name, path in handlers(root):
        if name is None:
            rows.append(None)
            continue
        funcs = functions(os.path.join(root, path))
        args = MANUAL.get(op)
        if args is None:
            if name not in funcs:
                wrong.append((op, name, path, "no body"))
                rows.append(None)
                continue
            args = fetches(funcs[name], funcs)
            if alias.search(funcs[name]):
                print("  reads through a copy of pc:", op, name, args)
            if re.search(r"->pc\s*\+", funcs[name]):
                print("  takes an address:", op, name, args)
            # Two fetches in one statement: the text does not give their order.
            for st in re.split(r"[;{}]", funcs[name]):
                if len(re.findall(r"\b(?:" + "|".join(FETCH) + r")\s*\(", st)) > 1:
                    print("  order to check:", op, name, " ".join(st.split())[:150])
        total = sum(WIDTH[k] for _, k in args)
        if total != size[op]:
            wrong.append((op, name, path, f"reads {total} bytes, the table says {size[op]}: {args}"))
        rows.append({"op": op, "name": name, "source": path, "args": args})
    print(f"{sum(r is not None for r in rows)} commands, {len(wrong)} wrong")
    for w in wrong:
        print(" ", *w)
    if "--show" in sys.argv:
        for r in rows:
            if r and (r["name"] in sys.argv or str(r["op"]) in sys.argv):
                print(r["op"], r["name"], r["args"])
                print(functions(os.path.join(root, r["source"])).get(r["name"], "")[:1600])
    if wrong:
        sys.exit(1)
    if "--check" not in sys.argv:
        with open(OUT, "w", encoding="utf8", newline="\n") as f:
            f.write("[\n" + ",\n".join(json.dumps(r) for r in rows) + "\n]\n")
        with open(STEPS_OUT, "w", encoding="utf8", newline="\n") as f:
            f.write("[\n" + ",\n".join(json.dumps(s) for s in steps(root)) + "\n]\n")


main()
