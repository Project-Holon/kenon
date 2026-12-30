<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import SearchSelect from "morphe/SearchSelect.svelte";
  import { sentence } from "./terrainEdit.svelte";

  // Which texture set the ground of a map uses, per season.
  let {
    zone,
    readOnly,
    stamp,
    onchange,
  }: {
    zone: number;
    readOnly: boolean;
    /// Changes when something else rewrote the map.
    stamp: number;
    /// The sets from before the change, for undo.
    onchange: (before: number[]) => Promise<void>;
  } = $props();

  interface Tilesets {
    current: number[];
    game: number[];
    also: string[];
    choices: { id: number; name: string }[];
  }

  const SEASONS = ["Spring", "Summer", "Autumn", "Winter"];
  let sets = $state.raw<Tilesets | null>(null);
  let open = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);

  $effect(() => {
    void stamp;
    if (!open) return;
    const z = zone;
    let live = true;
    invoke<Tilesets>("terrain_tilesets", { zone: z })
      .then((s) => live && ((sets = s), (error = null)))
      .catch((e) => live && ((sets = null), (error = sentence(e))));
    return () => (live = false);
  });

  const options = $derived((sets?.choices ?? []).map((c) => [c.id, `${c.name} (${c.id})`] as [number, string]));

  async function set(next: number[]) {
    if (!sets) return;
    const before = sets.current;
    if (next.every((v, i) => v === before[i])) return;
    busy = true;
    error = null;
    try {
      await invoke("terrain_set_tilesets", { zone, sets: next });
      await onchange(before);
    } catch (e) {
      error = sentence(e);
    } finally {
      busy = false;
    }
  }
</script>

<details bind:open>
  <summary>Ground textures</summary>
  {#if sets}
    {#each sets.current as id, i}
      <div class="set">
        <span>{sets.current.length === 4 ? SEASONS[i] : "All year"}</span>
        <SearchSelect
          value={id}
          {options}
          disabled={readOnly || busy || options.length < 2}
          label="{sets.current.length === 4 ? SEASONS[i] : 'All year'} textures"
          onchange={(v) => set(sets!.current.map((c, k) => (k === i ? v : c)))}
        />
      </div>
    {/each}
    <p class="muted small">Only sets with every texture this map draws are listed.</p>
    {#if sets.also.length}
      <p class="muted small">Shared with {sets.also.slice(0, 4).join(", ")}{sets.also.length > 4 ? ` and ${sets.also.length - 4} more` : ""}. Their textures change too.</p>
    {/if}
    {#if !readOnly && sets.current.some((v, i) => v !== sets!.game[i])}
      <button disabled={busy} onclick={() => set(sets!.game)}>Use the game's</button>
    {/if}
  {:else if !error}
    <p class="muted small">Loading...</p>
  {/if}
  {#if error}<p class="bad" role="alert">{error}</p>{/if}
</details>

<style>
  details {
    margin-top: 0.6rem;
  }
  .set {
    display: grid;
    grid-template-columns: 4.5rem 1fr;
    align-items: center;
    gap: 0.5rem;
    margin: 0.4rem 0;
  }
  p {
    margin: 0.4rem 0;
  }
</style>
