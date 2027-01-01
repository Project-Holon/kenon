<script lang="ts" module>
  // The person, sign, warp or trigger that was copied and its map. It stays
  // when another map or page opens.
  let eventClip: { zone: number; ev: { kind: string; index: number; x: number; z: number } } | null = null;
</script>

<script lang="ts">
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { asset, saveTextBank, sounds, textBank, type SoundInfo } from "../lib/backend";
  import { tableEntries, tableRecord, type Entry, type Value } from "../lib/tables";
  import { play } from "../lib/sfx";
  import { forget, once } from "morphe/cache.svelte";
  import { FLAG_BLOCKED, kindName, tileCss, tileLabel, tileRgb } from "../lib/terrain";
  import TableEditor from "./TableEditor.svelte";
  import WildEditor from "./WildEditor.svelte";
  import ScriptEditor from "./ScriptEditor.svelte";
  import { STARTS, type NewScript } from "../lib/script/doc.svelte";
  import SearchSelect from "morphe/SearchSelect.svelte";
  import { openMenu, toast, type MenuItem } from "morphe/menu.svelte";
  import { copyText, guarded, savePng } from "../lib/exporter";
  import { itemIcon, loadIcons, trainerIcon } from "../lib/icons.svelte";
  import { fromEditText, toEditText } from "../lib/msgtokens";
  import { eventTypeName, eventTypeOptions, FACING, flagNote, isVariableCharacter, moveName, moveOptions, scriptKind, soundLabel } from "../lib/fieldnames";
  import { characterFrame } from "../lib/characterPics.svelte";
  import TerrainPanel from "../lib/TerrainPanel.svelte";
  import TerrainTextures from "../lib/TerrainTextures.svelte";
  import type { Before } from "../lib/terrainEdit.svelte";
  import { objectNames } from "../lib/objectNames";

  // One map: click things to edit them, drag to move them, paint tiles.
  let {
    zone,
    zones = [],
    first = "main",
    readOnly,
    onBack,
    onSaved,
  }: {
    zone: number;
    zones?: { id: number; label: string }[];
    /// The tab it opens on.
    first?: string;
    readOnly: boolean;
    onBack: () => void;
    onSaved: () => void;
  } = $props();

  type Kind = "npc" | "warp" | "pos" | "bg";
  interface MapEvent {
    kind: Kind;
    index: number;
    x: number;
    z: number;
    w: number;
    h: number;
    trainer: number | null;
    toZone: number | null;
    values: Value[];
  }
  interface ZoneInfo {
    id: number;
    name: string;
    encounters: number | null;
    music: number[];
    textBank?: number;
    place: string;
    matrix: number;
    added: boolean;
    unused: boolean;
  }
  interface ZoneMap {
    zone: ZoneInfo;
    width: number;
    height: number;
    terrain: number[];
    flags: number[];
    events: MapEvent[];
  }
  interface MessageRef {
    bank: number;
    id: number;
    text: string;
    /// Shown only on some paths through the script.
    conditional?: boolean;
  }
  interface TrainerLine {
    kind: number;
    label: string;
    bankArc: number;
    bank: number;
    id: number;
    text: string;
  }
  // Speech kinds a trainer can be given (trainer_text::kind_label).
  const LINE_KINDS: [number, string][] = [
    [0, "Before battle"],
    [1, "Defeated"],
    [2, "After battle"],
    [19, "Last Pokémon"],
    [3, "Before battle (pair, first)"],
    [5, "After battle (pair, first)"],
    [7, "Before battle (pair, second)"],
    [8, "Defeated (pair, second)"],
    [9, "After battle (pair, second)"],
    [6, "Too few Pokémon (pair, first)"],
    [10, "Too few Pokémon (pair, second)"],
    [24, "Too few Pokémon"],
  ];
  // The lines only a trainer with a partner on the map says, the ones such a
  // trainer never says, and the one a Single trainer never says.
  const PAIR_LINES = [3, 5, 6, 7, 8, 9, 10];
  const LONE_LINES = [0, 2, 24];
  const TOO_FEW = 24;
  interface ScriptInfo {
    id: number;
    messages: MessageRef[];
    trainers: number[];
    items: { item: number; count: number }[];
    gifts: { species: number; level: number }[];
    flagsSet: number[];
    flagsCleared: number[];
    warps: { zone: number; x: number | null; z: number | null }[];
    music: number[];
    complete: boolean;
    unresolved: number;
  }
  // What an item ball or a hidden item gives.
  interface EventItem {
    kind: "ball" | "hidden";
    item: number;
    count: number;
    flag: number | null;
  }
  interface EventScript {
    kind: Kind;
    index: number;
    scriptId: number | null;
    script: ScriptInfo | null;
    item: EventItem | null;
  }
  type Pt = { x: number; z: number };
  type Rect = { x: number; z: number; w: number; h: number };
  type Tool = "select" | "paint" | "box" | "fill" | "pick";
  type Add = "npc" | "bg" | "item" | "warp" | "pos" | "prop";
  // A placed model: building, tree, sign post... Positions in map tiles.
  interface Prop {
    chunk: number;
    index: number;
    x: number;
    z: number;
    y: number;
    rot: number;
    model: number;
  }
  type TileWrite = [number, number, number, number];
  type Step =
    | { t: "ground"; before: Before[] }
    | { t: "textures"; before: number[] }
    | { t: "tiles"; before: TileWrite[]; moves?: [Kind, number, number, number][] }
    | { t: "delEvent"; kind: Kind; index: number; record: number[] }
    | { t: "delProp"; chunk: number; index: number; record: number[] }
    | { t: "addProp"; chunk: number; index: number }
    | { t: "move"; kind: Kind; index: number; x: number; z: number }
    | { t: "add"; kind: Kind; index: number }
    | { t: "prop"; chunk: number; index: number; x: number; z: number; y: number; rot: number };

  const TOOLS: [Tool, string, string][] = [
    ["select", "Select", "V"],
    ["paint", "Paint", "B"],
    ["box", "Box", "R"],
    ["fill", "Fill", "G"],
    ["pick", "Pick", "I"],
  ];
  const ADDS: [Add, string, string][] = [
    ["npc", "Person", "Someone who stands on the map"],
    ["bg", "Sign", "Something you read or check"],
    ["item", "Hidden item", "An item lying out of sight"],
    ["warp", "Warp", "A door or map edge that leads to another map"],
    ["pos", "Trigger", "An area that starts something when you step on it"],
    ["prop", "Object", "A building, tree or other model"],
  ];
  const KIND_LABEL: Record<Kind, string> = { npc: "Person", warp: "Warp", pos: "Trigger", bg: "Sign" };
  const HINT: Record<Tool, string> = {
    select: "Click to select. Drag to move. Drag on empty ground to select tiles.",
    paint: "Click or drag to paint. Right click picks a tile.",
    box: "Drag a box to fill it.",
    fill: "Click to fill an area of the same tile.",
    pick: "Click a tile to paint with it.",
  };
  const SEASONS = ["Spring", "Summer", "Autumn", "Winter"];
  const DIRS = ["Up", "Down", "Left", "Right", "Any side", "Left or right", "Up or down"];

  // svelte-ignore state_referenced_locally
  let current = $state(zone);
  let map = $state<ZoneMap | null>(null);
  // Tile arrays stay plain for speed; `tick` redraws after a change.
  let terrain = $state.raw<number[]>([]);
  let flags = $state.raw<number[]>([]);
  let tick = $state(0);
  // Redraws are batched to one per frame, however many tiles change.
  let bumping = false;
  function bump() {
    if (bumping) return;
    bumping = true;
    requestAnimationFrame(() => {
      bumping = false;
      tick++;
    });
  }
  let loadSeq = 0;
  // Footprint of each model in tiles, fetched once per map and model.
  let propInfo = $state<Record<string, { width: number; depth: number; height: number }>>({});
  const asked = new Set<string>();
  const propThumb = (m: number) => asset(`propmodel/${current}/${m}?px=64`);
  const infoOf = (pr: Prop) => propInfo[`${current}/${pr.model}`];
  async function loadPropInfo(models: number[]) {
    const zone = current;
    for (const m of new Set(models)) {
      const key = `${zone}/${m}`;
      if (propInfo[key] || asked.has(key)) continue;
      asked.add(key);
      try {
        propInfo[key] = await (await fetch(asset(`propmodel/${zone}/${m}/info`))).json();
      } catch {
        asked.delete(key);
      }
    }
  }
  // Marker box of a model: its footprint centred on x, z, turned by rot.
  function propBox(pr: Prop) {
    const info = infoOf(pr);
    let w = Math.max(0.5, info?.width ?? 1);
    let d = Math.max(0.5, info?.depth ?? 1);
    const turns = Math.round((((pr.rot % 360) + 360) % 360) / 90) % 4;
    if (turns % 2 === 1) [w, d] = [d, w];
    return { x: pr.x - w / 2, z: pr.z - d / 2, w, d };
  }
  const num = (e: Event) => {
    const v = (e.currentTarget as HTMLInputElement).value;
    return v.trim() === "" ? null : Number(v);
  };
  let tool = $state<Tool>("select");
  let adding = $state<Add | null>(null);
  // Set while the ground panel waits for a click on a tile to paint with.
  let pickGround = $state<((p: Pt) => void) | null>(null);
  let brush = $state({ terrain: 0, flags: 0 });
  let picked = $state<MapEvent | null>(null);
  let placed = $state<Prop[]>([]);
  let propModels = $state<number[]>([]);
  // Model file name per model id of the zone's area (pc_01, stair_u01...).
  let modelNames = $state<Record<number, string>>({});
  let pickedProp = $state<Prop | null>(null);
  let showProps = $state(false);
  // The model "Add object" places.
  let newModel = $state<number | null>(null);
  // Bumped when placed models change, so the picture is drawn again.
  let renderStamp = $state(0);
  // The side panel's tab, per what is selected.
  // svelte-ignore state_referenced_locally
  let ptab = $state(first);
  // The map it was opened on keeps the tab that was asked for.
  // svelte-ignore state_referenced_locally
  const opened = zone;
  const home = () => (current === opened ? first : "main");
  // Only a different selection resets it; a reload of the same one keeps it.
  const selKey = $derived(
    picked ? `e:${picked.kind}:${picked.index}` : pickedProp ? `p:${pickedProp.chunk}:${pickedProp.index}` : "",
  );
  let lastKey = "";
  const pickedTrainer = $derived(picked?.trainer ?? null);
  $effect(() => {
    const t = pickedTrainer;
    speech = null;
    if (t === null) return;
    invoke<TrainerLine[]>("trainer_lines", { trainer: t })
      .then((l) => {
        if (picked?.trainer === t) speech = l;
      })
      .catch(() => (speech = []));
  });

  // The picked trainer's battle format (1 is Double), read again after a save
  // in the Trainer tab.
  const DOUBLE = 1;
  let format = $state<number | null>(null);
  async function loadFormat(t: number | null) {
    if (t === null) {
      format = null;
      return;
    }
    const rec = await tableRecord("trainers", t).catch(() => null);
    if (picked?.trainer !== t) return;
    const fields = rec?.sections.flatMap((s) => (s.kind === "fields" ? s.values : [])) ?? [];
    format = fields.find((v) => v.key === "battleFormat")?.value ?? null;
  }
  $effect(() => {
    format = null;
    loadFormat(pickedTrainer);
  });
  // Another person on the map with the same trainer who also looks for the
  // player: the partner the game searches for.
  const hasPartner = (ev: MapEvent) =>
    !!map?.events.some(
      (e) => e.kind === "npc" && e.index !== ev.index && e.trainer === ev.trainer && [1, 2].includes(value(e, "eventType")),
    );
  const unsaid = (ev: MapEvent) =>
    format === DOUBLE && hasPartner(ev) ? LONE_LINES : format === 0 ? [...PAIR_LINES, TOO_FEW] : PAIR_LINES;
  const loneDouble = (ev: MapEvent) => format === DOUBLE && ev.trainer !== null && !hasPartner(ev);

  async function saveSpeech(l: TrainerLine) {
    const key = `${l.bankArc}/${l.bank}:${l.id}`;
    const text = lines[key];
    if (text === undefined) return;
    busy = true;
    try {
      const strings = await textBank(l.bankArc, l.bank);
      strings[l.id] = fromEdit(text);
      await saveTextBank(l.bankArc, l.bank, strings);
      delete lines[key];
      l.text = fromEdit(text);
      play("save");
      onSaved();
    } catch (err) {
      error = String(err);
    } finally {
      busy = false;
    }
  }

  async function addSpeech(trainer: number, kind: number) {
    if (!newText.trim()) return;
    busy = true;
    try {
      await invoke("add_trainer_line", { trainer, kind, text: fromEdit(newText) });
      newText = "";
      speech = await invoke<TrainerLine[]>("trainer_lines", { trainer });
      play("save");
      onSaved();
    } catch (err) {
      error = String(err);
    } finally {
      busy = false;
    }
  }
  $effect(() => {
    if (selKey !== lastKey) {
      lastKey = selKey;
      ptab = selKey ? "main" : home();
      edits = {};
      spritePicker = false;
    }
  });
  let sel = $state<Rect | null>(null);
  let moving = $state<Pt | null>(null);
  let boxing = $state<Rect | null>(null);
  let hover = $state<Pt | null>(null);
  let hoverEvent = $state<MapEvent | null>(null);
  let mouse = $state({ x: 0, y: 0 });
  let scale = $state(12);
  let pan = $state({ x: 0, y: 0 });
  let grid = $state(true);
  let look = $state<"game" | "tiles">("game");
  let renderOk = $state(true);
  let preview = $state(false);
  // How the picture is lit: the game's season and time of day.
  let season = $state(0);
  let time = $state("day");
  const look3d = $derived(`season=${season}&time=${time}`);
  // The preview's weather ("" is the map's own) and fog.
  let weather = $state("");
  let fog = $state(true);
  const previewLook = $derived(`${look3d}${weather ? `&weather=${weather}` : ""}${fog ? "" : "&fog=0"}`);
  // Moving textures (water and the like): the frames worth showing and
  // when each starts, played in the preview.
  let animSteps = $state<{ at: number; frame: number }[]>([{ at: 0, frame: 0 }]);
  let animLoop = $state(1);
  let animStep = $state(0);
  $effect(() => {
    const zone = current;
    const s = season;
    animSteps = [{ at: 0, frame: 0 }];
    animLoop = 1;
    animStep = 0;
    if (!preview) return;
    fetch(asset(`maprender/${zone}/anim?season=${s}`))
      .then((r) => (r.ok ? r.json() : null))
      .then((j) => {
        if (!j || zone !== current || !j.animated) return;
        animSteps = j.steps;
        animLoop = j.loop;
      })
      .catch(() => {});
  });
  $effect(() => {
    if (!preview || animSteps.length < 2) return;
    let stop = false;
    let timer: ReturnType<typeof setTimeout>;
    const next = () => {
      if (stop) return;
      const k = animStep;
      const end = animSteps[k + 1]?.at ?? animLoop;
      timer = setTimeout(() => {
        animStep = (k + 1) % animSteps.length;
        next();
      }, Math.max(1, end - animSteps[k].at) * (1000 / 60));
    };
    next();
    return () => {
      stop = true;
      clearTimeout(timer);
    };
  });
  // Each distinct frame once; the playing one shows.
  const previewFrames = $derived([...new Set(animSteps.map((s) => s.frame))]);
  let undo = $state<Step[]>([]);
  let edits = $state<Record<string, number>>({});
  let trainers = $state<Entry[]>([]);
  let items = $state<Entry[]>([]);
  let allZones = $state<ZoneInfo[]>([]);
  let music = $state<SoundInfo[]>([]);
  let allSounds = $state<SoundInfo[]>([]);
  let playing = $state<number | null>(null);
  let playingSeq = $state<number | null>(null);
  // The Values tab shows plain numbers instead of names.
  let showNumbers = $state(false);
  // Object code -> its billboard texture member, for drawing people.
  /// The game's own character with no picture: it blocks the way and can be
  /// talked to.
  const INVISIBLE = 185;
  let objTex = $state<({ frames: number } | null)[]>([]);
  let spritePicker = $state(false);
  // What each event says and does, and text being edited (bank:id -> text).
  let scripts = $state<EventScript[]>([]);
  // The names that the map's scripts have for its people and flags.
  let peopleNames = $state.raw(new Map<number, string>());
  let flagNames = $state.raw(new Map<number, string>());
  let lookNames = $state.raw(new Map<number, string>());
  const lookName = (code: number) => lookNames.get(code) ?? `Character ${code}`;
  let lines = $state<Record<string, string>>({});
  let species = $state<Entry[]>([]);
  // The selected trainer's own speech.
  let speech = $state<TrainerLine[] | null>(null);
  let newKind = $state(0);
  let newText = $state("");
  let error = $state<string | null>(null);
  let busy = $state(false);
  let canvas = $state<HTMLCanvasElement | null>(null);
  let stage = $state<HTMLDivElement | null>(null);
  let space = $state(false);
  let audio: HTMLAudioElement | null = null;
  let clip: { w: number; h: number; cells: [number, number][] } | null = null;

  // What the pointer is doing.
  let drag = $state<
    | { t: "pan"; px: number; py: number; x: number; y: number }
    | { t: "event"; ev: MapEvent; x0: number; z0: number; ox: number; oz: number }
    | { t: "prop"; pr: Prop; before: Prop; ox: number; oz: number }
    | { t: "size"; ev: MapEvent }
    | { t: "marquee"; from: Pt }
    | { t: "tiles"; from: Pt; copy: boolean }
    | { t: "paint"; before: Map<number, [number, number]>; last?: Pt }
    | { t: "box"; from: Pt }
    | null
  >(null);

  async function load(keepView = true, props = true) {
    error = null;
    const seq = ++loadSeq;
    try {
      const next = await invoke<ZoneMap>("zone_map", { zone: current });
      if (seq !== loadSeq) return;
      terrain = next.terrain;
      flags = next.flags;
      map = next;
      tick++;
      const keep = picked;
      picked = keep ? (map.events.find((e) => e.kind === keep.kind && e.index === keep.index) ?? null) : null;
      edits = {};
      if (!keepView) requestAnimationFrame(fit);
      loadScripts();
      if (props) loadProps();
    } catch (e) {
      if (seq === loadSeq) error = String(e);
    }
  }

  async function loadProps() {
    const zone = current;
    try {
      const list = await invoke<Prop[]>("props", { zone });
      const models = await invoke<number[]>("prop_models", { zone });
      const names = await invoke<[number, string][]>("prop_model_names", { zone }).catch(() => []);
      if (zone !== current) return;
      placed = list;
      propModels = models;
      modelNames = Object.fromEntries(names);
      if (newModel === null || !propModels.includes(newModel)) newModel = propModels[0] ?? null;
      loadPropInfo([...list.map((q) => q.model), ...models]);
    } catch {
      placed = [];
    }
  }

  // The names of the models for the lists and panels, by model id.
  const objectLabels = $derived.by(() => {
    const files = Object.entries(modelNames);
    const names = objectNames(files.map(([, file]) => file));
    return Object.fromEntries(files.map(([id, file], i) => [id, names[i] === file ? "" : names[i]]));
  });
  const objectName = (model: number) => objectLabels[model] || `Object ${model}`;

  // Snaps to half tiles: models sit on tile centres or tile corners.
  const snap = (v: number) => Math.round(v * 2) / 2;

  async function saveProp(pr: Prop, x: number, z: number, y: number, rot: number, before?: Prop) {
    busy = true;
    try {
      const was = before ?? { ...pr };
      const [chunk, index] = await invoke<[number, number]>("set_prop", { zone: current, prop: was, x, z, y, rot });
      undo = [...undo.slice(-99), { t: "prop", chunk, index, x: was.x, z: was.z, y: was.y, rot: was.rot }];
      play("select");
      onSaved();
      renderStamp++;
      await loadProps();
      pickedProp = placed.find((q) => q.chunk === chunk && q.index === index) ?? null;
    } catch (err) {
      error = String(err);
      await loadProps();
    } finally {
      busy = false;
    }
  }

  async function addProp(p: Pt) {
    if (newModel === null) return;
    busy = true;
    try {
      const [chunk, index] = await invoke<[number, number]>("add_prop", {
        zone: current,
        model: newModel,
        x: p.x + 0.5,
        z: p.z + 0.5,
        y: 0,
        rot: 0,
      });
      undo = [...undo.slice(-99), { t: "addProp", chunk, index }];
      play("decide");
      adding = null;
      onSaved();
      renderStamp++;
      await loadProps();
      pickedProp = placed.find((q) => q.chunk === chunk && q.index === index) ?? null;
      picked = null;
    } catch (err) {
      error = String(err);
    } finally {
      busy = false;
    }
  }

  async function copyProp(pr: Prop) {
    busy = true;
    try {
      const [chunk, index] = await invoke<[number, number]>("add_prop", {
        zone: current,
        model: pr.model,
        x: pr.x + 1,
        z: pr.z,
        y: pr.y,
        rot: pr.rot,
      });
      undo = [...undo.slice(-99), { t: "addProp", chunk, index }];
      play("decide");
      onSaved();
      renderStamp++;
      await loadProps();
      pickedProp = placed.find((q) => q.chunk === chunk && q.index === index) ?? null;
    } catch (err) {
      error = String(err);
    } finally {
      busy = false;
    }
  }

  async function removeProp(pr: Prop) {
    busy = true;
    try {
      const record = await invoke<number[]>("prop_record", { chunk: pr.chunk, index: pr.index });
      await invoke("remove_prop", { chunk: pr.chunk, index: pr.index });
      undo = [...undo.slice(-99), { t: "delProp", chunk: pr.chunk, index: pr.index, record }];
      play("cancel");
      pickedProp = null;
      onSaved();
      renderStamp++;
      await loadProps();
    } catch (err) {
      error = String(err);
    } finally {
      busy = false;
    }
  }

  function onPropDown(pr: Prop, e: PointerEvent) {
    if (e.button !== 0 || space || adding || tool !== "select") return;
    e.stopPropagation();
    pickedProp = pr;
    picked = null;
    sel = null;
    play("select");
    if (readOnly) return;
    const r = stage!.getBoundingClientRect();
    const wx = (e.clientX - r.left - pan.x) / scale;
    const wz = (e.clientY - r.top - pan.y) / scale;
    drag = { t: "prop", pr, before: { ...pr }, ox: wx - pr.x, oz: wz - pr.z };
    stage!.setPointerCapture(e.pointerId);
  }

  async function loadScripts() {
    const zone = current;
    try {
      const list = await invoke<EventScript[]>("event_scripts", { zone });
      if (zone === current) scripts = list;
      const at = await invoke<[number, number, number] | null>("locate_script", { zone, id: 1 });
      if (!at) return;
      const names = await invoke<Record<"people" | "flags" | "looks", { number: number; name: string }[]>>("script_names", { file: at[0] });
      if (zone !== current) return;
      peopleNames = new Map(names.people.map((n) => [n.number, n.name]));
      flagNames = new Map(names.flags.map((n) => [n.number, n.name]));
      lookNames = new Map(names.looks.map((n) => [n.number, n.name]));
    } catch {
      scripts = [];
    }
  }

  // Text in the editor's form: readable tokens ([Player], [Item 1], [Wait])
  // and real line breaks, instead of game codes and "\n" escapes.
  const toEdit = toEditText;
  const fromEdit = fromEditText;

  async function saveLine(m: MessageRef) {
    const key = `${m.bank}:${m.id}`;
    const text = lines[key];
    if (text === undefined) return;
    busy = true;
    try {
      const strings = await textBank(3, m.bank);
      strings[m.id] = fromEdit(text);
      await saveTextBank(3, m.bank, strings);
      delete lines[key];
      play("save");
      onSaved();
      await loadScripts();
    } catch (err) {
      error = String(err);
      play("cancel");
    } finally {
      busy = false;
    }
  }

  onMount(() => {
    loadIcons();
    load(false);
    tableEntries("trainers").then((t) => (trainers = t)).catch(() => {});
    tableEntries("items").then((t) => (items = t)).catch(() => {});
    tableEntries("species").then((t) => (species = t)).catch(() => {});
    invoke<ZoneInfo[]>("zones").then((z) => (allZones = z)).catch(() => {});
    invoke<Record<number, string>>("script_titles").then((t) => (scriptTitles = t)).catch(() => {});
    once("objsprites", () => invoke<({ frames: number } | null)[]>("object_sprites"))
      .then((t) => (objTex = t))
      .catch(() => {});
    sounds()
      .then((s) => {
        allSounds = s;
        music = s.filter((x) => x.group === "music");
      })
      .catch(() => {});
    return () => audio?.pause();
  });

  // The whole map in view, centred.
  function fit() {
    if (!stage || !map) return;
    const w = stage.clientWidth - 32;
    const h = stage.clientHeight - 32;
    scale = Math.max(minScale(), Math.min(32, Math.floor(Math.min(w / map.width, h / map.height))));
    setPan((stage.clientWidth - map.width * scale) / 2, (stage.clientHeight - map.height * scale) / 2);
  }

  // Zooming out stops when the map takes 80% of the view.
  function minScale(): number {
    if (!stage || !map) return 1;
    return Math.max(1, Math.min(stage.clientWidth / map.width, stage.clientHeight / map.height) * 0.8);
  }

  // Panning stops 20% of the view past each edge of the map.
  function setPan(x: number, y: number) {
    if (!stage || !map) return void (pan = { x, y });
    const clamp = (v: number, view: number, size: number) => {
      const margin = view * 0.2;
      let lo = view - margin - size;
      let hi = margin;
      if (lo > hi) {
        const mid = (view - size) / 2;
        [lo, hi] = [mid - margin, mid + margin];
      }
      return Math.max(lo, Math.min(hi, v));
    };
    pan = {
      x: clamp(x, stage.clientWidth, map.width * scale),
      y: clamp(y, stage.clientHeight, map.height * scale),
    };
  }

  function zoomAt(next: number, cx: number, cy: number) {
    next = Math.max(minScale(), Math.min(48, next));
    const wx = (cx - pan.x) / scale;
    const wy = (cy - pan.y) / scale;
    scale = next;
    setPan(cx - wx * next, cy - wy * next);
  }

  // Added by hand so it can stop the page scroll and zoom.
  $effect(() => {
    if (!stage) return;
    const el = stage;
    el.addEventListener("wheel", onWheel, { passive: false });
    return () => el.removeEventListener("wheel", onWheel);
  });

  function onWheel(e: WheelEvent) {
    e.preventDefault();
    const r = stage!.getBoundingClientRect();
    if (e.ctrlKey || e.metaKey) {
      const step = Math.max(1, Math.round(scale * 0.15));
      zoomAt(scale + (e.deltaY < 0 ? step : -step), e.clientX - r.left, e.clientY - r.top);
    } else if (e.shiftKey) {
      setPan(pan.x - e.deltaY, pan.y);
    } else {
      setPan(pan.x - e.deltaX, pan.y - e.deltaY);
    }
  }

  // Tiles: one pixel each, scaled up by CSS.
  $effect(() => {
    void tick;
    if (!canvas || !map) return;
    const ctx = canvas.getContext("2d")!;
    const img = ctx.createImageData(map.width, map.height);
    const cache = new Map<number, [number, number, number]>();
    for (let i = 0; i < terrain.length; i++) {
      const t = terrain[i];
      if (t < 0) continue;
      const key = t * 0x10000 + flags[i];
      let c = cache.get(key);
      if (!c) cache.set(key, (c = tileRgb(t, flags[i])));
      img.data.set([c[0], c[1], c[2], 255], i * 4);
    }
    ctx.putImageData(img, 0, 0);
  });

  // The tile kinds this map uses, most common first.
  // The order stays put while a stroke is painted, so the list does not jump.
  let paletteCache: { terrain: number; flags: number; count: number }[] | null = null;
  const palette = $derived.by(() => {
    void tick;
    if (drag?.t === "paint" && paletteCache) return paletteCache;
    const counts = new Map<number, number>();
    for (let i = 0; i < terrain.length; i++) {
      if (terrain[i] < 0) continue;
      const key = terrain[i] * 0x10000 + flags[i];
      counts.set(key, (counts.get(key) ?? 0) + 1);
    }
    return (paletteCache = [...counts]
      .map(([key, count]) => ({ terrain: Math.floor(key / 0x10000), flags: key % 0x10000, count }))
      .sort((a, b) => b.count - a.count));
  });

  function at(e: PointerEvent | MouseEvent): Pt {
    const r = stage!.getBoundingClientRect();
    return { x: Math.floor((e.clientX - r.left - pan.x) / scale), z: Math.floor((e.clientY - r.top - pan.y) / scale) };
  }
  const inside = (p: Pt) => !!map && p.x >= 0 && p.z >= 0 && p.x < map.width && p.z < map.height;
  const inRect = (p: Pt, r: Rect | null) => !!r && p.x >= r.x && p.z >= r.z && p.x < r.x + r.w && p.z < r.z + r.h;
  const clampPt = (p: Pt): Pt => ({
    x: Math.max(0, Math.min(map!.width - 1, p.x)),
    z: Math.max(0, Math.min(map!.height - 1, p.z)),
  });
  const rectOf = (a: Pt, b: Pt): Rect => ({
    x: Math.min(a.x, b.x),
    z: Math.min(a.z, b.z),
    w: Math.abs(a.x - b.x) + 1,
    h: Math.abs(a.z - b.z) + 1,
  });

  // ---- pointer on the map ----

  function onDown(e: PointerEvent) {
    if (!map) return;
    const target = e.currentTarget as HTMLElement;
    if (e.button === 1 || (e.button === 0 && space)) {
      e.preventDefault();
      drag = { t: "pan", px: e.clientX, py: e.clientY, x: pan.x, y: pan.y };
      target.setPointerCapture(e.pointerId);
      return;
    }
    const p = at(e);
    if (e.button === 2) {
      // Painting: right click picks the tile. Otherwise the menu opens.
      if (tool !== "select" && inside(p) && terrain[p.z * map.width + p.x] >= 0) {
        const i = p.z * map.width + p.x;
        brush = { terrain: terrain[i], flags: flags[i] };
        play("select");
      }
      return;
    }
    if (e.button !== 0) return;
    // A click off the map clears every selection.
    if (!inside(p)) {
      picked = null;
      pickedProp = null;
      sel = null;
      return;
    }
    if (pickGround) {
      pickGround(p);
      pickGround = null;
      return;
    }
    if (adding) {
      if (!readOnly) {
        if (adding === "prop") addProp(p);
        else addEvent(adding, p);
      }
      return;
    }
    const i = p.z * map.width + p.x;
    switch (tool) {
      case "select":
        picked = null;
        pickedProp = null;
        if (inRect(p, sel) && !readOnly) {
          drag = { t: "tiles", from: p, copy: e.altKey };
          moving = { x: 0, z: 0 };
        } else {
          sel = { x: p.x, z: p.z, w: 1, h: 1 };
          drag = { t: "marquee", from: p };
        }
        break;
      case "pick":
        if (terrain[i] >= 0) brush = { terrain: terrain[i], flags: flags[i] };
        tool = "paint";
        play("select");
        return;
      case "fill":
        if (readOnly || terrain[i] < 0) return;
        drag = { t: "paint", before: new Map() };
        flood(p);
        finishPaint();
        return;
      case "box":
        if (readOnly) return;
        drag = { t: "box", from: p };
        boxing = rectOf(p, p);
        break;
      case "paint":
        if (readOnly) return;
        drag = { t: "paint", before: new Map(), last: p };
        touch(i);
        break;
    }
    target.setPointerCapture(e.pointerId);
  }

  function onMove(e: PointerEvent) {
    const r = stage!.getBoundingClientRect();
    mouse = { x: e.clientX - r.left, y: e.clientY - r.top };
    const p = at(e);
    const h = inside(p) ? p : null;
    if (h?.x !== hover?.x || h?.z !== hover?.z) hover = h;
    if (!drag || !map) return;
    switch (drag.t) {
      case "pan":
        setPan(drag.x + e.clientX - drag.px, drag.y + e.clientY - drag.py);
        break;
      case "event": {
        const ev = drag.ev;
        ev.x = Math.max(0, Math.min(map.width - ev.w, p.x - drag.ox));
        ev.z = Math.max(0, Math.min(map.height - ev.h, p.z - drag.oz));
        break;
      }
      case "prop": {
        const r = stage!.getBoundingClientRect();
        drag.pr.x = snap((e.clientX - r.left - pan.x) / scale - drag.ox);
        drag.pr.z = snap((e.clientY - r.top - pan.y) / scale - drag.oz);
        break;
      }
      case "size":
        drag.ev.w = Math.max(1, p.x - drag.ev.x + 1);
        drag.ev.h = Math.max(1, p.z - drag.ev.z + 1);
        break;
      case "marquee":
        sel = rectOf(drag.from, clampPt(p));
        break;
      case "tiles":
        moving = { x: p.x - drag.from.x, z: p.z - drag.from.z };
        break;
      case "paint": {
        // Fill the gap when the pointer jumps several tiles.
        const from = drag.last ?? p;
        const n = Math.max(Math.abs(p.x - from.x), Math.abs(p.z - from.z));
        for (let s = 1; s <= n; s++) {
          const q = { x: Math.round(from.x + ((p.x - from.x) * s) / n), z: Math.round(from.z + ((p.z - from.z) * s) / n) };
          if (inside(q)) touch(q.z * map.width + q.x);
        }
        if (n === 0 && inside(p)) touch(p.z * map.width + p.x);
        drag.last = p;
        break;
      }
      case "box":
        boxing = rectOf(drag.from, clampPt(p));
        break;
    }
  }

  async function onUp() {
    const d = drag;
    if (!d || !map) return;
    if (d.t === "paint") return finishPaint();
    drag = null;
    switch (d.t) {
      case "event":
        if (d.ev.x !== d.x0 || d.ev.z !== d.z0) await moveEvent(d.ev, d.x0, d.z0);
        break;
      case "prop":
        if (d.pr.x !== d.before.x || d.pr.z !== d.before.z) await saveProp(d.pr, d.pr.x, d.pr.z, d.pr.y, d.pr.rot, d.before);
        break;
      case "size":
        await save(d.ev, { sizeX: d.ev.w, sizeZ: d.ev.h }, false);
        break;
      case "marquee":
        if (sel && sel.w * sel.h > 1) play("select");
        break;
      case "tiles": {
        const m = moving;
        moving = null;
        if (m && (m.x || m.z)) await moveTiles(m, d.copy);
        break;
      }
      case "box":
        if (boxing) {
          const b = boxing;
          boxing = null;
          drag = { t: "paint", before: new Map() };
          for (let z = b.z; z < b.z + b.h; z++) for (let x = b.x; x < b.x + b.w; x++) touch(z * map.width + x);
          finishPaint();
        }
        break;
    }
  }

  // ---- tiles ----

  function touch(i: number) {
    if (drag?.t !== "paint" || terrain[i] < 0) return;
    if (terrain[i] === brush.terrain && flags[i] === brush.flags) return;
    if (!drag.before.has(i)) drag.before.set(i, [terrain[i], flags[i]]);
    terrain[i] = brush.terrain;
    flags[i] = brush.flags;
    bump();
  }

  function flood(p: Pt) {
    const w = map!.width;
    const start = p.z * w + p.x;
    const from = [terrain[start], flags[start]];
    if (from[0] === brush.terrain && from[1] === brush.flags) return;
    const seen = new Set([start]);
    const todo = [start];
    while (todo.length) {
      const i = todo.pop()!;
      touch(i);
      const x = i % w;
      for (const j of [i - w, i + w, x > 0 ? i - 1 : -1, x < w - 1 ? i + 1 : -1]) {
        if (j < 0 || j >= terrain.length || seen.has(j)) continue;
        if (terrain[j] !== from[0] || flags[j] !== from[1]) continue;
        seen.add(j);
        todo.push(j);
      }
    }
  }

  function finishPaint() {
    const d = drag;
    drag = null;
    if (d?.t !== "paint" || !d.before.size || !map) return;
    const w = map.width;
    const before: TileWrite[] = [...d.before].map(([i, [t, f]]) => [i % w, Math.floor(i / w), t, f]);
    const after: TileWrite[] = [...d.before.keys()].map((i) => [i % w, Math.floor(i / w), terrain[i], flags[i]]);
    writeTiles(after, before);
  }

  // Writes tiles already changed on screen; `before` makes the undo step.
  // `moves` are events carried along: their old places go in the same step.
  async function writeTiles(after: TileWrite[], before: TileWrite[] | null, moves?: [Kind, number, number, number][]) {
    if (before) undo = [...undo.slice(-99), { t: "tiles", before, moves }];
    try {
      await invoke("write_tiles", { zone: current, tiles: after });
      if (moves?.length) {
        const now = moves.map(([kind, index]) => {
          const ev = map!.events.find((e) => e.kind === kind && e.index === index)!;
          return [kind, index, ev.x, ev.z];
        });
        await invoke("move_events", { zone: current, moves: now });
        stale = true;
      }
      play("select");
      onSaved();
    } catch (err) {
      error = String(err);
      await load();
    }
  }

  // After the ground panel changed the map's model and tiles.
  async function groundChanged(before: Before[]) {
    undo = [...undo.slice(-99), { t: "ground", before }];
    renderStamp++;
    await load();
    play("save");
    onSaved();
  }

  async function texturesChanged(before: number[]) {
    undo = [...undo.slice(-99), { t: "textures", before }];
    renderStamp++;
    play("save");
    onSaved();
  }

  function setLocal(writes: TileWrite[]): TileWrite[] {
    const w = map!.width;
    const before: TileWrite[] = [];
    for (const [x, z, t, f] of writes) {
      const i = z * w + x;
      if (terrain[i] < 0) continue;
      before.push([x, z, terrain[i], flags[i]]);
      terrain[i] = t;
      flags[i] = f;
    }
    bump();
    return before;
  }

  // Moves (or copies) the selected tiles and the things on them; the
  // ground left behind takes the paint tile.
  async function moveTiles(d: Pt, copy: boolean) {
    if (!sel || !map) return;
    const w = map.width;
    const src = sel;
    const dst = { ...src, x: src.x + d.x, z: src.z + d.z };
    const writes = new Map<number, TileWrite>();
    if (!copy)
      for (let z = src.z; z < src.z + src.h; z++)
        for (let x = src.x; x < src.x + src.w; x++) writes.set(z * w + x, [x, z, brush.terrain, brush.flags]);
    for (let z = 0; z < src.h; z++)
      for (let x = 0; x < src.w; x++) {
        const [sx, sz, tx, tz] = [src.x + x, src.z + z, dst.x + x, dst.z + z];
        if (!inside({ x: tx, z: tz })) continue;
        const i = sz * w + sx;
        if (terrain[i] < 0) continue;
        writes.set(tz * w + tx, [tx, tz, terrain[i], flags[i]]);
      }
    const list = [...writes.values()];
    const before = setLocal(list);
    sel = dst;
    const moves: [Kind, number, number, number][] = [];
    if (!copy)
      for (const ev of map.events.filter((e) => inRect(e, src))) {
        moves.push([ev.kind, ev.index, ev.x, ev.z]);
        ev.x = Math.max(0, Math.min(map.width - 1, ev.x + d.x));
        ev.z = Math.max(0, Math.min(map.height - 1, ev.z + d.z));
      }
    await writeTiles(list, before, moves);
  }

  function selTiles(f: (i: number, x: number, z: number) => TileWrite | null): TileWrite[] {
    const list: TileWrite[] = [];
    if (!sel || !map) return list;
    for (let z = sel.z; z < sel.z + sel.h; z++)
      for (let x = sel.x; x < sel.x + sel.w; x++) {
        const i = z * map.width + x;
        if (terrain[i] < 0) continue;
        const w = f(i, x, z);
        if (w) list.push(w);
      }
    return list;
  }

  function applySelection(f: (i: number, x: number, z: number) => TileWrite | null) {
    if (readOnly) return;
    const list = selTiles(f);
    if (!list.length) return;
    const before = setLocal(list);
    writeTiles(list, before);
  }

  // The kinds in the selection, for its summary.
  const selKinds = $derived.by(() => {
    void tick;
    if (!sel || !map) return [] as { terrain: number; count: number }[];
    const counts = new Map<number, number>();
    for (let z = sel.z; z < sel.z + sel.h; z++)
      for (let x = sel.x; x < sel.x + sel.w; x++) {
        const t = terrain[z * map.width + x];
        if (t >= 0) counts.set(t, (counts.get(t) ?? 0) + 1);
      }
    return [...counts].map(([terrain, count]) => ({ terrain, count })).sort((a, b) => b.count - a.count);
  });

  // ---- events ----

  function onEventDown(ev: MapEvent, e: PointerEvent) {
    if (e.button !== 0 || space || adding || tool !== "select") return;
    e.stopPropagation();
    picked = ev;
    pickedProp = null;
    sel = null;
    edits = {};
    play("select");
    if (readOnly) return;
    const p = at(e);
    drag = { t: "event", ev, x0: ev.x, z0: ev.z, ox: p.x - ev.x, oz: p.z - ev.z };
    stage!.setPointerCapture(e.pointerId);
  }

  function onSizeDown(ev: MapEvent, e: PointerEvent) {
    if (e.button !== 0 || readOnly) return;
    e.stopPropagation();
    drag = { t: "size", ev };
    stage!.setPointerCapture(e.pointerId);
  }

  async function moveEvent(ev: MapEvent, x0: number, z0: number) {
    try {
      await invoke("move_event", { zone: current, kind: ev.kind, index: ev.index, x: ev.x, z: ev.z });
      undo = [...undo.slice(-99), { t: "move", kind: ev.kind, index: ev.index, x: x0, z: z0 }];
      play("select");
      onSaved();
      stale = true;
    } catch (err) {
      error = String(err);
      await load();
    }
  }
  // Event values (positions) are re-read only when the Values tab needs them.
  let stale = $state(false);
  $effect(() => {
    if (stale && ptab === "values" && picked) {
      stale = false;
      refreshValues();
    }
  });

  // Re-reads the event values after a change without touching the view.
  async function refreshValues() {
    try {
      const next = await invoke<ZoneMap>("zone_map", { zone: current });
      if (!map) return;
      for (const ev of map.events) {
        const n = next.events.find((e) => e.kind === ev.kind && e.index === ev.index);
        if (n) {
          ev.values = n.values;
          ev.trainer = n.trainer;
          ev.toZone = n.toZone;
        }
      }
    } catch {
      // The next full load picks it up.
    }
  }

  async function addEvent(what: Add, p: Pt) {
    busy = true;
    const kind: Kind = what === "item" ? "bg" : (what as Kind);
    try {
      // A hidden item needs a pick-up script of its own.
      const script = what === "item" ? await invoke<number | null>("free_hidden_script") : null;
      if (what === "item" && script === null) {
        error = NO_HIDDEN_ROOM;
        play("cancel");
        adding = null;
        return;
      }
      const index = await invoke<number>("add_event", { zone: current, kind, x: p.x, z: p.z });
      if (what === "item") await invoke("save_event", { zone: current, kind, index, values: { type: 2, scriptId: script } });
      if (what === "bg") await invoke("save_event", { zone: current, kind, index, values: { type: 0 } });
      undo = [...undo.slice(-99), { t: "add", kind, index }];
      play("decide");
      adding = null;
      await load();
      picked = map!.events.find((ev) => ev.kind === kind && ev.index === index) ?? null;
      onSaved();
    } catch (err) {
      error = String(err);
    } finally {
      busy = false;
    }
  }

  async function duplicate(ev: { kind: string; index: number; x: number; z: number }, p?: Pt, from = current) {
    if (readOnly || !map) return;
    busy = true;
    try {
      const to = p ?? { x: Math.min(map.width - 1, ev.x + 1), z: ev.z };
      const index = await invoke<number>("copy_event", { from, zone: current, kind: ev.kind, index: ev.index, x: to.x, z: to.z });
      undo = [...undo.slice(-99), { t: "add", kind: ev.kind as Kind, index }];
      play("decide");
      if (from !== current && ev.kind !== "warp") toast("Check its script: it may name characters of the other map.");
      await load();
      picked = map!.events.find((e) => e.kind === ev.kind && e.index === index) ?? null;
      onSaved();
    } catch (err) {
      error = String(err);
    } finally {
      busy = false;
    }
  }

  async function save(ev: MapEvent, values: Record<string, number>, reload = true) {
    busy = true;
    try {
      await invoke("save_event", { zone: current, kind: ev.kind, index: ev.index, values });
      play("save");
      onSaved();
      if (reload) await load(true, false);
      else await refreshValues();
    } catch (err) {
      error = String(err);
      play("cancel");
      await load();
    } finally {
      busy = false;
    }
  }

  // The script editor, over the map: on one event's script, or on the map's
  // own file.
  let scriptOpen = $state<{ file: number; script: number | null; title: string; kind: Kind | null; index: number } | null>(null);
  async function locate(id: number, title: string, kind: Kind | null, index: number) {
    const at = await invoke<[number, number, number] | null>("locate_script", { zone: current, id });
    if (at) scriptOpen = { file: at[0], script: at[2] + 1, title, kind, index };
  }
  const scriptTitle = (ev: MapEvent) => `${map?.zone.name ?? ""}: ${eventLabel(ev)}`;
  async function editScript(ev: MapEvent) {
    try {
      let id = itemScript(ev);
      if (id === 0) {
        const s = STARTS[ev.kind];
        const bank = allZones.find((z) => z.id === current)?.textBank;
        if (readOnly || !s || bank === undefined) return;
        const strings = await textBank(3, bank);
        await saveTextBank(3, bank, [...strings, s.message]);
        const made = await invoke<NewScript>("add_script", { zone: current, text: s.text.replace("#", String(strings.length)) });
        id = made.id;
        await save(ev, { [ev.kind === "npc" ? "eventId" : "scriptId"]: id });
      }
      await locate(id, scriptTitle(ev), ev.kind, ev.index);
      if (scriptOpen) play("decide");
    } catch (err) {
      error = String(err);
      play("cancel");
    }
  }
  async function zoneScripts() {
    play("decide");
    await locate(1, map?.zone.name ?? "", null, 0);
    if (scriptOpen) scriptOpen.script = null;
  }
  // Gives an event a copy of its script in the map's own file.
  async function ownScript() {
    const ev = map?.events.find((e) => e.kind === scriptOpen?.kind && e.index === scriptOpen?.index);
    if (!ev) return;
    busy = true;
    try {
      const made = await invoke<NewScript>("copy_script", { zone: current, id: itemScript(ev) });
      // A trainer's script id names the trainer: with another one, nothing
      // may look for the trainer any more.
      const values = { [ev.kind === "npc" ? "eventId" : "scriptId"]: made.id, ...(made.trainer !== null ? { eventType: 0 } : {}) };
      const title = scriptTitle(ev);
      await save(ev, values);
      await locate(made.id, title, ev.kind, ev.index);
      if (made.trainer !== null) toast("The battle now starts only when the player talks to this trainer.");
      else if (made.loose > 0) toast(`${made.loose} messages are chosen while playing. They now come from this map's text.`);
    } catch (err) {
      error = String(err);
      play("cancel");
    } finally {
      busy = false;
    }
  }

  const NO_HIDDEN_ROOM = "All 177 hidden item places of the game are in use. Change an existing hidden item instead.";

  // Makes an item ball or a hidden item give another item or amount. The
  // item is stored in the script the event runs.
  async function setItem(ev: MapEvent, item: number, count?: number) {
    busy = true;
    try {
      await invoke("set_event_item", { scriptId: itemScript(ev), item, count: count ?? null });
      play("save");
      onSaved();
      await loadScripts();
    } catch (err) {
      error = String(err);
      play("cancel");
    } finally {
      busy = false;
    }
  }

  // Sign, something to check, or hidden item. A hidden item takes a script
  // of the hidden item range; a sign gives it up.
  async function setSignKind(ev: MapEvent, type: number) {
    if (type === 2 && !itemOf(ev)) {
      const script = await invoke<number | null>("free_hidden_script");
      if (script === null) {
        error = NO_HIDDEN_ROOM;
        play("cancel");
        await load();
        return;
      }
      await save(ev, { type, scriptId: script });
    } else if (type !== 2 && isItem(ev)) {
      await save(ev, { type, scriptId: 0 });
    } else {
      await save(ev, { type });
    }
  }

  async function setTrainer(ev: MapEvent, trainer: number | null) {
    busy = true;
    try {
      await invoke("set_trainer", { zone: current, index: ev.index, trainer });
      play("save");
      onSaved();
      await load(true, false);
    } catch (err) {
      error = String(err);
    } finally {
      busy = false;
    }
  }

  async function remove(ev: MapEvent) {
    busy = true;
    try {
      const record = await invoke<number[]>("event_record", { zone: current, kind: ev.kind, index: ev.index });
      await invoke("remove_event", { zone: current, kind: ev.kind, index: ev.index });
      undo = [...undo.slice(-99), { t: "delEvent", kind: ev.kind, index: ev.index, record }];
      play("cancel");
      picked = null;
      await load();
      onSaved();
    } catch (err) {
      error = String(err);
    } finally {
      busy = false;
    }
  }

  async function undoStep() {
    const step = undo.at(-1);
    if (!step || readOnly || !map) return;
    undo = undo.slice(0, -1);
    try {
      if (step.t === "tiles") {
        setLocal(step.before);
        await invoke("write_tiles", { zone: current, tiles: step.before });
        if (step.moves?.length) {
          for (const [kind, index, x, z] of step.moves) {
            const ev = map.events.find((e) => e.kind === kind && e.index === index);
            if (ev) [ev.x, ev.z] = [x, z];
          }
          await invoke("move_events", { zone: current, moves: step.moves });
          stale = true;
        }
      } else if (step.t === "ground") {
        await invoke("terrain_restore", { before: step.before });
        renderStamp++;
        await load();
      } else if (step.t === "textures") {
        await invoke("terrain_set_tilesets", { zone: current, sets: step.before });
        renderStamp++;
      } else if (step.t === "delEvent") {
        await invoke("insert_event", { zone: current, kind: step.kind, index: step.index, record: step.record });
        await load();
        picked = map?.events.find((e) => e.kind === step.kind && e.index === step.index) ?? null;
      } else if (step.t === "delProp") {
        await invoke("insert_prop", { chunk: step.chunk, index: step.index, record: step.record });
        renderStamp++;
        await loadProps();
        pickedProp = placed.find((q) => q.chunk === step.chunk && q.index === step.index) ?? null;
      } else if (step.t === "addProp") {
        await invoke("remove_prop", { chunk: step.chunk, index: step.index });
        pickedProp = null;
        renderStamp++;
        await loadProps();
      } else if (step.t === "prop") {
        const pr = placed.find((q) => q.chunk === step.chunk && q.index === step.index);
        if (pr) {
          const [chunk, index] = await invoke<[number, number]>("set_prop", {
            zone: current,
            prop: pr,
            x: step.x,
            z: step.z,
            y: step.y,
            rot: step.rot,
          });
          renderStamp++;
          await loadProps();
          if (pickedProp) pickedProp = placed.find((q) => q.chunk === chunk && q.index === index) ?? null;
        }
      } else if (step.t === "move") {
        const ev = map.events.find((e) => e.kind === step.kind && e.index === step.index);
        if (ev) {
          ev.x = step.x;
          ev.z = step.z;
        }
        await invoke("move_event", { zone: current, kind: step.kind, index: step.index, x: step.x, z: step.z });
        stale = true;
      } else {
        await invoke("remove_event", { zone: current, kind: step.kind, index: step.index });
        if (picked?.kind === step.kind && picked.index === step.index) picked = null;
        await load();
      }
      play("cancel");
      onSaved();
    } catch (err) {
      error = String(err);
      await load();
    }
  }

  // ---- zone ----

  async function saveMusic(season: number, seq: number) {
    if (!map) return;
    const next = [...map.zone.music];
    next[season] = seq;
    try {
      await invoke("set_music", { zone: current, music: next });
      map.zone.music = next;
      if (playing === season) toggleMusic(season);
      play("save");
      onSaved();
    } catch (err) {
      error = String(err);
    }
  }

  function toggleMusic(season: number) {
    audio?.pause();
    audio = null;
    playingSeq = null;
    if (playing === season || !map) {
      playing = null;
      return;
    }
    playing = season;
    const a = new Audio(asset(`sound/${map.zone.music[season]}?seconds=60`));
    a.onended = () => {
      if (audio === a) playing = null;
    };
    audio = a;
    a.play().catch(() => (playing = null));
  }

  // Plays one sound sequence of the game (a sound, jingle or music).
  function toggleSeq(seq: number) {
    audio?.pause();
    audio = null;
    playing = null;
    if (playingSeq === seq) {
      playingSeq = null;
      return;
    }
    playingSeq = seq;
    const a = new Audio(asset(`sound/${seq}?seconds=30`));
    a.onended = () => {
      if (audio === a) playingSeq = null;
    };
    audio = a;
    a.play().catch(() => (playingSeq = null));
  }

  function switchZone(id: number) {
    play("select");
    current = id;
    map = null;
    picked = null;
    pickedProp = null;
    placed = [];
    scripts = [];
    adding = null;
    drag = null;
    moving = null;
    boxing = null;
    hover = null;
    hoverEvent = null;
    sel = null;
    pickGround = null;
    stale = false;
    ptab = home();
    undo = [];
    renderOk = true;
    audio?.pause();
    playing = null;
    playingSeq = null;
    load(false);
  }

  // ---- keys ----

  function onKey(e: KeyboardEvent) {
    // The script editor over the map has its own keys.
    if (scriptOpen) return;
    // Letting go of space always ends panning, wherever the focus is.
    if (e.type === "keyup" && e.key === " ") space = false;
    if ((e.target as HTMLElement).closest("input, select, textarea, [contenteditable], .monaco-editor")) return;
    if (e.key === " ") {
      space = e.type === "keydown";
      e.preventDefault();
      return;
    }
    if (e.type !== "keydown" || !map) return;
    const mod = e.ctrlKey || e.metaKey;
    const k = e.key.toLowerCase();
    if (mod && k === "z") {
      e.preventDefault();
      undoStep();
      return;
    }
    if (mod && k === "a") {
      e.preventDefault();
      tool = "select";
      picked = null;
      sel = { x: 0, z: 0, w: map.width, h: map.height };
      return;
    }
    if (mod && k === "c") {
      if (picked) eventClip = { zone: current, ev: picked };
      else if (sel) {
        const cells: [number, number][] = [];
        for (let z = sel.z; z < sel.z + sel.h; z++)
          for (let x = sel.x; x < sel.x + sel.w; x++) cells.push([terrain[z * map.width + x], flags[z * map.width + x]]);
        clip = { w: sel.w, h: sel.h, cells };
        eventClip = null;
      }
      play("select");
      return;
    }
    if (mod && k === "v" && hover && !readOnly) {
      const h = hover;
      if (eventClip) duplicate(eventClip.ev, h, eventClip.zone);
      else if (clip) {
        const c = clip;
        const list: TileWrite[] = [];
        c.cells.forEach(([t, f], i) => {
          const p = { x: h.x + (i % c.w), z: h.z + Math.floor(i / c.w) };
          if (t >= 0 && inside(p)) list.push([p.x, p.z, t, f]);
        });
        const before = setLocal(list);
        sel = { x: h.x, z: h.z, w: c.w, h: c.h };
        writeTiles(list, before);
      }
      return;
    }
    if (mod && k === "d" && picked) {
      e.preventDefault();
      duplicate(picked);
      return;
    }
    if (mod || e.altKey) return;
    if (e.key === "Escape") {
      spritePicker = false;
      if (pickGround) {
        pickGround = null;
        return;
      }
      pickedProp = null;
      picked = null;
      sel = null;
      adding = null;
      return;
    }
    if (e.key === "Delete" && !readOnly) {
      if (pickedProp) removeProp(pickedProp);
      else if (picked) remove(picked);
      else if (sel) applySelection((_, x, z) => [x, z, brush.terrain, brush.flags]);
      return;
    }
    const t = TOOLS.find((x) => x[2].toLowerCase() === k);
    if (t) {
      tool = t[0];
      adding = null;
    } else if (k === "h") grid = !grid;
    else if (k === "f") fit();
  }

  // ---- labels ----

  const trainerName = (id: number) => trainers[id]?.name || `Trainer ${id}`;
  // What the scripts that every map can run do.
  let scriptTitles = $state.raw<Record<number, string>>({});
  const scriptName = (id: number) => {
    const kind = scriptKind(id);
    return kind.startsWith("Shared") && scriptTitles[id] ? `${kind}: ${scriptTitles[id]}` : kind;
  };
  const itemName = (id: number) => items[id]?.name || `Item ${id}`;

  // ---- interiors ----

  // Where the picked warp's arrival warp leads: the way back out. Only an
  // interior (a map with a grid of its own) can be copied for a door.
  let wayBack = $state<number | null>(null);
  let isInterior = $state(false);
  $effect(() => {
    const ev = picked;
    wayBack = null;
    isInterior = false;
    if (ev?.kind !== "warp" || ev.toZone === null) return;
    const [to, exit] = [ev.toZone, value(ev, "exitId")];
    invoke<ZoneMap>("zone_map", { zone: to })
      .then((m) => {
        if (picked !== ev) return;
        wayBack = m.events.find((e) => e.kind === "warp" && e.index === exit)?.toZone ?? null;
        isInterior = wayBack !== null && allZones[to]?.matrix !== allZones[current]?.matrix;
      })
      .catch(() => {});
  });

  // The maps of this place, with the ones added since the editor opened.
  const places = $derived([
    ...zones.filter((z) => !allZones.length || !allZones[z.id]?.unused).map((z) => ({ id: z.id, label: allZones[z.id]?.name ?? z.label })),
    ...allZones.filter((a) => a.added && !zones.some((z) => z.id === a.id) && a.place === allZones[zones[0]?.id]?.place).map((a) => ({ id: a.id, label: a.name })),
  ]);

  async function reloadZones() {
    allZones = await invoke<ZoneInfo[]>("zones");
    forget("zone-names");
  }

  async function ownInterior(ev: MapEvent) {
    busy = true;
    try {
      const made = await invoke<number>("own_interior", { zone: current, warp: ev.index });
      play("save");
      onSaved();
      await reloadZones();
      switchZone(made);
    } catch (err) {
      error = String(err);
    } finally {
      busy = false;
    }
  }

  async function renameMap(name: string) {
    try {
      await invoke("rename_map", { zone: current, name });
      play("save");
      onSaved();
      await reloadZones();
      await load(false);
    } catch (err) {
      error = String(err);
    }
  }

  // Back to the map its exit leads to.
  async function removeMap() {
    const out = map?.events.find((e) => e.kind === "warp")?.toZone ?? null;
    busy = true;
    try {
      await invoke("remove_map", { zone: current });
      play("cancel");
      onSaved();
      await reloadZones();
      if (out !== null) switchZone(out);
    } catch (err) {
      error = String(err);
    } finally {
      busy = false;
    }
  }
  const zoneName = (id: number) => {
    const z = allZones[id];
    return z ? z.name : `Map ${id}`;
  };
  // "Plays sound Select", "Plays music Pokecen", "Plays jingle Item".
  const soundText = (seq: number) => {
    const name = allSounds.find((s) => s.index === seq)?.name;
    return name ? soundLabel(name).text : `Plays sound ${seq}`;
  };
  const value = (ev: MapEvent, key: string) => ev.values.find((v) => v.key === key)?.value ?? 0;
  const isItem = (ev: MapEvent) => ev.kind === "bg" && value(ev, "type") === 2;
  // The Values tab: fields that show a name instead of a number.
  const NAMED: Record<Kind, string[]> = {
    npc: ["objCode", "moveCode", "eventType", "eventFlag", "eventId", "dirHeader", "posType", "posY"],
    bg: ["scriptId", "type", "dir", "posType"],
    warp: ["zoneId", "posType"],
    pos: ["scriptId", "checkType", "posType"],
  };
  const isNamed = (ev: MapEvent, v: Value) => !showNumbers && NAMED[ev.kind].includes(v.key);
  const CHECK_TYPES: [number, string][] = [
    [1, "You face up at it"],
    [2, "You face down at it"],
    [3, "You face left at it"],
    [4, "You face right at it"],
    [6, "You step on it"],
  ];
  // Plain labels for the fields of a person; the other kinds keep the labels
  // of the data table.
  const NPC_LABELS: Record<string, string> = {
    objId: "Number on this map",
    objCode: "Character",
    moveCode: "Movement",
    eventType: "Behavior",
    eventFlag: "Here until flag",
    eventId: "Script",
    dirHeader: "Facing",
    param0: "Extra value 1",
    param1: "Extra value 2",
    param2: "Extra value 3",
    moveLimitX: "Wander across (tiles)",
    moveLimitZ: "Wander down (tiles)",
    gridX: "Tile across",
    gridZ: "Tile down",
    posType: "Position",
  };
  const valueLabel = (ev: MapEvent, v: Value) =>
    ev.kind === "npc" ? (NPC_LABELS[v.key] ?? v.label) : v.key === "scriptId" ? (isItem(ev) ? "Hidden item script" : "Script") : v.label;
  // A choice list with the current value in it even when it has no name.
  const withCurrent = (list: [number, string][], cur: number, name: (n: number) => string): [number, string][] =>
    list.some(([n]) => n === cur) ? list : [...list, [cur, name(cur)]];
  // What an item ball or a hidden item gives, read from its script.
  const itemOf = (ev: MapEvent): EventItem | null =>
    ev.trainer !== null ? null : (scripts.find((s) => s.kind === ev.kind && s.index === ev.index)?.item ?? null);
  const isBall = (ev: MapEvent) => ev.kind === "npc" && itemOf(ev)?.kind === "ball";
  // The script id of an item ball (a person) or a hidden item (a sign).
  const itemScript = (ev: MapEvent) => value(ev, ev.kind === "npc" ? "eventId" : "scriptId");
  // ---- right-click menus ----

  const coords = (x: number, z: number) => `${x}, ${z}`;

  function eventMenu(ev: MapEvent, e: MouseEvent) {
    e.stopPropagation();
    picked = ev;
    pickedProp = null;
    sel = null;
    const items: MenuItem[] = [];
    if (ev.toZone !== null) items.push({ label: "Go to destination", run: () => switchZone(ev.toZone!) });
    if (ev.trainer !== null) items.push({ label: "Edit trainer", run: () => (ptab = "trainer") });
    if (scriptOf(ev) || ev.trainer !== null) items.push({ label: "What it says", run: () => (ptab = "says") });
    if (items.length) items.push("-");
    items.push(
      { label: "Copy", hint: "Ctrl+C", run: () => ((eventClip = { zone: current, ev }), (clip = null)) },
      { label: "Duplicate", hint: "Ctrl+D", disabled: readOnly, run: () => duplicate(ev) },
      { label: "Copy position", run: () => copyText(coords(ev.x, ev.z)) },
    );
    if (!readOnly) items.push("-", { label: "Delete", hint: "Del", run: () => remove(ev) });
    openMenu(e, items);
  }

  function propMenu(pr: Prop, e: MouseEvent) {
    e.stopPropagation();
    pickedProp = pr;
    picked = null;
    sel = null;
    const name = objectName(pr.model);
    openMenu(e, [
      { label: "Save picture as PNG", run: guarded(() => savePng(`propmodel/${current}/${pr.model}?px=256`, name)) },
      { label: "Duplicate", disabled: readOnly, run: () => copyProp(pr) },
      { label: "Copy position", run: () => copyText(coords(pr.x, pr.z)) },
      ...(readOnly ? [] : (["-", { label: "Delete", hint: "Del", run: () => removeProp(pr) }] as MenuItem[])),
    ]);
  }

  function stageMenu(e: MouseEvent) {
    e.preventDefault();
    if (!map || tool !== "select") return;
    const p = at(e as PointerEvent);
    const place = map.zone.name;
    const items: MenuItem[] = [];
    if (inside(p) && terrain[p.z * map.width + p.x] >= 0) {
      const i = p.z * map.width + p.x;
      items.push(
        { label: `Paint with ${tileLabel(terrain[i], flags[i])}`, run: () => ((brush = { terrain: terrain[i], flags: flags[i] }), (tool = "paint")) },
        { label: "Copy position", run: () => copyText(coords(p.x, p.z)) },
      );
      if (!readOnly) {
        items.push("-");
        for (const [a, label] of ADDS) items.push({ label: `Add ${label.toLowerCase()} here`, run: () => (a === "prop" ? addProp(p) : addEvent(a, p)) });
        if (eventClip) items.push({ label: "Paste", hint: "Ctrl+V", run: () => duplicate(eventClip!.ev, p, eventClip!.zone) });
      }
      items.push("-");
    }
    items.push(
      { label: "Save map as PNG", run: guarded(() => savePng(`maprender/${current}?px=16&${look3d}`, place)) },
      { label: "Save view as PNG", run: guarded(() => savePng(`maprender/${current}?view=camera&x=${p.x}&z=${p.z}&w=768&h=576&${look3d}`, `${place} view`)) },
      { label: "Copy map name", run: () => copyText(place) },
    );
    openMenu(e, items);
  }

  function eventLabel(ev: MapEvent): string {
    if (ev.trainer !== null) return trainerName(ev.trainer);
    const it = itemOf(ev);
    if (it && (isBall(ev) || isItem(ev))) return `${it.kind === "ball" ? "Item ball" : "Hidden item"}: ${itemName(it.item)}`;
    if (isItem(ev)) return "Hidden item";
    if (ev.kind === "warp" && ev.toZone !== null) return `Warp to ${zoneName(ev.toZone)}`;
    const name = ev.kind === "npc" && peopleNames.get(value(ev, "objId"));
    return name || `${KIND_LABEL[ev.kind]} ${ev.index + 1}`;
  }
  // A person's picture: the frame facing the way they look.
  function sprite(ev: MapEvent): string | null {
    if (ev.kind !== "npc") return null;
    return spriteOf(value(ev, "objCode"), value(ev, "dirHeader"));
  }
  // Some characters have fewer frames (a trainer hiding in sand has one):
  // a frame that fails falls back to the first, then to the plain marker.
  let failed = $state<Set<string>>(new Set());
  // The frame for a facing and whether it is mirrored (zonemap::sprite_frame).
  function frameOf(frames: number, dir: number): [number, boolean] {
    const d = Math.max(0, Math.min(3, dir));
    if (frames >= 16) return [[0, 3, 6, 9][d], false];
    if (frames >= 12) return [[0, 3, 6, 6][d], d === 3];
    if (frames >= 7) return [[0, 2, 4, 4][d], d === 3];
    return [0, false];
  }
  function spriteOf(code: number, dir = 1): string | null {
    const sp = objTex[code];
    if (!sp) return null;
    for (const frame of [frameOf(sp.frames, dir)[0], 0]) {
      const url = characterFrame(code, frame);
      if (!failed.has(url)) return url;
    }
    return null;
  }
  const mirrored = (ev: MapEvent) => {
    const sp = objTex[value(ev, "objCode")];
    return !!sp && frameOf(sp.frames, value(ev, "dirHeader"))[1];
  };
  function spriteFailed(e: Event) {
    const url = (e.currentTarget as HTMLImageElement).getAttribute("src") ?? "";
    failed = new Set([...failed, url]);
  }
  const scriptOf = (ev: MapEvent) =>
    ev.trainer !== null ? null : (scripts.find((s) => s.kind === ev.kind && s.index === ev.index)?.script ?? null);
  // A message once, even when several paths of a script show it.
  const uniqueMessages = (sc: ScriptInfo) => sc.messages.filter((m, i, all) => all.findIndex((n) => n.bank === m.bank && n.id === m.id) === i);
  const eventIcon = (ev: MapEvent) =>
    ev.trainer !== null ? "T" : ev.kind === "npc" ? "P" : ev.kind === "warp" ? "W" : ev.kind === "pos" ? "" : isItem(ev) ? "I" : "S";

  // The spot the preview looks at: the selected thing, the selection, else
  // the middle of the view.
  const focus = $derived.by(() => {
    if (picked) return { x: picked.x, z: picked.z };
    if (sel) return { x: sel.x + Math.floor(sel.w / 2), z: sel.z + Math.floor(sel.h / 2) };
    if (!map || !stage) return { x: 0, z: 0 };
    return {
      x: Math.max(0, Math.min(map.width - 1, Math.floor((stage.clientWidth / 2 - pan.x) / scale))),
      z: Math.max(0, Math.min(map.height - 1, Math.floor((stage.clientHeight / 2 - pan.y) / scale))),
    };
  });
  // The preview follows the focus once it settles.
  let previewAt = $state({ x: 0, z: 0 });
  $effect(() => {
    if (!preview) return;
    const f = focus;
    const t = setTimeout(() => (previewAt = f), 250);
    return () => clearTimeout(t);
  });
  // Options for the searchable lists.
  const trainerOptions = $derived<[number, string][]>([
    [-1, "Nobody"],
    ...trainers.filter((t) => t.index > 0).map((t) => [t.index, `${t.name || `Trainer ${t.index}`} (${t.index})`] as [number, string]),
  ]);
  const zoneOptions = $derived(allZones.filter((z) => !z.unused).map((z) => [z.id, z.name] as [number, string]));
  const itemOptions = $derived(items.map((it) => [it.index, it.name || `Item ${it.index}`] as [number, string]));
  const musicOptions = $derived(music.map((m) => [m.index, m.name] as [number, string]));
  const hoverIndex = $derived(hover && map ? hover.z * map.width + hover.x : -1);
  const counts = $derived.by(() => {
    const ev = map?.events ?? [];
    return [
      ["People", ev.filter((e) => e.kind === "npc" && e.trainer === null && !isBall(e))],
      ["Trainers", ev.filter((e) => e.trainer !== null)],
      ["Item balls", ev.filter(isBall)],
      ["Signs", ev.filter((e) => e.kind === "bg" && !isItem(e))],
      ["Hidden items", ev.filter(isItem)],
      ["Warps", ev.filter((e) => e.kind === "warp")],
      ["Triggers", ev.filter((e) => e.kind === "pos")],
    ] as [string, MapEvent[]][];
  });
  const painting = $derived(tool !== "select");
  const objectOptions = $derived(propModels.map((m) => [m, objectName(m)] as [number, string]));
  const tipLeft = $derived(Math.min(mouse.x + 14, (stage?.clientWidth ?? 9999) - 190));
  const stageCursor = $derived(adding ? "copy" : painting || pickGround ? "crosshair" : "default");

  // Brings a thing into view when it is off screen.
  function reveal(x: number, z: number) {
    if (!stage) return;
    const sx = pan.x + x * scale;
    const sz = pan.y + z * scale;
    if (sx < 0 || sz < 0 || sx > stage.clientWidth - scale || sz > stage.clientHeight - scale)
      setPan(stage.clientWidth / 2 - x * scale, stage.clientHeight / 2 - z * scale);
  }
  const showTiles = $derived(look === "tiles" || !renderOk || painting || sel !== null);
  const commonKinds = $derived([...new Set([...palette.map((p) => p.terrain), 0, 4, 6, 8, 0x0c, 0x3d, 0x3f, 0x72, 0x73, 0x74, 0x75])]);
  const hint = $derived(
    adding ? `Click on the map to place ${adding === "prop" ? "an" : "a"} ${ADDS.find((a) => a[0] === adding)![1].toLowerCase()}. Esc cancels.` : HINT[tool],
  );
</script>

<svelte:window onkeydown={onKey} onkeyup={onKey} onblur={() => (space = false)} />

{#if scriptOpen}
  <div class="script-over">
    <ScriptEditor
      file={scriptOpen.file}
      script={scriptOpen.script}
      title={scriptOpen.title}
      mine={scriptOpen.kind ? { kind: scriptOpen.kind, zone: current, index: scriptOpen.index } : null}
      {readOnly}
      onBack={() => {
        play("cancel");
        scriptOpen = null;
        loadScripts();
      }}
      {onSaved}
    >
      {#snippet notice(others, text, dirty)}
        {#if scriptOpen?.kind}
          <span>Also run by {text}. Changes show there too.</span>
          {#if !readOnly}
            <button disabled={busy || dirty} title={dirty ? "Save or discard your edits first" : `${others.length} others keep this script`} onclick={ownScript}>Make a copy for this {KIND_LABEL[scriptOpen.kind].toLowerCase()}</button>
          {/if}
        {/if}
      {/snippet}
    </ScriptEditor>
  </div>
{/if}
<div class="zone-editor" class:covered={!!scriptOpen}>
  <header class="bar">
    <button onclick={() => (play("cancel"), onBack())}>World map</button>
    <button onclick={zoneScripts}>Scripts</button>
    <h2>{map?.zone.name ?? ""}</h2>
    {#if places.length > 1}
      <select value={current} onchange={(e) => switchZone(Number((e.currentTarget as HTMLSelectElement).value))} aria-label="Map">
        {#each places as z}<option value={z.id}>{z.label}</option>{/each}
      </select>
    {/if}
    <div class="spacer"></div>
    {#if renderOk}
      <div class="seg" role="radiogroup" aria-label="Look">
        <button class:primary={look === "game"} aria-pressed={look === "game"} title="The map as the game draws it" onclick={() => (look = "game")}>Game</button>
        <button class:primary={look === "tiles"} aria-pressed={look === "tiles"} title="Colors for what each tile is" onclick={() => (look = "tiles")}>Tile kinds</button>
      </div>
    {/if}
    {#if renderOk}
      <select bind:value={season} aria-label="Season" title="Season">
        {#each ["Spring", "Summer", "Autumn", "Winter"] as name, i}<option value={i}>{name}</option>{/each}
      </select>
      <select bind:value={time} aria-label="Time of day" title="Time of day">
        {#each [["morning", "Morning"], ["day", "Day"], ["evening", "Evening"], ["night", "Night"]] as [id, name]}<option value={id}>{name}</option>{/each}
      </select>
    {/if}
    <div class="zoomer">
      <button class="quiet" onclick={() => stage && zoomAt(scale - Math.max(1, Math.round(scale * 0.2)), stage.clientWidth / 2, stage.clientHeight / 2)} aria-label="Zoom out">-</button>
      <button class="quiet zoom" onclick={fit} title="Fit (F)">{Math.round((scale / 16) * 100)}%</button>
      <button class="quiet" onclick={() => stage && zoomAt(scale + Math.max(1, Math.round(scale * 0.2)), stage.clientWidth / 2, stage.clientHeight / 2)} aria-label="Zoom in">+</button>
    </div>
    <button class:primary={grid} onclick={() => (grid = !grid)} title="Grid (H)">Grid</button>
    <button class:primary={showProps} onclick={() => (showProps = !showProps)} title="Show buildings, trees and other objects">Objects</button>
    <button class:primary={preview} onclick={() => (preview = !preview)} title="See the spot as the game shows it">Preview</button>
    {#if preview}
      <select bind:value={weather} aria-label="Weather" title="Weather in the preview">
        {#each [["", "Map's weather"], ["off", "Clear"], ["rain", "Rain"], ["heavyrain", "Heavy rain"], ["storm", "Storm"], ["snow", "Snow"], ["blizzard", "Blizzard"], ["dust", "Diamond dust"], ["sand", "Sandstorm"], ["fog", "Fog"]] as [id, name]}<option value={id}>{name}</option>{/each}
      </select>
      <label class="check" title="Distance fog in the preview"><input type="checkbox" bind:checked={fog} />Fog</label>
    {/if}
    <button disabled={!undo.length || readOnly} onclick={undoStep} title="Undo (Ctrl+Z)">Undo</button>
  </header>

  {#if error}<p class="bad pad" role="alert">{error}</p>{/if}

  <div class="body">
    <aside class="tools">
      {#each TOOLS as [t, label, key]}
        <button
          class="tool"
          class:primary={tool === t && !adding}
          disabled={readOnly && t !== "select"}
          title="{label} ({key}): {HINT[t]}"
          onclick={() => ((tool = t), (adding = null), play("select"))}
        >{label}<kbd>{key}</kbd></button>
      {/each}
      {#if !readOnly}
        <h3>Add</h3>
        {#each ADDS as [a, label, desc]}
          <button class="tool" class:primary={adding === a} title={desc} onclick={() => ((adding = adding === a ? null : a), play("select"))}>
            <i class="dot {a}"></i>{label}
          </button>
        {/each}
      {/if}
      {#if adding === "prop" && propModels.length}
        <h3>Object to place</h3>
        {#if newModel !== null}
          <SearchSelect bind:value={newModel} options={objectOptions} icon={propThumb} label="Object to place" />
        {/if}
      {/if}
      {#if painting}
        <h3>Paint with</h3>
        <div class="brush">
          <span class="chip big" style="background: {tileCss(brush.terrain, brush.flags)}"></span>
          <span class="brush-name">{tileLabel(brush.terrain, brush.flags)}</span>
        </div>
        <label class="check"><input type="checkbox" checked={(brush.flags & FLAG_BLOCKED) !== 0} onchange={() => (brush.flags ^= FLAG_BLOCKED)} />Blocked</label>
        <select
          aria-label="Other kind"
          title="Paint with a kind this map does not use yet"
          value={-1}
          onchange={(e) => {
            const t = Number((e.currentTarget as HTMLSelectElement).value);
            if (t >= 0) brush = { terrain: t, flags: brush.flags };
            (e.currentTarget as HTMLSelectElement).value = "-1";
          }}
        >
          <option value={-1} disabled>Other kind...</option>
          {#each commonKinds as t}<option value={t}>{kindName(t)}</option>{/each}
        </select>
        <div class="kinds">
          {#each palette as p (p.terrain * 0x10000 + p.flags)}
            <button
              class="kind"
              class:on={p.terrain === brush.terrain && p.flags === brush.flags}
              title="{p.count} tiles"
              onclick={() => ((brush = { terrain: p.terrain, flags: p.flags }), play("select"))}
            >
              <span class="chip" style="background: {tileCss(p.terrain, p.flags)}"></span>
              <span class="kind-name">{tileLabel(p.terrain, p.flags)}</span>
            </button>
          {/each}
        </div>
      {/if}
      <p class="muted small tool-hint">{hint}</p>
    </aside>

    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      class="stage"
      style="cursor: {space || drag?.t === 'pan' ? 'grab' : stageCursor}"
      class:panning={space || drag?.t === "pan"}
      bind:this={stage}
      onpointerdown={onDown}
      onpointermove={onMove}
      onpointerup={onUp}
      onlostpointercapture={onUp}
      onpointerleave={() => ((hover = null), (hoverEvent = null))}
      oncontextmenu={stageMenu}
      onauxclick={(e) => e.preventDefault()}
    >
      {#if map}
        <div class="world" style="width: {map.width * scale}px; height: {map.height * scale}px; transform: translate({pan.x}px, {pan.y}px)">
          {#if renderOk}
            <!-- A small picture first, the sharp one over it once drawn. -->
            {#key `${current}/${renderStamp}/${look3d}`}
              <img
                class="render"
                class:hidden={look === "tiles"}
                src={asset(`maprender/${current}?px=4&ss=1&${look3d}${renderStamp ? `&v=${renderStamp}` : ""}`)}
                alt=""
                draggable="false"
                onerror={() => (renderOk = false)}
              />
              <img
                class="render sharp"
                class:hidden={look === "tiles"}
                src={asset(`maprender/${current}?px=16&${look3d}${renderStamp ? `&v=${renderStamp}` : ""}`)}
                alt=""
                draggable="false"
                onload={(e) => (e.currentTarget as HTMLImageElement).classList.add("ready")}
              />
            {/key}
          {/if}
          <canvas
            bind:this={canvas}
            width={map.width}
            height={map.height}
            class="tiles"
            style="opacity: {showTiles ? (renderOk && look === 'game' ? 0.55 : 1) : 0}"
          ></canvas>
          {#if grid && scale >= 6}
            <div class="grid" style="--s: {scale}px; --c: {scale * 32}px"></div>
          {/if}
          {#if showProps || adding === "prop" || pickedProp}
            {#each placed as pr (`${pr.chunk}:${pr.index}`)}
              <!-- svelte-ignore a11y_no_static_element_interactions -->
              <div
                class="prop-mark"
                class:on={pickedProp === pr}
                class:passive={tool !== "select" || adding !== null}
                style="left: {propBox(pr).x * scale}px; top: {propBox(pr).z * scale}px; width: {propBox(pr).w * scale}px; height: {propBox(pr).d * scale}px"
                title={objectName(pr.model)}
                onpointerdown={(e) => onPropDown(pr, e)}
                oncontextmenu={(e) => (e.preventDefault(), propMenu(pr, e))}
              ></div>
            {/each}
          {/if}
          {#each map.events as ev (ev.kind + ev.index)}
            {#if ev.x >= 0 && ev.z >= 0}
              <!-- svelte-ignore a11y_no_static_element_interactions -->
              {@const pic = sprite(ev)}
              <div
                class="ev {ev.kind}"
                class:sprite={pic !== null}
                class:trainer={ev.trainer !== null}
                class:item={isItem(ev)}
                class:on={picked === ev}
                class:passive={tool !== "select" || adding !== null}
                style="left: {ev.x * scale}px; top: {ev.z * scale}px; width: {ev.w * scale}px; height: {ev.h * scale}px; font-size: {Math.max(8, scale * 0.6)}px"
                onpointerdown={(e) => onEventDown(ev, e)}
                oncontextmenu={(e) => (e.preventDefault(), eventMenu(ev, e))}
                onpointerenter={() => (hoverEvent = ev)}
                onpointerleave={() => (hoverEvent = null)}
              >
                {#if pic}
                  <img class="person" class:mirror={mirrored(ev)} src={pic} alt="" draggable="false" onerror={spriteFailed} style="width: {scale * 2}px; height: {scale * 2}px; left: {-scale / 2}px" />
                  {#if ev.trainer !== null}<span class="flag">!</span>{/if}
                {:else}
                  {eventIcon(ev)}
                {/if}
                {#if picked === ev && ev.kind === "pos" && !readOnly}
                  <!-- svelte-ignore a11y_no_static_element_interactions -->
                  <span class="handle" onpointerdown={(e) => onSizeDown(ev, e)}></span>
                {/if}
              </div>
            {/if}
          {/each}
          {#if sel}
            <div
              class="sel"
              class:moving={moving !== null}
              style="left: {(sel.x + (moving?.x ?? 0)) * scale}px; top: {(sel.z + (moving?.z ?? 0)) * scale}px; width: {sel.w * scale}px; height: {sel.h * scale}px"
            ></div>
          {/if}
          {#if boxing}
            <div class="sel box" style="left: {boxing.x * scale}px; top: {boxing.z * scale}px; width: {boxing.w * scale}px; height: {boxing.h * scale}px"></div>
          {/if}
          {#if hover && (painting || adding || pickGround)}
            <div class="cursor" style="left: {hover.x * scale}px; top: {hover.z * scale}px; width: {scale}px; height: {scale}px"></div>
          {/if}
        </div>
        {#if (hoverEvent || hoverIndex >= 0) && !drag}
          <div class="tip window" style="left: {tipLeft}px; top: {mouse.y + 14}px">
            {#if hoverEvent}
              <strong>{eventLabel(hoverEvent)}</strong>
            {:else}
              {tileLabel(terrain[hoverIndex], flags[hoverIndex])} <span class="muted">{hover?.x}, {hover?.z}</span>
            {/if}
          </div>
        {/if}
        {#if pickGround}
          <div class="banner window">Click the ground to paint with. Esc cancels.</div>
        {:else if adding}
          <div class="banner window">{hint}</div>
        {/if}
        {#if preview}
          <figure class="preview window">
            <span class="frames">
              {#each previewFrames as f (f)}
                <img
                  class:on={f === (animSteps[animStep]?.frame ?? 0)}
                  src={asset(`maprender/${current}?view=camera&x=${previewAt.x}&z=${previewAt.z}&w=384&h=288&${previewLook}${animSteps.length > 1 ? `&frame=${f}` : ""}`)}
                  alt="In game"
                  draggable="false"
                />
              {/each}
            </span>
            <figcaption class="muted">{previewAt.x}, {previewAt.z}</figcaption>
          </figure>
        {/if}
      {:else}
        <p class="muted pad">Loading...</p>
      {/if}
    </div>

    <aside class="panel">
      {#if pickedProp && map}
        {@const pr = pickedProp}
        <div class="head">
          <img class="prop-pic" src={propThumb(pr.model)} alt="" />
          <div class="title">
            <strong>{objectName(pr.model)}</strong>
            <span class="muted">at {pr.x}, {pr.z}{infoOf(pr) ? `, ${+infoOf(pr).width.toFixed(1)} x ${+infoOf(pr).depth.toFixed(1)} tiles` : ""}</span>
          </div>
        </div>
        {#if !readOnly}
          <div class="row">
            <button onclick={() => copyProp(pr)} disabled={busy}>Duplicate</button>
            <button onclick={() => removeProp(pr)} disabled={busy}>Delete</button>
          </div>
          <div class="field">
            <span>Model</span>
            <SearchSelect
              value={pr.model}
              options={objectOptions}
              icon={propThumb}
              disabled={busy}
              label="Model"
              onchange={async (model) => {
                if (model === pr.model) return;
                busy = true;
                const old = { ...pr };
                try {
                  await invoke("remove_prop", { chunk: old.chunk, index: old.index });
                  let made: [number, number];
                  try {
                    made = await invoke<[number, number]>("add_prop", { zone: current, model, x: old.x, z: old.z, y: old.y, rot: old.rot });
                  } catch (err) {
                    // Put the old one back so nothing is lost.
                    await invoke("add_prop", { zone: current, model: old.model, x: old.x, z: old.z, y: old.y, rot: old.rot });
                    throw err;
                  }
                  const [chunk, index] = made;
                  undo = undo.filter((s) => !s.t.endsWith("rop"));
                  newModel = model;
                  play("save");
                  onSaved();
                  renderStamp++;
                  await loadProps();
                  pickedProp = placed.find((q) => q.chunk === chunk && q.index === index) ?? null;
                } catch (err) {
                  error = String(err);
                  await loadProps();
                  pickedProp = null;
                } finally {
                  busy = false;
                }
              }}
            />
          </div>
          <div class="field">
            <span>Turn</span>
            <div class="row">
              {#each [0, 90, 180, 270] as deg}
                <button class:primary={Math.round(pr.rot) % 360 === deg} disabled={busy} onclick={() => saveProp(pr, pr.x, pr.z, pr.y, deg)}>{deg}°</button>
              {/each}
            </div>
          </div>
          <div class="row">
            <label class="field">
              <span>Across</span>
              <input type="number" step="0.5" value={pr.x} onchange={(e) => {
                  const v = num(e);
                  if (v !== null) saveProp(pr, v, pr.z, pr.y, pr.rot);
                }} />
            </label>
            <label class="field">
              <span>Down</span>
              <input type="number" step="0.5" value={pr.z} onchange={(e) => {
                  const v = num(e);
                  if (v !== null) saveProp(pr, pr.x, v, pr.y, pr.rot);
                }} />
            </label>
            <label class="field">
              <span>Height</span>
              <input type="number" step="0.5" value={pr.y} onchange={(e) => {
                  const v = num(e);
                  if (v !== null) saveProp(pr, pr.x, pr.z, v, pr.rot);
                }} />
            </label>
          </div>
          <p class="muted small">Drag it on the map to move it.</p>
        {/if}
      {:else if picked && map}
        {@const ev = picked}
        {#snippet itemFields(ev: MapEvent)}
          {@const it = itemOf(ev)}
          {#if it}
            <label class="field">
              <span>Item</span>
              <SearchSelect
                value={it.item}
                options={itemOptions}
                icon={itemIcon}
                disabled={readOnly || busy}
                label="Item"
                onchange={(v) => setItem(ev, v)}
              />
            </label>
            <label class="field">
              <span>How many</span>
              <input
                type="number"
                min="1"
                max="999"
                value={it.count}
                readonly={readOnly || busy}
                onchange={(e) => {
                  const v = num(e);
                  if (v !== null && v >= 1) setItem(ev, it.item, v);
                }}
              />
            </label>
            <p class="muted small">{it.kind === "hidden" && it.flag ? flagNote(it.flag, "hidden") : flagNote(value(ev, "eventFlag"), "item")}</p>
            {#if scripts.filter((s) => s.scriptId === itemScript(ev)).length > 1}
              <p class="muted small">Another event on this map gives the same item.</p>
            {/if}
          {:else}
            <p class="muted small">This script gives no item.</p>
          {/if}
        {/snippet}
        {#snippet loneDoubleNote(ev: MapEvent)}
          {#if loneDouble(ev)}
            <p class="muted small">
              A double battle with one trainer requires an eidos version after 0.3.0. Older versions freeze when the trainer spots the player.
            </p>
          {/if}
        {/snippet}
        {#snippet characterField(ev: MapEvent)}
          <div class="field">
            <span>Looks like</span>
            <button class="look" disabled={readOnly} onclick={() => (spritePicker = !spritePicker)}>
              {#if sprite(ev)}<img class:mirror={mirrored(ev)} src={sprite(ev)} alt="" onerror={spriteFailed} />{/if}
              <span>{lookName(value(ev, "objCode"))}{isVariableCharacter(value(ev, "objCode")) ? " (set by the game)" : ""}</span>
            </button>
          </div>
          {#if spritePicker && !readOnly}
            <button
              class="unseen"
              class:on={value(ev, "objCode") === INVISIBLE}
              onclick={() => {
                spritePicker = false;
                save(ev, { objCode: INVISIBLE }, false);
              }}>Invisible</button>
            <div class="sprites">
              {#each objTex as tex, code}
                {#if tex !== null}
                  <button
                    class="sprite-pick"
                    class:on={code === value(ev, "objCode")}
                    title={lookName(code)}
                    onclick={() => {
                      spritePicker = false;
                      save(ev, { objCode: code }, false);
                    }}
                  ><img src={spriteOf(code)} alt={lookName(code)} loading="lazy" onerror={spriteFailed} /></button>
                {/if}
              {/each}
            </div>
          {/if}
        {/snippet}
        <div class="head">
          {#if itemOf(ev) && itemIcon(itemOf(ev)!.item)}
            <img class="badge pic" src={itemIcon(itemOf(ev)!.item)} alt="" />
          {:else if sprite(ev)}
            <img class="badge pic" class:mirror={mirrored(ev)} src={sprite(ev)} alt="" onerror={spriteFailed} />
          {:else}
            <span class="badge {ev.kind}" class:trainer={ev.trainer !== null} class:item={isItem(ev)}>{eventIcon(ev) || "+"}</span>
          {/if}
          <div class="title">
            <strong>{itemOf(ev) ? itemName(itemOf(ev)!.item) : eventLabel(ev)}</strong>
            <span class="muted">{ev.trainer !== null ? "Trainer" : isBall(ev) ? "Item ball" : isItem(ev) ? "Hidden item" : KIND_LABEL[ev.kind]} at {ev.x}, {ev.z}</span>
          </div>
        </div>
        {#if !readOnly}
          <div class="row">
            {#if ev.kind !== "warp"}
              <button onclick={() => editScript(ev)} disabled={busy}>{itemScript(ev) ? "Edit script" : "Add script"}</button>
            {/if}
            <button onclick={() => duplicate(ev)} disabled={busy} title="Ctrl+D">Duplicate</button>
            <button onclick={() => remove(ev)} disabled={busy} title="Delete">Delete</button>
          </div>
        {:else if ev.kind !== "warp" && itemScript(ev)}
          <div class="row"><button onclick={() => editScript(ev)}>Show script</button></div>
        {/if}

        {@const tabs = [
          ["main", ev.trainer !== null ? "Person" : isBall(ev) ? "Item ball" : isItem(ev) ? "Hidden item" : KIND_LABEL[ev.kind]],
          ...(scriptOf(ev) || ev.trainer !== null ? [["says", "Says"]] : []),
          ...(ev.trainer !== null ? [["trainer", "Trainer"], ["party", "Party"]] : []),
          ["values", "Values"],
        ]}
        <div class="ptabs" role="tablist">
          {#each tabs as [id, label]}
            <button role="tab" aria-selected={ptab === id} class:primary={ptab === id} onclick={() => (ptab = id)}>{label}</button>
          {/each}
        </div>
        {#if ptab === "main"}
        {#if ev.kind === "npc"}
          {#if isBall(ev)}
            {@render itemFields(ev)}
          {:else}
            <label class="field">
              <span>Battles</span>
              <SearchSelect
                value={ev.trainer ?? -1}
                options={trainerOptions}
                icon={trainerIcon}
                disabled={readOnly || busy}
                label="Battles"
                onchange={(v) => setTrainer(ev, v < 0 ? null : v)}
              />
            </label>
            {@render loneDoubleNote(ev)}
          {/if}
          {@render characterField(ev)}
          <label class="field">
            <span>Facing</span>
            <select value={value(ev, "dirHeader")} disabled={readOnly || busy} onchange={(e) => save(ev, { dirHeader: Number((e.currentTarget as HTMLSelectElement).value) }, false)}>
              {#each FACING as d, i}<option value={i}>{d}</option>{/each}
            </select>
          </label>
        {:else if ev.kind === "warp"}
          <label class="field">
            <span>Leads to</span>
            <SearchSelect
              value={ev.toZone ?? 0}
              options={zoneOptions}
              disabled={readOnly || busy}
              label="Leads to"
              onchange={(v) => save(ev, { zoneId: v })}
            />
          </label>
          {#if ev.toZone !== null}
            {#if wayBack !== null}
              <div class="field">
                <span>Its exit leads to</span>
                <span>{wayBack === current ? "This map" : zoneName(wayBack)}</span>
              </div>
            {/if}
            <div class="row">
              <button onclick={() => switchZone(ev.toZone!)}>Go there</button>
              {#if !readOnly && isInterior}
                <button onclick={() => ownInterior(ev)} disabled={busy} title="Copies the interior for this door. Changes to the copy leave the original as it is.">Make its own copy</button>
              {/if}
            </div>
          {/if}
        {:else if ev.kind === "bg"}
          <label class="field">
            <span>Kind</span>
            <select value={isItem(ev) ? 2 : value(ev, "type")} disabled={readOnly || busy} onchange={(e) => setSignKind(ev, Number((e.currentTarget as HTMLSelectElement).value))}>
              <option value={0}>Sign</option>
              <option value={1}>Something to check</option>
              <option value={2}>Hidden item</option>
            </select>
          </label>
          {#if isItem(ev)}
            {@render itemFields(ev)}
          {:else}
            <label class="field">
              <span>Read from</span>
              <select value={value(ev, "dir")} disabled={readOnly || busy} onchange={(e) => save(ev, { dir: Number((e.currentTarget as HTMLSelectElement).value) }, false)}>
                {#each DIRS as d, i}<option value={i}>{d}</option>{/each}
              </select>
            </label>
          {/if}
        {:else if ev.kind === "pos"}
          <div class="row">
            <label class="field">
              <span>Width</span>
              <input type="number" min="1" max="255" value={ev.w} readonly={readOnly} onchange={(e) => {
                  const v = num(e);
                  if (v !== null && v >= 1) save(ev, { sizeX: v });
                }} />
            </label>
            <label class="field">
              <span>Height</span>
              <input type="number" min="1" max="255" value={ev.h} readonly={readOnly} onchange={(e) => {
                  const v = num(e);
                  if (v !== null && v >= 1) save(ev, { sizeZ: v });
                }} />
            </label>
          </div>
        {/if}

        {/if}
        {#if ptab === "says" && ev.trainer !== null}
          <section class="does">
            {#if speech === null}
              <p class="muted">Loading...</p>
            {:else}
              {#each speech as l (`${l.kind}`)}
                {@const key = `${l.bankArc}/${l.bank}:${l.id}`}
                <div class="line">
                  <span class="muted small">{l.label}</span>
                  <textarea
                    rows={Math.min(5, (lines[key] ?? toEdit(l.text)).split("\n").length + 1)}
                    readonly={readOnly}
                    value={lines[key] ?? toEdit(l.text)}
                    oninput={(e) => (lines[key] = (e.currentTarget as HTMLTextAreaElement).value)}
                  ></textarea>
                  {#if lines[key] !== undefined && !readOnly}
                    <div class="row">
                      <button class="primary" disabled={busy} onclick={() => saveSpeech(l)}>Save</button>
                      <button onclick={() => delete lines[key]}>Discard</button>
                    </div>
                  {/if}
                </div>
              {:else}
                <p class="muted">This trainer says nothing.</p>
              {/each}
              {#if !readOnly}
                {@const free = LINE_KINDS.filter(
                  ([k]) => !unsaid(ev).includes(k) && !speech!.some((l) => l.kind === k),
                )}
                {#if free.length}
                  <h3>Add a line</h3>
                  {@const kind = free.some(([k]) => k === newKind) ? newKind : free[0][0]}
                  <select value={kind} onchange={(e) => (newKind = Number((e.currentTarget as HTMLSelectElement).value))} aria-label="When">
                    {#each free as [k, label]}<option value={k}>{label}</option>{/each}
                  </select>
                  <textarea rows="2" bind:value={newText} placeholder="Text"></textarea>
                  <button disabled={busy || !newText.trim()} onclick={() => addSpeech(ev.trainer!, kind)}>Add</button>
                {/if}
              {/if}
            {/if}
          </section>
        {:else if ptab === "says" && scriptOf(ev)}
          {@const sc = scriptOf(ev)!}
          <section class="does">
            {#if sc.messages.length}
              <h3>Says</h3>
              {#each uniqueMessages(sc) as m (`${m.bank}:${m.id}`)}
                {@const key = `${m.bank}:${m.id}`}
                <div class="line">
                  {#if m.conditional}<span class="muted small">Only sometimes</span>{/if}
                  <textarea
                    rows={Math.min(5, (lines[key] ?? toEdit(m.text)).split("\n").length + 1)}
                    readonly={readOnly}
                    value={lines[key] ?? toEdit(m.text)}
                    oninput={(e) => (lines[key] = (e.currentTarget as HTMLTextAreaElement).value)}
                  ></textarea>
                  {#if lines[key] !== undefined && !readOnly}
                    <div class="row">
                      <button class="primary" disabled={busy} onclick={() => saveLine(m)}>Save</button>
                      <button onclick={() => delete lines[key]}>Discard</button>
                    </div>
                  {/if}
                </div>
              {/each}
            {/if}
            {#if sc.unresolved > 0}
              <p class="muted small">{sc.unresolved} more {sc.unresolved === 1 ? "line depends" : "lines depend"} on the game while playing</p>
            {/if}
            {#if sc.trainers.length || sc.items.length || sc.gifts.length || sc.warps.length || sc.music.length}
              <h3>Does</h3>
              <ul class="effects">
                {#each sc.trainers as t}<li>Battles <strong>{trainerName(t)}</strong></li>{/each}
                {#each sc.items as it}
                  <li>
                    {#if itemIcon(it.item)}<img class="mini" src={itemIcon(it.item)} alt="" />{/if}
                    Gives <strong>{itemName(it.item)}</strong>{it.count > 1 ? ` x${it.count}` : ""}
                  </li>
                {/each}
                {#each sc.gifts as g}<li>Gives <strong>{species[g.species]?.name || `Pokemon ${g.species}`}</strong>, level {g.level}</li>{/each}
                {#each sc.warps as w}<li>Sends you to <button class="link" onclick={() => switchZone(w.zone)}>{zoneName(w.zone)}</button></li>{/each}
                {#each sc.music as mu}
                  <li>
                    {soundText(mu)}
                    <button class="link" onclick={() => toggleSeq(mu)}>{playingSeq === mu ? "Stop" : "Play"}</button>
                  </li>
                {/each}
              </ul>
            {/if}
            {#if !sc.complete}<p class="muted small">Some of this script could not be read.</p>{/if}
          </section>
        {/if}

        {#if ptab === "values"}
        <div class="raw">
          <div class="row">
            <button class="quiet" onclick={() => (showNumbers = !showNumbers)}>{showNumbers ? "Show names" : "Show numbers"}</button>
          </div>
          <div class="fields">
            {#each ev.values as v (v.key)}
              {@const cur = edits[v.key] ?? v.value}
              {@const ro = readOnly || v.readonly}
              {#if isNamed(ev, v)}
                <div class="named">
                  {#if v.key === "objCode"}
                    {@render characterField(ev)}
                  {:else if v.key === "type"}
                    <span class="muted">Kind</span>
                    <select value={isItem(ev) ? 2 : v.value} disabled={ro || busy} onchange={(e) => setSignKind(ev, Number((e.currentTarget as HTMLSelectElement).value))}>
                      <option value={0}>Sign</option>
                      <option value={1}>Something to check</option>
                      <option value={2}>Hidden item</option>
                    </select>
                  {:else if v.key === "moveCode"}
                    <span class="muted">{valueLabel(ev, v)}</span>
                    <SearchSelect value={cur} options={withCurrent(moveOptions(), cur, moveName)} disabled={ro} label="Movement" onchange={(n) => (edits[v.key] = n)} />
                  {:else if v.key === "eventType"}
                    <span class="muted">{valueLabel(ev, v)}</span>
                    <select value={cur} disabled={ro} onchange={(e) => (edits[v.key] = Number((e.currentTarget as HTMLSelectElement).value))}>
                      {#each withCurrent(eventTypeOptions(), cur, eventTypeName) as [n, label]}<option value={n}>{label}</option>{/each}
                    </select>
                  {:else if v.key === "dirHeader"}
                    <span class="muted">{valueLabel(ev, v)}</span>
                    <select value={cur} disabled={ro} onchange={(e) => (edits[v.key] = Number((e.currentTarget as HTMLSelectElement).value))}>
                      {#each FACING as d, i}<option value={i}>{d}</option>{/each}
                    </select>
                  {:else if v.key === "dir"}
                    <span class="muted">Read from</span>
                    <select value={cur} disabled={ro} onchange={(e) => (edits[v.key] = Number((e.currentTarget as HTMLSelectElement).value))}>
                      {#each DIRS as d, i}<option value={i}>{d}</option>{/each}
                    </select>
                  {:else if v.key === "checkType"}
                    <span class="muted">Starts when</span>
                    <select value={cur} disabled={ro} onchange={(e) => (edits[v.key] = Number((e.currentTarget as HTMLSelectElement).value))}>
                      {#each withCurrent(CHECK_TYPES, cur, (n) => `Type ${n}`) as [n, label]}<option value={n}>{label}</option>{/each}
                    </select>
                  {:else if v.key === "posType"}
                    <span class="muted">Position</span>
                    <select value={cur ? 1 : 0} disabled>
                      <option value={0}>On the tile grid</option>
                      <option value={1}>On a rail</option>
                    </select>
                  {:else if v.key === "zoneId"}
                    <span class="muted">Leads to</span>
                    <SearchSelect value={cur} options={zoneOptions} disabled={ro} label="Leads to" onchange={(n) => (edits[v.key] = n)} />
                  {:else if v.key === "posY"}
                    <span class="muted">Height (tiles)</span>
                    <input
                      type="number"
                      step="0.5"
                      value={cur / 65536}
                      readonly={ro}
                      oninput={(e) => (edits[v.key] = Math.round(Number((e.currentTarget as HTMLInputElement).value) * 65536))}
                    />
                  {:else if v.key === "eventFlag"}
                    <span class="muted">{valueLabel(ev, v)}</span>
                    <input type="number" min={v.min} max={v.max} value={cur} readonly={ro} oninput={(e) => (edits[v.key] = Number((e.currentTarget as HTMLInputElement).value))} />
                    <span class="muted small">{flagNames.has(cur) ? `${flagNames.get(cur)}. ` : ""}{flagNote(cur, isBall(ev) ? "item" : "npc")}</span>
                  {:else}
                    <!-- A script id: the kind of script, and its item when it gives one. -->
                    <span class="muted">{valueLabel(ev, v)}</span>
                    <input
                      type="number"
                      min={v.min}
                      max={v.max}
                      value={cur}
                      readonly={ro || isItem(ev)}
                      oninput={(e) => (edits[v.key] = Number((e.currentTarget as HTMLInputElement).value))}
                    />
                    <span class="muted small">
                      {scriptName(cur)}{itemOf(ev) ? `: ${itemName(itemOf(ev)!.item)}` : ""}
                      {#if scriptOf(ev) || ev.trainer !== null}
                        <button class="link" onclick={() => (ptab = "says")}>See what it says</button>
                      {/if}
                    </span>
                  {/if}
                </div>
              {:else}
                <label>
                  <span class="muted">{showNumbers ? v.label : valueLabel(ev, v)}</span>
                  <input
                    type="number"
                    min={v.min}
                    max={v.max}
                    value={cur}
                    readonly={ro}
                    oninput={(e) => (edits[v.key] = Number((e.currentTarget as HTMLInputElement).value))}
                  />
                </label>
              {/if}
            {/each}
          </div>
          {#if !readOnly}
            <button class="primary" disabled={busy || !Object.keys(edits).length} onclick={() => save(ev, edits)}>Save</button>
          {/if}
        </div>
        {/if}

        {#if (ptab === "trainer" || ptab === "party") && ev.trainer !== null}
          {#if ptab === "trainer"}{@render loneDoubleNote(ev)}{/if}
          <div class="embed">
            {#key ev.trainer}
              <TableEditor
                tables={["trainers", "trainerParties"]}
                single
                only={ptab === "party" ? 1 : 0}
                start={ev.trainer}
                {readOnly}
                version={0}
                onSaved={() => {
                  onSaved();
                  loadFormat(ev.trainer);
                }}
              />
            {/key}
          </div>
        {/if}
      {:else if sel && map}
        <div class="head">
          <div class="title">
            <strong>{sel.w * sel.h === 1 ? `Tile ${sel.x}, ${sel.z}` : `${sel.w} x ${sel.h} tiles`}</strong>
            <span class="muted">{selKinds.map((k) => kindName(k.terrain)).slice(0, 3).join(", ")}</span>
          </div>
        </div>
        {#if !readOnly}
          <label class="field">
            <span>Kind</span>
            <select
              value={selKinds.length === 1 ? selKinds[0].terrain : -1}
              onchange={(e) => {
                const t = Number((e.currentTarget as HTMLSelectElement).value);
                applySelection((i, x, z) => [x, z, t, flags[i]]);
              }}
            >
              {#if selKinds.length !== 1}<option value={-1} disabled>Mixed</option>{/if}
              {#each commonKinds as t}<option value={t}>{kindName(t)}</option>{/each}
            </select>
          </label>
          <div class="row">
            <button onclick={() => applySelection((i, x, z) => [x, z, terrain[i], flags[i] | FLAG_BLOCKED])}>Block</button>
            <button onclick={() => applySelection((i, x, z) => [x, z, terrain[i], flags[i] & ~FLAG_BLOCKED])}>Unblock</button>
            <button onclick={() => applySelection((_, x, z) => [x, z, brush.terrain, brush.flags])}>Fill with paint</button>
          </div>
          <p class="muted small">Drag the selection to move it. Hold Alt to copy. Ctrl+C and Ctrl+V copy and paste. These change the tile kinds only.</p>
          <TerrainPanel zone={current} name={map.zone.name} {sel} picking={pickGround !== null} onpick={(f) => (pickGround = f)} ondone={groundChanged} />
        {/if}
      {:else if map}
        <div class="head">
          <div class="title"><strong>{map.zone.name}</strong><span class="muted">Map {map.zone.id}, {map.width} x {map.height} tiles</span></div>
        </div>
        <div class="ptabs" role="tablist">
          {#each [["main", "On this map"], ["music", "Music"], ["wild", "Wild Pokemon"]] as [id, label]}
            <button role="tab" aria-selected={ptab === id} class:primary={ptab === id} onclick={() => (ptab = id)}>{label}</button>
          {/each}
        </div>
        {#if ptab === "main"}
        {#if allZones[current]?.added && !readOnly}
          <label class="field">
            <span>Name</span>
            <input
              value={allZones[current].name.slice(allZones[current].place.length + 2)}
              disabled={busy}
              onchange={(e) => renameMap((e.currentTarget as HTMLInputElement).value)}
            />
          </label>
          <div class="row"><button onclick={removeMap} disabled={busy}>Delete map</button></div>
          <p class="muted">Players must leave this map and save before they turn the mod off.</p>
        {/if}
        <section>
          {#if !counts.some(([, l]) => l.length)}
            <p class="muted">Nothing placed yet. Pick something under Add on the left, then click the map.</p>
          {/if}
          {#each counts as [label, list]}
            {#if list.length}
              <details>
                <summary>{label} <span class="muted">{list.length}</span></summary>
                <ul class="list">
                  {#each list as ev (ev.kind + ev.index)}
                    <li><button class="row-item" onclick={() => ((picked = ev), (pickedProp = null), (sel = null), (tool = "select"), reveal(ev.x, ev.z), play("select"))}>{eventLabel(ev)}</button></li>
                  {/each}
                </ul>
              </details>
            {/if}
          {/each}
          {#key current}
            <TerrainTextures zone={current} {readOnly} stamp={renderStamp} onchange={texturesChanged} />
          {/key}
        </section>
        {:else if ptab === "music"}
        <section>
          {#each SEASONS as season, i}
            <div class="music">
              <span>{season}</span>
              <SearchSelect
                value={map.zone.music[i]}
                options={musicOptions}
                disabled={readOnly}
                label="{season} music"
                onchange={(v) => saveMusic(i, v)}
              />
              <button class:primary={playing === i} onclick={() => toggleMusic(i)}>{playing === i ? "Stop" : "Play"}</button>
            </div>
          {/each}
        </section>
        {:else if ptab === "wild"}
          {#if map.zone.encounters !== null}
            <button class="quiet" onclick={() => window.dispatchEvent(new CustomEvent("kenon:open", { detail: { category: "encounters", index: map!.zone.encounters } }))}>Open in Wild encounters</button>
            {#key map.zone.encounters}
              <WildEditor index={map.zone.encounters} {readOnly} {onSaved} />
            {/key}
          {:else}
            <p class="muted">No wild Pokemon on this map.</p>
          {/if}
        {/if}
      {/if}
    </aside>
  </div>

</div>

<style>
  .unseen {
    margin-bottom: 0.4rem;
  }
  .unseen.on {
    border-color: var(--accent);
  }
  .script-over {
    height: 100%;
    min-height: 0;
  }
  .covered {
    display: none !important;
  }
  /* Bars keep their size; the body takes the rest, whatever is shown. */
  .zone-editor {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }
  .bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.3rem 0.6rem;
    padding: 0.35rem 0.9rem;
    border-bottom: 2px solid var(--outline);
  }
  .bar h2 {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    margin: 0;
    font-size: 1.05rem;
  }
  .bar button {
    padding: 0.2rem 0.7rem;
  }
  .bar select {
    max-width: 14rem;
  }
  .spacer {
    flex: 1;
  }
  .seg {
    display: flex;
    gap: 0.2rem;
  }
  .body {
    flex: 1 1 0;
    display: grid;
    grid-template-columns: 11rem minmax(0, 1fr) 24rem;
    min-height: 0;
  }
  .tools {
    border-right: 2px solid var(--outline);
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
    padding: 0.5rem;
    min-height: 0;
    overflow-y: auto;
    overflow-x: hidden;
  }
  .tools h3 {
    margin: 0.6rem 0 0.1rem;
    font-size: 0.8rem;
    color: var(--muted);
  }
  .tool {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    padding: 0.3rem 0.6rem;
    text-align: left;
  }
  .tool kbd {
    margin-left: auto;
    font-size: 0.7rem;
    opacity: 0.6;
  }
  .brush {
    display: flex;
    align-items: center;
    gap: 0.4rem;
  }
  .brush-name {
    font-size: 0.85rem;
    font-weight: 600;
  }
  .chip {
    display: inline-block;
    flex: none;
    width: 0.9rem;
    height: 0.9rem;
    border: 2px solid var(--outline);
    border-radius: 3px;
  }
  .chip.big {
    width: 1.6rem;
    height: 1.6rem;
  }
  .kinds {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .kind {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    padding: 0.2rem 0.4rem;
    box-shadow: none;
    background: transparent;
    border: 2px solid transparent;
    text-align: left;
    font-size: 0.8rem;
  }
  .kind.on {
    border-color: var(--gold);
  }
  .kind-name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .check {
    display: flex;
    align-items: center;
    gap: 0.3rem;
    font-size: 0.85rem;
  }
  .stage {
    position: relative;
    overflow: hidden;
    min-width: 0;
    min-height: 0;
    background: var(--stage);
    cursor: default;
    touch-action: none;
    user-select: none;
  }
  .stage.panning {
    cursor: grab;
  }
  .world {
    position: absolute;
    left: 0;
    top: 0;
    transform-origin: 0 0;
  }
  .render,
  .tiles {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    image-rendering: pixelated;
    pointer-events: none;
  }
  .render.sharp {
    opacity: 0;
    transition: opacity 0.2s;
  }
  .render.sharp:global(.ready) {
    opacity: 1;
  }
  .render.hidden {
    visibility: hidden;
  }
  .tiles {
    transition: opacity 0.15s;
  }
  .grid {
    position: absolute;
    inset: 0;
    pointer-events: none;
    background-image: linear-gradient(to right, rgba(0, 0, 0, 0.35) 1px, transparent 1px),
      linear-gradient(to bottom, rgba(0, 0, 0, 0.35) 1px, transparent 1px),
      linear-gradient(to right, rgba(0, 0, 0, 0.12) 1px, transparent 1px),
      linear-gradient(to bottom, rgba(0, 0, 0, 0.12) 1px, transparent 1px);
    background-size:
      var(--c) var(--c),
      var(--c) var(--c),
      var(--s) var(--s),
      var(--s) var(--s);
  }
  .ev {
    position: absolute;
    display: grid;
    place-items: center;
    box-sizing: border-box;
    border: 2px solid rgba(0, 0, 0, 0.7);
    border-radius: 4px;
    color: #fff;
    font-weight: 800;
    line-height: 1;
    text-shadow: 0 1px 1px #0008;
    cursor: grab;
    min-width: 6px;
    min-height: 6px;
  }
  .mirror {
    transform: scaleX(-1);
  }
  .ev.sprite {
    background: transparent !important;
    border-color: transparent;
    overflow: visible;
  }
  .person {
    position: absolute;
    bottom: 0;
    image-rendering: pixelated;
    pointer-events: none;
  }
  .ev.sprite.on {
    outline-offset: -1px;
  }
  .flag {
    position: absolute;
    top: -60%;
    right: -30%;
    min-width: 0.9em;
    padding: 0 0.15em;
    border-radius: 0.5em;
    background: #ff4d4d;
    border: 1px solid #0008;
    font-size: 0.8em;
    text-align: center;
  }
  .badge.pic {
    background: var(--bg);
    image-rendering: pixelated;
  }
  .look {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0.2rem 0.5rem;
    text-align: left;
  }
  .look img,
  .sprite-pick img {
    width: 32px;
    height: 32px;
    image-rendering: pixelated;
  }
  .sprites {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(40px, 1fr));
    gap: 2px;
    max-height: 16rem;
    overflow-y: auto;
    border: 2px solid var(--outline);
    border-radius: var(--radius-s);
    padding: 2px;
  }
  .sprite-pick {
    padding: 2px;
    box-shadow: none;
    background: transparent;
    border: 2px solid transparent;
  }
  .sprite-pick.on {
    border-color: var(--gold);
  }
  .zoomer {
    display: flex;
    align-items: center;
  }
  .zoomer button {
    padding: 0.2rem 0.5rem;
  }
  .zoomer .zoom {
    min-width: 3.5rem;
    font-variant-numeric: tabular-nums;
  }
  .banner {
    position: absolute;
    top: 0.6rem;
    left: 50%;
    transform: translateX(-50%);
    padding: 0.3rem 0.8rem;
    font-size: 0.85rem;
    pointer-events: none;
    z-index: 20;
  }
  .preview {
    position: absolute;
    right: 0.75rem;
    bottom: 0.75rem;
    margin: 0;
    padding: 0.3rem;
    z-index: 20;
    pointer-events: none;
  }
  .frames {
    display: grid;
  }
  .frames img {
    grid-area: 1 / 1;
    visibility: hidden;
  }
  .frames img.on {
    visibility: visible;
  }
  .preview img {
    display: block;
    width: 384px;
    height: 288px;
    image-rendering: pixelated;
  }
  .preview figcaption {
    font-size: 0.75rem;
    padding: 0.15rem 0.2rem 0;
  }
  .does h3 {
    margin: 0.3rem 0;
    font-size: 0.9rem;
  }
  .line {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
    margin-bottom: 0.4rem;
  }
  .line textarea {
    width: 100%;
    resize: vertical;
    font: inherit;
    font-size: 0.85rem;
  }
  .effects {
    margin: 0;
    padding-left: 1.1rem;
    font-size: 0.85rem;
  }
  .link {
    padding: 0;
    background: none;
    box-shadow: none;
    border: none;
    color: var(--accent, inherit);
    text-decoration: underline;
    cursor: pointer;
  }
  .prop-mark {
    position: absolute;
    box-sizing: border-box;
    border: 2px solid rgba(255, 140, 0, 0.95);
    outline: 1px solid #0007;
    border-radius: 2px;
    background: rgba(255, 140, 0, 0.08);
    cursor: grab;
    z-index: 1;
  }
  .prop-mark:hover {
    background: rgba(255, 140, 0, 0.3);
  }
  .prop-mark.on {
    border-color: var(--gold);
    background: color-mix(in srgb, var(--gold) 25%, transparent);
    outline-color: var(--outline);
    z-index: 4;
  }
  .prop-pic {
    width: 2rem;
    height: 2rem;
    object-fit: contain;
    flex: none;
  }
  .tool-hint {
    margin: 0.5rem 0 0;
  }
  .kind:hover,
  .sprite-pick:hover {
    background: color-mix(in srgb, var(--gold) 20%, transparent);
  }
  .kind {
    width: 100%;
  }
  .prop-mark.passive {
    pointer-events: none;
  }
  .prop-badge,
  .dot.prop {
    background: rgba(255, 140, 0, 0.85);
  }
  .ev.passive {
    pointer-events: none;
    opacity: 0.7;
  }
  .ev.npc,
  .dot.npc,
  .badge.npc {
    background: #3aa0ff;
    border-radius: 50%;
  }
  .ev.trainer,
  .badge.trainer {
    background: #ff4d4d;
  }
  .ev.warp,
  .dot.warp,
  .badge.warp {
    background: rgba(140, 90, 255, 0.85);
  }
  .ev.pos,
  .dot.pos,
  .badge.pos {
    background: rgba(255, 200, 40, 0.35);
    border-style: dashed;
    border-color: rgba(200, 140, 0, 0.9);
  }
  .ev.bg,
  .dot.bg,
  .badge.bg {
    background: #2fcf8f;
  }
  .ev.item,
  .dot.item,
  .badge.item {
    background: #f0a020;
  }
  .ev:hover {
    filter: brightness(1.15);
    z-index: 3;
  }
  .ev.on {
    outline: 3px solid var(--gold);
    outline-offset: 1px;
    z-index: 4;
  }
  .handle {
    position: absolute;
    right: -6px;
    bottom: -6px;
    width: 12px;
    height: 12px;
    background: var(--gold);
    border: 2px solid var(--outline);
    border-radius: 3px;
    cursor: nwse-resize;
  }
  .dot {
    display: inline-block;
    flex: none;
    width: 10px;
    height: 10px;
    border-radius: 3px;
  }
  .sel {
    position: absolute;
    pointer-events: none;
    border: 2px dashed var(--gold);
    background: color-mix(in srgb, var(--gold) 18%, transparent);
    z-index: 2;
  }
  .sel.moving {
    background: color-mix(in srgb, var(--gold) 35%, transparent);
  }
  .sel.box {
    border-style: solid;
  }
  .cursor {
    position: absolute;
    pointer-events: none;
    border: 2px solid var(--gold);
    z-index: 2;
  }
  .tip {
    position: absolute;
    pointer-events: none;
    padding: 0.2rem 0.5rem;
    font-size: 0.8rem;
    white-space: nowrap;
    z-index: 10;
  }
  .panel {
    border-left: 2px solid var(--outline);
    overflow-y: auto;
    overflow-x: hidden;
    padding: 0.75rem;
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
    min-height: 0;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 0.6rem;
  }
  .title {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .title strong {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .badge {
    display: grid;
    place-items: center;
    flex: none;
    width: 2rem;
    height: 2rem;
    border-radius: 6px;
    border: 2px solid var(--outline);
    color: #fff;
    font-weight: 800;
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
    font-size: 0.85rem;
    min-width: 0;
  }
  /* Side by side in a row they share the width; in the panel they take
     only their own height. */
  .row .field {
    flex: 1;
  }
  .panel > * {
    flex: none;
  }
  .field > span {
    color: var(--muted);
  }
  .field select,
  .field input {
    width: 100%;
  }
  section details summary {
    cursor: pointer;
    font-size: 0.85rem;
  }
  .fields {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 0.4rem;
    margin: 0.5rem 0;
  }
  .fields label {
    display: flex;
    flex-direction: column;
    font-size: 0.75rem;
    min-width: 0;
  }
  .fields input {
    width: 100%;
  }
  .fields .named {
    grid-column: 1 / -1;
    display: flex;
    flex-direction: column;
    gap: 0.15rem;
    font-size: 0.75rem;
    min-width: 0;
  }
  .fields .named select {
    width: 100%;
  }
  .effects .mini {
    width: 1.3rem;
    height: 1.3rem;
    vertical-align: middle;
    image-rendering: pixelated;
  }
  section h3 {
    margin: 0.2rem 0 0.4rem;
    font-size: 0.9rem;
  }
  .list {
    list-style: none;
    margin: 0.2rem 0 0.4rem;
    padding: 0;
  }
  .list .row-item {
    width: 100%;
    text-align: left;
  }
  .music {
    display: grid;
    grid-template-columns: 4.5rem minmax(0, 1fr) 4rem;
    align-items: center;
    gap: 0.4rem;
    margin-bottom: 0.3rem;
    font-size: 0.85rem;
  }
  .music button {
    padding: 0.2rem 0.6rem;
  }
  .ptabs {
    display: flex;
    flex-wrap: wrap;
    gap: 0.25rem;
    border-bottom: 2px solid var(--outline);
    padding-bottom: 0.5rem;
  }
  .ptabs button {
    padding: 0.2rem 0.65rem;
    font-size: 0.85rem;
  }
  .embed {
    min-width: 0;
    border-top: 2px solid var(--outline);
    padding-top: 0.6rem;
  }
  .grow {
    display: flex;
    flex-direction: column;
    flex: 1 0 auto;
  }
  .small {
    font-size: 0.8rem;
  }
  .pad {
    padding: 1rem;
  }
</style>
