<script lang="ts">
  // The move animation editor: a move's script (a/0/6/6, core effscript.rs)
  // on a timeline, beside the battle itself playing it (lib/anim).
  import { onMount, untrack } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { openMenu, toast } from "morphe/menu.svelte";
  import { debounced, once } from "morphe/cache.svelte";
  import { asset, type SoundInfo } from "../lib/backend";
  import { enumValues } from "../lib/tables";
  import { loadIcons, moveIcon } from "../lib/icons.svelte";
  import { play as sfx } from "../lib/sfx";
  import { lastRun, startEidos } from "../lib/eidosRun";
  import { EFFECT_LANGUAGE, type Marker } from "../lib/monaco";
  import CodeEditor from "../lib/CodeEditor.svelte";
  import SearchSelect from "morphe/SearchSelect.svelte";
  import VirtualList from "../lib/VirtualList.svelte";
  import Inspector from "../lib/anim/Inspector.svelte";
  import Preview from "../lib/anim/Preview.svelte";
  import Timeline from "../lib/anim/Timeline.svelte";
  import { ADD, CAMERA_VIEWS, titleOf } from "../lib/anim/fields";
  import { Live } from "../lib/anim/live.svelte";
  import * as m from "../lib/anim/model";

  let { readOnly, version, start, onSaved }: { readOnly: boolean; version: number; start?: unknown; onSaved: () => void } = $props();

  const LAST = 559;
  let names = $state.raw<string[]>([]);
  let own = $state.raw<Set<number>>(new Set());
  let filter = $state("");
  let current = $state<number | null>(null);
  // The script as saved (null: an added move with none of its own), and the
  // versions of this sitting, for undo.
  let saved = $state<string | null>(null);
  let history = $state.raw<m.Script[]>([]);
  let place = $state(0);
  let busy = $state(false);
  let copyFrom = $state(1);
  const script = $derived<m.Script | undefined>(history[place]);
  const text = $derived(script ? m.text(script) : "");
  const dirty = $derived(saved !== null && text !== saved);

  async function loadList() {
    names = await enumValues("move");
    own = new Set(await invoke<number[]>("own_move_scripts"));
  }
  $effect(() => {
    void version;
    loadList().catch((e) => toast(String(e)));
  });
  onMount(() => {
    loadIcons();
    open(typeof start === "number" && start > 0 ? start : 1);
    return () => live.stop();
  });
  const list = $derived(names.map((name, id) => ({ id, name })).filter((x) => x.id > 0 && x.name));
  const shown = $derived.by(() => {
    const f = filter.trim().toLowerCase();
    return f ? list.filter((x) => x.name.toLowerCase().includes(f) || String(x.id) === f) : list;
  });

  async function open(id: number) {
    if (dirty) {
      toast("Save or discard first.");
      return;
    }
    current = id;
    selected = new Set();
    variant = 0;
    taken = new Set();
    frame = 0;
    const got = await invoke<string | null>("move_script", { id }).catch((e) => (toast(String(e)), null));
    if (current !== id) return;
    saved = got;
    history = got === null ? [] : [m.parse(got)];
    place = 0;
    measured = new Map();
    playNow(true);
  }

  // ---- edits

  /// Puts a new version on the history. `live`: a slider still moving, which
  /// changes the newest version instead of adding one.
  let sliding = false;
  function edit(next: m.Script, moving = false) {
    if (!script || next === script || readOnly) return;
    history = [...history.slice(0, sliding ? place : place + 1), next].slice(-200);
    place = history.length - 1;
    sliding = moving;
    playNow();
  }
  const undo = () => place > 0 && (place--, (sliding = false), playNow());
  const redo = () => place < history.length - 1 && (place++, playNow());

  let selected = $state.raw<Set<number>>(new Set());
  let lastPicked = $state<number | null>(null);
  function select(id: number | null, more: boolean) {
    if (id === null) selected = new Set();
    else if (more) {
      const s = new Set(selected);
      if (!s.delete(id)) s.add(id);
      selected = s;
    } else selected = new Set([id]);
    lastPicked = id;
  }
  const cmdOf = (id: number | null) => {
    if (id === null || !script) return null;
    const s = m.sectionOf(script, id);
    return s ? (s.stop?.id === id ? s.stop : (s.cmds.find((c) => c.id === id) ?? null)) : null;
  };
  const picked = $derived(cmdOf(lastPicked !== null && selected.has(lastPicked) ? lastPicked : ([...selected][0] ?? null)));

  let variant = $state(0);
  let taken = $state.raw<Set<number>>(new Set());
  const variants = $derived(script ? m.variants(script) : []);
  const path = $derived(script ? m.path(script, variant, taken) : []);

  function moveBy(id: number, by: number) {
    if (!script) return;
    let s = script;
    const ids = selected.has(id) ? [...selected] : [id];
    for (const x of ids) s = m.move(s, x, by, measured, m.path(s, variant, taken));
    edit(s);
  }
  function remove(ids = [...selected]) {
    if (!script) return;
    let s = script;
    for (const id of ids) {
      const c = cmdOf(id);
      s = c?.name === "WaitUntilIdle" ? m.removeWait(s, id, measured) : m.remove(s, id);
    }
    if (s === script) toast("The animation needs this one.");
    selected = new Set();
    edit(s);
  }
  /// The section a frame falls in, and the frame in it.
  function sectionAt(at: number): { s: m.Section; at: number } | null {
    const t = m.times({ sections: path }, measured);
    const s = [...path].reverse().find((x) => t.get(x.id)!.start <= at) ?? path[0];
    return s ? { s, at: Math.min(at - t.get(s.id)!.start, s.stop ? s.end : Infinity) } : null;
  }
  function add(name: string, args: string[], when = frame) {
    const here = sectionAt(when);
    if (!script || !here) return;
    if (name === "WaitUntilIdle") {
      const [s, id] = m.addWait(script, here.s.id, here.at, args[0]);
      edit(s);
      select(id, false);
      return;
    }
    // Particles start with the file the animation already uses, loaded
    // before them.
    const keys = path.flatMap((x) => x.cmds).filter((c) => c.name === "LoadParticles").map((c) => c.args[0]);
    const particles = m.track({ name, args } as m.Cmd) === "particles";
    const given = particles ? [keys.at(-1) ?? "161", ...args.slice(1)] : args;
    let s = script;
    if (particles && !keys.length) s = m.add(s, path[0].id, 0, "LoadParticles", ["161"])[0];
    const [next, id] = m.add(s, here.s.id, here.at, name, given);
    edit(next);
    select(id, false);
  }
  function setArg(i: number, v: string, moving: boolean) {
    if (!script || !picked) return;
    let s = m.setArg(script, picked.id, i, v);
    // Another particle file has to be loaded too.
    if (i === 0 && m.track(picked) === "particles" && picked.name !== "LoadParticles" && !s.sections.some((x) => x.cmds.some((c) => c.name === "LoadParticles" && c.args[0] === v))) {
      const first = path[0];
      s = m.add(s, first.id, 0, "LoadParticles", [v])[0];
    }
    edit(s, moving);
  }
  function duplicate() {
    const c = picked;
    const sec = script && c && m.sectionOf(script, c.id);
    if (!script || !c || !sec) return;
    const [s, id] = m.add(script, sec.id, c.at + 4, c.name, [...c.args]);
    edit(s);
    select(id, false);
  }
  /// What can be added: everything, or what goes on one track, at the red
  /// line or at a frame.
  const addMenu = (e: MouseEvent, track?: m.Track, when?: number) => {
    if (readOnly) return;
    const items: Parameters<typeof openMenu>[1] = [];
    let group = "";
    if (!track || track === "camera") {
      for (const [label, view] of CAMERA_VIEWS) items.push({ label, run: () => add("CameraToView", ["1", view, "16", "0", "8"], when) });
      group = "camera";
    }
    // The user's are the target's, on the other Pokemon.
    const own = track === "user" ? "target" : track;
    for (const [t, name, args] of ADD) {
      if ((own && t !== own) || name === "CameraToView") continue;
      if (group && t !== group) items.push("-");
      group = t;
      const given = track === "user" ? [String(m.USER), ...args.slice(1)] : args;
      items.push({ label: titleOf(name), run: () => add(name, given, when) });
    }
    openMenu(e, items);
  };
  const blockMenu = (e: MouseEvent, id: number) => {
    if (!selected.has(id)) select(id, false);
    openMenu(e, [
      { label: "Duplicate", run: duplicate, disabled: readOnly || m.sectionOf(script!, id)?.stop?.id === id },
      { label: "Remove", run: () => remove(), disabled: readOnly },
    ]);
  };

  let sounds = $state.raw(new Map<number, string>());
  once("sound-list", () => invoke<SoundInfo[]>("sounds"))
    .then((l) => (sounds = new Map(l.map((x) => [x.index, x.name.replace(/^SEQ_SE_?/, "").replaceAll("_", " ").toLowerCase()]))))
    .catch(() => {});

  // ---- the preview

  const live = new Live();
  let preview = $state<Preview | null>(null);
  let sound = $state(true);
  let loop = $state(true);
  let speed = $state(1);
  let playing = $state(false);
  let frame = $state(0);
  // Sections' real lengths, from what ran: kept while the section stays as
  // it is.
  let measured = $state.raw(new Map<number, number>());
  const total = $derived(Math.max(1, ...[...m.times({ sections: path }, measured).values()].map((t) => t.start + t.length)));

  const SCREENS = "kenon.animScreens";
  let oneScreen = $state(localStorage.getItem(SCREENS) !== "2");
  const begin = () => live.start(oneScreen, sound);
  function setScreens(one: boolean) {
    oneScreen = one;
    localStorage.setItem(SCREENS, one ? "1" : "2");
    begin();
  }
  onMount(begin);
  $effect(() => {
    if (live.state === "ready")
      untrack(() => {
        preview?.all();
        live.send({ do: "loop", on: loop });
        playNow(true);
      });
  });
  $effect(() => {
    const on = loop;
    untrack(() => live.send({ do: "loop", on }));
  });
  $effect(() => {
    if (live.frame !== null) frame = live.frame;
  });
  /// Plays the script as it is now: on from the start while playing, at the
  /// same frame while paused.
  async function playNow(first = false) {
    if (current === null || !script || !live.can("play")) return;
    if (first) playing = true;
    const at = frame;
    const r = await live.play(m.text(script), current, variant, preview?.from() ?? 0);
    if (r.ok && !playing) live.send({ do: "seek", frame: at });
  }
  function toggle() {
    playing = !playing;
    live.send({ do: playing ? "resume" : "pause" }, "pause");
  }
  function seek(to: number) {
    frame = Math.min(to, total);
    if (!live.can("seek")) return;
    playing = false;
    live.send({ do: "seek", frame });
  }
  const step = (by: number) => (by > 0 && live.can("step") ? ((playing = false), live.send({ do: "step", n: by })) : seek(Math.max(0, frame + by)));
  // What really ran gives the waits their real length.
  $effect(() => {
    if (live.ended === null || !script) return;
    untrack(() => {
      const at = m.lineNumbers(script!);
      const begun = new Map<number, number>();
      for (const s of path) {
        const c = s.cmds[0] ?? s.stop;
        const ran = c && live.ran.get(at.get(c.id) ?? 0);
        if (ran) begun.set(s.id, ran[0] - (c === s.stop ? s.end : c.at));
      }
      const real = new Map<number, number>();
      path.forEach((s, i) => {
        const a = begun.get(s.id);
        const b = path[i + 1] && begun.get(path[i + 1].id);
        if (a !== undefined && b !== undefined && b > a) real.set(s.id, b - a);
      });
      measured = real;
    });
  });

  async function inWindow() {
    if (current === null) return;
    if (dirty) return void toast("Save first.");
    try {
      lastRun.kind = "preview";
      await startEidos("preview_move", { id: current, species: null });
    } catch (e) {
      toast(String(e));
    }
  }
  let audio: HTMLAudioElement | null = null;
  function hear(id: number) {
    audio?.pause();
    audio = new Audio(asset(`sound/${id}?seconds=10`, version));
    audio.play().catch(() => {});
  }

  // ---- the script as text

  let side = $state<"settings" | "script">("settings");
  let typed = $state("");
  let markers = $state<Marker[]>([]);
  // The text follows the timeline, and the timeline what is typed.
  $effect(() => {
    const t = text;
    untrack(() => {
      if (side === "script" && typed !== t) typed = t;
    });
  });
  const watched = debounced(() => typed, 250);
  $effect(() => {
    const t = watched.value;
    if (side !== "script") return;
    untrack(() => {
      if (!script || t === text) return;
      invoke<[number, string] | null>("check_effect_script", { text: t })
        .then((p) => {
          if (t !== typed) return;
          markers = p ? [{ line: p[0], start: 1, end: 200, severity: "error", message: p[1] }] : [];
          if (!p) edit(m.parse(t));
        })
        .catch(() => {});
    });
  });
  function showSide(to: typeof side) {
    side = to;
    typed = text;
    markers = [];
  }

  // ---- saving

  async function run(what: () => Promise<unknown>, done: string) {
    busy = true;
    try {
      await what();
      await loadList();
      onSaved();
      sfx("save");
      toast(done);
    } catch (e) {
      toast(String(e));
    } finally {
      busy = false;
    }
  }
  const nameOf = (id: number | null) => (id === null ? "" : (names[id] ?? `Move ${id}`));
  const save = () =>
    dirty &&
    run(async () => {
      const t = text;
      await invoke("set_move_script", { id: current, text: t });
      saved = t;
    }, `Saved ${nameOf(current)}'s animation`);
  function discard() {
    if (saved === null) return;
    history = [m.parse(saved)];
    place = 0;
    selected = new Set();
    playNow();
  }
  /// Puts another move's animation in this one's place.
  function copy() {
    const from = copyFrom;
    const id = current!;
    run(async () => {
      await invoke("copy_move_script", { id, from });
      saved = null;
      history = [];
      await open(id);
    }, `Copied ${nameOf(from)}'s animation`);
  }
  const playable = $derived(list.filter((x) => x.id <= LAST || own.has(x.id)).map((x): [number, string] => [x.id, x.name]));

  function keys(e: KeyboardEvent) {
    const typing = (e.target as HTMLElement).closest("input:not([type=range]), textarea, select, .monaco-editor");
    if (e.ctrlKey && e.key.toLowerCase() === "s") return e.preventDefault(), void save();
    if (typing) return;
    if (e.ctrlKey && e.key.toLowerCase() === "z") e.preventDefault(), e.shiftKey ? redo() : undo();
    else if (e.ctrlKey && e.key.toLowerCase() === "y") e.preventDefault(), redo();
    else if (e.key === "Delete" && selected.size) remove();
    else if (e.key === " " && !(e.target as HTMLElement).closest("button")) e.preventDefault(), toggle();
    else if (e.key === "ArrowLeft" || e.key === "ArrowRight") {
      if ((e.target as HTMLElement).closest("input")) return;
      e.preventDefault();
      const by = (e.key === "ArrowLeft" ? -1 : 1) * (e.shiftKey ? 10 : 1);
      if (selected.size && !readOnly) moveBy([...selected][0], by);
      else step(by);
    }
  }
  const startOf = $derived.by(() => {
    if (!picked || !script) return 0;
    const s = m.sectionOf(script, picked.id);
    return s ? (m.times({ sections: path }, measured).get(s.id)?.start ?? 0) + (picked === s.stop ? s.end : picked.at) : 0;
  });
  const jumps = $derived(path.filter((s) => s.stop?.name.startsWith("JumpIf")));
</script>

<svelte:window onkeydown={keys} />

<div class="page">
  <aside>
    <div class="list-head"><input class="search" placeholder="Search {list.length} moves" bind:value={filter} /></div>
    <VirtualList items={shown} height={34} key={(x) => x.id} label="Moves">
      {#snippet row(x)}
        <button class="item" class:on={x.id === current} onclick={() => x.id !== current && open(x.id)}>
          {#if moveIcon(x.id)}<img class="px" src={moveIcon(x.id)} alt="" />{/if}
          <span class="who">{x.name}</span>
          {#if x.id > LAST && !own.has(x.id)}<span class="muted none">None</span>{/if}
        </button>
      {/snippet}
    </VirtualList>
  </aside>

  <section class="main">
    <header>
      <h2>{nameOf(current)}</h2>
      {#if variants.length > 1}
        <select aria-label="Variant" value={String(variant)} onchange={(e) => ((variant = Number(e.currentTarget.value)), playNow(true))}>
          {#each variants as _, i}<option value={String(i)}>Variant {i + 1}</option>{/each}
        </select>
      {/if}
      {#each jumps as j, i (j.id)}
        <label class="check" title="Show the other side of this jump">
          <input
            type="checkbox"
            checked={taken.has(j.id)}
            onchange={() => {
              const t = new Set(taken);
              if (!t.delete(j.id)) t.add(j.id);
              taken = t;
            }}
          />
          Jump {i + 1}
        </label>
      {/each}
      <div class="spacer"></div>
      {#if !readOnly && script}
        <button onclick={(e) => addMenu(e)} disabled={readOnly}>Add</button>
        <button disabled={place === 0} onclick={undo}>Undo</button>
        <button disabled={place >= history.length - 1} onclick={redo}>Redo</button>
        <button disabled={!dirty || busy} onclick={discard}>Discard</button>
        <button class="primary" disabled={!dirty || busy} onclick={save}>Save</button>
      {/if}
    </header>

    {#if script}
      <div class="top">
        <Preview bind:this={preview} {live} {frame} {total} {playing} bind:loop bind:speed bind:sound {oneScreen} onScreens={setScreens} onPlay={toggle} onStep={step} onSeek={seek} onRestart={begin} onWindow={inWindow} />
        <div class="side">
          <div class="sec-tabs" role="tablist">
            <button role="tab" aria-selected={side === "settings"} onclick={() => showSide("settings")}>Settings</button>
            <button role="tab" aria-selected={side === "script"} onclick={() => showSide("script")}>Script</button>
          </div>
          {#if side === "script"}
            <div class="code"><CodeEditor bind:value={typed} language={EFFECT_LANGUAGE} {markers} {readOnly} onSave={save} label="Animation script" /></div>
          {:else if picked}
            {#key picked.id}
              <Inspector cmd={picked} at={startOf} many={selected.size} {readOnly} onArg={setArg} onRemove={() => remove()} onDuplicate={m.sectionOf(script, picked.id)?.stop?.id === picked.id ? null : duplicate} onHear={hear} />
            {/key}
          {:else}
            <div class="empty">
              <p class="muted">Select a block on the timeline, or add one with + on its row.</p>
              {#if !readOnly}
                <div class="from">
                  <span class="muted">Replace with the animation of</span>
                  <SearchSelect bind:value={copyFrom} options={playable} label="Move" icon={moveIcon} />
                  <button disabled={busy || dirty || copyFrom === current} onclick={copy}>Replace</button>
                </div>
              {/if}
            </div>
          {/if}
        </div>
      </div>
      <Timeline of="{current}/{variant}" {sounds} sections={path} {measured} {selected} {frame} {readOnly} onSelect={select} onSeek={seek} onMove={moveBy} onStretch={(c, n) => script && edit(m.setLength(script, c, n))} onMenu={blockMenu} onAdd={addMenu} />
    {:else if current !== null}
      <div class="empty wide">
        <p>{nameOf(current)} has no animation of its own.</p>
        {#if !readOnly}
          <div class="from">
            <span class="muted">Start from</span>
            <SearchSelect bind:value={copyFrom} options={playable} label="Move" icon={moveIcon} />
            <button class="primary" disabled={busy} onclick={copy}>Create animation</button>
          </div>
        {/if}
      </div>
    {/if}
  </section>
</div>

<style>
  .page {
    display: grid;
    grid-template-columns: 13rem minmax(0, 1fr);
    height: 100%;
  }
  aside {
    display: grid;
    grid-template-rows: auto minmax(0, 1fr);
    min-height: 0;
    border-right: 2px solid var(--outline);
    background: var(--panel);
  }
  .list-head {
    padding: 0.7rem 0.8rem 0.5rem;
  }
  .item {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0 0.7rem;
    text-align: left;
    background: none;
    border: none;
    box-shadow: none;
  }
  .item.on {
    background: color-mix(in srgb, var(--accent) 18%, transparent);
  }
  .item img {
    width: 32px;
    flex: none;
  }
  .who {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .none {
    font-size: 0.75rem;
  }
  .main {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    grid-template-rows: auto minmax(0, 1.5fr) minmax(10rem, 1fr);
    min-width: 0;
    min-height: 0;
  }
  header {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0.5rem 0.9rem;
    border-bottom: 2px solid var(--outline);
  }
  header h2 {
    margin: 0 0.4rem 0 0;
    white-space: nowrap;
  }
  header button,
  header select {
    padding: 0.25rem 0.7rem;
  }
  .spacer {
    flex: 1;
  }
  .check {
    display: flex;
    align-items: center;
    gap: 0.3rem;
    font-size: 0.85rem;
  }
  .top {
    display: grid;
    grid-template-columns: minmax(0, 1fr) clamp(16rem, 27%, 21rem);
    min-height: 0;
  }
  .side {
    display: grid;
    grid-template-rows: auto minmax(0, 1fr);
    min-height: 0;
    border-left: 2px solid var(--outline);
  }
  .code {
    min-height: 0;
  }
  .empty {
    padding: 0.9rem;
  }
  .empty p {
    margin: 0 0 0.9rem;
  }
  .empty.wide {
    grid-row: 2 / -1;
  }
  .from {
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 0.45rem;
    max-width: 19rem;
  }
</style>
