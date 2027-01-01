// A move's animation script (core/src/effscript.rs) as a timeline: what each
// command does on which track, when it starts and how long it goes on, and
// back to text. A script nobody touched comes back as it was, line by line.
//
// The clock is the game's own (its script loop, VM_Control, and the two waits):
// a command takes one frame, or none after `FramePacing 0`; `FramePacing 1`
// takes one; `WaitFrames n` takes n + 1 and a wait until idle at least two,
// and both set the pacing back to 1. FramePacing and WaitFrames are not shown:
// they are written again from the commands' times.

/// One command.
export interface Cmd {
  id: number;
  name: string;
  args: string[];
  /// Frames after its section's start.
  at: number;
  /// What the line had after a `;`.
  note: string;
  /// The comment lines before it.
  lead: string[];
}

/// A stretch of a script with no stop or jump in it: its commands have times
/// of their own, so they can be moved about freely.
export interface Section {
  id: number;
  /// The labels before it, as written.
  labels: string[];
  cmds: Cmd[];
  /// What ends it, at its own frame: a wait until something is done, a jump,
  /// the script's end; null when only a label starts the next one.
  stop: Cmd | null;
  /// The frame its stop runs at, or the next section begins at.
  end: number;
  /// The pacing it begins and ends with (1: a frame a command).
  paceIn: number;
  paceOut: number;
  /// Its lines as written, until something in it changes.
  raw: string[] | null;
}

export interface Script {
  /// The lines before the first command: comments and variants.
  head: string[];
  sections: Section[];
}

let last = 0;
const uid = () => ++last;

/// The commands that end a section.
const STOPS = new Set([
  "WaitUntilIdle",
  "WaitForBattle",
  "JumpIfValue",
  "JumpIfValuesCompare",
  "JumpIfSpritePresent",
  "Jump",
  "CallEffect",
  "Return",
  "GoToEffect",
  "EndScript",
  "end",
  "bytes",
  "text",
]);

const LINE = /^\s*([A-Za-z]\w*)\s*(.*)$/;

/// A line's words: a quoted text is one word.
function words(s: string): { args: string[]; note: string } {
  const args: string[] = [];
  let note = "";
  const re = /\s*(?:;(.*)$|("(?:[^"\\]|\\.)*")|(\S+))/gy;
  for (let m; (m = re.exec(s)); ) {
    if (m[1] !== undefined) note = m[1].trim();
    else args.push(m[2] ?? m[3]);
  }
  return { args, note };
}

/// A particle file's textures go up between two frames, and the script waits
/// for it: two frames, whatever the pacing. One already loaded takes one.
const LOADING = 2;
const cost = (c: Cmd, pace: number) => (c.name === "LoadParticles" ? LOADING : pace === 1 ? 1 : 0);

export function parse(text: string): Script {
  const lines = text.replace(/\r\n/g, "\n").split("\n");
  const head: string[] = [];
  const sections: Section[] = [];
  let cur: Section | null = null;
  let now = 0;
  let pace = 1;
  let lead: string[] = [];
  const open = (): Section => {
    now = 0;
    lead = [];
    cur = { id: uid(), labels: [], cmds: [], stop: null, end: 0, paceIn: pace, paceOut: pace, raw: [] };
    sections.push(cur);
    return cur;
  };
  for (const line of lines) {
    const t = line.trim();
    if (!cur && (!t || t.startsWith(";") || t.startsWith("variant"))) {
      head.push(line);
      continue;
    }
    let s: Section = cur ?? open();
    if (t.startsWith("@") && t.includes(":")) {
      // A label starts a section, unless the open one is still empty.
      if (s.cmds.length || now || s.stop) s = open();
      s.labels.push(t);
      s.raw!.push(line);
      continue;
    }
    if (!t) {
      s.raw!.push(line);
      continue;
    }
    if (s.stop) s = open();
    s.raw!.push(line);
    if (t.startsWith(";")) lead.push(t);
    const m = LINE.exec(t);
    if (!m || t.startsWith(";")) continue;
    const { args, note } = words(m[2]);
    const cmd: Cmd = { id: uid(), name: m[1], args, at: now, note, lead };
    if (cmd.name === "WaitFrames") {
      now += Math.max(1, Number(args[0]) || 0) + 1;
      pace = 1;
    } else if (cmd.name === "FramePacing") {
      pace = Number(args[0]) || 0;
      if (pace === 1) now += 1;
    } else {
      lead = [];
      if (STOPS.has(cmd.name)) s.stop = cmd;
      else {
        s.cmds.push(cmd);
        now += cost(cmd, pace);
      }
    }
    s.end = now;
    s.paceOut = pace;
    if (s.stop?.name.startsWith("Wait") || s.stop?.name === "EndScript") pace = 1;
  }
  return { head, sections };
}

const line = (c: Cmd) => [...c.lead.map((l) => `    ${l}`), `    ${[c.name, ...c.args].join(" ")}${c.note ? ` ; ${c.note}` : ""}`];

/// A section's lines: as written, or made from its commands' times.
export function linesOf(s: Section): string[] {
  if (s.raw) return s.raw;
  const out = [...s.labels];
  // The frame the next line runs at, and the pacing.
  let now = 0;
  let pace = s.paceIn;
  const wait = (to: number) => {
    const gap = to - now;
    if (gap <= 0) return;
    if (gap === 1) out.push("    FramePacing 1");
    else out.push(`    WaitFrames ${gap - 1}`);
    pace = 1;
    now = to;
  };
  // Commands of one frame keep their order.
  const cmds = s.cmds.map((c, i) => ({ c, i })).sort((a, b) => a.c.at - b.c.at || a.i - b.i);
  cmds.forEach(({ c }, i) => {
    wait(c.at);
    // Several on one frame: they run together.
    const next = cmds[i + 1]?.c.at ?? s.end;
    if (pace === 1 && next <= now && c.name !== "LoadParticles") {
      out.push("    FramePacing 0");
      pace = 0;
    }
    out.push(...line(c));
    now += cost(c, pace);
  });
  wait(s.end);
  // A wait sets the pacing itself; after anything else it has to be as it was.
  if (!s.stop?.name.startsWith("Wait") && s.stop?.name !== "EndScript" && pace !== s.paceOut) out.push(`    FramePacing ${s.paceOut}`);
  if (s.stop) out.push(...line(s.stop));
  return out;
}

export const text = (s: Script) => [...s.head, ...s.sections.flatMap(linesOf)].join("\n");

/// A changed section with the times its lines really give: a command that
/// cannot run as early as asked (a loading before it) runs when it can.
function settle(s: Section): Section {
  let now = 0;
  const cmds = s.cmds.map((c, i) => ({ c, i })).sort((a, b) => a.c.at - b.c.at || a.i - b.i);
  const done = cmds.map(({ c }, i) => {
    const at = Math.max(now, c.at);
    const next = cmds[i + 1]?.c.at ?? s.end;
    now = c.name === "LoadParticles" ? at + LOADING : Math.max(at, Math.min(next, at + 1));
    return c.at === at ? c : { ...c, at };
  });
  // A jump keeps the pacing it had: going back to 1 takes a frame.
  const own = !s.stop || !(s.stop.name.startsWith("Wait") || s.stop.name === "EndScript");
  if (own && s.paceOut === 1 && done.length) now = Math.max(now, done[done.length - 1].at + 1);
  return { ...s, cmds: done, end: Math.max(now, s.end), raw: null };
}

// ---- times

const num = (v: string | undefined) => Number(v) || 0;
/// A number given in 1/4096ths, as the game keeps many.
export const fx = (v: string | undefined) => num(v) / 4096;

/// How long a particle effect is taken to go on: its file says, this does
/// not know it. Eidos gives the real time once the preview runs.
export const PARTICLE_FRAMES = 30;

/// How many times a motion runs its frames (BTLV_EFFECT_StepMover): at once
/// none, one way once, there and back twice a repeat, around its place four
/// times.
function legs(c: Cmd): number {
  const a = c.args;
  if (c.name === "CameraShake") return Math.max(1, 4 * num(a[5]));
  const i = c.name === "ScrollBackground" ? 0 : 1;
  const kind = num(a[i]);
  const repeat = num(a[c.name === "MoveTrainerSprite" ? 7 : ["RotatePokemon", "FadePokemon", "MosaicPokemon", "ScrollBackground"].includes(c.name) ? 5 : 6]);
  return kind === 0 ? 0 : kind === 2 ? Math.max(1, 2 * repeat) : kind === 3 ? Math.max(1, 4 * repeat) : 1;
}

/// How many frames a command goes on after it started.
export function length(c: Cmd): number {
  const a = c.args;
  const turns = (frames: string, wait = "0") => Math.max(1, num(frames)) * (num(wait) + 1);
  switch (c.name) {
    case "CameraToView":
      return num(a[0]) === 1 ? turns(a[2], a[3]) : 0;
    case "CameraToPoint":
      return num(a[0]) ? turns(a[7], a[8]) : 0;
    case "OrbitCamera":
      return num(a[0]) ? turns(a[3], a[4]) : 0;
    case "CameraShake":
      return turns(a[3], a[4]) * legs(c);
    case "MovePokemon":
    case "ScalePokemon":
    case "ScalePokemonDrawScale":
      return turns(a[4], a[5]) * legs(c);
    case "RotatePokemon":
    case "FadePokemon":
    case "MosaicPokemon":
      return turns(a[3], a[4]) * legs(c);
    case "ShakePokemon":
      return Math.round(Math.max(1, fx(a[5])) * (fx(a[6]) + 1) * Math.max(1, fx(a[7])));
    case "BouncePokemon":
      return num(a[5]);
    case "PokemonEyeBlink":
      return num(a[1]) === 2 ? num(a[2]) * Math.max(1, num(a[3])) * 2 : 0;
    case "TintPokemon":
    case "TintCellActor":
      return fade(num(a[1]), num(a[2]), num(a[3]));
    case "TintStage":
      return fade(num(a[1]), num(a[2]), num(a[3]));
    case "MoveTrainerSprite":
      return turns(a[5], a[6]) * legs(c);
    case "ScrollBackground":
      return num(a[0]) === 4 ? num(a[3]) : turns(a[3], a[4]) * legs(c);
    case "MoveCellActor":
    case "ScaleCellActor":
      return turns(a[4], a[5]) * legs(c);
    case "WindowWipe":
      return Math.max(1, num(a[4])) * (num(a[5]) + 1);
    case "PanSoundAcross":
      return num(a[4]) + num(a[5]) * (num(a[6]) + 1) * (num(a[7]) + 1);
    case "RampSound":
      return num(a[5]) + num(a[6]) * (num(a[7]) + 1) * (num(a[8]) + 1);
    case "ParticleEffect":
    case "ParticleEffectAtPoint":
    case "ParticleEffectScreenSpace":
    case "AllParticleEffects":
      return PARTICLE_FRAMES;
    case "ParticleEffectOnPath":
    case "ParticleEffectOnPathScreenSpace":
      return Math.max(1, Math.round(fx(a[6])));
    case "ParticleEffectOnPathFromPoint":
    case "ParticleEffectOnPathFromPointScreenSpace":
      return Math.max(1, Math.round(fx(a[8])));
    case "OrbitingParticleEffect":
    case "OrbitingParticleEffectScreenSpace":
      return Math.max(1, num(a[6])) * (num(a[7]) + 1);
    default:
      return 0;
  }
}

/// A fade of 0 to 16: one level every `step` frames, more at once below 0.
function fade(from: number, to: number, step: number): number {
  const levels = Math.abs(to - from);
  return step >= 0 ? levels * (step + 1) : Math.ceil(levels / (1 - step));
}

/// When a command is heard or seen after its own start (a sound's delay).
export function delay(c: Cmd): number {
  if (c.name === "PlaySoundEffect") return num(c.args[3]);
  if (c.name === "PlaySoundByName") return num(c.args[3]);
  if (c.name === "PlayCry") return num(c.args[6]);
  return 0;
}

/// What a wait until idle waits for (BTLV_EFFVM_IsAllIdle).
export const WAITS: { label: string; on: (c: Cmd) => boolean }[] = (() => {
  const camera = (c: Cmd) => track(c) === "camera" && c.name !== "CameraShake";
  const particles = (c: Cmd) => track(c) === "particles";
  const sprites = (c: Cmd) => POKEMON.has(c.name) || c.name === "MoveTrainerSprite";
  const scroll = (c: Cmd) => c.name === "ScrollBackground";
  const tint = (...scopes: number[]) => (c: Cmd) => c.name === "TintStage" && scopes.includes(num(c.args[0]));
  const wipe = (c: Cmd) => c.name === "WindowWipe";
  const sound = (slot?: number) => (c: Cmd) => track(c) === "sound" && c.name !== "PlayCry" && (slot === undefined || num(c.args[c.name.startsWith("Play") ? 1 : 0]) === slot);
  return [
    { label: "Everything but sound", on: (c) => camera(c) || particles(c) || sprites(c) || scroll(c) || c.name === "TintStage" || wipe(c) },
    { label: "Camera", on: camera },
    { label: "Particles", on: particles },
    { label: "Pokemon", on: sprites },
    { label: "Trainer animation", on: (c) => c.name === "PlaySpriteAnimation" },
    { label: "Background scroll", on: scroll },
    { label: "Platform tint", on: tint(0, 2, 4) },
    { label: "Field tint", on: tint(1, 2, 4) },
    { label: "Platform and field tint", on: tint(0, 1, 2, 4) },
    { label: "Background tint", on: tint(3, 4) },
    { label: "All sounds", on: sound() },
    { label: "Sound player 1", on: sound(1) },
    { label: "Sound player 2", on: sound(2) },
    { label: "Sound player 4", on: sound(4) },
    { label: "Sound player 3", on: sound(3) },
    { label: "Sound player 0", on: sound(0) },
    { label: "Cry", on: (c) => c.name === "PlayCry" },
    { label: "Window wipe", on: wipe },
  ];
})();

export interface Time {
  start: number;
  length: number;
  /// Its wait's end is a guess: a particle effect or a sound decides it.
  guessed: boolean;
}

/// Where each section starts, and how long it takes with its stop: the
/// waits' ends are worked out from the commands, and measured lengths (by
/// section) go before them.
export function times(s: { sections: Section[] }, real?: Map<number, number>): Map<number, Time> {
  const out = new Map<number, Time>();
  let start = 0;
  // Commands still going on, by when they end.
  let running: { c: Cmd; end: number }[] = [];
  for (const sec of s.sections) {
    for (const c of sec.cmds) running.push({ c, end: start + c.at + delay(c) + length(c) });
    let len = sec.end;
    let guessed = false;
    const name = sec.stop?.name;
    if (name === "WaitUntilIdle") {
      const on = (WAITS[num(sec.stop!.args[0])] ?? WAITS[0]).on;
      const waited = running.filter((r) => on(r.c));
      len = Math.max(sec.end + 2, ...waited.map((r) => r.end - start + 1));
      guessed = waited.some((r) => ["particles", "sound"].includes(track(r.c)) && r.end - start + 1 >= len);
    } else if (name === "WaitForBattle") len += 2;
    else if (name && name !== "EndScript" && name !== "end" && name !== "bytes" && name !== "text") len += sec.paceOut === 1 ? 1 : 0;
    const known = real?.get(sec.id);
    if (known !== undefined) {
      len = known;
      guessed = false;
    }
    out.set(sec.id, { start, length: len, guessed });
    start += len;
    running = running.filter((r) => r.end > start);
  }
  return out;
}

// ---- tracks

export const TRACKS = [
  { id: "camera", label: "Camera" },
  { id: "user", label: "User" },
  { id: "target", label: "Target" },
  { id: "others", label: "Others" },
  { id: "particles", label: "Effects" },
  { id: "background", label: "Background" },
  { id: "pictures", label: "Pictures" },
  { id: "sound", label: "Sound" },
  { id: "flow", label: "Other" },
] as const;
export type Track = (typeof TRACKS)[number]["id"];

/// The Pokemon a command's first number names.
export const USER = 14;
export const TARGET = 16;
const POKEMON = new Set([
  "MovePokemon",
  "ShakePokemon",
  "BouncePokemon",
  "ScalePokemon",
  "RotatePokemon",
  "FadePokemon",
  "MosaicPokemon",
  "PokemonEyeBlink",
  "PausePokemonAnimation",
  "TintPokemon",
  "ShowOrHidePokemon",
  "ShowOrHideShadow",
  "ScalePokemonDrawScale",
  "RemoveSprites",
]);
const BY_TRACK: Record<string, Track> = {
  CameraToView: "camera",
  CameraToPoint: "camera",
  OrbitCamera: "camera",
  CameraShake: "camera",
  SaveCamera: "camera",
  EffectBackground: "background",
  ScrollBackground: "background",
  BG3Priority: "background",
  BackgroundBlend: "background",
  TintStage: "background",
  HideStagePart: "background",
  WindowWipe: "background",
  PlaySoundEffect: "sound",
  StopSoundEffect: "sound",
  PanSoundAcross: "sound",
  RampSound: "sound",
  PlaySoundByName: "sound",
  PlayCry: "sound",
  SubstituteDoll: "others",
  CopyDefenderLookToAttacker: "user",
  ShowNewForm: "user",
};
export function track(c: Cmd): Track {
  if (POKEMON.has(c.name)) return num(c.args[0]) === USER ? "user" : num(c.args[0]) === TARGET ? "target" : "others";
  if (c.name.includes("Particle")) return "particles";
  if (c.name.includes("CellActor") || c.name.includes("TrainerSprite") || c.name === "PlaySpriteAnimation") return "pictures";
  return BY_TRACK[c.name] ?? "flow";
}

// ---- changes

/// A copy with one section changed: its lines are made anew.
export function change(s: Script, section: number, f: (x: Section) => Section): Script {
  return { ...s, sections: s.sections.map((x) => (x.id === section ? settle(f(x)) : x)) };
}

export const sectionOf = (s: Script, cmd: number) => s.sections.find((x) => x.stop?.id === cmd || x.cmds.some((c) => c.id === cmd));

/// Moves a command by frames, into the section that time falls in.
export function move(s: Script, cmd: number, by: number, real?: Map<number, number>, path: Section[] = s.sections): Script {
  const from = sectionOf(s, cmd);
  const c = from?.cmds.find((x) => x.id === cmd);
  if (!from || !c || !by) return s;
  const at = times({ sections: path }, real);
  const abs = Math.max(0, at.get(from.id)!.start + c.at + by);
  // Sections of one run only: a jump's other side has another time.
  let to = from;
  const i = path.findIndex((x) => x.id === from.id);
  if (i < 0) return s;
  const through = (x: Section) => x.stop?.name === "WaitUntilIdle";
  for (let k = i; k + 1 < path.length && through(path[k]) && abs >= at.get(path[k + 1].id)!.start; k++) to = path[k + 1];
  for (let k = i; k > 0 && through(path[k - 1]) && !path[k].labels.length && abs < at.get(path[k].id)!.start; k--) to = path[k - 1];
  const when = Math.max(0, abs - at.get(to.id)!.start);
  if (to === from) return change(s, from.id, (x) => ({ ...x, cmds: x.cmds.map((y) => (y.id === cmd ? { ...y, at: when } : y)) }));
  return change(
    change(s, from.id, (x) => ({ ...x, cmds: x.cmds.filter((y) => y.id !== cmd) })),
    to.id,
    (x) => ({ ...x, cmds: [...x.cmds, { ...c, at: when }] }),
  );
}

export const setArg = (s: Script, cmd: number, i: number, v: string): Script => {
  const sec = sectionOf(s, cmd);
  if (!sec) return s;
  const put = (c: Cmd) => (c.id === cmd ? { ...c, args: c.args.map((a, k) => (k === i ? v : a)) } : c);
  return change(s, sec.id, (x) => ({ ...x, cmds: x.cmds.map(put), stop: x.stop && put(x.stop) }));
};

export function remove(s: Script, cmd: number): Script {
  const sec = sectionOf(s, cmd);
  if (!sec || sec.stop?.id === cmd) return s;
  return change(s, sec.id, (x) => ({ ...x, cmds: x.cmds.filter((c) => c.id !== cmd) }));
}

/// Adds a command at a frame of a section. Returns the script and its id.
export function add(s: Script, section: number, at: number, name: string, args: string[]): [Script, number] {
  const c: Cmd = { id: uid(), name, args, at: Math.max(0, Math.round(at)), note: "", lead: [] };
  return [change(s, section, (x) => ({ ...x, cmds: [...x.cmds, c] })), c.id];
}

/// Moves a section's stop: the frame it waits, jumps or ends at.
export const setEnd = (s: Script, section: number, end: number): Script => change(s, section, (x) => ({ ...x, end: Math.max(0, Math.round(end)) }));

// ---- what plays

const labelOf = (l: string) => l.replace(/^@|:.*$/g, "");

/// The variants: the label each starts at.
export const variants = (s: Script): string[] =>
  s.head.map((l) => /^\s*variant\s+@(\S+)/.exec(l)?.[1]).filter((v): v is string => !!v);

/// The sections a variant plays, in order. A jump with a condition goes on,
/// unless its section is in `taken`.
export function path(s: Script, variant: number, taken: Set<number> = new Set()): Section[] {
  const at = (label: string) => s.sections.findIndex((x) => x.labels.some((l) => labelOf(l) === label));
  const start = variants(s)[variant];
  const out: Section[] = [];
  const been = new Set<number>();
  let i = start === undefined ? 0 : Math.max(0, at(start));
  while (i >= 0 && i < s.sections.length && !been.has(i)) {
    been.add(i);
    const x = s.sections[i];
    out.push(x);
    const stop = x.stop;
    if (stop && ["EndScript", "end", "GoToEffect", "Return", "bytes", "text"].includes(stop.name)) break;
    if (stop?.name === "Jump" || (stop?.name.startsWith("JumpIf") && taken.has(x.id))) i = at(labelOf(stop.args[stop.args.length - 1]));
    else i++;
  }
  return out;
}

/// The line of each command in the script's text, from 1.
export function lineNumbers(s: Script): Map<number, number> {
  const out = new Map<number, number>();
  const read = parse(text(s));
  let n = read.head.length;
  read.sections.forEach((x, k) => {
    const own = s.sections[k];
    const ids = own ? [...own.cmds.map((c, i) => ({ c, i })).sort((a, b) => a.c.at - b.c.at || a.i - b.i).map(({ c }) => c.id), ...(own.stop ? [own.stop.id] : [])] : [];
    let at = 0;
    for (const l of x.raw!) {
      n++;
      const t = l.trim();
      if (!t || t.startsWith(";") || t.startsWith("@") || t.startsWith("FramePacing") || t.startsWith("WaitFrames")) continue;
      if (ids[at] !== undefined) out.set(ids[at++], n);
    }
  });
  return out;
}

/// Splits a section: a wait added at a frame ends it there, and what came
/// after starts once the wait is over.
export function addWait(s: Script, section: number, at: number, mode: string): [Script, number] {
  const k = s.sections.findIndex((x) => x.id === section);
  const x = s.sections[k];
  const stop: Cmd = { id: uid(), name: "WaitUntilIdle", args: [mode], at, note: "", lead: [] };
  const first = settle({ ...x, cmds: x.cmds.filter((c) => c.at <= at), stop, end: at, paceOut: 1 });
  const rest = settle({
    ...x,
    id: uid(),
    labels: [],
    cmds: x.cmds.filter((c) => c.at > at).map((c) => ({ ...c, at: c.at - at - 1 })),
    end: Math.max(0, x.end - at - 1),
    paceIn: 1,
  });
  return [{ ...s, sections: [...s.sections.slice(0, k), first, rest, ...s.sections.slice(k + 1)] }, stop.id];
}

/// Takes out a wait: the two sections it parted are one again, the second
/// starting where the wait ended.
export function removeWait(s: Script, cmd: number, real?: Map<number, number>): Script {
  const k = s.sections.findIndex((x) => x.stop?.id === cmd);
  const a = s.sections[k];
  const b = s.sections[k + 1];
  if (!b || a.stop?.name !== "WaitUntilIdle" || b.labels.length) return s;
  const by = times({ sections: s.sections.slice(0, k + 1) }, real).get(a.id)!.length;
  const one = settle({ ...a, cmds: [...a.cmds, ...b.cmds.map((c) => ({ ...c, at: c.at + by }))], stop: b.stop, end: b.end + by, paceOut: b.paceOut });
  return { ...s, sections: [...s.sections.slice(0, k), one, ...s.sections.slice(k + 2)] };
}

/// Where a command keeps its frames and the wait between them, for the ones
/// whose length can be set.
const FRAMES: Record<string, [number, number?]> = {
  CameraToView: [2, 3],
  CameraToPoint: [7, 8],
  OrbitCamera: [3, 4],
  MovePokemon: [4, 5],
  ScalePokemon: [4, 5],
  ScalePokemonDrawScale: [4, 5],
  RotatePokemon: [3, 4],
  FadePokemon: [3, 4],
  MosaicPokemon: [3, 4],
  BouncePokemon: [5],
  MoveTrainerSprite: [5, 6],
  ScrollBackground: [3, 4],
  CameraShake: [3, 4],
  MoveCellActor: [4, 5],
  ScaleCellActor: [4, 5],
  RampSound: [6, 7],
  PanSoundAcross: [5, 6],
  ParticleEffectOnPath: [6],
  ParticleEffectOnPathScreenSpace: [6],
  ParticleEffectOnPathFromPoint: [8],
  ParticleEffectOnPathFromPointScreenSpace: [8],
};
const MOTIONS = new Set(["MovePokemon", "ScalePokemon", "ScalePokemonDrawScale", "RotatePokemon", "FadePokemon", "MosaicPokemon", "MoveTrainerSprite", "ScrollBackground", "CameraShake", "MoveCellActor", "ScaleCellActor"]);
export const canStretch = (c: Cmd) => c.name in FRAMES && length(c) > 0;

/// A command that goes on for about `frames` frames.
export function setLength(s: Script, cmd: Cmd, frames: number): Script {
  const at = FRAMES[cmd.name];
  if (!at) return s;
  const turns = (at[1] === undefined ? 1 : num(cmd.args[at[1]]) + 1) * (MOTIONS.has(cmd.name) ? Math.max(1, legs(cmd)) : 1);
  const n = Math.max(1, Math.round(frames / turns));
  return setArg(s, cmd.id, at[0], String(cmd.name.startsWith("ParticleEffectOnPath") ? n * 4096 : n));
}
