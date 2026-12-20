<script lang="ts">
  import { openMenu, type MenuItem } from "morphe/menu.svelte";
  import NodeList from "./NodeList.svelte";
  import Self from "./NodeRow.svelte";
  import FieldEdit from "./FieldEdit.svelte";
  import MessageEdit from "./MessageEdit.svelte";
  import TestEdit from "./TestEdit.svelte";
  import NamePick from "./NamePick.svelte";
  import { toLine } from "../msgtokens";
  import { OWN_COMMAND, plain, starts, words, type Block, type Node, type ScriptDoc } from "./doc.svelte";

  // One statement, with the blocks inside it. `chained` is the `if` of an
  // "otherwise, if", drawn in line with the first one.
  let { doc, node, kind = "stmt", chained = false }: { doc: ScriptDoc; node: Node; kind?: string; chained?: boolean } = $props();

  const help = $derived(
    node.kind === "command"
      ? doc.catalogue.commands.find((c) => c.op === node.op)
      : node.kind === "run"
        ? doc.catalogue.shared.find((c) => c.op === node.op)
        : undefined,
  );
  const selected = $derived(doc.isSelected(node.path));
  const fields = $derived(node.fields ?? []);
  const result = $derived(fields.findIndex((f) => f.result));
  // A variable given a value reads as "temp0 = 5".
  const SETS: Record<string, string> = {
    SetNumber: "=",
    CopyVariable: "=",
    Value: "=",
    AddValue: "+",
    SubtractValue: "-",
    MultiplyValue: "x",
    DivideValue: "/",
    RemainderValue: "%",
    AndValue: "&",
    OrValue: "|",
  };
  const sets = $derived(help && node.kind === "command" ? SETS[help.name] : undefined);
  const messages = $derived(fields.flatMap((f, i) => (f.meaning === "message" ? [i] : [])));
  let more = $state(false);
  const hidden = $derived(fields.filter((f) => f.usual).length);
  const shownFields = $derived(
    fields.map((f, i) => ({ f, i })).filter(({ f, i }) => i !== result && f.meaning !== "message" && (!f.usual || (more && selected))),
  );
  const title = $derived.by(() => {
    switch (node.kind) {
      case "command":
        if (help?.name === "EndScript" || help?.name === "Halt") return "End";
        return help ? words(help.name) : `Command ${node.op}`;
      case "run":
        return doc.named.scripts.find((s) => s.number === node.op)?.name ?? help?.help ?? "Run a shared script";
      case "if":
        return chained ? "Otherwise, if" : "If";
      case "while":
        return "While";
      case "switch":
        return "Switch";
      case "section":
        return "Section";
      case "leave":
        return "Leave section";
      case "break":
        return "Leave the loop";
      case "continue":
        return "Start the loop again";
      case "goto":
        return "Go on with";
      default:
        return "";
    }
  });
  const group = $derived(
    node.kind === "run" ? "run" : node.kind !== "command" ? "flow" : (help?.group ?? "").split(" ")[0].toLowerCase(),
  );

  let heading = $state(false);
  const select = (e: MouseEvent) => {
    e.stopPropagation();
    doc.select(node.path, { extend: e.shiftKey });
  };
  function head(text: string) {
    heading = false;
    if (text !== (node.head ?? "")) doc.edit([{ edit: "head", path: node.path, text }]);
  }
  function goTo(name: string) {
    const i = doc.partNamed(name);
    if (i >= 0) doc.select([i]);
  }

  function menu(e: MouseEvent) {
    if (!selected) doc.select(node.path);
    const many = doc.selection().length > 1;
    const items: MenuItem[] = [{ label: "Copy", hint: "Ctrl+C", run: () => navigator.clipboard.writeText(doc.copied()) }];
    if (!doc.locked) {
      items.push(
        { label: "Duplicate", hint: "Ctrl+D", disabled: many, run: () => doc.duplicate(node.path) },
        { label: "Delete", hint: "Delete", run: () => doc.remove() },
        "-",
      );
      if (node.kind === "if" && node.blocks?.length === 1) items.push({ label: "Add otherwise", run: () => block("else") });
      if (node.kind === "if" && node.blocks?.length === 2)
        items.push({ label: "Remove otherwise", run: () => doc.edit([{ edit: "removeBlock", path: node.blocks![1].path }]) });
      if (node.kind === "switch") {
        items.push({ label: "Add a case", run: () => block("case") });
        if (!hasDefault) items.push({ label: "Add other values", run: () => block("default") });
      }
      if (node.kind !== "comment" && node.kind !== "blank" && node.note === undefined)
        items.push({ label: "Add a comment", run: () => (noting = true) });
    }
    if (own && !doc.readOnly) items.push("-", { label: "Edit the command", run: () => command(e) });
    openMenu(e, items);
  }
  // A command that the mod adds.
  const own = $derived(node.kind === "command" && (node.op ?? 0) >= OWN_COMMAND);
  const command = (e: MouseEvent) => (doc.commanding = { number: node.op! - OWN_COMMAND, x: e.clientX, y: e.clientY });
  const hasDefault = $derived(node.blocks?.some((b) => b.kind === "default") ?? false);
  const cases = $derived(node.blocks?.filter((b) => b.kind === "case").length ?? 0);
  const block = (k: string) => doc.edit([{ edit: "addBlock", path: node.path, kind: k }]);
  const unblock = (b: Block) => doc.edit([{ edit: "removeBlock", path: b.path }]);

  let noting = $state(false);
  function note(text: string) {
    noting = false;
    if (text.trim() !== (node.note ?? "")) doc.edit([{ edit: "note", path: node.path, text: text.trim() || null }]);
  }

  // Dragging: the place between statements nearest the pointer takes the
  // block.
  function grab(e: PointerEvent) {
    if (doc.locked || e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();
    doc.select(node.path);
    (e.target as Element).closest<HTMLElement>(".blocks")?.focus({ preventScroll: true });
    const from = { x: e.clientX, y: e.clientY };
    const move = (m: PointerEvent) => {
      if (!doc.drag && Math.hypot(m.clientX - from.x, m.clientY - from.y) < 5) return;
      doc.drag = node.path;
      let best: HTMLElement | null = null;
      let near = 40;
      for (const el of document.querySelectorAll<HTMLElement>("[data-drop]")) {
        if (el.dataset.kind !== kind) continue;
        const r = el.getBoundingClientRect();
        if (m.clientX < r.left - 30 || m.clientX > r.right + 30) continue;
        const d = Math.abs((r.top + r.bottom) / 2 - m.clientY);
        // Deeper blocks come later in the page, and win a tie.
        if (d <= near) {
          near = d;
          best = el;
        }
      }
      const to = best ? (JSON.parse(best.dataset.drop!) as number[]) : null;
      doc.drop = to && !starts(to, node.path) ? to : null;
    };
    const stop = (end: PointerEvent) => {
      removeEventListener("pointermove", move);
      removeEventListener("pointerup", stop);
      removeEventListener("pointercancel", stop);
      const to = doc.drop;
      const dragged = doc.drag;
      doc.drag = null;
      doc.drop = null;
      if (end.type === "pointerup" && dragged && to) doc.edit([{ edit: "move", from: dragged, to }]);
    };
    addEventListener("pointermove", move);
    addEventListener("pointerup", stop);
    addEventListener("pointercancel", stop);
  }

  const chain = (b: Block) => b.kind === "else" && b.nodes.length === 1 && b.nodes[0].kind === "if" && b.nodes[0].note === undefined;
  let casing = $state<number | null>(null);
  function setCase(b: Block, text: string) {
    casing = null;
    if (text !== b.head) doc.edit([{ edit: "head", path: b.path, text }]);
  }
  const focus = (el: HTMLInputElement) => {
    el.focus();
    el.select();
  };
  const keys = (done: (text: string) => void, cancel: () => void) => (e: KeyboardEvent) => {
    e.stopPropagation();
    if (e.key === "Enter") done((e.currentTarget as HTMLInputElement).value);
    if (e.key === "Escape") cancel();
  };
  const quiet = (e: Event) => e.stopPropagation();
  const value = (e: Event) => (e.currentTarget as HTMLInputElement).value;
</script>

{#if node.kind === "blank"}
  <div class="blank" class:selected onclick={select} oncontextmenu={menu} role="presentation"></div>
{:else if node.kind === "comment"}
  <div class="comment" class:selected class:dragged={doc.drag && starts(node.path, doc.drag)} data-at={JSON.stringify(node.path)} onclick={select} oncontextmenu={menu} role="presentation">
    {#if !doc.locked}<button class="grip" aria-label="Move" onpointerdown={grab}></button>{/if}
    {#if selected && !doc.locked}
      <input value={node.head ?? ""} aria-label="Comment" onchange={(e) => head(value(e))} onkeydown={quiet} />
    {:else}
      <span>{node.head}</span>
    {/if}
  </div>
{:else}
  <div
    class="node g-{group}"
    class:chained
    class:selected
    class:holds={!!node.blocks}
    class:dragged={doc.drag && starts(node.path, doc.drag)}
    data-at={JSON.stringify(node.path)}
  >
    <div class="top" onclick={select} oncontextmenu={menu} role="presentation">
      {#if !doc.locked && !chained}<button class="grip" aria-label="Move" onpointerdown={grab}></button>{/if}
      <div class="line">
        {#if sets}
          <FieldEdit {doc} {node} index={0} open={selected} bare />
          <span class="sign">{sets}</span>
          <FieldEdit {doc} {node} index={1} open={selected} bare />
          {#if sets === "=" && fields[1]?.shown}<span class="means">{fields[1].shown}</span>{/if}
        {:else if kind === "step" || kind === "warp"}
          {#each fields as _, i (i)}<FieldEdit {doc} {node} index={i} open={selected} bare={kind === "step" && i === 0} />{/each}
        {:else}
          <span class="name" title={help ? `${node.kind === "run" ? `Shared script ${node.op}` : help.name}${help.help ? `\n${help.help}` : ""}` : undefined}>{title}</span>
          {#if node.kind === "if" || node.kind === "while"}
            <TestEdit {doc} {node} open={selected} />
          {:else if node.kind === "switch"}
            {#if selected && !doc.locked}
              <span class="pickers" onclick={quiet} onkeydown={quiet} role="presentation"><NamePick {doc} meaning="variable" text={node.head ?? ""} label="Variable" onpick={head} /></span>
            {:else}<code>{plain(node.head ?? "")}</code>{/if}
          {:else if node.kind === "section" || node.kind === "leave" || node.kind === "goto"}
            {#if heading}
              <input class="short" value={node.head} aria-label="Name" {@attach focus} onclick={quiet} onkeydown={keys(head, () => (heading = false))} onblur={(e) => head(value(e))} />
            {:else}
              <button class="chip" disabled={doc.locked} onclick={() => (heading = true)}>{words(node.head ?? "")}</button>
            {/if}
            {#if node.kind === "goto" && node.head}
              <button class="link" onclick={(e) => (quiet(e), goTo(node.head!))}>Open</button>
            {/if}
          {/if}
          {#each shownFields as { i } (i)}
            {#if !(node.kind === "run" && i === 0 && node.op !== undefined)}
              <FieldEdit {doc} {node} index={i} open={selected} {title} />
            {/if}
          {/each}
          {#if result >= 0}
            <span class="to">gives</span>
            <FieldEdit {doc} {node} index={result} open={selected} bare />
          {/if}
        {/if}
        {#if selected && hidden && !doc.locked}
          <button class="link" onclick={(e) => (quiet(e), (more = !more))}>{more ? "Less" : "More"}</button>
        {/if}
        {#if selected && own && !doc.locked}<button class="link" onclick={(e) => (quiet(e), command(e))}>Edit</button>{/if}
      </div>
      {#if selected && !doc.locked}
        <button class="x" title="Delete" aria-label="Delete" onclick={(e) => (quiet(e), doc.remove([node.path]))}>x</button>
      {/if}
    </div>
    {#each messages as i (i)}
      {#if !(fields[i].usual && !(more && selected))}
        <MessageEdit {doc} {node} index={i} open={selected} titled={messages.length > 1} />
      {/if}
    {/each}
    {#if noting || (node.note !== undefined && selected && !doc.locked)}
      <input
        class="note"
        value={node.note ?? ""}
        placeholder="Comment"
        aria-label="Comment"
        {@attach (el) => {
          if (noting) focus(el);
        }}
        onkeydown={keys(note, () => (noting = false))}
        onblur={(e) => note(value(e))}
      />
    {:else if node.note !== undefined}
      <p class="note">{node.note}</p>
    {/if}
    {#each node.blocks ?? [] as b, n (n)}
      {#if chain(b)}
        <Self {doc} node={b.nodes[0]} chained />
      {:else}
        {#if b.kind === "else"}
          <div class="split">Otherwise</div>
        {:else if b.kind === "default"}
          <div class="split">
            Any other value
            {#if !doc.locked}<button class="link" onclick={() => unblock(b)}>Remove</button>{/if}
          </div>
        {:else if b.kind === "case"}
          <div class="split">
            Is
            {#if casing === n}
              <input class="short" value={b.head} aria-label="Values" {@attach focus} onkeydown={keys((t) => setCase(b, t), () => (casing = null))} onblur={(e) => setCase(b, value(e))} />
            {:else}
              <button class="chip" disabled={doc.locked} onclick={() => (casing = n)}>{b.head}</button>
              {#if b.means}<span class="means">{toLine(b.means)}</span>{/if}
            {/if}
            {#if !doc.locked && cases > 1}<button class="link" onclick={() => unblock(b)}>Remove</button>{/if}
          </div>
        {/if}
        <div class="inside"><NodeList {doc} path={b.path} nodes={b.nodes} /></div>
      {/if}
    {/each}
    {#if selected && !doc.locked && node.kind === "if" && node.blocks?.length === 1}
      <button class="link foot" onclick={() => block("else")}>Add otherwise</button>
    {:else if selected && !doc.locked && node.kind === "switch"}
      <button class="link foot" onclick={() => block("case")}>Add a case</button>
      {#if !hasDefault}<button class="link foot" onclick={() => block("default")}>Add other values</button>{/if}
    {/if}
  </div>
{/if}

<style>
  .node {
    --mark: var(--rim);
    border: 1px solid var(--rim);
    border-left: 4px solid var(--mark);
    border-radius: var(--radius-s);
    background: var(--panel);
    padding: 0.12rem 0.5rem 0.12rem 0.35rem;
  }
  .node.chained {
    border: none;
    border-radius: 0;
    background: none;
    padding: 0.3rem 0 0;
    margin-top: 0.3rem;
    border-top: 1px solid var(--rim);
  }
  .g-flow,
  .g-this,
  .g-run {
    --mark: var(--accent);
  }
  .g-messages,
  .g-message,
  .g-menus {
    --mark: var(--ok);
  }
  .g-flags,
  .g-values,
  .g-items,
  .g-pokémon,
  .g-player {
    --mark: var(--gold);
  }
  .g-battles,
  .g-battle {
    --mark: var(--bad);
  }
  .g-characters,
  .g-camera,
  .g-screen,
  .g-sound,
  .g-field {
    --mark: var(--muted);
  }
  .node.selected,
  .comment.selected {
    outline: 2px solid var(--accent);
    outline-offset: -1px;
  }
  .dragged {
    opacity: 0.45;
  }
  .top {
    display: flex;
    align-items: flex-start;
    gap: 0.4rem;
    min-height: 1.7rem;
  }
  .line {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.2rem 0.5rem;
    min-height: 1.7rem;
  }
  .name {
    font-weight: 600;
  }
  .holds > .top .name {
    color: var(--accent);
  }
  code {
    padding: 0 0.35rem;
    border-radius: 4px;
    background: var(--panel-3);
    font: inherit;
  }
  .sign {
    font-weight: 700;
    color: var(--muted);
  }
  .to,
  .means {
    color: var(--faint);
    font-size: 0.82rem;
  }
  .grip {
    flex: none;
    width: 12px;
    height: 1.7rem;
    padding: 0.3rem 0;
    border: none;
    box-shadow: none;
    background: radial-gradient(circle, var(--faint) 1.1px, transparent 1.4px) 0 0 / 6px 6px;
    background-clip: content-box;
    cursor: grab;
    opacity: 0.5;
    touch-action: none;
  }
  .grip:hover {
    opacity: 1;
  }
  .x {
    flex: none;
    padding: 0 0.45rem;
    font-size: 0.8rem;
  }
  .inside {
    margin: 0.15rem 0 0 0.35rem;
    padding-left: 0.6rem;
    border-left: 2px solid var(--rim);
  }
  .split {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    margin-top: 0.3rem;
    font-weight: 600;
    color: var(--accent);
    font-size: 0.9rem;
  }
  .chip {
    padding: 0.05rem 0.5rem;
    font-size: 0.85rem;
    box-shadow: none;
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
  .foot {
    margin: 0.3rem 0.6rem 0 0;
  }
  .short {
    width: 8rem;
    padding: 0.1rem 0.4rem;
  }
  .note {
    margin: 0.2rem 0 0 1rem;
    color: var(--muted);
    font-size: 0.85rem;
    font-style: italic;
  }
  input.note {
    width: calc(100% - 1rem);
    padding: 0.1rem 0.4rem;
  }
  .comment {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    min-height: 1.6rem;
    padding: 0.1rem 0.5rem 0.1rem 0.4rem;
    border-radius: var(--radius-s);
    color: var(--muted);
    font-style: italic;
  }
  .comment input {
    flex: 1;
    padding: 0.1rem 0.4rem;
  }
  .blank {
    height: 0.6rem;
    border-radius: 4px;
  }
  .blank.selected {
    background: var(--panel-3);
  }
</style>
