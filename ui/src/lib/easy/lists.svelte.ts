// The names the picking view offers, loaded when a page first needs them.
import { invoke } from "@tauri-apps/api/core";
import { once } from "morphe/cache.svelte";
import { enumValues, tableEntries } from "../tables";
import { itemIcon, loadIcons, speciesIcon } from "../icons.svelte";
import { CHOICES, isList, type Kind, type ListKind } from "./names";

export type Option = [number, string];

class Names {
  #lists = $state<Partial<Record<ListKind, Option[]>>>({});
  #asked = new Set<Kind>();

  /// The choices of a kind; null for a plain number.
  of(kind: Kind): Option[] | null {
    if (!isList(kind)) return CHOICES[kind] ?? null;
    return this.#lists[kind] ?? [];
  }
  /// Asks for a list: call it from an effect.
  need(kind: Kind) {
    if (!isList(kind) || this.#asked.has(kind)) return;
    this.#asked.add(kind);
    loadIcons();
    const named = (all: string[]): Option[] => all.map((n, i): Option => [i, n]).filter(([, n]) => n.trim() !== "");
    const list: Promise<Option[]> =
      kind === "zone"
        ? once("zone-names", () => invoke<{ id: number; name: string }[]>("zones")).then((v) => v.map((z): Option => [z.id, z.name]))
        : kind === "trainer"
          ? tableEntries("trainers").then((v) => [[0, "None"], ...v.filter((t) => t.index > 0).map((t): Option => [t.index, t.name])])
          : enumValues(kind).then(named);
    list
      .then((v) => (this.#lists[kind] = v))
      // (asked again by the next page)
      .catch(() => this.#asked.delete(kind));
  }
  icon(kind: Kind): ((value: number) => string | null) | undefined {
    return kind === "species" ? speciesIcon : kind === "item" ? itemIcon : undefined;
  }
}
export const names = new Names();

/// A first value of a kind.
export function first(kind: Kind): number {
  const list = CHOICES[kind];
  return list ? list[0][0] : kind === "species" || kind === "move" || kind === "item" ? 1 : 0;
}

// The view each page was last in.
export type View = "pick" | "text";
export function lastView(page: "rules" | "tables"): View {
  try {
    return localStorage.getItem(`kenon.view.${page}`) === "text" ? "text" : "pick";
  } catch {
    return "pick";
  }
}
export function keepView(page: "rules" | "tables", view: View) {
  try {
    localStorage.setItem(`kenon.view.${page}`, view);
  } catch {
    // A private window: the choice lasts as long as the page.
  }
}
