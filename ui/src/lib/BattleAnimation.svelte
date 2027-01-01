<script lang="ts" module>
  /// One frame, its PNGs as base64 (app AnimFrame).
  interface Frame {
    picture: string;
    shiny: string | null;
    /// 60ths of a second.
    ticks: number;
    /// Stays apart from frames that look the same, to be drawn on.
    own: boolean;
    width: number;
    height: number;
  }
  interface Side {
    frames: Frame[];
    lift: number;
  }
  interface Applied {
    colors: number;
    keptColors: number;
    stillCut: number;
    paged: boolean;
  }
  type Which = "front" | "back";
</script>

<script lang="ts">
  // A Pokemon's battle sprites as whole frames (core/src/flipbook.rs):
  // from a GIF or PNGs, or built here from blank and duplicated frames.
  // A side that is not changed is not written.
  import { onMount, untrack } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { open } from "@tauri-apps/plugin-dialog";
  import { toast } from "morphe/menu.svelte";
  import { play } from "./sfx";

  let {
    slot,
    name,
    trainer = false,
    onDone,
    onClose,
  }: {
    /// A Pokemon's or form's slot, or a trainer's graphic.
    slot: number;
    name: string;
    /// A trainer's front sprite: one side, no shiny colours.
    trainer?: boolean;
    onDone: () => void;
    onClose: () => void;
  } = $props();

  const LABEL: Record<Which, string> = { front: "Front", back: "Back" };
  const WHICH: Which[] = untrack(() => trainer) ? ["front"] : ["front", "back"];
  const MAX = [256, 128];

  let dialog = $state<HTMLDialogElement | null>(null);
  let sides = $state.raw<Record<Which, Side | null>>({ front: null, back: null });
  let changed = $state<Record<Which, boolean>>({ front: false, back: false });
  let which = $state<Which>("front");
  let shiny = $state(false);
  let playing = $state(true);
  let at = $state<Record<Which, number>>({ front: 0, back: 0 });
  let error = $state<string | null>(null);
  let busy = $state(false);
  let leaving = $state(false);
  let strip = $state<HTMLElement | null>(null);

  const side = $derived(sides[which]);
  const frames = $derived(side?.frames ?? []);
  const current = $derived(frames[at[which]] ?? null);
  const dirty = $derived(changed.front || changed.back);
  const plain = $derived(frames.length > 0 && frames.every((f) => !f.shiny));

  onMount(() => {
    dialog?.showModal();
    for (const w of WHICH) {
      (trainer ? invoke<Side>("trainer_animation_read", { graphic: slot }) : invoke<Side>("animation_read", { slot, back: w === "back" }))
        .then((s) => (sides = { ...sides, [w]: s }))
        .catch(() => (sides = { ...sides, [w]: { frames: [], lift: 0 } }));
    }
  });

  // Each side plays on its own clock.
  function clock(w: Which) {
    const list = sides[w]?.frames;
    if (!playing || !list || list.length < 2) return;
    const i = Math.min(at[w], list.length - 1);
    const timer = setTimeout(() => (at[w] = (i + 1) % list.length), (list[i].ticks * 1000) / 60);
    return () => clearTimeout(timer);
  }
  $effect(() => clock("front"));
  $effect(() => clock("back"));

  const src = (f: Frame | undefined | null) => (f ? `data:image/png;base64,${(shiny && f.shiny) || f.picture}` : "");
  const seconds = (s: Side) => (s.frames.reduce((n, f) => n + f.ticks, 0) / 60).toFixed(1);
  const count = (n: number) => `${n} frame${n === 1 ? "" : "s"}`;

  function set(next: Partial<Side>, show?: number) {
    if (!side) return;
    sides = { ...sides, [which]: { ...side, ...next } };
    changed[which] = true;
    error = null;
    const last = (next.frames ?? side.frames).length - 1;
    at[which] = Math.max(0, Math.min(show ?? at[which], last));
  }

  function select(i: number) {
    playing = false;
    at[which] = i;
    play("select");
  }

  async function files(title: string, multiple: boolean, gifOnly: boolean): Promise<Frame[] | null> {
    const picked = await open({
      title,
      multiple,
      filters: [gifOnly ? { name: "GIF", extensions: ["gif"] } : { name: "GIF or PNG pictures", extensions: ["png", "gif"] }],
    });
    const paths = typeof picked === "string" ? [picked] : (picked ?? []);
    if (!paths.length) return null;
    // Numbered files in their number order.
    paths.sort((a, b) => a.localeCompare(b, undefined, { numeric: true }));
    busy = true;
    try {
      return await invoke<Frame[]>("animation_files", { paths });
    } finally {
      busy = false;
    }
  }
  const guarded = (task: () => Promise<void>) => async () => {
    error = null;
    try {
      await task();
    } catch (e) {
      error = String(e);
      play("cancel");
    }
  };

  const importGif = guarded(async () => {
    const list = await files("Choose a GIF", false, true);
    if (!list) return;
    set({ frames: list }, 0);
    playing = true;
    play("decide");
  });

  const addFrames = guarded(async () => {
    const list = await files("Choose the frames", true, false);
    if (!list) return;
    const first = frames[0];
    const odd = first && list.find((f) => f.width !== first.width || f.height !== first.height);
    if (odd) throw `The picture is ${odd.width} x ${odd.height}, the other frames are ${first.width} x ${first.height}.`;
    set({ frames: [...frames, ...list] }, frames.length);
    play("decide");
  });

  const importShiny = guarded(async () => {
    const list = await files("Choose the shiny GIF", false, false);
    if (!list) return;
    if (list.length !== frames.length) throw `The shiny GIF has ${count(list.length)}, this side has ${count(frames.length)}.`;
    if (list[0].width !== frames[0].width || list[0].height !== frames[0].height)
      throw `The shiny GIF is ${list[0].width} x ${list[0].height}, this side is ${frames[0].width} x ${frames[0].height}.`;
    set({ frames: frames.map((f, i) => ({ ...f, shiny: list[i].picture })) });
    shiny = true;
    play("decide");
  });

  // A clear picture the size of the others, or 96 x 96.
  function blank(first: Pick<Frame, "width" | "height"> | undefined = frames[0]): Frame {
    const [width, height] = first ? [first.width, first.height] : [96, 96];
    const c = document.createElement("canvas");
    [c.width, c.height] = [width, height];
    return { picture: c.toDataURL("image/png").split(",")[1], shiny: null, ticks: current?.ticks ?? 6, own: true, width, height };
  }
  function insert(f: Frame) {
    playing = false;
    const i = frames.length ? at[which] + 1 : 0;
    set({ frames: [...frames.slice(0, i), f, ...frames.slice(i)] }, i);
    play("decide");
  }
  function duplicate() {
    if (!current) return;
    const i = at[which];
    playing = false;
    const f = { ...current, own: true };
    set({ frames: [...frames.slice(0, i), f, { ...f }, ...frames.slice(i + 1)] }, i + 1);
    play("decide");
  }
  function remove() {
    playing = false;
    set({ frames: frames.filter((_, i) => i !== at[which]) });
    play("cancel");
  }
  function clear() {
    playing = false;
    set({ frames: [{ ...blank({ width: 96, height: 96 }), ticks: 6 }], lift: 0 }, 0);
    play("cancel");
  }
  function move(by: number) {
    const i = at[which];
    const j = i + by;
    if (j < 0 || j >= frames.length) return;
    playing = false;
    const list = [...frames];
    [list[i], list[j]] = [list[j], list[i]];
    set({ frames: list }, j);
    play("select");
  }
  function setTicks(text: string, all: boolean) {
    const v = Math.round(Number(text));
    if (!(v >= 1 && v <= 3600)) return;
    playing = false;
    set({ frames: frames.map((f, i) => (all || i === at[which] ? { ...f, ticks: v } : f)) });
  }
  function setLift(text: string) {
    const v = Math.round(Number(text));
    if (v >= -64 && v <= 96) set({ lift: v });
  }

  async function save() {
    busy = true;
    error = null;
    try {
      const send = (w: Which) => (changed[w] ? sides[w] : null);
      const done = trainer
        ? await invoke<Applied>("trainer_animation_apply", { graphic: slot, front: send("front") })
        : await invoke<Applied>("animation_apply", { slot, front: send("front"), back: send("back") });
      play("save");
      const notes = [
        done.colors > done.keptColors ? `${done.colors} colors reduced to ${done.keptColors}` : "",
        done.stillCut ? (trainer ? `still picture cropped to 80 x 80` : `summary picture cropped to 96 x 96`) : "",
        done.paged ? "requires eidos 0.3.1" : "",
      ].filter(Boolean);
      toast(`Battle animation saved${notes.length ? `: ${notes.join(", ")}` : ""}`);
      changed = { front: false, back: false };
      onDone();
      dialog?.close();
    } catch (e) {
      error = String(e);
      play("cancel");
    } finally {
      busy = false;
    }
  }

  function leave() {
    if (dirty && !leaving) {
      leaving = true;
      return;
    }
    dialog?.close();
  }

  // The chosen frame stays in view.
  $effect(() => {
    const i = at[which];
    if (!playing) strip?.children[i]?.scrollIntoView({ block: "nearest", inline: "nearest" });
  });

  const sizeError = $derived.by(() => {
    for (const w of WHICH) {
      const f = changed[w] ? sides[w]?.frames[0] : null;
      if (f && (f.width > MAX[0] || f.height > MAX[1])) return `${LABEL[w]}: ${f.width} x ${f.height} is cropped to what is drawn. The largest size is ${MAX[0]} x ${MAX[1]}.`;
    }
    return null;
  });
  const empty = $derived(WHICH.some((w) => changed[w] && !sides[w]?.frames.length));
</script>

<dialog
  bind:this={dialog}
  class="anim window"
  onclose={onClose}
  oncancel={(e) => {
    e.preventDefault();
    leave();
  }}
  aria-label="Battle animation"
>
  <header>
    <h2>Battle animation</h2>
    <span class="muted">{name}</span>
    <div class="bar">
      <button onclick={() => ((playing = !playing), play("select"))}>{playing ? "Pause" : "Play"}</button>
      {#if !trainer}<button aria-pressed={shiny} class:primary={shiny} onclick={() => ((shiny = !shiny), play("select"))}>Shiny</button>{/if}
    </div>
  </header>

  <div class="sides" role="radiogroup" aria-label="Side">
    {#each WHICH as w}
      {@const s = sides[w]}
      <button class="side" class:on={which === w} role="radio" aria-checked={which === w} onclick={() => ((which = w), (error = null), play("select"))}>
        <span class="stage">
          {#if s?.frames.length}
            {@const f = s.frames[Math.min(at[w], s.frames.length - 1)]}
            <img class="px" src={src(f)} alt={LABEL[w]} style="width: {f.width * 2}px" />
          {:else}
            <span class="muted">{s ? "No frames" : "Loading..."}</span>
          {/if}
        </span>
        <span class="cap">
          <b>{LABEL[w]}</b>
          {#if s?.frames.length}
            <span class="muted">{s.frames[0].width} x {s.frames[0].height}, {count(s.frames.length)}, {seconds(s)} s</span>
          {/if}
          {#if changed[w]}<span class="tag changed">changed</span>{/if}
        </span>
      </button>
    {/each}
  </div>

  <div class="tools">
    <button class="primary" disabled={busy || !side} onclick={importGif}>Import GIF...</button>
    {#if !trainer}<button disabled={busy || !side || !frames.length} onclick={importShiny}>Import shiny GIF...</button>{/if}
    <button disabled={busy || !side} onclick={addFrames}>Add frames...</button>
    <button disabled={busy || !side} onclick={() => insert(blank())}>Add blank frame</button>
    <button disabled={busy || !frames.length} onclick={clear}>Clear</button>
  </div>

  <div class="strip" bind:this={strip} role="listbox" aria-label="Frames" aria-orientation="horizontal">
    {#each frames as f, i}
      <button class="cell" class:on={i === at[which]} role="option" aria-selected={i === at[which]} onclick={() => select(i)}>
        <span class="mini"><img class="px" src={src(f)} alt="" loading="lazy" /></span>
        <small class="muted">{i + 1}</small>
      </button>
    {/each}
  </div>

  <div class="tools">
    <span class="muted pos">{frames.length ? `Frame ${Math.min(at[which], frames.length - 1) + 1}` : "No frame"}</span>
    <label>Time (1/60 s) <input class="num" inputmode="numeric" disabled={!current} value={current?.ticks ?? ""} onfocus={() => (playing = false)} onchange={(e) => setTicks(e.currentTarget.value, false)} /></label>
    <button disabled={frames.length < 2} onclick={() => current && (setTicks(String(current.ticks), true), play("select"))}>Use for all frames</button>
    <button disabled={!current} onclick={duplicate}>Duplicate</button>
    <button disabled={!current || at[which] === 0} aria-label="Move left" onclick={() => move(-1)}>&larr;</button>
    <button disabled={!current || at[which] >= frames.length - 1} aria-label="Move right" onclick={() => move(1)}>&rarr;</button>
    <button disabled={frames.length < 2} onclick={remove}>Delete</button>
    <label class="end">Height above ground (px) <input class="num" inputmode="numeric" disabled={!side} value={side?.lift ?? 0} onchange={(e) => setLift(e.currentTarget.value)} /></label>
  </div>

  {#if plain && !trainer}<p class="muted">No shiny frames. Shinies use the normal colors.</p>{/if}
  {#if !trainer && changed.front !== changed.back}
    <p class="muted">Front and back share 15 colors. The {changed.front ? "back" : "front"} is matched to them.</p>
  {/if}
  {#if sizeError}<p class="muted">{sizeError}</p>{/if}
  {#if error}<p class="bad" role="alert">{error}</p>{/if}

  <footer>
    <span class="muted hint">To draw on a frame, save and open {trainer ? "Trainer front sprites" : "Battle sprites"}, then Animation.</span>
    {#if leaving}
      <span>Discard the changes?</span>
      <button onclick={() => (leaving = false)}>Keep editing</button>
      <button onclick={() => dialog?.close()}>Discard</button>
    {:else}
      <button onclick={leave}>Cancel</button>
      <button class="primary" disabled={busy || !dirty || empty} aria-busy={busy} onclick={save}>Save</button>
    {/if}
  </footer>
</dialog>

<style>
  .anim {
    width: min(54rem, calc(100vw - 2rem));
    max-height: calc(100vh - 3rem);
    padding: 1.1rem 1.25rem;
    display: flex;
    flex-direction: column;
    gap: 0.8rem;
    color: inherit;
    overflow-y: auto;
  }
  .anim:not([open]) {
    display: none;
  }
  .anim::backdrop {
    background: rgba(0, 0, 0, 0.55);
  }
  header {
    display: flex;
    align-items: baseline;
    gap: 0.75rem;
  }
  h2,
  p {
    margin: 0;
  }
  .bar {
    display: flex;
    gap: 0.4rem;
    margin-left: auto;
  }
  .sides {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 0.75rem;
  }
  .side {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    min-width: 0;
    padding: 0.5rem;
    background: var(--bg);
    border: 2px solid var(--rim);
    border-radius: var(--radius-s);
    box-shadow: none;
    color: inherit;
    font-weight: 400;
  }
  .side.on {
    border-color: var(--accent);
  }
  .stage {
    height: 13.5rem;
    display: grid;
    place-items: center;
    overflow: hidden;
    background: var(--stage);
    border-radius: var(--radius-s);
  }
  .stage img {
    max-width: 100%;
    max-height: 100%;
    object-fit: contain;
  }
  .cap {
    display: flex;
    align-items: baseline;
    gap: 0.5rem;
    font-size: 0.9rem;
  }
  .px {
    image-rendering: pixelated;
  }
  .tools {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.45rem;
  }
  .tools label {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    font-size: 0.9rem;
  }
  .num {
    width: 4rem;
  }
  .pos {
    min-width: 5rem;
    font-variant-numeric: tabular-nums;
  }
  .end {
    margin-left: auto;
  }
  .strip {
    display: flex;
    gap: 0.35rem;
    min-height: 6.1rem;
    padding: 0.35rem;
    overflow-x: auto;
    background: var(--bg);
    border: 1px solid var(--rim);
    border-radius: var(--radius-s);
  }
  .cell {
    flex: none;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 0.15rem;
    width: 4.4rem;
    padding: 0.2rem;
    background: transparent;
    border: 2px solid transparent;
    border-radius: var(--radius-s);
    box-shadow: none;
  }
  .cell.on {
    border-color: var(--accent);
  }
  .mini {
    width: 3.75rem;
    height: 3.75rem;
    display: grid;
    place-items: center;
    background: var(--stage);
    border-radius: 4px;
    overflow: hidden;
  }
  .mini img {
    max-width: 100%;
    max-height: 100%;
    object-fit: contain;
  }
  footer {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }
  .hint {
    margin-right: auto;
    font-size: 0.85rem;
  }
</style>
