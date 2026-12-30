<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { open as pickFile } from "@tauri-apps/plugin-dialog";
  import { play } from "../lib/sfx";
  import { Pan } from "../lib/pan.svelte";
  import { guarded, savePng } from "../lib/exporter";
  import type { Ref } from "../lib/backend";
  import { SEASONS, placesOf, setLabel, setTitle, short, textureSets, type TextureSet } from "../lib/textureSets";

  // One 3D texture: its pixels and the colors of its palette
  // (core/src/texedit.rs). The tools are those of PixelEditor.
  let {
    m,
    block,
    index,
    readOnly,
    dirty = $bindable(false),
    onSaved,
    onClose,
  }: {
    m: Ref;
    block: number;
    index: number;
    readOnly: boolean;
    /// True while there are edits not yet saved.
    dirty?: boolean;
    onSaved: () => void;
    onClose: () => void;
  } = $props();

  interface Palette {
    index: number;
    name: string;
    colors: number[];
    /// Per color, the other textures of the set that show it.
    users: string[][];
  }
  interface TextureData {
    name: string;
    width: number;
    height: number;
    format: string;
    color0: boolean;
    pixels: number[];
    palettes: Palette[];
    source: "model" | "name" | "guess";
    samePixels: string[];
    animated: boolean;
    changed: boolean;
    /// The mod added it, so there is no game version of it.
    own: boolean;
  }
  /// Other textures of a set that a save or a revert changes too.
  interface Effect {
    set: number;
    textures: string[];
  }
  interface TextureImport {
    pixels: number[];
    colors: number[];
    nearest: number;
    scaled: boolean;
  }
  type Tool = "pencil" | "fill" | "picker";
  type Snap = { pixels: number[]; colors: number[][] };

  const FORMATS: Record<string, string> = {
    pal4: "4 colors",
    pal16: "16 colors",
    pal256: "256 colors",
    a3i5: "32 colors, 8 opacity levels",
    a5i3: "8 colors, 32 opacity levels",
    direct: "direct color",
    compressed: "4x4 compressed",
  };

  let data = $state<TextureData | null>(null);
  let pixels = $state<number[]>([]);
  // The colors of every palette the texture is drawn with.
  let colors = $state<number[][]>([]);
  let shown = $state(0);
  let color = $state(1);
  // The brush of a texture without a palette to pick from.
  let brush = $state("#ff0000");
  let brushClear = $state(false);
  let opacity = $state(0);
  let tool = $state<Tool>("pencil");
  let zoom = $state(4);
  let maxZoom = $state(16);
  let error = $state<string | null>(null);
  let busy = $state(false);
  /// What a revert would change besides, while it asks.
  let reverting = $state<Effect[] | null>(null);
  // What a save changes besides, and the edit that was asked about.
  let effects = $state.raw<Effect[]>([]);
  let effectsFor = $state("");
  let asked = 0;
  let sets = $state.raw<TextureSet[]>([]);
  let canvas = $state<HTMLCanvasElement | null>(null);
  let stage = $state<HTMLDivElement | null>(null);
  // The other sets that hold this texture too, once asked.
  let copies = $state<number[]>([]);
  let everywhere = $state(false);
  let imported = $state<{ path: string; nearest: number; replaced: boolean } | null>(null);
  let undo = $state<Snap[]>([]);
  let redo = $state<Snap[]>([]);
  let stash: Snap | null = null;
  let drawing = false;
  let last = -1;
  let colorEdit = false;
  let manual = false;
  const pan = new Pan();

  // A3I5 and A5I3 keep an opacity beside the color index.
  const alpha = $derived(
    data?.format === "a3i5" ? { shift: 5, mask: 31, max: 7 } : data?.format === "a5i3" ? { shift: 3, mask: 7, max: 31 } : null,
  );
  const indexOf = (v: number) => (alpha ? v & alpha.mask : v);
  // Direct color and compressed textures: every pixel is a color of its
  // own, 5 bits a channel, with the top bit for solid.
  const direct = $derived(data?.format === "direct" || data?.format === "compressed");
  const up = (n: number) => Math.floor(((n & 31) * 255) / 31);
  const down5 = (n: number) => Math.round(((n & 255) * 31) / 255);
  const pack = (c: number) => 0x8000 | down5(c >> 16) | (down5(c >> 8) << 5) | (down5(c) << 10);
  const unpack = (v: number) => (up(v) << 16) | (up(v >> 5) << 8) | up(v >> 10);
  const value = $derived(
    direct ? (brushClear ? 0 : pack(parseInt(brush.slice(1), 16))) : alpha ? color | (opacity << alpha.shift) : color,
  );
  // The game draws animation pictures with the map texture's palette.
  const paletteFixed = $derived(m[0] === 70);
  const clear0 = $derived(!!data && data.color0 && !alpha);
  const palette = $derived(colors[shown] ?? []);
  const locked = $derived(data?.format === "compressed");
  const canPaint = $derived(!readOnly && !locked && (direct || palette.length > 0));
  const set = $derived(sets.find((s) => s.index === m[1]));
  const titleOf = (index: number) => setLabel(sets.find((s) => s.index === index)) || `Set ${index}`;

  const pixelsDirty = $derived(!!data && pixels.some((p, i) => p !== data!.pixels[i]));
  const changedColors = $derived(
    data ? colors.map((list, p) => list.flatMap((c, i) => (c === data!.palettes[p].colors[i] ? [] : [i]))) : [],
  );
  $effect(() => {
    dirty = pixelsDirty || changedColors.some((c) => c.length > 0);
  });

  const edit = $derived({
    pixels: pixelsDirty ? pixels : null,
    palettes: changedColors.flatMap((list, p) => (list.length ? [[data!.palettes[p].index, colors[p]] as [number, number[]]] : [])),
  });
  const targets = $derived(everywhere ? copies : []);
  // Which effects go with the edit on screen.
  const editKey = $derived(dirty ? JSON.stringify([edit, everywhere]) : "");

  // What a save changes besides this texture, here and in the copies.
  async function findEffects(): Promise<Effect[]> {
    const key = editKey;
    const mine = ++asked;
    const got = key ? await invoke<Effect[]>("texture_effects", { m, block, index, edit, copies: targets }) : [];
    if (mine === asked) {
      effects = got;
      effectsFor = key;
    }
    return got;
  }
  $effect(() => {
    void editKey;
    const wait = setTimeout(() => untrack(() => findEffects().catch((e) => (error = String(e)))), 250);
    return () => clearTimeout(wait);
  });
  // Copies in short: the other seasons of these places, then other places.
  const copyNames = $derived.by(() => {
    const others = copies.map((c) => sets.find((s) => s.index === c)).filter((s) => !!s);
    const here = others.filter((s) => s.family === set?.family).map((s) => SEASONS[s.season ?? 0].toLowerCase());
    const away = others.filter((s) => s.family !== set?.family).flatMap(placesOf);
    return short([...here, ...new Set(away)], 5);
  });
  // Whether its shared colors can become its own, and why not.
  let ownNote = $state<string | null>(null);
  async function findOwn() {
    if (!shares || readOnly || paletteFixed) return;
    try {
      await invoke("texture_own_colors", { m, block, index, copies: targets, pixels });
      ownNote = null;
    } catch (e) {
      ownNote = String(e);
    }
  }
  $effect(() => {
    void [editKey, shares, everywhere];
    const wait = setTimeout(() => untrack(findOwn), 250);
    return () => clearTimeout(wait);
  });
  const total = (list: Effect[]) => list.reduce((n, f) => n + f.textures.length, 0);
  const usersNow = $derived(data?.palettes[shown]?.users[color] ?? []);
  // Colors its pixels share with other textures of the set.
  const shares = $derived.by(() => {
    const p = data?.palettes.length === 1 ? data.palettes[0] : null;
    if (!p || direct) return false;
    const used = new Set(pixels.map(indexOf));
    return [...used].some((i) => !(clear0 && i === 0) && p.users[i]?.length);
  });
  const names = (list: string[]) =>
    list.length > 8 ? `${list.slice(0, 8).join(", ")} and ${list.length - 8} more` : list.join(", ");

  async function load() {
    error = null;
    try {
      const next = await invoke<TextureData>("texture_data", { m, block, index });
      const first = data === null;
      data = next;
      pixels = next.pixels.slice();
      colors = next.palettes.map((p) => p.colors.slice());
      undo = [];
      redo = [];
      imported = null;
      if (first) {
        color = Math.min(1, Math.max(0, (next.palettes[0]?.colors.length ?? 1) - 1));
        opacity = next.format === "a3i5" ? 7 : next.format === "a5i3" ? 31 : 0;
        if (readOnly) tool = "picker";
        requestAnimationFrame(fit);
      }
      copies = await invoke<number[]>("texture_copies", { m, block, index });
      sets = await textureSets(m[0]);
    } catch (e) {
      error = String(e);
    }
  }
  onMount(load);

  function fit() {
    if (!data || !stage) return;
    const w = stage.clientWidth - 32;
    const h = stage.clientHeight - 32;
    const whole = Math.max(1, Math.min(16, Math.floor(w / data.width), Math.floor(h / data.height)));
    maxZoom = Math.max(16, whole);
    if (!manual) zoom = whole;
  }
  $effect(() => {
    if (!stage) return;
    const el = stage;
    const observer = new ResizeObserver(() => fit());
    observer.observe(el);
    const wheel = (e: WheelEvent) => {
      if (!e.ctrlKey) return;
      e.preventDefault();
      manual = true;
      zoom = Math.max(1, Math.min(maxZoom, zoom + (e.deltaY < 0 ? 1 : -1)));
    };
    el.addEventListener("wheel", wheel, { passive: false });
    return () => {
      observer.disconnect();
      el.removeEventListener("wheel", wheel);
    };
  });

  const hex = (c: number) => `#${c.toString(16).padStart(6, "0")}`;

  $effect(() => {
    if (!canvas || !data) return;
    const ctx = canvas.getContext("2d")!;
    const img = ctx.createImageData(data.width, data.height);
    for (let i = 0; i < pixels.length; i++) {
      const v = pixels[i];
      let c: number;
      let a = 255;
      if (direct) {
        c = unpack(v);
        a = v & 0x8000 ? 255 : 0;
      } else {
        const n = indexOf(v);
        c = palette[n] ?? 0xff00ff;
        if (alpha) a = Math.floor(((v >> alpha.shift) * 255) / alpha.max);
        else if (clear0 && n === 0) a = 0;
      }
      img.data.set([c >> 16, (c >> 8) & 255, c & 255, a], i * 4);
    }
    ctx.putImageData(img, 0, 0);
  });

  const copy = (): Snap => ({ pixels: pixels.slice(), colors: colors.map((c) => c.slice()) });
  function remember(s: Snap) {
    undo.push(s);
    if (undo.length > 100) undo.shift();
    redo = [];
  }
  function step(from: Snap[], to: Snap[]) {
    const s = from.pop();
    if (!s) return;
    to.push(copy());
    pixels = s.pixels;
    colors = s.colors;
    imported = null;
  }

  function at(e: PointerEvent): number | null {
    if (!data) return null;
    const r = (e.currentTarget as HTMLCanvasElement).getBoundingClientRect();
    const x = Math.floor(((e.clientX - r.left) / r.width) * data.width);
    const y = Math.floor(((e.clientY - r.top) / r.height) * data.height);
    return x < 0 || y < 0 || x >= data.width || y >= data.height ? null : y * data.width + x;
  }

  function paint(i: number) {
    if (pixels[i] === value) return;
    // The first real change of a stroke records the state before it.
    if (stash) remember(stash);
    stash = null;
    pixels[i] = value;
  }

  // Every pixel between two pointer events, so a fast drag leaves no gaps.
  function line(from: number, to: number) {
    const w = data!.width;
    let [x, y] = [from % w, Math.floor(from / w)];
    const [x1, y1] = [to % w, Math.floor(to / w)];
    const [dx, dy] = [Math.abs(x1 - x), -Math.abs(y1 - y)];
    let err = dx + dy;
    for (;;) {
      paint(y * w + x);
      if (x === x1 && y === y1) break;
      const e2 = 2 * err;
      if (e2 >= dy) {
        err += dy;
        x += x < x1 ? 1 : -1;
      }
      if (e2 <= dx) {
        err += dx;
        y += y < y1 ? 1 : -1;
      }
    }
  }

  function fill(start: number) {
    const { width, height } = data!;
    const target = pixels[start];
    if (target === value) return;
    remember(copy());
    const next = pixels.slice();
    const stack = [start];
    while (stack.length) {
      const i = stack.pop()!;
      if (next[i] !== target) continue;
      next[i] = value;
      const x = i % width;
      if (x > 0) stack.push(i - 1);
      if (x < width - 1) stack.push(i + 1);
      if (i >= width) stack.push(i - width);
      if (i < width * (height - 1)) stack.push(i + width);
    }
    pixels = next;
  }

  function down(e: PointerEvent) {
    const i = at(e);
    if (i === null || !(direct || palette.length)) return;
    if (e.button === 2 || (e.button === 0 && tool === "picker")) {
      if (direct) {
        brushClear = !(pixels[i] & 0x8000);
        if (!brushClear) brush = hex(unpack(pixels[i]));
      } else color = indexOf(pixels[i]);
      if (alpha) opacity = pixels[i] >> alpha.shift;
      colorEdit = false;
      play("select");
      return;
    }
    if (!canPaint || e.button !== 0) return;
    if (tool === "fill") return fill(i);
    stash = copy();
    drawing = true;
    last = i;
    (e.currentTarget as HTMLCanvasElement).setPointerCapture(e.pointerId);
    paint(i);
  }
  function move(e: PointerEvent) {
    if (!drawing) return;
    const i = at(e);
    if (i === null) return;
    line(last, i);
    last = i;
  }
  function stop() {
    drawing = false;
    stash = null;
  }

  function setColor(text: string) {
    // One undo step for a whole color picker session.
    if (!colorEdit) remember(copy());
    colorEdit = true;
    // The DS has 5 bits per channel: snap to what the game can show.
    const c = parseInt(text.slice(1), 16);
    const q = (v: number) => Math.floor((Math.round((v * 31) / 255) * 255) / 31);
    colors[shown][color] = (q(c >> 16) << 16) | (q((c >> 8) & 255) << 8) | q(c & 255);
  }

  async function save() {
    busy = true;
    error = null;
    try {
      // Saved before the list of other textures came in: it is shown first
      // when it names any the user has not seen.
      if (effectsFor !== editKey) {
        const seen = new Set(effects.flatMap((f) => f.textures.map((t) => `${f.set}/${t}`)));
        const now = await findEffects();
        if (now.some((f) => f.textures.some((t) => !seen.has(`${f.set}/${t}`)))) {
          error = "This also changes the textures listed below. Save again to go on.";
          return;
        }
      }
      await invoke("save_texture", { m, block, index, edit, copies: targets });
      play("save");
      await load();
      onSaved();
    } catch (e) {
      error = String(e);
      play("cancel");
    } finally {
      busy = false;
    }
  }

  async function askRevert() {
    error = null;
    play("select");
    try {
      reverting = await invoke<Effect[]>("texture_effects", { m, block, index, edit: null, copies: targets });
    } catch (e) {
      error = String(e);
    }
  }
  /// Without `shared`, colors that other textures show stay as they are.
  async function restore(shared: boolean) {
    reverting = null;
    busy = true;
    try {
      await invoke("restore_texture", { m, block, index, copies: targets, shared });
      play("cancel");
      await load();
      onSaved();
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  // Moves the pixels to palette entries nothing else shows. An edit like
  // any other, until Save.
  async function ownColors() {
    error = null;
    try {
      const moves = await invoke<[number, number][]>("texture_own_colors", { m, block, index, copies: targets, pixels });
      remember(copy());
      const to = new Map(moves);
      const before = data!.palettes[0].colors;
      const list = colors[0].slice();
      for (const [from, free] of moves) {
        list[free] = colors[0][from];
        list[from] = before[from];
      }
      colors[0] = list;
      pixels = pixels.map((v) => {
        const free = to.get(indexOf(v));
        return free === undefined ? v : v - indexOf(v) + free;
      });
      color = to.get(color) ?? color;
      colorEdit = false;
      play("decide");
    } catch (e) {
      error = String(e);
      play("cancel");
    }
  }

  // A PNG comes in as an edit like any other: Ctrl+Z takes it back, Save
  // writes it.
  async function importFile(path: string, replace: boolean) {
    error = null;
    try {
      const palette = data!.palettes[shown]?.index ?? 0;
      const got = await invoke<TextureImport>("import_texture", { m, block, index, palette, path, replace });
      remember(copy());
      pixels = got.pixels;
      if (colors[shown] && !direct) colors[shown] = got.colors;
      imported = { path, nearest: got.nearest, replaced: replace };
      play("decide");
    } catch (e) {
      error = String(e);
      play("cancel");
    }
  }
  async function importPng() {
    const path = await pickFile({ title: "Choose a PNG", filters: [{ name: "PNG picture", extensions: ["png"] }] });
    if (typeof path === "string") await importFile(path, false);
  }

  function key(e: KeyboardEvent) {
    const target = e.target as HTMLElement | null;
    if (target && ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName)) return;
    if (!(e.ctrlKey || e.metaKey)) {
      if (e.key === "i") tool = "picker";
      else if (readOnly) return;
      else if (e.key === "b") tool = "pencil";
      else if (e.key === "g") tool = "fill";
      return;
    }
    if (readOnly) return;
    if (e.key === "z") step(undo, redo);
    else if (e.key === "y") step(redo, undo);
    else if (e.key === "s") {
      if (dirty && !busy) save();
    } else return;
    e.preventDefault();
  }
</script>

<svelte:window onkeydown={key} />

<div class="editor">
  <div class="toolbar">
    <button onclick={onClose}>Back</button>
    <div class="group" role="radiogroup" aria-label="Tool">
      {#each [["pencil", "Pencil", "B"], ["fill", "Fill", "G"], ["picker", "Pick", "I"]] as [t, label, k]}
        <button class:primary={tool === t} aria-pressed={tool === t} title="{label} ({k})" disabled={!canPaint && t !== "picker"} onclick={() => ((tool = t as Tool), play("select"))}>{label}</button>
      {/each}
    </div>
    <label title="Zoom">
      <input type="range" aria-label="Zoom" min="1" max={maxZoom} bind:value={zoom} oninput={() => (manual = true)} />
      <span class="zoomval">{zoom}x</span>
    </label>
    <button title="Fit to the window and centre" onclick={() => ((manual = false), fit(), pan.reset(), play("select"))}>Fit</button>
    <div class="spacer"></div>
    {#if readOnly}
      <span class="tag">read only</span>
    {:else}
      {#if data?.changed && !data.own}
        <button disabled={busy} title="Back to the game's version" onclick={askRevert}>Revert</button>
      {/if}
      <button disabled={busy || !data || locked} onclick={importPng}>Import PNG</button>
    {/if}
    <button disabled={!data || dirty} title={dirty ? "Save or undo your edits first." : ""} onclick={guarded(() => savePng(`texture/${m[0]}:${m[1]}/${block}/${index}`, data!.name))}>Export PNG</button>
    {#if !readOnly}
      <button class="primary" disabled={busy || !dirty} onclick={save}>Save</button>
    {/if}
  </div>

  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class="stage"
    bind:this={stage}
    onpointerdowncapture={pan.down}
    onpointermovecapture={pan.move}
    onpointerupcapture={pan.up}
    onpointercancel={pan.cancel}
    onlostpointercapture={pan.cancel}
    onauxclick={(e) => e.preventDefault()}
  >
    {#if data}
      <canvas
        class="px sheet"
        bind:this={canvas}
        width={data.width}
        height={data.height}
        style="width: {data.width * zoom}px; height: {data.height * zoom}px; {pan.style}"
        onpointerdown={down}
        onpointermove={move}
        onpointerup={stop}
        onpointercancel={stop}
        oncontextmenu={(e) => e.preventDefault()}
      ></canvas>
    {:else if !error}
      <p class="muted">Loading...</p>
    {/if}
  </div>

  {#if error}<p class="bad note">{error}</p>{/if}

  {#snippet others(list: Effect[])}
    <ul>
      {#each list as f}
        <li>{#if f.set !== m[1]}{titleOf(f.set)}: {/if}{f.textures.join(", ")}</li>
      {/each}
    </ul>
  {/snippet}

  {#if reverting}
    <div class="palette window" role="alert">
      <span>Go back to the game's {data?.name}{targets.length ? ` in ${targets.length + 1} sets` : ""}?{dirty ? " Unsaved edits are lost too." : ""}</span>
      {#if reverting.length}
        <span class="also">These textures use the same colors and change back too:</span>
        {@render others(reverting)}
      {/if}
      <div class="row">
        <button class="primary" onclick={() => (reverting = null)}>Cancel</button>
        <button onclick={() => restore(true)}>{reverting.length ? "Revert all of them" : "Revert"}</button>
        {#if reverting.length}
          <button onclick={() => restore(false)}>Leave the shared colors</button>
        {/if}
      </div>
    </div>
  {/if}

  {#if data}
    <div class="palette window">
      {#if dirty && effects.length}
        <details open={total(effects) <= 12}>
          <summary class="also">Saving also changes {total(effects)} other texture{total(effects) === 1 ? "" : "s"}{effects.length > 1 ? ` in ${effects.length} sets` : ""}</summary>
          {@render others(effects)}
        </details>
      {/if}
      <div class="row">
        <strong>{data.name}</strong>
        <span class="muted">{data.width} x {data.height}, {FORMATS[data.format] ?? data.format}</span>
        {#if set}<span class="muted">{setTitle(set)}{set.season === null ? "" : `, ${SEASONS[set.season].toLowerCase()} only`}</span>{/if}
        {#if data.palettes.length > 1 && !direct}
          <label>
            <span class="muted">Palette</span>
            <select bind:value={shown} onchange={() => ((color = Math.min(color, palette.length - 1)), (colorEdit = false))}>
              {#each data.palettes as p, i}<option value={i}>{p.name}</option>{/each}
            </select>
          </label>
        {:else if data.palettes.length && !direct}
          <span class="muted">Palette: {data.palettes[0].name}{data.source === "guess" ? " (guessed, no model names one)" : ""}</span>
        {/if}
      </div>
      {#if direct}
        <div class="row">
          <label>
            <span class="muted">Color</span>
            <input type="color" bind:value={brush} disabled={!canPaint} oninput={() => (brushClear = false)} />
          </label>
          <label>
            <input type="checkbox" bind:checked={brushClear} disabled={!canPaint} />
            <span>Transparent</span>
          </label>
        </div>
        {#if data.format === "compressed"}
          <p class="also">This is a 4x4 compressed texture. The game has no video memory for that format, so a set with one does not load and kenon does not save it.</p>
        {/if}
      {/if}
      <div class="swatches" class:none={direct}>
        {#each palette as c, i}
          <button
            class="swatch"
            class:on={i === color}
            class:clear={clear0 && i === 0}
            style="background: {clear0 && i === 0 ? 'transparent' : hex(c)}"
            title={clear0 && i === 0 ? "0: transparent" : `${i}: ${hex(c)}`}
            onclick={() => ((color = i), (colorEdit = false), play("select"))}
            aria-label="Color {i}"
          ></button>
        {/each}
      </div>
      <div class="row">
        {#if canPaint && !direct && !paletteFixed && !(clear0 && color === 0)}
          <label>
            <span class="muted">Color {color}</span>
            <input type="color" value={hex(palette[color] ?? 0)} oninput={(e) => setColor((e.currentTarget as HTMLInputElement).value)} onchange={() => (colorEdit = false)} />
          </label>
        {/if}
        {#if alpha}
          <label>
            <span class="muted">Opacity</span>
            <input type="range" min="0" max={alpha.max} bind:value={opacity} disabled={!canPaint} />
            <span class="zoomval">{opacity}/{alpha.max}</span>
          </label>
        {/if}
        {#if usersNow.length && !(clear0 && color === 0)}
          <span class="muted">Color {color} is also in {names(usersNow)}</span>
        {/if}
        {#if shares && canPaint && !paletteFixed}
          <button disabled={!!ownNote} title="Moves its shared colors to unused places in the palette, so that they change alone" onclick={ownColors}>Give it its own colors</button>
          {#if ownNote}<span class="muted">Not possible: {ownNote}</span>{/if}
        {/if}
      </div>
      {#if imported?.nearest}
        <div class="row">
          <span>{imported.nearest} pixel{imported.nearest === 1 ? "" : "s"} took the nearest palette color.</span>
          {#if !imported.replaced && !paletteFixed}
            <button onclick={() => importFile(imported!.path, true)}>Replace the palette with the PNG's colors</button>
          {/if}
        </div>
      {/if}
      {#if paletteFixed}
        <span class="muted">The game draws these pictures with the palette of the map texture they animate.</span>
      {/if}
      {#if data.animated}
        <p class="also">Animated: the game draws the pictures under Animated map textures over these pixels. Palette changes show.</p>
      {/if}
      {#if copies.length && !readOnly}
        <label class="copies" title={copies.map(titleOf).join("\n")}>
          <input type="checkbox" bind:checked={everywhere} />
          <span>Save and revert in {copies.length} other set{copies.length === 1 ? "" : "s"} with the same texture: {copyNames}</span>
        </label>
      {/if}
      <span class="muted hint">{readOnly ? "Click: pick color." : "Right click: pick color. Ctrl+Z: undo. Ctrl+S: save. Middle drag: move."}</span>
    </div>
  {/if}
</div>

<style>
  .editor {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
    overflow: hidden;
  }
  .editor > :global(:not(.stage)) {
    flex: none;
  }
  .toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.6rem;
    padding: 0.35rem 0.9rem;
    border-bottom: 2px solid var(--outline);
  }
  .toolbar button {
    padding: 0.2rem 0.7rem;
  }
  .toolbar label,
  .palette label {
    display: flex;
    align-items: center;
    gap: 0.4rem;
  }
  .group {
    display: flex;
    gap: 0.25rem;
  }
  .spacer {
    flex: 1;
  }
  .zoomval {
    min-width: 2.2rem;
    font-variant-numeric: tabular-nums;
  }
  .stage {
    flex: 1 1 0;
    min-height: 0;
    min-width: 0;
    overflow: auto;
    padding: 1rem;
    display: flex;
    background: var(--stage);
  }
  .sheet {
    display: block;
    flex: none;
    margin: auto;
    cursor: crosshair;
    outline: 1px solid var(--outline);
    background: repeating-conic-gradient(var(--stage-check) 0 25%, var(--stage) 0 50%) 0 0 / 16px 16px;
  }
  .note {
    margin: 0.5rem 0.9rem 0;
  }
  .palette {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    margin: 0.6rem 0.9rem;
    padding: 0.6rem 0.75rem;
    max-height: 45%;
    overflow-y: auto;
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem 0.9rem;
  }
  ul {
    margin: 0.25rem 0 0;
    padding-left: 1.2rem;
    max-height: 8rem;
    overflow-y: auto;
  }
  .palette .copies {
    align-items: flex-start;
  }
  .also {
    margin: 0;
    font-weight: 600;
  }
  .swatches {
    display: grid;
    grid-template-columns: repeat(16, 1.6rem);
    gap: 3px;
    max-height: 7.6rem;
    overflow-y: auto;
    padding: 5px;
  }
  .swatches.none {
    display: none;
  }
  .swatch {
    width: 1.6rem;
    height: 1.6rem;
    padding: 0;
    border: 2px solid var(--outline);
    border-radius: 4px;
    box-shadow: none;
  }
  .swatch.clear {
    background-image: linear-gradient(45deg, #666 25%, transparent 25%, transparent 75%, #666 75%),
      linear-gradient(45deg, #666 25%, transparent 25%, transparent 75%, #666 75%) !important;
    background-size: 8px 8px !important;
    background-position: 0 0, 4px 4px !important;
  }
  .swatch.on {
    outline: 3px solid var(--gold);
    outline-offset: 1px;
  }
  .hint {
    font-size: 0.85rem;
  }
</style>
