<script lang="ts">
  // What a Pokemon that follows leaves on the ground: the calculated marks,
  // the mod's settings over them (core footprints.rs), and a walk to see it.
  import { invoke } from "@tauri-apps/api/core";
  import { open } from "@tauri-apps/plugin-dialog";
  import SearchSelect from "morphe/SearchSelect.svelte";
  import { toast } from "morphe/menu.svelte";
  import * as F from "./footprints";
  import FootprintWalk from "./FootprintWalk.svelte";
  import { speciesIcon } from "./icons.svelte";
  import { play } from "./sfx";

  const SHOWN = [["sand", "Sand"], ["snow", "Snow"], ["mud", "Mud"]] as const;
  type Air = "auto" | "walks" | "flies";
  let {
    species,
    form,
    forms,
    spriteKey,
    air,
    names,
    picture,
    frames,
    size,
    version,
    readOnly,
    onSaved,
  }: {
    species: number;
    form: number;
    /// It has more than one form.
    forms: boolean;
    spriteKey: { species: number; form: number; sex: string; shiny: boolean };
    air: Air;
    names: string[];
    /// The address of one frame of its walking sprite.
    picture: (frame: number) => string;
    frames: number;
    size: number;
    version: number;
    readOnly: boolean;
    onSaved: () => void;
  } = $props();

  interface Data {
    on: boolean;
    body: F.Body;
    all: string[];
    species: string[];
    form: string[];
  }
  let data = $state.raw<Data | null>(null);
  let onlyForm = $state(false);
  let draft = $state("");
  let saved = $state("");
  let dots = $state.raw<number[] | null>(null);
  let ground = $state<(typeof SHOWN)[number][0]>("sand");
  let running = $state(false);
  let foot = $state<[number, number] | null>(null);

  $effect(() => {
    void version;
    const key = { ...spriteKey };
    invoke<Data>("footprints", { key, air })
      .then((d) => {
        data = d;
        onlyForm = form > 0 && d.form.length > 0;
      })
      .catch((e) => toast(String(e), true));
  });
  $effect(() => {
    if (!data) return;
    saved = draft = (onlyForm ? data.form : data.species).join(" ");
    foot = null;
  });

  /// What it is without the settings shown here.
  const base = $derived.by(() => {
    if (!data) return null;
    let m = F.calculated(data.body);
    for (const line of [...data.all, ...(onlyForm ? data.species : [])]) m = F.apply(m, data.body, line) ?? m;
    return m;
  });
  const line = $derived(F.readLine(draft));
  const styled = $derived(base && data && line.style ? F.apply(base, data.body, line.style) : base);
  const marks = $derived(base && data ? (draft.trim() ? F.apply(base, data.body, draft) : base) : null);
  const dirty = $derived(draft !== saved);

  $effect(() => {
    const print = marks?.print;
    if (!print || print === "oval") return void (dots = null);
    invoke<number[] | null>("footprint_dots", { print })
      .then((d) => marks?.print === print && (dots = d))
      .catch(() => (dots = null));
  });

  const STYLES: [string, string][] = [["none", "None"], ["two_feet", "Two feet"], ["four_feet", "Four feet"], ["many_feet", "Six feet"], ["slither", "Slithers"], ["drag", "Drags its body"], ["roll", "Rolls"], ["hop", "Hops"], ["walks", "As its body walks"]];
  const styleName = (m: F.Marks) =>
    m.style === "steps" ? (m.feet === 2 ? "Two feet" : m.feet === 4 ? "Four feet" : `${m.feet} feet`) : STYLES.find(([id]) => id === m.style)![1];

  type Field = [key: F.NumberKey, label: string, step: number];
  const fields = $derived.by((): Field[] => {
    const s = marks?.style;
    if (!s || s === "none") return [];
    const trail = s === "slither" || s === "drag" || s === "roll";
    const all: Field[] = [["size", trail ? "Width" : "Size", 0.5]];
    if (s === "steps") {
      if (!marks!.ownPattern) all.push(["feet", "Feet", 1], ["width", "Left to right", 0.5], ["length", "Back to front", 0.5], ["turn", "Toes outwards (°)", 5]);
      all.push(["cadence", "Frames between steps", 1]);
    }
    if (s === "steps" || s === "hop") all.push(["stride", "Distance between steps", 1]);
    if (trail) all.push(["corner", "Round corners (0 to 8)", 1]);
    if (s === "slither") all.push(["wave", "Wave", 0.25], ["wavelength", "Length of a wave", 1]);
    all.push(["side", "Move to its right", 0.5], ["ahead", "Move forwards", 0.5], ["strength", "Strength (1 to 31)", 1], ["stay", "Frames it stays", 1], ["fade", "Frames it fades", 1]);
    return all;
  });
  // Which feet come down together, by their numbers.
  const ORDERS: [string, string, number][] = [["pairs", "Two at a time, across", 4], ["1/2/3/4", "One after the other", 4], ["3/1/4/2", "One after the other, as a cat", 4], ["1+2/3+4", "Front, then back", 4], ["1+3/2+4", "Left, then right", 4], ["1+2+3+4", "All at once", 4], ["3/4/-/1/2/-", "With a pause", 4], ["pairs", "One after the other", 2], ["1+2", "Both at once", 2]];
  const orders = $derived(ORDERS.filter(([, , feet]) => (marks!.feet > 2 ? feet === 4 : feet === 2)));
  const orderText = $derived(marks!.order.length ? marks!.order.map((t) => t.join("+") || "-").join("/") : "pairs");
  const ownOrder = $derived(!orders.some(([id]) => id === orderText));
  function order(value: string, input?: HTMLInputElement) {
    if (F.readOrder(value)) return set("order", value === "pairs" && !base!.order.length ? "" : value);
    play("cancel");
    toast("Use the feet's numbers, + between feet that land together and / between steps, like 1/2/3/4.", true);
    if (input) input.value = orderText;
  }
  const shortNumber = (n: number) => String(Math.round(n * 100) / 100);

  const put = (next: { style: string; set: Record<string, string> }) => (draft = F.printLine(next));
  const set = (key: string, value: string) => put({ style: line.style, set: { ...line.set, [key]: value } });
  function style(id: string) {
    // The sizes belong to the style before.
    const { ground: g, strength, stay, fade } = line.set;
    put({ style: id, set: { ground: g ?? "", strength: strength ?? "", stay: stay ?? "", fade: fade ?? "" } });
    foot = null;
    play("select");
  }
  function number(key: F.NumberKey, input: HTMLInputElement) {
    const [lo, hi, whole] = F.LIMITS[key];
    if (input.value === "") return set(key, "");
    const n = Math.min(hi, Math.max(lo, Number(input.value)));
    set(key, String(whole ? Math.round(n) : n));
    input.value = line.set[key] ?? "";
  }
  function grounds(id: string) {
    const now = marks!.ground;
    const next = now.includes(id) ? now.filter((g) => g !== id) : F.GROUNDS.filter((g) => g === id || now.includes(g));
    if (next.length) set("ground", next.length === F.GROUNDS.length && base!.ground.length === next.length ? "" : next.length === F.GROUNDS.length ? "all" : next.join(","));
  }

  // The pattern: each landing's feet on a small field, toes up.
  const setPattern = (p: F.Foot[][]) => put({ style: line.style, set: { ...line.set, order: "", pattern: F.printPattern(p) } });
  const change = (l: number, feet: F.Foot[]) => setPattern(marks!.landings.map((x, i) => (i === l ? feet : x)));
  function place(e: MouseEvent, l: number) {
    if (readOnly || marks!.landings[l].length >= 12) return;
    const box = (e.currentTarget as SVGElement).getBoundingClientRect();
    const at = (v: number, size: number) => Math.round((v / size) * 32 - 16);
    change(l, [...marks!.landings[l], { side: at(e.clientX - box.left, box.width), ahead: -at(e.clientY - box.top, box.height), turn: 0 }]);
    foot = [l, marks!.landings[l].length - 1];
  }
  const picked = $derived(foot && marks?.ownPattern ? marks.landings[foot[0]]?.[foot[1]] : undefined);
  const edit = (part: Partial<F.Foot>) => change(foot![0], marks!.landings[foot![0]].map((f, i) => (i === foot![1] ? { ...f, ...part } : f)));
  function dropFoot() {
    const [l, i] = foot!;
    foot = null;
    change(l, marks!.landings[l].filter((_, n) => n !== i));
  }

  const printKind = $derived(!marks ? "own" : marks.print === "oval" ? "oval" : marks.print.endsWith(".png") ? "png" : "species");
  async function choosePicture() {
    const path = await open({ title: "Choose a 16x16 PNG, toes up", filters: [{ name: "PNG picture", extensions: ["png"] }] });
    if (typeof path !== "string") return;
    try {
      set("print", await invoke<string>("add_footprint_picture", { species, path }));
    } catch (e) {
      play("cancel");
      toast(String(e), true);
    }
  }
  const pickable = $derived(names.map((n, i): [number, string] => [i, n]).filter(([i, n]) => i && n));

  async function save() {
    try {
      await invoke("set_footprints", { species, form: onlyForm ? form : null, settings: draft });
      saved = draft;
      play("save");
      onSaved();
    } catch (e) {
      play("cancel");
      toast(String(e), true);
    }
  }
</script>

{#if data && marks && base && styled}
  <section class="window marks">
    <header>
      <h3>Footprints</h3>
      <span class="muted small">Requires eidos 0.3.2.</span>
      <span class="gap"></span>
      {#if !readOnly}
        <button disabled={!draft.trim()} onclick={() => ((draft = ""), (foot = null))}>Automatic</button>
        <button disabled={!dirty} onclick={() => (draft = saved)}>Discard</button>
        <button class="primary" disabled={!dirty} onclick={save}>Save</button>
      {/if}
    </header>

    {#if !data.on}<p class="muted">Footprints are off in this mod.</p>{/if}

    <div class="see">
      <figure>
        <FootprintWalk {marks} {dots} {ground} still {picture} {frames} {size} />
        <figcaption>
          <div class="seg" role="group" aria-label="Ground of the still picture">
            {#each SHOWN as [id, label] (id)}<button aria-pressed={ground === id} onclick={() => (ground = id)}>{label}</button>{/each}
          </div>
        </figcaption>
      </figure>
      {#each SHOWN as [id, label], i (id)}
        <figure>
          <FootprintWalk {marks} {dots} ground={id} {running} {picture} {frames} {size} />
          <figcaption>
            <span class="muted">{label}</span>
            {#if i === SHOWN.length - 1}
              <div class="seg" role="group" aria-label="Speed">
                <button aria-pressed={!running} onclick={() => (running = false)}>Walk</button>
                <button aria-pressed={running} onclick={() => (running = true)}>Run</button>
              </div>
            {/if}
          </figcaption>
        </figure>
      {/each}
    </div>

    {#if form > 0 && forms}
      <div>
        <div class="seg" role="group" aria-label="What the settings are for">
          <button aria-pressed={!onlyForm} disabled={dirty} onclick={() => (onlyForm = false)}>Every form</button>
          <button aria-pressed={onlyForm} disabled={dirty} onclick={() => (onlyForm = true)}>Form {form}</button>
        </div>
      </div>
    {/if}

    <div class="fields">
      <label class="field">
        <span>Leaves</span>
        <select value={line.style} disabled={readOnly} onchange={(e) => style(e.currentTarget.value)}>
          <option value="">Automatic ({styleName(base)})</option>
          {#each STYLES as [id, label] (id)}<option value={id}>{label}</option>{/each}
          {#if line.style && !STYLES.some(([id]) => id === line.style)}<option value={line.style}>{line.style}</option>{/if}
        </select>
      </label>
      {#each fields as [key, label, step] (key)}
        <label class="field">
          <span>{label}</span>
          <input type="number" {step} min={F.LIMITS[key][0]} max={F.LIMITS[key][1]} value={line.set[key] ?? ""} placeholder={shortNumber(styled[key])} disabled={readOnly} onchange={(e) => number(key, e.currentTarget)} />
        </label>
      {/each}
      {#if marks.style === "steps" && !marks.ownPattern && marks.feet > 1}
        <label class="field">
          <span>Feet land</span>
          <select value={ownOrder ? "own" : orderText} disabled={readOnly} onchange={(e) => order(e.currentTarget.value === "own" ? Array.from({ length: marks!.feet }, (_, i) => i + 1).reverse().join("/") : e.currentTarget.value)}>
            {#each orders as [id, label] (label)}<option value={id}>{label}</option>{/each}
            <option value="own">My own order</option>
          </select>
        </label>
        {#if ownOrder}
          <label class="field"><span>Order (1 front left, 2 front right)</span><input class="order" value={orderText} disabled={readOnly} onchange={(e) => order(e.currentTarget.value.replace(/\s+/g, ""), e.currentTarget)} /></label>
        {/if}
      {/if}
      {#if marks.style === "steps"}
        <label class="field">
          <span>Legs move</span>
          <select value={marks.legs} disabled={readOnly} onchange={(e) => set("legs", e.currentTarget.value === base.legs ? "" : e.currentTarget.value)}>
            <option value="steps">With each step</option>
            <option value="game">At the game's pace</option>
          </select>
        </label>
      {/if}
    </div>

    {#if marks.style !== "none"}
      <div class="fields">
        <div class="field">
          <span>Ground</span>
          <div class="chips">
            {#each F.GROUNDS as g (g)}
              <button class="chip" aria-pressed={marks.ground.includes(g)} disabled={readOnly} onclick={() => grounds(g)}>{g[0].toUpperCase() + g.slice(1)}</button>
            {/each}
          </div>
        </div>
        {#if marks.style === "steps"}
          <div class="field">
            <span>Print</span>
            <div class="chips">
              <button class="chip" aria-pressed={printKind === "species"} disabled={readOnly || (!data.body.hasPrint && printKind === "species")} onclick={() => set("print", data!.body.hasPrint ? "" : "25")}>{data.body.hasPrint ? "Its own" : "A Pokémon's"}</button>
              <button class="chip" aria-pressed={printKind === "oval"} disabled={readOnly} onclick={() => set("print", base.print === "oval" ? "" : "oval")}>Oval</button>
              <button class="chip" aria-pressed={printKind === "png"} disabled={readOnly} onclick={choosePicture}>PNG...</button>
              {#if printKind === "species"}
                <SearchSelect value={Number(marks.print)} options={pickable} icon={speciesIcon} label="Whose footprint" disabled={readOnly} onchange={(v) => set("print", String(v) === base.print ? "" : String(v))} />
              {/if}
            </div>
          </div>
        {/if}
      </div>
    {/if}

    {#if marks.style === "steps"}
      <div class="pattern">
        <label class="check">
          <input type="checkbox" checked={marks.ownPattern} disabled={readOnly || base.ownPattern} onchange={(e) => (e.currentTarget.checked ? setPattern(marks!.landings) : set("pattern", ""), (foot = null))} />
          Place each foot
        </label>
        {#if marks.ownPattern}
          <div class="landings">
            {#each marks.landings as feet, l (l)}
              <figure>
                <!-- svelte-ignore a11y_click_events_have_key_events -->
                <svg viewBox="-16 -16 32 32" role="button" tabindex="-1" aria-label={`Step ${l + 1}: click to add a foot`} onclick={(e) => place(e, l)}>
                  <path d="M0-16V16M-16 0H16" class="cross" />
                  {#each feet as f, i (i)}
                    <!-- svelte-ignore a11y_no_static_element_interactions -->
                    <ellipse class:on={foot?.[0] === l && foot[1] === i} rx="1.7" ry="2.6" transform={`translate(${f.side} ${-f.ahead}) rotate(${f.turn})`} onclick={(e) => (e.stopPropagation(), (foot = [l, i]))} />
                  {/each}
                </svg>
                <figcaption>
                  <span class="muted">Step {l + 1}</span>
                  {#if !readOnly && marks.landings.length > 1}<button class="quiet" aria-label={`Remove step ${l + 1}`} onclick={() => ((foot = null), setPattern(marks!.landings.filter((_, n) => n !== l)))}>×</button>{/if}
                </figcaption>
              </figure>
            {/each}
            {#if !readOnly && marks.landings.length < 16}<button onclick={() => setPattern([...marks!.landings, []])}>Add a step</button>{/if}
          </div>
          {#if picked && !readOnly}
            <div class="fields">
              {#each [["side", "To its right"], ["ahead", "Forwards"], ["turn", "Turn (°)"]] as const as [key, label] (key)}
                <label class="field"><span>{label}</span><input type="number" step={key === "turn" ? 5 : 0.5} value={picked[key]} onchange={(e) => edit({ [key]: Number(e.currentTarget.value) || 0 })} /></label>
              {/each}
              <button class="low" onclick={dropFoot}>Remove foot</button>
            </div>
          {/if}
        {/if}
      </div>
    {/if}
  </section>
{/if}

<style>
  .marks {
    display: flex;
    flex-direction: column;
    gap: 0.9rem;
    padding: 0.9rem 1rem;
  }
  header,
  .chips,
  .check {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
  }
  h3,
  p,
  figure {
    margin: 0;
  }
  .gap {
    flex: 1;
  }
  .small {
    font-size: 0.85rem;
  }
  .see {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 17rem));
    gap: 0.75rem;
  }
  .see figcaption {
    min-height: 2rem;
    margin-top: 0.35rem;
  }
  .fields {
    display: flex;
    flex-wrap: wrap;
    gap: 0.6rem 1rem;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
  }
  .field > span {
    font-size: 0.8rem;
    color: var(--muted);
  }
  .field input {
    width: 7.5rem;
  }
  .field input.order {
    width: 13rem;
  }
  .low {
    align-self: flex-end;
  }
  .seg {
    display: inline-flex;
    border: 2px solid var(--outline);
    border-radius: var(--radius-s);
    overflow: hidden;
  }
  .seg button {
    border: none;
    border-radius: 0;
    box-shadow: none;
    padding: 0.25rem 0.7rem;
    font-size: 0.85rem;
  }
  .seg button[aria-pressed="true"],
  .chip[aria-pressed="true"] {
    background: var(--accent);
    color: var(--accent-ink);
  }
  .chip {
    padding: 0.25rem 0.7rem;
    border-radius: 999px;
    font-size: 0.85rem;
  }
  .pattern {
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
  }
  .landings {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.6rem;
  }
  svg {
    display: block;
    width: 7rem;
    height: 7rem;
    border: 2px solid var(--outline);
    border-radius: var(--radius-s);
    background: var(--bg);
    cursor: crosshair;
  }
  .cross {
    fill: none;
    stroke: var(--rim);
    stroke-width: 0.3;
  }
  ellipse {
    fill: var(--ink);
    cursor: pointer;
  }
  ellipse.on {
    fill: var(--accent);
  }
  figcaption {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 0.8rem;
  }
  figcaption button {
    padding: 0 0.4rem;
  }
</style>
