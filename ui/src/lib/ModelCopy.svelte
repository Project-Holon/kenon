<script lang="ts">
  // Makes a new model from the shown one, in its own building set or in the
  // set of another area (core meshcopy.rs).
  import { invoke } from "@tauri-apps/api/core";
  import { toast } from "morphe/menu.svelte";
  import { play } from "./sfx";

  type Place = { arc: number; index: number; at: number };
  interface Target {
    arc: number;
    index: number;
    places: string[];
  }
  interface Copied {
    id: number;
    index: number;
    at: number;
    textures: number;
    beside: string | null;
    notes: string[];
  }
  let { from, name, onDone }: { from: Place; name: string; onDone: (to: Place) => void } = $props();

  let sets = $state.raw<Target[]>([]);
  let choice = $state("");
  let label = $state("");
  let own = $state(false);
  let busy = $state(false);
  let error = $state("");

  const key = (t: { arc: number; index: number }) => `${t.arc}:${t.index}`;
  const inSet = $derived(from.arc === 229 || from.arc === 230);
  const here = $derived(choice === key(from));
  const text = (t: Target) => !t.places.length ? `File ${t.index}` : t.places.slice(0, 3).join(", ") + (t.places.length > 3 ? ` and ${t.places.length - 3} more` : "");

  $effect(() => {
    void from;
    label = `${name.slice(0, 11)}_copy`;
    choice = inSet ? key(from) : "";
    error = "";
  });
  $effect(() => {
    invoke<Target[]>("model_sets")
      .then((s) => (sets = s))
      .catch((e) => (error = String(e)));
  });

  async function make() {
    const [arc, index] = choice.split(":").map(Number);
    busy = true;
    error = "";
    try {
      const c = await invoke<Copied>("model_copy", { arc: from.arc, index: from.index, at: from.at, to: [arc, index], name: label, own });
      play("save");
      const along = [c.textures && (c.textures === 1 ? "1 texture" : `${c.textures} textures`), c.beside && `the model ${c.beside}`].filter(Boolean);
      toast([`Made ${label.trim()}, object ${c.id}.`, along.length && `Added with it: ${along.join(" and ")}.`, ...c.notes].filter(Boolean).join(" "));
      onDone({ arc, index, at: c.at });
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }
</script>

<h4>Make a copy</h4>
<p class="muted">Adds a new model that starts as this one. The original stays as it is.</p>
<label>Name <input maxlength="16" bind:value={label} /></label>
<label>
  Area
  <select bind:value={choice}>
    {#if !choice}<option value="">Select an area</option>{/if}
    {#each [229, 230] as arc}
      <optgroup label={arc === 229 ? "Outdoors" : "Indoors"}>
        {#each sets.filter((t) => t.arc === arc) as t (key(t))}
          <option value={key(t)}>{key(t) === key(from) ? "This area: " : ""}{text(t)}</option>
        {/each}
      </optgroup>
    {/each}
  </select>
</label>
<label class="check">
  <input type="checkbox" bind:checked={own} />
  <span>
    Own textures
    <small class="muted">
      {own ? "Painting one model does not change the other." : here ? "Off: both models share textures. Painting one changes both." : "Off: textures that are already in the area are shared."}
    </small>
  </span>
</label>
<p class="muted">
  {#if inSet}
    Joints, animations and a separate door come along. Warps, walls and scripts belong to the map and do not.
  {:else}
    The copy stands still. Animations are in other files and do not come along.
  {/if}
  Place the new model in the map editor.
</p>
{#if error}<p class="bad" role="alert">{error}</p>{/if}
<button class="primary" disabled={busy || !choice || !label.trim()} onclick={make}>{busy ? "Copying" : "Make copy"}</button>

<style>
  h4 {
    margin: 0 0 0.3rem;
  }
  p {
    margin: 0 0 0.7rem;
    font-size: 0.88rem;
  }
  label {
    display: grid;
    gap: 0.2rem;
    margin-bottom: 0.7rem;
    font-size: 0.88rem;
  }
  select {
    width: 100%;
    min-width: 0;
  }
  .check {
    grid-template-columns: auto 1fr;
    align-items: start;
    gap: 0.5rem;
  }
  small {
    display: block;
  }
  .bad {
    color: var(--bad);
  }
</style>
