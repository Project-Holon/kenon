<script lang="ts">
  // Ready-made Pokémon, moves, abilities, items and forms of the later games,
  // added to the mod with everything they need (core/src/templates.rs).
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { toast } from "morphe/menu.svelte";
  import { play } from "../lib/sfx";
  import { speciesIcon, loadIcons, reloadIcons } from "../lib/icons.svelte";
  import { clearEnums, enumValues } from "../lib/tables";
  import {
    counted,
    family,
    formsBySpecies,
    takeStart,
    templateApply,
    templateOpen,
    templatePlan,
    templatesList,
    type Entry,
    type List,
    type Listed,
    type Picks,
    type Plan,
    type Ref,
    type Report,
    type Shown,
  } from "../lib/templates";

  let { readOnly, onSaved }: { version: number; readOnly: boolean; onSaved: () => void } = $props();

  let all = $state<Listed[]>([]);
  let error = $state<string | null>(null);
  let shown = $state.raw<Shown | null>(null);
  let opening = $state<string | null>(null);
  const t = $derived(shown?.template ?? null);

  const PAGES = [
    { id: "species", label: "Pokémon" },
    { id: "forms", label: "Mega Evolutions and forms" },
    { id: "moves", label: "Moves" },
    { id: "abilities", label: "Abilities" },
    { id: "items", label: "Items" },
  ] as const;
  type Page = (typeof PAGES)[number]["id"];
  let page = $state<Page>("species");
  let filter = $state("");
  let whole = $state(true);

  const none = () => ({ species: new Set<Ref>(), forms: new Set<Ref>(), moves: new Set<Ref>(), abilities: new Set<Ref>(), items: new Set<Ref>() });
  let picked = $state.raw<Record<Page, Set<Ref>>>(none());
  let chart = $state(false);
  // Off: evolutions as in the original games.
  let easy = $state(false);
  let walking = $state(true);
  let replace = $state.raw<Set<string>>(new Set());
  let have = $state.raw<Set<string>>(new Set());
  let gameNames = $state.raw<string[]>([]);

  onMount(() => {
    loadIcons();
    enumValues("species").then((n) => (gameNames = n));
    const start = takeStart();
    templatesList()
      .then((l) => {
        all = l;
        if (start && l.some((x) => x.id === start)) open(start);
      })
      .catch((e) => (error = String(e)));
  });

  async function open(id: string) {
    if (opening) return;
    play("select");
    opening = id;
    error = null;
    try {
      shown = await templateOpen(id);
      have = new Set(shown.have);
      picked = none();
      replace = new Set();
      chart = false;
      filter = "";
    } catch (e) {
      error = String(e);
      play("cancel");
    } finally {
      opening = null;
    }
  }

  // ---- picking

  const put = (p: Page, keys: Ref[], on: boolean) => {
    const next = new Set(picked[p]);
    for (const k of keys) on ? next.add(k) : next.delete(k);
    picked = { ...picked, [p]: next };
  };
  function toggle(p: Page, key: Ref) {
    if (!t) return;
    play("select");
    const keys = p === "species" && whole ? family(t, key as string).filter((k) => !have.has(`species/${k}`)) : [key];
    put(p, keys, !picked[p].has(key));
  }
  const name = (e: { name: Record<string, string> }) => e.name.en ?? "";
  const matches = (s: string) => s.toLowerCase().includes(filter.trim().toLowerCase());
  const speciesName = (r: Ref) => (typeof r === "number" ? (gameNames[r] ?? "") : name(t!.species.find((s) => s.key === r)!));

  const species = $derived(t ? t.species.filter((s) => matches(name(s)) || String(s.number) === filter.trim()) : []);
  const forms = $derived(t ? formsBySpecies(t).filter((g) => matches(speciesName(g.species)) || g.forms.some((f) => matches(name(f)))) : []);
  const entries = $derived<Entry[]>(t && page !== "species" && page !== "forms" ? t[page].filter((e) => matches(name(e))) : []);
  const visible = $derived<Ref[]>(
    page === "species" ? species.map((s) => s.key) : page === "forms" ? forms.map((g) => g.species) : entries.map((e) => e.key),
  );
  const isHere = (p: Page, r: Ref) =>
    p === "forms" ? !!t && t.forms.filter((f) => f.species === r).every((f) => have.has(`forms/${f.key}`)) : have.has(`${p}/${r}`);
  const allOn = $derived(visible.length > 0 && visible.every((k) => picked[page].has(k) || isHere(page, k)));

  const at = $derived(new Map(shown?.icons.map((k, i) => [k, i]) ?? []));
  const icon = (key: string) => `background-image:url(${shown?.sheet});background-position:-${((at.get(key) ?? 0) % 32) * 32}px -${Math.floor((at.get(key) ?? 0) / 32) * 32}px`;

  // ---- what it will do

  const picks = $derived<Picks>({
    types: [],
    species: [...picked.species] as string[],
    forms: [...picked.forms],
    moves: [...picked.moves] as string[],
    abilities: [...picked.abilities] as string[],
    items: [...picked.items] as string[],
    chart,
    easy,
    walking,
    update: false,
    replace: [...replace].map((r) => r.split("/") as [List, string]),
  });
  const any = $derived(chart || (walking && !!t?.walking.length) || PAGES.some((p) => picked[p.id].size > 0));
  let plan = $state.raw<Plan | null>(null);
  let asked = 0;
  $effect(() => {
    const p = picks;
    if (!any || readOnly) {
      plan = null;
      return;
    }
    const mine = ++asked;
    const timer = setTimeout(async () => {
      try {
        const got = await templatePlan(p);
        if (mine === asked) plan = got;
      } catch (e) {
        if (mine === asked) error = String(e);
      }
    }, 200);
    return () => clearTimeout(timer);
  });
  const ONE: Record<string, string> = { types: "type", items: "item", abilities: "ability", moves: "move", "Pokémon": "Pokémon" };
  const formCount = $derived(t ? t.forms.filter((f) => picked.forms.has(f.species) && !have.has(`forms/${f.key}`)).length : 0);
  const will = $derived(
    plan ? counted([...[...plan.new].reverse().map(([l, n]): [number, string] => [n, ONE[l] ?? l]), [formCount, "form"], [plan.walking, "walking sprite"]]) : "",
  );
  // Picked ones whose own way to evolve no eidos can do yet.
  const hard = $derived(t ? t.species.filter((s) => picked.species.has(s.key) && (s.from?.easy || t.evolutions.some((e) => e.to === s.key && e.easy))).map(name) : []);
  const same = $derived(plan?.conflicts.filter((c) => c.sameName) ?? []);
  const taken = $derived(plan?.conflicts.filter((c) => !c.sameName) ?? []);
  function choose(key: string, theirs: boolean) {
    const next = new Set(replace);
    theirs ? next.add(key) : next.delete(key);
    replace = next;
  }

  // ---- adding

  let progress = $state<[string, number, number] | null>(null);
  let report = $state.raw<Report | null>(null);
  async function add() {
    const stop = await listen<[string, number, number]>("template-progress", (e) => (progress = e.payload));
    progress = ["", 0, 1];
    error = null;
    try {
      report = await templateApply(picks);
      play("save");
      toast("Added to the mod");
      picked = none();
      chart = false;
      replace = new Set();
    } catch (e) {
      error = String(e);
      play("cancel");
    } finally {
      stop();
      progress = null;
      clearEnums();
      reloadIcons();
      onSaved();
      if (shown) {
        const fresh = await templateOpen(shown.template.id).catch(() => null);
        if (fresh) have = new Set(fresh.have);
      }
    }
  }
</script>

<div class="page">
  <div class="cards">
    {#each all as l (l.id)}
      <button class="card" class:on={t?.id === l.id} aria-pressed={t?.id === l.id} disabled={!!opening} onclick={() => open(l.id)}>
        <b>{l.name}</b>
        <span class="muted small">{opening === l.id ? "Opening" : counted([[l.counts.species ?? 0, "Pokémon"], [l.counts.forms ?? 0, "form"], [l.counts.moves ?? 0, "move"], [l.counts.abilities ?? 0, "ability"], [l.counts.items ?? 0, "item"]])}</span>
      </button>
    {/each}
  </div>
  {#if error}<p class="bad" role="alert">{error}</p>{/if}
  {#if all.length && !t}
    <div class="credits">
      <h3>Credits</h3>
      <ul>
        {#each all[all.length - 1].credits as c (c)}<li>{c}</li>{/each}
      </ul>
    </div>
  {/if}

  {#if t && shown}
    <div class="bar">
      <div class="pages" role="tablist">
        {#each PAGES as p (p.id)}
          <button role="tab" aria-selected={page === p.id} class:on={page === p.id} onclick={() => ((page = p.id), (filter = ""), play("select"))}>
            {p.label}{picked[p.id].size ? ` (${picked[p.id].size})` : ""}
          </button>
        {/each}
      </div>
      <input type="search" placeholder="Search" aria-label="Search" bind:value={filter} />
      <button onclick={() => put(page, visible.filter((k) => !isHere(page, k)), !allOn)} disabled={readOnly || !visible.length}>{allOn ? "Clear all" : "Select all"}</button>
      {#if page === "species"}
        <label class="check"><input type="checkbox" bind:checked={whole} /> Whole families</label>
      {/if}
    </div>

    <div class="list">
      {#if page === "species"}
        <div class="tiles">
          {#each species as s (s.key)}
            {@const here = isHere("species", s.key)}
            <button class="tile" class:on={picked.species.has(s.key)} class:here aria-pressed={picked.species.has(s.key)} disabled={here || readOnly} onclick={() => toggle("species", s.key)}>
              <span class="icon" style={icon(s.key)}></span>
              <span class="name">{name(s)}</span>
              <span class="muted small">{here ? "In the mod" : `#${s.number}`}</span>
            </button>
          {/each}
        </div>
      {:else if page === "forms"}
        <div class="tiles wide">
          {#each forms as g (g.species)}
            {@const here = isHere("forms", g.species)}
            <button class="tile" class:on={picked.forms.has(g.species)} class:here aria-pressed={picked.forms.has(g.species)} disabled={here || readOnly} onclick={() => toggle("forms", g.species)}>
              <span class="icons">
                {#if typeof g.species === "number"}
                  {@const src = speciesIcon(g.species)}
                  {#if src}<img {src} alt="" width="32" height="32" />{:else}<span class="blank"></span>{/if}
                {:else}<span class="icon" style={icon(g.species)}></span>{/if}
                {#each g.forms.slice(0, 6) as f (f.key)}<span class="icon" style={icon(f.key)}></span>{/each}
                {#if g.forms.length > 6}<span class="muted small">+{g.forms.length - 6}</span>{/if}
              </span>
              <span class="name">{speciesName(g.species)}</span>
              <span class="muted small">{here ? "In the mod" : g.forms.map(name).slice(0, 3).join(", ") + (g.forms.length > 3 ? ` and ${g.forms.length - 3} more` : "")}</span>
            </button>
          {/each}
        </div>
      {:else}
        <div class="rows">
          {#each entries as e (e.key)}
            {@const here = isHere(page, e.key)}
            <label class="row" class:here>
              <input type="checkbox" checked={picked[page].has(e.key) || here} disabled={here || readOnly} onchange={() => toggle(page, e.key)} />
              <b>{name(e)}</b>
              <span class="muted small text">{e.text.en ?? ""}</span>
              {#if here}<span class="small muted">In the mod</span>{:else if e.todo}<span class="small warn" title={`Missing: ${e.todo}`}>Effect incomplete</span>{/if}
            </label>
          {/each}
        </div>
      {/if}
      {#if !visible.length}<p class="muted">Nothing matches.</p>{/if}
    </div>

    <footer>
      {#if same.length || taken.length}
        <div class="conflicts">
          <h3>Conflicts</h3>
          {#each same as c (c.kind + c.key)}
            {@const key = `${c.kind}/${c.key}`}
            <div class="conflict">
              <span>The mod has its own <b>{c.name}</b>.</span>
              <label><input type="radio" name={key} checked={!replace.has(key)} onchange={() => choose(key, false)} /> Keep the mod's</label>
              <label><input type="radio" name={key} checked={replace.has(key)} onchange={() => choose(key, true)} /> Replace it</label>
            </div>
          {/each}
          {#each taken as c (c.kind + c.key)}
            <p class="small"><b>{c.name}</b>: number {c.number} belongs to {c.with}. It gets another number, so it will not match other mods with {c.name}.</p>
          {/each}
        </div>
      {/if}
      {#each plan?.refused ?? [] as r (r)}<p class="bad">{r}</p>{/each}
      <div class="go">
        {#if t.chart}
          <label class="check"><input type="checkbox" bind:checked={chart} disabled={readOnly} /> {t.chart.name}</label>
        {/if}
        {#if t.walking.length}
          <label class="check" title="Shown while the first Pokemon of the party follows (Walking sprites page)."><input type="checkbox" bind:checked={walking} disabled={readOnly} /> Walking sprites for Victini to Genesect</label>
        {/if}
        {#if hard.length}
          <label class="check" title={hard.join(", ")}><input type="checkbox" bind:checked={easy} disabled={readOnly} /> Easier evolutions ({hard.length})</label>
        {/if}
        <span class="spacer"></span>
        <span class="muted">{readOnly ? "Open a project to add them." : any ? (will ? `Adds ${will}` : plan ? "All of it is in the mod." : "") : "Pick what to add."}</span>
        <button class="primary" disabled={readOnly || !any || !plan || !!plan.refused.length || !!progress} onclick={add}>Add to the mod</button>
      </div>
    </footer>
  {/if}
</div>

{#if progress}
  <div class="veil" role="status">
    <div class="window working">
      <b>Adding</b>
      <progress value={progress[1]} max={Math.max(progress[2], 1)}></progress>
      <span class="muted small">{progress[0]}</span>
    </div>
  </div>
{/if}

{#if report}
  <div class="veil">
    <div class="window done" role="dialog" aria-label="Added">
      <h2>Added {counted([[report.added.filter((a) => a[0] === "species").length, "Pokémon"], [report.forms.length, "form"], [report.added.filter((a) => a[0] === "moves").length, "move"], [report.added.filter((a) => a[0] === "abilities").length, "ability"], [report.added.filter((a) => a[0] === "items").length, "item"], [report.walking, "walking sprite"]])}</h2>
      {#if report.todo.length}
        <details open>
          <summary>Effects that are not complete ({report.todo.length})</summary>
          <ul>{#each report.todo as [n, why] (n)}<li><b>{n}</b> <span class="muted small">{why}</span></li>{/each}</ul>
        </details>
      {/if}
      {#if report.notes.length}
        <details>
          <summary>Notes ({report.notes.length})</summary>
          <ul>{#each report.notes as n, i (i)}<li class="small">{n}</li>{/each}</ul>
        </details>
      {/if}
      <div class="go"><span class="spacer"></span><button class="primary" onclick={() => (report = null)}>Close</button></div>
    </div>
  </div>
{/if}

<style>
  .credits {
    overflow: auto;
    padding: 0.4rem 1.2rem 1rem;
    font-size: 0.88rem;
    color: var(--muted);
  }
  .credits h3 {
    color: var(--ink);
    margin: 0.6rem 0 0.3rem;
  }
  .credits ul {
    margin: 0;
    padding-left: 1.1rem;
    max-width: 60rem;
  }
  .credits li {
    margin: 0.3rem 0;
  }
  .page {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
    height: 100%;
    padding: 1rem 1.25rem;
    min-height: 0;
  }
  .cards {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(13rem, 1fr));
    gap: 0.6rem;
  }
  .card {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 0.2rem;
    padding: 0.7rem 0.9rem;
    text-align: left;
    border: 2px solid var(--rim);
  }
  .card.on {
    border-color: var(--accent);
  }
  .bar,
  .go {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.6rem;
  }
  .pages {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
    flex: 1;
  }
  .pages .on {
    border-color: var(--accent);
  }
  .list {
    flex: 1;
    min-height: 8rem;
    overflow-y: auto;
  }
  .tiles {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(6.6rem, 1fr));
    gap: 0.4rem;
  }
  .tiles.wide {
    grid-template-columns: repeat(auto-fill, minmax(15rem, 1fr));
  }
  .tile {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 0.1rem;
    padding: 0.4rem 0.3rem;
    border: 2px solid var(--rim);
    min-width: 0;
  }
  .tile.on {
    border-color: var(--accent);
    background: var(--panel-2);
  }
  .here {
    opacity: 0.55;
  }
  .name {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .tile .small {
    max-width: 100%;
    text-align: center;
  }
  .icon {
    display: inline-block;
    width: 32px;
    height: 32px;
    image-rendering: pixelated;
  }
  .blank {
    width: 32px;
    height: 32px;
  }
  .icons {
    display: flex;
    align-items: center;
    gap: 0.1rem;
  }
  .icons img {
    image-rendering: pixelated;
    object-fit: contain;
  }
  .rows {
    display: flex;
    flex-direction: column;
  }
  .row {
    display: grid;
    grid-template-columns: auto 11rem 1fr auto;
    align-items: center;
    gap: 0.6rem;
    padding: 0.3rem 0.4rem;
    border-bottom: 1px solid var(--rim);
  }
  .text {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .warn {
    color: var(--gold);
  }
  .check {
    display: flex;
    align-items: center;
    gap: 0.4rem;
  }
  .conflicts {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
    max-height: 11rem;
    overflow-y: auto;
    margin-bottom: 0.6rem;
  }
  .conflict {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.9rem;
  }
  h2,
  h3,
  p {
    margin: 0;
  }
  .spacer {
    flex: 1;
  }
  .small {
    font-size: 0.8rem;
  }
  .veil {
    position: fixed;
    inset: 0;
    z-index: 20;
    display: grid;
    place-items: center;
    background: rgba(0, 0, 0, 0.55);
  }
  .working,
  .done {
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
    width: min(34rem, calc(100vw - 2rem));
    max-height: calc(100vh - 4rem);
    overflow-y: auto;
    padding: 1.2rem 1.4rem;
  }
  progress {
    width: 100%;
  }
  ul {
    margin: 0.3rem 0 0;
    padding-left: 1.1rem;
  }
</style>
