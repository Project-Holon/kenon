// Typed wrappers for the commands in app/src/lib.rs.
import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { once } from "morphe/cache.svelte";
import type { GameKind, Pair } from "./games";

export interface Identity {
  title: string;
  gameCode: string;
  game: "black" | "white" | "other";
  language: "english" | "french" | "german" | "italian" | "spanish" | "japanese" | "other";
  size: number;
}

export type GameCheck =
  | { state: "rom"; identity: Identity; supported: boolean }
  | { state: "folder"; hasArm9: boolean }
  | { state: "problem"; message: string };

export interface Change {
  path: string;
  bytes: number;
}

export interface ProjectInfo {
  name: string;
  root: string;
  changes: Change[];
}

export interface Status {
  rom: string | null;
  check: GameCheck | null;
  suggestion: string | null;
  project: ProjectInfo | null;
  recent: string[];
  romVerified: boolean | null;
  /// The pair of games at hand, whose ROM `rom` and `check` are.
  pair: Pair;
  /// The text banks with another number than in Black and White.
  texts: Record<number, number>;
  /// The pairs the open mod is for.
  pairs: Pair[];
}

export interface RecentProject {
  root: string;
  name: string;
  description: string;
  /** The game code the mod is made for; empty when it does not say. */
  game: string;
  changes: number;
  /** Seconds since 1970; 0 when not known. */
  opened: number;
  missing: boolean;
}

export interface NewProject {
  name: string;
  description: string;
  author: string;
  version: string;
  /// The games it is for.
  games: GameKind[];
  /// The template whose entries are picked next, if any.
  template?: string;
}

export interface ArchiveInfo {
  id: number;
  path: string;
  members: number;
  kinds: Record<string, number>;
}

export interface MemberInfo {
  index: number;
  kind: string;
  size: number;
  compressed: boolean;
  changed: boolean;
}

export interface SoundInfo {
  index: number;
  name: string;
  group: "music" | "effect" | "cry" | "jingle" | "other";
}

export interface SheetData {
  bpp: 4 | 8;
  /// One 64-entry array of colour indices per tile.
  tiles: number[][];
  /// The palette as 0xRRGGBB.
  colors: number[];
  /// The picture: width * height entries of tile * 64 + pixel, or -1.
  width: number;
  height: number;
  map: number[];
  /// The palette bank of each pixel.
  banks: number[];
  tilesWide: number | null;
  /// A Pokemon icon's frames (x, y, width, height), all of one size.
  frames: [number, number, number, number][];
}

export type Layout =
  | { kind: "grid"; cols: number | null }
  | { kind: "cells"; cer: Ref }
  | { kind: "screen"; scr: Ref }
  | { kind: "rig"; cer: Ref; anr: Ref; mcr: Ref; mna?: Ref | null; frame: number };

/// A member reference: [archive id, member index].
export type Ref = [number, number];

export const appStatus = () => invoke<Status>("app_status");
export const setRom = (path: string | null) => invoke<Status>("set_rom", { path });
export const newProject = (root: string, p: NewProject) =>
  invoke<Status>("new_project", {
    root,
    name: p.name,
    description: p.description,
    author: p.author,
    version: p.version,
    games: p.games,
  });
export const recentProjects = () => invoke<RecentProject[]>("recent_projects");
export const forgetRecent = (root: string) => invoke<void>("forget_recent", { root });
/// Goes to the other pair of games.
export const setPair = (pair: Pair) => invoke<Status>("set_pair", { pair });
export const openProject = (root: string) => invoke<Status>("open_project", { root });
export const closeProject = () => invoke<Status>("close_project");
export const exportBw = (path: string) => invoke<void>("export_bw", { path });
/// A part of the project a ROM export leaves out, or puts in unchecked.
export interface RomNote {
  fate: "left" | "unchecked";
  title: string;
  detail: string;
  paths: string[];
}
export interface RomReport {
  replaced: number;
  added: number;
  lines: number;
  wholeFiles: number;
  tables: number;
  changedFiles: number;
  movedFiles: number;
  size: number;
  notes: RomNote[];
}
export const checkRom = () => invoke<RomReport>("check_rom");
export const exportRom = (path: string) => invoke<RomReport>("export_rom", { path });
/// A setting for the exported ROM's Options screen. `start` is null when it is left out.
export interface RomOption {
  key: string;
  name: string;
  note: string;
  choices: string[];
  start: number | null;
}
export const romOptions = () => invoke<RomOption[]>("rom_options");
export const setRomOption = (key: string, start: number | null) =>
  invoke<RomOption[]>("set_rom_option", { key, start });
export const importBw = (bwPath: string, intoDir: string) => invoke<string>("import_bw", { bwPath, intoDir });
/// What a patch import wrote and what a mod cannot carry.
export interface PatchImport {
  root: string;
  name: string;
  icon: boolean;
  gameCode: string;
  members: number;
  archives: number;
  /// Lists in the game's code written as the mod's tables.
  tables: string[];
  files: string[];
  code: CodeChange[];
  leftOut: string[];
  fillerWindows: number;
}
/// The code a patch changes in one part (ARM9, an overlay, ARM7).
export interface CodeChange {
  part: string;
  /// It likely changes nothing a player misses.
  minor: boolean;
  /// Code the hack's author wrote: where it is and what calls it.
  added: string[];
  /// What the changed functions and tables are about, and their names in the decompilation.
  areas: [string, string[]][];
  summary: string;
  views: CodeView[];
}
/// The game's instructions and the patch's around one group of changes.
export interface CodeView {
  start: number;
  end: number;
  functions: { name: string; file: string; address: number; thumb: boolean }[];
  game: CodeLine[];
  patch: CodeLine[];
  note: string | null;
}
export interface CodeLine {
  address: number;
  bytes: string;
  text: string;
  note: string;
  changed: boolean;
}
export const importPatch = (patchPath: string, intoDir: string, name: string) =>
  invoke<PatchImport>("import_patch", { patchPath, intoDir, name });
export const archives = () => once("archives", () => invoke<ArchiveInfo[]>("archives"));
export const members = (arc: number) => once(`members/${arc}`, () => invoke<MemberInfo[]>("members", { arc }));
export const changedMembers = (arc: number) => invoke<number[]>("changed_members", { arc });
export const sounds = () => once("sounds", () => invoke<SoundInfo[]>("sounds"));
export interface AudioSummary {
  seconds: number;
  rate: number;
  format: string;
  bytes: number;
  source: string;
  note: string | null;
}
export interface AudioChanges {
  cries: number[];
  sounds: number[];
}
export const importCry = (species: number, path: string) => invoke<AudioSummary>("import_cry", { species, path });
export const importSound = (id: number, path: string) => invoke<AudioSummary>("import_sound", { id, path });
export const revertCry = (species: number) => invoke<void>("revert_cry", { species });
export const revertSound = (id: number) => invoke<void>("revert_sound", { id });
export const audioChanges = () => invoke<AudioChanges>("audio_changes");
export interface NewSound {
  id: number;
  name: string;
  seconds: number;
  rate: number;
  bytes: number;
  note: string | null;
}
export const addSound = (name: string, path: string, music: boolean) => invoke<NewSound>("add_sound", { name, path, music });
export const textBank = (arc: number, bank: number) => invoke<string[]>("text_bank", { arc, bank });
export const saveTextBank = (arc: number, bank: number, strings: string[]) =>
  invoke<void>("save_text_bank", { arc, bank, strings });
export const sheetData = (chr: Ref, pal: Ref, layout: Layout) => invoke<SheetData>("sheet_data", { chr, pal, layout });
export interface ScreenInfo {
  scr: number;
  chr: number;
  pal: number;
  width: number;
  height: number;
}
export const screens = (arc: number) => once(`screens/${arc}`, () => invoke<ScreenInfo[]>("screens", { arc }));
export const cellBank = (chr: Ref) => invoke<number | null>("cell_bank", { chr });
export const animBank = (arc: number, cer: number) => invoke<number | null>("anim_bank", { arc, cer });
export const saveSheet = (chr: Ref, tiles: number[][]) => invoke<void>("save_sheet", { chr, tiles });
export const savePalette = (pal: Ref, colors: number[]) => invoke<void>("save_palette", { pal, colors });
export const revert = (m: Ref) => invoke<void>("revert", { m });

export type ImportMode = "keep" | "replace";
export interface ImportSummary {
  pixels: number;
  colorsUsed: number;
  colorsMerged: number;
  scaled: boolean;
  paletteChanged: boolean;
  width: number;
  height: number;
}
/// Lays a PNG file over a picture; `bank` is added to each pixel's palette bank.
export const importPicture = (chr: Ref, pal: Ref, layout: Layout, path: string, mode: ImportMode, bank: number) =>
  invoke<ImportSummary>("import_picture", { chr, pal, layout, path, mode, bank });
export const readPng = (path: string) => invoke<ArrayBuffer>("read_png", { path });

/// A model of a member that a mesh file can take the place of.
export interface MeshTarget {
  index: number;
  /// Where its file starts in the member.
  at: number;
  id: number | null;
  name: string;
  polygons: number;
  triangles: number;
  /// East-west, height, north-south, in tiles.
  size: [number, number, number];
  blocked: string | null;
  /// It moves by itself, and an import in its place does not.
  moves: boolean;
  /// The model the game puts beside it, such as a door.
  beside: string | null;
  /// The mod added it, so it can be removed.
  added: boolean;
  /// The places of this set that have it on their map.
  placed: string[];
  /// Places with another set that show a map part it stands on.
  missing: string[];
}
export interface MeshOptions {
  /// Tiles per unit of the file.
  scale: number;
  maxTexture: number;
  colors: number;
  /// Every face shows from behind too.
  bothSides: boolean;
  /// Materials keep the settings of those of the same name in the game's model.
  keep: boolean;
}
export interface MeshPreview {
  size: [number, number, number];
  triangles: number;
  materials: number;
  textures: { name: string; width: number; height: number; fromWidth: number; fromHeight: number; colors: number; fromColors: number }[];
  textureBytes: number;
  notes: string[];
  problems: string[];
  /// The game's model whose materials it can keep the settings of.
  like: string | null;
}
export const meshTargets = (arc: number, member: number) =>
  invoke<{ models: MeshTarget[]; canAdd: boolean; places: string[] }>("mesh_targets", { arc, member });
export const meshPreview = (arc: number, member: number, replace: number | null, path: string, options: MeshOptions) =>
  invoke<MeshPreview>("mesh_preview", { arc, member, replace, path, options });
/// Writes the model at `at` to a .glb file and gives what the file leaves out.
export const meshExport = (arc: number, member: number, at: number, path: string) =>
  invoke<string[]>("mesh_export", { arc, member, at, path });
/// `replace` is the model's place in the member, null adds one.
export const meshImport = (arc: number, member: number, replace: number | null, path: string, options: MeshOptions) =>
  invoke<MeshPreview & { id: number | null; index: number }>("mesh_import", { arc, member, replace, path, options });
/// Removes a model an import added.
export const meshRemove = (arc: number, member: number, index: number) => invoke<void>("mesh_remove", { arc, member, index });

export interface NamedSheet {
  label: string;
  chr: number;
  pal: number;
  /// Other palettes, by name (shiny).
  palettes: [string, number][];
  paletteOffset: number;
  /// The cell bank that draws it, or null for a plain picture.
  cells: number | null;
  /// The animation bank that plays it, if any.
  anims: number | null;
  /// The battle rig of its large picture: sheet, cells, animation, multi-cell.
  rig: [number, number, number, number] | null;
}

/// Named pictures for archives whose layout is known; names from the ROM.
export const namedSheets = (arc: number) =>
  once(`named/${arc}`, () => invoke<NamedSheet[] | null>("named_sheets", { arc }));

export function isReady(status: Status | null): boolean {
  return status?.check?.state === "rom" || status?.check?.state === "folder";
}

// Maps, models and 3D textures are drawn from each other's files, so an edit
// in one view changes the pictures of another. Their URLs carry the time of
// the last edit: the web view keeps a URL's picture for an hour, also over a
// restart.
let editStamp = Date.now();
/// Something was saved or reverted: those pictures are read again.
export const edited = () => (editStamp = Date.now());

/// The URL of an asset bridge path (see core/src/bridge.rs). `version`
/// busts the web view's cache after an edit.
export function asset(path: string, version = 0): string {
  if (/^(texture|textures|maprender|propmodel)\//.test(path)) path += `${path.includes("?") ? "&" : "?"}s=${editStamp}`;
  return convertFileSrc(version ? `${path}${path.includes("?") ? "&" : "?"}v=${version}` : path, "kenon");
}

/// Text in the game's main font with the text window palette.
export function gameText(text: string, colors = "1,2,0"): string {
  return asset(`text/23:0/23:5/0/${colors}/${text.replaceAll("?", "？")}`);
}
