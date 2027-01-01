<script lang="ts">
  // What a player finds: Pickup, the spots that appear on the way and
  // Hidden Grottoes (core finds.rs; eidos pickup.txt, special_spots.txt and
  // grottoes.txt). The game's own values come from its code.
  import { invoke } from "@tauri-apps/api/core";
  import SearchSelect from "morphe/SearchSelect.svelte";
  import { loadIcons, itemIcon } from "../lib/icons.svelte";
  import { enumValues } from "../lib/tables";
  import { game as open } from "../lib/game.svelte";
  import { play } from "../lib/sfx";

  let { version, readOnly, onSaved }: { version: number; readOnly: boolean; onSaved: () => void } = $props();

  type List = "pickupCommon" | "pickupRare" | "dust" | "dustRare" | "dustLast" | "shadow" | "shadowRare";
  type Finds = Record<List, number[]> & {
    spotSteps: number | null;
    spotChance: number | null;
    spotFactor: number | null;
    grottoSteps: number | null;
    grottoChance: number | null;
    grottoAll: number[];
    grottoes: Record<string, number[]>;
  };
  let game = $state.raw<Finds | null>(null);
  let saved = $state.raw<Finds | null>(null);
  let mine = $state<Finds | null>(null);
  let items = $state.raw<string[]>([]);
  let error = $state<string | null>(null);
  let saving = $state(false);

  $effect(() => {
    void version;
    loadIcons();
    enumValues("item").then((v) => (items = v)).catch(() => {});
    invoke<[Finds, Finds]>("finds")
      .then(([now, its]) => {
        game = its;
        saved = now;
        mine = structuredClone(now);
      })
      .catch((e) => (error = String(e)));
  });
  const dirty = $derived(mine !== null && JSON.stringify(mine) !== JSON.stringify(saved));

  async function save() {
    if (!mine || !dirty || saving) return;
    saving = true;
    error = null;
    try {
      await invoke("set_finds", { finds: $state.snapshot(mine) });
      saved = $state.snapshot(mine) as Finds;
      play("save");
      onSaved();
    } catch (e) {
      error = String(e);
      play("cancel");
    } finally {
      saving = false;
    }
  }

  const options = $derived(items.map((n, i): [number, string] => [i, n]).filter(([i, n]) => i > 0 && n.trim() !== ""));
  /// The levels at which a place of Pickup's lists counts: the lists move on
  /// by one place every ten levels (EVENT_BATTLE_RETURN).
  const levels = (place: number, width: number) => {
    const from = Math.max(0, place - width + 1);
    const to = Math.min(9, place);
    return `Lv. ${from * 10 + 1}–${(to + 1) * 10}`;
  };

  const SPOTS: [List, string, string][] = [
    ["dust", "Dust clouds", "85%"],
    ["dustRare", "Dust clouds, rare", "10%"],
    ["dustLast", "Dust clouds, very rare", "5%"],
    ["shadow", "Shadows on bridges", "90%"],
    ["shadowRare", "Shadows on bridges, rare", "10%"],
  ];
  const KINDS = ["Pokémon 1", "Pokémon 2", "Pokémon 3", "Item 1", "Item 2", "Item 3", "Item 4", "Hidden item 1", "Hidden item 2", "Hidden item 3", "Hidden item 4"];
  const gameWeights = $derived(Object.values(game?.grottoes ?? {})[0] ?? []);
  const weights = $derived(mine?.grottoAll.length ? mine.grottoAll : gameWeights);
  const sum = $derived(weights.reduce((a, b) => a + b, 0));
  const single = $derived(Object.keys(mine?.grottoes ?? {}).filter((k) => String(mine!.grottoes[k]) !== String(game?.grottoes[k])).length);

  /// How a spot's chance is given: the area's own, a part of it, or fixed.
  const chanceMode = $derived(mine?.spotChance != null ? "fixed" : mine?.spotFactor != null ? "factor" : "own");
  function setMode(mode: string) {
    if (!mine) return;
    mine.spotChance = mode === "fixed" ? 100 : null;
    mine.spotFactor = mode === "factor" ? 200 : null;
  }
  const whole = (v: string, max: number, min = 0) => Math.min(max, Math.max(min, Math.trunc(Number(v)) || 0));
</script>

{#snippet item(value: number, label: string, pick: (v: number) => void)}
  <SearchSelect {value} {options} disabled={readOnly} {label} icon={itemIcon} onchange={pick} />
{/snippet}

{#snippet reset(changed: boolean, back: () => void)}
  {#if changed && !readOnly}<button class="link" onclick={back}>Reset</button>{/if}
{/snippet}

<div class="finds">
  <div class="bar">
    <h2>Pickup and hidden finds</h2>
    <span class="spacer"></span>
    {#if !readOnly}<button class="primary" disabled={!dirty || saving} onclick={save}>{saving ? "Saving..." : "Save"}</button>{/if}
  </div>
  {#if error}<p class="bad">{error}</p>{/if}
  {#if mine && game}
    <section class="window block">
      <h3>Pickup</h3>
      {#each [["pickupCommon", "Common", 9], ["pickupRare", "Rare (2%)", 2]] as const as [key, name, width] (key)}
        <h4>{name} {@render reset(String(mine[key]) !== String(game[key]), () => (mine![key] = [...game![key]]))}</h4>
        <div class="grid">
          {#each mine[key] as v, i}
            <label class:changed={v !== game[key][i]}>
              <span class="muted small">{levels(i, width)}</span>
              {@render item(v, `${name} ${i + 1}`, (n) => (mine![key][i] = n))}
            </label>
          {/each}
        </div>
      {/each}
    </section>

    <section class="window block">
      <h3>Shaking grass, dust clouds, ripples and shadows</h3>
      <div class="row">
        <label>
          <span>Steps before one can appear</span>
          <select value={mine.spotSteps === null ? "own" : "fixed"} disabled={readOnly} onchange={(e) => (mine!.spotSteps = e.currentTarget.value === "own" ? null : 0)}>
            <option value="own">The area's own</option>
            <option value="fixed">Fixed</option>
          </select>
        </label>
        {#if mine.spotSteps !== null}
          <input type="number" min="0" max="65535" aria-label="Steps" value={mine.spotSteps} disabled={readOnly} onchange={(e) => (mine!.spotSteps = whole(e.currentTarget.value, 65535))} />
        {/if}
        <label>
          <span>Chance</span>
          <select value={chanceMode} disabled={readOnly} onchange={(e) => setMode(e.currentTarget.value)}>
            <option value="own">The area's own</option>
            <option value="factor">The area's own, times</option>
            <option value="fixed">Fixed (%)</option>
          </select>
        </label>
        {#if mine.spotChance !== null}
          <input type="number" min="0" max="100" aria-label="Chance (%)" value={mine.spotChance} disabled={readOnly} onchange={(e) => (mine!.spotChance = whole(e.currentTarget.value, 100))} />
        {:else if mine.spotFactor !== null}
          <input type="number" min="0" step="0.5" aria-label="Times" value={mine.spotFactor / 100} disabled={readOnly} onchange={(e) => (mine!.spotFactor = Math.max(0, Math.round(Number(e.currentTarget.value) * 100) || 0))} />
        {/if}
      </div>
      {#each SPOTS as [key, name, part] (key)}
        {#if game[key].length}
          <h4>{name} <span class="muted small">{part}, each item equally likely</span> {@render reset(String(mine[key]) !== String(game[key]), () => (mine![key] = [...game![key]]))}</h4>
          <div class="grid">
            {#each mine[key] as v, i}
              <div class="entry">
                {@render item(v, `${name} ${i + 1}`, (n) => (mine![key][i] = n))}
                {#if !readOnly && mine[key].length > 1}<button class="quiet x" aria-label="Remove" title="Remove" onclick={() => mine![key].splice(i, 1)}>×</button>{/if}
              </div>
            {/each}
            {#if !readOnly && mine[key].length < 64}<button onclick={() => mine![key].push(mine![key].at(-1) ?? 1)}>Add an item</button>{/if}
          </div>
        {/if}
      {/each}
    </section>

    {#if open.pair === "bw2" && game.grottoSteps !== null}
      <section class="window block">
        <h3>Hidden Grottoes</h3>
        <div class="row">
          <label>
            <span>Refilled every (steps)</span>
            <input type="number" min="1" max="65535" value={mine.grottoSteps} disabled={readOnly} onchange={(e) => (mine!.grottoSteps = whole(e.currentTarget.value, 65535, 1))} />
          </label>
          <label>
            <span>Chance to refill (%)</span>
            <input type="number" min="0" max="100" value={mine.grottoChance} disabled={readOnly} onchange={(e) => (mine!.grottoChance = whole(e.currentTarget.value, 100))} />
          </label>
        </div>
        <h4>What a refill holds {@render reset(mine.grottoAll.length > 0, () => (mine!.grottoAll = []))}</h4>
        <div class="grid weights">
          {#each KINDS as name, i}
            <label>
              <span>{name}</span>
              <input
                type="number"
                min="0"
                max="1000"
                value={weights[i]}
                disabled={readOnly}
                onchange={(e) => (mine!.grottoAll = weights.map((w, n) => (n === i ? whole(e.currentTarget.value, 1000) : w)))}
              />
              <span class="muted small">{sum ? Math.round((weights[i] / sum) * 1000) / 10 : 0}%</span>
            </label>
          {/each}
        </div>
        {#if !sum}<p class="bad">At least one has to be above 0.</p>{/if}
        {#if single}<p class="muted">{single} {single === 1 ? "grotto has" : "grottoes have"} chances of {single === 1 ? "its" : "their"} own in grottoes.txt.</p>{/if}
      </section>
    {/if}
  {:else if !error}
    <p class="muted">Loading...</p>
  {/if}
</div>

<style>
  .finds {
    display: flex;
    flex-direction: column;
    gap: 1rem;
    padding: 1rem 1.25rem;
    height: 100%;
    overflow-y: auto;
  }
  .bar,
  .row {
    display: flex;
    align-items: end;
    flex-wrap: wrap;
    gap: 0.75rem;
  }
  .spacer {
    flex: 1;
  }
  h2,
  h3,
  h4,
  p {
    margin: 0;
  }
  .block {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
    padding: 1rem;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(12rem, 1fr));
    align-items: end;
    gap: 0.6rem;
  }
  label {
    display: grid;
    gap: 0.2rem;
  }
  .changed :global(.current) {
    border-color: var(--gold);
  }
  .entry {
    display: flex;
    gap: 0.25rem;
  }
  .entry > :global(:first-child) {
    flex: 1;
    min-width: 0;
  }
  .weights {
    grid-template-columns: repeat(auto-fill, minmax(8.5rem, 1fr));
  }
  input[type="number"] {
    width: 6.5rem;
  }
  .x {
    padding: 0.1rem 0.45rem;
  }
  .small {
    font-size: 0.8rem;
  }
</style>
