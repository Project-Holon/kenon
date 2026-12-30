// What the user makes of a model: its shapes and material colors as plain
// values, and the changes of its faces. Nothing here writes into a state it
// was given, so an older one can be put back at any time.
import { toLocal, toWorld, type DrawView, type ModelData, type Vec } from "./modelView";

/// The colors of a material, as the save command names them.
const MATERIAL_COLORS = ["light", "shade", "glow"] as const;

export interface ShapeWork {
  /// The vertex of the saved shape each one takes the rest from. The shape's
  /// own come first.
  from: number[];
  pos: number[];
  uv: number[];
  /// Empty when light or the material gives the color.
  colors: number[];
  /// 512 is 1. Empty when the shape has none.
  normals: number[];
  /// Three or four vertices each.
  faces: number[][];
}
export interface Work {
  shapes: ShapeWork[];
  materials: number[][];
}
/// A face: its shape and its place in the list.
export interface FaceRef {
  shape: number;
  face: number;
}

/// Splits the triangles of a shape into its faces of three and four.
function facesOf(tris: number[], sizes: number[]): number[][] {
  let at = 0;
  return sizes.map((n) => {
    const t = tris.slice(at, at + (n - 2) * 3);
    at += t.length;
    return n === 3 ? t : [t[0], t[1], t[2], t[5]];
  });
}
/// A face as triangles.
export const fan = (f: number[]) => (f.length === 3 ? f : [f[0], f[1], f[2], f[0], f[2], f[3]]);

export const startWork = (m: ModelData): Work => ({
  shapes: m.shapes.map((s) => ({
    from: s.pos.slice(0, s.pos.length / 3).map((_, i) => i),
    pos: s.pos,
    uv: s.uv,
    colors: s.colors,
    normals: s.normals,
    faces: facesOf(s.tris, s.sizes),
  })),
  materials: m.materials.map((x) => [...x.colors]),
});

/// The state with some lists of a shape replaced.
export const withShape = (w: Work, shape: number, to: Partial<ShapeWork>): Work => ({
  ...w,
  shapes: w.shapes.map((s, i) => (i === shape ? { ...s, ...to } : s)),
});

/// The changes from `was` to `now`, as the save command takes them. A shape
/// with other faces or normals goes whole, the others vertex by vertex.
export function editsOf(was: Work, now: Work) {
  const vertices: { shape: number; vertex: number; pos?: number[]; color?: number }[] = [];
  const shapes: { shape: number; vertices: object[]; faces: number[][] }[] = [];
  now.shapes.forEach((s, shape) => {
    const old = was.shapes[shape];
    if (s === old) return;
    if (s.faces !== old.faces || s.normals !== old.normals) {
      const each = <T>(list: T[], v: number, n: number) => (list.length ? list.slice(v * n, v * n + n) : undefined);
      shapes.push({
        shape,
        vertices: s.faces.length
          ? s.from.map((from, v) => ({
              from,
              pos: each(s.pos, v, 3),
              uv: each(s.uv, v, 2),
              color: each(s.colors, v, 1)?.[0],
              normal: each(s.normals, v, 3),
            }))
          : [],
        faces: s.faces,
      });
      return;
    }
    for (let v = 0; v * 3 < s.pos.length; v++) {
      const moved = [0, 1, 2].some((k) => s.pos[v * 3 + k] !== old.pos[v * 3 + k]);
      const painted = s.colors[v] !== old.colors[v];
      if (!moved && !painted) continue;
      vertices.push({
        shape,
        vertex: v,
        pos: moved ? s.pos.slice(v * 3, v * 3 + 3) : undefined,
        color: painted ? s.colors[v] : undefined,
      });
    }
  });
  const materials = now.materials.flatMap((colors, material) =>
    colors.flatMap((color, k) => (color === was.materials[material][k] ? [] : [{ material, which: MATERIAL_COLORS[k], color }])),
  );
  return { vertices, materials, shapes };
}

/// Whether there is anything to save.
export const changed = (was: Work, now: Work): boolean =>
  now.shapes.some((s, i) => {
    const old = was.shapes[i];
    if (s === old) return false;
    const other = (a: number[], b: number[]) => a !== b && a.some((v, k) => v !== b[k]);
    return s.faces !== old.faces || s.normals !== old.normals || other(s.pos, old.pos) || other(s.colors, old.colors);
  }) || now.materials.some((m, i) => m.some((c, k) => c !== was.materials[i][k]));

const sub = (a: Vec, b: Vec) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]] as Vec;
const dot = (a: Vec, b: Vec) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const unit = (v: Vec) => {
  const n = Math.hypot(...v);
  return n > 0 ? (v.map((c) => c / n) as Vec) : v;
};
/// Twice the area of a face along the side it is seen from (Newell).
function facing(p: Vec[]): Vec {
  const n: Vec = [0, 0, 0];
  p.forEach((a, i) => {
    const b = p[(i + 1) % p.length];
    n[0] += (a[1] - b[1]) * (a[2] + b[2]);
    n[1] += (a[2] - b[2]) * (a[0] + b[0]);
    n[2] += (a[0] - b[0]) * (a[1] + b[1]);
  });
  return n;
}
const stored = (n: Vec) => unit(n).map((c) => Math.max(-512, Math.min(511, Math.round(c * 512))));
const at = (s: { pos: number[] }, v: number) => s.pos.slice(v * 3, v * 3 + 3) as Vec;
const spot = (p: Vec) => p.map((c) => Math.round(c * 256)).join();

/// Adds vertices like old ones to a shape. `make` may give each its own
/// position (in the shape's numbers) and normal.
class Grow {
  s: ShapeWork;
  constructor(base: ShapeWork) {
    this.s = {
      from: [...base.from],
      pos: [...base.pos],
      uv: [...base.uv],
      colors: [...base.colors],
      normals: [...base.normals],
      faces: [...base.faces],
    };
  }
  add(v: number, pos?: Vec, normal?: number[]): number {
    const s = this.s;
    s.from.push(s.from[v]);
    s.pos.push(...(pos ?? at(s, v)));
    if (s.uv.length) s.uv.push(...s.uv.slice(v * 2, v * 2 + 2));
    if (s.colors.length) s.colors.push(s.colors[v]);
    if (s.normals.length) s.normals.push(...(normal ?? s.normals.slice(v * 3, v * 3 + 3)));
    return s.from.length - 1;
  }
}

const TOO_FAR = "Too far. The model format cannot hold that position.";
export type Result = { work: Work; picked: Set<number>; faces: FaceRef[] } | { failure: string };
export const keyOf = (shape: number, vertex: number) => shape * 65536 + vertex;

function byShape(faces: FaceRef[]): Map<number, Set<number>> {
  const out = new Map<number, Set<number>>();
  for (const f of faces) out.set(f.shape, (out.get(f.shape) ?? new Set()).add(f.face));
  return out;
}

/// Without these faces. A shape that loses all of them goes when saved.
export function removeFaces(work: Work, faces: FaceRef[]): Result {
  let next = work;
  for (const [shape, gone] of byShape(faces)) next = withShape(next, shape, { faces: next.shapes[shape].faces.filter((_, i) => !gone.has(i)) });
  if (!next.shapes.some((s) => s.faces.length)) return { failure: "A model needs at least one face." };
  return { work: next, picked: new Set(), faces: [] };
}

/// The step in a shape's own numbers for a step in the world.
function stepped(model: ModelData, draw: DrawView, shape: number, pos: Vec, by: Vec): Vec | null {
  const step = toLocal(draw, model.shapes[shape], 0, by);
  const out = step && (pos.map((c, k) => Math.round(c + step[k])) as Vec);
  return out?.every((c) => c >= -32768 && c <= 32767) ? out : null;
}

/// The faces once more, moved by `by`. The new ones are picked.
export function duplicate(model: ModelData, draws: Map<number, DrawView>, work: Work, faces: FaceRef[], by: Vec): Result {
  let next = work;
  const picked = new Set<number>();
  const refs: FaceRef[] = [];
  for (const [shape, which] of byShape(faces)) {
    const g = new Grow(work.shapes[shape]);
    const made = new Map<number, number>();
    for (const i of which) {
      const face = work.shapes[shape].faces[i].map((v) => {
        let to = made.get(v);
        if (to === undefined) {
          const pos = stepped(model, draws.get(shape)!, shape, at(g.s, v), by);
          if (!pos) return -1;
          made.set(v, (to = g.add(v, pos)));
        }
        picked.add(keyOf(shape, to));
        return to;
      });
      if (face.includes(-1)) return { failure: TOO_FAR };
      refs.push({ shape, face: g.s.faces.push(face) - 1 });
    }
    next = withShape(next, shape, g.s);
  }
  return { work: next, picked, faces: refs };
}

/// Pulls the faces out by `far` along the way they face together, with walls
/// around them. The walls take the look of the edge they grow from.
export function extrude(model: ModelData, draws: Map<number, DrawView>, work: Work, faces: FaceRef[], far: number): Result {
  const world = (shape: number, v: number) => toWorld(draws.get(shape)!, model.shapes[shape], work.shapes[shape].pos, v);
  const all = faces.map(({ shape, face }) => {
    const f = work.shapes[shape].faces[face];
    return { shape, face, f, p: f.map((v) => world(shape, v)) };
  });
  const way = unit(all.reduce<Vec>((n, { p }) => facing(p).map((c, k) => c + n[k]) as Vec, [0, 0, 0]));
  if (!Math.hypot(...way)) return { failure: "The selected faces point in opposite directions. Extrude them one by one." };
  const by = way.map((c) => c * far) as Vec;
  // An edge that another selected face runs along the other way is inside.
  const edges = new Set<string>();
  for (const { p } of all) p.forEach((a, i) => edges.add(`${spot(a)}|${spot(p[(i + 1) % p.length])}`));
  const picked = new Set<number>();
  const refs: FaceRef[] = [];
  const grown = new Map<number, { g: Grow; made: Map<number, number> }>();
  for (const { shape, face, f, p } of all) {
    const draw = draws.get(shape)!;
    if (!grown.has(shape)) grown.set(shape, { g: new Grow(work.shapes[shape]), made: new Map() });
    const { g, made } = grown.get(shape)!;
    const top = f.map((v) => {
      let to = made.get(v);
      if (to === undefined) {
        const pos = stepped(model, draw, shape, at(g.s, v), by);
        if (!pos) return -1;
        made.set(v, (to = g.add(v, pos)));
      }
      return to;
    });
    if (top.includes(-1)) return { failure: TOO_FAR };
    f.forEach((a, i) => {
      const j = (i + 1) % f.length;
      if (edges.has(`${spot(p[j])}|${spot(p[i])}`)) return;
      const [b, c, d] = [f[j], top[j], top[i]];
      const normal = stored(facing([a, b, c, d].map((v) => at(g.s, v))));
      const wall = [a, b, c, d].map((v) => g.add(v, undefined, normal));
      g.s.faces.push(wall);
      // The upper edge moves with the faces.
      wall.slice(2).forEach((v) => picked.add(keyOf(shape, v)));
    });
    g.s.faces[face] = top;
    top.forEach((v) => picked.add(keyOf(shape, v)));
    refs.push({ shape, face });
  }
  let next = work;
  for (const [shape, { g }] of grown) next = withShape(next, shape, g.s);
  return { work: next, picked, faces: refs };
}

/// A face on three or four places, seen from `eye`. It goes into the shape
/// most of the picked vertices belong to.
export function addFace(model: ModelData, draws: Map<number, DrawView>, work: Work, picked: { key: number; p: Vec }[], eye: Vec): Result {
  const places = new Map<string, { p: Vec; keys: number[] }>();
  for (const { key, p } of picked) {
    const here = places.get(spot(p)) ?? { p, keys: [] };
    here.keys.push(key);
    places.set(spot(p), here);
  }
  const spots = [...places.values()];
  if (spots.length !== 3 && spots.length !== 4) return { failure: "Select three or four vertices." };
  const votes = new Map<number, number>();
  for (const s of spots) for (const shape of new Set(s.keys.map((k) => Math.floor(k / 65536)))) votes.set(shape, (votes.get(shape) ?? 0) + 1);
  const shape = [...votes].sort((a, b) => b[1] - a[1])[0][0];
  const draw = draws.get(shape)!;
  // Around the middle, so the sides of four do not cross.
  const middle = [0, 1, 2].map((k) => spots.reduce((n, s) => n + s.p[k], 0) / spots.length) as Vec;
  const back = unit(sub(eye, middle));
  const right = unit(sub(spots[0].p, middle).map((c, k) => c - back[k] * dot(sub(spots[0].p, middle), back)) as Vec);
  const up: Vec = [back[1] * right[2] - back[2] * right[1], back[2] * right[0] - back[0] * right[2], back[0] * right[1] - back[1] * right[0]];
  const angle = (p: Vec) => Math.atan2(dot(sub(p, middle), up), dot(sub(p, middle), right));
  const order = [...spots].sort((a, b) => angle(a.p) - angle(b.p));
  if (Math.abs(dot(facing(order.map((s) => s.p)), back)) < 1e-6) return { failure: "These vertices are in a line from here. Turn the view and try again." };
  const g = new Grow(work.shapes[shape]);
  const mine = (s: { keys: number[] }) => s.keys.find((k) => Math.floor(k / 65536) === shape);
  const like = mine(order.find((s) => mine(s) !== undefined)!)! % 65536;
  const base = toWorld(draw, model.shapes[shape], g.s.pos, like);
  const face: number[] = [];
  for (const s of order) {
    const own = mine(s);
    if (own !== undefined) face.push(g.add(own % 65536));
    else {
      const pos = stepped(model, draw, shape, at(g.s, like), sub(s.p, base));
      if (!pos) return { failure: TOO_FAR };
      face.push(g.add(like, pos));
    }
  }
  if (g.s.normals.length) {
    const n = stored(facing(face.map((v) => at(g.s, v))));
    for (const v of face) g.s.normals.splice(v * 3, 3, ...n);
  }
  const index = g.s.faces.push(face) - 1;
  return { work: withShape(work, shape, g.s), picked: new Set(face.map((v) => keyOf(shape, v))), faces: [{ shape, face: index }] };
}

/// New normals for the faces, from how they stand. `smooth` rounds edges
/// flatter than 60 degrees, as the faces around each place meet there.
export function recalculate(work: Work, faces: FaceRef[], smooth: boolean): Result {
  let next = work;
  const picked = new Set<number>();
  for (const [shape, which] of byShape(faces)) {
    const s = work.shapes[shape];
    if (!s.normals.length) continue;
    const ways = s.faces.map((f) => facing(f.map((v) => at(s, v))));
    const around = new Map<string, number[]>();
    s.faces.forEach((f, i) => f.forEach((v) => around.set(at(s, v).join(), [...(around.get(at(s, v).join()) ?? []), i])));
    const g = new Grow(s);
    const kept = new Set(s.faces.flatMap((f, i) => (which.has(i) ? [] : f)));
    const made = new Map<string, number>();
    for (const i of which) {
      const own = unit(ways[i]);
      if (!Math.hypot(...own)) continue;
      g.s.faces[i] = s.faces[i].map((v) => {
        const near = smooth ? (around.get(at(s, v).join()) ?? []).filter((j) => dot(unit(ways[j]), own) > 0.5) : [i];
        const n = stored(near.reduce<Vec>((sum, j) => ways[j].map((c, k) => c + sum[k]) as Vec, [0, 0, 0]));
        const key = `${v}|${n}`;
        let to = made.get(key);
        if (to === undefined) {
          // The first one takes the vertex itself, when nothing else does.
          if (!kept.has(v)) {
            kept.add(v);
            g.s.normals.splice(v * 3, 3, ...n);
            to = v;
          } else to = g.add(v, undefined, n);
          made.set(key, to);
        }
        return to;
      });
      g.s.faces[i].forEach((v) => picked.add(keyOf(shape, v)));
    }
    next = withShape(next, shape, g.s);
  }
  if (next === work) return { failure: "These parts have no normals. Their shading is in the vertex colors or the texture." };
  return { work: next, picked, faces };
}
