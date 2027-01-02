<script lang="ts">
  // Pokemon that walk behind the player (core followers.rs, eidos
  // followers.txt): the switch, and each Pokemon's walking sprites, the
  // game's and the mod's, by form, sex and shiny.
  import { untrack } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { open } from "@tauri-apps/plugin-dialog";
  import { debounced } from "morphe/cache.svelte";
  import { openMenu, toast } from "morphe/menu.svelte";
  import { asset } from "../lib/backend";
  import Footprints from "../lib/Footprints.svelte";
  import { guarded, savePng } from "../lib/exporter";
  import { loadIcons, speciesIcon } from "../lib/icons.svelte";
  import { play } from "../lib/sfx";
  import { enumValues } from "../lib/tables";
  import VirtualList from "../lib/VirtualList.svelte";

  let { version, readOnly, start, onSaved }: { version: number; readOnly: boolean; start?: number; onSaved: () => void } = $props();

  type Sex = "male" | "female" | "any";
  type Air = "auto" | "walks" | "flies";
  interface Sprite {
    form: number;
    sex: Sex;
    shiny: boolean;
    source: "game" | "mod";
    overGame: boolean;
    frames: number;
    width: number;
    height: number;
    air: Air;
    problem: string | null;
  }
  interface Follower {
    species: number;
    sprites: Sprite[];
    stays: boolean;
    later: boolean;
  }
  interface Followers {
    on: boolean;
    list: Follower[];
    badLines: [number, string][];
  }
  type Key = { species: number; form: number; sex: Sex; shiny: boolean };

  let data = $state<Followers | null>(null);
  let names = $state<string[]>([]);
  // svelte-ignore state_referenced_locally
  let current = $state(start ?? 1);
  let picked = $state(0);
  let filter = $state("");
  let show = $state<"all" | "with" | "without" | "mod">("all");
  let error = $state<string | null>(null);
  let busy = $state(false);
  // The pictures' own counter: every change draws them anew.
  let pics = $state(0);

  const SHOW = [
    ["all", "All"],
    ["with", "Has a sprite"],
    ["without", "No sprite"],
    ["mod", "This mod"],
  ] as const;

  async function load() {
    try {
      data = await invoke<Followers>("followers");
      error = null;
    } catch (e) {
      error = String(e);
    }
  }
  $effect(() => {
    void version;
    untrack(() => {
      pics++;
      loadIcons();
      enumValues("species").then((s) => (names = s));
      load();
    });
  });

  // Two steps a second and a half, as a Pokemon walks in the field.
  let step = $state(0);
  $effect(() => {
    const t = setInterval(() => (step ^= 1), 250);
    return () => clearInterval(t);
  });

  const nameOf = (species: number) => names[species] || `Pokemon ${species}`;
  const query = debounced(() => filter);
  const fromMod = (f: Follower) => f.stays || f.sprites.some((s) => s.source === "mod");
  const shown = $derived.by(() => {
    const q = query.value.trim().toLowerCase();
    return (data?.list ?? []).filter(
      (f) =>
        (show === "all" || (show === "mod" ? fromMod(f) : (show === "with") === f.sprites.length > 0)) &&
        (!q || nameOf(f.species).toLowerCase().includes(q) || String(f.species) === q),
    );
  });
  const missing = $derived((data?.list ?? []).filter((f) => !f.sprites.length).length);
  const selected = $derived(data?.list.find((f) => f.species === current) ?? null);
  const sprite = $derived(selected?.sprites[Math.min(picked, selected.sprites.length - 1)] ?? null);

  const SEX = { male: 0, female: 1, any: 2 } as const;
  const path = (species: number, s: Sprite) => `${species}/${s.form}/${SEX[s.sex]}/${s.shiny ? 1 : 0}`;
  const pic = (species: number, s: Sprite, frame: number) => asset(`follower/${path(species, s)}/${frame}`, pics);

  // Frames: two up, two down, two left, and in sheets of eight two right.
  const FACING = [
    ["Down", 2],
    ["Up", 0],
    ["Left", 4],
    ["Right", 6],
  ] as const;
  const frameOf = (s: Sprite, first: number) => (first < s.frames ? first : 4);
  const mirrored = (s: Sprite, first: number) => first >= s.frames;

  const label = (s: { form: number; sex: Sex; shiny: boolean }) =>
    [s.form ? `Form ${s.form}` : "", s.sex === "male" ? "Male" : s.sex === "female" ? "Female" : "", s.shiny ? "Shiny" : ""]
      .filter(Boolean)
      .join(", ") || "Normal";
  const key = (species: number, s: { form: number; sex: Sex; shiny: boolean }): Key => ({
    species,
    form: s.form,
    sex: s.sex,
    shiny: s.shiny,
  });

  async function run(what: () => Promise<unknown>, done: string) {
    busy = true;
    try {
      await what();
      play("save");
      toast(done);
      pics++;
      await load();
      onSaved();
    } catch (e) {
      play("cancel");
      toast(String(e), true);
    } finally {
      busy = false;
    }
  }

  const setOn = (on: boolean) => run(() => invoke("set_following", { on }), on ? "Following is on" : "Following is off");
  const setStays = (f: Follower, stays: boolean) =>
    run(() => invoke("set_follower_stays", { species: f.species, stays }), stays ? "Does not follow" : "Follows");

  const AIR = [
    ["auto", "Automatic"],
    ["walks", "Walks"],
    ["flies", "Flies"],
  ] as const;
  const setAir = (f: Follower, s: Sprite, air: Air) =>
    s.air !== air && run(() => invoke("set_follower_air", { key: key(f.species, s), air }), "Saved");

  async function choose(k: Key) {
    const file = await open({ title: "Choose a PNG sheet", filters: [{ name: "PNG picture", extensions: ["png"] }] });
    if (typeof file !== "string") return;
    await run(() => invoke("set_follower_sprite", { key: k, path: file }), "Sprite saved");
    const at = data?.list
      .find((f) => f.species === k.species)
      ?.sprites.findIndex((s) => s.form === k.form && s.sex === k.sex && s.shiny === k.shiny);
    if (at !== undefined && at >= 0) picked = at;
  }
  const remove = (f: Follower, s: Sprite) =>
    run(() => invoke("remove_follower_sprite", { key: key(f.species, s) }), s.overGame ? "Game sprite restored" : "Sprite removed");
  const saveSheet = (f: Follower, s: Sprite) =>
    savePng(`followersheet/${path(f.species, s)}`, `${nameOf(f.species)} ${label(s)}`);

  // A further sprite of the Pokemon: which one.
  let adding = $state(false);
  let newForm = $state(0);
  let newSex = $state<Sex>("any");
  let newShiny = $state(false);
  function pick(species: number) {
    current = species;
    picked = 0;
    adding = false;
    newForm = 0;
    newSex = "any";
    newShiny = false;
    play("select");
  }

  const rowMenu = (e: MouseEvent, f: Follower) => {
    const s = f.sprites[0];
    openMenu(e, [
      ...(s && !s.problem ? [{ label: "Save sprite sheet", run: guarded(() => saveSheet(f, s)) }] : []),
      ...(readOnly
        ? []
        : [
            { label: s ? "Replace sprite" : "Add sprite", run: () => choose(s ? key(f.species, s) : key(f.species, { form: 0, sex: "any", shiny: false })) },
            { label: f.stays ? "Let it follow" : "Do not follow", run: () => setStays(f, !f.stays) },
          ]),
    ]);
  };
</script>

{#snippet walker(species: number, s: Sprite, first: number, scale: number)}
  <img
    class="px"
    class:mirror={mirrored(s, first)}
    src={pic(species, s, frameOf(s, first) + step)}
    alt=""
    style="width: {s.width * scale}px; height: {s.height * scale}px"
  />
{/snippet}

<section class="followers">
  <header class="top">
    <h2>Walking sprites</h2>
    <label class="switch">
      <input type="checkbox" checked={data?.on ?? false} disabled={readOnly || busy || !data} onchange={(e) => setOn(e.currentTarget.checked)} />
      Party leader follows the player
    </label>
    <span class="muted small">Requires eidos 0.3.1.</span>
  </header>

  <div class="columns">
    <aside class="list">
      <input
        class="search"
        placeholder="Search Pokémon"
        aria-label="Search Pokémon"
        bind:value={filter}
        onkeydown={(e) => e.key === "Escape" && filter && ((filter = ""), e.stopPropagation())}
      />
      <div class="show" role="group" aria-label="Show">
        {#each SHOW as [id, text] (id)}
          <button class:primary={show === id} aria-pressed={show === id} onclick={() => ((show = id), play("select"))}>{text}</button>
        {/each}
      </div>
      <VirtualList items={shown} height={44} key={(f) => f.species} label="Pokémon">
        {#snippet row(f)}
          {@const s = f.sprites[0]}
          <button class="row-item" aria-current={f.species === current} onclick={() => pick(f.species)} oncontextmenu={(e) => rowMenu(e, f)}>
            <span class="thumb">
              {#if s && s.frames}<img class="px" src={pic(f.species, s, 2)} alt="" loading="lazy" />{/if}
            </span>
            <span class="number muted">{f.species}</span>
            <span class="label">{nameOf(f.species)}</span>
            {#if f.sprites.some((x) => x.problem)}<span class="tag bad">Not loaded</span>
            {:else if f.stays}<span class="tag">Stays</span>
            {:else if fromMod(f)}<span class="tag">This mod</span>
            {:else if !s}<span class="tag none">{f.later ? "Black 2 only" : "None"}</span>{/if}
          </button>
        {/snippet}
        {#snippet empty()}
          <p class="muted pad">{error ?? (data ? "Nothing matches." : "Loading...")}</p>
        {/snippet}
      </VirtualList>
      {#if missing}<p class="muted small count">{missing} without a sprite</p>{/if}
    </aside>

    <div class="body">
      {#if selected}
        {@const f = selected}
        <div class="head">
          {#if speciesIcon(f.species)}<img class="px" src={speciesIcon(f.species)} alt="" />{/if}
          <h3>{nameOf(f.species)}</h3>
          <span class="muted">{f.species}</span>
          <label class="stays">
            <input type="checkbox" checked={!f.stays} disabled={readOnly || busy} onchange={(e) => setStays(f, !e.currentTarget.checked)} />
            Follows
          </label>
        </div>

        <div class="detail">
          {#each data?.badLines ?? [] as [line, why] (line)}
            <p class="problem">followers.txt, line {line}: {why}.</p>
          {/each}

          {#if sprite}
            {@const s = sprite}
            {#if f.sprites.length > 1}
              <div class="variants" role="group" aria-label="Sprites">
                {#each f.sprites as v, i (label(v))}
                  <button class="variant" aria-pressed={v === s} onclick={() => ((picked = i), play("select"))}>
                    <span class="thumb">{#if v.frames}<img class="px" src={pic(f.species, v, 2)} alt="" />{/if}</span>
                    {label(v)}
                  </button>
                {/each}
              </div>
            {/if}

            {#if s.problem}<p class="problem">{s.problem}</p>{/if}

            {#if s.frames}
              <div class="stage">
                {#each FACING as [facing, first] (facing)}
                  <figure>
                    {@render walker(f.species, s, first, s.width > 32 ? 2 : 4)}
                    <figcaption class="muted">{facing}</figcaption>
                  </figure>
                {/each}
              </div>
              <p class="muted small">
                {s.source === "mod" ? "This mod's sprite" : "The game's sprite"}, {s.frames} frames of {s.width}x{s.height}.
              </p>
            {/if}

            {#if s.source === "mod"}
              <div class="air">
                <div class="sexes" role="group" aria-label="Movement">
                  {#each AIR as [id, text] (id)}
                    <button class:primary={s.air === id} aria-pressed={s.air === id} disabled={readOnly || busy} onclick={() => setAir(f, s, id)}>{text}</button>
                  {/each}
                </div>
                <span class="muted small">Flying Pokémon leave no footprints and make no splash.</span>
              </div>
            {/if}

            <div class="actions">
              <button disabled={readOnly || busy} onclick={() => choose(key(f.species, s))}>Replace</button>
              {#if s.frames}<button onclick={guarded(() => saveSheet(f, s))}>Save sprite sheet</button>{/if}
              {#if s.source === "mod"}
                <button class:danger={!s.overGame} disabled={readOnly || busy} onclick={() => remove(f, s)}>
                  {s.overGame ? "Restore game sprite" : "Remove"}
                </button>
              {/if}
              <button aria-expanded={adding} disabled={readOnly || busy} onclick={() => (adding = !adding)}>Add form or shiny</button>
            </div>
          {:else}
            <div class="stage blank">
              <p>{f.later ? "Only Black 2 and White 2 have its sprite." : "The game has no walking sprite for it."}</p>
              <button class="primary" disabled={readOnly || busy} onclick={() => choose(key(f.species, { form: 0, sex: "any", shiny: false }))}>
                Add sprite
              </button>
            </div>
          {/if}

          {#if adding}
            <div class="add window">
              <label>Form <input type="number" min="0" max="255" bind:value={newForm} /></label>
              <div class="sexes" role="group" aria-label="Sex">
                {#each [["any", "Both"], ["male", "Male"], ["female", "Female"]] as const as [id, text] (id)}
                  <button class:primary={newSex === id} aria-pressed={newSex === id} onclick={() => (newSex = id)}>{text}</button>
                {/each}
              </div>
              <label class="check"><input type="checkbox" bind:checked={newShiny} /> Shiny</label>
              <button class="primary" disabled={busy} onclick={() => choose(key(f.species, { form: newForm || 0, sex: newSex, shiny: newShiny }))}>
                Choose PNG
              </button>
            </div>
          {/if}

          {#if sprite?.frames}
            {@const s = sprite}
            {#key `${f.species}/${label(s)}`}
              <Footprints
                species={f.species}
                form={s.form}
                forms={f.sprites.some((x) => x.form !== s.form)}
                spriteKey={key(f.species, s)}
                air={s.air}
                {names}
                picture={(n) => pic(f.species, s, n)}
                frames={s.frames}
                size={s.width}
                version={pics}
                {readOnly}
                {onSaved}
              />
            {/key}
          {/if}

          <details class="muted small">
            <summary>Sheet layout</summary>
            <div class="layout" aria-hidden="true">
              {#each ["Up", "Up", "Down", "Down", "Left", "Left"] as cell, i (i)}<span>{cell}</span>{/each}
            </div>
            <p>
              192x32: six frames of 32x32 side by side. The right side is the left one mirrored. 256x32 adds two frames facing right.
              384x64 is six large frames. At most 15 colors and see-through pixels.
            </p>
          </details>
        </div>
      {:else if error}
        <p class="problem pad">{error}</p>
      {/if}
    </div>
  </div>
</section>

<style>
  .followers {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }
  .top {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.4rem 1.25rem;
    padding: 0.75rem 1rem;
    border-bottom: 2px solid var(--outline);
  }
  h2,
  h3 {
    margin: 0;
  }
  .switch,
  .stays,
  .check {
    display: flex;
    align-items: center;
    gap: 0.45rem;
  }
  .switch {
    font-weight: 600;
  }
  .columns {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: 18rem minmax(0, 1fr);
  }
  .list {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    padding: 0.75rem 0.5rem;
    min-height: 0;
    border-right: 2px solid var(--outline);
  }
  .show {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 0.3rem;
  }
  .show button {
    padding: 0.25rem 0.4rem;
    font-size: 0.8rem;
  }
  .count {
    margin: 0;
    padding: 0 0.25rem;
  }
  .list :global(.row-item) {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }
  .px {
    image-rendering: pixelated;
  }
  .mirror {
    transform: scaleX(-1);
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
  }
  .number {
    width: 2rem;
    text-align: right;
    font-size: 0.8rem;
    font-variant-numeric: tabular-nums;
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
  .tag.none {
    border-style: dashed;
    color: var(--muted);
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
    align-items: center;
    gap: 0.6rem;
    padding: 0.5rem 1rem;
    border-bottom: 2px solid var(--outline);
  }
  .stays {
    margin-left: auto;
  }
  .detail {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 1rem;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 0.85rem;
  }
  .detail p {
    margin: 0;
  }
  .variants {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
  }
  .variant {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    padding: 0.2rem 0.7rem 0.2rem 0.4rem;
  }
  .variant[aria-pressed="true"] {
    border-color: var(--accent);
    box-shadow: 0 0 0 1px var(--accent);
  }
  .stage {
    display: flex;
    flex-wrap: wrap;
    gap: 0.75rem;
    padding: 1rem;
    border-radius: 8px;
    background: repeating-conic-gradient(var(--stage-check) 0 25%, var(--stage) 0 50%) 0 0 / 16px 16px;
  }
  .stage.blank {
    flex-direction: column;
    align-items: flex-start;
    background: none;
    border: 2px dashed var(--outline);
  }
  figure {
    margin: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 0.35rem;
  }
  figcaption {
    font-size: 0.8rem;
    padding: 0 0.5rem;
    border-radius: 999px;
    background: var(--panel);
  }
  .actions,
  .sexes {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
  }
  .air {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem 0.8rem;
  }
  .add {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.75rem 1rem;
    padding: 0.75rem;
  }
  .add input[type="number"] {
    width: 4.5rem;
  }
  .problem {
    padding: 0.5rem 0.75rem;
    border: 2px solid var(--bad);
    border-radius: 6px;
  }
  .small {
    font-size: 0.85rem;
  }
  details {
    max-width: 44rem;
  }
  summary {
    cursor: pointer;
  }
  .layout {
    display: grid;
    grid-template-columns: repeat(6, 3.5rem);
    margin: 0.5rem 0;
  }
  .layout span {
    display: grid;
    place-items: center;
    height: 2.5rem;
    border: 1px solid var(--outline);
  }
  .pad {
    padding: 1rem;
  }
</style>
