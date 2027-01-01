<script lang="ts">
  // A number, by its name when it has one: a Pokémon, a move, "Fishing".
  import SearchSelect from "morphe/SearchSelect.svelte";
  import { names } from "./lists.svelte";
  import { isList, type Kind } from "./names";

  let { value, kind, disabled = false, label, onpick }: { value: number; kind: Kind; disabled?: boolean; label: string; onpick: (v: number) => void } = $props();

  $effect(() => names.need(kind));
  const options = $derived(names.of(kind));
  const known = $derived(options?.some(([v]) => v === value) ?? false);
</script>

{#if options && isList(kind)}
  <div class="list"><SearchSelect {value} {options} {disabled} {label} icon={names.icon(kind)} onchange={onpick} /></div>
{:else if options}
  <select value={String(value)} {disabled} aria-label={label} onchange={(e) => onpick(Number(e.currentTarget.value))}>
    {#if !known}<option value={String(value)}>{value}</option>{/if}
    {#each options as [v, name] (v)}<option value={String(v)}>{name}</option>{/each}
  </select>
{:else}
  <input type="number" {value} {disabled} aria-label={label} onchange={(e) => onpick(Math.trunc(Number(e.currentTarget.value)) || 0)} />
{/if}

<style>
  .list {
    min-width: 11rem;
  }
  input {
    width: 6rem;
  }
</style>
