import { invoke } from "@tauri-apps/api/core";
import { once } from "morphe/cache.svelte";

/// A member of a 3D texture archive and the maps that show it
/// (core/src/texsets.rs).
export interface TextureSet {
  index: number;
  /// What it is, when its places do not tell ("Backdrop").
  what: string;
  maps: { zone: number; name: string; place: string }[];
  season: number | null;
  /// The first of the sets that are this one in other seasons.
  family: number;
  textures: number;
  /// Block and number of a texture few other sets have.
  sample: [number, number] | null;
}

export interface Texture {
  block: number;
  index: number;
  name: string;
  width: number;
  height: number;
  format: string;
}

export const SEASONS = ["Spring", "Summer", "Autumn", "Winter"];

/// "entries/" is asked for again after an edit.
export const textureSets = (arc: number) =>
  once(`entries/texture-sets/${arc}`, () => invoke<TextureSet[]>("texture_sets", { archive: arc }));

const unique = (list: string[]) => [...new Set(list)];

/// The places of a set: its one map by name, else each place once.
export function placesOf(set: TextureSet): string[] {
  return set.maps.length === 1 ? [set.maps[0].name] : unique(set.maps.map((m) => m.place));
}

/// "Accumula Town, Route 2 and 3 more".
export function short(list: string[], most = 3): string {
  return list.length <= most ? list.join(", ") : `${list.slice(0, most - 1).join(", ")} and ${list.length - most + 1} more`;
}

/// What a set is called, without its season.
export function setTitle(set: TextureSet | undefined): string {
  if (!set) return "";
  const places = short(placesOf(set));
  return [set.what, places].filter(Boolean).join(": ") || "Not used by a map";
}

/// The same with its season.
export function setLabel(set: TextureSet | undefined): string {
  return set?.season != null ? `${setTitle(set)}, ${SEASONS[set.season].toLowerCase()}` : setTitle(set);
}
