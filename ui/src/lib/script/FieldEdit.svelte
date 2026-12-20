<script lang="ts">
  import SearchSelect from "morphe/SearchSelect.svelte";
  import { itemIcon, trainerIcon } from "../icons.svelte";
  import NamePick from "./NamePick.svelte";
  import { plain, stepWords, words, type Named, type Node, type Option, type ScriptDoc } from "./doc.svelte";

  // One value of a statement: words while it is closed, a picker or a text
  // field once its statement is selected. Every value can be a variable
  // where the game allows one.
  let {
    doc,
    node,
    index,
    open,
    bare: unlabelled = false,
    title = "",
    raw = false,
  }: {
    doc: ScriptDoc;
    node: Node;
    index: number;
    open: boolean;
    /// Without its label.
    bare?: boolean;
    /// What the statement is called: a label it already says is left out.
    title?: string;
    /// As a number, whatever it stands for.
    raw?: boolean;
  } = $props();

  const f = $derived(node.fields![index]);
  const label = $derived(f.label.replace(/([A-Z])/g, " $1").toLowerCase());
  const bare = $derived(unlabelled || title.toLowerCase().split(" ").includes(label) || (f.kind === "code" && label === "target"));
  const variable = $derived(f.kind === "var" || (f.kind === "value" && doc.isVariable(f.text) && !(f.meaning === "character" && f.text === "speaker")));

  const DIRECTIONS = ["Up", "Down", "Left", "Right"];
  // The two people a script can name without a number.
  const PLAYER = -1;
  const SPEAKER = -2;
  const entries = (l: Named[]) => l.map((n): Option => [n.number, n.name]);
  // Music and jingles come before the sound effects in the game's one list.
  const EFFECTS = 1350;
  const sounds = (effects: boolean) => {
    const mine = (n: Named) => n.number >= EFFECTS === effects;
    return entries([...doc.named.sounds.filter(mine), ...doc.named.sounds.filter((n) => !mine(n))]);
  };
  const options = $derived.by((): Option[] | null => {
    const named = (l: string[]) => l.map((n, i): Option => [i, n || `(${i})`]);
    switch (f.meaning) {
      case "item":
        return named(doc.lists.item);
      case "species":
        return named(doc.lists.species);
      case "move":
        return named(doc.lists.move);
      case "trainer":
        return doc.lists.trainer;
      case "zone":
        return doc.lists.zone;
      case "music":
        return sounds(false);
      case "sound":
        return sounds(true);
      case "script":
        return entries(doc.named.scripts);
      case "subway":
        return entries(doc.named.subway);
      case "look":
        return entries(doc.named.looks);
      case "flag":
        return entries(doc.named.flags);
      case "character":
        return [[PLAYER, "Player"], [SPEAKER, "The one spoken to"], ...entries(doc.named.people)];
      case "step":
        return named(doc.catalogue.steps.map(stepWords));
      case "yesno":
        return [
          [1, "Yes"],
          [0, "No"],
        ];
      case "direction":
        return DIRECTIONS.map((d, i): Option => [i, d]);
    }
    return f.options ?? null;
  });
  const number = $derived.by(() => {
    if (f.meaning === "step") return doc.catalogue.steps.indexOf(f.text);
    if (f.meaning === "character" && f.text === "player") return PLAYER;
    if (f.meaning === "character" && f.text === "speaker") return SPEAKER;
    return f.number;
  });
  // A number without a name is in the list too while it is the value.
  const choice = $derived(options && number !== undefined && !options.some(([v]) => v === number) ? [[number, unnamed()] as Option, ...options] : options);
  const help = $derived(f.meaning === "flag" && f.number !== undefined ? doc.nameOf("flag", f.number)?.help : variable ? doc.nameOf("variable", doc.variableNumber(f.text) ?? -1)?.help : undefined);
  const icon = $derived(f.meaning === "item" ? itemIcon : f.meaning === "trainer" ? trainerIcon : undefined);
  const picture = $derived(icon && f.number !== undefined ? icon(f.number) : null);
  const parts = $derived(
    f.kind === "code" ? doc.names(["script", "sub"]) : f.kind === "data" ? doc.names([f.label === "warps" ? "warps" : "moves"]) : null,
  );

  const shown = $derived.by(() => {
    if (raw) return f.text;
    const at = number === undefined ? undefined : options?.find(([v]) => v === number)?.[1];
    return at ?? (f.number !== undefined ? unnamed() : parts ? words(f.text) : (WORDS[f.text] ?? plain(f.text)));
  });
  const WORDS: Record<string, string> = { ownText: "this file's text", zoneText: "the map's text" };
  function unnamed() {
    return f.meaning === "character" ? `Person ${f.number}` : plain(f.text);
  }
  const set = (text: string) => doc.setField(node, index, text.trim());
  function choose(n: number) {
    if (f.meaning === "step") set(doc.catalogue.steps[n]);
    else set(n === PLAYER ? "player" : n === SPEAKER ? "speaker" : String(n));
  }
  const quiet = (e: Event) => e.stopPropagation();
  function goTo(name: string) {
    const i = doc.partNamed(name);
    if (i >= 0) doc.select([i]);
  }
</script>

{#if !open || doc.locked}
  <span class="closed">
    {#if raw}<span class="label">Message</span>{:else if !bare}<span class="label">{label}</span>{/if}
    {#if picture}<img src={picture} alt="" />{/if}
    {#if parts}
      <button class="value go" title="Open" onclick={(e) => (quiet(e), goTo(f.text))}>{shown}</button>
    {:else}
      <span class="value" title={help}>{shown}</span>
    {/if}
  </span>
{:else}
  <span class="field" onclick={quiet} onkeydown={quiet} role="presentation">
    {#if raw}<span class="label">Message</span>{:else if !bare}<span class="label">{label}</span>{/if}
    {#if parts}
      <select value={f.text} onchange={(e) => set(e.currentTarget.value)} aria-label={label}>
        {#each parts as p}<option value={p}>{words(p)}</option>{/each}
      </select>
      <button class="link" onclick={() => goTo(f.text)}>Open</button>
    {:else if raw}
      <input value={f.text} aria-label={label} onchange={(e) => set(e.currentTarget.value)} onkeydown={(e) => e.key === "Enter" && e.currentTarget.blur()} />
    {:else if variable}
      <NamePick {doc} meaning="variable" text={f.text} {label} onpick={set} />
      {#if f.kind === "value"}<button class="link" onclick={() => (options ? choose(options[0][0]) : set("0"))}>value</button>{/if}
    {:else if f.meaning === "flag"}
      <NamePick {doc} meaning="flag" text={f.text} number={f.number} {label} onpick={set} />
      {#if f.kind === "value"}<button class="link" title="Use a variable" onclick={() => set("result")}>var</button>{/if}
    {:else}
      {#if choice && number !== undefined}
        {#if choice.length <= 4}
          <select value={String(number)} onchange={(e) => choose(Number(e.currentTarget.value))} aria-label={label}>
            {#each choice as [v, text]}<option value={String(v)}>{text}</option>{/each}
          </select>
        {:else}
          <span class="pick"><SearchSelect value={number} options={choice} {icon} {label} onchange={choose} /></span>
        {/if}
      {:else}
        <input value={f.text} aria-label={label} onchange={(e) => set(e.currentTarget.value)} onkeydown={(e) => e.key === "Enter" && e.currentTarget.blur()} />
      {/if}
      {#if f.kind === "value"}<button class="link" title="Use a variable" onclick={() => set("result")}>var</button>{/if}
    {/if}
  </span>
{/if}

<style>
  .closed,
  .field {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    min-width: 0;
    max-width: 100%;
  }
  .field {
    flex-wrap: wrap;
  }
  .closed .value {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    max-width: 18rem;
    padding: 0 0.4rem;
    border-radius: 4px;
    background: var(--panel-3);
  }
  .go {
    border: none;
    box-shadow: none;
    color: var(--accent);
    font: inherit;
  }
  .label {
    color: var(--faint);
    font-size: 0.82rem;
  }
  img {
    width: 20px;
    height: 20px;
    object-fit: contain;
    image-rendering: pixelated;
  }
  input {
    width: 7rem;
    padding: 0.1rem 0.4rem;
  }
  select {
    padding: 0.1rem 0.3rem;
    max-width: 14rem;
  }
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
