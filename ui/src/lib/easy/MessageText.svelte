<script lang="ts">
  // A rule's message: text with names in it that the game fills in. A click
  // on a name picks what it shows.
  import PickRef, { type World } from "./PickRef.svelte";
  import { first } from "./lists.svelte";
  import { fieldKind, fieldTitle, isHidden } from "./names";
  import * as R from "./rule";

  let { text, world, readOnly, onput }: { text: string; world: World; readOnly: boolean; onput: (text: string) => void } = $props();

  const KINDS: [R.NameKind, string][] = [["mon", "Pokémon (nickname)"], ["species", "Pokémon (species)"], ["move", "Move"], ["item", "Item"], ["ability", "Ability"], ["type", "Type"], ["trainer", "Trainer"], ["number", "Number"]];
  const parts = $derived(R.readMessage(text));
  let open = $state<number | null>(null);
  /// Where a new name goes: the place last typed at.
  let caret: { part: number; pos: number } | null = null;
  const shown = $derived(open === null ? null : parts[open]);

  /// The names this event has, ready to put in.
  const ready = $derived(
    world.event.fields.flatMap((f): { title: string; kind: R.NameKind; value: R.Value }[] => {
      if (isHidden(world.event, f.name)) return [];
      const kind = f.kind === "mon" ? "mon" : fieldKind(world.event.name, f.name);
      const known = KINDS.find(([k]) => k === kind);
      return known ? [{ title: fieldTitle(world.event.name, f.name), kind: known[0], value: { a: { k: "event", name: f.name } } }] : [];
    }),
  );
  const title = (p: R.NamePart) => {
    const a = p.value.a;
    if (!p.value.op && a.k === "event") return fieldTitle(world.event.name, a.name);
    return KINDS.find(([k]) => k === p.kind)![1];
  };
  const put = (next: R.MessagePart[]) => onput(R.printMessage(next));
  const change = (i: number, p: R.MessagePart) => put(parts.map((old, n) => (n === i ? p : old)));
  function insert(key: string) {
    const r = key === "other" ? { kind: "number" as const, value: { a: { k: "num" as const, v: 0 } } } : ready[Number(key)];
    const name: R.MessagePart = { t: "name", kind: r.kind, value: r.value };
    const i = Math.min(caret?.part ?? parts.length - 1, parts.length - 1);
    const old = parts[i];
    if (old.t !== "text") return;
    const pos = caret?.part === i ? caret.pos : old.s.length;
    put([...parts.slice(0, i), { t: "text", s: old.s.slice(0, pos) }, name, { t: "text", s: old.s.slice(pos) }, ...parts.slice(i + 1)]);
    open = null;
    caret = null;
  }
  function drop(i: number) {
    const rest = parts.filter((_, n) => n !== i);
    open = null;
    put(rest);
  }
  // Another kind: the value goes with it.
  function kind(p: R.NamePart, k: R.NameKind): R.NamePart {
    const fit = ready.find((r) => r.kind === k);
    return { t: "name", kind: k, value: fit?.value ?? { a: { k: "num", v: first(k) } } };
  }
</script>

<div class="message">
  <div class="line">
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div class="text" onclick={(e) => e.target === e.currentTarget && (e.currentTarget.querySelector("input:last-of-type") as HTMLInputElement | null)?.focus()}>
      {#each parts as p, i}
        {#if p.t === "text"}
          <input value={p.s} disabled={readOnly} aria-label="Message" onblur={(e) => (caret = { part: i, pos: e.currentTarget.selectionStart ?? e.currentTarget.value.length })} onchange={(e) => change(i, { t: "text", s: e.currentTarget.value })} />
        {:else}
          <button disabled={readOnly} aria-expanded={open === i} onclick={() => (open = open === i ? null : i)}>{title(p)}</button>
        {/if}
      {/each}
    </div>
    {#if !readOnly}
      <select value="" aria-label="Insert a name" onchange={(e) => (insert(e.currentTarget.value), (e.currentTarget.value = ""))}>
        <option value="" disabled>Insert name</option>
        {#each ready as r, n}<option value={String(n)}>{r.title}</option>{/each}
        <option value="other">Other value</option>
      </select>
    {/if}
  </div>
  {#if shown?.t === "name" && open !== null}
    {@const at = open}
    <div class="edit">
      <span class="muted">Shows</span>
      <select value={shown.kind} aria-label="What the name is" onchange={(e) => change(at, kind(shown, e.currentTarget.value as R.NameKind))}>
        {#each KINDS as [k, label] (k)}<option value={k}>{label}</option>{/each}
      </select>
      <PickRef value={shown.value.a} kind={shown.kind} {world} label="Value" onpick={(a) => change(at, { ...shown, value: { a } })} />
      <button class="quiet" onclick={() => drop(at)}>Remove name</button>
    </div>
  {/if}
</div>

<style>
  .message {
    flex: 1 1 20rem;
    display: flex;
    flex-direction: column;
    gap: 0.45rem;
  }
  .line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.45rem;
  }
  /* One line of text, with the names as links in it. */
  .text {
    flex: 1 1 16rem;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    min-height: 2.2rem;
    padding: 0.15rem 0.6rem;
    border: 2px solid var(--outline);
    border-radius: var(--radius-s);
    background: var(--bg);
    cursor: text;
  }
  .text:focus-within {
    border-color: var(--accent);
  }
  .text input {
    field-sizing: content;
    min-width: 0.5rem;
    max-width: 100%;
    padding: 0.2rem 0;
    border: none;
    outline: none;
    border-radius: 0;
    background: none;
    box-shadow: none;
    white-space: pre;
  }
  .text input:last-of-type {
    flex: 1 1 auto;
  }
  .text button {
    padding: 0 0.1rem;
    border: none;
    border-radius: 2px;
    background: none;
    box-shadow: none;
    color: var(--accent);
    font: inherit;
    font-weight: 600;
    text-decoration: underline;
    text-underline-offset: 3px;
    cursor: pointer;
  }
  .text button[aria-expanded="true"] {
    background: color-mix(in srgb, var(--accent) 16%, transparent);
  }
  .edit {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.45rem;
  }
</style>
