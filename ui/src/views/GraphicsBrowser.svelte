<script lang="ts">
  import { firstIcon } from "../lib/game.svelte";
  import { archiveLabel } from "../lib/archiveLabels";
  import { onMount } from "svelte";
  import {
    archives,
    asset,
    changedMembers,
    members,
    namedSheets,
    screens,
    type ArchiveInfo,
    type MemberInfo,
    type NamedSheet,
    type Ref,
  } from "../lib/backend";
  import { play } from "../lib/sfx";
  import PixelEditor from "./PixelEditor.svelte";
  import RigPlayer from "./RigPlayer.svelte";
  import BattleAnimation from "../lib/BattleAnimation.svelte";
  import VirtualList from "../lib/VirtualList.svelte";
  import Thumb from "../lib/Thumb.svelte";
  import { debounced, forget } from "morphe/cache.svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { reloadIcons } from "../lib/icons.svelte";
  import { openMenu, toast } from "morphe/menu.svelte";
  import { pictureMenu, picturePath, type Picture } from "../lib/graphicsMenu";

  let {
    archive,
    start,
    readOnly,
    version,
    onSaved,
  }: {
    archive: number | null;
    /// The sheet member to open first (a link from another screen).
    start?: number;
    readOnly: boolean;
    version: number;
    onSaved: () => void;
  } = $props();

  // One picture of the list: a named sheet when the archive's layout is
  // known (names read from the ROM), else a bare member.
  interface Item {
    key: string;
    label: string;
    chr: number;
    pal: number | null;
    palettes: [string, number][];
    offset: number;
    /// Known layout: a cell bank, null for a plain picture, undefined to find.
    cells?: number | null;
    anims?: number | null;
    /// Picture, cells, animation, multi-cell (and a multi-cell animation).
    rig?: number[] | null;
    /// A background screen drawn with this sheet.
    scr?: number;
  }

  // The archive shown; fixed per category (the view is rebuilt on a new one).
  // svelte-ignore state_referenced_locally
  let arc = $state<number | null>(archive);
  let choices = $state<ArchiveInfo[]>([]);
  let list = $state<MemberInfo[]>([]);
  let items = $state<Item[]>([]);
  let selected = $state<Item | null>(null);
  let listEl = $state<VirtualList<Item> | undefined>(undefined);
  let palette = $state<number | null>(null);
  let filter = $state("");
  let error = $state<string | null>(null);
  // Battle sprites: edit the still picture, or the frame the animation shows.
  /// The trainer graphic whose animation window is open.
  let animating = $state<number | null>(null);
  let editMode = $state<"picture" | "animation">("picture");
  let rigFrameIndex = $state(0);
  // Badge the animated pictures when only some of the list has one.
  const animated = (i: Item) => !!i.rig || (i.anims !== undefined && i.anims !== null);
  const someAnimated = $derived(items.some(animated) && !items.every(animated));
  let changedSet = $state<Set<number>>(new Set());
  let loaded = $state(false);
  // Unsaved edits in the editor, and the move the user asked for meanwhile.
  let dirty = $state(false);
  let pending = $state<{ label: string; run: () => void } | null>(null);
  let loadId = 0;

  // Runs `run` now, or after the user agrees to drop the unsaved edits.
  function guard(label: string, run: () => void): boolean {
    if (!dirty) {
      run();
      return true;
    }
    pending = { label, run };
    play("select");
    return false;
  }

  // Edits were saved or reverted: refresh which pictures show as changed.
  let seenVersion = -1;
  $effect(() => {
    const v = version;
    if (seenVersion === -1) seenVersion = v;
    if (v === seenVersion) return;
    seenVersion = v;
    if (arc !== null) changedMembers(arc).then((c) => (changedSet = new Set(c))).catch(() => {});
  });

  const palettes = $derived(list.filter((m) => m.kind === "NCLR"));
  const query = debounced(() => filter);
  const shown = $derived.by(() => {
    const q = query.value.trim().toLowerCase();
    return q ? items.filter((i) => i.label.toLowerCase().includes(q)) : items;
  });

  // The palette a bare sheet is drawn with by default: the nearest palette
  // before it in the archive, else the nearest after.
  function pairedPalette(ms: MemberInfo[], index: number): number | null {
    let before: number | null = null;
    let after: number | null = null;
    for (const p of ms) {
      if (p.kind !== "NCLR") continue;
      if (p.index < index) before = p.index;
      else if (after === null) after = p.index;
    }
    return before ?? after;
  }

  async function load(id: number) {
    const mine = ++loadId;
    error = null;
    loaded = false;
    list = [];
    items = [];
    selected = null;
    dirty = false;
    try {
      changedMembers(id).then((c) => mine === loadId && (changedSet = new Set(c))).catch(() => {});
      // A named archive lists at once; only a bare one needs the full
      // member listing (to find its sheets and palettes).
      const named = await namedSheets(id);
      const ms = named ? [] : await members(id);
      const scrs = named ? [] : await screens(id);
      if (mine !== loadId) return;
      list = ms;
      // Bare archives: the assembled screens first (menus are built from
      // them), then each sheet on its own.
      const screenItems: Item[] = scrs.map((s) => ({
        key: `s${s.scr}`,
        label: `Screen #${s.scr} (${s.width}x${s.height})`,
        chr: s.chr,
        pal: s.pal,
        palettes: [],
        offset: 0,
        scr: s.scr,
      }));
      items = named
        ? named.map((n: NamedSheet) => ({
            key: `${n.chr}:${n.label}`,
            label: n.label,
            chr: n.chr,
            pal: n.pal,
            palettes: [["Normal", n.pal] as [string, number], ...n.palettes],
            offset: n.paletteOffset,
            cells: n.cells,
            anims: n.anims,
            rig: n.rig,
          }))
        : ms
            .filter((m) => m.kind === "NCGR")
            .map((m) => ({
              key: String(m.index),
              label: `#${m.index}`,
              chr: m.index,
              pal: pairedPalette(ms, m.index),
              palettes: [],
              offset: 0,
            }));
      if (!named) items = [...screenItems, ...items];
      const first = (start !== undefined && items.find((i) => i.chr === start)) || items[0];
      if (first) {
        choose(first, false);
        // A link's picture: scrolled into view once the list draws.
        if (start !== undefined) setTimeout(() => listEl?.reveal(items.indexOf(first)));
      }
      loaded = true;
    } catch (e) {
      if (mine === loadId) error = String(e);
    }
  }

  // Pokemon icons (a/0/0/7): which of the shared icon palettes an icon uses
  // (eidos icon_palette.txt; the game uses 0 to 2). Members 7 + 2n are
  // icon n, 8 + 2n its female icon.
  const iconOf = (chr: number) => ({ n: Math.floor((chr - firstIcon()) / 2), female: (chr - firstIcon()) % 2 === 1 });
  async function setIconPalette(p: number) {
    if (!selected || arc !== 7) return;
    const { n, female } = iconOf(selected.chr);
    try {
      const [male, fem] = await invoke<[number, number]>("icon_palette", { icon: n });
      await invoke("set_icon_palette", { icon: n, male: female ? male : p, female: female ? p : fem });
      const updated = { ...selected, offset: p };
      items = items.map((it) => (it === selected ? updated : it));
      selected = updated;
      forget(`named/${arc}`);
      reloadIcons();
      play("save");
      onSaved();
    } catch (e) {
      toast(String(e));
    }
  }

  function choose(item: Item, sound = true) {
    if (item === selected) return;
    // Opens it now, or once unsaved edits are dropped (guard runs it once).
    guard(`open ${item.label}`, () => {
      if (sound) play("select");
      dirty = false;
      selected = item;
      palette = item.pal;
    });
  }

  function setMode(m: "picture" | "animation") {
    if (m === editMode) return;
    guard("change what is edited", () => {
      dirty = false;
      editMode = m;
      play("select");
    });
  }

  function setPalette(i: number) {
    guard("change the palette", () => {
      dirty = false;
      palette = i;
    });
  }

  async function addTrainerSprite() {
    if (arc !== 72 && arc !== 73) return;
    const copyFrom = selected ? Math.floor(selected.chr / 8) : 0;
    try {
      const slot = await invoke<number>("add_trainer_sprite", { arc, copyFrom });
      forget(`named/${arc}`);
      forget(`members/${arc}`);
      play("save");
      onSaved();
      await load(arc);
      const targetChr = arc === 73 ? slot * 8 + 1 : slot * 8;
      const added = items.find((i) => i.chr === targetChr);
      if (added) {
        choose(added, false);
        setTimeout(() => listEl?.reveal(items.indexOf(added)));
      }
      const kind = arc === 73 ? "back" : "front";
      toast(`Added trainer ${kind} sprite #${slot}`);
    } catch (e) {
      toast(String(e));
    }
  }

  function keep() {
    pending = null;
    play("cancel");
  }

  function discard() {
    const p = pending;
    pending = null;
    dirty = false;
    p?.run();
  }

  onMount(async () => {
    if (arc === null) {
      choices = (await archives()).filter((a) => a.kinds["NCGR"]);
      arc = choices[0]?.id ?? null;
    }
    if (arc !== null) await load(arc);
  });

  const picture = (i: Item, pal = i.pal): Picture => ({
    arc: arc ?? 0,
    label: i.label,
    chr: i.chr,
    pal,
    offset: i.offset,
    cells: i.cells,
    anims: i.anims,
    rig: i.rig,
    scr: i.scr,
  });
  const thumb = (i: Item) => {
    const path = picturePath(picture(i));
    return path ? asset(path, version) : "";
  };
  const changed = (chr: number) => changedSet.has(chr);
  // The bridge path of a rig: picture, palette, then its banks.
  const rigPath = (rig: number[], pal: number) =>
    [rig[0], pal, ...rig.slice(1)].map((m) => `${arc}:${m}`).join("/");

  const menuFor = (e: MouseEvent, i: Item) =>
    arc !== null &&
    openMenu(e, pictureMenu(picture(i), { changed: changed(i.chr), readOnly, onChanged: onSaved }));

  const chr = $derived<Ref | null>(arc !== null && selected ? [arc, selected.chr] : null);
  const pal = $derived<Ref | null>(arc !== null && palette !== null ? [arc, palette] : null);
</script>

<div class="browser">
  <aside class="list">
    {#if archive === null}
      <label class="pick">
        <span class="muted">Archive</span>
        <select
          value={arc}
          onchange={(e) => {
            const el = e.currentTarget as HTMLSelectElement;
            const next = Number(el.value);
            // Refused: put the old archive back in the box.
            const ok = guard("open another archive", () => {
              arc = next;
              play("select");
              load(next);
              el.value = String(next);
            });
            if (!ok) el.value = String(arc);
          }}
        >
          {#each choices as a}
            <option value={a.id}>{archiveLabel(a.id)} ({a.kinds["NCGR"]} pictures)</option>
          {/each}
        </select>
      </label>
    {/if}
    <input
      class="search"
      placeholder="Search {items.length} pictures"
      aria-label="Search pictures"
      bind:value={filter}
      onkeydown={(e) => e.key === "Escape" && (filter = "")}
    />
    {#if (arc === 72 || arc === 73) && !readOnly}
      <button class="add-sprite" onclick={addTrainerSprite}>
        + Add {arc === 73 ? "back" : "front"} sprite
      </button>
    {/if}
    <VirtualList bind:this={listEl} items={shown} height={54} key={(i) => i.key} label="Pictures">
      {#snippet row(item)}
        <button class="row-item sheet" role="option" aria-selected={item === selected} onclick={() => choose(item)} oncontextmenu={(e) => menuFor(e, item)}>
          <span class="thumb"><Thumb src={thumb(item)} /></span>
          <span class="label">{item.label}</span>
          {#if someAnimated && animated(item)}<span class="tag">animated</span>{/if}
          {#if changed(item.chr)}<span class="tag changed">changed</span>{/if}
        </button>
      {/snippet}
      {#snippet empty()}
        <p class="muted empty">{error ?? (!loaded ? "Loading..." : items.length ? "Nothing matches." : "No pictures here.")}</p>
      {/snippet}
    </VirtualList>
  </aside>

  <section class="editor">
    {#if pending}
      <div class="unsaved window" role="alert">
        <span>Unsaved edits. Discard them to {pending.label}?</span>
        <button onclick={keep}>Keep editing</button>
        <button class="primary" onclick={discard}>Discard</button>
      </div>
    {/if}
    {#if chr && pal && selected}
      {#if selected.rig && arc !== null}
        {#key `${selected.rig[0]}/${pal[1]}/${version}`}
          <RigPlayer
            path={rigPath(selected.rig, pal[1])}
            pause={editMode === "animation"}
            onFrame={(f) => (rigFrameIndex = f)}
          >
            <div class="mode" role="radiogroup" aria-label="Edit">
              <button class:primary={editMode === "picture"} aria-pressed={editMode === "picture"} title="Edit the still picture" onclick={() => setMode("picture")}>Picture</button>
              <button class:primary={editMode === "animation"} aria-pressed={editMode === "animation"} title="Edit the frame shown; step with Prev and Next" onclick={() => setMode("animation")}>Animation</button>
            </div>
          </RigPlayer>
        {/key}
      {/if}
      {#if arc === 72 && !readOnly && chr[1] % 8 === 0}
        <div class="iconpal">
          <button onclick={() => (animating = chr![1] / 8)}>Animation from GIF or pictures...</button>
        </div>
      {/if}
      {#if arc === 7 && !readOnly}
        <div class="iconpal" role="radiogroup" aria-label="Icon palette">
          <span class="muted">Icon palette</span>
          {#each [0, 1, 2] as p}
            <button class:primary={selected.offset === p} aria-checked={selected.offset === p} role="radio" onclick={() => setIconPalette(p)}>{p}</button>
          {/each}
        </div>
      {/if}
      {#key `${selected.key}/${chr.join(":")}/${pal.join(":")}/${editMode}/${selected.offset}`}
        {@const rig = editMode === "animation" && selected.rig && arc !== null ? selected.rig : null}
        <PixelEditor
          chr={rig ? [arc!, rig[0]] : chr}
          rigFrame={rig
            ? { cer: [arc!, rig[1]], anr: [arc!, rig[2]], mcr: [arc!, rig[3]], mna: rig[4] !== undefined ? ([arc!, rig[4]] as [number, number]) : null, frame: rigFrameIndex }
            : null}
          {pal}
          picture={picture(selected, pal[1])}
          {version}
          bind:dirty
          {readOnly}
          changed={changed(selected.chr)}
          palettes={selected.palettes.length ? selected.palettes : palettes.map((p) => [`#${p.index}`, p.index] as [string, number])}
          paletteOffset={selected.offset}
          screen={selected.scr !== undefined && arc !== null && !rig ? ([arc, selected.scr] as [number, number]) : null}
          cells={selected.cells}
          anims={selected.anims}
          onPalette={setPalette}
          {onSaved}
        />
      {/key}
    {:else if chr}
      <p class="muted pad">No palette for this sheet.</p>
    {:else}
      <p class="muted pad">Choose a picture.</p>
    {/if}
  </section>
</div>

{#if animating !== null}
  <BattleAnimation slot={animating} name={selected?.label ?? ""} trainer onDone={onSaved} onClose={() => (animating = null)} />
{/if}

<style>
  /* Which shared palette a Pokemon icon uses: 0, 1 or 2. */
  .iconpal {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    padding: 0.5rem 1rem;
    border-bottom: 1px solid var(--rim);
  }
  .iconpal span {
    margin-right: 0.3rem;
    font-size: 0.85rem;
  }
  .iconpal button {
    min-width: 2.2rem;
    padding: 0.2rem 0.5rem;
  }
  .browser {
    display: grid;
    grid-template-columns: 17rem minmax(0, 1fr);
    height: 100%;
  }
  .list {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    padding: 0.75rem;
    min-height: 0;
    border-right: 2px solid var(--outline);
  }
  .pick {
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
  }
  .pick select {
    max-width: 100%;
    min-width: 0;
  }
  .sheet .thumb {
    width: 64px;
    height: 48px;
    display: grid;
    place-items: center;
    background: var(--bg);
    border-radius: 4px;
    overflow: hidden;
    flex: none;
  }
  .sheet .thumb :global(img) {
    max-width: 64px;
    max-height: 48px;
  }
  .empty,
  .pad {
    padding: 1rem;
  }
  .editor {
    min-width: 0;
    min-height: 0;
    overflow: hidden;
    display: flex;
    flex-direction: column;
  }
  .unsaved {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.6rem;
    margin: 0.4rem 0.9rem 0;
    padding: 0.4rem 0.75rem;
    flex: none;
  }
  .unsaved span {
    flex: 1;
    min-width: 12rem;
  }
  .mode {
    display: flex;
    gap: 0.25rem;
    margin-left: auto;
  }
  .mode button {
    padding: 0.2rem 0.7rem;
  }
  .editor > :global(.pixel-editor) {
    flex: 1;
    min-height: 0;
    height: auto;
  }
</style>
