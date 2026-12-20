<script lang="ts">
  import SearchSelect from "morphe/SearchSelect.svelte";
  import { isSaved, plain, type Nameable, type Option, type ScriptDoc } from "./doc.svelte";

  // A flag or a variable, picked by name. A new one gets a number that
  // nothing uses, and the panel of one shows where the game uses it.
  let {
    doc,
    meaning,
    text,
    number,
    label,
    onpick,
  }: {
    doc: ScriptDoc;
    meaning: Nameable;
    /// As the script has it. Empty before anything is picked.
    text: string;
    number?: number;
    label: string;
    onpick: (text: string) => void;
  } = $props();

  const value = $derived(number ?? (meaning === "variable" ? doc.variableNumber(text) : undefined) ?? -1);
  const options = $derived.by((): Option[] => {
    const all = meaning === "flag" ? doc.named.flags.map((f): Option => [f.number, f.name]) : doc.variables.map(([n, name]): Option => [n, plain(name)]);
    return all.some(([n]) => n === value) ? all : [[value, text ? plain(text) : "Choose"], ...all];
  });
  const own = $derived(value >= 0 && (meaning === "flag" || isSaved(value)));

  function pick(n: number) {
    onpick(meaning === "flag" ? String(n) : (doc.variables.find(([v]) => v === n)?.[1] ?? text));
  }
  const panel = (e: MouseEvent, fresh: boolean) => {
    e.stopPropagation();
    const r = (e.currentTarget as Element).getBoundingClientRect();
    doc.naming = { meaning, number: fresh ? null : value, x: r.left, y: r.bottom, take: fresh ? onpick : undefined };
  };
</script>

<span class="pick"><SearchSelect {value} {options} {label} onchange={pick} /></span>
{#if own}<button class="link" onclick={(e) => panel(e, false)}>Details</button>{/if}
<button class="link" onclick={(e) => panel(e, true)}>New</button>

<style>
  .pick {
    width: max-content;
    min-width: 9rem;
    max-width: min(20rem, 100%);
  }
  .link {
    padding: 0;
    border: none;
    background: none;
    box-shadow: none;
    color: var(--accent);
    font-size: 0.8rem;
    text-decoration: underline;
  }
</style>
