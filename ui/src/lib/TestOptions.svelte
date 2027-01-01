<script lang="ts" module>
  // What "Test in game" starts with (core test_options.rs).
  export interface TestMon {
    species: number;
    form: number;
    level: number;
    shiny: boolean;
    item: number;
    moves: number[];
  }
  export type TestBattle = { kind: "wild"; foe: TestMon } | { kind: "trainer"; id: number };
  export interface Options {
    party: TestMon[];
    battle: TestBattle | null;
    items: [number, number][];
    money: number | null;
    badges: boolean;
    nationalDex: boolean;
    fieldMoves: boolean;
    cGear: boolean;
    flags: number[];
    clock: string | null;
  }
  const KEY = "kenon.testOptions";
  export const none = (): Options => ({ party: [], battle: null, items: [], money: null, badges: false, nationalDex: false, fieldMoves: false, cGear: false, flags: [], clock: null });
  export function kept(): Options {
    try {
      return { ...none(), ...JSON.parse(localStorage.getItem(KEY) ?? "{}") };
    } catch {
      return none();
    }
  }
  export const keep = (o: Options) => localStorage.setItem(KEY, JSON.stringify(o));
  /// How many choices are on.
  export const count = (o: Options) =>
    [o.party.length, o.battle, o.items.length, o.money !== null, o.badges, o.nationalDex, o.fieldMoves, o.cGear, o.flags.length, o.clock].filter(Boolean).length;
</script>

<script lang="ts">
  import { onMount } from "svelte";
  import SearchSelect from "morphe/SearchSelect.svelte";
  import { enumValues, tableEntries } from "./tables";
  import { itemIcon, loadIcons, moveIcon, speciesIcon } from "./icons.svelte";

  let { options = $bindable(), onTest, onClose }: { options: Options; onTest: () => void; onClose: () => void } = $props();

  let dialog = $state<HTMLDialogElement | null>(null);
  let names = $state.raw<Record<string, [number, string][]>>({ species: [], item: [], move: [], trainer: [] });
  onMount(() => {
    dialog?.showModal();
    loadIcons();
    for (const n of ["species", "item", "move"]) enumValues(n).then((v) => (names = { ...names, [n]: v.map((t, i): [number, string] => [i, t]).filter(([i, t]) => i > 0 && t) }));
    tableEntries("trainers").then((t) => (names = { ...names, trainer: t.map((e): [number, string] => [e.index, `${e.index} ${e.name}`]).filter(([i]) => i > 0) }));
  });
  const withNone = (l: [number, string][], none: string): [number, string][] => [[0, none], ...l];
  const mon = (species = 25): TestMon => ({ species, form: 0, level: 50, shiny: false, item: 0, moves: [0, 0, 0, 0] });

  let flags = $state("");
  flags = options.flags.join(", ");
  const readFlags = (t: string) => {
    flags = t;
    options.flags = [...new Set(t.split(/[^0-9]+/).map(Number).filter((n) => n > 0 && n < 2912))];
  };
  const kind = $derived(options.battle?.kind ?? "none");
  function setBattle(k: string) {
    options.battle = k === "wild" ? { kind: "wild", foe: mon(504) } : k === "trainer" ? { kind: "trainer", id: 1 } : null;
  }
  // `datetime-local` has a T between day and time.
  const clock = $derived(options.clock?.replace(" ", "T") ?? "");
</script>

{#snippet member(m: TestMon, held: boolean)}
  <div class="mon">
    <span class="pick"><SearchSelect bind:value={m.species} options={names.species} icon={speciesIcon} label="Pokemon" /></span>
    <label>Form <input type="number" min="0" max="40" bind:value={m.form} /></label>
    <label>Level <input type="number" min="1" max="100" bind:value={m.level} /></label>
    <label class="check"><input type="checkbox" bind:checked={m.shiny} /> Shiny</label>
    {#if held}<span class="pick"><SearchSelect bind:value={m.item} options={withNone(names.item, "No item")} icon={itemIcon} label="Held item" /></span>{/if}
    <div class="moves">
      {#each m.moves as _, i}
        <span><SearchSelect bind:value={m.moves[i]} options={withNone(names.move, `Move ${i + 1} by level`)} icon={moveIcon} label="Move {i + 1}" /></span>
      {/each}
    </div>
  </div>
{/snippet}

<dialog bind:this={dialog} class="window" onclose={onClose} aria-label="Test options">
  <header>
    <h2>Test options</h2>
    <p class="muted">They change this mod's test save. Your own saves do not change.</p>
  </header>
  <div class="body">
    <section>
      <div class="head">
        <h3>Party</h3>
        <button disabled={options.party.length >= 6} onclick={() => options.party.push(mon())}>Add Pokémon</button>
      </div>
      {#each options.party as m, i}
        <div class="row">
          {@render member(m, true)}
          <button class="small" onclick={() => options.party.splice(i, 1)}>Remove</button>
        </div>
      {:else}
        <p class="muted">The test save's party.</p>
      {/each}
    </section>

    <section>
      <div class="head">
        <h3>Start in a battle</h3>
        <select aria-label="Battle" value={kind} onchange={(e) => setBattle(e.currentTarget.value)}>
          <option value="none">No battle</option>
          <option value="wild">Wild Pokémon</option>
          <option value="trainer">Trainer</option>
        </select>
      </div>
      {#if options.battle?.kind === "wild"}
        {@render member(options.battle.foe, false)}
      {:else if options.battle?.kind === "trainer"}
        <span class="wide"><SearchSelect bind:value={options.battle.id} options={names.trainer} label="Trainer" /></span>
      {/if}
    </section>

    <section>
      <div class="head">
        <h3>Bag</h3>
        <button onclick={() => options.items.push([1, 10])}>Add item</button>
      </div>
      {#each options.items as it, i}
        <div class="item">
          <span class="pick"><SearchSelect bind:value={it[0]} options={names.item} icon={itemIcon} label="Item" /></span>
          <input type="number" min="1" max="999" bind:value={it[1]} aria-label="Count" />
          <button class="small" onclick={() => options.items.splice(i, 1)}>Remove</button>
        </div>
      {/each}
      <label>Money <input class="money" type="number" min="0" max="9999999" placeholder="As it is" value={options.money ?? ""} onchange={(e) => (options.money = e.currentTarget.value === "" ? null : Number(e.currentTarget.value))} /></label>
    </section>

    <section>
      <h3>Progress</h3>
      <div class="checks">
        <label class="check"><input type="checkbox" bind:checked={options.badges} /> All badges and Fly destinations</label>
        <label class="check"><input type="checkbox" bind:checked={options.nationalDex} /> National Pokédex</label>
        <label class="check" title="Cut, Strength, Surf and Waterfall work without a Pokémon that knows them."><input type="checkbox" bind:checked={options.fieldMoves} /> Field moves without learning them</label>
        <label class="check"><input type="checkbox" bind:checked={options.cGear} /> C-Gear</label>
      </div>
      <label>Set flags <input class="flags" placeholder="2500, 2501" value={flags} onchange={(e) => readFlags(e.currentTarget.value)} /></label>
    </section>

    <section>
      <h3>Clock</h3>
      <div class="item">
        <input type="datetime-local" value={clock} aria-label="Date and time" onchange={(e) => (options.clock = e.currentTarget.value ? e.currentTarget.value.replace("T", " ") : null)} />
        {#if options.clock}<button class="small" onclick={() => (options.clock = null)}>Use the real time</button>{/if}
      </div>
      <p class="muted">Season and time of day follow it.</p>
    </section>
  </div>
  <footer>
    <button onclick={() => ((options = none()), (flags = ""))}>Clear all</button>
    <span class="gap"></span>
    <button onclick={() => dialog?.close()}>Close</button>
    <button class="primary" onclick={() => (dialog?.close(), onTest())}>Test in game</button>
  </footer>
</dialog>

<style>
  dialog {
    width: min(56rem, 94vw);
    max-height: 90vh;
    padding: 0;
    flex-direction: column;
    color: var(--ink);
  }
  dialog[open] {
    display: flex;
  }
  dialog::backdrop {
    background: rgba(0, 0, 0, 0.55);
  }
  header {
    padding: 0.9rem 1.2rem 0.6rem;
    border-bottom: 1px solid var(--rim);
  }
  h2,
  h3,
  header p {
    margin: 0;
  }
  .body {
    overflow: auto;
    padding: 0.4rem 1.2rem 1rem;
    outline: none;
  }
  section {
    padding: 0.8rem 0;
    border-bottom: 1px solid var(--rim);
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 0.5rem;
  }
  section:last-child {
    border-bottom: none;
  }
  section p {
    margin: 0;
    font-size: 0.88rem;
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    width: 100%;
  }
  .row,
  .item {
    display: flex;
    align-items: flex-start;
    gap: 0.6rem;
  }
  .row {
    width: 100%;
  }
  .mon {
    flex: 1;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem 0.7rem;
  }
  .pick {
    width: 12rem;
  }
  .wide {
    width: 24rem;
  }
  .moves {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 0.4rem;
    width: 100%;
  }
  label {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    font-size: 0.9rem;
  }
  .checks {
    display: grid;
    grid-template-columns: repeat(2, auto);
    gap: 0.35rem 1.6rem;
  }
  input[type="number"] {
    width: 4.2rem;
  }
  .money {
    width: 8rem !important;
  }
  .flags {
    width: 18rem;
  }
  .small {
    padding: 0.2rem 0.6rem;
  }
  footer {
    display: flex;
    gap: 0.6rem;
    padding: 0.7rem 1.2rem;
    border-top: 1px solid var(--rim);
  }
  .gap {
    flex: 1;
  }
</style>
