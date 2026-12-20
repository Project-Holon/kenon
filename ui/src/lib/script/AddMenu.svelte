<script lang="ts">
  import { FLOW, OWN_COMMAND, PIECES, pieceText, statement, stepWords, withFlags, words, type Edit, type Help, type Piece, type ScriptDoc } from "./doc.svelte";

  // The list of what can go in a place: whole scenes, ways through the
  // script, the commands by group, and the game's shared scripts.
  let { doc }: { doc: ScriptDoc } = $props();

  interface Row {
    name: string;
    help: string;
    group: string;
    find: string;
    put: () => { text: string; extra: Edit[] };
    /// The name of the flag it needs.
    flag?: string;
    /// Makes a command first.
    fresh?: boolean;
  }
  const at = $derived(doc.adding);
  let query = $state("");
  let active = $state(0);
  let list = $state<HTMLElement | null>(null);

  const row = (name: string, help: string, group: string, find: string, put: Row["put"]): Row => ({ name, help, group, find, put });
  const rows = $derived.by((): Row[] => {
    if (!at) return [];
    if (at.kind === "step") return doc.catalogue.steps.map((s) => row(stepWords(s), "", "Movements", s, () => ({ text: `${s} 1`, extra: [] })));
    if (at.kind === "warp") return [row("Warp", "", "Warps", "", () => ({ text: "0, 0, 0, 0, 0", extra: [] }))];
    const piece = (group: string) => (p: Piece) => ({ ...row(p.name, p.help, group, "", () => ({ text: pieceText(doc, p.text), extra: [] })), flag: p.flag });
    const command = (h: Help) => row(words(h.name), h.help, h.group, h.name, () => statement(doc, h, false));
    const known = doc.catalogue.commands.filter((c) => c.name !== "RunScript" && c.name !== "EndScript" && c.name !== "Halt");
    const isOwn = (c: Help) => c.op >= OWN_COMMAND;
    const groups = [...new Set(known.filter((c) => !isOwn(c)).map((c) => c.group))];
    return [
      ...PIECES.map(piece("Scenes")),
      ...FLOW.map(piece("Script")),
      ...known.filter(isOwn).map(command),
      { ...row("New command", "Runs a C function of the mod's code", "This mod", "", () => ({ text: "", extra: [] })), fresh: true },
      ...groups.flatMap((g) => known.filter((c) => c.group === g).map(command)),
      ...doc.catalogue.shared.map((h) => row(doc.named.scripts.find((s) => s.number === h.op)?.name ?? h.help, h.help, "Shared scripts", String(h.op), () => statement(doc, h, true))),
    ];
  });
  const shown = $derived.by(() => {
    const q = query.trim().toLowerCase();
    if (!q) return rows;
    const named = rows.filter((r) => r.name.toLowerCase().includes(q) || r.find.toLowerCase().includes(q));
    const set = new Set(named);
    return [...named, ...rows.filter((r) => !set.has(r) && r.help.toLowerCase().includes(q))];
  });

  const WIDTH = 340;
  const place = $derived.by(() => {
    if (!at) return "";
    const left = Math.max(8, Math.min(at.x - 40, window.innerWidth - WIDTH - 8));
    const below = window.innerHeight - at.y - 16;
    const side = `left:${left}px;width:${WIDTH}px;`;
    return below > 260
      ? `${side}top:${at.y + 4}px;max-height:${Math.min(460, below)}px`
      : `${side}bottom:${window.innerHeight - at.y + 22}px;max-height:${Math.min(460, at.y - 40)}px`;
  });
  $effect(() => {
    if (!at) return;
    query = "";
    active = 0;
  });

  const close = () => (doc.adding = null);
  async function pick(r: Row | undefined) {
    if (!r || !at) return;
    const path = at.path;
    if (r.fresh) {
      const take = (name: string) => {
        const made = doc.named.commands.find((c) => c.name === name);
        if (made) doc.edit([{ edit: "insert", path, text: statement(doc, made, false).text }], path);
      };
      doc.commanding = { number: 0, x: at.x, y: at.y, take };
      return close();
    }
    close();
    // The messages a statement needs go when it cannot be put there.
    const before = { ...doc.lines };
    const { text, extra } = r.put();
    try {
      const whole = await withFlags(doc, text, r.flag);
      if (!(await doc.edit([{ edit: "insert", path, text: whole }, ...extra], path))) doc.lines = before;
    } catch (e) {
      doc.lines = before;
      doc.note = String(e);
    }
  }
  function key(e: KeyboardEvent) {
    e.stopPropagation();
    if (e.key === "Escape") close();
    else if (e.key === "Enter") pick(shown[active]);
    else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      active = Math.max(0, Math.min(shown.length - 1, active + (e.key === "ArrowDown" ? 1 : -1)));
      queueMicrotask(() => list?.querySelector(".active")?.scrollIntoView({ block: "nearest" }));
    }
  }
</script>

<svelte:window
  onpointerdown={(e) => {
    if (at && !(e.target as Element).closest(".add-menu")) close();
  }}
/>

{#if at}
  <div class="add-menu" style={place} role="dialog" aria-label="Add">
    <input class="search" placeholder="Search" aria-label="Search" bind:value={query} oninput={() => (active = 0)} onkeydown={key} {@attach (el) => el.focus()} />
    <div class="rows" bind:this={list}>
      {#each shown as r, i (i)}
        {#if !query && (i === 0 || shown[i - 1].group !== r.group)}<h4>{r.group}</h4>{/if}
        <button class="row" class:active={i === active} onclick={() => pick(r)} onpointermove={() => (active = i)}>
          <span>{r.name}</span>
          {#if r.help}<small>{r.help}</small>{/if}
        </button>
      {:else}
        <p>Nothing found</p>
      {/each}
    </div>
  </div>
{/if}

<style>
  .add-menu {
    position: fixed;
    z-index: 50;
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    padding: 0.5rem;
    border: 2px solid var(--outline);
    border-radius: var(--radius-s);
    background: var(--panel);
    box-shadow: 0 10px 28px rgb(0 0 0 / 0.45);
  }
  .rows {
    overflow-y: auto;
    min-height: 0;
  }
  h4 {
    margin: 0.5rem 0.4rem 0.2rem;
    font-size: 0.72rem;
    text-transform: uppercase;
    letter-spacing: 0.07em;
    color: var(--faint);
  }
  .row {
    display: block;
    width: 100%;
    padding: 0.25rem 0.5rem;
    text-align: left;
    border: none;
    box-shadow: none;
    background: none;
    color: var(--ink);
  }
  .row.active {
    background: var(--panel-3);
  }
  small {
    display: block;
    color: var(--muted);
    line-height: 1.3;
  }
  p {
    margin: 0.4rem;
    color: var(--muted);
  }
</style>
