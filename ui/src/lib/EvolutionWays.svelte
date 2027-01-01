<script lang="ts">
  // The ways to evolve beyond the game's seven rows (eidos
  // tables/evolutions.txt, core evolutions.rs): each a target, a trigger and
  // any conditions, picked by name. eidos tries them first, from the top.
  import { invoke } from "@tauri-apps/api/core";
  import SearchSelect from "morphe/SearchSelect.svelte";
  import { once } from "morphe/cache.svelte";
  import { enumValues } from "./tables";
  import { itemIcon, moveIcon, speciesIcon } from "./icons.svelte";
  import { useParts } from "./parts.svelte";

  let {
    id,
    forms,
    nameOf,
    version,
    readOnly,
    onSaved,
  }: {
    /// The entry shown: a species or a form slot.
    id: number;
    forms: Record<string, number[]>;
    nameOf: (index: number) => string;
    version: number;
    readOnly: boolean;
    onSaved: () => void;
  } = $props();

  type Word = { key: string; value: string };
  interface Way {
    species: number;
    form: number | null;
    words: Word[];
  }
  interface Line {
    species: number;
    form: number | null;
    when: string;
  }
  const from = $derived.by((): { species: number; form: number | null } => {
    for (const [s, slots] of Object.entries(forms)) {
      const f = slots.indexOf(id);
      if (f >= 0) return { species: Number(s), form: f + 1 };
    }
    return { species: id, form: null };
  });

  const TRIGGERS: [string, string][] = [
    ["level", "Level up"],
    ["item", "Use an item"],
    ["trade", "Trade"],
  ];
  // Each condition: its name and what its value is.
  const CONDITIONS: Record<string, { label: string; kind: "none" | "number" | "item" | "move" | "species" | "type" | "zone" | "nature" | "hours"; start: string; min?: number; max?: number }> = {
    happiness: { label: "Friendship at least", kind: "number", start: "220", min: 1, max: 255 },
    hold: { label: "Holds", kind: "item", start: "1" },
    knows: { label: "Knows the move", kind: "move", start: "1" },
    knows_type: { label: "Knows a move of type", kind: "type", start: "normal" },
    day: { label: "In the day", kind: "none", start: "" },
    night: { label: "At night", kind: "none", start: "" },
    hour: { label: "Between the hours", kind: "hours", start: "17-18" },
    rain: { label: "In rain", kind: "none", start: "" },
    zone: { label: "In the place", kind: "zone", start: "1" },
    party: { label: "With in the party", kind: "species", start: "1" },
    party_type: { label: "With a type in the party", kind: "type", start: "normal" },
    male: { label: "Male", kind: "none", start: "" },
    female: { label: "Female", kind: "none", start: "" },
    nature: { label: "With a nature", kind: "nature", start: "0" },
    chance: { label: "Chance (%)", kind: "number", start: "50", min: 1, max: 100 },
  };
  const NATURES = ["Hardy", "Lonely", "Brave", "Adamant", "Naughty", "Bold", "Docile", "Relaxed", "Impish", "Lax", "Timid", "Hasty", "Serious", "Jolly", "Naive", "Modest", "Mild", "Quiet", "Bashful", "Rash", "Calm", "Gentle", "Sassy", "Careful", "Quirky"];
  const TYPES = ["normal", "fighting", "flying", "poison", "ground", "rock", "bug", "ghost", "steel", "fire", "water", "grass", "electric", "psychic", "ice", "dragon", "dark"];

  let names = $state.raw<Record<string, string[]>>({});
  for (const n of ["item", "move", "species"]) enumValues(n).then((v) => (names = { ...names, [n]: v }));
  let zones = $state.raw<[number, string][]>([]);
  once("zone-names", () => invoke<{ id: number; name: string }[]>("zones"))
    .then((z) => (zones = z.map((x) => [x.id, x.name])))
    .catch(() => {});
  const listed = (n: string): [number, string][] => (names[n] ?? []).map((t, i): [number, string] => [i, t]).filter(([i, t]) => i > 0 && t);

  let types = $state.raw(TYPES);
  let saved = $state("[]");
  let ways = $state<Way[]>([]);
  let error = $state("");
  const read = (l: Line): Way => ({
    species: l.species,
    form: l.form,
    words: l.when.split(/\s+/).filter(Boolean).map((w) => {
      const i = w.indexOf("=");
      return i < 0 ? { key: w, value: "" } : { key: w.slice(0, i), value: w.slice(i + 1) };
    }),
  });
  const write = (w: Way): Line => ({ species: w.species, form: w.form, when: w.words.map((x) => (x.value === "" ? x.key : `${x.key}=${x.value}`)).join(" ") });
  async function load() {
    const at = from;
    const got = await invoke<{ lines: Line[]; types: string[] }>("evolution_ways", at);
    if (at.species !== from.species || at.form !== from.form) return;
    types = [...TYPES, ...got.types];
    ways = got.lines.map(read);
    saved = JSON.stringify(ways.map(write));
  }
  $effect(() => {
    void version;
    void from;
    load().catch((e) => (error = String(e)));
  });
  const dirty = $derived(JSON.stringify(ways.map(write)) !== saved);
  const parts = useParts();
  $effect(() => {
    if (!parts || readOnly) return;
    return parts.register("ways", {
      dirty: () => dirty,
      save: async () => {
        await invoke("set_evolution_ways", { ...from, lines: ways.map(write) });
        await load();
        onSaved();
      },
      discard: () => (ways = (JSON.parse(saved) as Line[]).map(read)),
    });
  });

  function trigger(w: Way, key: string) {
    w.words[0] = { key, value: key === "item" ? "80" : "" };
  }
  function condition(w: Way, key: string) {
    if (key) w.words.push({ key, value: CONDITIONS[key].start });
  }
  function move(i: number, by: number) {
    const [w] = ways.splice(i, 1);
    ways.splice(i + by, 0, w);
  }
  const hours = (v: string, k: 0 | 1) => Number(v.split("-")[k]) || 0;
  /// The forms of a target: none, or form 1 on.
  const formsOf = (s: number) => forms[String(s)] ?? [];
</script>

<div class="window block">
  <div class="top">
    <h3>More ways to evolve</h3>
    {#if !readOnly}<button onclick={() => ways.push({ species: 1, form: null, words: [{ key: "level", value: "" }] })}>Add</button>{/if}
  </div>
  {#if error}<p class="bad">{error}</p>{/if}
  {#if ways.length}<p class="muted note">Checked before the list above, from the top. Needs eidos 0.3.2.</p>{/if}
  {#each ways as w, i}
    <div class="way">
      <div class="line">
        <span class="pick"><SearchSelect bind:value={w.species} options={listed("species")} icon={speciesIcon} disabled={readOnly} label="Evolves into" onchange={() => (w.form = null)} /></span>
        {#if formsOf(w.species).length}
          <select aria-label="Form" value={String(w.form ?? "")} disabled={readOnly} onchange={(e) => (w.form = e.currentTarget.value ? Number(e.currentTarget.value) : null)}>
            <option value="">Form 0</option>
            {#each formsOf(w.species) as slot, k}<option value={String(k + 1)}>{nameOf(slot)}</option>{/each}
          </select>
        {/if}
        <select aria-label="Way" value={w.words[0].key} disabled={readOnly} onchange={(e) => trigger(w, e.currentTarget.value)}>
          {#each TRIGGERS as [k, t]}<option value={k}>{t}</option>{/each}
        </select>
        {#if w.words[0].key === "level"}
          <label class="num">at least <input type="number" min="1" max="100" placeholder="any" value={w.words[0].value} disabled={readOnly} onchange={(e) => (w.words[0].value = e.currentTarget.value)} /></label>
        {:else if w.words[0].key === "item"}
          <span class="pick"><SearchSelect value={Number(w.words[0].value)} options={listed("item")} icon={itemIcon} disabled={readOnly} label="Item" onchange={(v) => (w.words[0].value = String(v))} /></span>
        {:else}
          <span class="pick"><SearchSelect value={Number(w.words[0].value) || 0} options={[[0, "For any Pokemon"], ...listed("species")]} icon={speciesIcon} disabled={readOnly} label="Traded for" onchange={(v) => (w.words[0].value = v ? String(v) : "")} /></span>
        {/if}
        <span class="gap"></span>
        {#if !readOnly}
          <button class="small" disabled={i === 0} onclick={() => move(i, -1)}>Up</button>
          <button class="small" disabled={i === ways.length - 1} onclick={() => move(i, 1)}>Down</button>
          <button class="small" onclick={() => ways.splice(i, 1)}>Remove</button>
        {/if}
      </div>
      <div class="line">
        {#each w.words.slice(1) as c, k (k + c.key)}
          {@const at = k + 1}
          {@const C = CONDITIONS[c.key]}
          {@const put = (v: string) => (w.words[at].value = v)}
          <span class="cond">
            <span>{C?.label ?? c.key}</span>
            {#if C?.kind === "number"}
              <input type="number" min={C.min} max={C.max} value={c.value} disabled={readOnly} aria-label={C.label} onchange={(e) => put(e.currentTarget.value)} />
            {:else if C?.kind === "item" || C?.kind === "move" || C?.kind === "species"}
              <span class="pick"><SearchSelect value={Number(c.value)} options={listed(C.kind)} icon={C.kind === "item" ? itemIcon : C.kind === "move" ? moveIcon : speciesIcon} disabled={readOnly} label={C.label} onchange={(v) => put(String(v))} /></span>
            {:else if C?.kind === "zone"}
              <span class="pick"><SearchSelect value={Number(c.value)} options={zones} disabled={readOnly} label={C.label} onchange={(v) => put(String(v))} /></span>
            {:else if C?.kind === "type"}
              <select value={c.value} disabled={readOnly} aria-label={C.label} onchange={(e) => put(e.currentTarget.value)}>
                {#each types as t}<option value={t}>{t[0].toUpperCase() + t.slice(1)}</option>{/each}
              </select>
            {:else if C?.kind === "nature"}
              <select value={c.value} disabled={readOnly} aria-label={C.label} onchange={(e) => put(e.currentTarget.value)}>
                {#each NATURES as n, v}<option value={String(v)}>{n}</option>{/each}
              </select>
            {:else if C?.kind === "hours"}
              <input type="number" min="0" max="23" value={hours(c.value, 0)} disabled={readOnly} aria-label="From" onchange={(e) => put(`${e.currentTarget.value}-${hours(c.value, 1)}`)} />
              <input type="number" min="0" max="24" value={hours(c.value, 1)} disabled={readOnly} aria-label="To" onchange={(e) => put(`${hours(c.value, 0)}-${e.currentTarget.value}`)} />
            {:else if !C}
              <code>{c.value}</code>
            {/if}
            {#if !readOnly}<button class="small" aria-label="Remove condition" onclick={() => w.words.splice(at, 1)}>×</button>{/if}
          </span>
        {/each}
        {#if !readOnly}
          <select
            aria-label="Add a condition"
            value=""
            onchange={(e) => {
              condition(w, e.currentTarget.value);
              e.currentTarget.value = "";
            }}
          >
            <option value="">Add condition</option>
            {#each Object.entries(CONDITIONS).filter(([k]) => !w.words.some((x) => x.key === k)) as [k, c]}<option value={k}>{c.label}</option>{/each}
          </select>
        {/if}
      </div>
    </div>
  {/each}
</div>

<style>
  .block {
    padding: 0.9rem 1rem;
    margin-top: 0.8rem;
  }
  .top {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  h3 {
    margin: 0;
  }
  .note {
    margin: 0.3rem 0 0;
    font-size: 0.88rem;
  }
  .way {
    margin-top: 0.7rem;
    padding-top: 0.7rem;
    border-top: 1px solid var(--rim);
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }
  .line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
  }
  .pick {
    width: 12rem;
  }
  .gap {
    flex: 1;
  }
  .num,
  .cond {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    font-size: 0.88rem;
  }
  .cond {
    padding: 0.2rem 0.3rem 0.2rem 0.6rem;
    border: 1px solid var(--rim);
    border-radius: var(--radius-s);
  }
  input[type="number"] {
    width: 4.2rem;
  }
  .small {
    padding: 0.15rem 0.55rem;
    font-size: 0.82rem;
  }
  .bad {
    color: var(--bad);
  }
</style>
