<script lang="ts">
  // The live picture of the battle and what it shows: the place, the two
  // Pokemon, the time and the camera. Turning with the mouse moves the
  // camera; a double click gives it back to the animation.
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import SearchSelect from "morphe/SearchSelect.svelte";
  import { toast } from "morphe/menu.svelte";
  import { once } from "morphe/cache.svelte";
  import { enumValues } from "../tables";
  import { speciesIcon, loadIcons } from "../icons.svelte";
  import type { Live } from "./live.svelte";

  let {
    live,
    frame,
    total,
    playing,
    loop = $bindable(),
    speed = $bindable(),
    sound = $bindable(),
    onPlay,
    onStep,
    onSeek,
    onRestart,
    onWindow,
    oneScreen,
    onScreens,
  }: {
    live: Live;
    frame: number;
    total: number;
    playing: boolean;
    loop: boolean;
    speed: number;
    sound: boolean;
    onPlay: () => void;
    onStep: (by: number) => void;
    onSeek: (frame: number) => void;
    /// Starts the preview again.
    onRestart: () => void;
    /// Plays the saved move in eidos's own window.
    onWindow: () => void;
    /// The battle as on one screen, or the top one of the DS's two.
    oneScreen: boolean;
    onScreens: (one: boolean) => void;
  } = $props();

  let canvas = $state<HTMLCanvasElement | null>(null);
  $effect(() => {
    live.canvas = canvas;
  });

  let species = $state.raw<string[]>([]);
  let zones = $state.raw<[number, string][]>([]);
  onMount(() => {
    loadIcons();
    enumValues("species").then((s) => (species = s));
    once("zone-names", () => invoke<{ id: number; name: string }[]>("zones")).then((z) => (zones = z.map((x) => [x.id, x.name])));
  });
  const pokemon = $derived(species.map((n, i): [number, string] => [i, n]).filter(([i, n]) => i > 0 && n));

  interface Mon {
    species: number;
    form: number;
    shiny: boolean;
  }
  // Kept between visits, like the window's place.
  const KEY = "kenon.animPreview";
  const kept = (() => {
    try {
      return JSON.parse(localStorage.getItem(KEY) ?? "{}");
    } catch {
      return {};
    }
  })();
  let mons = $state<Mon[]>(kept.mons ?? [{ species: 25, form: 0, shiny: false }, { species: 504, form: 0, shiny: false }]);
  let scene = $state<{ zone: number | null; season: number; hour: number; weather: number; terrain: string; view: string }>(
    kept.scene ?? { zone: null, season: 0, hour: 12, weather: 0, terrain: "none", view: "map" },
  );
  /// Whose side the move comes from.
  export const from = () => side;
  let side = $state(0);
  $effect(() => {
    localStorage.setItem(KEY, JSON.stringify({ mons, scene }));
  });

  const sendMon = (i: number) => live.send({ do: "pokemon", side: i, place: 0, species: mons[i].species, form: mons[i].form, shiny: mons[i].shiny }, `pokemon${i}`);
  function sendScene(what: Partial<typeof scene>) {
    scene = { ...scene, ...what };
    const { zone, ...rest } = scene;
    const command: Record<string, unknown> = { do: "scene", ...(zone === null ? {} : { zone }), ...rest };
    live.send(command).then((r) => {
      if (r.error) toast(r.error);
    });
  }
  /// Everything again, for a preview that just started.
  export async function all() {
    sendScene({});
    sendMon(0);
    sendMon(1);
    live.send({ do: "speed", value: speed });
  }

  // The free camera: degrees around and up, and how far.
  let cam = { yaw: 0, pitch: 0, distance: 1 };
  let free = $state(false);
  let grab: { x: number; y: number; yaw: number; pitch: number } | null = null;
  function turn(e: PointerEvent) {
    if (!grab) return;
    cam.yaw = grab.yaw + (e.clientX - grab.x) * 0.4;
    cam.pitch = Math.max(-80, Math.min(80, grab.pitch + (e.clientY - grab.y) * 0.3));
    look();
  }
  const look = () => {
    free = true;
    live.send({ do: "camera", ...cam });
  };
  function reset() {
    cam = { yaw: 0, pitch: 0, distance: 1 };
    free = false;
    live.send({ do: "camera", reset: true });
  }
  const turns = $derived(live.can("camera"));
  const SEASONS = ["Spring", "Summer", "Autumn", "Winter"];
  const WEATHER = ["Clear", "Sun", "Rain", "Hail", "Sandstorm"];
  const TERRAINS: [string, string][] = [["none", "No terrain"], ["grassy", "Grassy Terrain"], ["electric", "Electric Terrain"], ["misty", "Misty Terrain"], ["psychic", "Psychic Terrain"]];
  // (of the mod's own, those with a picture: nothing else of one shows here)
  let own = $state.raw<[string, string][]>([]);
  invoke<{ name: string; words: [string, string][] }[]>("battle_terrains")
    .then((l) => {
      own = l.filter((t) => t.words.some(([k]) => k === "background")).map((t) => [t.name, t.name.split("_").map((w) => w.charAt(0).toUpperCase() + w.slice(1)).join(" ")]);
      if (![...TERRAINS, ...own].some(([v]) => v === scene.terrain)) scene.terrain = "none";
    })
    .catch(() => {});
</script>

<div class="preview">
  <div
    class="stage"
    class:turns
    role="presentation"
    onpointerdown={(e) => {
      if (!turns || e.button !== 0) return;
      e.currentTarget.setPointerCapture(e.pointerId);
      grab = { x: e.clientX, y: e.clientY, yaw: cam.yaw, pitch: cam.pitch };
    }}
    onpointermove={turn}
    onpointerup={() => (grab = null)}
    onwheel={(e) => {
      if (!turns) return;
      e.preventDefault();
      cam.distance = Math.max(0.3, Math.min(3, cam.distance * (e.deltaY > 0 ? 1.1 : 0.9)));
      look();
    }}
    ondblclick={() => turns && reset()}
  >
    <canvas bind:this={canvas} width="960" height="540" class:hidden={live.state !== "ready"}></canvas>
    {#if live.state === "starting"}
      <div class="over"><p>Starting the battle...</p></div>
    {:else if live.state === "failed" || live.state === "off"}
      <div class="over">
        <p>{live.why || "The preview is off."}</p>
        <div class="acts">
          <button onclick={onRestart}>Start preview</button>
          <button onclick={onWindow}>Play in eidos</button>
        </div>
      </div>
    {/if}
    {#if live.error}<p class="problem">{live.error.line ? `Line ${live.error.line}: ` : ""}{live.error.text}</p>{/if}
    {#if free}<button class="reset" onclick={reset}>Battle camera</button>{/if}
  </div>

  <div class="bar">
    <button class="primary play" disabled={!live.can("play")} onclick={onPlay}>{playing ? "Pause" : "Play"}</button>
    <button disabled={!live.can("step")} onclick={() => onStep(-1)} aria-label="Previous frame" title="Previous frame">-1</button>
    <button disabled={!live.can("step")} onclick={() => onStep(1)} aria-label="Next frame" title="Next frame">+1</button>
    <input class="seek" type="range" min="0" max={total} value={frame} aria-label="Frame" oninput={(e) => onSeek(Number(e.currentTarget.value))} />
    <span class="count">{frame} / {total}</span>
    <label class="check"><input type="checkbox" bind:checked={loop} /> Loop</label>
    <select
      aria-label="Speed"
      value={String(speed)}
      onchange={(e) => {
        speed = Number(e.currentTarget.value);
        live.send({ do: "speed", value: speed });
      }}
    >
      {#each [1, 0.5, 0.25] as s}<option value={String(s)}>{s * 100}%</option>{/each}
    </select>
    <label class="check"><input type="checkbox" bind:checked={sound} onchange={onRestart} /> Sound</label>
    <select aria-label="Screens" value={oneScreen ? "1" : "2"} onchange={(e) => onScreens(e.currentTarget.value === "1")}>
      <option value="1">One screen</option>
      <option value="2">Two screens</option>
    </select>
  </div>

  <div class="set">
    {#each mons as m, i}
      <div class="mon">
        <span class="label">{i === 0 ? "Your side" : "Foe's side"}</span>
        <SearchSelect
          value={m.species}
          options={pokemon}
          icon={speciesIcon}
          label={i === 0 ? "Your Pokemon" : "Foe's Pokemon"}
          onchange={(v) => {
            mons[i] = { ...mons[i], species: v, form: 0 };
            sendMon(i);
          }}
        />
        <label class="form">Form <input type="number" min="0" max="40" value={m.form} onchange={(e) => ((mons[i].form = Math.max(0, Number(e.currentTarget.value) || 0)), sendMon(i))} /></label>
        <label class="check"><input type="checkbox" checked={m.shiny} onchange={(e) => ((mons[i].shiny = e.currentTarget.checked), sendMon(i))} /> Shiny</label>
      </div>
    {/each}
    <div class="where">
      <SearchSelect value={scene.zone ?? -1} options={[[-1, "Plain field"], ...zones]} label="Place" onchange={(v) => sendScene({ zone: v < 0 ? null : v })} />
      {#if oneScreen}
        <select aria-label="View" value={scene.view} onchange={(e) => sendScene({ view: e.currentTarget.value })}>
          <option value="map">Real map</option>
          <option value="original">Original</option>
        </select>
      {/if}
      <select aria-label="User" bind:value={side}>
        <option value={0}>You attack</option>
        <option value={1}>Foe attacks</option>
      </select>
      <input class="hour" type="range" min="0" max="23" value={scene.hour} aria-label="Hour" oninput={(e) => sendScene({ hour: Number(e.currentTarget.value) })} />
      <span class="count">{String(scene.hour).padStart(2, "0")}:00</span>
      <select aria-label="Season" value={String(scene.season)} onchange={(e) => sendScene({ season: Number(e.currentTarget.value) })}>
        {#each SEASONS as s, i}<option value={String(i)}>{s}</option>{/each}
      </select>
      <select aria-label="Weather" value={String(scene.weather)} onchange={(e) => sendScene({ weather: Number(e.currentTarget.value) })}>
        {#each WEATHER as s, i}<option value={String(i)}>{s}</option>{/each}
      </select>
      <select aria-label="Terrain" title="Shows the terrain's background picture, if it has one" value={scene.terrain} onchange={(e) => sendScene({ terrain: e.currentTarget.value })}>
        {#each [...TERRAINS, ...own] as [v, t] (v)}<option value={v}>{t}</option>{/each}
      </select>
    </div>
  </div>
</div>

<style>
  .preview {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    container-type: inline-size;
  }
  .stage {
    position: relative;
    flex: 1;
    min-height: 7rem;
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--stage);
    touch-action: none;
  }
  .stage.turns {
    cursor: move;
  }
  canvas {
    width: 100%;
    height: 100%;
    object-fit: contain;
  }
  .hidden {
    visibility: hidden;
  }
  .over {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 0.6rem;
    padding: 1rem;
    text-align: center;
  }
  .over p {
    margin: 0;
    max-width: 30rem;
  }
  .acts {
    display: flex;
    gap: 0.5rem;
  }
  .problem {
    position: absolute;
    left: 0.6rem;
    bottom: 0.6rem;
    margin: 0;
    padding: 0.3rem 0.6rem;
    border-radius: var(--radius-s);
    background: var(--panel);
    color: var(--bad);
    font-size: 0.85rem;
  }
  .reset {
    position: absolute;
    right: 0.6rem;
    top: 0.6rem;
  }
  .bar {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0.45rem 0.8rem;
    border-top: 1px solid var(--rim);
  }
  .bar button,
  .bar select {
    padding: 0.2rem 0.6rem;
  }
  .play {
    min-width: 4.4rem;
  }
  .seek {
    flex: 1;
    min-width: 4rem;
  }
  .count {
    font-size: 0.82rem;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .check {
    display: flex;
    align-items: center;
    gap: 0.3rem;
    font-size: 0.85rem;
    white-space: nowrap;
  }
  .set {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 0.35rem 1.2rem;
    padding: 0.5rem 0.8rem 0.6rem;
    border-top: 1px solid var(--rim);
  }
  .where {
    grid-column: 1 / -1;
    flex-wrap: wrap;
  }
  .mon,
  .where {
    display: flex;
    align-items: center;
    gap: 0.45rem;
    min-width: 0;
  }
  .mon > :global(div),
  .where > :global(div) {
    flex: 1;
    min-width: 7rem;
  }
  .set :global(div > button) {
    padding-top: 0.25rem;
    padding-bottom: 0.25rem;
    font-size: 0.88rem;
  }
  .set select,
  .set input[type="number"] {
    padding: 0.2rem 0.4rem;
    font-size: 0.85rem;
  }
  .set input[type="number"] {
    width: 3.2rem;
  }
  .label {
    width: 4.6rem;
    flex: none;
    font-size: 0.85rem;
    color: var(--muted);
  }
  .form {
    display: flex;
    align-items: center;
    gap: 0.3rem;
    font-size: 0.85rem;
  }
  .hour {
    width: 5rem;
  }
  @container (max-width: 46rem) {
    .set {
      grid-template-columns: minmax(0, 1fr);
    }
  }
</style>
