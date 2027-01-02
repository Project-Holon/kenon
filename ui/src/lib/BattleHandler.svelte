<script lang="ts">
  // "In battle": which battle code a move, ability or item runs and the
  // numbers in it (core/src/handlers.rs, eidos tables/<kind>_handlers.txt).
  // It can work like several entries at once, in order; the keys each base
  // takes and their built-in values come from eidos's handler_params.json,
  // and only those are offered.
  import { modNewRule, modSaveRule } from "./modApi";
  import { POINTS, ruleFor } from "./battlePoints";
  import { untrack } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import EffectPicture from "./EffectPicture.svelte";
  import { enumValues } from "./tables";
  import { play } from "./sfx";
  import { toast } from "morphe/menu.svelte";
  import { useParts } from "./parts.svelte";

  let {
    table,
    id,
    last,
    version,
    readOnly,
    onSaved,
  }: {
    table: "moves" | "items" | "abilities";
    id: number;
    /// The last built-in id; higher ids are added by the mod.
    last: number;
    version: number;
    readOnly: boolean;
    onSaved: () => void;
  } = $props();

  type Builtin = string | number | null;
  interface Entry {
    keys: Record<string, Builtin>;
    notes: string[];
    work?: number[];
    /// Of those, the ones that are only worth a warning.
    work_warn?: number[];
    /// Takes no condition / may come more than once on a line.
    no_while?: boolean;
    repeat?: boolean;
  }
  interface Params {
    source: string;
    eidos: string | null;
    keys: Record<string, (string | number)[]>;
    entries: Record<string, Entry> | null;
    /// What the installed eidos does not read yet, and its version.
    needs: Record<string, string>;
  }
  interface Part {
    base: number;
    keys: Record<string, string>;
  }
  /// One base being edited: every key it takes, with the value shown.
  interface Edit {
    base: number;
    values: Record<string, string>;
  }

  const added = $derived(id > last);

  let params = $state<Params | null>(null);
  let rows = $state<Record<string, Part[]>>({});
  /// Lines with a mod's own code, as written.
  let ownLines = $state<Record<string, string>>({});
  let names = $state<string[]>([]);
  let error = $state("");
  $effect(() => {
    const t = table;
    invoke<Params>("handler_params", { table: t })
      .then((p) => (params = p))
      .catch((e) => (error = String(e)));
    enumValues(t === "moves" ? "move" : t === "items" ? "item" : "ability").then((n) => (names = n));
  });
  $effect(() => {
    void version;
    const t = table;
    invoke<Record<string, Part[]>>("handler_rows", { table: t })
      .then((r) => (rows = r))
      .catch(() => (rows = {}));
    invoke<Record<string, string>>("handler_own_lines", { table: t })
      .then((r) => (ownLines = r))
      .catch(() => (ownLines = {}));
  });

  // Battle code eidos adds that no game entry has (core handlers.rs
  // NAMED_BASES): listed by name in eidos's reference, numbered by kenon.
  // The mod's own rule or code answers (core handlers.rs CODE).
  const CODE = 0x20000;
  const pointsOf = (p: Edit) => (p.values.points ?? "").split(" ").filter(Boolean);
  function togglePoint(i: number, name: string, on: boolean) {
    const now = pointsOf(parts[i]);
    setValue(i, "points", (on ? [...now, name] : now.filter((n) => n !== name)).join(" "));
  }
  async function makeRule(p: Edit) {
    try {
      if (dirty) await save(true);
      const name = (names[id] ?? "").toLowerCase().replace(/[^a-z0-9]+/g, "_").replace(/^_+|_+$/g, "") || `${table.replace(/s$/, "")}_${id}`;
      const path = await modNewRule(name, "battle.code");
      await modSaveRule(path, ruleFor(name, id, table, pointsOf(p)));
      onSaved();
      toast(`Made ${path}. Say what it does under Rules.`);
    } catch (e) {
      toast(String(e));
    }
  }
  // Pound has no battle code: a move that works like it only does damage.
  const PLAIN = 1;
  let named = $state<[string, number][]>([]);
  invoke<[string, number][]>("named_bases").then((n) => (named = n)).catch(() => {});
  const keyOf = (b: number) => named.find(([, id]) => id === b)?.[0] ?? String(b);
  const entryOf = (b: number) => params?.entries?.[keyOf(b)] ?? null;
  // "misty_terrain" -> "Misty Terrain".
  const BLOCK_NAME: Record<string, string> = { stat_ratio: "Stat multiplier", start_terrain: "Start a terrain" };
  const nameOfKey = (k: string) => BLOCK_NAME[k] ?? k.split("_").map((w) => w[0].toUpperCase() + w.slice(1)).join(" ");
  // Several bases at once needs an eidos that knows which ones clash: its
  // list then names each base's work slots.
  const multi = $derived(!!params?.entries && Object.values(params.entries).some((e) => "work" in e));

  let parts = $state<Edit[]>([]);
  let saving = $state(false);
  const saved = $derived<Part[]>(rows[String(id)] ?? (added ? [] : [{ base: id, keys: {} }]));

  function editOf(p: Part): Edit {
    const values: Record<string, string> = {};
    for (const [k, b] of Object.entries(entryOf(p.base)?.keys ?? {})) values[k] = p.keys[k] ?? (b === null ? "" : String(b));
    if (p.keys.while) values.while = p.keys.while;
    if (p.base === CODE) values.points = p.keys.points ?? "";
    return { base: p.base, values };
  }
  function reset() {
    parts = saved.map(editOf);
  }
  // Reloads the saved setting when the entry, the rows or the list change;
  // untracked, so an edit (which reads and writes parts) does not undo itself.
  $effect(() => {
    void id;
    void saved;
    void params;
    untrack(reset);
  });

  const isSame = (b: Builtin | undefined, v: string) =>
    b !== undefined && (b === null ? v === "" : String(b) === v || (typeof b === "number" && v !== "" && Number(v) === b));
  function changed(e: Edit): Part {
    const builtin = entryOf(e.base)?.keys ?? {};
    return { base: e.base, keys: Object.fromEntries(Object.entries(e.values).filter(([k, v]) => (k === "while" || k === "points" ? v !== "" : !isSame(builtin[k], v)))) };
  }
  const current = $derived(parts.map(changed));
  const dirty = $derived.by(() => {
    if (current.length !== saved.length) return true;
    return current.some((p, i) => {
      const s = saved[i];
      if (p.base !== s.base) return true;
      const keys = new Set([...Object.keys(p.keys), ...Object.keys(s.keys)]);
      return [...keys].some((k) => p.keys[k] === undefined || s.keys[k] === undefined || !(p.keys[k] === s.keys[k] || Number(p.keys[k]) === Number(s.keys[k])));
    });
  });

  function setBase(i: number, b: number | null) {
    if (b === null) parts = parts.filter((_, j) => j !== i);
    else parts = parts.map((p, j) => (j === i ? editOf({ base: b, keys: {} }) : p));
  }
  function setValue(i: number, k: string, v: string) {
    parts = parts.map((p, j) => (j === i ? { ...p, values: { ...p.values, [k]: v } } : p));
  }
  function addPart() {
    const free = bases.find((b) => !blocked(b.i, parts.length));
    if (free) parts = [...parts, editOf({ base: free.i, keys: {} })];
  }

  async function save(quiet = false) {
    saving = true;
    try {
      await invoke("set_handler", { table, id, row: current.length ? current : null });
      rows = await invoke<Record<string, Part[]>>("handler_rows", { table });
      onSaved();
      if (!quiet) {
        play("save");
        toast(`Saved what ${names[id] ?? "it"} does in battle`);
      }
    } catch (e) {
      if (quiet) throw e;
      toast(String(e));
    } finally {
      saving = false;
    }
  }

  // Inside an entry screen, the screen's Save and Discard cover this panel.
  const entryParts = useParts();
  $effect(() => {
    if (!entryParts || readOnly) return;
    return entryParts.register("battle", {
      dirty: () => dirty,
      save: () => save(true),
      discard: () => reset(),
    });
  });

  // Plain words for keys and values (eidos sdk/battle_handlers.h).
  const KEY_LABEL: Record<string, string> = {
    stat: "Stat",
    stages: "Stages",
    status: "Condition",
    weather: "Weather",
    terrain: "Terrain",
    type: "Type",
    chance: "Chance (%)",
    ratio: "Multiplier",
    hp: "HP amount",
    kind: "Moves",
    turns: "Turns",
    damage: "Damage (HP)",
    power: "Power",
    accuracy: "Accuracy (%)",
    priority: "Priority",
    form: "Form",
  };
  const STAT_LABEL: Record<string, string> = {
    atk: "Attack",
    def: "Defense",
    spatk: "Sp. Atk",
    spdef: "Sp. Def",
    speed: "Speed",
    accuracy: "Accuracy",
    evasion: "Evasion",
  };
  const KIND_LABEL: Record<string, string> = {
    contact: "Contact moves",
    punch: "Punching moves",
    sound: "Sound moves",
    bite: "Biting moves",
    pulse: "Pulse moves",
    ball: "Ball and bomb moves",
    powder: "Powder moves",
    physical: "Physical moves",
    special: "Special moves",
    status: "Status moves",
    one_hit: "Moves Parental Bond hits once",
    slicing: "Slicing moves",
    wind: "Wind moves",
    dance: "Dance moves",
    heal: "Healing moves",
  };
  const WEATHER_LABEL: Record<string, string> = { sun: "Harsh sunlight", rain: "Rain", hail: "Hail", sand: "Sandstorm" };
  const WHILE_LABEL: Record<string, string> = {
    electric_terrain: "Electric Terrain",
    grassy_terrain: "Grassy Terrain",
    misty_terrain: "Misty Terrain",
    psychic_terrain: "Psychic Terrain",
    terrain: "Any terrain",
    no_terrain: "No terrain",
    ...WEATHER_LABEL,
    no_weather: "No weather",
    trick_room: "Trick Room",
    gravity: "Gravity",
  };
  /// The mod's own terrains, by name.
  let terrains = $state.raw<string[]>([]);
  invoke<{ name: string }[]>("battle_terrains")
    .then((l) => (terrains = l.map((t) => t.name)))
    .catch(() => {});
  const conditions = $derived([...(params?.keys.while ?? []).map(String), ...terrains]);
  // The newest eidos version the chosen effects need, when the installed one is older.
  const needed = $derived(
    parts
      .flatMap((p) => [keyOf(p.base), ...(p.values.while ? ["while"] : []), ...(parts.some((q) => q !== p && q.base === p.base) ? ["repeat"] : [])])
      .map((k) => params?.needs[k])
      .filter((v) => v !== undefined)
      .sort((a, b) => a.localeCompare(b, undefined, { numeric: true }))
      .pop(),
  );
  const cap = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);
  function keyLabel(e: Entry, k: string) {
    const [name, n] = k.split(".");
    const l = KEY_LABEL[name] ?? cap(name);
    return n ? `${l} (place ${n})` : `${name}.2` in e.keys ? `${l} (place 1)` : l;
  }
  function choices(k: string): [string, string][] {
    const name = k.split(".")[0];
    const allowed = params?.keys[name] ?? [];
    if (name === "stat") return allowed.map((s) => [String(s), STAT_LABEL[String(s)] ?? String(s)]);
    if (name === "weather") return allowed.map((s) => [String(s), WEATHER_LABEL[String(s)] ?? cap(String(s))]);
    if (name === "kind") return allowed.map((s) => [String(s), KIND_LABEL[String(s)] ?? cap(String(s))]);
    if (name === "terrain") return [...allowed.map(String), ...terrains].map((s) => [s, s.split("_").map(cap).join(" ")]);
    if (name !== "hp" && allowed.every((s) => typeof s === "string")) return allowed.map((s) => [String(s), cap(String(s))]);
    if (name === "stages") {
      const out: [string, string][] = [];
      for (let n = Number(allowed[0] ?? -6); n <= Number(allowed[1] ?? 6); n++) if (n) out.push([String(n), n > 0 ? `+${n}` : String(n)]);
      return out;
    }
    if (name === "hp") {
      const out: [string, string][] = [];
      for (let d = 1; d <= 16; d++) out.push([`1/${d}`, d === 1 ? "All of max HP" : `1/${d} of max HP`]);
      return out;
    }
    return [];
  }
  // A [low, high] key other than the ones with their own lists.
  const numeric = (k: string) => {
    const name = k.split(".")[0];
    const a = params?.keys[name] ?? [];
    return !["stages", "hp"].includes(name) && a.length === 2 && a.every((x) => typeof x === "number");
  };
  // Keys with no default (building blocks) may stay unset.
  const optional = (e: Entry, k: string) => e.keys[k] === null;
  const range = (k: string) => (params?.keys[k.split(".")[0]] ?? [0, 100]).map(Number);
  const builtinLabel = (e: Entry, k: string) =>
    e.keys[k] === null ? "Not set" : (choices(k).find(([v]) => v === String(e.keys[k]))?.[1] ?? String(e.keys[k]));

  // The base list: built-in entries by name, those with numbers marked.
  const bases = $derived(
    [
      ...names.map((name, i) => ({ i, name })).filter((e) => e.i > 0 && e.i <= last && e.name),
      // Named ones, once the eidos that ran lists them.
      ...named.filter(([k]) => params?.entries?.[k] !== undefined).map(([k, i]) => ({ i, name: nameOfKey(k) })),
    ].sort((a, b) => a.name.localeCompare(b.name)),
  );
  const adjustable = (i: number) => Object.keys(entryOf(i)?.keys ?? {}).length > 0;
  /// Whether base b cannot go in place `at`: already picked elsewhere, or it
  /// shares a work slot with another pick.
  // Abilities with no battle code of their own (core handlers.rs
  // NO_ABILITY_CODE): a copy would do nothing.
  const NO_CODE = [35, 48, 82, 99, 118, 121];
  const noCode = (b: number) => table === "abilities" && b !== id && NO_CODE.includes(b);
  const shared = (a: number, b: number) => (entryOf(a)?.work ?? []).filter((s) => entryOf(b)?.work?.includes(s));
  const warned = (a: number, b: number) => [...(entryOf(a)?.work_warn ?? []), ...(entryOf(b)?.work_warn ?? [])];
  const risky = $derived(parts.some((p, i) => parts.slice(i + 1).some((q) => shared(p.base, q.base).some((s) => warned(p.base, q.base).includes(s)))));
  function blocked(b: number, at: number) {
    if (b === CODE) return parts.some((p, j) => j !== at && p.base === CODE);
    if (noCode(b)) return true;
    // A base whose own line joins several bases cannot be joined again
    // (eidos refuses it).
    if (b !== id && (rows[String(b)]?.length ?? 0) > 1) return true;
    return parts.some((p, j) => j !== at && ((p.base === b && !entryOf(b)?.repeat) || shared(b, p.base).some((s) => !warned(b, p.base).includes(s))));
  }
  // Number boxes in reading order: what changes, then by how much and how
  // often.
  const KEY_ORDER = ["terrain", "kind", "stat", "stages", "status", "type", "weather", "chance", "ratio", "power", "damage", "accuracy", "priority", "turns", "hp"];
  const keyRank = (k: string) => {
    const [name, n] = k.split(".");
    const r = KEY_ORDER.indexOf(name);
    return (r < 0 ? KEY_ORDER.length : r) * 10 + Number(n ?? 1);
  };
  // The terrain's picture has a field of its own.
  const PICTURE = ["background", "scroll", "scroll.2"];
  const orderedKeys = (e: Entry) => Object.keys(e.keys).filter((k) => !PICTURE.includes(k)).sort((a, b) => keyRank(a) - keyRank(b));
  /// eidos takes up to four bases on one line.
  const MAX_BASES = 4;
  const nameOf = (b: number) => b === CODE ? "My own rule" : (b === id && !added ? `Its own (${names[id] ?? id})` : (names[b] ?? (keyOf(b) !== String(b) ? nameOfKey(keyOf(b)) : String(b))));
</script>

<div class="window block handler">
  <div class="top">
    <h3>In battle</h3>
    {#if !readOnly && params && !entryParts}
      <div class="acts">
        {#if dirty}<button onclick={reset} disabled={saving}>Discard</button>{/if}
        <button class="primary" onclick={() => save()} disabled={!dirty || saving}>{saving ? "Saving..." : "Save"}</button>
      </div>
    {/if}
  </div>
  {#if error}
    <p class="bad">{error}</p>
  {:else if !params}
    <p class="muted">Loading...</p>
  {:else if ownLines[String(id)] !== undefined}
    <p class="muted">Written by hand in {table === "abilities" ? "ability" : table === "moves" ? "move" : "item"}_handlers.txt:</p>
    <code>{ownLines[String(id)]}</code>
  {:else}
    {#if !parts.length}
      <label class="field works">
        <span class="name">Works like</span>
        <select value="" disabled={readOnly} onchange={(e) => e.currentTarget.value !== "" && (parts = [editOf({ base: Number(e.currentTarget.value), keys: {} })])}>
          <option value="">None (no battle effect)</option>
          <option value={String(CODE)}>My own rule</option>
          {#each bases as b}<option value={String(b.i)} disabled={noCode(b.i)}>{b.name}{noCode(b.i) ? " (no battle code)" : adjustable(b.i) ? " (numbers)" : ""}</option>{/each}
        </select>
      </label>
    {/if}
    {#each parts as p, i (i)}
      {@const e = entryOf(p.base)}
      <div class="part" class:more={i > 0}>
        <div class="works-row">
          <label class="field works">
            <span class="name">{i ? "And works like" : "Works like"}</span>
            <select value={String(p.base)} disabled={readOnly} onchange={(ev) => setBase(i, Number(ev.currentTarget.value))}>
              {#if !added && i === 0}<option value={String(id)}>{nameOf(id)}</option>{/if}
              {#if table === "moves" && i === 0 && id !== PLAIN}<option value={String(PLAIN)}>None (no battle effect)</option>{/if}
              <option value={String(CODE)} disabled={blocked(CODE, i)}>My own rule</option>
              {#each bases.filter((b) => (b.i !== id || added) && !(table === "moves" && i === 0 && b.i === PLAIN)) as b}
                <option value={String(b.i)} disabled={blocked(b.i, i)}>{b.name}{noCode(b.i) ? " (no battle code)" : adjustable(b.i) ? " (numbers)" : ""}</option>
              {/each}
            </select>
          </label>
          {#if !readOnly && (parts.length > 1 || added)}
            <button class="quiet" onclick={() => setBase(i, null)} title="Remove this effect">Remove</button>
          {/if}
        </div>
        {#if p.base === CODE}
          <div class="points">
            <span class="name">Runs when</span>
            <div class="checks">
              {#each POINTS as pt (pt.name)}
                <label><input type="checkbox" checked={pointsOf(p).includes(pt.name)} disabled={readOnly} onchange={(ev) => togglePoint(i, pt.name, ev.currentTarget.checked)} /> {pt.label}</label>
              {/each}
            </div>
          </div>
          {#if !readOnly}<button onclick={() => makeRule(p)} disabled={!pointsOf(p).length}>Make the rule</button>{/if}
        {/if}
        {#if conditions.length && (p.base === CODE || (e && !e.no_while))}
          <label class="field works cond">
            <span class="name">Only while</span>
            <select value={p.values.while ?? ""} disabled={readOnly} onchange={(ev) => setValue(i, "while", ev.currentTarget.value)}>
              <option value="">Always active</option>
              {#each conditions as c}<option value={c}>{WHILE_LABEL[c] ?? cap(c.replaceAll("_", " "))}</option>{/each}
            </select>
          </label>
        {/if}
        {#if e && Object.keys(e.keys).length}
          <div class="grid">
            {#each orderedKeys(e) as k}
              <label class="field">
                <span class="name">{keyLabel(e, k)}</span>
                {#if numeric(k)}
                  <input
                    type="number"
                    min={range(k)[0]}
                    max={range(k)[1]}
                    step={k.startsWith("ratio") ? 0.05 : 1}
                    placeholder={optional(e, k) ? "Not set" : undefined}
                    value={p.values[k]}
                    disabled={readOnly}
                    oninput={(ev) => setValue(i, k, ev.currentTarget.value)}
                  />
                {:else}
                  <select value={p.values[k]} disabled={readOnly} onchange={(ev) => setValue(i, k, ev.currentTarget.value)}>
                    {#if optional(e, k)}<option value="">Not set</option>{/if}
                    {#each choices(k) as [v, l]}<option value={v}>{l}</option>{/each}
                  </select>
                {/if}
                <!-- A general effect (Stat multiplier) has no original to compare with. -->
                {#if !named.some(([, n]) => n === p.base) && !isSame(e.keys[k], p.values[k])}
                  <span class="muted small">{names[p.base] ?? nameOf(p.base)}: {builtinLabel(e, k)}</span>
                {/if}
              </label>
            {/each}
          </div>
          {#if "background" in e.keys}
            <EffectPicture
              value={p.values.background ?? ""}
              left={p.values.scroll ?? ""}
              up={p.values["scroll.2"] ?? ""}
              {readOnly}
              onChange={(k, v) => setValue(i, k, v)}
            />
          {/if}
        {:else if p.base !== CODE}
          <p class="muted note">No values to change.</p>
        {/if}
        {#if e?.notes.length && Object.keys(e.keys).length}
          <p class="muted note">Its other values are worked out in battle.</p>
        {/if}
      </div>
    {/each}
    {#if multi && parts.length && parts.length < MAX_BASES && !readOnly}
      <button class="add" onclick={addPart}>Add another effect...</button>
    {/if}
    {#if parts.some((p) => p.base !== id && p.base < 0x10000)}
      <p class="muted note">
        Only the battle effect carries over: other places in the game that check for
        {parts.filter((p) => p.base !== id && p.base < 0x10000).map((p) => nameOf(p.base)).join(" or ")} do not.
      </p>
    {/if}
    {#if parts.length > 1}<p class="muted note">The effects run in this order.</p>{/if}
    {#if table === "abilities" && parts.some((p) => p.base < 0x10000 && p.values.while)}
      <p class="muted note">Trapping and Skill Swap checks ignore the condition.</p>
    {/if}
    {#if risky}<p class="muted note">These effects share a counter and can interfere with each other.</p>{/if}
    {#if needed}<p class="muted note">Requires eidos {needed} or later.</p>{/if}
  {/if}
</div>

<style>
  .points {
    display: grid;
    gap: 0.35rem;
  }
  .checks {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(14rem, 1fr));
    gap: 0.25rem 1rem;
  }
  .block {
    padding: 0.9rem 1rem;
  }
  .top {
    display: flex;
    align-items: center;
    gap: 1rem;
  }
  .top h3 {
    flex: 1;
    margin: 0;
  }
  .acts {
    display: flex;
    gap: 0.5rem;
  }
  .part.more {
    margin-top: 0.9rem;
    padding-top: 0.8rem;
    border-top: 1px solid var(--rim);
  }
  .works-row {
    display: flex;
    align-items: flex-end;
    gap: 0.75rem;
    margin-top: 0.6rem;
  }
  .cond {
    margin-top: 0.6rem;
  }
  .works {
    width: 24rem;
    max-width: 100%;
  }
  .add {
    margin-top: 0.8rem;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(12rem, 1fr));
    gap: 0.6rem 1rem;
    margin-top: 0.7rem;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
  }
  .field .name {
    font-size: 0.85rem;
    color: var(--muted);
  }
  .note {
    font-size: 0.9rem;
    margin: 0.5rem 0 0;
  }
  .small {
    font-size: 0.8rem;
  }
  .bad {
    color: var(--bad);
  }
</style>
