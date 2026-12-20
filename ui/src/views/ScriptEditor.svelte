<script lang="ts">
  import { untrack, type Snippet } from "svelte";
  import { debounced } from "morphe/cache.svelte";
  import { openMenu, toast, type MenuItem } from "morphe/menu.svelte";
  import CodeEditor from "../lib/CodeEditor.svelte";
  import { SCRIPT_LANGUAGE, type Marker } from "../lib/monaco";
  import { loadIcons } from "../lib/icons.svelte";
  import { toLine } from "../lib/msgtokens";
  import { play } from "../lib/sfx";
  import AddMenu from "../lib/script/AddMenu.svelte";
  import CommandPanel from "../lib/script/CommandPanel.svelte";
  import NamePanel from "../lib/script/NamePanel.svelte";
  import NodeList from "../lib/script/NodeList.svelte";
  import { Lists, numbersOf, ScriptDoc, words, type Node, type ScriptUse } from "../lib/script/doc.svelte";

  // One script file: its parts, and the open part as blocks and as text
  // side by side. Both show the same script (lib/script/doc.svelte.ts).
  let {
    file,
    script = null,
    start = null,
    title = "",
    mine = null,
    readOnly,
    onBack,
    onSaved,
    onGo,
    names,
    notice,
  }: {
    file: number;
    /// The script to open on, by its number in the file.
    script?: number | null;
    /// Or the part, by its name.
    start?: string | null;
    title?: string;
    /// The event this was opened from: it is not counted as "also".
    mine?: { kind: string; zone: number; index: number } | null;
    readOnly: boolean;
    onBack?: () => void;
    onSaved: () => void;
    /// Opens a part of another file, by its name.
    onGo?: (file: number, part: string) => void;
    /// The names of the other script files.
    names?: Map<number, string>;
    /// What to tell about the script when others run it too.
    notice?: Snippet<[ScriptUse[], string, boolean]>;
  } = $props();

  const lists = new Lists();
  const doc = new ScriptDoc(lists);
  let error = $state("");
  let busy = $state(false);
  let ready = $state(false);

  type Show = "both" | "blocks" | "text";
  const VIEW = "kenon.script.view";
  let show = $state<Show>((localStorage.getItem(VIEW) as Show) ?? "both");
  function setShow(s: Show) {
    show = s;
    localStorage.setItem(VIEW, s);
  }

  $effect(() => {
    doc.readOnly = readOnly;
    if (names) doc.files = names;
  });
  $effect(() => {
    const f = file;
    const n = script;
    let gone = false;
    ready = false;
    error = "";
    untrack(() => {
      loadIcons();
      lists.load().then(() => doc.hints());
      doc
        .open(f)
        .then(() => {
          if (gone) return;
          const at = start ? doc.partNamed(start) : n === null ? -1 : doc.partOfScript(n);
          const first = at >= 0 ? at : doc.parts.findIndex((p) => p.kind === "script");
          doc.part = Math.max(0, first);
          ready = true;
        })
        .catch((e) => (error = String(e)));
    });
    return () => {
      gone = true;
      untrack(() => doc.leave());
    };
  });

  // The text as typed: checked once typing stops for a moment. An edit of
  // the blocks has checked its own text already.
  const typed = debounced(() => doc.text, 250);
  $effect(() => {
    void typed.value;
    untrack(() => {
      if (ready) doc.check().catch((e) => (error = String(e)));
    });
  });
  // The game keeps the whole file in memory while a script runs. 47 KB works
  // in eidos, 62 KB does not. The game's own largest file has 33 KB.
  const MOST_BYTES = 46000;
  const markers = $derived.by((): Marker[] =>
    doc.error ? [{ line: Math.max(1, doc.error.line), start: 1, end: 200, severity: "error", message: doc.error.message }] : doc.missing.map((m) => ({ ...m, start: 1, end: 200, severity: "warning" })),
  );

  let code = $state<CodeEditor | null>(null);
  $effect(() => {
    const c = code;
    doc.view = c && { apply: (t) => c.apply(t), undo: () => c.undo(), redo: () => c.redo(), reveal: (a, b) => c.reveal(a, b) };
  });
  // The text opens on the part that was asked for.
  $effect(() => {
    if (ready && code) untrack(() => setTimeout(() => open(doc.part), 50));
  });

  const part = $derived(doc.parts[doc.part]);
  const numbered = (p: Node) => `Script${numbersOf(p).length > 1 ? "s" : ""} ${p.fields?.[0]?.text}`;
  function label(p: Node): string {
    if (p.kind !== "script") return words(p.head ?? "");
    if (p.head && p.head !== `script_${numbersOf(p)[0]}`) return words(p.head);
    return doc.does(p) ?? numbered(p);
  }
  // The map is named when the file has several.
  const told = (u: ScriptUse) => (doc.opened?.zones.length === 1 || u.kind === "arrival" ? doc.who(u) : `${doc.zoneName(u.zone)}, ${doc.who(u)}`);
  // Who runs it, when its name does not say so.
  function ran(p: Node, all: ScriptUse[]): string {
    const by = [...new Set(all.map(told))];
    if (by.length === 1 && by[0].toLowerCase() === label(p).toLowerCase()) return "";
    return `: ${by.slice(0, 3).join(" and ")}${by.length > 3 ? ` and ${by.length - 3} more` : ""}`;
  }
  const uses = $derived(part ? doc.ranBy(part) : []);
  const others = $derived(uses.filter((u) => !(mine && u.kind === mine.kind && u.zone === mine.zone && u.index === mine.index)));

  // The number of a script that shows under a name, and its first words.
  function about(p: Node): string {
    const shared = doc.opened?.shared[0]?.[0];
    const n = numbersOf(p);
    const number = label(p) === numbered(p) ? "" : shared !== undefined && n.length === 1 ? `${shared + n[0] - 1}` : numbered(p);
    return [number, says(p)].filter(Boolean).join(": ");
  }
  function says(p: Node): string {
    let text = "";
    doc.each((n) => {
      if (text) return;
      for (const f of n.fields ?? []) {
        if (f.meaning === "message" && !f.usual) {
          text ||= toLine(doc.shown(f) ?? "");
        }
      }
    }, p.blocks?.[0]?.nodes ?? []);
    return text;
  }
  const GROUPS: [string, string[]][] = [
    ["Scripts", ["script"]],
    ["Subs", ["sub"]],
    ["Movements", ["moves"]],
    ["Warp lists", ["warps"]],
  ];
  const groups = $derived(
    GROUPS.map(([name, kinds]) => ({
      name,
      parts: doc.parts
        .map((p, i) => ({ p, i }))
        .filter(({ p }) => kinds.includes(p.kind))
        .sort((a, b) => (numbersOf(a.p)[0] ?? 0) - (numbersOf(b.p)[0] ?? 0) || label(a.p).localeCompare(label(b.p), undefined, { numeric: true })),
    })).filter((g) => g.parts.length),
  );
  function open(i: number) {
    doc.part = i;
    doc.selected = null;
    const p = doc.parts[i];
    if (p) doc.view?.reveal(p.lines[0], p.lines[1]);
  }

  function partMenu(e: MouseEvent, i: number) {
    const p = doc.parts[i];
    open(i);
    const items: MenuItem[] = [{ label: "Rename", run: () => (renaming = true) }];
    const runs = doc.ranBy(p).length;
    const last = p.kind === "script" && numbersOf(p).includes(Math.max(...doc.parts.flatMap(numbersOf)));
    if (p.kind !== "script" || last) {
      items.push({ label: "Delete", disabled: runs > 0, hint: runs ? "in use" : undefined, run: () => doc.edit([{ edit: "remove", paths: [[i]] }], null) });
    }
    if (!doc.locked) openMenu(e, items);
  }
  let renaming = $state(false);
  $effect(() => {
    void doc.part;
    renaming = false;
  });
  function rename(text: string) {
    renaming = false;
    text = text.replace(/\W+/g, "_");
    if (text && text !== part.head) doc.edit([{ edit: "head", path: part.path, text }], part.path);
  }
  async function addPart(kind: "script" | "sub" | "moves") {
    const at = doc.parts.length;
    const next = 1 + Math.max(0, ...doc.parts.flatMap(numbersOf));
    const text =
      kind === "script"
        ? `\nscript ${next} {\n    LockCharacters()\n    CleanUp()\n    ReleaseCharacters()\n    end\n}\n`
        : kind === "sub"
          ? `\nsub ${doc.freeName("sub")} {\n    return\n}\n`
          : `\nmoves ${doc.freeName("moves")} {\n    FaceDown 1\n}\n`;
    if (await doc.edit([{ edit: "insert", path: [at], text }], null)) open(doc.parts.length - 1);
  }

  const openCode = () => window.dispatchEvent(new CustomEvent("kenon:open", { detail: { category: "mod-code" } }));
  function commands(e: MouseEvent) {
    const r = (e.currentTarget as Element).getBoundingClientRect();
    doc.commanding = { number: null, x: r.left, y: r.bottom };
  }

  async function save() {
    if (readOnly || busy || !doc.dirty) return;
    if (doc.error) {
      toast(`Line ${doc.error.line}: ${doc.error.message}`);
      return;
    }
    busy = true;
    try {
      await doc.save();
      play("save");
      onSaved();
    } catch (e) {
      error = String(e);
      play("cancel");
    } finally {
      busy = false;
    }
  }

  // Keys of the block view; a field that is typed in keeps its own.
  const typing = (e: Event) => !!(e.target as Element).closest("input, textarea, select");
  function copy(e: ClipboardEvent, cut = false) {
    if (typing(e) || !doc.selected || doc.selected.length < 2) return;
    e.preventDefault();
    e.clipboardData?.setData("text/plain", doc.copied());
    if (cut && !doc.locked) doc.remove();
  }
  function paste(e: ClipboardEvent) {
    if (typing(e) || doc.locked || !part?.blocks) return;
    const text = e.clipboardData?.getData("text/plain").trim();
    if (!text) return;
    e.preventDefault();
    const s = doc.selected;
    // After the selected statement, or at the end of the part.
    const at = s && s.length > 1 ? [...s.slice(0, -1), s[s.length - 1] + 1] : [...part.path, part.blocks[0].nodes.length];
    doc.edit([{ edit: "insert", path: at, text }], at);
  }
  function keys(e: KeyboardEvent) {
    if (typing(e)) return;
    const ctrl = e.ctrlKey || e.metaKey;
    const key = e.key.toLowerCase();
    if (ctrl && key === "z") (e.preventDefault(), e.shiftKey ? doc.view?.redo() : doc.view?.undo());
    else if (ctrl && key === "y") (e.preventDefault(), doc.view?.redo());
    else if (doc.locked) return;
    else if (ctrl && key === "d" && doc.selected && doc.selected.length > 1) {
      e.preventDefault();
      doc.duplicate(doc.selected);
    } else if (e.key === "Delete" && doc.selected && doc.selected.length > 1) doc.remove();
    else if ((e.key === "ArrowDown" || e.key === "ArrowUp") && doc.selected && doc.selected.length > 1) {
      e.preventDefault();
      const s = doc.selected;
      const to = [...s.slice(0, -1), s[s.length - 1] + (e.key === "ArrowDown" ? 1 : -1)];
      if (to[to.length - 1] < 0) return;
      if (e.altKey) doc.edit([{ edit: "move", from: s, to: e.key === "ArrowDown" ? [...s.slice(0, -1), s[s.length - 1] + 2] : to }]);
      else if (doc.find(to)) doc.select(to, { extend: e.shiftKey });
    } else if (e.key === "Escape") doc.select(null);
  }
  const saveKey = (e: KeyboardEvent) => {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "s") {
      e.preventDefault();
      save();
    }
  };

  // The selected block stays in view when the text cursor moves.
  let blocks = $state<HTMLElement | null>(null);
  $effect(() => {
    const at = doc.selected;
    if (!at || !blocks) return;
    const el = blocks.querySelector(`[data-at='${JSON.stringify(at)}']`);
    if (el) el.scrollIntoView({ block: "nearest" });
  });

  const listKind = $derived(part?.kind === "moves" ? "step" : part?.kind === "warps" ? "warp" : "stmt");
</script>

<svelte:window onkeydown={saveKey} />

<div class="scripts">
  <header class="head">
    {#if onBack}<button onclick={onBack}>Back</button>{/if}
    <div class="what">
      <strong>{title || `Script file ${file}`}</strong>
      {#if doc.size > MOST_BYTES}<span class="bad">{doc.size} bytes. Above {MOST_BYTES} the game can run out of memory.</span>
      {:else}<span class="muted">{doc.size} bytes</span>{/if}
    </div>
    <div class="views" role="group" aria-label="View">
      {#each [["blocks", "Blocks"], ["both", "Both"], ["text", "Text"]] as [id, name]}
        <button aria-pressed={show === id} class:primary={show === id} onclick={() => setShow(id as Show)}>{name}</button>
      {/each}
    </div>
    {#if !readOnly}
      <button title="The script commands that this mod adds" onclick={commands}>Commands</button>
      <button disabled={!doc.dirty || busy} onclick={() => doc.discard()}>Discard</button>
      <button class="primary" disabled={!doc.dirty || busy || !!doc.error} onclick={save}>Save</button>
    {/if}
  </header>

  {#if error}<p class="bar bad">{error}</p>{/if}
  {#if doc.opened?.foreign}<p class="bar">Another tool changed this script. Its names and comments are lost.</p>{/if}
  {#if doc.needsBuild}
    <div class="bar">The mod's code changed after its last build. <button onclick={openCode}>Open code</button></div>
  {/if}
  {#if ready && part && others.length && notice}<div class="bar">{@render notice(others, others.slice(0, 2).map(told).join(" and ") + (others.length > 2 ? ` and ${others.length - 2} more` : ""), doc.dirty)}</div>{/if}

  {#if ready}
    <div class="body {show}">
      <nav class="parts" aria-label="Parts of the file">
        {#each groups as g}
          <h4>{g.name}</h4>
          {#each g.parts as { p, i } (i)}
            <button class="part" aria-current={i === doc.part} onclick={() => open(i)} oncontextmenu={(e) => partMenu(e, i)}>
              <span>{label(p)}</span>
              {#if p.kind === "script" && about(p)}<small>{about(p)}</small>{/if}
            </button>
          {/each}
        {/each}
        {#if !doc.locked}
          <div class="new">
            <button onclick={() => addPart("script")}>New script</button>
            <button onclick={() => addPart("sub")}>New sub</button>
            <button onclick={() => addPart("moves")}>New movement</button>
          </div>
        {/if}
      </nav>

      <div class="blocks" bind:this={blocks} tabindex="0"  role="tree" onkeydown={keys} oncopy={copy} oncut={(e) => copy(e, true)} onpaste={paste} aria-label="Blocks">
        {#if part}
          <div class="title">
            {#if renaming}
              <input
                value={part.head}
                aria-label="Name"
                {@attach (el) => el.focus()}
                onkeydown={(e) => {
                  e.stopPropagation();
                  if (e.key === "Enter") rename(e.currentTarget.value.trim());
                  if (e.key === "Escape") renaming = false;
                }}
                onblur={(e) => rename(e.currentTarget.value.trim())}
              />
            {:else}
              <h3>{label(part)}</h3>
              {#if !doc.locked && !["comment", "blank", "unused"].includes(part.kind)}<button class="link" onclick={() => (renaming = true)}>Rename</button>{/if}
            {/if}
          </div>
          {#if uses.length}
            <p class="uses muted">{numbered(part)}{ran(part, uses)}</p>
          {:else if part.kind === "script"}
            <p class="uses muted">{numbered(part)}. No person, sign or map runs it. Another script or the game can.</p>
          {/if}
          {#if doc.error}
            <p class="note bad">Line {doc.error.line}: {doc.error.message}</p>
          {:else if doc.note}
            <p class="note bad">{doc.note}</p>
          {/if}
          <div class="list" class:old={!!doc.error}>
            {#if part.blocks?.length}
              <NodeList {doc} path={part.path} nodes={part.blocks[0].nodes} kind={listKind} />
            {:else if part.kind === "unused"}
              <p class="muted">{part.head} bytes that no script reaches.</p>
            {:else if part.kind === "comment"}
              <p class="muted">{part.head}</p>
            {/if}
          </div>
        {/if}
      </div>

      <section class="text" aria-label="Text">
        <CodeEditor bind:this={code} bind:value={doc.text} language={SCRIPT_LANGUAGE} {markers} {readOnly} onSave={save} onCursor={(l) => doc.atLine(l)} wrap={false} label="Script text" />
      </section>
    </div>
    <AddMenu {doc} />
    <NamePanel {doc} {onGo} />
    <CommandPanel {doc} {onGo} />
  {:else if !error}
    <p class="bar muted">Loading...</p>
  {/if}
</div>

<style>
  .scripts {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
    min-width: 0;
  }
  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.6rem;
    padding: 0.5rem 0.9rem;
    border-bottom: 1px solid var(--rim);
  }
  .what {
    flex: 1 1 11rem;
    min-width: 0;
    display: flex;
    align-items: baseline;
    gap: 0.6rem;
  }
  .what strong {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .what span {
    overflow: hidden;
    flex-shrink: 4;
    white-space: nowrap;
  }
  .what span.bad {
    white-space: normal;
  }
  .views {
    display: flex;
    gap: 0.25rem;
  }
  .bar {
    margin: 0;
    padding: 0.45rem 0.9rem;
    border-bottom: 1px solid var(--rim);
    background: var(--panel-2);
  }
  .bad {
    color: var(--bad);
  }
  .body {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: 12rem minmax(0, 1fr) minmax(0, 1fr);
  }
  .body.blocks {
    grid-template-columns: 12rem minmax(0, 1fr) 0;
  }
  .body.text {
    grid-template-columns: 12rem 0 minmax(0, 1fr);
  }
  .body.blocks > .text,
  .body.text > .blocks {
    visibility: hidden;
    padding: 0;
    overflow: hidden;
  }
  .parts {
    overflow-y: auto;
    padding: 0.4rem;
    border-right: 1px solid var(--rim);
  }
  h4 {
    margin: 0.5rem 0.4rem 0.2rem;
    font-size: 0.72rem;
    text-transform: uppercase;
    letter-spacing: 0.07em;
    color: var(--faint);
  }
  .part {
    display: block;
    width: 100%;
    padding: 0.2rem 0.5rem;
    border: none;
    box-shadow: none;
    background: none;
    color: var(--ink);
    text-align: left;
  }
  .part:hover {
    background: var(--panel-2);
  }
  .part[aria-current="true"] {
    background: var(--accent);
    color: var(--accent-ink);
  }
  .part span,
  .part small {
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .part span {
    white-space: normal;
    overflow-wrap: anywhere;
  }
  .part small {
    opacity: 0.7;
  }
  .new {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
    margin: 0.8rem 0.2rem 0.4rem;
  }
  .new button {
    font-size: 0.82rem;
    padding: 0.2rem 0.5rem;
  }
  .blocks {
    min-width: 0;
  }
  div.blocks:not(.body) {
    overflow-y: auto;
    overflow-x: hidden;
    padding: 0.6rem 0.9rem 4rem;
    outline: none;
  }
  .title {
    display: flex;
    align-items: baseline;
    gap: 0.7rem;
  }
  h3 {
    margin: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .uses {
    margin: 0 0 0.4rem;
    font-size: 0.85rem;
  }
  .note {
    margin: 0 0 0.4rem;
  }
  .list.old {
    opacity: 0.5;
  }
  section.text {
    min-width: 0;
    padding: 0.4rem;
    border-left: 1px solid var(--rim);
  }
  .muted {
    color: var(--muted);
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
