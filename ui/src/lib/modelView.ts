// The model editor's data (core meshedit.rs), its camera and its WebGL
// drawing. World units are the game's: 16 to a map tile, y up, z south.
import data from "../../../core/src/archives.json";
import { asset } from "./backend";
import { fan, type Work } from "./modelEdit";

export interface ShapeView {
  pos: number[];
  uv: number[];
  colors: number[];
  /// Per vertex, 512 is 1. Empty: lights leave the shape alone.
  normals: number[];
  tris: number[];
  /// The vertices of each face: 3, or 4 for one of two triangles.
  sizes: number[];
  /// Which matrix of the draw each vertex takes. Empty: the first.
  slots: number[];
  locked: boolean;
  /// Its faces cannot change: it bends with joints.
  bends: boolean;
}
export interface MaterialView {
  name: string;
  texture: { path: string; width: number; height: number } | null;
  alpha: number;
  cull: "both" | "front" | "back" | "none";
  repeat: [boolean, boolean];
  flip: [boolean, boolean];
  /// Light, shade and glow, and which of them the game takes from here.
  colors: [number, number, number];
  own: [boolean, boolean, boolean];
  fills: boolean;
  lightMask: number;
}
export interface DrawView {
  shape: number;
  material: number;
  matrices: number[][];
  billboard: string | null;
}
export interface ModelData {
  name: string;
  shapes: ShapeView[];
  materials: MaterialView[];
  draws: DrawView[];
}

export type Vec = [number, number, number];

const BUILDINGS = [
  { id: 229, label: "Buildings and props, outdoors" },
  { id: 230, label: "Buildings and props, indoors" },
];
/// The archives that hold models, buildings first.
export const MODEL_ARCHIVES: { id: number; label: string }[] = [
  ...BUILDINGS,
  ...(data.archives as unknown as { id: number; label: string; formats?: Record<string, number> }[])
    .filter((a) => a.formats?.NSBMD)
    .map((a) => ({ id: a.id, label: a.label })),
];

/// A model in a list (core meshedit.rs `Listed`).
export interface Listed {
  index: number;
  at: number;
  name: string;
  changed: boolean;
  /// The mod added it to its set.
  added: boolean;
  /// Another value when the model or its textures change.
  stamp: string;
}

/// Vertex `v` of a drawn shape in the world.
export function toWorld(d: DrawView, shape: ShapeView, pos: number[], v: number): Vec {
  const m = d.matrices[shape.slots[v] ?? shape.slots[0] ?? 0];
  const [x, y, z] = [pos[v * 3] / 4096, pos[v * 3 + 1] / 4096, pos[v * 3 + 2] / 4096];
  return [0, 1, 2].map((k) => x * m[k] + y * m[3 + k] + z * m[6 + k] + m[9 + k]) as Vec;
}

/// The step (1/4096 units) that moves vertex `v` by `by` in the world, or
/// null when its joint squashes an axis to nothing.
export function toLocal(d: DrawView, shape: ShapeView, v: number, by: Vec): Vec | null {
  const m = d.matrices[shape.slots[v] ?? shape.slots[0] ?? 0];
  const [a, b, c, e, f, g, h, i, j] = m;
  const det = a * (f * j - g * i) - b * (e * j - g * h) + c * (e * i - f * h);
  if (Math.abs(det) < 1e-12) return null;
  const inv = [f * j - g * i, c * i - b * j, b * g - c * f, g * h - e * j, a * j - c * h, c * e - a * g, e * i - f * h, b * h - a * i, a * f - b * e];
  const s = 4096 / det;
  return [0, 1, 2].map((k) => (by[0] * inv[k] + by[1] * inv[3 + k] + by[2] * inv[6 + k]) * s) as Vec;
}

export const hex = (c: number) =>
  `#${[0, 5, 10].map((s) => Math.round((((c >> s) & 31) * 255) / 31).toString(16).padStart(2, "0")).join("")}`;
export const from = (text: string) =>
  [1, 3, 5].reduce((out, at, k) => out | (Math.round((parseInt(text.slice(at, at + 2), 16) * 31) / 255) << (k * 5)), 0);

export interface Camera {
  yaw: number;
  pitch: number;
  distance: number;
  target: Vec;
}

const FOV = 0.7;
const dot = (a: Vec, b: Vec) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];

/// The camera's axes: right, up and back.
export function axes(c: Camera): [Vec, Vec, Vec] {
  const [sy, cy, sp, cp] = [Math.sin(c.yaw), Math.cos(c.yaw), Math.sin(c.pitch), Math.cos(c.pitch)];
  return [
    [cy, 0, -sy],
    [-sy * sp, cp, -cy * sp],
    [sy * cp, sp, cy * cp],
  ];
}

/// World to clip space, column major.
export function clipMatrix(c: Camera, aspect: number): number[] {
  const [r, u, b] = axes(c);
  const eye = [0, 1, 2].map((k) => c.target[k] + b[k] * c.distance) as Vec;
  const f = 1 / Math.tan(FOV / 2);
  const near = c.distance / 100;
  const far = c.distance * 100;
  const [pa, pb] = [(far + near) / (near - far), (2 * far * near) / (near - far)];
  const out: number[] = [];
  for (let k = 0; k < 3; k++) out.push((r[k] * f) / aspect, u[k] * f, b[k] * pa, -b[k]);
  out.push((-dot(r, eye) * f) / aspect, -dot(u, eye) * f, -dot(b, eye) * pa + pb, dot(b, eye));
  return out;
}

/// A world point on a screen of w by h: x, y and the distance (w <= 0 is
/// behind the camera).
export function project(m: number[], p: Vec, w: number, h: number): Vec {
  const at = (k: number) => m[k] * p[0] + m[4 + k] * p[1] + m[8 + k] * p[2] + m[12 + k];
  const d = at(3);
  return [((at(0) / d + 1) / 2) * w, ((1 - at(1) / d) / 2) * h, d];
}

const MESH_VS = `attribute vec3 p; attribute vec2 t; attribute vec4 c; uniform mat4 m; varying vec2 vt; varying vec4 vc;
void main() { gl_Position = m * vec4(p, 1.0); vt = t; vc = c; }`;
const MESH_FS = `precision mediump float; uniform sampler2D s; varying vec2 vt; varying vec4 vc;
void main() { vec4 o = texture2D(s, vt) * vc; if (o.a < 0.02) discard; gl_FragColor = o; }`;
const DOT_VS = `attribute vec3 p; attribute vec4 c; uniform mat4 m; uniform float size; varying vec4 vc;
void main() { gl_Position = m * vec4(p, 1.0); gl_Position.z -= 0.0006 * gl_Position.w; gl_PointSize = size; vc = c; }`;
const DOT_FS = `precision mediump float; varying vec4 vc; void main() { gl_FragColor = vc; }`;

function program(gl: WebGLRenderingContext, vs: string, fs: string): WebGLProgram {
  const p = gl.createProgram()!;
  for (const [kind, text] of [[gl.VERTEX_SHADER, vs], [gl.FRAGMENT_SHADER, fs]] as const) {
    const s = gl.createShader(kind)!;
    gl.shaderSource(s, text);
    gl.compileShader(s);
    gl.attachShader(p, s);
  }
  gl.linkProgram(p);
  if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p) ?? "WebGL");
  return p;
}

// Daylight as the game's light tables come to at noon (the same numbers as
// core maprender.rs `Lights::fixed`): direction and colour of two lights.
const LIGHTS: [Vec, Vec][] = [
  [[-0.474, -0.878, -0.071], [0.75, 0.75, 0.65]],
  [[0, 0, 1], [0.2, 0.2, 0.2]],
];
/// The colour the DS gives a vertex with a normal.
function lit(mask: number, n: Vec, light: number[], shade: number[], glow: number[]): number[] {
  const out = [...glow];
  LIGHTS.forEach(([dir, color], i) => {
    if (!((mask >> i) & 1)) return;
    const angle = Math.max(0, -dot(dir, n));
    for (let k = 0; k < 3; k++) out[k] += color[k] * (light[k] * angle + shade[k]);
  });
  return out.map((v) => Math.min(1, v));
}
function normal(d: DrawView, shape: ShapeView, normals: number[], v: number): Vec {
  const m = d.matrices[shape.slots[v] ?? shape.slots[0] ?? 0];
  const [x, y, z] = normals.slice(v * 3, v * 3 + 3);
  const n = [0, 1, 2].map((k) => x * m[k] + y * m[3 + k] + z * m[6 + k]) as Vec;
  const size = Math.hypot(...n) || 1;
  return n.map((c) => c / size) as Vec;
}

/// The camera at an angle with the whole model in its middle.
export function fit(model: ModelData, work: Work, yaw: number, pitch: number, aspect: number): Camera | null {
  const all: Vec[] = [];
  for (const d of model.draws) {
    const { pos, faces } = work.shapes[d.shape];
    for (const v of new Set(faces.flat())) all.push(toWorld(d, model.shapes[d.shape], pos, v));
  }
  if (!all.length) return null;
  const side = (k: number, pick: "min" | "max") => all.reduce((n, p) => Math[pick](n, p[k]), pick === "min" ? Infinity : -Infinity);
  const [lo, hi] = (["min", "max"] as const).map((pick) => [0, 1, 2].map((k) => side(k, pick)));
  const camera: Camera = {
    yaw,
    pitch,
    distance: Math.max(0.01, Math.hypot(...lo.map((v, k) => hi[k] - v)) * 1.6),
    target: lo.map((v, k) => (v + hi[k]) / 2) as Vec,
  };
  // Nearer or further until its widest point is just inside the picture.
  for (let i = 0; i < 4; i++) {
    const m = clipMatrix(camera, aspect);
    const reach = all.reduce((n, p) => {
      const [x, y] = project(m, p, 2, 2);
      return Math.max(n, Math.abs(x - 1), Math.abs(y - 1));
    }, 0);
    camera.distance = Math.max(0.01, camera.distance * (reach / 0.9));
  }
  return camera;
}

/// Points, lines or triangles laid over the model, 7 numbers each:
/// position, colour.
export interface Marks {
  fills: number[];
  points: number[];
  picked: number[];
  lines: number[];
}

export class ModelRenderer {
  private gl: WebGLRenderingContext;
  private mesh: WebGLProgram;
  private dots: WebGLProgram;
  private buffer: WebGLBuffer;
  private white: WebGLTexture;
  private textures = new Map<number, WebGLTexture>();
  private batches: { material: number; first: number; count: number }[] = [];
  private vertices = new Float32Array();
  private model: ModelData | null = null;

  constructor(private canvas: HTMLCanvasElement) {
    const gl = canvas.getContext("webgl", { alpha: true, antialias: true, premultipliedAlpha: false });
    if (!gl) throw new Error("WebGL is not available.");
    this.gl = gl;
    this.mesh = program(gl, MESH_VS, MESH_FS);
    this.dots = program(gl, DOT_VS, DOT_FS);
    this.buffer = gl.createBuffer()!;
    this.white = gl.createTexture()!;
    gl.bindTexture(gl.TEXTURE_2D, this.white);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array([255, 255, 255, 255]));
  }

  /// Takes a new model and loads its textures, calling `loaded` after each.
  /// Ends when all are there.
  async open(model: ModelData, version: number, loaded: () => void = () => {}) {
    const gl = this.gl;
    for (const t of this.textures.values()) gl.deleteTexture(t);
    this.textures = new Map();
    this.model = model;
    const textures = this.textures;
    const each = model.materials.map(async (m, i) => {
      if (!m.texture) return;
      try {
        const answer = await fetch(asset(m.texture.path, version));
        if (!answer.ok) return;
        const image = await createImageBitmap(await answer.blob(), { premultiplyAlpha: "none" });
        if (this.textures !== textures) return;
        const t = gl.createTexture()!;
        gl.bindTexture(gl.TEXTURE_2D, t);
        gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, image);
        const wrap = (k: 0 | 1) => (!m.repeat[k] ? gl.CLAMP_TO_EDGE : m.flip[k] ? gl.MIRRORED_REPEAT : gl.REPEAT);
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, wrap(0));
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, wrap(1));
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
        textures.set(i, t);
        loaded();
      } catch {
        // Drawn without its texture.
      }
    });
    await Promise.all(each);
  }

  /// Lays out the triangles of the model as edited.
  build(work: Work) {
    const model = this.model;
    if (!model) return;
    const out: number[] = [];
    this.batches = [];
    for (const d of model.draws) {
      const shape = model.shapes[d.shape];
      const m = model.materials[d.material];
      if (m.cull === "none" || m.alpha === 0) continue;
      const { pos, uv, colors, normals, faces } = work.shapes[d.shape];
      const first = out.length / 9;
      const rgb = (c: number) => [0, 5, 10].map((s) => ((c >> s) & 31) / 31);
      const [own, shade, glow] = work.materials[d.material].map(rgb);
      const [w, h] = m.texture ? [m.texture.width, m.texture.height] : [1, 1];
      for (const face of faces) {
        const ids = fan(face);
        const p = ids.map((v) => toWorld(d, shape, pos, v));
        ids.forEach((v, k) => {
          const c = normals.length
            ? lit(m.lightMask, normal(d, shape, normals, v), own, shade, glow)
            : colors.length
              ? rgb(colors[v])
              : m.fills
                ? own
                : [1, 1, 1];
          out.push(...p[k], uv[v * 2] / w, uv[v * 2 + 1] / h, ...c, m.alpha / 31);
        });
      }
      this.batches.push({ material: d.material, first, count: out.length / 9 - first });
    }
    this.vertices = new Float32Array(out);
  }

  draw(matrix: number[], marks: Marks) {
    const gl = this.gl;
    const model = this.model;
    gl.viewport(0, 0, this.canvas.width, this.canvas.height);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    if (!model) return;
    gl.enable(gl.DEPTH_TEST);
    gl.enable(gl.BLEND);
    gl.blendFuncSeparate(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA, gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    const layout = (p: WebGLProgram, parts: [string, number][]) => {
      const stride = parts.reduce((n, [, size]) => n + size, 0) * 4;
      let at = 0;
      for (const [name, size] of parts) {
        const loc = gl.getAttribLocation(p, name);
        gl.enableVertexAttribArray(loc);
        gl.vertexAttribPointer(loc, size, gl.FLOAT, false, stride, at);
        at += size * 4;
      }
    };
    gl.useProgram(this.mesh);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.buffer);
    gl.bufferData(gl.ARRAY_BUFFER, this.vertices, gl.DYNAMIC_DRAW);
    layout(this.mesh, [["p", 3], ["t", 2], ["c", 4]]);
    gl.uniformMatrix4fv(gl.getUniformLocation(this.mesh, "m"), false, matrix);
    // Solid materials first, then the see-through ones.
    for (const clear of [false, true]) {
      gl.depthMask(!clear);
      for (const b of this.batches) {
        const m = model.materials[b.material];
        if (m.alpha < 31 !== clear) continue;
        if (m.cull === "both") gl.disable(gl.CULL_FACE);
        else {
          gl.enable(gl.CULL_FACE);
          gl.cullFace(m.cull === "front" ? gl.BACK : gl.FRONT);
        }
        gl.bindTexture(gl.TEXTURE_2D, this.textures.get(b.material) ?? this.white);
        gl.drawArrays(gl.TRIANGLES, b.first, b.count);
      }
    }
    gl.depthMask(true);
    gl.disable(gl.CULL_FACE);
    gl.disableVertexAttribArray(gl.getAttribLocation(this.mesh, "t"));

    gl.useProgram(this.dots);
    gl.uniformMatrix4fv(gl.getUniformLocation(this.dots, "m"), false, matrix);
    const over = (list: number[], kind: number, size: number, onTop: boolean) => {
      if (!list.length) return;
      if (onTop) gl.disable(gl.DEPTH_TEST);
      else gl.enable(gl.DEPTH_TEST);
      gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(list), gl.DYNAMIC_DRAW);
      layout(this.dots, [["p", 3], ["c", 4]]);
      gl.uniform1f(gl.getUniformLocation(this.dots, "size"), size * devicePixelRatio);
      gl.drawArrays(kind, 0, list.length / 7);
    };
    over(marks.fills, gl.TRIANGLES, 1, false);
    over(marks.points, gl.POINTS, 4, false);
    over(marks.picked, gl.POINTS, 7, true);
    over(marks.lines, gl.LINES, 1, true);
  }

  close() {
    this.gl.getExtension("WEBGL_lose_context")?.loseContext();
  }
}
