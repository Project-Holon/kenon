<script lang="ts">
  import { onMount } from "svelte";
  import { asset, changedMembers } from "../lib/backend";
  import { once, debounced } from "morphe/cache.svelte";
  import { play } from "../lib/sfx";
  import VirtualList from "../lib/VirtualList.svelte";
  import Thumb from "../lib/Thumb.svelte";
  import { copyText, guarded, openInFiles, saveAssets, savePng } from "../lib/exporter";
  import { openMenu, toast } from "morphe/menu.svelte";
  import { SEASONS, placesOf, setLabel, setTitle, short, textureSets, type Texture, type TextureSet } from "../lib/textureSets";
  import TextureEditor from "./TextureEditor.svelte";
  import TextureMap from "./TextureMap.svelte";

  // The 3D textures of an archive: the overworld's ground, buildings,
  // trees and characters are 3D, and these textures are their look.
  let {
    archive,
    title = "",
    readOnly = true,
    version = 0,
    onSaved = () => {},
  }: {
    archive: number;
    title?: string;
    readOnly?: boolean;
    /// Changes after a save or a revert: the pictures are read again.
    version?: number;
    onSaved?: () => void;
  } = $props();

  // Archives whose sets are drawn on a map.
  const MAPS = [14, 70, 176, 177];

  let sets = $state.raw<TextureSet[]>([]);
  let current = $state<number | null>(null);
  let textures = $state.raw<Texture[]>([]);
  // The texture in the editor. The map view also opens those of other
  // archives.
  let big = $state.raw<{ arc: number; set: number; texture: Texture } | null>(null);
  let filter = $state("");
  let error = $state<string | null>(null);
  let ready = $state(false);

  let onMap = $state(false);
  let zone = $state(0);
  let tile = $state<[number, number] | null>(null);

  $effect(() => {
    void version;
    textureSets(archive)
      .then((s) => (sets = s))
      .catch((e) => (error = String(e)));
  });
  onMount(async () => {
    try {
      sets = await textureSets(archive);
      const first = rows[0]?.[0];
      ready = true;
      if (first) await open(first.index, false);
    } catch (e) {
      error = String(e);
    }
  });

  // One row for a set and its other seasons.
  const byIndex = $derived(new Map(sets.map((s) => [s.index, s])));
  const seasonsOf = $derived.by(() => {
    const out = new Map<number, TextureSet[]>();
    for (const s of sets) out.set(s.family, [...(out.get(s.family) ?? []), s]);
    return out;
  });
  const query = debounced(() => filter);
  /// A row's name. A search shows the places it found first.
  function rowTitle(s: TextureSet, search: string): string {
    const q = search.trim().toLowerCase();
    const hits = q ? s.maps.filter((m) => m.name.toLowerCase().includes(q)).map((m) => m.name) : [];
    return hits.length ? short([...new Set([...hits, ...placesOf(s)])], hits.length > 1 ? 3 : 2) : setTitle(s);
  }
  const rows = $derived.by(() => {
    const q = query.value.trim().toLowerCase();
    // Sets no map uses come last.
    const known = (f: TextureSet[]) => f.some((s) => s.maps.length || s.what);
    const all = [...seasonsOf.values()].sort((a, b) => Number(known(b)) - Number(known(a)));
    if (!q) return all;
    return all.filter((f) => f.some((s) => String(s.index) === q || s.what.toLowerCase().includes(q) || s.maps.some((m) => `${m.name} ${m.place}`.toLowerCase().includes(q))));
  });
  const set = $derived(current === null ? undefined : byIndex.get(current));
  const family = $derived(set ? (seasonsOf.get(set.family) ?? []) : []);
  const hasMap = $derived(MAPS.includes(archive) && !!set?.maps.length);
  const numbers = (f: TextureSet[]) => (f.length > 1 ? `sets ${f[0].index} to ${f[f.length - 1].index}` : `set ${f[0].index}`);

  // The sets the mod changes.
  let changed = $state<Set<number>>(new Set());
  $effect(() => {
    void version;
    changedMembers(archive)
      .then((c) => (changed = new Set(c)))
      .catch(() => {});
  });

  // Unsaved edits in the editor, and what the user asked for meanwhile.
  let dirty = $state(false);
  let pending = $state<(() => void) | null>(null);
  function guard(run: () => void) {
    if (!dirty) return run();
    pending = run;
    play("select");
  }
  function drop() {
    const run = pending;
    pending = null;
    dirty = false;
    run?.();
  }
  function close() {
    big = null;
    dirty = false;
    play("cancel");
  }

  const list = (arc: number, index: number): Promise<Texture[]> =>
    once(`textures/${arc}:${index}`, () => fetch(asset(`textures/${arc}:${index}`)).then((r) => r.json()));

  async function open(index: number, sound = true) {
    if (sound) play("select");
    current = index;
    big = null;
    textures = [];
    error = null;
    const maps = byIndex.get(index)?.maps ?? (await textureSets(archive)).find((s) => s.index === index)?.maps ?? [];
    // A search for a map shows that map.
    const q = filter.trim().toLowerCase();
    const hits = q ? maps.filter((m) => m.name.toLowerCase().includes(q)) : [];
    const good = hits.length ? hits : maps;
    if (!good.some((m) => m.zone === zone)) {
      zone = good[0]?.zone ?? 0;
      tile = null;
    }
    try {
      const next = await list(archive, index);
      // A later click may have moved on while this one loaded.
      if (current === index) textures = next;
    } catch (e) {
      if (current === index) error = String(e);
    }
  }
  /// The same season of another place, when it has one.
  const openRow = (f: TextureSet[]) => open((f.find((s) => s.season === set?.season) ?? f[0]).index);

  function edit(arc: number, index: number, texture: Texture) {
    big = { arc, set: index, texture };
    play("decide");
  }

  const pathOf = (index: number, t: Texture) => `texture/${archive}:${index}/${t.block}/${t.index}`;

  // Every texture of a set into a folder; a repeated name gets its number.
  async function saveSet(index: number) {
    const all = await list(archive, index);
    if (!all.length) return toast("No textures in this set.");
    const seen = new Set<string>();
    await saveAssets(
      all.map((t, i): [string, string] => {
        const name = seen.has(t.name) ? `${t.name} ${i}` : t.name;
        seen.add(t.name);
        return [pathOf(index, t), `${name}.png`];
      }),
    );
  }

  const setMenu = (e: MouseEvent, s: TextureSet) =>
    openMenu(e, [
      { label: "Save all textures of the set", run: guarded(() => saveSet(s.index)) },
      "-",
      { label: "Copy name", run: () => copyText(setLabel(s)) },
      { label: "Open in Files", run: () => openInFiles(archive, s.index) },
    ]);

  const textureMenu = (e: MouseEvent, t: Texture) =>
    current !== null &&
    openMenu(e, [
      { label: "Save texture as PNG", run: guarded(() => savePng(pathOf(current!, t), t.name)) },
      { label: "Save all textures of the set", run: guarded(() => saveSet(current!)) },
      "-",
      { label: "Copy name", run: () => copyText(t.name) },
    ]);
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && big && (pending ? (pending = null) : guard(close))} />

<div class="textures" class:editing={!!big}>
  {#if !big}
    <aside class="sets">
      <input
        class="search"
        placeholder={MAPS.includes(archive) ? "Search places" : "Search"}
        aria-label="Search sets"
        bind:value={filter}
        onkeydown={(e) => e.key === "Escape" && filter && ((filter = ""), e.stopPropagation())}
      />
      <VirtualList items={rows} height={52} key={(f) => f[0].index} label="Texture sets">
        {#snippet row(f)}
          {@const s = f[0]}
          <button class="row-item" aria-current={!!set && f.includes(set)} title={placesOf(s).join(", ")} onclick={() => openRow(f)} oncontextmenu={(e) => setMenu(e, s)}>
            {#if s.sample}<span class="mini"><Thumb src={asset(`texture/${archive}:${s.index}/${s.sample[0]}/${s.sample[1]}`, version)} /></span>{/if}
            <span class="label">
              {rowTitle(s, query.value)}
              <small class="muted">{s.textures} texture{s.textures === 1 ? "" : "s"}, {numbers(f)}</small>
            </span>
            {#if f.some((x) => changed.has(x.index))}<span class="tag">changed</span>{/if}
          </button>
        {/snippet}
        {#snippet empty()}
          <p class="muted pad">{error ?? (ready ? "Nothing matches." : "Loading...")}</p>
        {/snippet}
      </VirtualList>
    </aside>
  {/if}

  <section class="body">
    {#if pending}
      <div class="unsaved window" role="alert">
        <span>This texture has unsaved edits.</span>
        <button class="primary" onclick={() => (pending = null)}>Keep editing</button>
        <button onclick={drop}>Discard</button>
      </div>
    {/if}
    {#if big}
      {#key `${big.arc}/${big.set}/${big.texture.block}/${big.texture.index}`}
        <TextureEditor m={[big.arc, big.set]} block={big.texture.block} index={big.texture.index} {readOnly} bind:dirty {onSaved} onClose={() => guard(close)} />
      {/key}
    {:else}
      <div class="head">
        <h2 class="title" title={set ? placesOf(set).join(", ") : ""}>{set ? rowTitle(set, query.value) : title}</h2>
        {#if family.length > 1}
          <div class="group" role="radiogroup" aria-label="Season">
            {#each family as f}
              <button class:primary={f.index === current} aria-pressed={f.index === current} onclick={() => open(f.index)}>{SEASONS[f.season ?? 0]}{changed.has(f.index) ? " *" : ""}</button>
            {/each}
          </div>
        {/if}
        {#if hasMap}
          <div class="group right" role="radiogroup" aria-label="Show">
            <button class:primary={!onMap} aria-pressed={!onMap} onclick={() => ((onMap = false), play("select"))}>Textures</button>
            <button class:primary={onMap} aria-pressed={onMap} onclick={() => ((onMap = true), play("select"))}>Pick on the map</button>
          </div>
        {/if}
      </div>
      {#if onMap && hasMap && set}
        <TextureMap maps={set.maps} bind:zone bind:tile season={set.season ?? 0} {version} onPick={edit} />
      {:else}
        <div class="grid">
          {#each textures as t (`${t.block}/${t.index}`)}
            <button class="tile window" onclick={() => edit(archive, current!, t)} oncontextmenu={(e) => textureMenu(e, t)} title="{t.name}, {t.width}x{t.height}, {t.format}">
              <span class="pic"><Thumb src={asset(pathOf(current!, t), version)} /></span>
              <span class="name">{t.name}</span>
            </button>
          {:else}
            <p class="muted pad">{error ?? ""}</p>
          {/each}
        </div>
      {/if}
    {/if}
  </section>
</div>

<style>
  .textures {
    display: grid;
    grid-template-columns: 17rem minmax(0, 1fr);
    height: 100%;
  }
  .textures.editing {
    grid-template-columns: minmax(0, 1fr);
  }
  .sets {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    padding: 0.75rem 0.5rem;
    min-height: 0;
    border-right: 2px solid var(--outline);
  }
  .sets .search {
    width: 100%;
  }
  .sets :global(.row-item) {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }
  .mini {
    flex: none;
    width: 36px;
    height: 36px;
    display: grid;
    place-items: center;
  }
  .mini :global(img) {
    max-width: 36px;
    max-height: 36px;
    object-fit: contain;
  }
  .label {
    flex: 1;
  }
  .label,
  .label small {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .label small {
    display: block;
    font-weight: 400;
    font-size: 0.8rem;
  }
  .body {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }
  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem 1rem;
    padding: 0.75rem 1rem;
    border-bottom: 2px solid var(--outline);
  }
  .title {
    margin: 0;
    font-size: 1.1rem;
  }
  .group {
    display: flex;
    gap: 0.25rem;
  }
  .group.right {
    margin-left: auto;
  }
  .unsaved {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.75rem;
    margin: 0.6rem 0.9rem;
    padding: 0.5rem 0.75rem;
  }
  .grid {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overflow-x: hidden;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(10.5rem, 1fr));
    align-content: start;
    gap: 0.5rem;
    padding: 1rem;
  }
  .tile {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 0.3rem;
    padding: 0.5rem;
  }
  .pic {
    width: 144px;
    height: 144px;
    display: grid;
    place-items: center;
    background: repeating-conic-gradient(var(--stage-check) 0 25%, var(--stage) 0 50%) 0 0 / 12px 12px;
    border-radius: 4px;
  }
  .pic :global(img) {
    width: 144px;
    height: 144px;
    object-fit: contain;
    image-rendering: pixelated;
  }
  .name {
    font-size: 0.8rem;
    font-weight: 500;
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pad {
    padding: 1rem;
  }
</style>
