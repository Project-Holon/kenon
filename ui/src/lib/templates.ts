// The Templates page's words for core/src/templates.rs: lists of ready-made
// entries, what a pick brings along, and what adding them met.
import { invoke } from "@tauri-apps/api/core";

export type Ref = number | string;
export type List = "types" | "items" | "abilities" | "moves" | "species";
export type Text = Record<string, string>;

export interface Entry {
  key: string;
  id: number;
  name: Text;
  text: Text;
  values: Record<string, number>;
  refs: Record<string, Ref>;
  todo: string | null;
}
export interface Species extends Entry {
  number: number;
  from: { species: Ref; easy?: string | null } | null;
}
export interface Form extends Entry {
  species: Ref;
  kind: "mega" | "gmax" | "region" | "form";
}
export interface Template {
  id: string;
  name: string;
  types: { key: string; name: Text }[];
  chart: { name: string } | null;
  items: Entry[];
  abilities: Entry[];
  moves: Entry[];
  species: Species[];
  forms: Form[];
  evolutions: { to: Ref; easy?: string | null }[];
  /// Walking sprites for the game's own Pokemon.
  walking: unknown[];
  /// Optional Gen 1-5 updates for the game's own Pokemon and moves.
  updates?: {
    speciesTypes: unknown[];
    moveTypes: unknown[];
    movesets: unknown[];
    evolutions: unknown[];
  };
}
export interface Listed {
  id: string;
  name: string;
  description: string;
  counts: Record<string, number>;
  tags: string[];
  color: string;
  cover: string;
}
export interface Shown {
  template: Template;
  sheet: string | null;
  icons: string[];
  have: string[];
}
export interface Picks {
  types: string[];
  items: string[];
  abilities: string[];
  moves: string[];
  species: string[];
  forms: Ref[];
  chart: boolean;
  easy: boolean;
  walking: boolean;
  updateTypes: boolean;
  updateMovesets: boolean;
  updateEvolutions: boolean;
  update: boolean;
  replace: [List, string][];
}
export interface Conflict {
  kind: List;
  key: string;
  name: string;
  number: number;
  with: string;
  sameName: boolean;
}
export interface Plan {
  picks: Picks;
  new: [string, number, number][];
  there: string[];
  walking: number;
  updateTypes: number;
  updateMovesets: number;
  updateEvolutions: number;
  conflicts: Conflict[];
  refused: string[];
}
export interface Report {
  walking: number;
  updatedTypes: number;
  updatedMovesets: number;
  updatedEvolutions: number;
  added: [List, number, string][];
  forms: string[];
  updated: string[];
  there: string[];
  moved: [List, string, number][];
  todo: [string, string][];
  notes: string[];
}

export const templatesList = () => invoke<Listed[]>("templates_list");
export const templateOpen = (id: string) => invoke<Shown>("template_open", { id });
export const templatePlan = (picks: Picks) => invoke<Plan>("template_plan", { picks });
export const templateApply = (picks: Picks) => invoke<Report>("template_apply", { picks });

/// The family of a Pokemon of the template: those it evolves from and into.
export function family(t: Template, key: string): string[] {
  const out = new Set([key]);
  for (let grew = true; grew; ) {
    grew = false;
    for (const s of t.species) {
      const from = s.from?.species;
      if (typeof from !== "string") continue;
      if (out.has(s.key) !== out.has(from)) {
        out.add(s.key);
        out.add(from);
        grew = true;
      }
    }
  }
  return [...out];
}

/// A template's forms by Pokemon, in its order.
export function formsBySpecies(t: Template): { species: Ref; forms: Form[] }[] {
  const by = new Map<Ref, Form[]>();
  for (const f of t.forms) by.set(f.species, [...(by.get(f.species) ?? []), f]);
  return [...by].map(([species, forms]) => ({ species, forms }));
}

/// "72 Pokémon, 62 moves and 27 abilities".
export function counted(parts: [number, string][]): string {
  const said = parts.filter(([n]) => n > 0).map(([n, one]) => `${n} ${n === 1 || one === "Pokémon" ? one : one === "ability" ? "abilities" : `${one}s`}`);
  return said.length < 2 ? (said[0] ?? "") : `${said.slice(0, -1).join(", ")} and ${said[said.length - 1]}`;
}

/// The template a new project starts from, until the Templates page opens.
const START = "kenon.startTemplate";
export const startFrom = (id: string) => sessionStorage.setItem(START, id);
export const starting = () => sessionStorage.getItem(START) !== null;
export function takeStart(): string | null {
  const id = sessionStorage.getItem(START);
  sessionStorage.removeItem(START);
  return id;
}
