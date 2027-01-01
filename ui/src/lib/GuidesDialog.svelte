<script lang="ts">
  // The beginner guides (docs/guides) inside the app, opened on the one for
  // the page that is open.
  import { onMount, tick } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { toast } from "morphe/menu.svelte";
  import { colored } from "./colorize";
  import { GUIDES, type Inline } from "./guides";
  import { play } from "./sfx";

  let { first, onClose }: { first: string; onClose: () => void } = $props();

  let dialog = $state<HTMLDialogElement | null>(null);
  let page = $state<HTMLElement | null>(null);
  // svelte-ignore state_referenced_locally
  let open = $state(first);
  let query = $state("");
  const guide = $derived(GUIDES.find((g) => g.name === open) ?? GUIDES[0]);
  const shown = $derived.by(() => {
    const words = query.toLowerCase().split(/\s+/).filter(Boolean);
    return GUIDES.filter((g) => words.every((w) => g.words.includes(w)));
  });
  onMount(() => dialog?.showModal());

  async function show(name: string, part = "") {
    play("select");
    open = name;
    await tick();
    const at = part && page?.querySelector(`[id="${CSS.escape(`g-${part}`)}"]`);
    if (at) at.scrollIntoView({ block: "start" });
    else page?.scrollTo(0, 0);
  }
  // Only pages of the project's repositories are linked (app lib.rs).
  const openUrl = (page: string) => invoke("open_docs", { page });
  const SITE = "https://github.com/Project-Holon/";
  function follow(to: string) {
    if (to.startsWith(SITE)) return openUrl(to.slice(SITE.length)).catch((e) => toast(String(e), true));
    const [file, part] = to.split("#");
    const name = (file || open).split("/").pop()!.replace(/\.md$/, "");
    if (!file) show(open, part);
    // ../move-animations.md is the technical page, not the guide of that name.
    else if (GUIDES.some((g) => g.name === name) && (!file.startsWith("../") || name === "rules")) show(name, part);
    else openUrl(`kenon/blob/main/docs/${file.replace(/^\.\.\//, "")}`).catch((e) => toast(String(e), true));
  }
  const copy = (text: string) => navigator.clipboard.writeText(text).then(() => toast("Copied"), () => toast("Could not copy.", true));
</script>

{#snippet words(list: Inline[])}
  {#each list as w}{#if w.t === "code"}<code>{w.s}</code>{:else if w.t === "b"}<b>{w.s}</b>{:else if w.t === "i"}<i>{w.s}</i>{:else if w.t === "link"}<button class="link" onclick={() => follow(w.to)}>{w.s.replaceAll("`", "")}</button>{:else}{w.s}{/if}{/each}
{/snippet}

<dialog bind:this={dialog} class="window" onclose={onClose} aria-label="Guides">
  <aside>
    <h2>Guides</h2>
    <input type="search" placeholder="Search the guides" aria-label="Search the guides" bind:value={query} />
    <nav>
      {#each shown as g (g.name)}
        <button class="row-item" aria-current={g.name === guide.name} onclick={() => show(g.name)}><span>{g.title}</span></button>
      {:else}
        <p class="muted">Nothing found.</p>
      {/each}
    </nav>
  </aside>
  <section>
    <div class="top"><button onclick={() => dialog?.close()}>Close</button></div>
    <article bind:this={page}>
      <h1>{guide.title}</h1>
      {#each guide.blocks as b}
        {#if b.t === "h"}
          <svelte:element this={b.level <= 2 ? "h2" : "h3"} id="g-{b.id}">{b.text}</svelte:element>
        {:else if b.t === "p"}
          <p>{@render words(b.text)}</p>
        {:else if b.t === "ul"}
          <ul>{#each b.items as i}<li>{@render words(i)}</li>{/each}</ul>
        {:else if b.t === "ol"}
          <ol>{#each b.items as i}<li>{@render words(i)}</li>{/each}</ol>
        {:else if b.t === "table"}
          <table>
            {#if b.head.length}<thead><tr>{#each b.head as c}<th>{@render words(c)}</th>{/each}</tr></thead>{/if}
            <tbody>{#each b.rows as r}<tr>{#each r as c}<td>{@render words(c)}</td>{/each}</tr>{/each}</tbody>
          </table>
        {:else}
          <div class="code"><button onclick={() => copy(b.text)}>Copy</button><pre use:colored={{ text: b.text, kind: b.kind }}></pre></div>
        {/if}
      {/each}
    </article>
  </section>
</dialog>

<style>
  dialog {
    width: min(72rem, 94vw);
    height: min(54rem, 90vh);
    max-width: none;
    max-height: none;
    padding: 0;
    overflow: hidden;
    color: var(--ink);
  }
  dialog[open] {
    display: grid;
    grid-template-columns: 17rem minmax(0, 1fr);
  }
  dialog::backdrop {
    background: rgba(0, 0, 0, 0.55);
  }
  aside {
    display: flex;
    flex-direction: column;
    gap: 0.7rem;
    min-height: 0;
    padding: 1.1rem 0.8rem;
    background: var(--panel-2);
    border-right: 2px solid var(--outline);
  }
  aside h2 {
    margin: 0 0.4rem;
  }
  nav {
    min-height: 0;
    overflow-y: auto;
  }
  nav .row-item span {
    white-space: normal;
    line-height: 1.25;
  }
  section {
    display: grid;
    grid-template-rows: auto minmax(0, 1fr);
    min-height: 0;
  }
  .top {
    display: flex;
    justify-content: flex-end;
    padding: 0.7rem 0.9rem 0;
  }
  article {
    overflow-y: auto;
    padding: 0 2.2rem 2.5rem;
    line-height: 1.6;
  }
  article > * {
    max-width: 44rem;
  }
  h1 {
    margin: 0 0 1rem;
    font-size: 1.7rem;
    line-height: 1.2;
  }
  article h2 {
    margin: 2rem 0 0.5rem;
    font-size: 1.2rem;
  }
  article h3 {
    margin: 1.4rem 0 0.4rem;
  }
  p,
  ul,
  ol {
    margin: 0 0 0.9rem;
  }
  ul,
  ol {
    padding-left: 1.4rem;
  }
  li {
    margin: 0.25rem 0;
  }
  code {
    padding: 0.05rem 0.35rem;
    border-radius: 4px;
    background: var(--panel-3);
    font-size: 0.88em;
  }
  .link {
    display: inline;
    padding: 0;
    border: none;
    background: none;
    box-shadow: none;
    color: var(--accent);
    font: inherit;
    text-align: left;
    text-decoration: underline;
    text-underline-offset: 2px;
  }
  table {
    width: 100%;
    margin: 0 0 1.1rem;
    border-spacing: 0;
    border: 2px solid var(--rim);
    border-radius: var(--radius-s);
    font-size: 0.93rem;
  }
  th,
  td {
    padding: 0.45rem 0.8rem;
    text-align: left;
    vertical-align: top;
  }
  th {
    background: var(--panel-2);
    color: var(--muted);
    font-size: 0.82rem;
  }
  tr + tr td,
  thead + tbody td {
    border-top: 1px solid var(--rim);
  }
  .code {
    position: relative;
    margin: 0 0 1.1rem;
  }
  .code button {
    position: absolute;
    top: 0.5rem;
    right: 0.5rem;
    padding: 0.1rem 0.6rem;
    font-size: 0.78rem;
  }
  pre {
    margin: 0;
    padding: 0.9rem 1rem;
    overflow-x: auto;
    border: 2px solid var(--rim);
    border-radius: var(--radius-s);
    background: var(--panel-2);
    font-size: 0.86rem;
    line-height: 1.5;
  }
</style>
