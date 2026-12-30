<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { toast } from "morphe/menu.svelte";
  import { play } from "./sfx";
  import { ground, sentence, type Before, type Outcome } from "./terrainEdit.svelte";

  // Changes the ground itself: its model together with its tiles.
  let {
    zone,
    name,
    sel,
    picking,
    onpick,
    ondone,
  }: {
    zone: number;
    name: string;
    sel: { x: number; z: number; w: number; h: number };
    picking: boolean;
    /// Asks the map for a click on a tile.
    onpick: (f: (p: { x: number; z: number }) => void) => void;
    ondone: (before: Before[]) => Promise<void>;
  } = $props();

  let busy = $state(false);
  let error = $state<string | null>(null);
  let shared = $state<Outcome | null>(null);

  // Where the paste goes, or the selected tiles when nothing is copied.
  const clip = $derived(ground.clip);
  $effect(() => {
    const area = { zone, x: sel.x, z: sel.z, w: Math.max(sel.w, clip?.w ?? 1), h: Math.max(sel.h, clip?.h ?? 1) };
    error = null;
    let live = true;
    const t = setTimeout(() => {
      invoke<Outcome>("terrain_shared", area)
        .then((o) => live && (shared = o))
        .catch(() => live && (shared = null));
    }, 200);
    return () => {
      live = false;
      clearTimeout(t);
    };
  });

  async function run(what: () => Promise<Outcome>) {
    busy = true;
    error = null;
    try {
      const out = await what();
      if (out.skipped) toast(out.skipped === 1 ? "1 tile has no single surface and stays as it is" : `${out.skipped} tiles have no single surface and stay as they are`);
      await ondone(out.before);
    } catch (e) {
      error = sentence(e);
    } finally {
      busy = false;
    }
  }

  function copy() {
    ground.clip = { zone, name, ...sel };
    play("select");
  }

  function paste() {
    const c = ground.clip;
    if (!c) return;
    run(() => invoke("terrain_copy", { copy: { fromZone: c.zone, x: c.x, z: c.z, w: c.w, h: c.h, zone, toX: sel.x, toZ: sel.z, up: ground.up } }));
  }

  function paint() {
    const area = { ...sel };
    onpick(async (p) => {
      const tiles: [number, number][] = [];
      for (let z = area.z; z < area.z + area.h; z++) for (let x = area.x; x < area.x + area.w; x++) tiles.push([x, z]);
      await run(() => invoke("terrain_paint", { zone, sample: [p.x, p.z], tiles, kindToo: ground.kindToo }));
    });
  }
</script>

<section>
  <h3>Ground</h3>
  <div class="row">
    <button disabled={busy} onclick={copy} title="Copy the ground model and tiles in the selection">Copy ground</button>
    <button disabled={busy || !clip} onclick={paste} title="Paste with its top left corner on the selection's">Paste ground here</button>
  </div>
  {#if clip}
    <p class="muted small">Copied: {clip.w} x {clip.h} tiles from {clip.name}.</p>
    <label class="up"><span>Raise by (tiles)</span><input type="number" step="0.5" value={ground.up} onchange={(e) => (ground.up = Number(e.currentTarget.value) || 0)} /></label>
  {/if}
  <div class="row">
    <button class:primary={picking} disabled={busy} onclick={paint} title="Then click a tile that has the ground you want">Paint ground...</button>
  </div>
  <label class="check"><input type="checkbox" bind:checked={ground.kindToo} />Paint the tile kind too</label>
  {#if busy}<p class="muted small">Working...</p>{/if}
  {#if error}<p class="bad" role="alert">{error}</p>{/if}
  {#if shared?.also.length}
    <p class="muted small">This part of the map is also used by {shared.also.slice(0, 4).join(", ")}{shared.also.length > 4 ? ` and ${shared.also.length - 4} more` : ""}. Changes show there too.</p>
  {/if}
  {#if shared?.repeats}<p class="muted small">This part appears more than once on this map. Every copy changes.</p>{/if}
</section>

<style>
  section {
    display: grid;
    gap: 0.5rem;
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
  }
  h3,
  p {
    margin: 0;
  }
  .up {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }
  .up input {
    width: 5rem;
  }
  .check {
    display: flex;
    align-items: center;
    gap: 0.4rem;
  }
</style>
