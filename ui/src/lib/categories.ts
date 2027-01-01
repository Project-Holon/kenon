// The asset categories of the sidebar. Archive numbers and member roles come
// from docs/ui-assets-inventory.md and docs/game-data-map.md.

import type { Pair } from "./games";

export type Category =
  | { id: string; label: string; kind: "graphics"; archive: number | null; hint?: string }
  | { id: string; label: string; kind: "interface" }
  | { id: string; label: string; kind: "particles" }
  | { id: string; label: string; kind: "animations" }
  | { id: string; label: string; kind: "sound"; group: "music" | "effect" | "cry" | "jingle" | "other" }
  | { id: string; label: string; kind: "text"; archive: number }
  | { id: string; label: string; kind: "table"; tables: string[] }
  | { id: string; label: string; kind: "files" }
  | { id: string; label: string; kind: "cries" }
  | { id: string; label: string; kind: "characters" }
  | { id: string; label: string; kind: "followers" }
  | { id: string; label: string; kind: "worldmap" }
  | { id: string; label: string; kind: "scripts" }
  | { id: string; label: string; kind: "flags" }
  | { id: string; label: string; kind: "abilities" }
  | { id: string; label: string; kind: "types" }
  | { id: string; label: string; kind: "machines" }
  | { id: string; label: string; kind: "shops" }
  | { id: string; label: string; kind: "finds" }
  | { id: string; label: string; kind: "templates" }
  | { id: string; label: string; kind: "history" }
  | { id: string; label: string; kind: "starters" }
  | { id: string; label: string; kind: "gimmicks" }
  | { id: string; label: string; kind: "models" }
  | { id: string; label: string; kind: "mod"; view: "settings" | "hooks" | "rules" | "tables" | "code" | "translations" | "conflicts" }
  | { id: string; label: string; kind: "textures"; archive: number };

/// The game screens whose pictures the Interface entry shows, one archive
/// each.
export const INTERFACE_SCREENS: { id: string; label: string; archive: number }[] = [
  { id: "ui-common", label: "Menu sprites", archive: 83 },
  { id: "ui-frames", label: "Windows and frames", archive: 5 },
  { id: "ui-options", label: "Options", archive: 27 },
  { id: "ui-bag", label: "Bag screen", archive: 88 },
  { id: "ui-summary", label: "Summary", archive: 78 },
  { id: "ui-dex", label: "Pokedex", archive: 159 },
  { id: "ui-cgear", label: "C-Gear skins", archive: 30 },
  { id: "ui-fieldmenu", label: "Field menu", archive: 71 },
  { id: "ui-box", label: "PC box", archive: 116 },
  { id: "ui-title", label: "Title and credits", archive: 26 },
  { id: "ui-startmenu", label: "Start menu", archive: 35 },
  { id: "ui-party", label: "Party screen", archive: 76 },
  { id: "ui-trainercard", label: "Trainer card", archive: 40 },
  { id: "ui-shop", label: "Shop", archive: 54 },
  { id: "ui-nameentry", label: "Name entry", archive: 118 },
  { id: "ui-mail", label: "Mail", archive: 155 },
  { id: "ui-townmap", label: "Town map", archive: 85 },
  { id: "ui-weather", label: "Weather effects", archive: 56 },
];

export interface Group {
  label: string;
  items: Category[];
}

/// The pages kenon does not have for Black 2 and White 2 yet: what they edit
/// is in the game's code or laid out another way there.
const FIRST_ONLY = new Set([
  "templates",
  "shops",
  "starters",
  "scripts",
  "flags",
  "world-map",
  "models",
  "types",
  "gimmicks",
  "cries",
  "battle-party",
]);
const FIRST_ONLY_SCREENS = new Set(["ui-cgear"]);

export const groupsOf = (pair: Pair): Group[] =>
  pair === "bw" ? GROUPS : GROUPS.map((g) => ({ ...g, items: g.items.filter((c) => !FIRST_ONLY.has(c.id)) }));
export const screensOf = (pair: Pair) => (pair === "bw" ? INTERFACE_SCREENS : INTERFACE_SCREENS.filter((s) => !FIRST_ONLY_SCREENS.has(s.id)));

export const GROUPS: Group[] = [
  {
    label: "Pokemon",
    items: [
      { id: "species", label: "Stats and moves", kind: "table", tables: ["species", "learnsets", "eggMoves", "evolutions", "expCurves"] },
      { id: "battle-sprites", label: "Battle sprites", kind: "graphics", archive: 4 },
      { id: "pokemon-icons", label: "Icons", kind: "graphics", archive: 7 },
      { id: "walking-sprites", label: "Walking sprites", kind: "followers" },
      { id: "dex-icons", label: "Footprints", kind: "graphics", archive: 167 },
    ],
  },
  {
    label: "Moves and items",
    items: [
      { id: "moves", label: "Moves", kind: "table", tables: ["moves"] },
      { id: "items", label: "Items", kind: "table", tables: ["items"] },
      { id: "abilities", label: "Abilities", kind: "abilities" },
      { id: "types", label: "Types", kind: "types" },
      { id: "gimmicks", label: "Battle gimmicks", kind: "gimmicks" },
      { id: "machines", label: "TMs and HMs", kind: "machines" },
      { id: "item-icons", label: "Item icons", kind: "graphics", archive: 25 },
    ],
  },
  {
    label: "World",
    items: [
      { id: "world-map", label: "Overworld map", kind: "worldmap" },
      { id: "scripts", label: "Scripts", kind: "scripts" },
      { id: "flags", label: "Flags", kind: "flags" },
      { id: "trainers", label: "Trainers", kind: "table", tables: ["trainers", "trainerParties"] },
      { id: "trainer-sprites", label: "Trainer front sprites", kind: "graphics", archive: 72 },
      { id: "trainer-sprites-back", label: "Trainer back sprites", kind: "graphics", archive: 73 },
      { id: "encounters", label: "Wild encounters", kind: "table", tables: ["encounters"] },
      { id: "trades", label: "In-game trades", kind: "table", tables: ["trades"] },
      { id: "starters", label: "Starters", kind: "starters" },
      { id: "shops", label: "Shops", kind: "shops" },
      { id: "finds", label: "Pickup and hidden finds", kind: "finds" },
      { id: "models", label: "3D models", kind: "models" },
    ],
  },
  {
    label: "Battle",
    items: [
      { id: "animations", label: "Move animations", kind: "animations" },
      { id: "battle-scenes", label: "Backgrounds", kind: "textures", archive: 11 },
      { id: "battle-effects", label: "Effects", kind: "graphics", archive: 95 },
      { id: "particles", label: "Move particles", kind: "particles" },
      { id: "battle-bag", label: "Battle bag", kind: "graphics", archive: 99 },
      { id: "battle-party", label: "Battle party list", kind: "graphics", archive: 100 },
    ],
  },
  {
    // The overworld is 3D: these are the textures of its models
    // (docs/game-data-map.md, core/src/archives.json).
    label: "Overworld textures",
    items: [
      { id: "map-textures", label: "Map textures", kind: "textures", archive: 14 },
      { id: "map-textures-animated", label: "Animated map textures", kind: "textures", archive: 70 },
      { id: "building-out", label: "Building exteriors", kind: "textures", archive: 176 },
      { id: "building-in", label: "Building interiors", kind: "textures", archive: 177 },
      { id: "overworld-objects", label: "Characters", kind: "characters" },
      { id: "field-effects", label: "Field effects", kind: "textures", archive: 75 },
    ],
  },
  {
    label: "Interface",
    items: [
      { id: "interface", label: "Menus and screens", kind: "interface" },
    ],
  },
  {
    label: "Audio",
    items: [
      { id: "music", label: "Music", kind: "sound", group: "music" },
      { id: "cries", label: "Pokemon cries", kind: "cries" },
      { id: "effects", label: "Sound effects", kind: "sound", group: "effect" },
      { id: "jingles", label: "Jingles", kind: "sound", group: "jingle" },
    ],
  },
  {
    label: "Text",
    items: [
      { id: "text-system", label: "Names and menu text", kind: "text", archive: 2 },
      { id: "text-story", label: "Story and dialogue", kind: "text", archive: 3 },
    ],
  },
  {
    // The open mod's own settings and code, not game data.
    label: "Mod",
    items: [
      { id: "mod-settings", label: "Settings", kind: "mod", view: "settings" },
      { id: "templates", label: "Templates", kind: "templates" },
      { id: "history", label: "History", kind: "history" },
      { id: "mod-hooks", label: "Hooks", kind: "mod", view: "hooks" },
      { id: "mod-rules", label: "Rules", kind: "mod", view: "rules" },
      { id: "mod-tables", label: "Tables", kind: "mod", view: "tables" },
      { id: "mod-code", label: "Code", kind: "mod", view: "code" },
      { id: "mod-translations", label: "Translations", kind: "mod", view: "translations" },
      { id: "mod-conflicts", label: "Conflicts", kind: "mod", view: "conflicts" },
    ],
  },
  {
    // Every archive of the game, for what the lists above do not cover.
    label: "Other",
    items: [
      { id: "all-graphics", label: "All graphics", kind: "graphics", archive: null },
      { id: "files", label: "ROM files", kind: "files" },
    ],
  },
];

export const ALL: Category[] = GROUPS.flatMap((g) => g.items);
