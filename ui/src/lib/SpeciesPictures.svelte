<script lang="ts">
  // Every picture of one Pokemon (or form slot) in one place: battle
  // sprites (a/0/0/4, 20 members per slot), party icons (a/0/0/7, 7 + 2n
  // and the female one after it) and the footprint (a/1/6/7, n + 5).
  // Each opens in its picture screen, where it is edited or replaced.
  import { firstIcon } from "./game.svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { toast } from "morphe/menu.svelte";
  import { asset, namedSheets, type NamedSheet } from "./backend";
  import { picturePath } from "./graphicsMenu";
  import { play } from "./sfx";
  import SpriteSize from "./SpriteSize.svelte";
  import { editAnimation } from "./battleAnimation";

  let {
    slot,
    version,
    blank = false,
    readOnly = false,
    name = "",
    onChanged,
  }: {
    slot: number;
    version: number;
    /// Offer blank battle sprites (a Pokemon or form the mod adds).
    blank?: boolean;
    readOnly?: boolean;
    name?: string;
    onChanged?: () => void;
  } = $props();

  // Blank battle sprites: the size, and a second click to confirm.
  let size = $state<[number, number] | null>([96, 96]);
  let confirm = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);
  $effect(() => {
    void slot;
    confirm = false;
    error = null;
  });
  async function replace() {
    if (!size) return;
    if (!confirm) {
      confirm = true;
      return;
    }
    busy = true;
    error = null;
    try {
      await invoke("species_blank_sprites", { slot, width: size[0], height: size[1] });
      play("save");
      toast(`Battle sprites are now blank, ${size[0]} x ${size[1]}`);
      confirm = false;
      onChanged?.();
    } catch (e) {
      error = String(e);
      play("cancel");
    } finally {
      busy = false;
    }
  }

  interface Shown {
    label: string;
    path: string;
    category: string;
    chr: number;
  }
  const ARCHIVES: [number, string, (chr: number, n: number) => boolean][] = [
    [4, "battle-sprites", (chr, n) => chr >= 20 * n && chr < 20 * n + 20],
    [7, "pokemon-icons", (chr, n) => chr === firstIcon() + 2 * n || chr === firstIcon() + 1 + 2 * n],
    [167, "dex-icons", (chr, n) => chr === n + 5],
  ];

  // null while the lists load (the battle sprite list takes a few seconds
  // the first time).
  let shown = $state<Shown[] | null>(null);
  $effect(() => {
    const n = slot;
    void version;
    shown = null;
    Promise.all(ARCHIVES.map(([arc]) => namedSheets(arc))).then((lists) => {
      if (n !== slot) return;
      const out: Shown[] = [];
      lists.forEach((list, k) => {
        const [arc, category, mine] = ARCHIVES[k];
        for (const s of (list ?? []).filter((s: NamedSheet) => mine(s.chr, n))) {
          const pic = (pal: number) =>
            picturePath({ arc, label: s.label, chr: s.chr, pal, offset: s.paletteOffset, cells: s.cells, anims: s.anims, rig: s.rig });
          out.push({ label: s.label, path: pic(s.pal), category, chr: s.chr });
          for (const [name, pal] of s.palettes) {
            out.push({ label: `${s.label} (${name.toLowerCase()})`, path: pic(pal), category, chr: s.chr });
          }
        }
      });
      shown = out;
    });
  });
  // Its walking sprites, which are followers of the mod (core followers.rs).
  interface Walker {
    form: number;
    sex: "male" | "female" | "any";
    shiny: boolean;
  }
  let walkers = $state.raw<Walker[] | null>(null);
  $effect(() => {
    const n = slot;
    void version;
    walkers = null;
    invoke<{ list: { species: number; sprites: Walker[] }[] }>("followers")
      .then((f) => n === slot && (walkers = f.list.find((x) => x.species === n)?.sprites ?? null))
      .catch(() => {});
  });
  const SEX = { male: 0, female: 1, any: 2 };
  const walk = (w: Walker) => asset(`follower/${slot}/${w.form}/${SEX[w.sex]}/${w.shiny ? 1 : 0}/0`, version);
  const walkName = (w: Walker) => ["Walking", w.form ? `form ${w.form}` : "", w.sex === "female" ? "female" : "", w.shiny ? "shiny" : ""].filter(Boolean).join(", ");
  const toWalking = () => {
    play("decide");
    window.dispatchEvent(new CustomEvent("kenon:open", { detail: { category: "walking-sprites", index: slot } }));
  };

  function openIn(p: Shown) {
    play("decide");
    window.dispatchEvent(new CustomEvent("kenon:open", { detail: { category: p.category, index: p.chr } }));
  }
</script>

<div class="window block">
  {#if shown === null}
    <p class="muted">Loading...</p>
  {:else if !shown.length}
    <p class="muted">No pictures found.</p>
  {:else}
    <div class="grid">
      {#each shown as p}
        <button class="pic" onclick={() => openIn(p)} title="Open to edit or replace">
          {#if p.path}<img class="px" src={asset(p.path, version)} alt={p.label} />{/if}
          <span>{p.label}</span>
        </button>
      {/each}
      {#each walkers ?? [] as w}
        <button class="pic" onclick={toWalking} title="Open to edit or replace"><img class="px" src={walk(w)} alt={walkName(w)} /><span>{walkName(w)}</span></button>
      {/each}
      {#if walkers && !walkers.length && !readOnly}<button class="pic none" onclick={toWalking}>Add a walking sprite</button>{/if}
    </div>
  {/if}
  {#if !readOnly && slot > 0}
    <div class="blank">
      <button onclick={() => (play("decide"), editAnimation(slot, name, () => onChanged?.()))}>Battle animation...</button>
    </div>
  {/if}
  {#if blank}
    <div class="blank">
      <SpriteSize bind:value={size} copy={false} label="Blank battle sprites" />
      <button disabled={busy || !size} aria-busy={busy} onclick={replace}>
        {confirm ? "Confirm: erase front and back" : "Replace"}
      </button>
    </div>
    {#if error}<p class="bad">{error}</p>{/if}
  {/if}
</div>

<style>
  .blank {
    display: flex;
    align-items: flex-end;
    flex-wrap: wrap;
    gap: 0.6rem 0.75rem;
    margin-top: 1rem;
    padding-top: 0.9rem;
    border-top: 1px solid var(--rim);
  }
  .block {
    padding: 0.9rem 1rem;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(9rem, 1fr));
    gap: 0.8rem;
  }
  .pic {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 0.35rem;
    padding: 0.6rem;
    background: var(--bg);
    border: 1px solid var(--rim);
    border-radius: var(--radius-s);
    box-shadow: none;
    font-size: 0.85rem;
    font-weight: 600;
    color: var(--muted);
  }
  .pic img {
    max-width: 100%;
    height: 96px;
    object-fit: contain;
    image-rendering: pixelated;
  }
  .none {
    justify-content: center;
  }
  .pic:hover {
    border-color: var(--accent);
    color: var(--text);
  }
</style>
