// The marks a Pokemon behind the player leaves on the ground, worked out as
// eidos does (sdk/marks.c, docs/footprints.md): what its body gives, and the
// settings of footprints.txt over it. Lengths are map units: a tile is 16.

export type Style = "none" | "steps" | "slither" | "drag" | "roll" | "hop";
export interface Body {
  species: number;
  /// The body form of the Pokedex search.
  form: number;
  hasPrint: boolean;
  inAir: boolean;
  foot: number;
  wide: number;
  deep: number;
}
export interface Foot {
  side: number;
  ahead: number;
  turn: number;
}
export interface Marks {
  style: Style;
  feet: number;
  cadence: number;
  stride: number;
  legs: "steps" | "game";
  size: number;
  width: number;
  length: number;
  turn: number;
  side: number;
  ahead: number;
  corner: number;
  wave: number;
  wavelength: number;
  strength: number;
  stay: number;
  fade: number;
  ground: string[];
  /// A species' number, "oval", or a picture.
  print: string;
  landings: Foot[][];
  /// The turns of `order`: feet by number, 1 front left, 2 front right, then
  /// the pair behind. None: pairs across, as a trot.
  order: number[][];
  ownPattern: boolean;
}

export const GROUNDS = ["sand", "snow", "mud", "puddle"] as const;
/// The number settings: lowest, highest, whole.
export const LIMITS = {
  feet: [1, 12, true],
  cadence: [1, 120, false],
  stride: [0, 64, false],
  size: [1, 16, false],
  width: [0, 32, false],
  length: [0, 48, false],
  turn: [-180, 180, false],
  side: [-32, 32, false],
  ahead: [-32, 32, false],
  corner: [0, 8, false],
  wave: [0, 8, false],
  wavelength: [4, 64, false],
  strength: [1, 31, true],
  stay: [0, 600, true],
  fade: [0, 600, true],
} as const satisfies Record<string, readonly [number, number, boolean]>;
export type NumberKey = keyof typeof LIMITS;

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

// By number: one body form holds both, and no table tells them apart.
const NONE = [382, 489];
const DRAG = [86, 87, 131, 363, 364, 365, 618];
const ROLL = [74, 102];
/// The feet of a body form, and what it does without a footprint.
const BODIES: Record<number, [feet: number, bare: Style]> = {
  0: [2, "roll"],
  2: [2, "hop"],
  3: [6, "steps"],
  4: [4, "steps"],
  6: [2, "drag"],
  7: [6, "drag"],
  8: [2, "drag"],
  12: [6, "slither"],
  13: [2, "drag"],
};

function byBody(m: Marks, b: Body) {
  m.style = "steps";
  m.feet = 2;
  if (NONE.includes(b.species)) m.style = "none";
  else if (DRAG.includes(b.species)) m.style = "drag";
  else if (ROLL.includes(b.species)) m.style = "roll";
  else {
    const [feet, bare] = BODIES[b.form] ?? [2, "none"];
    m.feet = feet;
    if (!b.hasPrint) m.style = bare;
  }
}

/// The sizes that go with a style.
function byStyle(m: Marks, b: Body) {
  const wide = b.wide || 14;
  const deep = b.deep || wide;
  m.width = 2 * (b.foot || clamp(wide / 4, 1.3, 8));
  m.length = m.feet > 2 ? deep * 0.55 : 0;
  m.stride = m.style === "hop" ? 16 : 0;
  if (m.style === "slither") m.size = clamp(wide * 0.2, 2, 3.5);
  else if (m.style === "drag" || m.style === "roll") m.size = clamp(wide * 0.4, 2, 7);
  else if (m.style === "hop") m.size = clamp(wide * 0.44, 2.5, 7);
  else if (m.feet <= 2) m.size = clamp(m.width * 0.8, 3, 5.5);
  else if (m.feet <= 4) m.size = clamp(m.width * 0.6, 2.5, 4.5);
  else m.size = clamp(m.width * 0.5, 2, 3.5);
  m.wave = clamp(wide * 0.13, 1, 2.25);
  m.wavelength = 16;
}

/// The feet stand in pairs from the hindmost to the foremost. The two of a
/// pair come down in turn, each pair the other way round than the one behind.
function patternOf(m: Marks) {
  if (m.style === "hop" || m.feet <= 1) {
    m.landings = [[{ side: 0, ahead: 0, turn: 0 }]];
    return;
  }
  const pairs = (m.feet + 1) >> 1;
  const foot = (pair: number, right: number): Foot => ({
    side: ((right ? 1 : -1) * m.width) / 2,
    ahead: pairs > 1 ? m.length * (pair / (pairs - 1) - 0.5) : 0,
    turn: right ? m.turn : -m.turn,
  });
  // A turn whose feet it has not is left out.
  const turns = m.order.map((t) => t.filter((n) => n <= m.feet)).filter((t, i) => t.length || !m.order[i].length);
  if (turns.some((t) => t.length)) {
    m.landings = turns.map((t) => t.map((n) => foot(pairs - 1 - ((n - 1) >> 1), (n - 1) & 1)));
    return;
  }
  m.landings = [[], []];
  for (let i = 0; i < m.feet; i++) m.landings[((i >> 1) & 1) ^ (i & 1)].push(foot(i >> 1, i & 1));
}

/// "1+2/-/3+4" as turns; [] for `pairs`, null when it is not an order.
export function readOrder(s: string): number[][] | null {
  if (s === "pairs") return [];
  const turns = s.split("/").map((t) => (t === "-" ? [] : t.split("+").map((n) => (/^[1-9]\d*$/.test(n) ? Number(n) : 0))));
  const good = turns.every((t) => t.every((n) => n >= 1 && n <= 12) && new Set(t).size === t.length);
  return good && turns.length <= 16 && turns.some((t) => t.length) ? turns : null;
}

export function calculated(b: Body): Marks {
  const m: Marks = {
    style: "none", feet: 2, cadence: 5, stride: 0, legs: "steps", size: 0, width: 0, length: 0, turn: 0, side: 0, ahead: 0,
    corner: 8, wave: 0, wavelength: 16, strength: 31, stay: 16, fade: 16, ground: [...GROUNDS],
    print: b.hasPrint ? String(b.species) : "oval", landings: [], order: [], ownPattern: false,
  };
  byBody(m, b);
  byStyle(m, b);
  patternOf(m);
  if (b.inAir) m.style = "none";
  return m;
}

/// "-3:0/3:0:15/-": null when it is not a pattern.
export function readPattern(s: string): Foot[][] | null {
  const landings = s.split("/").map((l) =>
    l === "-"
      ? []
      : l.split(/(?<=\d)\+/).map((f): Foot | null => {
          const n = f.split(":");
          const v = n.map(Number);
          if (n.length < 2 || n.length > 3 || n.some((x) => !x.trim()) || v.some((x) => !(Math.abs(x) < 1000))) return null;
          return { side: v[0], ahead: v[1], turn: v[2] ?? 0 };
        }),
  );
  if (landings.length > 16 || landings.some((l) => l.length > 12 || l.some((f) => !f))) return null;
  return landings as Foot[][];
}
const short = (v: number) => String(Math.round(v * 100) / 100);
export const printPattern = (p: Foot[][]) =>
  p.map((l) => (l.length ? l.map((f) => `${short(f.side)}:${short(f.ahead)}${f.turn ? `:${short(f.turn)}` : ""}`).join("+") : "-")).join("/");

const STYLES: Record<string, [Style, number]> = {
  none: ["none", 0], flies: ["none", 0], steps: ["steps", 0], two_feet: ["steps", 2], four_feet: ["steps", 4], many_feet: ["steps", 6],
  slither: ["slither", 0], drag: ["drag", 0], roll: ["roll", 0], hop: ["hop", 0],
};

/// A line's settings: its style word, and the others by key.
export function readLine(line: string): { style: string; set: Record<string, string> } {
  const out = { style: "", set: {} as Record<string, string> };
  for (const [i, w] of line.trim().split(/\s+/).filter(Boolean).entries()) {
    const at = w.indexOf("=");
    if (at > 0) out.set[w.slice(0, at)] = w.slice(at + 1);
    else if (!i) out.style = w;
  }
  return out;
}
export const printLine = (l: { style: string; set: Record<string, string> }) =>
  [l.style, ...Object.entries(l.set).filter(([, v]) => v !== "").map(([k, v]) => `${k}=${v}`)].filter(Boolean).join(" ");

/// Puts one line over the marks. Null when eidos would leave the line out.
export function apply(was: Marks, b: Body, line: string): Marks | null {
  const m: Marks = { ...was };
  const { style, set } = readLine(line);
  if (!style && !Object.keys(set).length) return null;
  if (style === "walks") {
    byBody(m, b);
    byStyle(m, b);
  } else if (style) {
    const s = STYLES[style];
    if (!s) return null;
    m.style = s[0];
    m.feet = s[1] || m.feet;
    byStyle(m, b);
  }
  for (const [key, v] of Object.entries(set)) {
    if (key === "pattern") {
      const p = readPattern(v);
      if (!p) return null;
      m.landings = p;
      m.ownPattern = true;
    } else if (key === "order") {
      const o = readOrder(v);
      if (!o) return null;
      m.order = o;
      m.ownPattern = false;
    } else if (key === "legs") {
      if (v !== "steps" && v !== "game") return null;
      m.legs = v;
    } else if (key === "ground") {
      const g = v.split(",").filter(Boolean);
      if (!g.length || g.some((x) => x !== "all" && !(GROUNDS as readonly string[]).includes(x))) return null;
      m.ground = g.includes("all") ? [...GROUNDS] : GROUNDS.filter((x) => g.includes(x));
    } else if (key === "print") m.print = v;
    else if (key in LIMITS) {
      const [lo, hi, whole] = LIMITS[key as NumberKey];
      const n = Number(v);
      if (v.trim() === "" || !(n >= lo && n <= hi) || (whole && !Number.isInteger(n))) return null;
      m[key as NumberKey] = n;
    }
  }
  if (!m.ownPattern) patternOf(m);
  return m;
}
