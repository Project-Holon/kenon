<script lang="ts">
  import { words, type NameUse, type ScriptDoc } from "./doc.svelte";

  // The name of a flag or variable, what it means, and every script that
  // uses it. Also the name of a new one.
  let { doc, onGo }: { doc: ScriptDoc; onGo?: (file: number, part: string) => void } = $props();

  const at = $derived(doc.naming);
  const known = $derived(at && at.number !== null ? doc.nameOf(at.meaning, at.number) : undefined);
  const what = $derived(at?.meaning === "flag" ? "flag" : "variable");
  let name = $state("");
  let error = $state("");
  let uses = $state.raw<NameUse[] | null>(null);

  $effect(() => {
    const now = at;
    if (!now) return;
    error = "";
    uses = null;
    name = known?.name ?? "";
    if (now.number === null) return;
    doc
      .usesOf(now.meaning, now.number)
      .then((u) => {
        if (doc.naming === now) uses = u;
      })
      .catch((e) => (error = String(e)));
  });

  const WIDTH = 360;
  const place = $derived.by(() => {
    if (!at) return "";
    const left = Math.max(8, Math.min(at.x - 40, window.innerWidth - WIDTH - 8));
    const below = window.innerHeight - at.y - 16;
    const side = `left:${left}px;width:${WIDTH}px;`;
    return below > 220
      ? `${side}top:${at.y + 4}px;max-height:${Math.min(420, below)}px`
      : `${side}bottom:${window.innerHeight - at.y + 24}px;max-height:${Math.min(420, at.y - 40)}px`;
  });

  const close = () => (doc.naming = null);
  async function save() {
    if (!at) return;
    const { meaning, number, take } = at;
    // Variables are words of the script: "my story" is my_story.
    const given = meaning === "flag" ? name.trim() : name.trim().toLowerCase().replace(/\W+/g, "_");
    if (number === null && !given) return;
    if (given === (known?.name ?? "")) return close();
    try {
      if (number === null) {
        const n = await doc.newName(meaning, given);
        close();
        take?.(meaning === "flag" ? String(n) : given);
      } else {
        await doc.setName(meaning, number, given);
        close();
      }
    } catch (e) {
      error = String(e);
    }
  }
  function key(e: KeyboardEvent) {
    e.stopPropagation();
    if (e.key === "Enter") save();
    if (e.key === "Escape") close();
  }

  const zoneName = (z: number | null) => (z === null ? "Shared scripts" : (doc.lists.zone.find(([v]) => v === z)?.[1] ?? `Map ${z}`));
  // One row per part, whether it reads the name, changes it, or both.
  type Row = NameUse & { reads: boolean };
  const groups = $derived.by(() => {
    const by = new Map<string, Row[]>();
    for (const u of uses ?? []) {
      const rows = by.get(zoneName(u.zone)) ?? [];
      by.set(zoneName(u.zone), rows);
      const same = rows.find((r) => r.file === u.file && r.part === u.part);
      if (same) {
        same.reads ||= !u.writes;
        same.writes ||= u.writes;
      } else rows.push({ ...u, reads: !u.writes });
    }
    return [...by];
  });
  const does = (u: Row) => (u.file === null ? "hidden by it" : [u.reads && "reads", u.writes && "changes"].filter(Boolean).join(" and ") + " it");
  const here = (u: NameUse) => u.file === doc.opened?.file;
  const can = (u: NameUse) => u.file !== null && (here(u) || !!onGo);
  function go(u: NameUse) {
    close();
    if (here(u)) {
      const i = doc.partNamed(u.part);
      if (i >= 0) doc.select([i]);
    } else if (u.file !== null) onGo?.(u.file, u.part);
  }
</script>

<svelte:window
  onpointerdown={(e) => {
    if (at && !(e.target as Element).closest(".name-panel")) close();
  }}
/>

{#if at}
  <div class="name-panel" style={place} role="dialog" aria-label={at.number === null ? `New ${what}` : `Details of the ${what}`}>
    <h4>{at.number === null ? `New ${what}` : `${words(what)} ${at.meaning === "flag" ? at.number : `0x${at.number.toString(16)}`}`}</h4>
    <div class="line">
      <input bind:value={name} placeholder="Name" aria-label="Name" disabled={doc.locked} onkeydown={key} {@attach (el) => el.focus()} />
      {#if !doc.locked}<button class="primary" disabled={at.number === null && !name.trim()} onclick={save}>{at.number === null ? "Add" : "Rename"}</button>{/if}
    </div>
    {#if error}<p class="bad">{error}</p>{/if}
    {#if known?.help}<p>{known.help}</p>{/if}
    {#if at.number !== null}
      <div class="uses">
        {#each groups as [zone, list] (zone)}
          <h5>{zone}</h5>
          {#each list as u}
            <button class="use" disabled={!can(u)} onclick={() => go(u)}>
              <span>{u.file === null ? u.part : words(u.part)}</span>
              <small>{does(u)}</small>
            </button>
          {/each}
        {:else}
          <p class="muted">{uses ? "No saved script uses it." : error ? "" : "Loading..."}</p>
        {/each}
      </div>
    {/if}
  </div>
{/if}

<style>
  .name-panel {
    position: fixed;
    z-index: 60;
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    padding: 0.7rem 0.8rem;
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
    margin-top: 0.4rem;
    font-size: 0.8rem;
    color: var(--muted);
  }
  .line {
    display: flex;
    gap: 0.4rem;
  }
  .line input {
    flex: 1;
    min-width: 0;
  }
  .uses {
    overflow-y: auto;
    min-height: 0;
  }
  .use {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    gap: 0.6rem;
    width: 100%;
    padding: 0.15rem 0.4rem;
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
  .use small,
  .muted {
    color: var(--muted);
  }
  .bad {
    color: var(--bad);
  }
</style>
