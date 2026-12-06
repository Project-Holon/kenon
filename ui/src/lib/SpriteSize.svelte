<script lang="ts">
  // How battle sprites start: a copy of the source Pokemon's, or blank at
  // a size (core/src/blank_sprite.rs). `value` is null for a copy, else
  // [width, height].
  import { play } from "./sfx";

  let {
    value = $bindable(null),
    copy = true,
    label = "Battle sprites",
  }: {
    value?: [number, number] | null;
    /// Offer "Copy" first (adding); without it, only sizes (replacing).
    copy?: boolean;
    label?: string;
  } = $props();

  const SIZES = [64, 96, 128];
  // svelte-ignore state_referenced_locally
  let choice = $state<string>(copy ? "copy" : "96");
  let width = $state("96");
  let height = $state("96");
  $effect(() => {
    if (choice === "copy") value = null;
    else if (choice === "custom") value = [Number(width) || 0, Number(height) || 0];
    else value = [Number(choice), Number(choice)];
  });
  const pick = (c: string) => () => {
    choice = c;
    play("select");
  };
</script>

<div class="sprite-size">
  <span class="name">{label}</span>
  <div class="group" role="group" aria-label={label}>
    {#if copy}
      <button type="button" class:primary={choice === "copy"} aria-pressed={choice === "copy"} onclick={pick("copy")}>Copy</button>
    {/if}
    {#each SIZES as s}
      <button type="button" class:primary={choice === String(s)} aria-pressed={choice === String(s)} onclick={pick(String(s))}>{s} x {s}</button>
    {/each}
    <button type="button" class:primary={choice === "custom"} aria-pressed={choice === "custom"} onclick={pick("custom")}>Custom</button>
  </div>
  {#if choice === "custom"}
    <div class="dims">
      <input inputmode="numeric" bind:value={width} aria-label="Width" />
      <span class="muted">x</span>
      <input inputmode="numeric" bind:value={height} aria-label="Height" />
    </div>
  {/if}
</div>

<style>
  .sprite-size {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
    min-width: 0;
  }
  .name {
    font-size: 0.85rem;
    color: var(--muted);
  }
  .group {
    display: flex;
    flex-wrap: wrap;
    gap: 0.25rem;
  }
  .group button {
    padding: 0.25rem 0.7rem;
  }
  .dims {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.4rem;
  }
  .dims input {
    width: 4.5rem;
  }
</style>
