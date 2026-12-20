<script lang="ts">
  import { codeLink } from "../modApi";
  import { KINDS } from "./language";
  import { words, type OwnCommand, type ScriptDoc } from "./doc.svelte";

  // The script commands that the mod adds: their names and values here, what
  // they do in the mod's code.
  let { doc, onGo }: { doc: ScriptDoc; onGo?: (file: number, part: string) => void } = $props();

  // The kinds a value can have (core/src/scriptcode.rs).
  const KIND_IDS = ["", "yesno", "species", "item", "move", "trainer", "flag", "zone", "character", "direction", "music", "sound", "script"];
  const NAMES: Record<string, string> = { ...KINDS, "": "Number", yesno: "Yes or no", direction: "Direction", music: "Music" };
  const MOST = 8;

  const at = $derived(doc.commanding);
  let list = $state.raw<OwnCommand[]>([]);
  let edited = $state<OwnCommand | null>(null);
  let uses = $state.raw<{ file: number; part: string }[] | null>(null);
  let error = $state("");
  let busy = $state(false);

  const fresh = (): OwnCommand => ({ number: 0, name: "", help: "", values: [], result: false, waits: false });
  $effect(() => {
    const now = at;
    edited = null;
    error = "";
    if (!now) return;
    doc
      .commands()
      .then((l) => {
        if (doc.commanding !== now) return;
        list = l;
        if (now.number === 0) edit(fresh());
        else if (now.number !== null) edit(l.find((c) => c.number === now.number) ?? fresh());
      })
      .catch((e) => (error = String(e)));
  });
  function edit(c: OwnCommand) {
    edited = structuredClone($state.snapshot(c));
    error = "";
    uses = null;
    if (!c.number) return;
    doc
      .commandUses(c.number)
      .then((u) => {
        if (edited?.number === c.number) uses = u;
      })
      .catch((e) => (error = String(e)));
  }

  const WIDTH = 440;
  const place = $derived.by(() => {
    if (!at) return "";
    const left = Math.max(8, Math.min(at.x - 40, window.innerWidth - WIDTH - 8));
    const below = window.innerHeight - at.y - 16;
    const side = `left:${left}px;width:${WIDTH}px;`;
    return below > 340
      ? `${side}top:${at.y + 4}px;max-height:${Math.min(620, below)}px`
      : `${side}bottom:${Math.max(8, Math.min(window.innerHeight - at.y + 24, window.innerHeight - 360))}px;max-height:${window.innerHeight - 24}px`;
  });

  const close = () => (doc.commanding = null);
  const old = $derived(edited?.number ? list.find((c) => c.number === edited?.number) : undefined);
  const changed = $derived(!!edited && (!old || JSON.stringify(old) !== JSON.stringify(edited)));

  // "Give prize" is GivePrize, and "the item" is theItem.
  const join = (text: string) => text.trim().replace(/[^A-Za-z0-9]+(.)?/g, (_, c: string | undefined) => (c ?? "").toUpperCase());
  const commandName = (t: string) => join(t).replace(/^./, (c) => c.toUpperCase());
  const valueName = (t: string) => join(t).replace(/^./, (c) => c.toLowerCase());

  async function save(): Promise<boolean> {
    if (!edited || busy) return false;
    const own: OwnCommand = {
      ...$state.snapshot(edited),
      name: commandName(edited.name),
      values: edited.values.map(([l, m]): [string, string] => [valueName(l), m]),
    };
    if (!own.name) return false;
    const take = own.number ? undefined : at?.take;
    busy = true;
    error = "";
    try {
      const done = await doc.setCommand(own);
      list = await doc.commands();
      edit(list.find((c) => c.number === done.number) ?? own);
      if (take) {
        close();
        take(own.name);
      }
      return true;
    } catch (e) {
      error = String(e);
      return false;
    } finally {
      busy = false;
    }
  }
  async function remove() {
    if (!edited?.number) return;
    try {
      await doc.removeCommand(edited.number);
      list = await doc.commands();
      edited = null;
    } catch (e) {
      error = String(e);
    }
  }
  async function openCode() {
    if (!edited) return;
    if (changed && !(await save())) return;
    codeLink.word = edited?.name ?? null;
    close();
    window.dispatchEvent(new CustomEvent("kenon:open", { detail: { category: "mod-code" } }));
  }
  function go(u: { file: number; part: string }) {
    close();
    if (u.file === doc.opened?.file) {
      const i = doc.partNamed(u.part);
      if (i >= 0) doc.select([i]);
    } else onGo?.(u.file, u.part);
  }
  function key(e: KeyboardEvent) {
    e.stopPropagation();
    if (e.key === "Escape") close();
    if (e.key === "Enter" && (e.target as Element).closest("input")) save();
  }
</script>

<svelte:window
  onpointerdown={(e) => {
    if (at && !(e.target as Element).closest(".command-panel")) close();
  }}
/>

{#if at}
  <div class="command-panel" style={place} role="dialog" tabindex="-1" aria-label="This mod's commands" onkeydown={key}>
    {#if edited}
      <h4>{old ? words(old.name) : "New command"}</h4>
      <label class="field"><span>Name</span><input bind:value={edited.name} placeholder="Give prize" {@attach (el) => el.focus()} /></label>
      <label class="field"><span>What it does</span><input bind:value={edited.help} /></label>
      <div class="field top">
        <span>Values</span>
        <div class="values">
          {#each edited.values as v, i (i)}
            <div class="value">
              <input bind:value={v[0]} placeholder="Name" aria-label="Name of value {i + 1}" />
              <select bind:value={v[1]} aria-label="Kind of value {i + 1}">
                {#each KIND_IDS as k}<option value={k}>{NAMES[k]}</option>{/each}
              </select>
              <button class="x" title="Remove" aria-label="Remove value {i + 1}" onclick={() => edited?.values.splice(i, 1)}>x</button>
            </div>
          {/each}
          {#if edited.values.length + (edited.result ? 1 : 0) < MOST}<button class="link" onclick={() => edited?.values.push(["", ""])}>Add value</button>{/if}
        </div>
      </div>
      <label class="check"><input type="checkbox" bind:checked={edited.result} disabled={!edited.result && edited.values.length >= MOST} />Gives a result</label>
      <label class="check" title="The script waits until the function gives 1. It runs once a frame until then."><input type="checkbox" bind:checked={edited.waits} />Runs over several frames</label>
      {#if error}<p class="bad">{error}</p>{/if}
      {#if old && uses}
        <div class="uses">
          <h5>{uses.length ? "Used by" : "No saved script uses it."}</h5>
          {#each uses as u}
            <button class="use" disabled={u.file !== doc.opened?.file && !onGo} onclick={() => go(u)}>{words(u.part)}<small>{doc.fileName(u.file)}</small></button>
          {/each}
        </div>
      {/if}
      <div class="foot">
        {#if list.length}<button onclick={() => (edited = null)}>All commands</button>{/if}
        {#if old && uses?.length === 0}<button onclick={remove}>Delete</button>{/if}
        <span class="spacer"></span>
        {#if old}<button onclick={openCode}>Open code</button>{/if}
        <button class="primary" disabled={!edited.name.trim() || !changed || busy} onclick={save}>{old ? "Save" : "Add"}</button>
      </div>
    {:else}
      <h4>This mod's commands</h4>
      <div class="uses">
        {#each list as c (c.number)}
          <button class="use" onclick={() => edit(c)}>{words(c.name)}<small>{c.help}</small></button>
        {:else}
          <p class="muted">None yet. Each one runs a C function of the mod's code.</p>
        {/each}
      </div>
      {#if error}<p class="bad">{error}</p>{/if}
      <div class="foot"><span class="spacer"></span><button class="primary" onclick={() => edit(fresh())}>New command</button></div>
    {/if}
  </div>
{/if}

<style>
  .command-panel {
    position: fixed;
    z-index: 60;
    display: flex;
    flex-direction: column;
    gap: 0.55rem;
    padding: 0.8rem 0.9rem;
    overflow-y: auto;
    border: 1px solid var(--rim);
    border-radius: 8px;
    background: var(--panel);
    box-shadow: 0 8px 28px rgb(0 0 0 / 0.35);
  }
  h4,
  h5,
  p {
    margin: 0;
  }
  h5 {
    font-size: 0.8rem;
    color: var(--muted);
  }
  .field {
    display: grid;
    grid-template-columns: 6.5rem minmax(0, 1fr);
    align-items: center;
    gap: 0.5rem;
  }
  .field.top {
    align-items: start;
  }
  .field.top > span {
    padding-top: 0.35rem;
  }
  .field > span {
    color: var(--muted);
    font-size: 0.85rem;
  }
  .values {
    display: flex;
    flex-direction: column;
    align-items: start;
    gap: 0.35rem;
  }
  .value {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 9rem auto;
    gap: 0.35rem;
    width: 100%;
  }
  .value input,
  .value select {
    min-width: 0;
  }
  .x {
    padding: 0 0.5rem;
    border: none;
    box-shadow: none;
    background: none;
    color: var(--muted);
  }
  .check {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }
  .uses {
    display: flex;
    flex-direction: column;
    gap: 0.1rem;
    max-height: 14rem;
    overflow-y: auto;
  }
  .use {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    flex-shrink: 0;
    gap: 0.8rem;
    width: 100%;
    padding: 0.2rem 0.4rem;
    border: none;
    box-shadow: none;
    background: none;
    color: var(--ink);
    font-weight: normal;
    text-align: left;
  }
  .use:hover:enabled {
    background: var(--panel-2);
  }
  .use:disabled {
    opacity: 1;
  }
  .use small {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--muted);
  }
  .foot {
    display: flex;
    gap: 0.4rem;
  }
  .spacer {
    flex: 1;
  }
  .link {
    padding: 0;
    border: none;
    background: none;
    box-shadow: none;
    color: var(--accent);
    text-decoration: underline;
  }
  .muted {
    color: var(--muted);
    font-size: 0.85rem;
  }
  .bad {
    color: var(--bad);
  }
</style>
