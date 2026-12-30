<script lang="ts">
  // The game's 3D models (core meshedit.rs, meshcopy.rs): turn one around,
  // pick corners, faces or whole parts, change them, and save the model as a
  // change of its archive member, or make a new model from it. Corners at
  // one place are picked together, so a seam does not open.
  import { invoke } from "@tauri-apps/api/core";
  import { onMount, tick, untrack } from "svelte";
  import { toast } from "morphe/menu.svelte";
  import { play } from "../lib/sfx";
  import MeshImport from "../lib/MeshImport.svelte";
  import ModelCopy from "../lib/ModelCopy.svelte";
  import ModelThumb from "../lib/ModelThumb.svelte";
  import VirtualList from "../lib/VirtualList.svelte";
  import {
    MODEL_ARCHIVES,
    ModelRenderer,
    axes,
    clipMatrix,
    fit,
    from,
    hex,
    project,
    toLocal,
    toWorld,
    type Camera,
    type DrawView,
    type Listed,
    type ModelData,
    type Vec,
  } from "../lib/modelView";
  import {
    addFace,
    changed,
    duplicate,
    editsOf,
    extrude,
    fan,
    keyOf,
    recalculate,
    removeFaces,
    startWork,
    withShape,
    type FaceRef,
    type Result,
    type Work,
  } from "../lib/modelEdit";
  import { objectNames } from "../lib/objectNames";

  let { readOnly, version, onSaved }: { readOnly: boolean; version: number; onSaved: () => void } = $props();

  type Open = { arc: number; index: number; at: number };

  let arc = $state(MODEL_ARCHIVES[0].id);
  let list = $state.raw<Listed[]>([]);
  // The places that use each building set, by member.
  let places = $state.raw<Record<number, string[]>>({});
  type Listing = { models: Listed[]; places: Record<number, string[]> };
  let filter = $state("");
  let current = $state<Open | null>(null);
  let model = $state.raw<ModelData | null>(null);
  let work = $state.raw<Work | null>(null);
  let saved = $state.raw<Work | null>(null);
  let undone = $state.raw<Work[]>([]);
  let done = $state.raw<Work[]>([]);
  // Picked corners: shape * 65536 + vertex.
  let picked = $state.raw<Set<number>>(new Set());
  let mode = $state<"corners" | "faces" | "parts">("corners");
  // The picked faces in Faces mode: shape * 65536 + face.
  let pickedFaces = $state.raw<Set<number>>(new Set());
  let busy = $state(false);
  let failure = $state("");
  let camera = $state<Camera>({ yaw: 0.5, pitch: 0.4, distance: 100, target: [0, 0, 0] });

  let asked = 0;
  $effect(() => {
    void version;
    const mine = ++asked;
    invoke<Listing>("model_list", { arc })
      .then((l) => {
        if (mine === asked) [list, places] = [l.models, l.places];
      })
      .catch((e) => toast(String(e)));
  });
  /// Models of the building sets by the names the map editor shows, the
  /// others by the name in their file.
  const names = $derived.by(() => {
    const out = new Map<Listed, string>();
    if (arc !== 229 && arc !== 230) return out;
    const sets = new Map<number, Listed[]>();
    for (const l of list) sets.set(l.index, [...(sets.get(l.index) ?? []), l]);
    for (const set of sets.values()) objectNames(set.map((l) => l.name)).forEach((name, i) => out.set(set[i], name));
    return out;
  });
  const nameOf = (l: Listed) => names.get(l) ?? l.name;
  /// The model's own name and its places, as its row shows them.
  const whereOf = (l: Listed) => [nameOf(l) === l.name ? "" : l.name, places[l.index]?.join(", ") ?? ""].filter(Boolean).join(" · ");
  /// How many rows read the same. Those show their file too.
  const sameRows = $derived.by(() => {
    const out = new Map<string, number>();
    for (const l of list) out.set(nameOf(l) + whereOf(l), (out.get(nameOf(l) + whereOf(l)) ?? 0) + 1);
    return out;
  });
  function rowNote(l: Listed): string {
    const where = whereOf(l);
    const file = !places[l.index]?.length || sameRows.get(nameOf(l) + where)! > 1 ? `File ${l.index}` : "";
    return [where, file].filter(Boolean).join(" · ");
  }
  const shown = $derived.by(() => {
    const f = filter.trim().toLowerCase();
    if (!f) return list;
    const there = new Set(Object.keys(places).filter((i) => places[+i].some((p) => p.toLowerCase().includes(f))));
    return list.filter(
      (l) => String(l.index) === f || there.has(String(l.index)) || l.name.toLowerCase().includes(f) || nameOf(l).toLowerCase().includes(f),
    );
  });
  const title = $derived.by(() => {
    const l = current?.arc === arc ? list.find((x) => x.index === current!.index && x.at === current!.at) : undefined;
    return l ? nameOf(l) : (model?.name ?? "3D models");
  });

  const dirty = $derived(!!saved && !!work && changed(saved, work));

  let rows = $state<{ reveal: (index: number) => void } | null>(null);
  let panel = $state<"import" | "copy" | null>(null);
  /// A copy was made: it opens.
  async function copied(to: Open) {
    onSaved();
    panel = null;
    arc = to.arc;
    try {
      const now = await invoke<Listing>("model_list", { arc: to.arc });
      [list, places] = [now.models, now.places];
      const made = now.models.find((l) => l.index === to.index && l.at === to.at);
      if (!made) return;
      filter = "";
      await open(made);
      await tick();
      rows?.reveal(shown.findIndex((l) => l.index === to.index && l.at === to.at));
    } catch (e) {
      toast(String(e));
    }
  }
  /// A mesh came in: the list and the open model are read again. Models of
  /// the member may start elsewhere now, so the model is found by its order.
  async function imported() {
    const was = current;
    onSaved();
    if (!was) return;
    const order = list.filter((l) => l.index === was.index).findIndex((l) => l.at === was.at);
    try {
      const now = await invoke<Listing>("model_list", { arc: was.arc });
      if (arc === was.arc) [list, places] = [now.models, now.places];
      const same = now.models.filter((l) => l.index === was.index)[order];
      if (current === was && arc === was.arc && same) await open(same);
    } catch (e) {
      toast(String(e));
    }
  }

  async function open(l: Listed) {
    if (dirty) return toast("Save or discard first.");
    try {
      const at = { arc, index: l.index, at: l.at };
      const m = await invoke<ModelData>("model_open", at);
      current = at;
      model = m;
      work = saved = startWork(m);
      undone = [];
      done = [];
      picked = new Set();
      pickedFaces = new Set();
      failure = "";
      void renderer?.open(m, version, () => paints++);
      frame();
      play("select");
    } catch (e) {
      toast(String(e));
    }
  }

  // Each corner in the world, once per shape (a shape drawn twice is
  // edited where it is drawn first).
  interface Corner {
    key: number;
    p: Vec;
    draw: DrawView;
  }
  const drawOf = $derived.by(() => {
    const out = new Map<number, DrawView>();
    for (const d of model?.draws ?? []) if (!out.has(d.shape)) out.set(d.shape, d);
    return out;
  });
  const corners = $derived.by(() => {
    const out: Corner[] = [];
    if (!model || !work) return out;
    for (const [shape, draw] of drawOf) {
      if (model.shapes[shape].locked) continue;
      const { pos, faces } = work.shapes[shape];
      // A vertex whose faces are gone does not show.
      for (const v of new Set(faces.flat())) out.push({ key: keyOf(shape, v), p: toWorld(draw, model.shapes[shape], pos, v), draw });
    }
    return out;
  });
  const chosen = $derived(corners.filter((c) => picked.has(c.key)));
  const box = $derived.by(() => {
    if (!chosen.length) return null;
    const lo: Vec = [...chosen[0].p];
    const hi: Vec = [...chosen[0].p];
    for (const { p } of chosen)
      for (let k = 0; k < 3; k++) {
        lo[k] = Math.min(lo[k], p[k]);
        hi[k] = Math.max(hi[k], p[k]);
      }
    return { lo, hi, center: [0, 1, 2].map((k) => (lo[k] + hi[k]) / 2) as Vec };
  });
  const spots = $derived(new Set(chosen.map((c) => place(c.p))).size);
  const lockedParts = $derived(model?.shapes.filter((s) => s.locked).length ?? 0);
  const shapeOf = (key: number) => Math.floor(key / 65536);
  const pickedShapes = $derived(new Set(chosen.map((c) => shapeOf(c.key))));
  /// The faces the buttons work on: the picked ones, else those with all
  /// their vertices picked.
  const faces = $derived.by(() => {
    if (!work) return [];
    if (mode === "faces") return [...pickedFaces].map((k): FaceRef => ({ shape: shapeOf(k), face: k % 65536 }));
    const out: FaceRef[] = [];
    for (const shape of pickedShapes)
      work.shapes[shape].faces.forEach((f, face) => {
        if (f.every((v) => picked.has(keyOf(shape, v)))) out.push({ shape, face });
      });
    return out;
  });
  const bends = $derived([...pickedShapes].some((s) => model!.shapes[s].bends));
  function place(p: Vec) {
    return p.map((v) => Math.round(v * 256)).join();
  }

  /// Camera in front of the model, all of it in view.
  function frame() {
    if (!model || !work) return;
    camera = fit(model, work, 0.5, 0.4, width / Math.max(1, height)) ?? camera;
  }

  // Changes. `remember` keeps the state before one for Undo.
  function remember(before: Work) {
    undone = [...undone.slice(-99), before];
    done = [];
  }
  /// The selection after a step back or forth: faces may have other places.
  function settle() {
    pickedFaces = new Set();
    if (mode === "faces") picked = new Set();
  }
  function undo() {
    if (!undone.length || !work) return;
    settle();
    done = [...done, work];
    work = undone[undone.length - 1];
    undone = undone.slice(0, -1);
  }
  function redo() {
    if (!done.length || !work) return;
    settle();
    undone = [...undone, work];
    work = done[done.length - 1];
    done = done.slice(0, -1);
  }
  /// `base` with the picked corners where `to` puts them. Null when a
  /// corner cannot go there.
  function placed(base: Work, points: Corner[], to: (p: Vec) => Vec): Work | null {
    if (!model) return null;
    failure = "";
    const moved = new Map<number, number[]>();
    for (const c of points) {
      const p = to(c.p);
      const [shape, v] = [shapeOf(c.key), c.key % 65536];
      const old = base.shapes[shape].pos;
      const pos = moved.get(shape) ?? [...old];
      moved.set(shape, pos);
      const step = toLocal(c.draw, model.shapes[shape], v, [0, 1, 2].map((k) => p[k] - c.p[k]) as Vec);
      const out = step?.map((s, k) => Math.round(old[v * 3 + k] + s));
      if (!out || out.some((x) => !(x >= -32768 && x <= 32767))) {
        failure = "Too far. The model format cannot hold that position.";
        return null;
      }
      out.forEach((x, k) => (pos[v * 3 + k] = x));
    }
    let next = base;
    for (const [shape, pos] of moved) next = withShape(next, shape, { pos });
    return next;
  }
  function change(to: (p: Vec) => Vec) {
    if (!work || !chosen.length) return;
    const next = placed(work, chosen, to);
    if (!next) return;
    remember(work);
    work = next;
  }
  function moveTo(axis: number, value: number) {
    if (!box || !Number.isFinite(value)) return;
    const by = value - box.center[axis];
    if (Math.abs(by) > 0.0005) change((p) => p.map((c, k) => (k === axis ? c + by : c)) as Vec);
  }
  let percent = $state<[number, number, number]>([100, 100, 100]);
  function resize() {
    if (!box) return;
    const c = box.center;
    const f = percent.map((v) => (Number.isFinite(v) ? v / 100 : 1));
    if (f.every((v) => v === 1)) return;
    change((p) => p.map((v, k) => c[k] + (v - c[k]) * f[k]) as Vec);
    percent = [100, 100, 100];
  }

  /// Does something to the faces, as one step for Undo.
  function shape(make: () => Result) {
    if (!model || !work) return;
    const r = make();
    if ("failure" in r) {
      failure = r.failure;
      return;
    }
    failure = "";
    remember(work);
    work = r.work;
    picked = r.picked;
    pickedFaces = new Set(r.faces.map((f) => keyOf(f.shape, f.face)));
  }
  let far = $state(4);
  const erase = () => faces.length && shape(() => removeFaces(work!, faces));
  // The copy stands beside the faces, so it can be seen and picked.
  const again = () => faces.length && shape(() => duplicate(model!, drawOf, work!, faces, [Math.max(1, box!.hi[0] - box!.lo[0]), 0, 0]));
  const pull = () => shape(() => extrude(model!, drawOf, work!, faces, Number.isFinite(far) ? far : 0));
  const join = () => {
    const back = axes(camera)[2];
    const eye = camera.target.map((c, k) => c + back[k] * camera.distance) as Vec;
    shape(() => addFace(model!, drawOf, work!, chosen, eye));
  };
  const shine = (smooth: boolean) => shape(() => recalculate(work!, faces, smooth));

  // Parts taken from a saved model, to put into this or another one.
  let taken = $state.raw<{ from: Open; shapes: number[]; name: string } | null>(null);
  function take() {
    if (!current || !pickedShapes.size) return;
    if (dirty) return toast("Save or discard first.");
    taken = { from: current, shapes: [...pickedShapes], name: title };
    play("select");
    toast(taken.shapes.length === 1 ? "Part copied" : `${taken.shapes.length} parts copied`);
  }
  async function give() {
    if (!current || !model || !taken || readOnly) return;
    if (dirty) return toast("Save or discard first.");
    const free = [...drawOf].filter(([s, d]) => !d.billboard && !model!.shapes[s].locked).map(([s]) => s);
    const host = free.find((s) => pickedShapes.has(s)) ?? free[0];
    if (host === undefined) return toast("Nothing can hang on this model.");
    busy = true;
    const was = current;
    const first = model.shapes.length;
    try {
      const { from } = taken;
      const same = from.arc === was.arc && from.index === was.index;
      for (const s of taken.shapes) {
        await invoke("model_put_part", { from: [from.arc, from.index, from.at, s], to: [was.arc, was.index, was.at, host] });
        // Models behind the one that grew start elsewhere now.
        if (same && from.at > was.at) {
          const now = await invoke<Listing>("model_list", { arc: was.arc });
          const order = list.filter((l) => l.index === from.index).findIndex((l) => l.at === from.at);
          const at = now.models.filter((l) => l.index === from.index)[order]?.at;
          if (at === undefined) break;
          taken = { ...taken, from: { ...from, at } };
          [list, places] = [now.models, now.places];
          from.at = at;
        }
      }
      play("save");
    } catch (e) {
      toast(String(e));
    } finally {
      busy = false;
      await imported();
      mode = "parts";
      picked = new Set(corners.filter((c) => shapeOf(c.key) >= first).map((c) => c.key));
    }
  }

  const paintable = $derived(chosen.filter((c) => work!.shapes[shapeOf(c.key)].colors.length));
  const vertexColor = $derived(paintable.length ? work!.shapes[shapeOf(paintable[0].key)].colors[paintable[0].key % 65536] : 0);
  function paint(text: string) {
    if (!work || !paintable.length) return;
    let next = work;
    for (const s of new Set(paintable.map((c) => shapeOf(c.key)))) {
      const colors = [...work.shapes[s].colors];
      for (const c of paintable) if (shapeOf(c.key) === s) colors[c.key % 65536] = from(text);
      next = withShape(next, s, { colors });
    }
    remember(work);
    work = next;
  }
  // What each material color does, in the order of the data.
  const TINTS = [
    { name: "Light", hint: "Color where light falls on the surface" },
    { name: "Shade", hint: "Color on every side, lit or not" },
    { name: "Glow", hint: "Added at all times. White hides the other two." },
  ];
  /// Materials with a color that shows, of the picked parts, else all, and
  /// which of their colors do.
  const materials = $derived.by(() => {
    if (!model) return [];
    const shapes = pickedShapes;
    const out = new Map<number, Set<number>>();
    for (const d of model.draws) {
      const shape = model.shapes[d.shape];
      const m = model.materials[d.material];
      if ((shapes.size && !shapes.has(d.shape)) || shape.colors.length) continue;
      const used = !shape.normals.length ? (m.fills ? [0] : []) : m.lightMask ? [0, 1, 2] : [2];
      const has = out.get(d.material) ?? new Set();
      for (const k of used) if (m.own[k]) has.add(k);
      if (has.size) out.set(d.material, has);
    }
    return [...out].map(([id, used]) => ({ id, used: [...used].sort() }));
  });
  function tint(material: number, which: number, text: string) {
    if (!work) return;
    const materials = work.materials.map((m, i) => (i === material ? m.map((c, k) => (k === which ? from(text) : c)) : m));
    remember(work);
    work = { ...work, materials };
  }

  function discard() {
    if (!work || !saved) return;
    settle();
    remember(work);
    work = saved;
    failure = "";
  }
  async function save() {
    if (!current || !dirty || !work || !saved) return;
    busy = true;
    const now = work;
    const edits = editsOf(saved, now);
    try {
      await invoke("model_save", { ...current, edits });
      saved = now;
      play("save");
      toast(`Saved ${title}`);
      // With other faces the file numbers its vertices anew.
      if (edits.shapes.length) {
        const view = camera;
        await imported();
        camera = view;
      } else onSaved();
    } catch (e) {
      toast(String(e));
    } finally {
      busy = false;
    }
  }

  // The picture.
  let canvas = $state<HTMLCanvasElement | null>(null);
  let renderer = $state.raw<ModelRenderer | null>(null);
  let width = $state(600);
  let height = $state(400);
  let paints = $state(0);
  const matrix = $derived(clipMatrix(camera, width / Math.max(1, height)));
  const AXES: { name: string; color: number[] }[] = [
    { name: "X", color: [0.95, 0.35, 0.35, 1] },
    { name: "Y", color: [0.35, 0.85, 0.4, 1] },
    { name: "Z", color: [0.4, 0.6, 1, 1] },
  ];
  /// The handles at the middle of the selection: their ends in the world.
  const handles = $derived.by(() => {
    if (!box || readOnly) return [];
    const c = box.center;
    return AXES.map((_, k) => c.map((v, i) => (i === k ? v + camera.distance * 0.13 : v)) as Vec);
  });

  onMount(() => {
    try {
      renderer = new ModelRenderer(canvas!);
    } catch (e) {
      failure = String(e);
    }
    const watch = new ResizeObserver(() => {
      width = canvas!.clientWidth;
      height = canvas!.clientHeight;
    });
    watch.observe(canvas!);
    return () => {
      watch.disconnect();
      renderer?.close();
    };
  });
  // Triangles are laid out again only when the model changed; a turn of the
  // camera draws the same ones.
  $effect(() => {
    if (renderer && work && model) {
      renderer.build(work);
      untrack(() => paints++);
    }
  });
  $effect(() => {
    void paints;
    if (!renderer || !canvas || !model) return;
    const ratio = devicePixelRatio;
    const [w, h] = [Math.round(width * ratio), Math.round(height * ratio)];
    if (canvas.width !== w || canvas.height !== h) {
      canvas.width = w;
      canvas.height = h;
    }
    const points: number[] = [];
    const on: number[] = [];
    for (const c of corners) {
      if (picked.has(c.key)) on.push(...c.p, 1, 0.75, 0.1, 1);
      else if (mode === "corners") points.push(...c.p, 0.1, 0.12, 0.18, 1);
    }
    const fills: number[] = [];
    if (mode === "faces" && work)
      for (const { shape, face } of faces) {
        const f = work.shapes[shape].faces[face];
        const d = drawOf.get(shape);
        if (f && d) for (const v of fan(f)) fills.push(...toWorld(d, model.shapes[shape], work.shapes[shape].pos, v), 1, 0.75, 0.1, 0.45);
      }
    const lines = handles.flatMap((end, k) => [...box!.center, ...AXES[k].color, ...end, ...AXES[k].color]);
    renderer.draw(matrix, { fills, points, picked: mode === "faces" ? [] : on, lines });
  });
  const ends = $derived(handles.map((p) => project(matrix, p, width, height)));

  // Pointer: a click picks, a drag turns, Shift and drag picks a box, the
  // right button shifts the view, an axis handle moves the selection.
  type Drag =
    | { kind: "turn" | "shift"; x: number; y: number; moved: boolean }
    | { kind: "box"; x: number; y: number; x2: number; y2: number; add: boolean }
    | { kind: "axis"; axis: number; x: number; y: number; dir: [number, number]; before: Work; points: Corner[]; label: number };
  let drag = $state.raw<Drag | null>(null);

  const spot = (e: PointerEvent | WheelEvent) => {
    const r = canvas!.getBoundingClientRect();
    return [e.clientX - r.left, e.clientY - r.top];
  };
  function down(e: PointerEvent) {
    if (!model || !work) return;
    const [x, y] = spot(e);
    canvas!.setPointerCapture(e.pointerId);
    if (e.button !== 0) drag = { kind: "shift", x, y, moved: false };
    else if (e.shiftKey) drag = { kind: "box", x, y, x2: x, y2: y, add: e.ctrlKey };
    else drag = { kind: "turn", x, y, moved: false };
  }
  function grab(e: PointerEvent, axis: number) {
    if (!box || !work) return;
    e.preventDefault();
    e.stopPropagation();
    canvas!.setPointerCapture(e.pointerId);
    const [x, y] = spot(e);
    const a = project(matrix, box.center, width, height);
    const b = project(matrix, box.center.map((v, i) => (i === axis ? v + camera.distance * 0.01 : v)) as Vec, width, height);
    // Pixels on the screen per world unit along the axis.
    const n = camera.distance * 0.01;
    const dir: [number, number] = [(b[0] - a[0]) / n, (b[1] - a[1]) / n];
    drag = { kind: "axis", axis, x, y, dir, before: work, points: chosen, label: 0 };
  }
  function move(e: PointerEvent) {
    if (!drag) return;
    const [x, y] = spot(e);
    if (drag.kind === "box") {
      drag = { ...drag, x2: x, y2: y };
    } else if (drag.kind === "axis") {
      const { dir, axis } = drag;
      const len = dir[0] ** 2 + dir[1] ** 2;
      if (len < 1e-6) return;
      const by = ((x - drag.x) * dir[0] + (y - drag.y) * dir[1]) / len;
      const next = placed(drag.before, drag.points, (p) => p.map((c, k) => (k === axis ? c + by : c)) as Vec);
      if (next) work = next;
    } else {
      const [dx, dy] = [x - drag.x, y - drag.y];
      if (!drag.moved && Math.hypot(dx, dy) < 4) return;
      if (drag.kind === "turn") {
        camera.yaw -= dx * 0.01;
        camera.pitch = Math.max(-1.55, Math.min(1.55, camera.pitch + dy * 0.01));
      } else {
        const [r, u] = axes(camera);
        const s = (camera.distance * 0.73) / height;
        camera.target = camera.target.map((c, k) => c - (r[k] * dx - u[k] * dy) * s) as Vec;
      }
      drag = { kind: drag.kind, x, y, moved: true };
    }
  }
  function up(e: PointerEvent) {
    const d = drag;
    drag = null;
    if (!d) return;
    if (d.kind === "axis") {
      if (work !== d.before) remember(d.before);
    } else if (d.kind === "box") {
      const [x0, x1] = [Math.min(d.x, d.x2), Math.max(d.x, d.x2)];
      const [y0, y1] = [Math.min(d.y, d.y2), Math.max(d.y, d.y2)];
      const hit = corners.filter((c) => {
        const [x, y, w] = project(matrix, c.p, width, height);
        return w > 0 && x >= x0 && x <= x1 && y >= y0 && y <= y1;
      });
      if (mode === "faces") {
        const inside = new Set(hit.map((c) => c.key));
        const all: number[] = [];
        for (const shape of drawOf.keys())
          work!.shapes[shape].faces.forEach((f, face) => {
            if (f.every((v) => inside.has(keyOf(shape, v)))) all.push(keyOf(shape, face));
          });
        pickFaces(all, d.add);
      } else pick(hit, d.add);
    } else if (d.kind === "turn" && !d.moved) {
      click(d.x, d.y, e.ctrlKey);
    }
  }
  /// Picks these corners and the ones at the same places, or in Parts mode
  /// the whole parts. `add` switches them in the selection.
  function pick(hit: Corner[], add: boolean) {
    let keys: number[];
    if (mode === "parts") {
      const shapes = new Set(hit.map((c) => shapeOf(c.key)));
      keys = corners.filter((c) => shapes.has(shapeOf(c.key))).map((c) => c.key);
    } else {
      const at = new Set(hit.map((c) => place(c.p)));
      keys = corners.filter((c) => at.has(place(c.p))).map((c) => c.key);
    }
    if (!add) picked = new Set(keys);
    else {
      const next = new Set(picked);
      const drop = keys.every((k) => next.has(k));
      for (const k of keys) drop ? next.delete(k) : next.add(k);
      picked = next;
    }
  }
  /// Picks these faces, with every corner at their places.
  function pickFaces(keys: number[], add: boolean) {
    const next = new Set(add ? pickedFaces : []);
    const drop = add && keys.every((k) => next.has(k));
    for (const k of keys) drop ? next.delete(k) : next.add(k);
    pickedFaces = next;
    const own = new Set([...next].flatMap((k) => work!.shapes[shapeOf(k)].faces[k % 65536].map((v) => keyOf(shapeOf(k), v))));
    pick(corners.filter((c) => own.has(c.key)), false);
  }
  function click(x: number, y: number, add: boolean) {
    if (mode === "corners") {
      const near = corners
        .map((c) => ({ c, s: project(matrix, c.p, width, height) }))
        .filter(({ s }) => s[2] > 0 && Math.hypot(s[0] - x, s[1] - y) < 10)
        .sort((a, b) => a.s[2] - b.s[2])[0];
      return pick(near ? [near.c] : [], add);
    }
    // The nearest triangle under the pointer names the face and the part.
    let best: { shape: number; face: number; depth: number } | null = null;
    for (const [shape, d] of drawOf) {
      const s = model!.shapes[shape];
      if (s.locked) continue;
      const { pos, faces } = work!.shapes[shape];
      const tris = faces.flatMap((f, face) => (f.length === 3 ? [{ face, ids: f }] : [{ face, ids: fan(f).slice(0, 3) }, { face, ids: fan(f).slice(3) }]));
      for (const { face, ids } of tris) {
        const [a, b, c] = ids.map((v) => project(matrix, toWorld(d, s, pos, v), width, height));
        if (a[2] <= 0 || b[2] <= 0 || c[2] <= 0) continue;
        const area = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
        if (!area) continue;
        const u = ((x - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (y - a[1])) / area;
        const v = ((b[0] - a[0]) * (y - a[1]) - (x - a[0]) * (b[1] - a[1])) / area;
        if (u < 0 || v < 0 || u + v > 1) continue;
        const depth = 1 / ((1 - u - v) / a[2] + u / b[2] + v / c[2]);
        if (!best || depth < best.depth) best = { shape, face, depth };
      }
    }
    if (mode === "faces") return pickFaces(best ? [keyOf(best.shape, best.face)] : [], add);
    pick(best ? corners.filter((c) => shapeOf(c.key) === best!.shape).slice(0, 1) : [], add);
  }
  function wheel(e: WheelEvent) {
    e.preventDefault();
    camera.distance *= Math.exp(e.deltaY * 0.001);
  }
  function key(e: KeyboardEvent) {
    if (!model || (e.target as HTMLElement).closest?.("input, textarea, select")) return;
    const k = e.key.toLowerCase();
    if (e.ctrlKey && k === "z" && !e.shiftKey) undo();
    else if (e.ctrlKey && (k === "y" || k === "z")) redo();
    else if (e.ctrlKey && k === "a") {
      if (mode === "faces") pickFaces([...drawOf.keys()].flatMap((shape) => work!.shapes[shape].faces.map((_, f) => keyOf(shape, f))), false);
      else picked = new Set(corners.map((c) => c.key));
    } else if (k === "escape") [picked, pickedFaces] = [new Set(), new Set()];
    else if (k === "delete" && faces.length && !bends && !readOnly && !panel) erase();
    else return;
    e.preventDefault();
  }
  function choose(to: typeof mode) {
    mode = to;
    [picked, pickedFaces] = [new Set(), new Set()];
  }
  const round = (v: number) => +v.toFixed(3);
</script>

<svelte:window onkeydown={key} />

<div class="models">
  <aside class="files">
    <div class="list-head">
      <select bind:value={arc} disabled={dirty} title={dirty ? "Save or discard first." : undefined} aria-label="Model group">
        {#each MODEL_ARCHIVES as a}<option value={a.id}>{a.label}</option>{/each}
      </select>
      <input class="search" placeholder="Search {list.length} models" title="Model name, place or file number" bind:value={filter} />
    </div>
    <VirtualList bind:this={rows} items={shown} height={60} key={(l) => `${l.index}/${l.at}`} label="Models">
      {#snippet row(l)}
        <button
          class="row-item"
          class:on={current?.arc === arc && current.index === l.index && current.at === l.at}
          onclick={() => open(l)}
        >
          <ModelThumb {arc} model={l} {version} />
          <span class="who" title={`${l.name}, file ${l.index}${places[l.index]?.length ? `\n${places[l.index].join(", ")}` : ""}`}>
            {nameOf(l)}
            <small class="muted">{rowNote(l)}</small>
          </span>
          {#if l.added}<span class="tag changed">new</span>{:else if l.changed}<span class="tag changed">changed</span>{/if}
        </button>
      {/snippet}
      {#snippet empty()}<p class="muted pad">No model matches.</p>{/snippet}
    </VirtualList>
  </aside>

  <section class="main">
    <header class="head">
      <h2 title={model?.name}>{title}</h2>
      {#if model}
        <div class="seg" role="group" aria-label="Select">
          {#each [["corners", "Vertices"], ["faces", "Faces"], ["parts", "Parts"]] as const as [to, name] (to)}
            <button aria-pressed={mode === to} class:primary={mode === to} onclick={() => choose(to)}>{name}</button>
          {/each}
        </div>
      {/if}
      <div class="spacer"></div>
      {#if model && !readOnly}
        {#each [["copy", "Make a copy"], ["import", "Import or export"]] as const as [to, name] (to)}
          <button
            aria-pressed={panel === to}
            class:primary={panel === to}
            disabled={dirty || busy}
            title={dirty ? "Save or discard first." : undefined}
            onclick={() => (panel = panel === to ? null : to)}>{name}</button
          >
        {/each}
        <button disabled={!undone.length || busy} onclick={undo} title="Ctrl+Z">Undo</button>
        <button disabled={!done.length || busy} onclick={redo} title="Ctrl+Y">Redo</button>
        <button disabled={!dirty || busy} onclick={discard}>Discard</button>
        <button class="primary" disabled={!dirty || busy} onclick={save}>Save</button>
      {/if}
    </header>
    <div class="work">
      <div class="stage">
        <canvas
          bind:this={canvas}
          class:idle={!model}
          onpointerdown={down}
          onpointermove={move}
          onpointerup={up}
          onpointercancel={() => (drag = null)}
          onwheel={wheel}
          oncontextmenu={(e) => e.preventDefault()}
        ></canvas>
        {#if !model}
          <p class="muted hint">Select a model.</p>
        {:else}
          {#each ends as [x, y, w], k}
            {#if w > 0}
              <button
                class="handle"
                style="left: {x}px; top: {y}px; background: rgb({AXES[k].color.slice(0, 3).map((c) => c * 255).join()})"
                title="Drag to move along {AXES[k].name}"
                onpointerdown={(e) => grab(e, k)}>{AXES[k].name}</button
              >
            {/if}
          {/each}
          {#if drag?.kind === "box"}
            <div
              class="band"
              style="left: {Math.min(drag.x, drag.x2)}px; top: {Math.min(drag.y, drag.y2)}px; width: {Math.abs(drag.x2 - drag.x)}px; height: {Math.abs(drag.y2 - drag.y)}px"
            ></div>
          {/if}
          <button class="reset" onclick={frame} title="Show the whole model">Reset view</button>
          <p class="keys muted">Drag: turn. Right drag: pan. Wheel: zoom. Click: select. Ctrl+click: add. Shift+drag: box select.</p>
        {/if}
      </div>
      {#if model && current && panel === "import"}
        <div class="side wide">
          <MeshImport arc={current.arc} member={current.index} at={current.at} onDone={imported} />
        </div>
      {:else if model && current && panel === "copy"}
        <div class="side wide">
          <ModelCopy from={current} name={model.name} onDone={copied} />
        </div>
      {:else if model}
        <div class="side">
          {#if failure}<p class="bad" role="alert">{failure}</p>{/if}
          {#if lockedParts}<p class="muted">{lockedParts} of {model.shapes.length} parts are not editable (unknown matrix commands).</p>{/if}
          <h4>Selection</h4>
          {#if !box}
            <p class="muted">Nothing selected.</p>
          {:else}
            <p class="muted">{spots} {spots === 1 ? "vertex" : "vertices"}, {faces.length} {faces.length === 1 ? "face" : "faces"}</p>
            <div class="grid" title="Center of the selection. A map tile is 16 units.">
              <span class="name">Position</span>
              {#each AXES as a, k}
                <label><span>{a.name}</span>
                  <input type="number" step="0.5" disabled={readOnly} value={round(box.center[k])} onchange={(e) => moveTo(k, e.currentTarget.valueAsNumber)} />
                </label>
              {/each}
            </div>
            {#if spots > 1 && !readOnly}
              <div class="grid">
                <span class="name">Scale (%)</span>
                {#each AXES as a, k}
                  <label><span>{a.name}</span><input type="number" step="5" bind:value={percent[k]} /></label>
                {/each}
                <button onclick={resize}>Apply scale</button>
              </div>
            {/if}
            {#if !paintable.length && !materials.length}<p class="muted">Color comes from the texture.</p>{/if}
            {#if paintable.length}
              <label class="color">
                <input type="color" value={hex(vertexColor)} disabled={readOnly} onchange={(e) => paint(e.currentTarget.value)} />
                Vertex color
              </label>
            {/if}
          {/if}
          {#if box && !readOnly}
            <h4>Faces</h4>
            {#if bends}
              <p class="muted">This part bends with joints. Its vertices can move, but its faces are fixed.</p>
            {:else}
              <div class="acts">
                <button disabled={!faces.length} onclick={erase} title="Delete key">Delete</button>
                <button disabled={!faces.length} onclick={again}>Duplicate</button>
                <button disabled={spots !== 3 && spots !== 4} onclick={join} title="Select 3 or 4 vertices. The face looks toward you.">Add face</button>
              </div>
              <div class="pull">
                <button disabled={!faces.length} onclick={pull}>Extrude</button>
                <label>by <input type="number" step="1" bind:value={far} /></label>
                <span class="muted">16 is one tile</span>
              </div>
              {#if [...pickedShapes].some((s) => work!.shapes[s].normals.length)}
                <span class="muted small">Recalculate normals</span>
                <div class="acts" title="Sets how light falls on the selected faces, from the way they stand now.">
                  <button disabled={!faces.length} onclick={() => shine(false)}>Flat</button>
                  <button disabled={!faces.length} onclick={() => shine(true)}>Smooth</button>
                </div>
              {/if}
            {/if}
          {/if}
          {#if !readOnly && (taken || (mode === "parts" && pickedShapes.size))}
            <h4>Parts</h4>
            <div class="acts">
              <button disabled={!pickedShapes.size || busy} onclick={take}>Copy part</button>
              <button disabled={!taken || busy || dirty} title={dirty ? "Save or discard first." : undefined} onclick={give}>Paste part</button>
            </div>
            {#if taken}<p class="muted">Copied from {taken.name}. Pasting saves the model at once.</p>{/if}
          {/if}
          {#if materials.length}
            <h4>Material colors</h4>
            {#each materials as { id, used } (id)}
              <p class="mat">{model.materials[id].name}</p>
              <div class="tints">
                {#each used as k (k)}
                  <label title={TINTS[k].hint}>
                    <input type="color" value={hex(work!.materials[id][k])} disabled={readOnly} onchange={(e) => tint(id, k, e.currentTarget.value)} />
                    {TINTS[k].name}
                  </label>
                {/each}
              </div>
            {/each}
          {/if}
        </div>
      {/if}
    </div>
  </section>
</div>

<style>
  .models {
    display: grid;
    grid-template-columns: 17rem minmax(0, 1fr);
    height: 100%;
  }
  .files {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    grid-template-rows: auto minmax(0, 1fr);
    border-right: 2px solid var(--outline);
    min-height: 0;
  }
  .files .list-head {
    flex-direction: column;
    padding: 0.5rem;
  }
  .files select {
    width: 100%;
    min-width: 0;
  }
  .files .search {
    flex: none;
  }
  .row-item {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    width: 100%;
    height: 100%;
    padding: 0 0.8rem;
    text-align: left;
    background: none;
    border: none;
    box-shadow: none;
  }
  .row-item.on {
    background: color-mix(in srgb, var(--accent) 18%, transparent);
  }
  .who {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .who small {
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
    font-weight: 400;
  }
  .main {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    grid-template-rows: auto minmax(0, 1fr);
    min-width: 0;
    min-height: 0;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 0.5rem 0.8rem;
    padding: 0.75rem 1rem;
    border-bottom: 2px solid var(--outline);
  }
  .head button {
    flex: none;
    white-space: nowrap;
  }
  .head h2 {
    flex: 0 1 auto;
    min-width: 0;
    margin: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .spacer {
    flex: 1;
  }
  .seg {
    display: flex;
    gap: 0.25rem;
  }
  .work {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    min-height: 0;
  }
  .stage {
    position: relative;
    overflow: hidden;
    min-height: 0;
    background: #8fa3b8;
  }
  canvas {
    display: block;
    width: 100%;
    height: 100%;
    cursor: grab;
    touch-action: none;
  }
  canvas.idle {
    visibility: hidden;
  }
  .hint {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    margin: 0;
    background: var(--panel);
  }
  .reset {
    position: absolute;
    top: 0.6rem;
    right: 0.6rem;
    padding: 0.25rem 0.55rem;
    font-size: 0.85rem;
  }
  .keys {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    margin: 0;
    padding: 0.3rem 0.7rem;
    font-size: 0.8rem;
    background: color-mix(in srgb, var(--panel) 85%, transparent);
    pointer-events: none;
  }
  .handle {
    position: absolute;
    width: 22px;
    height: 22px;
    padding: 0;
    transform: translate(-50%, -50%);
    border-radius: 50%;
    border: 2px solid #10141c;
    box-shadow: none;
    color: #10141c;
    font-size: 0.75rem;
    font-weight: 800;
    line-height: 1;
    cursor: move;
    touch-action: none;
  }
  .band {
    position: absolute;
    border: 1px solid var(--accent);
    background: color-mix(in srgb, var(--accent) 20%, transparent);
    pointer-events: none;
  }
  .side {
    width: 15rem;
    padding: 0.8rem;
    overflow-y: auto;
    border-left: 2px solid var(--outline);
  }
  .side.wide {
    width: 25rem;
  }
  .side h4 {
    margin: 0.4rem 0 0.3rem;
  }
  .side p {
    margin: 0 0 0.5rem;
    font-size: 0.88rem;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 0.3rem;
    margin-bottom: 0.7rem;
  }
  .grid .name,
  .grid button {
    grid-column: 1 / -1;
  }
  .grid .name {
    font-size: 0.85rem;
    color: var(--muted);
  }
  .grid label {
    display: grid;
    font-size: 0.78rem;
    color: var(--muted);
  }
  .grid input {
    width: 100%;
    padding: 0.15rem 0.3rem;
    font-size: 0.88rem;
  }
  .acts,
  .pull {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.35rem;
    margin-bottom: 0.5rem;
    font-size: 0.85rem;
  }
  .acts button,
  .pull button {
    padding: 0.25rem 0.55rem;
    font-size: 0.85rem;
  }
  .small {
    font-size: 0.85rem;
  }
  .pull input {
    width: 4rem;
    padding: 0.15rem 0.3rem;
  }
  .color {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    margin-bottom: 0.35rem;
    font-size: 0.88rem;
    overflow-wrap: anywhere;
  }
  .side .mat {
    margin: 0.3rem 0 0.15rem;
    overflow-wrap: anywhere;
  }
  .tints {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 0.3rem;
    margin-bottom: 0.5rem;
  }
  .tints label {
    display: grid;
    gap: 0.1rem;
    font-size: 0.78rem;
    color: var(--muted);
  }
  .tints input {
    width: 100%;
  }
  .bad {
    color: var(--bad);
  }
  .pad {
    padding: 1rem;
  }
</style>
