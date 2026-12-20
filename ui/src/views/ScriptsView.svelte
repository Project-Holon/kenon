<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { once } from "morphe/cache.svelte";
  import { play } from "../lib/sfx";
  import { drafts, type ScriptFile } from "../lib/script/doc.svelte";
  import ScriptEditor from "./ScriptEditor.svelte";

  // Every script file of the game: one per map, and the shared ones that
  // every map can run.
  let { readOnly, version, start, onSaved }: { readOnly: boolean; version: number; start?: number; onSaved: () => void } = $props();

  let files = $state.raw<ScriptFile[]>([]);
  let places = $state.raw<Map<number, string>>(new Map());
  let error = $state("");
  // svelte-ignore state_referenced_locally
  let current = $state<number | null>(start ?? null);
  let query = $state("");
  // The part to open on, when another script led here.
  let part = $state<string | null>(null);

  $effect(() => {
    void version;
    Promise.all([invoke<ScriptFile[]>("script_files"), once("zone-names", () => invoke<{ id: number; name: string }[]>("zones"))])
      .then(([f, z]) => {
        files = f;
        places = new Map(z.map((x) => [x.id, x.name]));
        current ??= f[0]?.file ?? null;
      })
      .catch((e) => (error = String(e)));
  });

  function name(f: ScriptFile): string {
    if (f.shared.length) return f.name ?? `Shared scripts ${f.shared[0][0]}`;
    const named = [...new Set(f.zones.map((z) => places.get(z) ?? `Map ${z}`))];
    return named.slice(0, 2).join(", ") + (named.length > 2 ? ` and ${named.length - 2} more` : "");
  }
  const detail = (f: ScriptFile) =>
    f.shared.length
      ? f.shared.map(([a, b]) => (a === b ? `${a}` : `${a} to ${b}`)).join(", ")
      : `${f.zones.length === 1 ? "Map" : "Maps"} ${f.zones.slice(0, 4).join(", ")}${f.zones.length > 4 ? "..." : ""}`;
  const rows = $derived(files.map((f) => ({ f, name: name(f), detail: detail(f) })));
  const shown = $derived.by(() => {
    const q = query.trim().toLowerCase();
    if (!q) return rows;
    return rows.filter((r) => r.name.toLowerCase().includes(q) || r.f.zones.includes(Number(q)) || r.f.shared.some(([a, b]) => Number(q) >= a && Number(q) <= b));
  });
  const open = $derived(rows.find((r) => r.f.file === current));
</script>

<div class="view">
  <div class="files">
    <input class="search" placeholder="Search maps or script numbers" aria-label="Search" bind:value={query} />
    <div class="rows">
      {#each shown as r, i (r.f.file)}
        {#if i === 0 || (r.f.shared.length > 0) !== (shown[i - 1].f.shared.length > 0)}
          <h4>{r.f.shared.length ? "Shared by every map" : "Maps"}</h4>
        {/if}
        <button class="row" aria-current={r.f.file === current} onclick={() => ((part = null), (current = r.f.file), play("select"))}>
          <span>{r.name}{#if r.f.changed || drafts.has(r.f.file)}<i title={drafts.has(r.f.file) ? "Unsaved" : "Changed by this project"}></i>{/if}</span>
          <small>{r.detail}</small>
        </button>
      {:else}
        <p class="muted">{error || (files.length ? "Nothing found" : "Loading...")}</p>
      {/each}
    </div>
  </div>
  <div class="main">
    {#if open}
      {#key open.f.file}
        <ScriptEditor
          file={open.f.file}
          start={part}
          title={open.name}
          names={new Map(rows.map((r) => [r.f.file, r.name]))}
          {readOnly}
          {onSaved}
          onGo={(file, to) => {
            part = to;
            current = file;
          }}
        />
      {/key}
    {/if}
  </div>
</div>

<style>
  .view {
    display: grid;
    grid-template-columns: 14rem minmax(0, 1fr);
    height: 100%;
    min-height: 0;
  }
  .files {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    min-height: 0;
    padding: 0.6rem;
    border-right: 1px solid var(--rim);
  }
  .rows {
    overflow-y: auto;
    min-height: 0;
  }
  .main {
    min-width: 0;
    min-height: 0;
  }
  h4 {
    margin: 0.5rem 0.4rem 0.2rem;
    font-size: 0.72rem;
    text-transform: uppercase;
    letter-spacing: 0.07em;
    color: var(--faint);
  }
  .row {
    display: block;
    width: 100%;
    padding: 0.25rem 0.5rem;
    border: none;
    box-shadow: none;
    background: none;
    color: var(--ink);
    text-align: left;
  }
  .row:hover {
    background: var(--panel-2);
  }
  .row[aria-current="true"] {
    background: var(--accent);
    color: var(--accent-ink);
  }
  .row span {
    display: block;
  }
  .row small {
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .row small {
    opacity: 0.7;
  }
  i {
    display: inline-block;
    width: 7px;
    height: 7px;
    margin-left: 0.4rem;
    border-radius: 50%;
    background: var(--gold);
  }
  .muted {
    color: var(--muted);
    padding: 0.4rem;
  }
</style>
