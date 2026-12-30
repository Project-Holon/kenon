<script lang="ts">
  // Writes the project as a playable .nds: the user's own ROM with the
  // changes in it (core/src/romexport.rs). What the ROM does not hold yet
  // is listed before the file is picked.
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { save } from "@tauri-apps/plugin-dialog";
  import {
    checkRom,
    exportRom,
    romOptions,
    setRomOption,
    type RomNote,
    type RomOption,
    type RomReport,
  } from "./backend";
  import { fileName } from "./exporter";
  import { play } from "./sfx";

  let { name, onClose }: { name: string; onClose: () => void } = $props();

  let dialog = $state<HTMLDialogElement | null>(null);
  let report = $state<RomReport | null>(null);
  let options = $state<RomOption[]>([]);
  let written = $state<string | null>(null);
  let busy = $state(false);
  /** Battle places done, and all of them, while they are made. */
  let places = $state<[number, number] | null>(null);
  let error = $state<string | null>(null);

  const left = $derived(report?.notes.filter((n) => n.fate === "left") ?? []);
  const unchecked = $derived(report?.notes.filter((n) => n.fate === "unchecked") ?? []);
  const summary = $derived.by(() => {
    if (!report) return "";
    const count = (n: number, one: string, many: string) => (n ? [`${n} ${n === 1 ? one : many}`] : []);
    const parts = [
      ...count(report.replaced, "changed file", "changed files"),
      ...count(report.added, "new file", "new files"),
      ...count(report.lines, "text line", "text lines"),
      ...count(report.wholeFiles, "whole game file", "whole game files"),
      ...count(report.tables, "table in the game's code", "tables in the game's code"),
    ];
    return parts.length ? `In the ROM: ${parts.join(", ")}.` : "Nothing of this project goes in the ROM.";
  });

  onMount(() => {
    const stop = listen<[number, number]>("rom-progress", (e) => (places = e.payload));
    return () => void stop.then((f) => f());
  });

  onMount(async () => {
    dialog?.showModal();
    try {
      options = await romOptions();
      report = await checkRom();
    } catch (e) {
      error = String(e);
    }
  });

  async function pick(option: RomOption, start: number | null) {
    error = null;
    written = null;
    try {
      options = await setRomOption(option.key, start);
    } catch (e) {
      error = String(e);
    }
  }

  async function write() {
    play("decide");
    const path = await save({
      defaultPath: `${fileName(name)}.nds`,
      filters: [{ name: "Nintendo DS ROM", extensions: ["nds"] }],
    });
    if (!path) return;
    busy = true;
    error = null;
    try {
      report = await exportRom(path);
      written = path;
    } catch (e) {
      error = String(e);
      play("cancel");
    } finally {
      busy = false;
      places = null;
    }
  }
</script>

{#snippet list(notes: RomNote[])}
  <ul>
    {#each notes as n}
      <li>
        <strong>{n.title}</strong>
        <span class="muted">{n.detail}</span>
        {#if n.paths.length}
          <details>
            <summary>{n.paths.length} {n.paths.length === 1 ? "file" : "files"}</summary>
            <p class="paths">{n.paths.join("\n")}</p>
          </details>
        {/if}
      </li>
    {/each}
  </ul>
{/snippet}

<dialog
  bind:this={dialog}
  class="romexport window"
  onclose={onClose}
  oncancel={(e) => busy && e.preventDefault()}
  aria-labelledby="romexport-title"
>
  <header>
    <h2 id="romexport-title">Export as a DS ROM (experimental)</h2>
    <p class="muted">Your ROM with this project's changes, saved as a new file. The original is not changed. Some features can glitch or be missing in battle and on the map.</p>
  </header>
  <div class="body">
    {#if report}
      <p>{summary}</p>
      {#if options.length}
        <h3>Settings on the Options screen</h3>
        <ul>
          {#each options as option (option.key)}
            <li class="option">
              <label>
                <input
                  type="checkbox"
                  checked={option.start !== null}
                  disabled={busy}
                  onchange={(e) => pick(option, e.currentTarget.checked ? 0 : null)}
                />
                <span><strong>{option.name}</strong><span class="muted">{option.note}</span></span>
              </label>
              {#if option.start !== null}
                <label class="start">
                  <span class="muted">Default</span>
                  <select
                    value={option.start}
                    disabled={busy}
                    onchange={(e) => pick(option, Number(e.currentTarget.value))}
                  >
                    {#each option.choices as choice, i}<option value={i}>{choice}</option>{/each}
                  </select>
                </label>
              {/if}
            </li>
          {/each}
        </ul>
      {/if}
      {#if left.length}
        <h3>Not in the exported ROM yet</h3>
        {@render list(left)}
      {/if}
      {#if unchecked.length}
        <h3>In the ROM, not checked</h3>
        {@render list(unchecked)}
      {/if}
      <p class="muted small">Made for DS mode. The DSi hashes and signature stay as they are and do not match a changed ROM. Tested in melonDS with all 12 versions of the game, not on a console.</p>
    {:else if !error}
      <p class="muted">Reading the project...</p>
    {/if}
    {#if written}<p role="status">Saved {written}</p>{/if}
    {#if error}<p class="bad" role="alert">{error}</p>{/if}
  </div>
  <footer>
    <button class="quiet" disabled={busy} onclick={() => (play("cancel"), dialog?.close())}>{written ? "Close" : "Cancel"}</button>
    {#if !written}
      <button class="primary" disabled={busy || !report} aria-busy={busy} onclick={write}>
        {#if busy}<span class="spin" aria-hidden="true"></span>{places && places[0] < places[1] ? `Battle places: ${places[0]} of ${places[1]}` : "Writing..."}{:else}{left.length ? "Export without these" : "Export"}{/if}
      </button>
    {/if}
  </footer>
</dialog>

<style>
  .romexport {
    width: min(40rem, calc(100vw - 2rem));
    max-height: calc(100vh - 4rem);
    padding: 1.25rem 1.4rem;
    display: flex;
    flex-direction: column;
    gap: 0.85rem;
    color: inherit;
  }
  .romexport:not([open]) {
    display: none;
  }
  .romexport::backdrop {
    background: rgba(0, 0, 0, 0.55);
  }
  header h2,
  h3,
  p {
    margin: 0;
  }
  header p {
    margin-top: 0.2rem;
  }
  h3 {
    font-size: 1rem;
  }
  .body {
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
    overflow-y: auto;
    min-height: 0;
    overflow-wrap: anywhere;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }
  li {
    padding: 0.5rem 0.7rem;
    border-radius: var(--radius-s);
    background: var(--panel-2);
    border: 1px solid var(--rim);
  }
  li strong {
    display: block;
  }
  .option,
  .option label {
    display: flex;
    align-items: center;
    gap: 0.7rem;
  }
  .option label:first-child {
    flex: 1;
  }
  .option input {
    flex: none;
  }
  .option select {
    text-transform: capitalize;
  }
  .small,
  li .muted,
  details {
    font-size: 0.85rem;
  }
  .paths {
    white-space: pre-line;
    max-height: 8rem;
    overflow-y: auto;
  }
  footer {
    display: flex;
    justify-content: flex-end;
    gap: 0.5rem;
  }
</style>
