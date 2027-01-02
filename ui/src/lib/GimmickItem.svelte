<script lang="ts">
  // What an item does to a Pokemon's battle gimmick values when used on it
  // (core gimmicks.rs, eidos gimmick_items.txt): sets the Tera type, raises
  // the Dynamax level, turns Gigantamax on or off.
  import { invoke } from "@tauri-apps/api/core";
  import { useParts } from "./parts.svelte";
  import { enumValues } from "./tables";

  // `onEffect` runs when an effect is set: the item must be usable on a
  // Pokemon (its record's field use), which the entry's record shows.
  let { id, readOnly, onEffect }: { id: number; readOnly: boolean; onEffect?: () => void } = $props();
  type Gmax = "on" | "off" | "switch";
  interface Effect {
    tera: number | null;
    dynamax: number | null;
    gigantamax: Gmax | null;
    /// The other of its two abilities, or the hidden one.
    ability: "switch" | "hidden" | null;
  }
  let fx = $state<Effect | null>(null);
  let orig = $state("");
  let types = $state<string[]>([]);
  async function load() {
    const at = id;
    const e = await invoke<Effect>("item_gimmick", { item: at });
    if (id !== at) return;
    fx = { tera: e.tera ?? null, dynamax: e.dynamax ?? null, gigantamax: e.gigantamax ?? null, ability: e.ability ?? null };
    orig = JSON.stringify(fx);
  }
  $effect(() => {
    void id;
    load().catch(() => (fx = null));
    enumValues("type").then((t) => (types = t));
  });
  const parts = useParts();
  $effect(() => {
    if (!parts || readOnly) return;
    return parts.register("gimmickItem", {
      dirty: () => !!fx && JSON.stringify(fx) !== orig,
      save: async () => {
        await invoke("set_item_gimmick", { item: id, effect: fx });
        await load();
      },
      discard: () => (fx = orig ? JSON.parse(orig) : null),
    });
  });
  $effect(() => {
    if (fx && JSON.stringify(fx) !== orig && (fx.tera !== null || fx.dynamax !== null || fx.gigantamax !== null || fx.ability !== null)) onEffect?.();
  });
  const GMAX: [Gmax | null, string][] = [
    [null, "No change"],
    ["on", "On"],
    ["off", "Off"],
    ["switch", "Switch"],
  ];
</script>

{#if fx}
  <div class="window block card">
    <h3>Used on a Pokémon</h3>
    <div class="grid">
      <label class="field">
        <span class="name">Sets Tera type</span>
        <select value={fx.tera ?? ""} disabled={readOnly} onchange={(e) => fx && (fx.tera = e.currentTarget.value === "" ? null : Number(e.currentTarget.value))}>
          <option value="">No change</option>
          {#each types as t, i}<option value={i}>{t}</option>{/each}
        </select>
      </label>
      <label class="field">
        <span class="name">Raises Dynamax level by</span>
        <input type="number" min="1" max="10" placeholder="0" value={fx.dynamax ?? ""} readonly={readOnly} onchange={(e) => fx && (fx.dynamax = e.currentTarget.value === "" || Number(e.currentTarget.value) <= 0 ? null : Math.min(10, Math.round(Number(e.currentTarget.value))))} />
      </label>
      <div class="field">
        <span class="name">Gigantamax</span>
        <div class="seg" role="radiogroup" aria-label="Gigantamax">
          {#each GMAX as [v, label]}
            <button type="button" role="radio" aria-checked={fx.gigantamax === v} class:on={fx.gigantamax === v} disabled={readOnly} onclick={() => fx && (fx.gigantamax = v)}>{label}</button>
          {/each}
        </div>
      </div>
      <label class="field">
        <span class="name">Ability (eidos 0.3.2)</span>
        <select value={fx.ability ?? ""} disabled={readOnly} onchange={(e) => fx && (fx.ability = (e.currentTarget.value || null) as Effect["ability"])}>
          <option value="">No change</option>
          <option value="switch">Changes to its other ability</option>
          <option value="hidden">Changes to its hidden ability</option>
        </select>
      </label>
    </div>
  </div>
{/if}

<style>
  .card {
    padding: 0.9rem 1rem;
  }
  h3 {
    margin: 0 0 0.6rem;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(14rem, 1fr));
    gap: 0.6rem 1rem;
    align-items: end;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
  }
  .name {
    color: var(--muted);
    font-size: 0.85rem;
  }
  .seg {
    display: inline-flex;
    align-self: flex-start;
    border: 2px solid var(--outline);
    border-radius: var(--radius-s);
    overflow: hidden;
    background: var(--bg);
  }
  .seg button {
    border: none;
    border-radius: 0;
    box-shadow: none;
    background: none;
    padding: 0.3rem 0.6rem;
    font-size: 0.85rem;
    font-weight: 600;
    color: var(--muted);
  }
  .seg button + button {
    border-left: 1px solid var(--rim);
  }
  .seg button.on {
    background: var(--accent);
    color: var(--accent-ink);
  }
</style>
