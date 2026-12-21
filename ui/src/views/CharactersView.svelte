<script lang="ts">
  // The overworld's characters (core overworld.rs): every person and
  // Pokemon the field can place, with its sprite. A sprite changes and a
  // character is added through eidos/tables/overworld.txt and a PNG sheet
  // in eidos/sprites.
  import { invoke } from "@tauri-apps/api/core";
  import { open } from "@tauri-apps/plugin-dialog";
  import { debounced, forget } from "morphe/cache.svelte";
  import { openMenu, toast } from "morphe/menu.svelte";
  import { characterFrame, characterPics } from "../lib/characterPics.svelte";
  import { copyText, guarded, savePng } from "../lib/exporter";
  import { play } from "../lib/sfx";
  import VirtualList from "../lib/VirtualList.svelte";

  let { version, readOnly, onSaved }: { version: number; readOnly: boolean; onSaved: () => void } = $props();

  interface Character {
    code: number;
    name: string | null;
    kind: "game" | "row" | "new";
    sprite: boolean;
    variable: boolean;
    frames: number;
    width: number;
    height: number;
    like: number | null;
    replaced: boolean;
    problem: string | null;
  }

  let all = $state<Character[]>([]);
  let current = $state<number | null>(null);
  let filter = $state("");
  let onlyMod = $state(false);
  let error = $state<string | null>(null);
  let busy = $state(false);
  let nameDraft = $state("");

  async function load(select: number | null = current) {
    try {
      all = await invoke<Character[]>("characters");
      error = null;
      current = select !== null && all.some((c) => c.code === select) ? select : (all.find((c) => c.frames > 0)?.code ?? null);
    } catch (e) {
      error = String(e);
    }
  }

  $effect(() => {
    // (an undo in the changes list bumps `version`)
    void version;
    characterPics.version++;
    load();
  });

  const hex = (code: number) => `0x${code.toString(16).toUpperCase().padStart(4, "0")}`;
  const nameOf = (c: Character) => c.name || (c.kind === "new" ? "New character" : `Character ${hex(c.code)}`);
  const byCode = $derived(new Map(all.map((c) => [c.code, c])));
  const nameOfCode = (code: number) => {
    const c = byCode.get(code);
    return c ? nameOf(c) : `Character ${hex(code)}`;
  };
  const selected = $derived(current === null ? null : (byCode.get(current) ?? null));
  const fromMod = (c: Character) => c.kind !== "game" || c.replaced || !!c.problem;

  const query = debounced(() => filter);
  const shown = $derived.by(() => {
    const q = query.value.trim().toLowerCase();
    return all.filter(
      (c) => (!onlyMod || fromMod(c)) && (!q || nameOf(c).toLowerCase().includes(q) || hex(c.code).toLowerCase().includes(q)),
    );
  });

  $effect(() => {
    nameDraft = selected?.name ?? "";
  });

  // The frame facing down (core zonemap::sprite_frame).
  const downFrame = (frames: number) => (frames >= 12 ? 3 : frames >= 7 ? 2 : 0);
  const pic = characterFrame;
  const frameList = (c: Character) => Array.from({ length: c.frames }, (_, i) => i);

  async function changed(select: number | null = current) {
    forget("objsprites");
    characterPics.version++;
    await load(select);
    onSaved();
  }

  async function run(what: () => Promise<unknown>, done: string, select?: number) {
    busy = true;
    try {
      await what();
      play("save");
      toast(done);
      await changed(select ?? current);
    } catch (e) {
      play("cancel");
      toast(String(e), true);
    } finally {
      busy = false;
    }
  }

  async function choosePng(): Promise<string | null> {
    const path = await open({ title: "Choose a PNG sheet", filters: [{ name: "PNG picture", extensions: ["png"] }] });
    return typeof path === "string" ? path : null;
  }

  async function replace(c: Character) {
    const path = await choosePng();
    if (path) await run(() => invoke("set_character_sprite", { code: c.code, path }), "Sprite replaced");
  }

  async function addLike(c: Character) {
    const path = await choosePng();
    if (!path) return;
    busy = true;
    try {
      const code = await invoke<number>("add_overworld_character", { like: c.code, path, name: "" });
      play("save");
      toast(`Added ${hex(code)}`);
      await changed(code);
    } catch (e) {
      play("cancel");
      toast(String(e), true);
    } finally {
      busy = false;
    }
  }

  const restore = (c: Character) => run(() => invoke("restore_character", { code: c.code }), "Game sprite restored");
  const remove = (c: Character) => run(() => invoke("remove_character", { code: c.code }), "Character removed", c.like ?? undefined);

  async function rename(c: Character) {
    const name = nameDraft.trim();
    if (name === (c.name ?? "")) return;
    await run(() => invoke("rename_character", { code: c.code, name }), "Renamed");
  }

  const saveSheet = (c: Character) => savePng(`charactersheet/${c.code}`, `${nameOf(c)} ${hex(c.code)}`);

  const rowMenu = (e: MouseEvent, c: Character) =>
    openMenu(e, [
      ...(c.frames > 0 ? [{ label: "Save sprite sheet", run: guarded(() => saveSheet(c)) }] : []),
      ...(!readOnly && c.sprite ? [{ label: "Replace sprite", run: () => replace(c) }, { label: "Add character like this one", run: () => addLike(c) }] : []),
      "-",
      { label: "Copy code", run: () => copyText(hex(c.code)) },
    ]);

  const canChange = (c: Character) => !readOnly && c.sprite && !busy;
</script>

<div class="characters">
  <aside class="list">
    <div class="filters">
      <input
        class="search"
        placeholder="Search {all.length} characters"
        aria-label="Search characters"
        bind:value={filter}
        onkeydown={(e) => e.key === "Escape" && filter && ((filter = ""), e.stopPropagation())}
      />
      <label class="only"><input type="checkbox" bind:checked={onlyMod} /> Changed or added</label>
    </div>
    <VirtualList items={shown} height={44} key={(c) => c.code} label="Characters">
      {#snippet row(c)}
        <button class="row-item" aria-current={c.code === current} onclick={() => ((current = c.code), play("select"))} oncontextmenu={(e) => rowMenu(e, c)}>
          <span class="thumb">{#if c.frames > 0}<img src={pic(c.code, downFrame(c.frames))} alt="" loading="lazy" />{/if}</span>
          <span class="label">{nameOf(c)}</span>
          {#if c.problem}<span class="tag bad" title={c.problem}>Not loaded</span>
          {:else if c.kind === "new"}<span class="tag">New</span>
          {:else if c.replaced}<span class="tag">Changed</span>{/if}
        </button>
      {/snippet}
      {#snippet empty()}
        <p class="muted pad">{error ?? (all.length ? "Nothing matches." : "Loading...")}</p>
      {/snippet}
    </VirtualList>
  </aside>

  <section class="body">
    {#if selected}
      {@const c = selected}
      <div class="head">
        {#if c.kind === "new" || c.replaced || c.problem}
          <input
            class="name"
            aria-label="Name"
            placeholder={nameOf(c)}
            disabled={readOnly || busy}
            bind:value={nameDraft}
            onblur={() => rename(c)}
            onkeydown={(e) => e.key === "Enter" && (e.currentTarget as HTMLInputElement).blur()}
          />
        {:else}
          <h2 class="title">{nameOf(c)}</h2>
        {/if}
        <span class="muted code">{hex(c.code)}</span>
      </div>

      <div class="detail">
        {#if c.problem}
          <p class="problem">eidos skips this character's line: {c.problem}</p>
        {/if}

        {#if c.frames > 0}
          <div class="frames">
            {#each frameList(c) as f (f)}
              <img class="frame" src={pic(c.code, f)} alt="Frame {f + 1}" style="width: {c.width * 3}px; height: {c.height * 3}px" />
            {/each}
          </div>
          <p class="muted">
            {c.frames} frames of {c.width}x{c.height}{#if c.like !== null}. Copies {nameOfCode(c.like)}: size, shadow and walk{/if}.
          </p>
        {:else if c.variable}
          <p class="muted">The game picks this look from a script variable.</p>
        {:else}
          <p class="muted">Drawn as a 3D model.</p>
        {/if}

        {#if c.variable && c.frames > 0}
          <p class="muted">The game picks this look from a script variable, so its sprite stays.</p>
        {/if}

        <div class="actions">
          {#if c.sprite}
            <button disabled={!canChange(c)} onclick={() => replace(c)}>Replace sprite</button>
          {/if}
          {#if c.frames > 0}
            <button onclick={guarded(() => saveSheet(c))}>Save sprite sheet</button>
          {/if}
          {#if c.sprite}
            <button disabled={!canChange(c)} onclick={() => addLike(c)}>Add character like this one</button>
          {/if}
          {#if c.kind !== "new" && (c.replaced || c.problem)}
            <button disabled={readOnly || busy} onclick={() => restore(c)}>Restore game sprite</button>
          {/if}
          {#if c.kind === "new"}
            <button class="danger" disabled={readOnly || busy} onclick={() => remove(c)}>Remove character</button>
          {/if}
        </div>

        {#if c.sprite}
          <p class="muted small">
            A sheet holds the {c.frames} frames left to right, {c.width}x{c.height} each, with at most 15 colours and see-through
            pixels. Save the sprite sheet to start from the current one. Requires eidos 0.2.14 or later.
          </p>
        {/if}
      </div>
    {:else}
      <p class="muted pad">{error ?? ""}</p>
    {/if}
  </section>
</div>

<style>
  .characters {
    display: grid;
    grid-template-columns: 17rem minmax(0, 1fr);
    height: 100%;
  }
  .list {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    padding: 0.75rem 0.5rem;
    min-height: 0;
    border-right: 2px solid var(--outline);
  }
  .filters {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }
  .only {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    font-size: 0.85rem;
  }
  .list :global(.row-item) {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }
  .thumb {
    flex: none;
    width: 32px;
    height: 32px;
    display: grid;
    place-items: center;
  }
  .thumb img {
    max-width: 32px;
    max-height: 32px;
    image-rendering: pixelated;
  }
  .label {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .tag {
    flex: none;
    font-size: 0.7rem;
    padding: 0.05rem 0.4rem;
    border-radius: 999px;
    border: 1px solid var(--outline);
  }
  .tag.bad {
    border-color: var(--bad);
    color: var(--bad);
  }
  .body {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }
  .head {
    display: flex;
    align-items: baseline;
    gap: 0.75rem;
    padding: 0.75rem 1rem;
    border-bottom: 2px solid var(--outline);
  }
  .title {
    margin: 0;
    font-size: 1.1rem;
  }
  .name {
    font-size: 1.05rem;
    width: min(20rem, 100%);
  }
  .code {
    font-variant-numeric: tabular-nums;
  }
  .detail {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 1rem;
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
  }
  .frames {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
  }
  .frame {
    image-rendering: pixelated;
    background: repeating-conic-gradient(var(--stage-check) 0 25%, var(--stage) 0 50%) 0 0 / 12px 12px;
    border-radius: 4px;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
  }
  .problem {
    margin: 0;
    padding: 0.5rem 0.75rem;
    border: 2px solid var(--bad);
    border-radius: 6px;
  }
  .detail p {
    margin: 0;
  }
  .small {
    font-size: 0.85rem;
    max-width: 48rem;
  }
  .pad {
    padding: 1rem;
  }
</style>
