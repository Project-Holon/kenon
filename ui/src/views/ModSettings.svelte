<script lang="ts">
  import { gameOf, PAIRS, shortName } from "../lib/games";
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { debounced } from "morphe/cache.svelte";
  import { modCheckSettings, modGetSettings, modSaveSettings, type Diagnostic, type ModSettings } from "../lib/modApi";
  import { play } from "../lib/sfx";
  import ModOptions from "./ModOptions.svelte";

  let { readOnly, onSaved }: { readOnly: boolean; onSaved: () => void } = $props();

  const blank: ModSettings = {
    name: "",
    order: 0,
    description: "",
    author: "",
    version: "",
    tags: [],
    icon: null,
    links: [],
    game: null,
    games: [],
    api: null,
    port: null,
    code: null,
    state: null,
    settings: null,
    multiplayer: null,
    tables: [],
  };
  let form = $state<ModSettings>({ ...blank });
  let original = $state<ModSettings>({ ...blank });
  let apiVersion = $state(0);
  let problems = $state<Diagnostic[]>([]);
  let error = $state<string | null>(null);
  let busy = $state(false);
  let loaded = $state(false);
  let tab = $state<"general" | "options">("general");

  // The form as the file keeps it: an empty box is no value.
  const clean = (s: ModSettings): ModSettings => {
    const text = (v: string | null) => (v?.trim() ? v.trim() : null);
    const code = text(s.code);
    return {
      name: s.name.trim(),
      order: Number.isFinite(s.order) ? Math.trunc(s.order) : 0,
      description: s.description.replace(/\s+/g, " ").trim(),
      author: s.author.trim(),
      version: s.version.trim(),
      tags: [...new Set(s.tags.map((t) => t.trim().toLowerCase()).filter((t) => t))],
      icon: text(s.icon),
      links: s.links.map((l) => l.trim()).filter((l) => l),
      game: text(s.game),
      games: s.games,
      api: Number.isFinite(s.api) ? s.api : null,
      port: text(s.port),
      code,
      state: text(s.state),
      settings: text(s.settings),
      multiplayer: text(s.multiplayer),
      tables: s.tables,
    };
  };

  async function load() {
    try {
      const [settings, , api] = await modGetSettings();
      form = { ...settings };
      original = { ...settings };
      apiVersion = api;
      problems = await modCheckSettings(clean(settings));
    } catch (e) {
      error = String(e);
    }
    loaded = true;
  }
  // The oldest eidos the mod works on: kenon sets it from what the mod
  // uses (app mod_min_eidos, core min_eidos).
  let minEidos = $state<{ version: number[] | null; because: string[] } | null>(null);
  onMount(() => {
    if (!readOnly) load();
    invoke<{ version: number[] | null; because: string[] }>("mod_min_eidos")
      .then((n) => (minEidos = n))
      .catch(() => (minEidos = null));
  });

  const dirty = $derived(JSON.stringify(clean(form)) !== JSON.stringify(clean(original)));
  const hasCode = $derived(!!form.code?.trim());
  // The games of the pair the mod is for. Its data is laid out for that pair
  // (or both), so the pair itself is chosen when the mod is made.
  const pairs = $derived(PAIRS.filter((p) => p.games.some((g) => form.games.includes(g))));
  const gameChoice = $derived(form.games.join(" "));
  const watched = debounced(() => JSON.stringify(clean(form)), 250);
  let seq = 0;
  $effect(() => {
    const text = watched.value;
    // A value from before the load (or an older edit) is stale: skip it.
    if (readOnly || !loaded || text !== JSON.stringify(clean(form))) return;
    const my = ++seq;
    modCheckSettings(JSON.parse(text))
      .then((d) => my === seq && (problems = d))
      .catch((e) => (error = String(e)));
  });

  // Typing a code file for the first time offers the api the port accepts.
  function codeChanged() {
    if (hasCode && form.api === null) form.api = apiVersion;
  }

  async function save() {
    busy = true;
    error = null;
    try {
      await modSaveSettings(clean(form));
      play("save");
      await load();
      onSaved();
    } catch (e) {
      error = String(e);
      play("cancel");
    } finally {
      busy = false;
    }
  }

  // Saving options may add the manifest's options-file line.
  function optionsSaved(path: string | null) {
    if (form.settings === original.settings) form.settings = path;
    original.settings = path;
    onSaved();
  }

  const about = (field: string) => problems.filter((p) => p.field === field);
</script>

<div class="settings">
  <header>
    <h2>Mod settings</h2>
    {#if !readOnly}
      <div class="tabs" role="tablist">
        <button role="tab" aria-selected={tab === "general"} class:primary={tab === "general"} onclick={() => (tab = "general")}>General</button>
        <button role="tab" aria-selected={tab === "options"} class:primary={tab === "options"} onclick={() => (tab = "options")}>Options</button>
      </div>
    {/if}
    <div class="spacer"></div>
    {#if !readOnly && tab === "general"}
      <button disabled={!dirty || busy} onclick={() => (form = { ...original })}>Discard</button>
      <button class="primary" disabled={!dirty || busy} onclick={save}>Save</button>
    {/if}
  </header>

  {#if readOnly}
    <p class="muted pad">Open a project to edit its settings.</p>
  {:else}
    <div class="scroll" hidden={tab !== "general"}>
      {#if error}<p class="bad">{error}</p>{/if}
      <form onsubmit={(e) => (e.preventDefault(), dirty && !busy && save())}>
        <label for="mod-name">Name</label>
        <div class="field">
          <input id="mod-name" bind:value={form.name} />
          {#each about("name") as p}<p class="bad">{p.message}</p>{/each}
        </div>

        <label for="mod-description">Description</label>
        <div class="field">
          <textarea id="mod-description" rows="2" bind:value={form.description}></textarea>
          <p class="hint muted">A sentence or two for players. The mod index shows it.</p>
        </div>

        <label for="mod-author">Author</label>
        <div class="field">
          <input id="mod-author" bind:value={form.author} />
        </div>

        <label for="mod-version">Version</label>
        <div class="field">
          <input id="mod-version" placeholder="1.0.0" bind:value={form.version} />
          {#each about("version") as p}<p class={p.severity === "error" ? "bad" : "warn"}>{p.message}</p>{/each}
        </div>

        <label for="mod-tags">Tags</label>
        <div class="field">
          <input
            id="mod-tags"
            placeholder="hard, rules"
            value={form.tags.join(",")}
            oninput={(e) => (form.tags = e.currentTarget.value.split(","))}
          />
          <p class="hint muted">Words that sort the mod in the mod index, split by commas.</p>
        </div>

        <label for="mod-icon">Icon</label>
        <div class="field">
          <input
            id="mod-icon"
            placeholder="item 280"
            value={form.icon ?? ""}
            oninput={(e) => (form.icon = e.currentTarget.value)}
          />
          <p class="hint muted">
            The mod's picture: <code>item 280</code> (an item's bag icon), <code>species 25</code> (a Pokémon), or a
            square PNG in the mod folder, at most 256x256 and 64 KB.
          </p>
          {#each about("icon") as p}<p class={p.severity === "error" ? "bad" : "warn"}>{p.message}</p>{/each}
        </div>

        <label for="mod-links">Links</label>
        <div class="field">
          <textarea
            id="mod-links"
            rows="2"
            placeholder="Forum thread | https://example.org/thread"
            value={form.links.join("\n")}
            oninput={(e) => (form.links = e.currentTarget.value.split("\n"))}
          ></textarea>
          <p class="hint muted">Pages about the mod or its makers, one per line: text, a bar, then an https address. The mod index shows them.</p>
          {#each about("links") as p}<p class="warn">{p.message}</p>{/each}
        </div>

        <label for="mod-game">Works on</label>
        <div class="field">
          <select
            id="mod-game"
            value={gameChoice}
            disabled={pairs.length !== 1}
            onchange={(e) => (form.games = e.currentTarget.value.split(" "))}
          >
            {#if pairs.length === 1}
              {@const p = pairs[0]}
              <option value={p.games.join(" ")}>{p.name}</option>
              {#each p.games as g (g)}<option value={g}>{shortName(g)} only</option>{/each}
            {:else}
              <option value={gameChoice}>{form.games.length === 4 ? "All four games" : form.games.map((g) => shortName(gameOf(g))).join(", ")}</option>
            {/if}
          </select>
          <p class="hint muted">
            {#if pairs.length === 1}
              Players without this game see the mod as unavailable. Choose both only if the mod changes nothing that
              differs between them.
            {:else}
              The mod has a part for each pair of games.
            {/if}
          </p>
          {#each about("game") as p}<p class="bad">{p.message}</p>{/each}
        </div>

        {#if minEidos}
          <span class="label">Required eidos version</span>
          <div class="field">
            <p class="value" title={minEidos.because.join(", ")}>
              {minEidos.version ? `${minEidos.version.join(".")} or later` : "Any version"}
            </p>
            <p class="hint muted">Determined by mod features.</p>
          </div>
        {/if}

        <label for="mod-order">Load order</label>
        <div class="field">
          <input id="mod-order" type="number" step="1" bind:value={form.order} />
          <p class="hint muted">Lower loads first. When two mods change the same file, the later one wins.</p>
          {#each about("order") as p}<p class="bad">{p.message}</p>{/each}
        </div>

        <label for="mod-code">Code file</label>
        <div class="field">
          <input
            id="mod-code"
            placeholder="none"
            value={form.code ?? ""}
            oninput={(e) => ((form.code = e.currentTarget.value), codeChanged())}
          />
          <p class="hint muted">The mod's compiled code, as a path inside the mod folder.</p>
          {#each about("code") as p}<p class={p.severity === "error" ? "bad" : "warn"}>{p.message}</p>{/each}
        </div>

        <label for="mod-api">API version</label>
        <div class="field">
          <input
            id="mod-api"
            type="number"
            min="0"
            step="1"
            placeholder="none"
            value={form.api ?? ""}
            oninput={(e) => (form.api = e.currentTarget.value === "" ? null : Number(e.currentTarget.value))}
          />
          <p class="hint muted">
            The mod interface the mod is built for; the newest is {apiVersion}. Code needs it. Without code, it keeps
            older versions of the game from loading the mod without its newer rules.
          </p>
          {#each about("api") as p}<p class="bad">{p.message}</p>{/each}
        </div>

        <label for="mod-port">Game version</label>
        <div class="field">
          <input id="mod-port" placeholder="none" bind:value={form.port} />
          <p class="hint muted">The game version the hooks are built for. Hooks need it.</p>
          {#each about("port") as p}<p class="warn">{p.message}</p>{/each}
        </div>

        <label for="mod-state">Save name</label>
        <div class="field">
          <input id="mod-state" placeholder="made from the name" bind:value={form.state} />
          <p class="hint muted">The folder name for the mod's saved data.</p>
          {#each about("state") as p}<p class="bad">{p.message}</p>{/each}
        </div>

        <label for="mod-multiplayer">Multiplayer version</label>
        <div class="field">
          <input
            id="mod-multiplayer"
            type="number"
            min="1"
            step="1"
            placeholder="none"
            value={form.multiplayer ?? ""}
            oninput={(e) => (form.multiplayer = e.currentTarget.value)}
          />
          <p class="hint muted">Players can start together only when their copies of this mod have the same number. Leave empty if the mod has no multiplayer part.</p>
          {#each about("multiplayer") as p}<p class={p.severity === "error" ? "bad" : "warn"}>{p.message}</p>{/each}
        </div>

        <label for="mod-settings">Options file</label>
        <div class="field">
          <input id="mod-settings" placeholder="none" bind:value={form.settings} />
          <p class="hint muted">A file in the mod folder that lists the mod's options for the game's settings screen.</p>
          {#each about("settings") as p}<p class="bad">{p.message}</p>{/each}
        </div>

        {#if form.tables.length}
          <span class="label">Tables</span>
          <div class="field">
            <p>{form.tables.map((t) => t.name || "(no name)").join(", ")}</p>
            <p class="hint muted">Edit them in Tables.</p>
            {#each about("tables") as p}<p class={p.severity === "error" ? "bad" : "warn"}>{p.message}</p>{/each}
          </div>
        {/if}
      </form>
    </div>
    <div class="pane" hidden={tab !== "options"}>
      <ModOptions modName={form.name} onSaved={optionsSaved} />
    </div>
  {/if}
</div>

<style>
  .settings {
    display: grid;
    grid-template-rows: auto minmax(0, 1fr);
    height: 100%;
  }
  header {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    padding: 0.5rem 1rem;
    border-bottom: 2px solid var(--outline);
  }
  .spacer {
    flex: 1;
  }
  .tabs {
    display: flex;
    gap: 0.3rem;
  }
  .pane {
    min-height: 0;
    min-width: 0;
  }
  .pane[hidden],
  .scroll[hidden] {
    display: none;
  }
  .scroll {
    overflow-y: auto;
    padding: 1rem;
  }
  .pad {
    padding: 1rem;
  }
  form {
    display: grid;
    grid-template-columns: 9rem minmax(0, 32rem);
    gap: 0.9rem 1rem;
    align-items: start;
  }
  label,
  .label {
    font-weight: 600;
    padding-top: 0.45rem;
  }
  .field {
    display: grid;
    gap: 0.25rem;
  }
  .value {
    margin: 0;
    padding-top: 0.45rem;
  }
  .field input,
  .field select,
  .field textarea {
    width: 100%;
  }
  .field textarea {
    resize: vertical;
    font: inherit;
  }
  .hint {
    font-size: 0.85rem;
  }
  .warn {
    color: var(--gold);
  }
</style>
