<script module lang="ts">
  import type { OptionDecl, RuleEvent, RuleNames } from "../modApi";
  import type { Kind } from "./names";

  export interface World {
    event: RuleEvent;
    names: RuleNames;
    options: OptionDecl[];
    /// The mod's tables, and what their keys and values are.
    tables: { name: string; key: Kind; value: Kind }[];
    /// The saved numbers the mod's rules name.
    cells: string[];
  }
</script>

<script lang="ts">
  // One value of a rule: a fixed one, or something it reads (of the event,
  // the game, the mod's settings, tables and saved numbers).
  import SearchSelect from "morphe/SearchSelect.svelte";
  import Literal from "./Literal.svelte";
  import Self from "./PickRef.svelte";
  import { first } from "./lists.svelte";
  import { CHOICES, fieldKind, fieldTitle, isHidden, stateKind, stateOf, stateTitle } from "./names";
  import type { Ref } from "./rule";

  let {
    value,
    kind,
    world,
    disabled = false,
    label,
    target = false,
    onpick,
  }: {
    value: Ref;
    /// What a fixed value is here.
    kind: Kind;
    world: World;
    disabled?: boolean;
    label: string;
    /// It is written to: only what a rule can change.
    target?: boolean;
    onpick: (r: Ref) => void;
  } = $props();

  type Source = { title: string; make: () => Ref; is: (r: Ref) => boolean };

  const mons = $derived(world.event.fields.filter((f) => f.kind === "mon"));
  const aMon = $derived<Ref>(mons.length ? { k: "event", name: mons[0].name } : { k: "num", v: 0 });
  const subFor = (of: Kind): Ref => (of === "mon" ? aMon : { k: "num", v: first(of) });
  const named = (k: Ref["k"], name: string) => (r: Ref) => r.k === k && "name" in r && r.name === name;

  const sources = $derived.by((): Source[] => {
    const out: Source[] = [];
    if (kind === "mon") {
      for (const f of mons) out.push({ title: fieldTitle(world.event.name, f.name), make: () => ({ k: "event", name: f.name }), is: named("event", f.name) });
      for (const [v, title] of CHOICES.party) out.push({ title, make: () => ({ k: "num", v }), is: (r) => r.k === "num" && r.v === v });
      return out;
    }
    if (!target) out.push({ title: "Fixed value", make: () => ({ k: "num", v: first(kind) }), is: (r) => r.k === "num" });
    for (const f of world.event.fields) {
      if (f.kind !== "int" || isHidden(world.event, f.name) || (target && !f.writable)) continue;
      out.push({ title: fieldTitle(world.event.name, f.name), make: () => ({ k: "event", name: f.name }), is: named("event", f.name) });
    }
    for (const s of world.names.states) {
      if (target ? !s.writableOk : !s.readable) continue;
      if (s.name.startsWith("battle_") && world.event.name !== "battle.code" && !s.name.startsWith("battle_t") && s.name !== "battle_style") continue;
      const of = stateOf(s);
      out.push({
        title: stateTitle(s.name),
        make: () => (of ? { k: "game", name: s.name, sub: subFor(of) } : { k: "game", name: s.name }),
        is: named("game", s.name),
      });
    }
    if (!target) {
      for (const o of world.options) {
        if (o.entry !== "option" || o.kind === "text" || o.kind === "secret") continue;
        out.push({ title: `Setting: ${o.label || o.key}`, make: () => ({ k: "setting", name: o.key }), is: named("setting", o.key) });
      }
      for (const t of world.tables) {
        out.push({ title: `Table: ${t.name}`, make: () => ({ k: "table", name: t.name, sub: subFor(t.key) }), is: named("table", t.name) });
      }
    }
    for (const c of world.cells) out.push({ title: `Saved number: ${c}`, make: () => ({ k: "state", name: c }), is: named("state", c) });
    if (!world.cells.length) out.push({ title: "Saved number", make: () => ({ k: "state", name: "counter" }), is: named("state", "counter") });
    return out;
  });
  const at = $derived(sources.findIndex((s) => s.is(value)));

  /// What stands in the brackets of the value.
  const subKind = $derived.by((): Kind | null => {
    if (value.k === "table") return world.tables.find((t) => t.name === value.name)?.key ?? "number";
    if (value.k === "state") return value.sub ? "number" : null;
    if (value.k !== "game") return null;
    const s = world.names.states.find((s) => s.name === value.name);
    return s ? stateOf(s) : value.sub ? "number" : null;
  });
  const fixed = $derived(value.k === "num" && kind !== "mon");
  const NAME = /^[A-Za-z_]\w*$/;
</script>

<div class="ref">
  {#if value.k === "num" && fixed}
    <Literal value={value.v} {kind} {disabled} {label} onpick={(v) => onpick({ k: "num", v })} />
  {/if}
  <!-- A fixed value shows itself; where else it can come from is one click away. -->
  <div class="source" class:more={fixed} title={fixed ? "Use another value" : undefined}>
    <SearchSelect
      value={at}
      options={at < 0 ? [[-1, "name" in value ? value.name : String(value.v)], ...sources.map((s, i): [number, string] => [i, s.title])] : sources.map((s) => s.title)}
      {disabled}
      {label}
      onchange={(i) => sources[i] && onpick(sources[i].make())}
    />
  </div>
  {#if value.k === "state"}
    <input
      class="cell"
      value={value.name}
      {disabled}
      aria-label="Name of the saved number"
      onchange={(e) => (NAME.test(e.currentTarget.value) ? onpick({ ...value, name: e.currentTarget.value }) : (e.currentTarget.value = value.name))}
    />
  {/if}
  {#if subKind && value.k !== "num" && "sub" in value && value.sub}
    <span class="of muted">{value.k === "table" ? "for" : "of"}</span>
    <Self value={value.sub} kind={subKind} {world} {disabled} label={`${label}, of`} onpick={(sub) => onpick({ ...value, sub } as Ref)} />
  {/if}
</div>

<style>
  .ref {
    display: inline-flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.35rem;
  }
  .source {
    min-width: 10rem;
  }
  .source.more {
    min-width: 0;
  }
  .source.more :global(.current > span) {
    display: none;
  }
  .source.more :global(.current) {
    padding-inline: 0.5rem;
  }
  .cell {
    width: 9rem;
  }
</style>
