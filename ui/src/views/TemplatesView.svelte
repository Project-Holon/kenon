<script lang="ts">
  // Ready-made Pokémon, moves, abilities, items and forms of the later games,
  // added to the mod with everything they need (core/src/templates.rs).
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { toast } from "morphe/menu.svelte";
  import { play } from "../lib/sfx";
  import { speciesIcon, loadIcons, reloadIcons, typeIcon } from "../lib/icons.svelte";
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
    { id: "forms", label: "Forms" },
    { id: "moves", label: "Moves" },
    { id: "abilities", label: "Abilities" },
    { id: "items", label: "Items" },
  ] as const;
  type Page = (typeof PAGES)[number]["id"];
  let page = $state<Page>("species");
  let filter = $state("");
  let whole = $state(true);

  // ---- the gallery

  let tag = $state<string | null>(null);
  const tags = $derived([...new Set(all.flatMap((l) => l.tags))]);
  const listed = $derived(tag ? all.filter((l) => l.tags.includes(tag!)) : all);
  const about = $derived(all.find((l) => l.id === t?.id) ?? null);
  const said = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);
  const COUNTS: [string, string][] = [["species", "Pokémon"], ["forms", "forms"], ["moves", "moves"], ["abilities", "abilities"], ["items", "items"]];
  function leave() {
    play("cancel");
    shown = null;
    plan = null;
    error = null;
  }

  const none = () => ({ species: new Set<Ref>(), forms: new Set<Ref>(), moves: new Set<Ref>(), abilities: new Set<Ref>(), items: new Set<Ref>() });
  let picked = $state.raw<Record<Page, Set<Ref>>>(none());
  let chart = $state(false);
  // Off: evolutions as in the original games.
  let easy = $state(false);
  let walking = $state(true);
  let updateTypes = $state(false);
  let updateMovesets = $state(false);
  let updateEvolutions = $state(false);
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
      updateTypes = false;
      updateMovesets = false;
      updateEvolutions = false;
      filter = "";
      page = "species";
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
    updateTypes,
    updateMovesets,
    updateEvolutions,
    update: false,
    replace: [...replace].map((r) => r.split("/") as [List, string]),
  });
  const hasTypeUpdates = $derived(!!t?.updates && (t.updates.speciesTypes.length > 0 || t.updates.moveTypes.length > 0));
  const hasMovesetUpdates = $derived(!!t?.updates && t.updates.movesets.length > 0);
  const hasEvoUpdates = $derived(!!t?.updates && (t.updates.evolutions?.length ?? 0) > 0);
  const any = $derived(chart || (walking && !!t?.walking.length) || (updateTypes && hasTypeUpdates) || (updateMovesets && hasMovesetUpdates) || (updateEvolutions && hasEvoUpdates) || PAGES.some((p) => picked[p.id].size > 0));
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
  const LISTS: Record<string, Page> = { items: "items", abilities: "abilities", moves: "moves", "Pokémon": "species" };
  // What the picks bring along: new entries beyond the picked ones.
  const along = $derived(
    plan
      ? counted([
          ...[...plan.new].reverse().map(([l, n]): [number, string] => {
            const p = LISTS[l];
            return [n - (p ? [...picked[p]].filter((k) => !have.has(`${p}/${k}`)).length : 0), ONE[l] ?? l];
          }),
          [plan.walking, "walking sprite"],
        ])
      : "",
  );
  const chosen = $derived(t ? PAGES.map((p) => ({ ...p, keys: [...picked[p.id]] })).filter((g) => g.keys.length) : []);
  const entryName = (p: Page, k: Ref) => (p === "species" || p === "forms" ? speciesName(k) : name(t![p].find((e) => e.key === k)!));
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
      updateTypes = false;
      updateMovesets = false;
      updateEvolutions = false;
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

{#snippet chips(list: string[])}
  <span class="tags">{#each list as g (g)}<span class="tag">{said(g)}</span>{/each}</span>
{/snippet}
{#snippet type(ref: Ref | undefined)}
  {#if typeof ref === "number"}
    {@const src = typeIcon(ref)}
    {#if src}<img class="type" {src} alt="" />{/if}
  {:else if ref}
    <span class="type own">{name(t!.types.find((x) => x.key === ref) ?? { name: { en: String(ref) } })}</span>
  {/if}
{/snippet}
{#snippet mon(key: Ref, size = 2)}
  {#if typeof key === "number"}
    {@const src = speciesIcon(key)}
    {#if src}<img class="mon" class:half={size === 1} {src} alt="" />{:else}<span class="mon" class:half={size === 1}></span>{/if}
  {:else}<span class="mon" class:half={size === 1}><span class="icon" style={icon(key)}></span></span>{/if}
{/snippet}

{#if !t || !shown}
  <div class="gallery">
    {#if error}<p class="bad" role="alert">{error}</p>{/if}
    {#if tags.length}
      <div class="tags" role="group" aria-label="Tags">
        <button class="tag" aria-pressed={!tag} onclick={() => ((tag = null), play("select"))}>All</button>
        {#each tags as g (g)}
          <button class="tag" aria-pressed={tag === g} onclick={() => ((tag = tag === g ? null : g), play("select"))}>{said(g)}</button>
        {/each}
      </div>
    {/if}
    <div class="cards">
      {#each listed as l (l.id)}
        <button class="card" disabled={!!opening} onclick={() => open(l.id)} style={l.color ? `--own:${l.color}` : ""}>
          <span class="cover">{#if l.cover}<img src={l.cover} alt="" />{/if}</span>
          <span class="about">
            <span class="title">{l.name}</span>
            <span class="muted">{opening === l.id ? "Opening" : l.description}</span>
            {@render chips(l.tags)}
            <span class="counts">
              {#each COUNTS as [k, word] (k)}<span><b>{l.counts[k] ?? 0}</b> {word}</span>{/each}
            </span>
          </span>
        </button>
      {/each}
    </div>
  </div>
{:else}
  <div class="open" style={about?.color ? `--own:${about.color}` : ""}>
    <header>
      <button onclick={leave}>Back</button>
      <h2>{t.name}</h2>
      {#if about}{@render chips(about.tags)}{/if}
      {#if about?.cover}<img class="band" src={about.cover} alt="" />{/if}
    </header>

    <section class="main">
      <div class="sec-tabs" role="tablist">
        {#each PAGES as p (p.id)}
          <button role="tab" aria-selected={page === p.id} onclick={() => ((page = p.id), (filter = ""), play("select"))}>
            {p.label} <span class="count">{t[p.id].length}</span>
          </button>
        {/each}
      </div>
      <div class="bar">
        <input type="search" placeholder="Search" aria-label="Search" bind:value={filter} />
        {#if page === "species"}
          <label class="check"><input type="checkbox" bind:checked={whole} /> Whole families</label>
        {/if}
        <span class="spacer"></span>
        <button onclick={() => put(page, visible.filter((k) => !isHere(page, k)), !allOn)} disabled={readOnly || !visible.length}>{allOn ? "Clear all" : "Select all"}</button>
      </div>

      {#key page}
      <div class="list">
        {#if page === "species"}
          <div class="tiles">
            {#each species as s (s.key)}
              {@const here = isHere("species", s.key)}
              <button class="tile" class:here aria-pressed={picked.species.has(s.key)} disabled={here || readOnly} onclick={() => toggle("species", s.key)}>
                <span class="no">{s.number}</span>
                {@render mon(s.key)}
                <span class="name">{name(s)}</span>
                <span class="types">{@render type(s.refs.type1)}{#if s.refs.type2 !== s.refs.type1}{@render type(s.refs.type2)}{/if}</span>
                {#if here}<span class="badge">In the mod</span>{/if}
              </button>
            {/each}
          </div>
        {:else if page === "forms"}
          <div class="tiles wide">
            {#each forms as g (g.species)}
              {@const here = isHere("forms", g.species)}
              <button class="tile form" class:here aria-pressed={picked.forms.has(g.species)} disabled={here || readOnly} onclick={() => toggle("forms", g.species)}>
                {@render mon(g.species)}
                <span class="arrow" aria-hidden="true"></span>
                <span class="into">{#each g.forms.slice(0, 3) as f (f.key)}{@render mon(f.key)}{/each}{#if g.forms.length > 3}<span class="muted">+{g.forms.length - 3}</span>{/if}</span>
                <span class="words"><span class="name">{speciesName(g.species)}</span>
                  <span class="muted small name">{g.forms.map(name).slice(0, 3).join(", ")}</span></span>
                {#if here}<span class="badge">In the mod</span>{/if}
              </button>
            {/each}
          </div>
        {:else}
          <div class="rows">
            {#if page === "moves"}
              <div class="row moves head"><span class="box"></span><span>Move</span><span>Type</span><span class="num">Power</span><span class="num">Acc.</span><span class="num">PP</span><span class="text">Description</span><span></span></div>
            {/if}
            {#each entries as e (e.key)}
              {@const here = isHere(page, e.key)}
              <label class="row {page}" class:here class:on={picked[page].has(e.key)}>
                <input type="checkbox" checked={picked[page].has(e.key) || here} disabled={here || readOnly} onchange={() => toggle(page, e.key)} />
                {#if page === "items"}<span class="mon half"><span class="icon" style={icon(`items/${e.key}`)}></span></span>{/if}
                <b class="name">{name(e)}</b>
                {#if page === "moves"}
                  <span>{@render type(e.refs.type)}</span>
                  <span class="num">{e.values.power > 1 ? e.values.power : "–"}</span>
                  <span class="num">{e.values.accuracy > 0 && e.values.accuracy <= 100 ? e.values.accuracy : "–"}</span>
                  <span class="num">{e.values.pp}</span>
                {/if}
                <span class="muted text">{(e.text.en ?? "").replace(/\s+/g, " ")}</span>
                <span class="state">{#if here}<span class="badge">In the mod</span>{:else if e.todo}<span class="badge warn" title={`Missing: ${e.todo}`}>Effect incomplete</span>{/if}</span>
              </label>
            {/each}
          </div>
        {/if}
        {#if !visible.length}<p class="muted none">Nothing matches.</p>{/if}
      </div>
      {/key}
    </section>

    <aside>
      <h3>To add</h3>
      <div class="picks">
        {#each chosen as g (g.id)}
          <div>
            <div class="what"><b>{g.label}</b> <span class="count">{g.keys.length}</span><span class="spacer"></span><button class="clear" onclick={() => (put(g.id, g.keys, false), play("cancel"))}>Clear</button></div>
            {#if g.id === "species" || g.id === "forms"}
              <div class="party">
                {#each g.keys.slice(0, 35) as k (k)}<button class="out" title={`Remove ${entryName(g.id, k)}`} aria-label={`Remove ${entryName(g.id, k)}`} onclick={() => (put(g.id, [k], false), play("cancel"))}>{@render mon(k, 1)}</button>{/each}
                {#if g.keys.length > 35}<span class="muted">+{g.keys.length - 35}</span>{/if}
              </div>
            {:else}
              <p class="small">{g.keys.slice(0, 8).map((k) => entryName(g.id, k)).join(", ")}{g.keys.length > 8 ? ` and ${g.keys.length - 8} more` : ""}</p>
            {/if}
          </div>
        {:else}
          <p class="muted">{readOnly ? "Open a project to add them." : "Nothing picked."}</p>
        {/each}
        {#if along}<div><div class="what"><b>Comes along</b></div><p class="small">{along}</p></div>{/if}

        {#if same.length || taken.length}
          <div>
            <div class="what"><b>Conflicts</b> <span class="count">{same.length + taken.length}</span></div>
            {#each same as c (c.kind + c.key)}
              {@const key = `${c.kind}/${c.key}`}
              <div class="conflict small">
                <span>The mod has its own <b>{c.name}</b>.</span>
                <label class="check"><input type="radio" name={key} checked={!replace.has(key)} onchange={() => choose(key, false)} /> Keep the mod's</label>
                <label class="check"><input type="radio" name={key} checked={replace.has(key)} onchange={() => choose(key, true)} /> Replace it</label>
              </div>
            {/each}
            {#each taken as c (c.kind + c.key)}
              <p class="small"><b>{c.name}</b>: number {c.number} belongs to {c.with}. It gets another number, so it will not match other mods with {c.name}.</p>
            {/each}
          </div>
        {/if}
        {#each plan?.refused ?? [] as x (x)}<p class="bad">{x}</p>{/each}
        {#if error}<p class="bad" role="alert">{error}</p>{/if}
      </div>

      <div class="options">
        {#if t.chart}<label class="check"><input type="checkbox" bind:checked={chart} disabled={readOnly} /> {t.chart.name}</label>{/if}
        {#if t.walking.length}
          <label class="check" title="Shown while the first Pokémon of the party follows (Pokémon, Walking sprites)."><input type="checkbox" bind:checked={walking} disabled={readOnly} /> Walking sprites for Victini to Genesect</label>
        {/if}
        {#if hasTypeUpdates}
          <label class="check" title="Updates Gen 1–5 Pokémon and move types (such as Fairy) to this pack's generation."><input type="checkbox" bind:checked={updateTypes} disabled={readOnly} /> Update Gen 1–5 types ({(t.updates?.speciesTypes.length ?? 0) + (t.updates?.moveTypes.length ?? 0)})</label>
        {/if}
        {#if hasMovesetUpdates}
          <label class="check" title="Updates Gen 1–5 Pokémon level-up, TM/HM, and egg movesets to this pack's generation."><input type="checkbox" bind:checked={updateMovesets} disabled={readOnly} /> Update Gen 1–5 movesets ({t.updates?.movesets.length ?? 0})</label>
        {/if}
        {#if hasEvoUpdates}
          <label class="check" title="Adds Gen 8+ stone evolutions for Leafeon, Glaceon, Magnezone, and Probopass."><input type="checkbox" bind:checked={updateEvolutions} disabled={readOnly} /> Update Gen 1–5 evolutions ({t.updates?.evolutions.length ?? 0})</label>
        {/if}
        {#if hard.length}<label class="check" title={hard.join(", ")}><input type="checkbox" bind:checked={easy} disabled={readOnly} /> Easier evolutions ({hard.length})</label>{/if}
        <button class="primary" disabled={readOnly || !any || !plan || !!plan.refused.length || !!progress} onclick={add}>Add to the mod</button>
      </div>
    </aside>
  </div>
{/if}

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
      <h2>Added {counted([[report.added.filter((a) => a[0] === "species").length, "Pokémon"], [report.forms.length, "form"], [report.added.filter((a) => a[0] === "moves").length, "move"], [report.added.filter((a) => a[0] === "abilities").length, "ability"], [report.added.filter((a) => a[0] === "items").length, "item"], [report.walking, "walking sprite"], [report.updatedTypes, "type update"], [report.updatedMovesets, "moveset update"], [report.updatedEvolutions, "evolution update"]])}</h2>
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
  /* ---- the gallery */
  .gallery {
    display: flex;
    flex-direction: column;
    gap: 1rem;
    height: 100%;
    box-sizing: border-box;
    overflow-y: auto;
    padding: 1.25rem;
  }
  .tags {
    display: flex;
    flex-wrap: wrap;
    gap: 0.35rem;
  }
  .tag {
    padding: 0.12rem 0.6rem;
    border: 1px solid var(--rim);
    border-radius: 999px;
    background: var(--panel-2);
    color: var(--muted);
    font-size: 0.78rem;
    font-weight: 600;
    box-shadow: none;
  }
  button.tag {
    padding: 0.3rem 0.85rem;
    font-size: 0.85rem;
  }
  button.tag:hover {
    color: var(--ink);
  }
  button.tag[aria-pressed="true"] {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--accent-ink);
  }
  .cards {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(30rem, 100%), 1fr));
    gap: 1.1rem;
    width: 100%;
    max-width: 92rem;
    margin: 0 auto;
  }
  .gallery > .tags {
    justify-content: center;
  }
  .card {
    --own: var(--muted);
    display: flex;
    flex-direction: column;
    align-items: stretch;
    padding: 0;
    overflow: hidden;
    text-align: left;
    font-weight: inherit;
    background: var(--panel);
    border: 2px solid var(--outline);
    border-radius: var(--radius);
  }
  .card:hover:not(:disabled) {
    border-color: var(--own);
  }
  /* A battle's backdrop: sky in the template's colour, a floor below. */
  .cover {
    display: flex;
    justify-content: center;
    align-items: flex-end;
    height: 240px;
    overflow: hidden;
    background: linear-gradient(color-mix(in srgb, var(--own) 50%, white), color-mix(in srgb, var(--own) 82%, white) 68%, var(--own) 68%);
    border-bottom: 2px solid var(--outline);
  }
  .cover img {
    flex: none;
    width: 640px;
    height: 240px;
    image-rendering: pixelated;
  }
  .about {
    display: flex;
    flex-direction: column;
    gap: 0.55rem;
    padding: 0.9rem 1.1rem 1rem;
  }
  .title {
    font-size: 1.3rem;
    font-weight: 800;
  }
  .counts {
    display: flex;
    flex-wrap: wrap;
    gap: 0.2rem 1.1rem;
    padding-top: 0.55rem;
    border-top: 1px solid var(--rim);
    color: var(--muted);
    font-size: 0.85rem;
  }
  .counts b {
    color: var(--ink);
    font-size: 1rem;
  }

  /* ---- one template */
  .open {
    --own: var(--muted);
    display: grid;
    grid-template: auto minmax(0, 1fr) / minmax(0, 1fr) 19rem;
    height: 100%;
    min-height: 0;
  }
  header {
    grid-column: 1 / -1;
    position: relative;
    display: flex;
    align-items: center;
    gap: 0.9rem;
    min-height: 4.5rem;
    box-sizing: border-box;
    padding: 0.7rem 1.25rem;
    overflow: hidden;
    background: linear-gradient(90deg, var(--panel) 45%, color-mix(in srgb, var(--own) 55%, var(--panel)));
    border-bottom: 2px solid var(--outline);
  }
  header h2 {
    font-size: 1.35rem;
    white-space: nowrap;
  }
  header > :global(*) {
    z-index: 1;
  }
  header .tags {
    margin-right: 21rem;
  }
  .band {
    position: absolute;
    right: 0.5rem;
    top: -14px;
    width: 320px;
    height: 120px;
    z-index: 0;
    image-rendering: pixelated;
  }
  .main {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }
  .main .sec-tabs {
    padding: 0.2rem 1.25rem 0;
    background: var(--panel);
  }
  .count {
    color: var(--muted);
    font-size: 0.78rem;
    font-weight: 600;
  }
  .bar {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.9rem;
    padding: 0.8rem 1.25rem;
  }
  .bar input[type="search"] {
    width: 16rem;
  }
  .list {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 0 1.25rem 1.25rem;
  }
  .tiles {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(8.2rem, 1fr));
    gap: 0.6rem;
  }
  .tiles.wide {
    grid-template-columns: repeat(auto-fill, minmax(min(23rem, 100%), 1fr));
  }
  .tile {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 0.25rem;
    min-width: 0;
    padding: 0.7rem 0.4rem 0.6rem;
    background: var(--panel);
    border: 2px solid var(--rim);
    border-radius: var(--radius);
    box-shadow: none;
    font-weight: inherit;
  }
  .tile:hover:not(:disabled, [aria-pressed="true"]) {
    border-color: var(--muted);
  }
  .tile[aria-pressed="true"] {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 9%, var(--panel));
  }
  .tile[aria-pressed="true"]::after {
    content: "";
    position: absolute;
    top: 0.55rem;
    right: 0.6rem;
    width: 0.35rem;
    height: 0.7rem;
    border: solid var(--accent);
    border-width: 0 3px 3px 0;
    transform: rotate(45deg);
  }
  .tile:disabled {
    opacity: 1;
  }
  .here :is(.mon, .types, .arrow, .type) {
    opacity: 0.45;
  }
  .no {
    position: absolute;
    top: 0.4rem;
    left: 0.6rem;
    color: var(--muted);
    font-size: 0.75rem;
  }
  .name {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .tile .name {
    font-weight: 600;
  }
  .tile .name.small {
    font-weight: 400;
  }
  .types {
    display: flex;
    gap: 0.2rem;
    min-height: 16px;
  }
  .type {
    display: block;
    height: 16px;
    image-rendering: pixelated;
  }
  .type.own {
    box-sizing: border-box;
    width: 32px;
    height: 12px;
    margin: 2px 0;
    border-radius: 1px;
    background: #d977b4;
    color: #fff;
    font-size: 0.56rem;
    font-weight: 700;
    line-height: 12px;
    text-align: center;
    text-transform: uppercase;
  }
  .mon {
    display: block;
    flex: none;
    width: 64px;
    height: 64px;
    image-rendering: pixelated;
    object-fit: contain;
  }
  .mon.half {
    width: 32px;
    height: 32px;
  }
  .icon {
    display: block;
    width: 32px;
    height: 32px;
    transform: scale(2);
    transform-origin: 0 0;
  }
  .half .icon {
    transform: none;
  }
  .tile.form {
    flex-direction: row;
    gap: 0.5rem;
    padding: 0.4rem 0.7rem;
    text-align: left;
  }
  .into {
    display: flex;
    align-items: center;
  }
  .into .mon + .mon {
    margin-left: -12px;
  }
  .arrow {
    flex: none;
    width: 0.45rem;
    height: 0.45rem;
    border: solid var(--muted);
    border-width: 2px 2px 0 0;
    transform: rotate(45deg);
  }
  .words {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-width: 0;
  }
  .badge {
    padding: 0.05rem 0.45rem;
    border-radius: 999px;
    background: var(--panel-3);
    color: var(--muted);
    font-size: 0.72rem;
    font-weight: 600;
    white-space: nowrap;
  }
  .badge.warn {
    background: color-mix(in srgb, var(--gold) 22%, var(--panel));
    color: var(--ink);
  }
  .rows {
    display: flex;
    flex-direction: column;
    background: var(--panel);
    border: 2px solid var(--rim);
    border-radius: var(--radius);
  }
  .row {
    display: grid;
    align-items: center;
    gap: 0.9rem;
    min-height: 2.7rem;
    padding: 0.2rem 0.9rem;
    border-bottom: 1px solid var(--rim);
  }
  .row:last-child {
    border-bottom: none;
  }
  .row.moves {
    grid-template-columns: auto 10.5rem 3.4rem 2.8rem 2.4rem 1.6rem minmax(0, 1fr) auto;
  }
  .row.abilities {
    grid-template-columns: auto 10.5rem minmax(0, 1fr) auto;
  }
  .row.items {
    grid-template-columns: auto 32px 10.5rem minmax(0, 1fr) auto;
  }
  .row:hover {
    background: var(--panel-2);
  }
  .row.on {
    background: color-mix(in srgb, var(--accent) 9%, var(--panel));
  }
  .num {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  .row.head {
    position: sticky;
    top: 0;
    z-index: 1;
    min-height: 2rem;
    background: var(--panel-2);
    color: var(--muted);
    font-size: 0.78rem;
    font-weight: 600;
  }
  .row.head .text {
    font-size: inherit;
  }
  .box {
    width: 13px;
  }
  .text {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 0.85rem;
  }
  .none {
    padding: 1rem 0;
  }

  /* ---- what is picked */
  aside {
    display: flex;
    flex-direction: column;
    min-height: 0;
    padding: 1rem 1.1rem;
    gap: 0.8rem;
    background: var(--panel);
    border-left: 2px solid var(--outline);
  }
  .picks {
    display: flex;
    flex-direction: column;
    gap: 0.9rem;
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }
  .what {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    margin-bottom: 0.25rem;
  }
  .clear {
    padding: 0.1rem 0.5rem;
    font-size: 0.75rem;
  }
  .party {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 2px;
  }
  .out {
    padding: 0;
    width: 36px;
    height: 36px;
    display: grid;
    place-items: center;
    background: none;
    border: 1px solid transparent;
    box-shadow: none;
  }
  .out:hover {
    border-color: var(--bad);
  }
  .conflict {
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
    margin: 0.3rem 0 0.5rem;
  }
  .options {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    padding-top: 0.8rem;
    border-top: 1px solid var(--rim);
    font-size: 0.88rem;
  }
  .options .primary {
    margin-top: 0.3rem;
    padding: 0.7rem;
    font-size: 1rem;
  }
  .check {
    display: flex;
    align-items: center;
    gap: 0.45rem;
  }
  @media (max-width: 1150px) {
    .row.moves,
    .row.abilities,
    .row.items {
      grid-template-columns: auto auto minmax(0, 1fr) auto;
    }
    .row .num,
    .row .text {
      display: none;
    }
    .open {
      grid-template-columns: minmax(0, 1fr) 15rem;
    }
  }
  .go {
    display: flex;
    align-items: center;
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
