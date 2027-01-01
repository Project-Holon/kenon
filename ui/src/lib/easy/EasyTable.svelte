<script lang="ts">
  // A table to pick: a row per key, both by name when they have one. It
  // edits the same text as the text view (table.ts).
  import Literal from "./Literal.svelte";
  import { first, names } from "./lists.svelte";
  import { CHOICES, isList, TABLE_KINDS, type Kind } from "./names";
  import * as T from "./table";

  let { text = $bindable(), readOnly = false }: { text: string; readOnly?: boolean } = $props();

  const view = $derived(T.read(text));
  const twice = $derived.by(() => {
    const seen = new Set<number>();
    return new Set(view.rows.filter((r) => seen.has(r.key) || (seen.add(r.key), false)).map((r) => r.key));
  });
  const LIMIT = 300;
  let shown = $state(LIMIT);

  /// A key that has no row yet: the next one of the list, or one more than
  /// the last.
  function nextKey(): number {
    const used = new Set(view.rows.map((r) => r.key));
    const list = names.of(view.key);
    const free = list?.find(([v]) => !used.has(v) && (v > 0 || !isList(view.key)))?.[0];
    return free ?? (view.rows.length ? Math.max(...used) + 1 : first(view.key));
  }
  const title = (kind: Kind) => TABLE_KINDS.find(([k]) => k === kind)?.[1] ?? kind;
  const KINDS: [Kind, string][] = [...TABLE_KINDS];
  const offered = (kind: Kind) => (KINDS.some(([k]) => k === kind) || !(kind in CHOICES) ? KINDS : [...KINDS, [kind, kind] as [Kind, string]]);
</script>

{#snippet cell(value: string, label: string, pick: (v: string) => void)}
  {@const n = T.numberOf(value)}
  {#if n === null}
    <!-- A song's name, or something the text view is for. -->
    <input {value} disabled={readOnly} aria-label={label} onchange={(e) => pick(e.currentTarget.value.replace(/[#=\r\n]/g, "").trim() || "0")} />
  {:else}
    <Literal value={n} kind={view.value} disabled={readOnly} {label} onpick={(v) => pick(String(v))} />
  {/if}
{/snippet}

<div class="easy">
  <div class="kinds">
    <label>
      <span>Keys</span>
      <select value={view.key} disabled={readOnly} onchange={(e) => (text = T.setKinds(text, e.currentTarget.value, view.value))}>
        {#each offered(view.key) as [k, name] (k)}<option value={k}>{name}</option>{/each}
      </select>
    </label>
    <label>
      <span>Values</span>
      <select value={view.value} disabled={readOnly} onchange={(e) => (text = T.setKinds(text, view.key, e.currentTarget.value))}>
        {#each offered(view.value) as [k, name] (k)}<option value={k}>{name}</option>{/each}
      </select>
    </label>
  </div>

  <table>
    <thead><tr><th>{title(view.key)}</th><th>Value</th><th></th></tr></thead>
    <tbody>
      {#each view.rows.slice(0, shown) as r (r.line)}
        <tr>
          <td>
            <Literal value={r.key} kind={view.key} disabled={readOnly} label="Key" onpick={(k) => (text = T.setRow(text, r.line, k, r.value))} />
            {#if twice.has(r.key)}<span class="warn small" title="The last row of a key counts">twice</span>{/if}
          </td>
          <td>{@render cell(r.value, "Value", (v) => (text = T.setRow(text, r.line, r.key, v)))}</td>
          <td>{#if !readOnly}<button class="quiet x" aria-label="Remove" title="Remove" onclick={() => (text = T.removeRow(text, r.line))}>×</button>{/if}</td>
        </tr>
      {/each}
      <tr class="rest">
        <td>{view.rows.length ? "Everything else" : "Everything"}</td>
        <td>{@render cell(view.fallback.value, "Value of everything else", (v) => (text = T.setFallback(text, v)))}</td>
        <td></td>
      </tr>
    </tbody>
  </table>
  {#if view.rows.length > shown}<button class="link" onclick={() => (shown += LIMIT)}>Show more ({view.rows.length - shown})</button>{/if}
  {#if !readOnly}<button onclick={() => ((shown = Math.max(shown, view.rows.length + 1)), (text = T.addRow(text, nextKey(), view.rows.at(-1)?.value ?? String(first(view.value)))))}>Add a row</button>{/if}
</div>

<style>
  .easy {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 0.75rem;
    height: 100%;
    overflow-y: auto;
  }
  .kinds {
    display: flex;
    gap: 1rem;
  }
  .kinds label {
    display: grid;
    gap: 0.25rem;
  }
  th {
    text-align: left;
  }
  td {
    padding: 0.2rem 1rem 0.2rem 0;
  }
  .rest td {
    border-top: 2px solid var(--rim);
    padding-top: 0.5rem;
  }
  .warn {
    color: var(--gold);
  }
  .small {
    font-size: 0.8rem;
  }
  .x {
    padding: 0.1rem 0.5rem;
  }
</style>
