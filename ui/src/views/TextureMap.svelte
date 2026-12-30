<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { untrack } from "svelte";
  import { asset } from "../lib/backend";
  import { play } from "../lib/sfx";
  import Thumb from "../lib/Thumb.svelte";
  import type { Texture, TextureSet } from "../lib/textureSets";

  // A map from above and as the game shows it: a click on the game view
  // finds the texture there, whatever set it is in.
  let {
    maps,
    zone = $bindable(),
    season,
    tile = $bindable(null),
    version = 0,
    onPick,
  }: {
    maps: TextureSet["maps"];
    zone: number;
    season: number;
    /// The tile the game view looks at.
    tile?: [number, number] | null;
    version?: number;
    onPick: (arc: number, set: number, texture: Texture) => void;
  } = $props();

  interface Found {
    arc: number;
    set: number;
    texture: Texture;
  }
  const SIZE = [640, 480];

  let size = $state<{ width: number; height: number } | null>(null);
  let found = $state<Found[]>([]);
  let mark = $state<[number, number] | null>(null);
  let note = $state("");
  let asked = 0;

  $effect(() => {
    const z = zone;
    void season;
    found = [];
    mark = null;
    note = "";
    fetch(asset(`maprender/${z}/info?px=4`))
      .then((r) => r.json())
      .then((i) => {
        if (z !== zone) return;
        size = { width: i.width, height: i.height };
        const at = untrack(() => tile);
        if (!at || at[0] >= i.width || at[1] >= i.height) return middle(z, i.width, i.height);
      })
      .catch((e) => (note = String(e)));
  });

  // The middle of what the map draws: a room fills a corner of its map.
  async function middle(z: number, width: number, height: number) {
    const picture = await fetch(asset(`maprender/${z}?px=4`)).then((r) => r.blob()).then(createImageBitmap);
    const canvas = new OffscreenCanvas(width, height);
    const ctx = canvas.getContext("2d", { willReadFrequently: true })!;
    ctx.drawImage(picture, 0, 0, width, height);
    const px = ctx.getImageData(0, 0, width, height).data;
    let [x0, y0, x1, y1] = [width, height, 0, 0];
    for (let i = 0; i < width * height; i++) {
      if (px[i * 4 + 3] < 128 || px[i * 4] + px[i * 4 + 1] + px[i * 4 + 2] < 60) continue;
      const [x, y] = [i % width, Math.floor(i / width)];
      [x0, y0, x1, y1] = [Math.min(x0, x), Math.min(y0, y), Math.max(x1, x), Math.max(y1, y)];
    }
    if (z !== zone) return;
    tile = x0 > x1 ? [width >> 1, height >> 1] : [(x0 + x1) >> 1, (y0 + y1) >> 1];
  }

  const above = $derived(asset(`maprender/${zone}?px=8&ss=1&season=${season}`, version));
  const view = $derived(tile ? asset(`maprender/${zone}?view=camera&x=${tile[0]}&z=${tile[1]}&w=${SIZE[0]}&h=${SIZE[1]}&season=${season}&people=0&weather=0&fog=0`, version) : "");

  /// Where on a picture a click is, 0 to 1.
  function spot(e: MouseEvent): [number, number] {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    return [(e.clientX - r.left) / r.width, (e.clientY - r.top) / r.height];
  }
  function look(e: MouseEvent) {
    if (!size) return;
    const [x, y] = spot(e);
    go(Math.floor(x * size.width), Math.floor(y * size.height));
    play("select");
  }
  function go(x: number, z: number) {
    if (!size) return;
    tile = [Math.max(0, Math.min(size.width - 1, x)), Math.max(0, Math.min(size.height - 1, z))];
    found = [];
    mark = null;
    note = "";
  }
  function step(e: KeyboardEvent) {
    const by = { ArrowLeft: [-3, 0], ArrowRight: [3, 0], ArrowUp: [0, -3], ArrowDown: [0, 3] }[e.key];
    if (!by || !tile) return;
    e.preventDefault();
    go(tile[0] + by[0], tile[1] + by[1]);
  }

  async function pick(e: MouseEvent) {
    // The keyboard has no place to point at.
    if (!tile || e.detail === 0) return;
    const at = spot(e);
    const mine = ++asked;
    mark = at;
    note = "";
    try {
      const pixel = [Math.min(SIZE[0] - 1, Math.floor(at[0] * SIZE[0])), Math.min(SIZE[1] - 1, Math.floor(at[1] * SIZE[1]))];
      const hits = await invoke<{ arc: number; set: number; name: string }[]>("texture_at", { zone, season, tile, size: SIZE, pixel });
      const out: Found[] = [];
      for (const h of hits) {
        const list: Texture[] = await fetch(asset(`textures/${h.arc}:${h.set}`, version)).then((r) => r.json());
        const texture = list.find((t) => t.name === h.name);
        if (texture) out.push({ arc: h.arc, set: h.set, texture });
      }
      if (mine !== asked) return;
      found = out;
      if (out.length === 1) onPick(out[0].arc, out[0].set, out[0].texture);
      else play("select");
      if (!out.length) note = "No texture there. Parts with only a color are edited under 3D models.";
    } catch (err) {
      if (mine === asked) note = String(err);
    }
  }
</script>

<div class="map">
  <div class="part">
    {#if maps.length > 1}
      <select bind:value={zone} aria-label="Map">
        {#each maps as m}<option value={m.zone}>{m.name}</option>{/each}
      </select>
    {:else}
      <strong class="one">{maps[0]?.name}</strong>
    {/if}
    <button class="picture" onclick={look} onkeydown={step} aria-label="Map from above. Arrow keys move the view.">
      <img class="px" src={above} alt="" draggable="false" />
      {#if size && tile}
        <span class="here" style="left: {((tile[0] + 0.5) / size.width) * 100}%; top: {((tile[1] + 0.5) / size.height) * 100}%"></span>
      {/if}
    </button>
    <span class="muted hint">Click a spot to look at it in the game view.</span>
  </div>
  <div class="part view">
    <strong class="one">Game view</strong>
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
    <div class="picture game">
      {#if view}<img src={view} alt="Game view" draggable="false" onclick={pick} />{/if}
      {#if mark}<span class="here" style="left: {mark[0] * 100}%; top: {mark[1] * 100}%"></span>{/if}
    </div>
    <span class="muted hint">Click the ground, a wall or a tree to edit its texture.</span>
    {#if note}<p class="muted">{note}</p>{/if}
    {#if found.length > 1}
      <span>Textures at that spot, the front one first:</span>
      <div class="found">
        {#each found as f}
          <button onclick={() => onPick(f.arc, f.set, f.texture)}>
            <span class="pic"><Thumb src={asset(`texture/${f.arc}:${f.set}/${f.texture.block}/${f.texture.index}`, version)} /></span>
            {f.texture.name}
          </button>
        {/each}
      </div>
    {/if}
  </div>
</div>

<style>
  .map {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: grid;
    grid-template-columns: minmax(0, 2fr) minmax(0, 3fr);
    align-content: start;
    gap: 1rem;
    padding: 1rem;
  }
  .part {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 0.5rem;
    min-width: 0;
  }
  .part select {
    max-width: 100%;
  }
  .one {
    display: flex;
    align-items: center;
    min-height: 2.1rem;
  }
  .picture {
    position: relative;
    display: block;
    max-width: 100%;
    padding: 0;
    border: 2px solid var(--outline);
    border-radius: 6px;
    box-shadow: none;
    overflow: hidden;
    background: var(--stage);
  }
  .picture img {
    display: block;
    max-width: 100%;
    max-height: 62vh;
    cursor: crosshair;
  }
  .here {
    position: absolute;
    width: 18px;
    height: 18px;
    transform: translate(-50%, -50%);
    border: 2px solid #fff;
    outline: 2px solid #10141c;
    border-radius: 50%;
    pointer-events: none;
  }
  .found {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
  }
  .found button {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }
  .pic :global(img) {
    display: block;
    width: 40px;
    height: 40px;
    object-fit: contain;
    image-rendering: pixelated;
  }
  .hint {
    font-size: 0.85rem;
  }
  p {
    margin: 0;
  }
</style>
