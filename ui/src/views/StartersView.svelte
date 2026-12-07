<script lang="ts">
  // Starters (core starters.rs): the three Pokemon of the starter screen,
  // left to right, and the level they come at. Saved in the starter scene's
  // script and, for the screen's own pictures, names and cries, in a rule
  // on eidos's starter.choices event.
  import { invoke } from "@tauri-apps/api/core";
  import SearchSelect from "morphe/SearchSelect.svelte";
  import { toast } from "morphe/menu.svelte";
  import { enumValues } from "../lib/tables";
  import { loadIcons, speciesIcon } from "../lib/icons.svelte";
  import { play } from "../lib/sfx";

  let { version, readOnly, onSaved }: { version: number; readOnly: boolean; onSaved: () => void } = $props();

  interface Starters {
    species: [number, number, number];
    level: number;
  }
  const SLOTS = ["Left", "Middle", "Right"];

  let starters = $state<Starters | null>(null);
  let game = $state<Starters | null>(null);
  let original = $state("");
  let species = $state<string[]>([]);
  let saving = $state(false);
  let error = $state<string | null>(null);

  $effect(() => {
    void version;
    loadIcons();
    enumValues("species").then((s) => (species = s));
    invoke<[Starters, Starters]>("starters")
      .then(([now, g]) => {
        starters = now;
        game = g;
        original = JSON.stringify(now);
      })
      .catch((e) => (error = String(e)));
  });

  const dirty = $derived(!!starters && JSON.stringify(starters) !== original);
  const isGame = $derived(!!starters && !!game && JSON.stringify(starters) === JSON.stringify(game));

  async function save() {
    if (!starters) return;
    saving = true;
    try {
      await invoke("set_starters", { starters });
      original = JSON.stringify(starters);
      play("save");
      toast("Saved");
      onSaved();
    } catch (e) {
      toast(String(e));
      play("cancel");
    } finally {
      saving = false;
    }
  }
</script>

<section class="starters">
  <div class="head">
    <h2>Starters</h2>
    {#if !readOnly}
      <div class="acts">
        {#if !isGame && game}
          <button class="quiet" disabled={saving} onclick={() => game && (starters = JSON.parse(JSON.stringify(game)))}>Game's starters</button>
        {/if}
        <button disabled={!dirty || saving} onclick={() => (starters = JSON.parse(original))}>Discard</button>
        <button class="primary" disabled={!dirty || saving} onclick={save}>{saving ? "Saving..." : "Save"}</button>
      </div>
    {/if}
  </div>
  {#if error}
    <p class="bad pad">{error}</p>
  {:else if starters}
    <div class="body">
      <div class="slots">
        {#each SLOTS as slot, i}
          <div class="slot window">
            {#if speciesIcon(starters.species[i])}
              <img class="px icon" src={speciesIcon(starters.species[i])} alt="" />
            {/if}
            <span class="name">{slot}</span>
            <SearchSelect bind:value={starters.species[i]} options={species} icon={speciesIcon} disabled={readOnly} label="{slot} starter" />
          </div>
        {/each}
      </div>
      <label class="level">
        <span class="name">Level</span>
        <input type="number" min="1" max="100" bind:value={starters.level} readonly={readOnly} />
      </label>
    </div>
  {/if}
</section>

<style>
  .starters {
    display: flex;
    flex-direction: column;
    height: 100%;
    overflow-y: auto;
  }
  .head {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.6rem 1rem;
    padding: 0.75rem 1rem;
    border-bottom: 2px solid var(--outline);
  }
  .head h2 {
    margin: 0;
    flex: 1;
  }
  .acts {
    display: flex;
    gap: 0.4rem;
  }
  .body {
    display: flex;
    flex-direction: column;
    gap: 1rem;
    padding: 1rem;
    max-width: 60rem;
  }
  .slots {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(14rem, 1fr));
    gap: 0.8rem;
  }
  .slot {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 0.5rem;
    padding: 0.9rem;
    min-width: 0;
  }
  .slot :global(.search-select),
  .slot > :global(*:last-child) {
    width: 100%;
  }
  .icon {
    width: 64px;
    height: 64px;
    image-rendering: pixelated;
  }
  .name {
    font-size: 0.85rem;
    color: var(--muted);
  }
  .level {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
    width: 8rem;
  }
  .pad {
    padding: 0.6rem 1rem;
  }
</style>
