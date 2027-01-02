<script lang="ts">
  // A rule to pick: what happens, when, and what to do then. It edits the
  // same text as the text view (rule.ts), one line at a time.
  import { modGetSettings, modListTables, modReadOptions, modReadTable, type OptionDecl, type RuleNames } from "../modApi";
  import { loadApi, type Api } from "../moddocs";
  import MessageText from "./MessageText.svelte";
  import PickRef, { type World } from "./PickRef.svelte";
  import { first } from "./lists.svelte";
  import { CHOICES, eventTitle, fieldKind, fieldTitle, isHidden, isList, stateKind, type Kind } from "./names";
  import * as R from "./rule";
  import { read as readTable } from "./table";

  let { text = $bindable(), names, readOnly = false, onText }: { text: string; names: RuleNames; readOnly?: boolean; onText: () => void } = $props();

  let options = $state.raw<OptionDecl[]>([]);
  let tables = $state.raw<World["tables"]>([]);
  $effect(() => {
    modGetSettings()
      .then(async ([s]) => (options = s.settings ? (await modReadOptions()).options : []))
      .catch(() => (options = []));
    modListTables()
      .then((list) =>
        Promise.all(
          list.map(async (t) => {
            const view = readTable(await modReadTable(t.name).catch(() => ""));
            return { name: t.name, key: view.key, value: view.value };
          }),
        ),
      )
      .then((list) => (tables = list))
      .catch(() => (tables = []));
  });

  const rows = $derived(R.read(text));
  const whens = $derived(rows.filter((r) => r.kind === "when"));
  const does = $derived(rows.filter((r) => r.kind === "do"));
  const event = $derived(names.events.find((e) => e.name === R.eventOf(text)) ?? null);
  const cells = $derived([...new Set([...text.matchAll(/\bstate\.([A-Za-z_]\w*)/g)].map((m) => m[1]))]);
  const world = $derived<World | null>(event && { event, names, options, tables, cells });
  let api = $state.raw<Api | null>(null);
  loadApi()
    .then((a) => (api = a))
    .catch(() => {});
  const refused = $derived(api?.events.find((e) => e.name === event?.name)?.refuse ?? null);

  /// What the number of a value is.
  function kindOf(r: R.Ref): Kind {
    if (r.k === "event") return event ? fieldKind(event.name, r.name) : "number";
    if (r.k === "game") return stateKind(r.name);
    if (r.k === "table") return tables.find((t) => t.name === r.name)?.value ?? "number";
    if (r.k === "setting") return options.find((o) => o.key === r.name)?.kind === "bool" ? "yesno" : "number";
    return "number";
  }
  /// The choices of a setting, by their number.
  const settingOf = (r: R.Ref) => (r.k === "setting" ? options.find((o) => o.key === r.name && o.kind === "choice") : undefined);
  const plain = (k: Kind) => !isList(k) && !(k in CHOICES);

  const CMP: [R.Cmp, string][] = [["==", "is"], ["!=", "is not"], [">", "is more than"], [">=", "is at least"], ["<", "is less than"], ["<=", "is at most"]];
  const MATH: [R.MathOp, string][] = [["+", "plus"], ["-", "minus"], ["*", "times"], ["/", "divided by"], ["%", "remainder by"]];

  const num = (v: number): R.Value => ({ a: { k: "num", v } });
  function firstCond(): R.Cond {
    const f = event!.fields.find((f) => f.kind === "int" && !isHidden(event!, f.name));
    const a: R.Ref = f ? { k: "event", name: f.name } : { k: "game", name: "badges" };
    return { left: { a }, cmp: "==", right: num(first(kindOf(a))) };
  }
  function pickLeft(c: R.Cond, a: R.Ref): R.Cond {
    const kind = kindOf(a);
    // Another kind of value: the old number means nothing for it.
    const same = kind === kindOf(c.left.a) || c.right.a.k !== "num";
    return { left: { ...c.left, a }, cmp: plain(kind) || c.cmp === "!=" ? c.cmp : "==", right: same ? c.right : num(first(kind)) };
  }

  const writable = $derived.by((): R.Ref | null => {
    const f = event?.fields.find((f) => f.writable && f.kind === "int" && !isHidden(event!, f.name));
    return f ? { k: "event", name: f.name } : null;
  });
  const mon = $derived<R.Value>({ a: event?.fields.some((f) => f.kind === "mon") ? { k: "event", name: event.fields.find((f) => f.kind === "mon")!.name } : { k: "num", v: 0 } });
  const VERBS = $derived<[R.Action["do"], string][]>([
    ...(event?.refusable ? ([["refuse", "Stop it from happening"]] as [R.Action["do"], string][]) : []),
    ["set", "Set"],
    ["add", "Add to"],
    ["sub", "Subtract from"],
    ["message", "Show a message"],
    ["give", "Give an item"],
    ["release", "Release a Pokémon"],
    ["box", "Move a Pokémon to a box"],
  ]);
  function actionOf(verb: R.Action["do"], old?: R.Action): R.Action {
    if (verb === "refuse") return { do: "refuse" };
    if (verb === "message") return { do: "message", text: "..." };
    if (verb === "give") return { do: "give", item: num(1), count: num(1) };
    if (verb === "release") return { do: "release", mon };
    if (verb === "box") return { do: "box", mon, box: num(0) };
    if (old && "target" in old) return { ...old, do: verb };
    const target = writable ?? { k: "game", name: "money" };
    return { do: verb, target, value: num(first(kindOf(target))) };
  }
  /// Where eidos can leave the game's own line out.
  const QUIET = new Set(["mon.cure", "item.use", "catch.attempt"]);
  const own = $derived(does.some((r) => r.action?.do === "message"));
  function refusal(line: number, choice: string): string {
    const next = R.setAction(text, line, choice === "game" ? { do: "refuse" } : { do: "refuse", quiet: true });
    const said = R.read(next).find((r) => r.kind === "do" && r.action?.do === "message");
    if (choice === "own") return said ? next : R.addAction(next, { do: "message", text: "..." });
    return said && choice === "none" ? R.removeAction(next, said.line) : next;
  }
  const has = (v: R.Value, op: string | undefined): R.Value => (op ? { a: v.a, op: op as R.MathOp, b: v.b ?? { k: "num", v: 1 } } : { a: v.a });
</script>

{#snippet value(v: R.Value, kind: Kind, label: string, pick: (v: R.Value) => void, source?: R.Ref)}
  {@const choice = source && settingOf(source)}
  {#if choice && v.a.k === "num" && !v.op}
    <select value={String(v.a.v)} disabled={readOnly} aria-label={label} onchange={(e) => pick(num(Number(e.currentTarget.value)))}>
      {#each choice.values as name, i}<option value={String(i)}>{name}</option>{/each}
    </select>
  {:else}
    <PickRef value={v.a} {kind} world={world!} disabled={readOnly} {label} onpick={(a) => pick({ ...v, a })} />
    {#if plain(kind) && kind !== "mon" && !settingOf(v.a) && !choice}
      {#if v.op || !readOnly}
        <select class="math" class:none={!v.op} value={v.op ?? ""} disabled={readOnly} aria-label={`${label}, calculation`} title="Calculate" onchange={(e) => pick(has(v, e.currentTarget.value))}>
          <option value="">±</option>
          {#each MATH as [op, name]}<option value={op}>{name}</option>{/each}
        </select>
      {/if}
      {#if v.op && v.b}
        <PickRef value={v.b} {kind} world={world!} disabled={readOnly} label={`${label}, second value`} onpick={(b) => pick({ ...v, b })} />
      {/if}
    {/if}
  {/if}
{/snippet}

{#snippet asText(code: string, remove: () => void)}
  <code class="code">{code}</code>
  <button class="link" onclick={onText}>Edit as text</button>
  {@render gone(remove)}
{/snippet}

{#snippet gone(remove: () => void)}
  <span class="spacer"></span>
  {#if !readOnly}<button class="quiet x" aria-label="Remove" title="Remove" onclick={remove}>×</button>{/if}
{/snippet}

<div class="easy">
  {#if !event || !world}
    <p class="muted">The rule names no event eidos has. Fix it in the text view.</p>
  {:else}
    <section>
      <h3>When</h3>
      <p class="event">{eventTitle(event.name)}</p>
    </section>

    <section>
      <h3>Only if</h3>
      {#each whens as row (row.line)}
        {#each row.parts as part, i}
          <div class="line">
            {#if part.cond}
              {@const c = part.cond}
              {@const kind = kindOf(c.left.a)}
              {@const put = (n: R.Cond) => (text = R.setCond(text, row.line, i, n))}
              {@render value(c.left, c.left.a.k === "num" ? kindOf(c.right.a) : plain(kind) ? "number" : kind, "What is compared", (left) => put(left.a === c.left.a ? { ...c, left } : { ...pickLeft(c, left.a), left }))}
              <select class="cmp" value={c.cmp} disabled={readOnly} aria-label="Comparison" onchange={(e) => put({ ...c, cmp: e.currentTarget.value as R.Cmp })}>
                {#each CMP.filter(([op]) => plain(kind) || op === "==" || op === "!=" || op === c.cmp) as [op, name]}<option value={op}>{name}</option>{/each}
              </select>
              {@render value(c.right, kind, "Compared with", (right) => put({ ...c, right }), c.left.a)}
              {@render gone(() => (text = R.removeCond(text, row.line, i)))}
            {:else}
              {@render asText(part.text, () => (text = R.removeCond(text, row.line, i)))}
            {/if}
          </div>
        {/each}
      {:else}
        <p class="muted">Every time.</p>
      {/each}
      {#if !readOnly}<button class="add" onclick={() => (text = R.addCond(text, firstCond()))}>Add a condition</button>{/if}
    </section>

    <section>
      <h3>Then</h3>
      {#each does as row, n (row.line)}
        <div class="line">
          {#if row.action}
            {@const a = row.action}
            {@const put = (next: R.Action) => (text = R.setAction(text, row.line, next))}
            <select class="verb" value={a.do} disabled={readOnly} aria-label="Action" onchange={(e) => put(actionOf(e.currentTarget.value as R.Action["do"], a))}>
              {#if !VERBS.some(([v]) => v === a.do)}<option value={a.do}>{a.do}</option>{/if}
              {#each VERBS as [verb, name] (verb)}<option value={verb}>{name}</option>{/each}
            </select>
            {#if a.do === "refuse"}
              {#if QUIET.has(event.name) || a.quiet}
                <select value={!a.quiet ? "game" : own ? "own" : "none"} disabled={readOnly} aria-label="Message" onchange={(e) => (text = refusal(row.line, e.currentTarget.value))}>
                  <option value="game">The game's message</option>
                  <option value="own">My own message</option>
                  <option value="none">No message</option>
                </select>
              {/if}
              {#if refused && !a.quiet}<span class="muted small">{refused}</span>{/if}
            {:else if a.do === "message"}
              <MessageText text={a.text} {world} {readOnly} onput={(t) => put({ do: "message", text: t })} />
            {:else if a.do === "give"}
              {@render value(a.item, "item", "Item", (item) => put({ ...a, item }))}
              <span class="muted">×</span>
              {@render value(a.count, "number", "How many", (count) => put({ ...a, count }))}
            {:else if a.do === "release"}
              {@render value(a.mon, "mon", "Pokémon", (m) => put({ ...a, mon: m }))}
            {:else if a.do === "box"}
              {@render value(a.mon, "mon", "Pokémon", (m) => put({ ...a, mon: m }))}
              <span class="muted">to</span>
              {@render value(a.box, "box", "Box", (box) => put({ ...a, box }))}
            {:else}
              {@const kind = kindOf(a.target)}
              <PickRef
                value={a.target}
                kind="number"
                {world}
                target
                disabled={readOnly}
                label="What is changed"
                onpick={(target) => put({ ...a, target, value: kindOf(target) === kind || a.value.a.k !== "num" ? a.value : num(first(kindOf(target))) })}
              />
              <span class="muted">{a.do === "set" ? "to" : "the value"}</span>
              {@render value(a.value, a.do === "set" ? kind : "number", "Value", (v) => put({ ...a, value: v }))}
            {/if}
            <span class="spacer"></span>
            {#if !readOnly && does.length > 1}
              <button class="quiet x" disabled={n === 0} aria-label="Move up" title="Move up" onclick={() => (text = R.moveAction(text, row.line, -1))}>↑</button>
              <button class="quiet x" disabled={n === does.length - 1} aria-label="Move down" title="Move down" onclick={() => (text = R.moveAction(text, row.line, 1))}>↓</button>
            {/if}
            {#if !readOnly}<button class="quiet x" aria-label="Remove" title="Remove" onclick={() => (text = R.removeAction(text, row.line))}>×</button>{/if}
          {:else}
            {@render asText(row.text, () => (text = R.removeAction(text, row.line)))}
          {/if}
        </div>
      {:else}
        <p class="muted">Nothing yet.</p>
      {/each}
      {#if !readOnly}<button class="add" onclick={() => (text = R.addAction(text, actionOf(event.refusable ? "refuse" : writable ? "set" : "message")))}>Add an action</button>{/if}
    </section>
  {/if}
</div>

<style>
  .easy {
    display: flex;
    flex-direction: column;
    gap: 1rem;
    height: 100%;
    overflow-y: auto;
    padding-right: 0.5rem;
  }
  section {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 0.5rem;
  }
  h3,
  p {
    margin: 0;
  }
  .event {
    font-size: 1.1rem;
    font-weight: 700;
  }
  .line {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.45rem;
    width: 100%;
    padding: 0.5rem 0.6rem;
    border-radius: var(--radius-s);
    background: var(--panel-2);
    border: 2px solid var(--rim);
  }
  .spacer {
    flex: 1;
  }
  .math.none {
    appearance: none;
    background-image: none;
    width: 2.1rem;
    padding-inline: 0;
    text-align: center;
    text-align-last: center;
  }
  .code {
    overflow-wrap: anywhere;
  }
  .x {
    padding: 0.1rem 0.5rem;
  }
  .small {
    font-size: 0.85rem;
    flex: 1 1 12rem;
  }
</style>
