"""Adds where the code tables sit in the Black 2 and White 2 cartridges to
core/src/addresses.json, from epigonoi's symbols (the English Black 2) and its
maps to the other cartridges.

    python tools/code-addresses2.py <epigonoi checkout>

A table that sits in an overlay is written "<overlay>:<address>": the overlays
have other numbers than in Black and White.
"""

import csv
import json
import os
import sys

NAMES = {
    "type_palette": "_PokeTypePltOffset",
    "move_kind_palette": "_WazaKindPltOffset",
    "text_speed": "sMsgSpeedWaitTable",
    "item_icons": "item_gfx_member",
    "icon_palette": "_IconPaletteTable",
    "cursor_tile": "BMP_CURSOR_TileData",
    "packed_chars": "gPackedCharTable",
    "timezone_light": "_TimeZoneLightTable",
    "machine_moves": "sMachineMoves",
    "ball_items": "sItemBallIdTable",
    "type_chart": "gBtlCalcTypeAffinityTable",
    "trainer_kinds": "gTpokeDataTrainerKindTable",
    "zone_kinds": "_ZoneSpecialKindTable",
    "move_handlers": "gWazaHandlerRegistry",
    "ability_handlers": "gAbilityHandlerRegistry",
    "item_handlers": "gItemHandlerRegistry",
    "pickup_common": "sPickupCommonItems",
    "pickup_rare": "sPickupRareItems",
}
LANGUAGES = {"O": "", "D": "_de", "F": "_fr", "I": "_it", "S": "_es"}


def rows(path):
    with open(path, encoding="utf-8", newline="") as f:
        return list(csv.DictReader(f, delimiter="\t"))


def moved(spans, region, address):
    """The address in the cartridge `spans` is for, or None when it is in no span."""
    for s in spans:
        start, end = int(s["english_start"], 16), int(s["english_end"], 16)
        if s["region"] == region and start <= address < end:
            return address - start + int(s["target_start"], 16)
    return None


def main():
    layout = os.path.join(sys.argv[1], "layout")
    symbols = {r["name"]: r for r in rows(os.path.join(layout, "black2", "symbols.tsv")) if r["kind"] != "function"}
    path = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "core", "src", "addresses.json")
    with open(path, encoding="utf-8") as f:
        out = json.load(f)
    for game, letter in (("black2", "E"), ("white2", "D")):
        for language, ending in LANGUAGES.items():
            name = game + ending
            spans = [] if name == "black2" else rows(os.path.join(layout, "langmap", name + ".tsv"))
            found = {}
            for table, symbol in NAMES.items():
                s = symbols[symbol]
                address, module = int(s["address"], 16), s["module"]
                region = "arm9_main" if module == "main" else module
                if spans:
                    address = moved(spans, region, address)
                if address is None:
                    print(f"{name}: {table} is in no span, left out")
                    continue
                overlay = "" if module == "main" else f"{int(module[2:])}:"
                found[table] = f"{overlay}0x{address:08X}"
            out[f"IR{letter}{language}"] = found
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        json.dump(out, f, indent=1)
        f.write("\n")


main()
