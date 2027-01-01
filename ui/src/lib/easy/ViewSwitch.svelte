<script lang="ts">
  // The two views of a rule or a table: picked by name, or written as text.
  import { play } from "../sfx";
  import type { View } from "./lists.svelte";

  let { view, onpick }: { view: View; onpick: (v: View) => void } = $props();
  const VIEWS: [View, string][] = [["pick", "Pick"], ["text", "Text"]];
</script>

<div class="views" role="group" aria-label="View">
  {#each VIEWS as [id, name] (id)}
    <button class:primary={view === id} aria-pressed={view === id} onclick={() => view !== id && (play("select"), onpick(id))}>{name}</button>
  {/each}
</div>

<style>
  .views {
    display: flex;
    gap: 0.3rem;
  }
  button {
    padding: 0.2rem 0.7rem;
    font-size: 0.85rem;
  }
</style>
