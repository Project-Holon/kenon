<script lang="ts">
  // A move animation's commands on their tracks. Blocks are dragged to
  // another frame, their right edge sets how long they take. The marks on
  // the ruler are the waits that part the animation.
  import { TRACKS, canStretch, length, delay, times, track, type Cmd, type Section, type Track } from "./model";
  import { detail, titleOf } from "./fields";

  let {
    of,
    sounds,
    sections,
    measured,
    selected,
    frame,
    readOnly,
    onSelect,
    onSeek,
    onMove,
    onStretch,
    onMenu,
    onAdd,
  }: {
    /// The move and variant shown: a new one is zoomed to fit.
    of: string;
    /// The sounds' names, by number.
    sounds: Map<number, string>;
    sections: Section[];
    measured: Map<number, number>;
    selected: Set<number>;
    frame: number;
    readOnly: boolean;
    onSelect: (id: number | null, more: boolean) => void;
    onSeek: (frame: number) => void;
    onMove: (id: number, by: number) => void;
    onStretch: (c: Cmd, frames: number) => void;
    onMenu: (e: MouseEvent, id: number) => void;
    /// Asks for a new block on a track, at the red line or at a frame.
    onAdd: (e: MouseEvent, track: Track, at?: number) => void;
  } = $props();

  /// Pixels a frame takes.
  let zoom = $state(4);
  const ROW = 24;

  const at = $derived(times({ sections }, measured));
  const total = $derived(Math.max(60, ...[...at.values()].map((t) => t.start + t.length)));
  let room = $state(0);
  let fitted = "";
  $effect(() => {
    if (!room || fitted === of || !sections.length) return;
    fitted = of;
    zoom = Math.min(12, Math.max(1.5, (room - 112 - 60) / total));
  });
  /// Rows with nothing on them are there too, to add to.
  const ALWAYS = new Set<Track>(["camera", "user", "target", "particles", "background", "sound"]);
  const CAN_ADD = new Set<Track>([...ALWAYS, "flow"]);
  interface Block {
    c: Cmd;
    start: number;
    len: number;
    lane: number;
    wide: number;
    text: string;
  }
  // Each track's blocks, in as many lanes as needed so none covers another.
  const tracks = $derived.by(() => {
    const by = new Map<Track, Block[]>();
    for (const s of sections) {
      const t = at.get(s.id)!;
      for (const c of s.cmds) {
        if (c.name === "LoadParticles") continue;
        const len = length(c);
        const text = [titleOf(c.name), c.name === "PlaySoundEffect" ? sounds.get(Number(c.args[0])) : detail(c)].filter(Boolean).join(": ");
        const wide = Math.max(len * zoom, Math.min(150, 18 + text.length * 7));
        (by.get(track(c)) ?? by.set(track(c), []).get(track(c))!).push({ c, start: t.start + c.at + delay(c), len, lane: 0, wide, text });
      }
    }
    return TRACKS.filter((t) => by.has(t.id) || ALWAYS.has(t.id)).map((t) => {
      const ends: number[] = [];
      const blocks = (by.get(t.id) ?? []).sort((a, b) => a.start - b.start);
      for (const b of blocks) {
        const x = b.start * zoom;
        let lane = ends.findIndex((e) => e <= x);
        if (lane < 0) lane = ends.length;
        ends[lane] = x + b.wide + 3;
        b.lane = lane;
      }
      return { ...t, blocks, lanes: Math.max(1, ends.length) };
    });
  });
  const waits = $derived(
    sections.filter((s) => s.stop && !["EndScript", "end", "bytes", "text"].includes(s.stop.name)).map((s) => {
      const t = at.get(s.id)!;
      return { c: s.stop!, from: t.start + s.end, to: t.start + t.length, guessed: t.guessed };
    }),
  );
  // A tick every 5, 10, 15, 30 or 60 frames, as the zoom has room.
  const tick = $derived([5, 10, 15, 30, 60, 120].find((n) => n * zoom >= 44) ?? 120);

  let lanes = $state<HTMLDivElement | null>(null);
  const frameAt = (x: number) => Math.max(0, Math.round((x - lanes!.getBoundingClientRect().left) / zoom));

  let drag = $state<{ id: number; x: number; by: number; edge: boolean; c: Cmd } | null>(null);
  function grab(e: PointerEvent, c: Cmd, edge: boolean) {
    if (e.button !== 0) return;
    e.stopPropagation();
    if (!selected.has(c.id)) onSelect(c.id, e.shiftKey || e.ctrlKey);
    if (readOnly) return;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    drag = { id: c.id, x: e.clientX, by: 0, edge, c };
  }
  function pull(e: PointerEvent) {
    if (drag) drag.by = Math.round((e.clientX - drag.x) / zoom);
  }
  function drop() {
    if (!drag) return;
    const d = drag;
    drag = null;
    if (!d.by) return;
    if (d.edge) onStretch(d.c, Math.max(1, length(d.c) + d.by));
    else onMove(d.id, d.by);
  }
  const pulled = (b: Block) => (drag && !drag.edge && (drag.id === b.c.id || (selected.has(drag.id) && selected.has(b.c.id))) ? drag.by : 0);
  const grown = (b: Block) => (drag?.edge && drag.id === b.c.id ? drag.by : 0);

  let seeking = false;
  function seek(e: PointerEvent) {
    seeking = true;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    onSeek(frameAt(e.clientX));
  }
  function wheel(e: WheelEvent) {
    if (!e.ctrlKey) return;
    e.preventDefault();
    zoom = Math.min(24, Math.max(1, zoom * (e.deltaY < 0 ? 1.25 : 0.8)));
  }
</script>

<div class="timeline">
  <div class="scroll" onwheel={wheel} bind:clientWidth={room}>
    <div class="grid" style="--w: {Math.max(room - 112, total * zoom + 60)}px">
      <div class="corner">
        <input type="range" min="1" max="24" step="0.5" bind:value={zoom} aria-label="Zoom" title="Zoom (Ctrl and wheel)" />
      </div>
      <div
        class="ruler"
        bind:this={lanes}
        role="slider"
        aria-label="Frame"
        aria-valuenow={frame}
        tabindex="0"
        onpointerdown={seek}
        onpointermove={(e) => seeking && onSeek(frameAt(e.clientX))}
        onpointerup={() => (seeking = false)}
      >
        {#each { length: Math.floor(Math.max(total, (room - 112) / zoom) / tick) + 1 }, i}
          <span class="tick" style="left: {i * tick * zoom}px">{i * tick}</span>
        {/each}
      </div>

      <div class="name">Waits</div>
      <div class="lane waits" style="height: {ROW}px">
        {#each waits as w (w.c.id)}
          <button
            class="wait"
            class:on={selected.has(w.c.id)}
            class:guess={w.guessed}
            style="left: {w.from * zoom}px; width: {Math.max(12, (w.to - w.from) * zoom)}px"
            title="{titleOf(w.c.name)}{w.guessed ? '. Its end is an estimate until the preview has played it.' : ''}"
            aria-label={titleOf(w.c.name)}
            onclick={(e) => onSelect(w.c.id, e.shiftKey)}
            oncontextmenu={(e) => onMenu(e, w.c.id)}
          ></button>
        {/each}
      </div>

      {#each tracks as t (t.id)}
        <div class="name track">
          <span>{t.label}</span>
          {#if !readOnly && CAN_ADD.has(t.id)}<button class="plus" aria-label="Add to {t.label}" title="Add at the red line" onclick={(e) => onAdd(e, t.id)}>+</button>{/if}
        </div>
        <div class="lane" style="height: {t.lanes * ROW + 4}px" role="presentation" onpointerdown={(e) => e.target === e.currentTarget && onSelect(null, false)} oncontextmenu={(e) => e.target === e.currentTarget && CAN_ADD.has(t.id) && onAdd(e, t.id, frameAt(e.clientX))} ondblclick={(e) => e.target === e.currentTarget && CAN_ADD.has(t.id) && onAdd(e, t.id, frameAt(e.clientX))}>
          {#each t.blocks as b (b.c.id)}
            <button
              class="block {t.id}"
              class:on={selected.has(b.c.id)}
              class:dragging={pulled(b) !== 0 || grown(b) !== 0}
              style="left: {(b.start + pulled(b)) * zoom}px; top: {b.lane * ROW + 3}px; width: {b.wide}px; --len: {Math.max(3, (b.len + grown(b)) * zoom)}px"
              title={b.text}
              onpointerdown={(e) => grab(e, b.c, false)}
              onpointermove={pull}
              onpointerup={drop}
              oncontextmenu={(e) => onMenu(e, b.c.id)}
            >
              <span class="bar"></span>
              <span class="text">{b.text}</span>
              {#if !readOnly && canStretch(b.c)}
                <span class="edge" role="presentation" onpointerdown={(e) => grab(e, b.c, true)} onpointermove={pull} onpointerup={drop}></span>
              {/if}
            </button>
          {/each}
        </div>
      {/each}

      <div class="parts" aria-hidden="true">
        {#each sections.slice(1) as s (s.id)}<i style="left: {at.get(s.id)!.start * zoom}px"></i>{/each}
        <b style="left: {frame * zoom}px"></b>
      </div>
    </div>
  </div>
</div>

<style>
  .timeline {
    min-height: 0;
    min-width: 0;
    display: flex;
    border-top: 2px solid var(--outline);
    background: var(--panel);
  }
  .scroll {
    flex: 1;
    overflow: auto;
  }
  .grid {
    position: relative;
    display: grid;
    grid-template-columns: 7rem var(--w);
  }
  .corner,
  .name {
    position: sticky;
    left: 0;
    z-index: 3;
    background: var(--panel);
    border-right: 1px solid var(--rim);
    padding: 0.25rem 0.6rem;
    font-size: 0.82rem;
    color: var(--muted);
    border-bottom: 1px solid var(--rim);
  }
  .track {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0 0.35rem 0 0.6rem;
  }
  .plus {
    display: grid;
    place-items: center;
    width: 1.3rem;
    height: 1.3rem;
    padding: 0;
    border-radius: var(--radius-s);
    font-size: 1rem;
    line-height: 1;
  }
  .corner {
    top: 0;
    z-index: 5;
    box-sizing: border-box;
    height: 1.7rem;
    display: flex;
    align-items: center;
  }
  .corner input {
    width: 100%;
    margin: 0;
    height: 1rem;
  }
  .ruler {
    position: sticky;
    top: 0;
    z-index: 4;
    height: 1.7rem;
    background: var(--panel-2);
    border-bottom: 1px solid var(--rim);
    cursor: ew-resize;
    touch-action: none;
    overflow: hidden;
  }
  .tick {
    position: absolute;
    bottom: 0;
    height: 100%;
    padding-left: 4px;
    border-left: 1px solid var(--rim);
    font-size: 0.72rem;
    color: var(--muted);
    pointer-events: none;
  }
  .lane {
    position: relative;
    border-bottom: 1px solid var(--rim);
  }
  .lane:nth-of-type(4n) {
    background: var(--stripe);
  }
  .block,
  .wait {
    position: absolute;
    padding: 0;
    margin: 0;
    box-shadow: none;
    border-radius: 4px;
  }
  .block {
    --c: var(--muted);
    height: 20px;
    text-align: left;
    border: 1px solid color-mix(in srgb, var(--c) 60%, transparent);
    background: color-mix(in srgb, var(--c) 14%, var(--panel));
    color: var(--ink);
    overflow: hidden;
    touch-action: none;
    cursor: grab;
  }
  .block.dragging {
    cursor: grabbing;
    opacity: 0.85;
    z-index: 2;
  }
  .block:hover {
    border-color: var(--c);
  }
  .block.on,
  .wait.on {
    outline: 2px solid var(--ink);
    outline-offset: 0;
    z-index: 2;
  }
  .bar {
    position: absolute;
    inset: 0 auto 0 0;
    width: var(--len);
    background: color-mix(in srgb, var(--c) 45%, transparent);
  }
  .text {
    position: relative;
    display: block;
    padding: 0 6px;
    font-size: 0.74rem;
    font-weight: 500;
    line-height: 18px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .edge {
    position: absolute;
    top: 0;
    bottom: 0;
    left: max(0px, calc(var(--len) - 5px));
    width: 8px;
    cursor: ew-resize;
    touch-action: none;
  }
  .edge:hover {
    background: var(--c);
  }
  .camera {
    --c: #8f9bff;
  }
  .user {
    --c: #4fb3ff;
  }
  .target {
    --c: #ff7a6b;
  }
  .others {
    --c: #c79bff;
  }
  .particles {
    --c: #f4b942;
  }
  .background {
    --c: #45c873;
  }
  .pictures {
    --c: #3fd0c9;
  }
  .sound {
    --c: #ff8ccf;
  }
  .wait {
    top: 6px;
    height: 14px;
    border: 1px solid var(--rim);
    background: var(--panel-3);
  }
  .wait.guess {
    background: repeating-linear-gradient(135deg, var(--panel-3) 0 5px, transparent 5px 9px);
  }
  .parts {
    position: absolute;
    inset: 1.7rem 0 0 7rem;
    pointer-events: none;
    z-index: 1;
  }
  .parts i,
  .parts b {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 0;
  }
  .parts i {
    border-left: 1px dashed var(--rim);
  }
  .parts b {
    border-left: 2px solid var(--accent);
    z-index: 2;
  }
</style>
