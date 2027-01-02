<script lang="ts">
  // The battle terrains a mod adds (core battle_terrains.rs): how long one
  // lasts, what it does, its texts and its picture.
  import { invoke } from "@tauri-apps/api/core";
  import { toast } from "morphe/menu.svelte";
  import EffectPicture from "../lib/EffectPicture.svelte";
  import { modGetSettings } from "../lib/modApi";
  import { play } from "../lib/sfx";

  let { version, readOnly, onSaved }: { version: number; readOnly: boolean; onSaved: () => void } = $props();

  interface Terrain {
    name: string;
    words: [string, string][];
    texts: Record<string, Record<string, string>>;
  }
  const TYPES = ["normal", "fighting", "flying", "poison", "ground", "rock", "bug", "ghost", "steel", "fire", "water", "grass", "electric", "psychic", "ice", "dragon", "dark"];
  const BLOCKS: [string, string][] = [["status", "Every status"], ["sleep", "Sleep"], ["poison", "Poison"], ["burn", "Burn"], ["paralysis", "Paralysis"], ["freeze", "Freeze"], ["confusion", "Confusion"], ["infatuation", "Infatuation"], ["drowsy", "Drowsiness"], ["priority", "Priority moves"]];
  const LINES: [string, string, string][] = [["start", "When it starts", "The ground began to glow!"], ["end", "When it ends", "The ground cooled down."], ["blocked", "When it blocks something", "The heat protects the Pokémon!"], ["hurts", "When it hurts a Pokémon", "The heat hurts the Pokémon!"]];
  const LANGUAGES: [string, string][] = [["", "Every language"], ["en", "English"], ["de", "German"], ["fr", "French"], ["it", "Italian"], ["es", "Spanish"]];

  let list = $state<Terrain[]>([]);
  let original = $state("[]");
  let at = $state(0);
  let types = $state.raw(TYPES);
  let language = $state("");
  let error = $state<string | null>(null);
  let saving = $state(false);
  const t = $derived(list[at] as Terrain | undefined);
  const dirty = $derived(JSON.stringify(list) !== original);

  $effect(() => {
    void version;
    invoke<Terrain[]>("battle_terrains")
      .then((l) => {
        original = JSON.stringify(l);
        list = l;
        at = Math.min(at, Math.max(0, l.length - 1));
      })
      .catch((e) => (error = String(e)));
    invoke<{ types: string[] }>("evolution_ways", { species: 1, form: null })
      .then((w) => (types = [...TYPES, ...w.types]))
      .catch(() => {});
  });

  const title = (s: string) => s.split("_").map((w) => w.charAt(0).toUpperCase() + w.slice(1)).join(" ");
  const get = (key: string) => t?.words.find(([k]) => k === key)?.[1] ?? "";
  function set(key: string, value: string) {
    if (!t) return;
    const word = t.words.find(([k]) => k === key);
    if (!value) t.words = t.words.filter(([k]) => k !== key);
    else if (word) word[1] = value;
    else t.words.push([key, value]);
  }
  const items = (key: string) => get(key).split(",").filter(Boolean);
  function toggle(key: string, item: string) {
    const now = items(key);
    set(key, (now.includes(item) ? now.filter((x) => x !== item) : [...now, item]).join(","));
  }
  // "fire:1.3,grass:0.5"
  const ratios = (key: string) => items(key).map((x) => x.split(":") as [string, string]);
  const setRatios = (key: string, rows: [string, string][]) => set(key, rows.map(([a, b]) => `${a}:${b}`).join(","));
  const heals = $derived(get("heal") ? "heal" : get("hurt") ? "hurt" : "");
  function setHeals(way: string, part = get("heal") || get("hurt") || "16") {
    set("heal", way === "heal" ? part : "");
    set("hurt", way === "hurt" ? part : "");
    if (way !== "hurt") set("spare", "");
  }
  function say(line: string, value: string) {
    if (!t) return;
    const said = { ...(t.texts[line] ?? {}) };
    // (the file writes the second line as \n)
    if (value.trim()) said[language] = value.trim().replace(/\s*\r?\n\s*/g, "\\n");
    else delete said[language];
    t.texts[line] = said;
  }
  const lines = (s: string | undefined) => (s ?? "").replaceAll("\\n", "\n");
  function insert(e: MouseEvent, line: string, name: string) {
    const box = (e.currentTarget as HTMLElement).parentElement!.querySelector("textarea")!;
    box.setRangeText(name, box.selectionStart, box.selectionEnd, "end");
    say(line, box.value);
    box.focus();
  }
  const picture = $derived(get("scroll").split(","));
  function setPicture(key: "background" | "scroll" | "scroll.2", value: string) {
    if (key === "background") return set("background", value);
    const [x, y] = key === "scroll" ? [value, picture[1] ?? ""] : [picture[0] ?? "", value];
    set("scroll", Number(y) ? `${x || 0},${y}` : Number(x) ? x : "");
  }

  async function add() {
    // The name carries the mod's own, so that two mods do not meet.
    const mod = await modGetSettings().then(([m]) => m.name ?? "").catch(() => "");
    const own = mod.toLowerCase().replace(/[^a-z0-9]+/g, "_").replace(/^[_0-9]+|_+$/g, "").slice(0, 20);
    const base = own ? `${own}_terrain` : "new_terrain";
    let name = base;
    for (let n = 2; list.some((x) => x.name === name); n++) name = `${base}_${n}`;
    list.push({ name, words: [["turns", "5"], ["affects", "grounded"]], texts: {} });
    at = list.length - 1;
    play("select");
  }
  function remove() {
    list.splice(at, 1);
    at = Math.max(0, at - 1);
    play("cancel");
  }
  async function save() {
    saving = true;
    try {
      await invoke("set_battle_terrains", { terrains: $state.snapshot(list) });
      original = JSON.stringify(list);
      play("save");
      onSaved();
    } catch (e) {
      toast(String(e));
      play("cancel");
    } finally {
      saving = false;
    }
  }
</script>

{#snippet moves(key: string, label: string)}
  <div class="rows">
    <h4>{label}</h4>
    {#each ratios(key) as [type, ratio], i}
      <div class="row">
        <select value={type} disabled={readOnly} aria-label="Type" onchange={(e) => setRatios(key, ratios(key).map((r, n) => (n === i ? [e.currentTarget.value, r[1]] : r)))}>
          {#each types as x}<option value={x}>{title(x)}</option>{/each}
        </select>
        <label>× <input type="number" min="0.1" max="4" step="0.1" value={ratio} disabled={readOnly} aria-label="Power" onchange={(e) => setRatios(key, ratios(key).map((r, n) => (n === i ? [r[0], e.currentTarget.value || "1"] : r)))} /></label>
        {#if !readOnly}<button class="quiet" onclick={() => setRatios(key, ratios(key).filter((_, n) => n !== i))}>Remove</button>{/if}
      </div>
    {/each}
    {#if !readOnly && ratios(key).length < 8}<button class="add" onclick={() => setRatios(key, [...ratios(key), [types.find((x) => !ratios(key).some(([y]) => y === x)) ?? "normal", "1.3"]])}>Add a type</button>{/if}
  </div>
{/snippet}

{#snippet chips(key: string, all: [string, string][])}
  <div class="chips">
    {#each all as [id, label] (id)}
      <button class="chip" aria-pressed={items(key).includes(id)} disabled={readOnly} onclick={() => toggle(key, id)}>{label}</button>
    {/each}
  </div>
{/snippet}

<section class="terrains">
  <aside>
    {#if !readOnly}<button class="new" onclick={add}>New terrain</button>{/if}
    {#each list as x, i (i)}
      <button class="row-item" aria-current={i === at} onclick={() => ((at = i), play("select"))}>{title(x.name)}</button>
    {/each}
  </aside>

  <div class="main">
    {#if error}<p class="bad pad">{error}</p>{/if}
    {#if t}
      <header>
        <h2>{title(t.name)}</h2>
        {#if !readOnly}
          <button class="quiet" onclick={remove}>Remove</button>
          <button disabled={!dirty || saving} onclick={() => (list = JSON.parse(original))}>Discard</button>
          <button class="primary" disabled={!dirty || saving} onclick={save}>{saving ? "Saving..." : "Save"}</button>
        {/if}
      </header>
      <div class="blocks">
      <div class="window block">
        <h3>Terrain</h3>
        <div class="fields">
          <label class="field"><span>Name in rules</span><input class="wide" value={t.name} disabled={readOnly} onchange={(e) => (t.name = e.currentTarget.value.trim().toLowerCase().replace(/[^a-z0-9_]+/g, "_"))} /></label>
          <label class="field"><span>Turns (0: no end)</span><input type="number" min="0" max="255" value={get("turns") || "0"} disabled={readOnly} onchange={(e) => set("turns", e.currentTarget.value || "0")} /></label>
          <label class="field">
            <span>Affects</span>
            <select value={get("affects") || "grounded"} disabled={readOnly} onchange={(e) => set("affects", e.currentTarget.value)}>
              <option value="grounded">Pokémon on the ground</option>
              <option value="all">Every Pokémon</option>
            </select>
          </label>
        </div>
        <EffectPicture value={get("background")} left={picture[0] ?? ""} up={picture[1] ?? ""} {readOnly} onChange={setPicture} />
      </div>

      <div class="window block">
        <h3>Power of moves</h3>
        <div class="two">
          {@render moves("power", "Moves they use")}
          {@render moves("taken", "Moves that hit them")}
        </div>
      </div>

      <div class="window block">
        <h3>At the end of each turn</h3>
        <div class="fields">
          <label class="field">
            <span>HP</span>
            <select value={heals} disabled={readOnly} onchange={(e) => setHeals(e.currentTarget.value)}>
              <option value="">No change</option>
              <option value="heal">Heals</option>
              <option value="hurt">Takes damage</option>
            </select>
          </label>
          {#if heals}
            <label class="field">
              <span>How much</span>
              <select value={get(heals)} disabled={readOnly} onchange={(e) => setHeals(heals, e.currentTarget.value)}>
                {#each ["2", "3", "4", "8", "16", "32", ...(["2", "3", "4", "8", "16", "32"].includes(get(heals)) ? [] : [get(heals)])] as n}<option value={n}>1/{n} of its HP</option>{/each}
              </select>
            </label>
          {/if}
        </div>
        {#if heals === "hurt"}
          <h4>Types it does not hurt</h4>
          {@render chips("spare", types.map((x) => [x, title(x)]))}
        {/if}
      </div>

      <div class="window block">
        <h3>Blocks</h3>
        {@render chips("block", BLOCKS)}
      </div>

      <div class="window block">
        <div class="texts">
          <h3>Messages</h3>
          <select bind:value={language} aria-label="Language">
            {#each LANGUAGES as [id, label] (id)}<option value={id}>{label}</option>{/each}
          </select>
        </div>
        {#each LINES.filter(([key]) => key !== "hurts" || heals === "hurt") as [key, label, example] (key)}
          <div class="field">
            <span>{label}</span>
            <div class="row">
              <textarea class="line" rows="2" aria-label={label} value={lines(t.texts[key]?.[language])} placeholder={lines(t.texts[key]?.[""]) || example} disabled={readOnly} onchange={(e) => say(key, e.currentTarget.value)}></textarea>
              {#if key !== "end" && !readOnly}
                <button class="quiet" title="Put the Pokémon's name at the cursor" onclick={(e) => insert(e, key, "{mon}")}>Pokémon</button>
                <button class="quiet" title="Put the move's name at the cursor" onclick={(e) => insert(e, key, "{move}")}>Move</button>
              {/if}
            </div>
          </div>
        {/each}
      </div>
      </div>
    {:else}
      <p class="muted pad">No terrain yet.</p>
    {/if}
  </div>
</section>

<style>
  .terrains {
    display: grid;
    grid-template-columns: 14rem minmax(0, 1fr);
    height: 100%;
    min-height: 0;
  }
  aside {
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
    padding: 0.75rem;
    overflow-y: auto;
    border-right: 2px solid var(--outline);
    background: var(--panel);
  }
  .new {
    margin-bottom: 0.5rem;
  }
  .main {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }
  header {
    padding: 0.75rem 1rem;
    border-bottom: 2px solid var(--outline);
    background: var(--panel);
  }
  .blocks {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 1rem;
    padding: 1rem;
    overflow-y: auto;
  }
  .block {
    flex: none;
  }
  .pad {
    padding: 1rem;
  }
  header,
  .texts {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }
  header h2,
  .texts h3 {
    flex: 1;
  }
  h2,
  h3,
  h4,
  p {
    margin: 0;
  }
  h4 {
    font-size: 0.9rem;
  }
  .block {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
    padding: 0.9rem 1rem;
  }
  .fields {
    display: flex;
    flex-wrap: wrap;
    gap: 0.6rem 1rem;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
  }
  .field > span {
    font-size: 0.8rem;
    color: var(--muted);
  }
  input[type="number"] {
    width: 5.5rem;
  }
  .wide {
    width: 16rem;
  }
  .line {
    width: 34rem;
    max-width: 100%;
    resize: vertical;
  }
  .two {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(19rem, 1fr));
    gap: 1rem;
  }
  .rows {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 0.45rem;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 0.35rem;
  }
  .chip {
    padding: 0.25rem 0.7rem;
    border-radius: 999px;
    font-size: 0.85rem;
  }
  .chip[aria-pressed="true"] {
    background: var(--accent);
    color: var(--accent-ink);
  }
</style>
