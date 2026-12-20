<script lang="ts">
  import { same, type Node, type Path, type ScriptDoc } from "./doc.svelte";
  import NodeRow from "./NodeRow.svelte";

  // The statements of one block, with a place to add one before, between
  // and after them.
  let { doc, path, nodes, kind = "stmt" }: { doc: ScriptDoc; path: Path; nodes: Node[]; kind?: string } = $props();

  const at = (i: number): Path => [...path, i];
  function add(e: MouseEvent, i: number) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    doc.adding = { path: at(i), kind, x: r.left, y: r.bottom };
  }
</script>

{#snippet gap(i: number)}
  <div
    class="gap"
    class:on={same(doc.drop, at(i)) || same(doc.adding?.path ?? null, at(i))}
    class:wide={nodes.length === 0}
    data-drop={JSON.stringify(at(i))}
    data-kind={kind}
  >
    {#if !doc.locked}
      <button class="add" title="Add here" aria-label="Add here" onclick={(e) => add(e, i)}>{nodes.length === 0 ? "Add" : "+"}</button>
    {:else if nodes.length === 0}
      <span class="none">Nothing</span>
    {/if}
  </div>
{/snippet}

{@render gap(0)}
{#each nodes as node, i (i)}
  <NodeRow {doc} {node} {kind} />
  {@render gap(i + 1)}
{/each}

<style>
  .gap {
    position: relative;
    height: 5px;
    border-radius: 4px;
  }
  .gap.on {
    background: var(--accent);
  }
  .gap.wide {
    height: auto;
    padding: 0.15rem 0;
  }
  .add {
    position: absolute;
    left: 50%;
    top: 50%;
    translate: -50% -50%;
    width: 2.6rem;
    height: 1.1rem;
    padding: 0;
    line-height: 1;
    font-weight: 700;
    border-radius: 999px;
    opacity: 0;
    z-index: 2;
  }
  .wide .add {
    position: static;
    translate: none;
    width: auto;
    height: auto;
    padding: 0.15rem 0.8rem;
    opacity: 1;
    font-weight: 600;
    font-size: 0.8rem;
  }
  .gap:hover .add,
  .add:focus-visible {
    opacity: 1;
  }
  .none {
    color: var(--faint);
    font-size: 0.8rem;
  }
</style>
