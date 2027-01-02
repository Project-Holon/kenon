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
  | { id: string; label: string; kind: "terrains" }
  | { id: string; label: string; kind: "models" }
  | { id: string; label: string; kind: "mod"; view: "settings" | "hooks" | "rules" | "tables" | "code" | "translations" | "conflicts" }
  | { id: string; label: string; kind: "textures"; archive: number };

/// Opened from the top bar, beside the mod's changes.
export const HISTORY: Category = { id: "history", label: "History", kind: "history" };

/// The game screens whose pictures the Interface entry shows, one archive
/// each.
export const INTERFACE_SCREENS: { id: string; label: string; archive: number }[] = [
  { id: "ui-common", label: "Menu sprites", archive: 83 },
  { id: "ui-frames", label: "Windows and frames", archive: 5 },
  { id: "battle-bag", label: "Battle bag", archive: 99 },
  { id: "battle-party", label: "Battle party list", archive: 100 },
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

/// A subject: its pages with their tab names.
export interface Row {
  label: string;
  find: string;
  tabs: [name: string, page: Category][];
}
export interface Group {
  label: string;
  rows: Row[];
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
]);
const FIRST_ONLY_SCREENS = new Set(["ui-cgear", "battle-party"]);

export const groupsOf = (pair: Pair): Group[] =>
  pair === "bw"
    ? GROUPS
    : GROUPS.map((g) => ({ ...g, rows: g.rows.map((r) => ({ ...r, tabs: r.tabs.filter(([, c]) => !FIRST_ONLY.has(c.id)) })).filter((r) => r.tabs.length) }));
export const pagesOf = (pair: Pair): Category[] => groupsOf(pair).flatMap((g) => g.rows.flatMap((r) => r.tabs.map(([, c]) => c)));
export const screensOf = (pair: Pair) => (pair === "bw" ? INTERFACE_SCREENS : INTERFACE_SCREENS.filter((s) => !FIRST_ONLY_SCREENS.has(s.id)));

/// The pages, by subject: a row of the sidebar is one subject, its pages are
/// tabs. `find` holds other words a modder may look for.
///
/// One order, here and in every other list of kenon: Pokémon, moves,
/// abilities, types; items; where Pokémon and trainers are met; the world;
/// screens, text and sound; the mod itself. The tabs of a row: its data, its
/// pictures from large to small, its sound.
export const GROUPS: Group[] = [
  {
    label: "Pokémon",
    rows: [
      {
        label: "Pokémon",
        find: "stats moves learnset evolution egg experience shiny sprite icon follower footprint cry form pokedex",
        tabs: [
          ["Data", { id: "species", label: "Stats and moves", kind: "table", tables: ["species", "learnsets", "eggMoves", "evolutions", "expCurves"] }],
          ["Battle sprites", { id: "battle-sprites", label: "Battle sprites", kind: "graphics", archive: 4 }],
          ["Walking sprites", { id: "walking-sprites", label: "Walking sprites", kind: "followers" }],
          ["Icons", { id: "pokemon-icons", label: "Icons", kind: "graphics", archive: 7 }],
          ["Footprints", { id: "dex-icons", label: "Footprints", kind: "graphics", archive: 167 }],
          ["Cries", { id: "cries", label: "Pokémon cries", kind: "cries" }],
        ],
      },
      {
        label: "Moves",
        find: "attack power animation camera particles effect timeline",
        tabs: [
          ["Data", { id: "moves", label: "Moves", kind: "table", tables: ["moves"] }],
          ["Animations", { id: "animations", label: "Move animations", kind: "animations" }],
          ["Particles", { id: "particles", label: "Move particles", kind: "particles" }],
        ],
      },
      { label: "Abilities", find: "hidden ability effect", tabs: [["Abilities", { id: "abilities", label: "Abilities", kind: "abilities" }]] },
      { label: "Types", find: "type chart weakness resistance fairy", tabs: [["Types", { id: "types", label: "Types", kind: "types" }]] },
      { label: "Battle terrains", find: "field electric grassy misty psychic weather", tabs: [["Battle terrains", { id: "terrains", label: "Battle terrains", kind: "terrains" }]] },
      { label: "Battle gimmicks", find: "mega evolution z-move dynamax gigantamax tera", tabs: [["Battle gimmicks", { id: "gimmicks", label: "Battle gimmicks", kind: "gimmicks" }]] },
    ],
  },
  {
    label: "Items",
    rows: [
      {
        label: "Items",
        find: "ball berry held medicine price icon",
        tabs: [
          ["Data", { id: "items", label: "Items", kind: "table", tables: ["items"] }],
          ["Icons", { id: "item-icons", label: "Item icons", kind: "graphics", archive: 25 }],
        ],
      },
      { label: "TMs and HMs", find: "machine tutor", tabs: [["TMs and HMs", { id: "machines", label: "TMs and HMs", kind: "machines" }]] },
      { label: "Shops", find: "mart buy price", tabs: [["Shops", { id: "shops", label: "Shops", kind: "shops" }]] },
      { label: "Pickup and hidden finds", find: "pickup hidden grotto dust cloud shaking grass bridge shadow", tabs: [["Pickup and hidden finds", { id: "finds", label: "Pickup and hidden finds", kind: "finds" }]] },
    ],
  },
  {
    label: "Encounters and trainers",
    rows: [
      { label: "Starters", find: "first pokemon", tabs: [["Starters", { id: "starters", label: "Starters", kind: "starters" }]] },
      { label: "Wild encounters", find: "grass surf fishing route level", tabs: [["Wild encounters", { id: "encounters", label: "Wild encounters", kind: "table", tables: ["encounters"] }]] },
      { label: "Trades", find: "in-game trade", tabs: [["Trades", { id: "trades", label: "In-game trades", kind: "table", tables: ["trades"] }]] },
      {
        label: "Trainers",
        find: "party gym leader rival battle sprite ai",
        tabs: [
          ["Data", { id: "trainers", label: "Trainers", kind: "table", tables: ["trainers", "trainerParties"] }],
          ["Front sprites", { id: "trainer-sprites", label: "Trainer front sprites", kind: "graphics", archive: 72 }],
          ["Back sprites", { id: "trainer-sprites-back", label: "Trainer back sprites", kind: "graphics", archive: 73 }],
        ],
      },
    ],
  },
  {
    label: "World",
    rows: [
      { label: "Map", find: "overworld zone door warp npc person building tile terrain item ball", tabs: [["Map", { id: "world-map", label: "Overworld map", kind: "worldmap" }]] },
      { label: "Characters", find: "npc overworld sprite player person", tabs: [["Characters", { id: "overworld-objects", label: "Characters", kind: "characters" }]] },
      { label: "Scripts", find: "event cutscene npc say gift", tabs: [["Scripts", { id: "scripts", label: "Scripts", kind: "scripts" }]] },
      { label: "Flags", find: "event saved daily reset", tabs: [["Flags", { id: "flags", label: "Flags", kind: "flags" }]] },
      {
        // The overworld is 3D: these are the textures of its models
        // (docs/game-data-map.md, core/src/archives.json).
        label: "Map textures",
        find: "tileset tile ground building exterior interior water animated field effect",
        tabs: [
          ["Maps", { id: "map-textures", label: "Map textures", kind: "textures", archive: 14 }],
          ["Animated", { id: "map-textures-animated", label: "Animated map textures", kind: "textures", archive: 70 }],
          ["Exteriors", { id: "building-out", label: "Building exteriors", kind: "textures", archive: 176 }],
          ["Interiors", { id: "building-in", label: "Building interiors", kind: "textures", archive: 177 }],
          ["Field effects", { id: "field-effects", label: "Field effects", kind: "textures", archive: 75 }],
        ],
      },
      { label: "3D models", find: "building object mesh", tabs: [["3D models", { id: "models", label: "3D models", kind: "models" }]] },
    ],
  },
  {
    label: "Screens, text and sound",
    rows: [
      {
        label: "Battle scenes",
        find: "background platform arena effect",
        tabs: [
          ["Backgrounds", { id: "battle-scenes", label: "Backgrounds", kind: "textures", archive: 11 }],
          ["Effects", { id: "battle-effects", label: "Effects", kind: "graphics", archive: 95 }],
        ],
      },
      { label: "Menus and screens", find: "interface window frame title summary bag pokedex c-gear box", tabs: [["Menus and screens", { id: "interface", label: "Menus and screens", kind: "interface" }]] },
      {
        label: "Text",
        find: "dialogue story name description message menu translation language",
        tabs: [
          ["Story and dialogue", { id: "text-story", label: "Story and dialogue", kind: "text", archive: 3 }],
          ["Names and menus", { id: "text-system", label: "Names and menu text", kind: "text", archive: 2 }],
          ["Translations", { id: "mod-translations", label: "Translations", kind: "mod", view: "translations" }],
        ],
      },
      {
        label: "Music and sounds",
        find: "song audio bgm jingle sound effect",
        tabs: [
          ["Music", { id: "music", label: "Music", kind: "sound", group: "music" }],
          ["Sound effects", { id: "effects", label: "Sound effects", kind: "sound", group: "effect" }],
          ["Jingles", { id: "jingles", label: "Jingles", kind: "sound", group: "jingle" }],
        ],
      },
    ],
  },
  {
    label: "Mod",
    rows: [
      {
        label: "Settings",
        find: "name author version option conflict compatible",
        tabs: [
          ["Settings", { id: "mod-settings", label: "Settings", kind: "mod", view: "settings" }],
          ["Conflicts", { id: "mod-conflicts", label: "Conflicts", kind: "mod", view: "conflicts" }],
        ],
      },
      { label: "Templates", find: "generation 6 7 8 9 mega form later games", tabs: [["Templates", { id: "templates", label: "Templates", kind: "templates" }]] },
      {
        label: "Rules",
        find: "nuzlocke level cap when if then table number",
        tabs: [
          ["Rules", { id: "mod-rules", label: "Rules", kind: "mod", view: "rules" }],
          ["Tables", { id: "mod-tables", label: "Tables", kind: "mod", view: "tables" }],
        ],
      },
      {
        label: "Code",
        find: "c wasm hook function",
        tabs: [
          ["Code", { id: "mod-code", label: "Code", kind: "mod", view: "code" }],
          ["Hooks", { id: "mod-hooks", label: "Hooks", kind: "mod", view: "hooks" }],
        ],
      },
      {
        // Every archive of the game, for what the rows above do not cover.
        label: "All files",
        find: "rom narc archive graphics raw",
        tabs: [
          ["ROM files", { id: "files", label: "ROM files", kind: "files" }],
          ["All graphics", { id: "all-graphics", label: "All graphics", kind: "graphics", archive: null }],
        ],
      },
    ],
  },
];

/// The groups of a list of changes (core/src/changes.rs), in the same order.
const CHANGES = [
  "Stats", "Pokemon", "Evolutions", "Level-up learnsets", "Egg moves", "Experience curves", "Pokedex", "Moves",
  "Items",
  "Wild encounters", "In-game trades", "Trainers", "Trainer parties", "Battle facility Pokemon",
  "Maps", "Map events", "Map headers", "Map area data", "World", "Scripts",
  "Battle", "Menus", "Text", "Sound", "Minigames and features",
];
/// Where a group of changes stands; one that is not listed comes last.
export const changeOrder = (name: string) => (CHANGES.indexOf(name) + CHANGES.length + 1) % (CHANGES.length + 1);

/// The rows a search finds: by their name, their tabs and other words.
export const rowsFor = (groups: Group[], query: string) => {
  const words = plain(query).split(" ").filter(Boolean);
  return groups.flatMap((g) => g.rows).filter((r) => {
    const text = plain([r.label, r.find, ...r.tabs.map(([name, c]) => `${name} ${c.label}`)].join(" "));
    return words.every((w) => text.includes(w));
  });
};
const plain = (s: string) => s.normalize("NFD").replace(/[\u0300-\u036f]/g, "").toLowerCase().trim();

export const ALL: Category[] = GROUPS.flatMap((g) => g.rows.flatMap((r) => r.tabs.map(([, c]) => c)));
