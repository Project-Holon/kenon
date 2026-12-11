<script lang="ts">
  // Battle gimmicks (core gimmicks.rs, eidos docs/battle-gimmicks.md): the
  // tables that make Mega Evolution, Z-Moves, Dynamax and Terastallization
  // work for the Pokemon, items and moves the mod names. eidos ships none.
  import { invoke } from "@tauri-apps/api/core";
  import SearchSelect from "morphe/SearchSelect.svelte";
  import { toast } from "morphe/menu.svelte";
  import { enumValues } from "../lib/tables";
  import { itemIcon, loadIcons, moveIcon, speciesIcon } from "../lib/icons.svelte";
  import { play } from "../lib/sfx";

  let { version, readOnly, onSaved }: { version: number; readOnly: boolean; onSaved: () => void } = $props();

  type Kind = "mega" | "z" | "max" | "tera";
  type Key = "species" | "form" | "type" | "target" | "item" | "move" | "zmove" | "power" | "gmax" | "effect" | "stat" | "stages";
  interface Row {
    by: "species" | "type" | "guard" | "status";
    species: number;
    form: number | null;
    type: number | null;
    target: number | null;
    item: number | null;
    move: number | null;
    zmove: number | null;
    power: number | null;
    gmax: number | null;
    effect: number | null;
    stat: number | null;
    stages: number | null;
  }
  interface Table {
    rows: Row[];
    on: boolean;
    kept: string[];
  }
  const KINDS: [Kind, string][] = [
    ["mega", "Mega Evolution"],
    ["z", "Z-Moves"],
    ["max", "Dynamax"],
    ["tera", "Terastallization"],
  ];
  // Z-Power effects of a status move (eidos z_moves.txt `status` lines).
  // 6 and 7 are listed only for a line that already has one.
  const EFFECTS: [number, string][] = [
    [0, "None"],
    [1, "Raises one stat"],
    [2, "Raises all stats"],
    [3, "Raises critical-hit ratio"],
    [4, "Resets lowered stats"],
    [5, "Restores HP"],
    [6, "Restores the replacement's HP"],
    [7, "Center of attention"],
    [8, "Curse (Ghost: restores HP, else Attack +1)"],
  ];
  const STATS = ["Attack", "Defense", "Sp. Atk", "Sp. Def", "Speed", "Accuracy", "Evasiveness"];

  let tables = $state<Record<Kind, Table> | null>(null);
  let original = $state("");
  let species = $state<string[]>([]);
  let items = $state<string[]>([]);
  let moves = $state<string[]>([]);
  let types = $state<string[]>([]);
  let saving = $state(false);
  let error = $state<string | null>(null);

  $effect(() => {
    void version;
    loadIcons();
    enumValues("species").then((s) => (species = s));
    enumValues("item").then((s) => (items = s));
    enumValues("move").then((s) => (moves = s));
    enumValues("type").then((s) => (types = s));
    invoke<Record<Kind, Table>>("gimmicks")
      .then((t) => {
        tables = t;
        original = JSON.stringify(t);
      })
      .catch((e) => (error = String(e)));
  });

  const dirty = $derived(!!tables && JSON.stringify(tables) !== original);

  const blank = (by: Row["by"], more: Partial<Row> = {}): Row => ({
    by,
    species: 0,
    form: null,
    type: null,
    target: null,
    item: null,
    move: null,
    zmove: null,
    power: null,
    gmax: null,
    effect: null,
    stat: null,
    stages: null,
    ...more,
  });
  function add(kind: Kind, row: Row) {
    if (!tables) return;
    tables[kind].rows = [...tables[kind].rows, row];
  }
  function remove(kind: Kind, i: number) {
    if (!tables) return;
    tables[kind].rows = tables[kind].rows.filter((_, j) => j !== i);
  }

  async function save() {
    if (!tables) return;
    saving = true;
    const before = JSON.parse(original) as Record<Kind, Table>;
    try {
      for (const [kind, label] of KINDS) {
        if (JSON.stringify(tables[kind]) === JSON.stringify(before[kind])) continue;
        try {
          await invoke("set_gimmicks", { kind, table: tables[kind] });
        } catch (e) {
          throw `${label}, ${e}`;
        }
        before[kind] = JSON.parse(JSON.stringify(tables[kind]));
        original = JSON.stringify(before);
      }
      play("save");
      toast("Saved");
      onSaved();
    } catch (e) {
      toast(String(e));
      play("cancel");
    } finally {
      saving = false;
    }
  }

  const hasGuard = $derived(!!tables?.max.rows.some((r) => r.by === "guard"));
  const num = (raw: string, min: number, max: number): number | null =>
    raw === "" ? null : Math.min(max, Math.max(min, Math.round(Number(raw))));
</script>

{#snippet pick(row: Row, key: Key, options: string[], icon: ((v: number) => string | null) | undefined, label: string)}
  <div class="cell wide">
    <span class="name">{label}</span>
    <SearchSelect value={(row[key] as number | null) ?? 0} {options} {icon} disabled={readOnly} {label} onchange={(v) => ((row as unknown as Record<Key, number | null>)[key] = key === "species" ? v : v || null)} />
  </div>
{/snippet}

{#snippet number(row: Row, key: Key, label: string, min: number, max: number, placeholder: string)}
  <label class="cell">
    <span class="name">{label}</span>
    <input type="number" class:long={placeholder.length > 4} {min} {max} {placeholder} value={row[key] ?? ""} readonly={readOnly} onchange={(e) => ((row as unknown as Record<Key, number | null>)[key] = num(e.currentTarget.value, min, max))} />
  </label>
{/snippet}

{#snippet typePick(row: Row, label: string, none: string | null)}
  <label class="cell">
    <span class="name">{label}</span>
    <select value={row.type ?? ""} disabled={readOnly} onchange={(e) => (row.type = e.currentTarget.value === "" ? null : Number(e.currentTarget.value))}>
      {#if none !== null}<option value="">{none}</option>{/if}
      {#each types as t, i}<option value={i}>{t}</option>{/each}
    </select>
  </label>
{/snippet}

{#snippet mon(row: Row)}
  {@render pick(row, "species", species, speciesIcon, "Pokémon")}
  {@render number(row, "form", "Form", 0, 255, "Any")}
{/snippet}

{#snippet drop(kind: Kind, i: number)}
  {#if !readOnly}
    <button class="quiet drop" aria-label="Remove" onclick={() => remove(kind, i)}>Remove</button>
  {/if}
{/snippet}

<section class="gimmicks">
  <div class="head">
    <h2>Battle gimmicks</h2>
    {#if !readOnly}
      <div class="acts">
        <button disabled={!dirty || saving} onclick={() => (tables = JSON.parse(original))}>Discard</button>
        <button class="primary" disabled={!dirty || saving} onclick={save}>{saving ? "Saving..." : "Save"}</button>
      </div>
    {/if}
  </div>
  {#if error}
    <p class="bad pad">{error}</p>
  {:else if tables}
    <div class="body">
      {#each KINDS as [kind, label]}
        {@const t = tables[kind]}
        <div class="window block">
          <div class="bhead">
            <h3>{label}</h3>
            {#if kind === "tera"}
              <label class="flag">
                <input type="checkbox" checked={t.on || t.rows.length > 0} disabled={readOnly || t.rows.length > 0} onchange={(e) => (t.on = e.currentTarget.checked)} />
                On
              </label>
            {/if}
          </div>
          {#each t.rows as row, i}
            <div class="row">
              {#if kind === "mega"}
                {@render mon(row)}
                {@render number(row, "target", "Becomes form", 0, 255, "")}
                <div class="cell">
                  <span class="name">Needs</span>
                  <div class="seg" role="radiogroup" aria-label="Needs">
                    <button type="button" role="radio" aria-checked={row.move === null} class:on={row.move === null} disabled={readOnly} onclick={() => ((row.move = null), (row.item = row.item ?? 0))}>Held item</button>
                    <button type="button" role="radio" aria-checked={row.move !== null} class:on={row.move !== null} disabled={readOnly} onclick={() => ((row.item = null), (row.move = row.move ?? 0))}>Known move</button>
                  </div>
                </div>
                {#if row.move !== null}
                  {@render pick(row, "move", moves, moveIcon, "Move")}
                {:else}
                  {@render pick(row, "item", items, itemIcon, "Mega Stone")}
                {/if}
              {:else if kind === "z" && row.by === "status"}
                {@render pick(row, "move", moves, moveIcon, "Status move")}
                <label class="cell">
                  <span class="name">Z-Power effect</span>
                  <select class="long" value={row.effect ?? 0} disabled={readOnly} onchange={(e) => {
                    row.effect = Number(e.currentTarget.value);
                    if (row.effect === 1) {
                      row.stat = row.stat ?? 1;
                      row.stages = row.stages ?? 1;
                    }
                  }}>
                    {#each EFFECTS.filter(([e]) => (e !== 6 && e !== 7) || e === row.effect) as [e, name]}<option value={e}>{name}</option>{/each}
                  </select>
                </label>
                {#if row.effect === 1}
                  <label class="cell">
                    <span class="name">Stat</span>
                    <select value={row.stat ?? 1} disabled={readOnly} onchange={(e) => (row.stat = Number(e.currentTarget.value))}>
                      {#each STATS as s, i}<option value={i + 1}>{s}</option>{/each}
                    </select>
                  </label>
                  <label class="cell">
                    <span class="name">Stages</span>
                    <select value={row.stages ?? 1} disabled={readOnly} onchange={(e) => (row.stages = Number(e.currentTarget.value))}>
                      {#each [1, 2, 3] as n}<option value={n}>+{n}</option>{/each}
                    </select>
                  </label>
                {/if}
              {:else if kind === "z"}
                {#if row.by === "type"}
                  {@render typePick(row, "Type", null)}
                {:else}
                  {@render mon(row)}
                  {@render pick(row, "move", moves, moveIcon, "Move")}
                {/if}
                {@render pick(row, "item", items, itemIcon, "Z-Crystal")}
                {@render pick(row, "zmove", moves, moveIcon, "Z-Move")}
                {@render number(row, "power", "Power", 1, 999, "From the move")}
              {:else if kind === "max"}
                {#if row.by === "type"}
                  {@render typePick(row, "Type", null)}
                  {@render pick(row, "move", moves, moveIcon, "Max Move")}
                {:else if row.by === "guard"}
                  {@render pick(row, "move", moves, moveIcon, "Max Guard")}
                {:else}
                  {@render mon(row)}
                  {@render number(row, "gmax", "Gigantamax form", 0, 255, "")}
                  {@render typePick(row, "Replaces the Max Move of", null)}
                  {@render pick(row, "move", moves, moveIcon, "G-Max Move")}
                {/if}
              {:else}
                {@render mon(row)}
                {@render typePick(row, "Tera type", null)}
              {/if}
              {@render drop(kind, i)}
            </div>
          {/each}
          {#each t.kept as line}
            <p class="kept"><code>{line}</code></p>
          {/each}
          {#if !readOnly}
            <div class="adds">
              {#if kind === "mega"}
                <button onclick={() => add("mega", blank("species", { target: 1, item: 0 }))}>Add Mega Evolution</button>
              {:else if kind === "z"}
                <button onclick={() => add("z", blank("type", { type: 0, item: 0, zmove: 0 }))}>Add type Z-Move</button>
                <button onclick={() => add("z", blank("species", { item: 0, move: 0, zmove: 0 }))}>Add signature Z-Move</button>
                <button onclick={() => add("z", blank("status", { move: 0, effect: 1, stat: 1, stages: 1 }))}>Add Z-Power effect</button>
              {:else if kind === "max"}
                <button onclick={() => add("max", blank("type", { type: 0, move: 0 }))}>Add Max Move</button>
                {#if !hasGuard}<button onclick={() => add("max", blank("guard", { move: 0 }))}>Add Max Guard</button>{/if}
                <button onclick={() => add("max", blank("species", { gmax: 1, type: 0, move: 0 }))}>Add Gigantamax</button>
              {:else}
                <button onclick={() => add("tera", blank("species", { type: 0 }))}>Add fixed Tera type</button>
              {/if}
            </div>
          {/if}
        </div>
      {/each}
    </div>
  {/if}
</section>

<style>
  .gimmicks {
    display: flex;
    flex-direction: column;
    height: 100%;
    overflow-y: auto;
  }
  .head {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.6rem 1rem;
    padding: 0.75rem 1rem;
    border-bottom: 2px solid var(--outline);
  }
  .head h2 {
    margin: 0;
    flex: 1;
  }
  .acts,
  .adds {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
  }
  .body {
    display: flex;
    flex-direction: column;
    gap: 1rem;
    padding: 1rem;
  }
  .block {
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
    padding: 0.9rem 1rem;
  }
  .bhead {
    display: flex;
    align-items: center;
    gap: 1rem;
  }
  h3 {
    margin: 0;
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: 0.5rem 0.8rem;
    padding-bottom: 0.6rem;
    border-bottom: 1px solid var(--rim);
  }
  .cell {
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
  }
  .cell.wide {
    width: 13rem;
  }
  .cell input {
    width: 5.5rem;
  }
  .cell input.long {
    width: 9rem;
  }
  .cell select {
    width: 9rem;
  }
  .cell select.long {
    width: 17rem;
  }
  .name {
    font-size: 0.8rem;
    color: var(--muted);
  }
  .drop {
    margin-left: auto;
  }
  .flag {
    display: flex;
    align-items: center;
    gap: 0.4rem;
  }
  .kept {
    margin: 0;
    font-size: 0.85rem;
  }
  .seg {
    display: inline-flex;
    border: 2px solid var(--outline);
    border-radius: var(--radius-s);
    overflow: hidden;
    background: var(--bg);
  }
  .seg button {
    border: none;
    border-radius: 0;
    box-shadow: none;
    background: none;
    padding: 0.3rem 0.6rem;
    font-size: 0.85rem;
    font-weight: 600;
    color: var(--muted);
  }
  .seg button + button {
    border-left: 1px solid var(--rim);
  }
  .seg button.on {
    background: var(--accent);
    color: var(--accent-ink);
  }
  .pad {
    padding: 0.6rem 1rem;
  }
</style>
