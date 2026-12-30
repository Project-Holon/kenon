"""Compiles core/rom/*.c for the DS and writes core/src/rom_code.json, the code
an exported ROM carries (core/src/romblock.rs).

    python tools/rom-code.py <aletheia checkout> <folder with the ROMs> <zig> <eidos checkout>

The game's functions sit elsewhere in each cartridge, so the code is linked
once for each, with the addresses from tools/game-symbols.py. It ends at the
end of the DS's main arena; tables a project adds go before it.

A comment "replaces: <region> <name>" names a function of the game that jumps
to our new_<name>. "call: <region> <name> <callee> <n>" names one call in a
function of the game that goes to the function below the comment instead. Each
is written with its file's name, so the exporter can leave a file's out.
"wraps: <region> <name>" sends the calls and pointers a region has for a function
to around_<name>, which can still call the game's own. The region "all" is every one
but those a "call:" names.
"both: <region> <a> <b>" above a function (value, n): the game's functions a and
b, two short ones in a row, both go to it, with n 0 and 1.

eidos already has some of the game's functions in a form that knows new types,
written for the DS's own structures. EIDOS lists the ones an exported ROM takes.
"uses: <region>" gives a file the names of one more part of the game.
"part: <name>" makes a file's functions go with that part instead of its own;
"part: <a> <b>" with either.

core/src/rom_rules.json lists what the code does of eidos's rules: the events it
fires, and the values and actions rules.c and state.c have a case for.

With `--debug <out.json> <cartridge>...` after the folders, the code also has the
test commands of core/rom/debug, for those cartridges only. A debug build of
kenon exports it when KENON_ROM_CODE names that file.
"""

import glob
import importlib.util
import json
import os
import re
import struct
import subprocess
import sys
import tempfile

import capstone
from concurrent.futures import ThreadPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
ROM = os.path.join(HERE, "..", "core", "rom")
HOST = os.path.join(ROM, "host")
MOD_FILES = ["api.c", "memory.c", "mod_message.c"]
TOP = 0x023E0000
CARTS = {"black": "IRBO", "white": "IRAO", "black_de": "IRBD", "white_de": "IRAD",
         "black_es": "IRBS", "white_es": "IRAS", "black_fr": "IRBF", "white_fr": "IRAF",
         "black_it": "IRBI", "white_it": "IRAI", "black_ja": "IRBJ", "white_ja": "IRAJ"}
# {part: {file of eidos's stubs/ov: its functions}}. "a b" is for either part.
EIDOS = {"types machines": {
    "patch_ov070_itemmenu": ["ITEMMENU_SetMoveTypeIconsVisible", "ITEMMENU_PrintMoveInfoText", "ITEMMENU_FreeGraphics", "ITEMMENU_DrawMoveInfo"]},
         "machines": {
    "patch_ov021_scrcmd_proc_fld": ["SCRCMD_PROC_FLD_SetItemSlot", "SCRCMD_PROC_FLD_ShowTmBuyConfirm"]},
         "wild": {
    "patch_ov021_field_encount_form": ["FIELD_ENCOUNT_LoadSlots", "FIELD_ENCOUNT_RollSlotMon", "FIELD_ENCOUNT_PickSlotByType"]},
         "balls": {
    "patch_ov092_event_battle_return_ball": ["EVENT_BATTLE_RETURN_ApplyHealBall"],
    "patch_ov093_btl_server_flow_ball": ["BTL_SERVER_FLOW_GetBallCatchRate"],
    "patch_ov093_btl_server_flow_capture": ["BTL_SERVER_FLOW_CalcCaptureShakes"],
    "patch_ov094_btlv_effvm_ball": ["BTLV_EFFVM_ResolveParticleKey", "BTLV_EFFVM_CmdLoadClactFromPoke"]},
         # Each with every function it patches.
         "effects": {f"patch_{name}": None for name in (
             "ov021_field_encount ov021_field_event_check_ability ov092_event_battle_return ov093_btl_action_word_ability "
             "ov093_btl_calc ov093_btl_calc_moves ov093_btl_server_cmd_gimmick ov093_btl_client_ability ov093_btl_client_moves "
             "ov093_btl_event ov093_btl_event_moves ov093_btl_main_ability ov093_btl_pokeparam "
             "ov093_btl_pokeparam_moves ov093_btl_server_flow ov093_btl_server_flow_ability ov093_btl_server_flow_moves "
             "ov093_btl_sickcont_moves ov093_hand_common_moves ov093_hand_item ov093_hand_item_ability "
             "ov093_hand_item_moves ov093_hand_tokusei ov093_hand_tokusei_moves ov093_hand_waza "
             "ov093_hand_waza_ability ov095_btl_id_sets_ability ov095_btl_id_sets_moves ov095_btl_sick_moves "
             "ov095_hand_side_moves ov096_tr_ai ov096_tr_ai_ability").split()},
         "gimmicks": {f"patch_{name}": None for name in (
             "ov093_btl_client_auto ov093_btl_client_gimmick ov093_btl_pokeparam_form ov093_btl_pokeparam_gimmick "
             "ov093_btl_server_flow_gimmick ov093_hand_item_gimmick ov093_hand_tokusei_gimmick ov093_hand_waza_gimmick "
             "ov094_btlv_mcss_size").split()},
         "types": {
    "patch_ov131_p_sta_info": ["P_STA_INFO_ShowPage"],
    "patch_ov131_p_sta_skill": ["P_STA_SKILL_ShowCantForgetMsg", "P_STA_SKILL_ApplyMovesScreen", "P_STA_SKILL_ShowSlot"],
    "patch_ov131_p_status": ["P_STATUS_DeleteObjResource"],
    "patch_ov170_box2_seq": ["BOX2_SEQ_LoadBoxScreen", "BOX2_SEQ_ShowHandSlot", "BOX2_SEQ_ReleaseBoxGraphics"],
    "patch_ov173_poke_summary_actor": ["POKE_SUMMARY_ACTOR_InitSystem", "POKE_SUMMARY_ACTOR_DeleteSystem", "POKE_SUMMARY_ACTOR_SetMoveIcon",
                                       "POKE_SUMMARY_ACTOR_FlushPendingTransfers", "POKE_SUMMARY_ACTOR_LayoutMoveActors"],
    "patch_ov206_zukan_info_types": ["ZUKAN_INFO_CreateIconActors", "ZUKAN_INFO_DeleteIconActors", "ZUKAN_INFO_ShowFormPair", "ZUKAN_INFO_LayoutFormPairEx"],
    "patch_ov210_zknsearch_list": ["ZKNSEARCH_LIST_InitFrameList2"],
    "patch_ov210_zknsearch_main": ["ZKNSEARCH_MAIN_LookupEntryId", "ZKNSEARCH_MAIN_LookupSavedEntryId"]}}
# Code only these overlays use comes and goes with them (core/rom/windows.c).
WINDOWS = {"battle": ("ov093", "ov094", "ov095", "ov096"), "field": ("ov021",)}
# The names the compiler gives arithmetic, and the game's own functions.
# A division leaves the quotient and the remainder.
# (_div_by_zero_check is the start of the unsigned one, _u32_div_f.)
DIVIDE = {"__aeabi_uidiv": "_div_by_zero_check", "__aeabi_uidivmod": "_div_by_zero_check", "__aeabi_idiv": "_s32_div_f", "__aeabi_idivmod": "_s32_div_f",
          "__aeabi_lmul": "_ll_mul", "__aeabi_ldivmod": "_ll_divmod_entry_signed+16", "__aeabi_uldivmod": "_ll_divmod_entry_signed+448", "__aeabi_ui2f": "_u32_to_float", "__aeabi_fadd": "__fadd", "__aeabi_f2iz": "_f2s"}
# The Japanese game's search screen and Options screen are other builds of the code.
NOT_JAPANESE = ["ov210", "ov068"]
# eidos's g_pm_language: the DS's numbers for the languages.
LANGUAGE = {"ja": 1, "fr": 3, "it": 4, "de": 5, "es": 7}
# What our copies of the game's functions are called. The gimmicks have some that
# other parts have too; the exporter writes theirs last (core/src/romblock.rs).
OURS = {"gimmicks": "more_"}
TARGET = ["-target", "thumb-freestanding-eabi", "-mcpu=arm946e_s"]
FLAGS = ["-Os", "-mthumb", "-fsigned-char", "-fno-short-enums", "-ffunction-sections", "-fdata-sections",
         "-ffreestanding", "-fno-builtin", "-Wall", "-Werror", "-Wno-unused-parameter"]


def load(name):
    spec = importlib.util.spec_from_file_location(name, os.path.join(HERE, name + ".py"))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def elf(path):
    """The images from the first address on (the windows' and, as "", the rest), and the symbols."""
    b = open(path, "rb").read()
    shoff, = struct.unpack_from("<I", b, 0x20)
    size, count = struct.unpack_from("<HH", b, 0x2E)
    heads = [struct.unpack_from("<10I", b, shoff + i * size) for i in range(count)]
    names = heads[struct.unpack_from("<H", b, 0x32)[0]][4]
    images = {}
    for h in heads:
        if h[2] & 2 and h[5]:  # SHF_ALLOC
            name = b[names + h[0]:b.index(b"\0", names + h[0])].decode()[1:]
            images.setdefault(name if name in WINDOWS else "", []).append(h)
    # The windows share addresses. In the file each needs its own place.
    spans = sorted((h[4], h[4] + h[5]) for kept in images.values() for h in kept if h[1] == 1)
    assert all(a[1] <= b[0] for a, b in zip(spans, spans[1:])), "sections lie over each other in the file"
    for window, kept in images.items():
        start, end = min(h[3] for h in kept), max(h[3] + h[5] for h in kept)
        image = bytearray(end - start)
        for h in kept:
            if h[1] == 1:  # SHT_PROGBITS
                image[h[3] - start:h[3] - start + h[5]] = b[h[4]:h[4] + h[5]]
        images[window] = start, bytes(image)
    symbols = {}
    for h in heads:
        if h[1] == 2:
            names = heads[h[6]][4]
            for at in range(h[4], h[4] + h[5], 16):
                name, value = struct.unpack_from("<II", b, at)
                text = b[names + name:b.index(b"\0", names + name)].decode()
                symbols[text] = value
    return images, symbols


def patched(path):
    """The game's functions one of eidos's files has. One that EIDOS does not
    list stays the game's, and is left out by the linker."""
    with open(path, encoding="utf-8") as f:
        return [n for line in re.findall(r"^ \* patches: \S+ (.*)", f.read(), re.M) for n in line.split()]


def undefined(path):
    """The names an object takes from elsewhere."""
    return names_of(path, lambda section, info: section == 0)


def defined(path):
    """The names an object has for others."""
    return names_of(path, lambda section, info: section != 0 and info >> 4 != 0)


def names_of(path, wanted):
    b = open(path, "rb").read()
    shoff, = struct.unpack_from("<I", b, 0x20)
    size, count = struct.unpack_from("<HH", b, 0x2E)
    heads = [struct.unpack_from("<10I", b, shoff + i * size) for i in range(count)]
    out = set()
    for h in heads:
        if h[1] == 2:
            names = heads[h[6]][4]
            for at in range(h[4] + 16, h[4] + h[5], 16):
                name, _, _, info, _, section = struct.unpack_from("<IIIBBH", b, at)
                if wanted(section, info):
                    out.add(b[names + name:b.index(b"\0", names + name)].decode())
    return out


def call_at(image, at, size, callee, n, kind):
    """The n-th call of callee in a function: its address and bytes. One that is
    too far for a call goes through a stub: bx pc; nop; ldr ip, [pc]; bx ip; the address."""
    base, data = image[:2]
    md = capstone.Cs(capstone.CS_ARCH_ARM, capstone.CS_MODE_THUMB if kind == "thumb" else capstone.CS_MODE_ARM)
    md.skipdata = True
    stub, goals, i = bytes.fromhex("7847c04600c09fe51cff2fe1") + struct.pack("<I", callee | 1), {callee & ~1}, -1
    while (i := data.find(stub, i + 1)) >= 0:
        goals.add(base + i)
    found = [i for i in md.disasm(data[at - base:at - base + size], at)
             if i.mnemonic in ("bl", "blx") and int(i.op_str[1:], 16) in goals]
    if len(found) < n:
        sys.exit(f"no call {n} of {callee:#x} in {at:#x}")
    return found[n - 1].address, bytes(found[n - 1].bytes)


def bl(at, to):
    offset = (to & ~1) - (at + 4)
    assert -(1 << 22) <= offset < 1 << 22, (hex(at), hex(to))
    return struct.pack("<HH", 0xF000 | offset >> 12 & 0x7FF, 0xF800 | offset >> 1 & 0x7FF)


def call(at, to, arm):
    """A Thumb call, `blx` when it is of an ARM function."""
    if not arm:
        return bl(at, to)
    low, high = struct.unpack("<HH", bl(at & ~3, to))
    return struct.pack("<HH", low, high & ~0x1000)


def users(image, at, to, arm=False):
    """Where an overlay's Thumb code calls the function at `at` or holds its address, with the bytes there and for `to`."""
    base, data = image[0], bytes(image[1])
    for i in range(0, len(data) - 3, 2):
        old = data[i:i + 4]
        if i % 4 == 0 and old == struct.pack("<I", at | (not arm)):
            yield base + i, old, struct.pack("<I", to | 1)
        elif old[1] >> 3 == 30 and old[3] >> 3 == (29 if arm else 31) and abs(at - base - i) < 1 << 21 and old == call(base + i, at, arm):
            yield base + i, old, bl(base + i, to)


def same_code(ours, theirs, names):
    """The maps say nothing about overlay 95, whose functions are the same in
    every cartridge. The Japanese one is a little shorter, and its later half
    comes earlier: the pointers to it are what differs."""
    (base, a), (_, b) = ours[:2], theirs[:2]
    assert ours[0] == theirs[0]
    late = -0x1C if len(a) != len(b) else 0
    out = {}
    for name, (at, kind, size) in names.items():
        # Lists come after the code. Two of them are told apart by their start.
        for move in {late} if kind == "data" else {0, late}:
            start, end = at - base, at - base + (size or 8)
            ok = 0 <= start < end <= len(a)
            for i in range(start & ~3, end, 4) if ok else ():
                word, = struct.unpack_from("<I", a, i)
                other = bytes(b[i + move:i + move + 4])
                here = slice(max(start - i, 0), end - i)
                # A pointer goes to either half.
                ok = ok and any(struct.pack("<I", word + m)[here] == other[here] for m in ({0, late} if base <= word < base + len(a) else {0}))
            if ok:
                out[name] = (at + move, kind, size)
    return out


def rules():
    """What the ROM's code knows of eidos's rules."""
    text = {}
    for path in glob.glob(os.path.join(ROM, "*.c")):
        with open(path, encoding="utf-8") as f:
            text[os.path.basename(path)] = f.read()
    state = text["state.c"]
    out = {"events": re.findall(r"\bFire\(EVENT_(\w+)", "".join(text.values())),
           "reads": re.findall(r"(?:case |== |\{)STATE_(\w+)", state.split("/* writes:")[0]),
           "writes": re.search(r"/\* writes: (.*) \*/", state)[1].split(),
           "actions": [a.lower() for a in re.findall(r"case ACT_(\w+)", text["rules.c"])]}
    # Fields of an event a rule cannot use here, and the ones it can only read.
    for kind in "leaves", "fixed":
        word = {"fixed": "reads"}.get(kind, kind)
        out[kind] = [f"{event}.{field}" for event, fields in re.findall(rf"(?:/\*| \*) {word}: (\w+) (.*?)(?: \*/|$)", "".join(text.values()), re.M) for field in fields.split()]
    with open(os.path.join(HERE, "..", "core", "src", "rom_rules.json"), "w", encoding="utf-8", newline="\n") as f:
        json.dump({k: sorted(set(v)) for k, v in out.items()}, f, indent=1)
        f.write("\n")


def main():
    rules()
    root, roms, zig, eidos = sys.argv[1:5]
    gs = load("game-symbols")
    english, _ = gs.english(root)
    sources = sorted(glob.glob(os.path.join(ROM, "*.c")))
    to, carts = os.path.join(HERE, "..", "core", "src", "rom_code.json"), CARTS
    if sys.argv[5:6] == ["--debug"]:
        to, carts = sys.argv[6], {c: CARTS[c] for c in sys.argv[7:]}
        sources += sorted(glob.glob(os.path.join(ROM, "debug", "*.c")))
    replaces, wraps, calls, boths, uses, places = [], [], [], [], set(), []
    for files in EIDOS.values():
        for name, functions in files.items():
            files[name] = functions or patched(os.path.join(eidos, "stubs", "ov", name + ".c"))
    for path in sources:
        with open(path, encoding="utf-8") as f:
            text = f.read()
        named = re.search(r"^ \* part: ([\w ]+)", text, re.M)
        part = named[1] if named else os.path.basename(path)[:-2]
        uses |= set(re.findall(r"^ \* uses: (\w+)", text, re.M))
        places += [n for line in re.findall(r"^/\* place: (.*) \*/", text, re.M) for n in line.split()]
        here = re.findall(r"^(?:/\*| \*) replaces: (\w+) (\w+)", text, re.M)
        around = re.findall(r"^(?:/\*| \*) wraps: (\w+) (\w+)", text, re.M)
        there = re.findall(r"^/\* call: (\w+) (\w+) (\w+) (\d+) \*/\n(?=(?:/\* call: .*\n)*.*?(\w+)\()", text, re.M)
        both = re.findall(r"^/\* both: (\w+) (\w+) (\w+)[^/]*\*/\n.*?(\w+)\(", text, re.M)
        boths += [(*b, part) for b in both]
        if {b[3] for b in both} | {f"new_{n}" for _, n in here} | {f"around_{n}" for _, n in around} | {c[4] for c in there} != set(re.findall(r"^(?!static)\w.*?\b((?:new|around)_\w+)\([^;]*$", text, re.M)):
            sys.exit(f"{path}: a new_ function without its comment, or a comment without its function")
        replaces += [(*h, part) for h in here]
        wraps += [(*a, part) for a in around]
        calls += [(*c, part) for c in there]
    for part, files in EIDOS.items():
        for name, functions in files.items():
            region = name.split("_")[1]
            uses |= {region, "ov067"}
            replaces += [(region, f, part) for f in functions]
    out = {}
    with tempfile.TemporaryDirectory() as tmp:
        env = dict(os.environ, ZIG_GLOBAL_CACHE_DIR=os.path.join(tmp, "g"), ZIG_LOCAL_CACHE_DIR=os.path.join(tmp, "l"))

        def run(*args):
            p = subprocess.run([zig, *args], env=env, capture_output=True, text=True)
            if p.returncode:
                sys.exit(p.stderr[-4000:])

        # eidos keeps room for every setting in each entry. Here an entry points at
        # what it has (core/src/romeffects.rs writes them).
        with open(os.path.join(eidos, "sdk", "battle_handlers.c"), encoding="utf-8") as f:
            handlers = f.read()
        for old, new in [("Param params[MAX_PARAMS];", "Param *params;"), ("u16   points[MAX_POINTS];", "u16  *points;"), ("Part  parts[MAX_PARTS];", "Part *parts;")]:
            assert handlers.count(old) == 1, old
            handlers = handlers.replace(old, new)
        small = os.path.join(tmp, "small")
        os.mkdir(small)
        with open(os.path.join(small, "battle_handlers.c"), "w", encoding="utf-8") as f:
            f.write(handlers)
        # The exporter makes room for these when the mod needs them.
        with open(os.path.join(eidos, "sdk", "battle_code.c"), encoding="utf-8") as f:
            own = f.read()
        for old, new, count in [("static Work g_work[64];", "Work *g_work;", 1), ("sizeof g_work / sizeof g_work[0]", "64", 2),
                                ("static Field g_fields[MAX_FIELDS];", "Field *g_fields;", 1)]:
            assert own.count(old) == count, old
            own = own.replace(old, new)
        with open(os.path.join(small, "battle_code.c"), "w", encoding="utf-8") as f:
            f.write(own)
        # The battle's record of its gimmicks is one block, which a project
        # without them does not have (core/rom/gimmicks.c).
        with open(os.path.join(eidos, "sdk", "battle_gimmick.c"), encoding="utf-8") as f:
            text = f.read()
        fields = []
        for name in "g_used g_sent g_keep g_ui g_z g_dyn g_size g_tera g_gmax_base g_dyn_turns g_quiet".split():
            found = re.findall(rf"^static ((\w+) {name}((?:\[[^]]+\])+);)\n", text, re.M)
            assert len(found) == 1, name
            text = text.replace(f"static {found[0][0]}\n", "")
            fields.append(f"    {found[0][1]} {name}_{found[0][2]};\n")
        # What the exporter fills in (gimmicks.c) has to stay as it is.
        text, count = re.subn(r"^static (?=[\w ]+\*?(?:g_look|g_megas|g_items|g_item_count|g_tera_on|g_battle_line_ok)\b)", "", text, flags=re.M)
        assert count == 6, count
        mark = "/* Test switch EIDOS_GIMMICK_LOG=1"
        assert text.count(mark) == 1
        names = "".join(f"#define {n} (gimmicks->{n}_)\n" for n in re.findall(r" (g_\w+)_\[", "".join(fields)))
        text = text.replace(mark, "struct Gimmicks {\n" + "".join(fields) + "};\nstruct Gimmicks *gimmicks;\n" + names + mark)
        text, count = re.subn(r"\b(pokeId|i) (<|>=) BW_GIMMICK_POKES", r"\1 \2 (gimmicks ? BW_GIMMICK_POKES : 0)", text)
        assert count == 28, count
        with open(os.path.join(small, "battle_gimmick.c"), "w", encoding="utf-8") as f:
            f.write(text)
        # The view's background is this ROM's own (core/rom/scenery.c).
        client = "patch_ov093_btl_client_gimmick"
        with open(os.path.join(eidos, "stubs", "ov", client + ".c"), encoding="utf-8") as f:
            text = f.read()
        for old, new in [("CL_SEQ_FN(cl) = step_background;", "CL_SEQ_FN(cl) = (BtlClientSeqFn)StepBackground;"),
                         ("int BTL_CLIENT_StepRunServerCommands(", "extern int StepBackground(void *client, int *state, int *args);\nint BTL_CLIENT_StepRunServerCommands(")]:
            assert text.count(old) == 1, old
            text = text.replace(old, new)
        with open(os.path.join(small, client + ".c"), "w", encoding="utf-8") as f:
            f.write(text)
        # 32 bits, as the DS: the structures hold addresses.
        test = os.path.join(tmp, "rules.exe")
        run("cc", "-target", "x86-windows-gnu" if os.name == "nt" else "x86-linux-musl", "-w", "-fsigned-char", os.path.join(HERE, "rom-rules.c"), "-o", test)
        wrong = subprocess.run([test], capture_output=True, text=True)
        if wrong.returncode:
            sys.exit(wrong.stdout + wrong.stderr or f"rom-rules.c: {wrong.returncode}")
        words = os.path.join(tmp, "words.exe")
        run("cc", "-w", "-I", os.path.join(eidos, "sdk"), os.path.join(HERE, "rom-effects.c"), "-o", words)
        with open(os.path.join(HERE, "..", "core", "src", "rom_effects.json"), "wb") as f:
            f.write(subprocess.run([words], check=True, capture_output=True).stdout.replace(b"\r\n", b"\n"))
        icons = os.path.join(tmp, "icons")
        os.mkdir(icons)
        with open(os.path.join(icons, "kit.h"), "w"):
            pass  # rom-gimmicks.c has what the icons need of it
        run("cc", "-w", "-I", os.path.join(eidos, "sdk"), os.path.join(HERE, "rom-gimmicks.c"), "-o", words, "-I", os.path.join(eidos, "engine", "ui"), "-I", icons)
        with open(os.path.join(HERE, "..", "core", "src", "rom_gimmicks.json"), "wb") as f:
            f.write(subprocess.run([words], check=True, capture_output=True).stdout.replace(b"\r\n", b"\n"))

        # What a mod's own code calls (core/rom/mods/). The export links it with the mod.
        jobs, shared = [], []
        for name in MOD_FILES:
            path = os.path.join(eidos, "sdk", name) if name == "mod_message.c" else os.path.join(ROM, "mods", name)
            shared.append(os.path.join(tmp, "mods_" + name[:-2] + ".o"))
            jobs.append(["cc", *TARGET, *[f for f in FLAGS if not f.startswith("-W")], "-w", "-I", ROM, "-I", HOST, "-I", os.path.join(eidos, "sdk"),
                         "-I", eidos, "-c", path, "-o", shared[-1]])
        with open(os.path.join(ROM, "mods", "api.c"), encoding="utf-8") as f:
            fails, nothing = (re.sub(r"[^\w ]", "", t.replace("\n", " ")).split() for t in re.findall(r"/\* (?:fails|nothing): (.*?)\*/", f.read(), re.S))
        answers = os.path.join(tmp, "answers.s")
        with open(answers, "w") as f: # each in a section of its own: the linker keeps what a mod calls
            f.write(".syntax unified\n.thumb\n")
            for code, names in (("movs r0, #0; mvns r0, r0; adds r1, r0, #0; bx lr", fails), ("movs r0, #0; movs r1, #0; bx lr", nothing)):
                f.writelines(f".section .text.eidos_{n}, \"ax\"\n.globl eidos_{n}\n.type eidos_{n}, %function\n.thumb_func\neidos_{n}: {code}\n" for n in names)
        shared.append(os.path.join(tmp, "mods_answers.o"))
        jobs.append(["cc", *TARGET, "-c", answers, "-o", shared[-1]])
        with open(os.path.join(eidos, "eidos_wasm.h"), encoding="utf-8") as f:
            calls_ = set(re.findall(r'EIDOS_IMPORT\("(\w+)"\)', f.read()))
        for job in jobs:
            run(*job)
        made = {n[6:] for o in shared for n in defined(o) if n.startswith("eidos_")}
        assert made == calls_, ("the header's calls and ours", made ^ calls_)
        wants = undefined(shared[0]) - {n for o in shared for n in defined(o)} - {""}
        wants -= {n for n in wants if n.startswith(("kenon_mod_", "eidos_mod_", "bw_mod_", "__aeabi_"))}
        # A mod may have names like the game's or ours, so there these have others.
        run(*jobs[0], *(f"-D{n}=kenon_{n}" for n in sorted(wants)))
        with open(os.path.join(HERE, "..", "core", "src", "rom_mods.json"), "w", encoding="utf-8", newline="\n") as f:
            json.dump({"fails": sorted(fails + nothing), "objects": {os.path.basename(o)[5:-2]: open(o, "rb").read().hex() for o in shared}}, f, indent=1)
            f.write("\n")

        objects, jobs = [], []
        for path in sources:
            o = os.path.join(tmp, f"{len(objects):03}_{os.path.basename(path)[:-2]}.o")
            jobs.append(["cc", *TARGET, *FLAGS, "-I", ROM, "-I", small, "-I", HOST, "-I", os.path.join(eidos, "sdk"), "-c", path, "-o", o])
            objects.append(o)
        for part, files in EIDOS.items():
            for name, functions in files.items():
                o, source = os.path.join(tmp, f"{len(objects):03}_{name}.o"), os.path.join(eidos, "stubs", "ov", name + ".c")
                if os.path.exists(os.path.join(small, name + ".c")):
                    source = os.path.join(small, name + ".c")
                jobs.append(["cc", *TARGET, *[f for f in FLAGS if not f.startswith("-W")], "-w", "-I", HOST, "-I", os.path.join(eidos, "sdk"),
                             *[f"-D{f}={OURS.get(part, 'new_')}{f}" for f in patched(source)], "-c", source, "-o", o])
                assert set(functions) <= set(patched(source)), name
                objects.append(o)
        with ThreadPoolExecutor(4) as pool:
            for _ in pool.map(lambda job: run(*job), jobs):
                pass
        ours = {n for o in objects for n in defined(o)} | {"g_pm_language"}
        keep = sorted(wants & ours) # the code that stays has these for a mod's
        needed = {n for o in objects for n in undefined(o)} | wants
        first = gs.images(os.path.join(roms, "black.nds"))
        for cart, code in carts.items():
            table = english if cart == "black" else (gs.linked if cart.endswith("_ja") else gs.moved)(root, english, cart)
            images = gs.images(os.path.join(roms, cart + ".nds"))
            table = {**table, "ov095": same_code(first["ov095"], images["ov095"], english["ov095"])}
            asm, seen = [".syntax unified"], {}
            for region in ["arm9", "itcm"] + sorted(uses | {r for r, *_ in [*replaces, *wraps, *calls] if r.startswith("ov")}):
                for name, (at, kind, *_) in table.get(region, {}).items():
                    if name in seen:
                        if name in needed and seen[name] != at:
                            sys.exit(f"{cart}: {name} is two things")
                        continue
                    seen[name] = at
                    asm.append(f".globl {name}")
                    if kind in ("thumb", "arm"):
                        asm.append(f".type {name}, %function")
                    asm.append(f".set {name}, 0x{at | (kind == 'thumb'):08x}")
            for name, own in DIVIDE.items():
                own, _, more = own.partition("+")
                at, kind = table["arm9"][own][:2]
                at += int(more or 0)
                assert kind == "arm", own
                asm.append(f".globl {name}\n.type {name}, %function\n.set {name}, 0x{at:08x}")
            asm.append(f".section .rodata.language, \"a\"\n.balign 4\n.globl g_pm_language\ng_pm_language: .word {LANGUAGE.get(cart[-2:], 2)}")
            s, g = os.path.join(tmp, "game.s"), os.path.join(tmp, "game.o")
            with open(s, "w") as f:
                f.write("\n".join(asm) + "\n")
            run("cc", *TARGET, "-c", s, "-o", g)
            # What the game's code comes in by: the region, ours, and the part.
            roots = [(r, OURS.get(p, "new_") + n, p) for r, n, p in replaces] + [(r, "around_" + n, p) for r, n, p in wraps] + [(c[0], c[4], c[5]) for c in calls] + [(b[0], b[3], b[4]) for b in boths]
            base, bases, order = TOP - 0x10000, dict.fromkeys(WINDOWS, TOP - 0x20000), dict.fromkeys(WINDOWS, ([], [], []))
            ld, e, m = (os.path.join(tmp, n) for n in ("l.ld", "out.elf", "out.map"))

            def link(names):
                """The sections of the objects that these names need."""
                with open(ld, "w") as f:
                    f.write(f"PHDRS {{ {' '.join(f'{w} PT_LOAD;' for w in WINDOWS)} rest PT_LOAD; }} SECTIONS {{ ")
                    for w, lists in order.items():
                        first, second, then = (" ".join(f"*{o}({s})" for o, s in part) for part in lists)
                        f.write(f".{w} 0x{bases[w]:08X} : {{ {first} . = ALIGN(32); kenon_{w}_effects = .; {second} . = ALIGN(32); kenon_{w}_more = .; {then} }} :{w}\n")
                    f.write(f". = 0x{base:08X}; .rodata : {{ KEEP(*(.rodata.kenon)) *(.rodata*) }} :rest .text : {{ *(.text*) }}"
                            " .data : { *(.data*) } .bss : { *(.bss* COMMON) } /DISCARD/ : { *(.ARM.*) *(.comment) *(.note*) } }")
                run("ld.lld", "-T", ld, "--gc-sections", "--no-undefined", "--no-check-sections", "-Map", m,
                    *[a for n in [*names, *keep] for a in ("-u", n)], "-u", "kenon", *objects, g, "-o", e)
                with open(m) as f:
                    return dict.fromkeys(re.findall(r"(\d{3}_\w+\.o):\((\.(?:text|rodata)[^)]*)\)", f.read()))

            # A window has what only its own overlays need. What only the part
            # "gimmicks" needs comes first, then what only "effects" needs, so that
            # a project without them can leave them out.
            always = link([n for r, n, _ in roots if not any(r in w for w in WINDOWS.values())])
            both = [link([n for r, n, _ in roots if r in w]) for w in WINDOWS.values()]
            stays = {**always, **{s: 0 for s in both[0] if s in both[1]}}
            stays |= {s: 0 for used in both for s in used if s[1][8:] in places}
            lists = {}
            for (w, regions), used in zip(WINDOWS.items(), both):
                most = link([n for r, n, p in roots if r in regions and p != "gimmicks"])
                base_ = link([n for r, n, p in roots if r in regions and p not in ("effects", "gimmicks")])
                here = [s for s in used if s not in stays]
                lists[w] = [s for s in here if s not in most], [s for s in here if s in most and s not in base_], [s for s in here if s in base_]
            order = lists
            for _ in range(3):
                link([n for _, n, _ in roots])
                images_, symbols = elf(e)
                (start, image), at = images_[""], base
                base = TOP - (len(image) + 31) // 32 * 32
                bases = {w: base - (len(images_[w][1]) + 31) // 32 * 32 for w in WINDOWS}
            assert symbols["kenon"] == start == base == at, (hex(symbols["kenon"]), hex(start), hex(base))
            assert all(images_[w][0] == bases[w] for w in WINDOWS) and all(symbols[n] >= base for n in places)
            hooks, swaps = [], []
            for region, name, part in replaces:
                if cart.endswith("_ja") and region in NOT_JAPANESE:
                    continue
                at, kind, size = table[region][name][:3]
                size = size or english[region][name][2]
                assert kind == "thumb", (cart, name, kind)
                if size >= 12 + (at & 2):
                    hooks.append([part, region, f"0x{at & ~1:08X}", f"0x{symbols[OURS.get(part, 'new_') + name]:08X}"])
                    continue
                # No room for a jump: its overlay's calls of it, and pointers to it, change instead.
                found = [[part, region, f"0x{a:08X}", old.hex(), new.hex()] for a, old, new in
                         users(images[region], at & ~1, symbols[OURS.get(part, "new_") + name])]
                assert found, (cart, name)
                swaps += found
            for region, name, callee, n, mine, part in calls:
                if cart.endswith("_ja") and region in NOT_JAPANESE:
                    continue
                at, kind, size = table[region][name][:3]
                goal = next(t[callee][0] for t in table.values() if callee in t)
                at, old = call_at(images[region], at & ~1, size or english[region][name][2], goal, int(n), kind)
                offset = (symbols[mine] & ~1) - (at + (4 if kind == "thumb" else 8))
                assert symbols[mine] & 1 and -(1 << 22) <= offset < 1 << 22, (cart, name, hex(offset))
                if kind == "thumb":
                    new = bl(at, symbols[mine])
                else:  # blx, to Thumb
                    new = struct.pack("<I", 0xFA000000 | (offset >> 1 & 1) << 24 | offset >> 2 & 0xFFFFFF)
                swaps.append([part, region, f"0x{at:08X}", old.hex(), new.hex()])
            bare = []
            for region, name, part in wraps:
                if cart.endswith("_ja") and region in NOT_JAPANESE:
                    continue
                at, kind = next(t[name][:2] for t in table.values() if name in t)
                taken = {(r, at) for _, r, at, *_ in swaps} if region == "all" else set()
                found = [[part, r, f"0x{a:08X}", old.hex(), new.hex()] for r in (images if region == "all" else [region])
                         for a, old, new in users(images[r], at & ~1, symbols["around_" + name], kind == "arm")]
                found = [f for f in found if (f[1], f[2]) not in taken]
                if not found:
                    bare.append(name)
                swaps += found
            if bare:
                sys.exit(f"{cart}: nothing calls {', '.join(bare)}")
            for region, a, b, mine, part in boths:
                (base_a, data), at = images[region][:2], table[region][a][0] & ~1
                old = bytes(data[at - base_a:at - base_a + 16])
                assert at % 4 == 0 and table[region][b][0] & ~1 == at + 12, (cart, a, old.hex())
                # movs r1, #0; ldr r2, [mine]; bx r2; nop; mine; movs r1, #1; b (the second)
                new = struct.pack("<4HI2H", 0x2100, 0x4A01, 0x4710, 0x46C0, symbols[mine], 0x2101, 0xE7F8)
                swaps += [[part, region, f"0x{at + i:08X}", old[i:i + 4].hex(), new[i:i + 4].hex()] for i in range(0, 16, 4)]
            assert len({tuple(s[1:3]) for s in swaps}) == len(swaps), (cart, "one call goes to two of ours")
            to_mods = {}
            for name in sorted(wants):
                if name in ours:
                    assert symbols[name] >= base, (name, "a mod's code cannot reach it")
                    to_mods[name] = [f"0x{symbols[name]:08X}", bool(symbols[name] & 1)]
                else:
                    found = {(at & ~1 | (kind == "thumb"), kind != "data") for at, kind, *_ in (t[name] for t in table.values() if name in t)}
                    assert len(found) == 1, (cart, name, found)
                    (at, code_), = found
                    to_mods[name] = [f"0x{at:08X}", code_]
            fast, used = images["itcm"][:2]
            out[code] = {"mods": to_mods, "fast": f"0x{fast + len(used):08X}", "base": f"0x{base:08X}", "code": image.hex(), "hooks": hooks, "calls": swaps,
                         "windows": {w: {"base": f"0x{at:08X}", "effects": symbols[f"kenon_{w}_effects"] - at, "more": symbols[f"kenon_{w}_more"] - at, "code": code_.hex()}
                                     for w, (at, code_) in images_.items() if w},
                         "places": {n: f"0x{symbols[n]:08X}" for n in places}}
            print(cart, len(image), "bytes", *[f"{w} {len(images_[w][1])} (without gimmicks {len(images_[w][1]) - symbols[f'kenon_{w}_effects'] + bases[w]}, without effects {len(images_[w][1]) - symbols[f'kenon_{w}_more'] + bases[w]})" for w in WINDOWS],
                  len(hooks), "jumps", len(swaps), "calls")
    with open(to, "w", encoding="utf-8", newline="\n") as f:
        f.write("{\n" + ",\n".join(f' "{c}": {json.dumps(v)}' for c, v in out.items()) + "\n}\n")


main()
