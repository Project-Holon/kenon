<script lang="ts">
  import NamePick from "./NamePick.svelte";
  import { toLine } from "../msgtokens";
  import { plain, type Node, type ScriptDoc, type TestItem } from "./doc.svelte";

  // The test of an If or While: comparisons and flags with one word between
  // them. A mix of "and" and "or" is written as text.
  let { doc, node, open }: { doc: ScriptDoc; node: Node; open: boolean } = $props();

  const HOW: [string, string][] = [
    ["==", "is"],
    ["!=", "is not"],
    ["<", "is below"],
    ["<=", "is at most"],
    [">", "is above"],
    [">=", "is at least"],
  ];
  const test = $derived(node.test);
  const text = (t: TestItem) => (t.kind === "flag" ? `${t.set ? "" : "not "}flag ${t.flag}` : `${t.left} ${t.how} ${t.right}`);
  const write = (items: TestItem[], join: string) =>
    doc.edit([{ edit: "head", path: node.path, text: items.map(text).join(` ${join || "and"} `) }]);
  const change = (i: number, to: Partial<TestItem>) => write(test!.items.map((t, k) => (k === i ? { ...t, ...to } : t)), test!.join);
  const drop = (i: number) => write(test!.items.filter((_, k) => k !== i), test!.join);
  const add = (t: TestItem) => write([...test!.items, t], test!.join);
  // A flag is added once it is picked.
  let picking = $state(false);
  $effect(() => {
    if (!open) picking = false;
  });
  const helpOf = (t: TestItem) =>
    t.kind === "flag" ? doc.nameOf("flag", t.number ?? -1)?.help : doc.nameOf("variable", doc.variableNumber(t.left ?? "") ?? -1)?.help;
  // A step of the story keeps its number: the statements that set it have it.
  const steps = (t: TestItem) => /^\d/.test(helpOf(t) ?? "");
  const exact = (t: TestItem) => t.how === "==" || t.how === "!=";
  // The comparisons that are written as a number although it has a name.
  let byNumber = $state<number[]>([]);
  $effect(() => {
    if (!open) byNumber = [];
  });
  function choices(t: TestItem): [string, string][] {
    const all = (t.answers ?? []).map(([n, text]): [string, string] => [String(n), steps(t) ? `${n}: ${toLine(text)}` : toLine(text)]);
    return all.some(([n]) => n === t.right) ? all : [[t.right ?? "", t.right ?? ""], ...all];
  }
  const quiet = (e: Event) => e.stopPropagation();
</script>

{#if test && open && !doc.locked}
  <div class="tests" onclick={quiet} onkeydown={quiet} role="presentation">
    {#each test.items as t, i (i)}
      <div class="item">
        {#if i === 1}
          <select value={test.join} aria-label="Between" onchange={(e) => write(test!.items, e.currentTarget.value)}>
            <option value="and">and</option>
            <option value="or">or</option>
          </select>
        {:else if i > 1}<span class="muted">{test.join}</span>{/if}
        {#if t.kind === "flag"}
          <span class="muted">flag</span>
          <NamePick {doc} meaning="flag" text={t.flag ?? ""} number={t.number} label="Flag" onpick={(flag) => change(i, { flag })} />
          <select value={t.set ? "on" : "off"} aria-label="State" onchange={(e) => change(i, { set: e.currentTarget.value === "on" })}>
            <option value="on">is on</option>
            <option value="off">is off</option>
          </select>
        {:else}
          <NamePick {doc} meaning="variable" text={t.left ?? ""} label="Variable" onpick={(left) => change(i, { left })} />
          <select value={t.how} aria-label="Compare" onchange={(e) => change(i, { how: e.currentTarget.value })}>
            {#each HOW as [h, l]}<option value={h}>{l}</option>{/each}
          </select>
          {#if t.answers?.length && exact(t) && !byNumber.includes(i) && !doc.isVariable(t.right ?? "")}
            <select class="answer" value={t.right} aria-label="Answer" onchange={(e) => change(i, { right: e.currentTarget.value })}>
              {#each choices(t) as [n, text]}<option value={n}>{text}</option>{/each}
            </select>
            <button class="link" onclick={() => byNumber.push(i)}>number</button>
          {:else if doc.isVariable(t.right ?? "")}
            <NamePick {doc} meaning="variable" text={t.right ?? ""} label="Compared with" onpick={(right) => change(i, { right })} />
            <button class="link" onclick={() => change(i, { right: "0" })}>value</button>
          {:else}
            <input class="short" value={t.right} aria-label="Compared with" onchange={(e) => change(i, { right: e.currentTarget.value })} />
            <button class="link" title="Compare with a variable" onclick={() => change(i, { right: "result" })}>var</button>
          {/if}
        {/if}
        {#if test.items.length > 1}<button class="link" onclick={() => drop(i)}>Remove</button>{/if}
      </div>
      {#if helpOf(t)}<p class="muted help">{helpOf(t)}</p>{/if}
    {/each}
    {#if picking}
      <div class="item">
        <span class="muted">flag</span>
        <NamePick {doc} meaning="flag" text="" label="Flag" onpick={(flag) => ((picking = false), add({ kind: "flag", flag, set: true }))} />
        <button class="link" onclick={() => (picking = false)}>Cancel</button>
      </div>
    {/if}
    <div class="item">
      <button class="link" onclick={() => add({ kind: "compare", left: "result", how: "==", right: "1" })}>Add a comparison</button>
      <button class="link" onclick={() => (picking = true)}>Add a flag</button>
    </div>
  </div>
{:else if test}
  <span class="closed">
    {#each test.items as t, i}
      {#if i > 0}<span class="muted">{test.join}</span>{/if}
      {#if t.kind === "flag"}
        <span title={helpOf(t)}><span class="muted">flag</span> <code>{plain(t.flag ?? "")}</code> {t.set ? "is on" : "is off"}</span>
      {:else}
        <span title={helpOf(t)}><code>{plain(t.left ?? "")}</code> {HOW.find(([h]) => h === t.how)?.[1]} <code>{t.means && exact(t) && !steps(t) ? toLine(t.means) : plain(t.right ?? "")}</code>{#if t.means && (steps(t) || !exact(t))}{" "}<span class="muted">{toLine(t.means)}</span>{/if}</span>
      {/if}
    {/each}
  </span>
{:else if open && !doc.locked}
  <input
    class="text"
    value={node.head}
    aria-label="Test"
    onchange={(e) => doc.edit([{ edit: "head", path: node.path, text: e.currentTarget.value }])}
    onkeydown={quiet}
    onclick={quiet}
  />
{:else}
  <code>{node.head}</code>
{/if}

<style>
  .closed {
    display: inline-flex;
    flex-wrap: wrap;
    gap: 0.2rem 0.5rem;
  }
  code {
    padding: 0 0.35rem;
    border-radius: 4px;
    background: var(--panel-3);
    font: inherit;
  }
  .muted {
    color: var(--muted);
  }
  .tests {
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
  }
  .item {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.35rem;
  }
  input {
    width: 6.5rem;
    padding: 0.1rem 0.4rem;
  }
  input.short {
    width: 4rem;
  }
  .help {
    margin: 0;
    font-size: 0.82rem;
  }
  input.text {
    flex: 1;
  }
  select {
    padding: 0.1rem 0.3rem;
  }
  .link {
    padding: 0;
    border: none;
    background: none;
    box-shadow: none;
    color: var(--accent);
    font-size: 0.82rem;
    text-decoration: underline;
  }
</style>
