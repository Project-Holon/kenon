// What a command's numbers are, in words: each argument of effectDocs.json
// as a field of the editor, in units people read (frames, degrees, field
// units, percent), and back to what the script holds.
import docs from "../effectDocs.json";
import type { Cmd, Track } from "./model";

interface Arg {
  name: string;
  unit: string;
  allowed: string;
  meaning: string;
}
export interface Doc {
  id: number;
  name: string;
  title: string;
  summary: string;
  args: Arg[];
}
export const DOCS = new Map((docs as Doc[]).map((d) => [d.name, d]));
export const titleOf = (name: string) => TITLES[name] ?? DOCS.get(name)?.title ?? name;

export type Field = { i: number; label: string; hint: string } & (
  | { kind: "number"; scale: number; step: number; min?: number; max?: number; slider?: [number, number]; suffix: string }
  | { kind: "choice"; options: [string, string][] }
  | { kind: "flag" }
  | { kind: "color" }
  | { kind: "particles" }
  | { kind: "emitter" }
  | { kind: "sound" }
  | { kind: "text" }
);

/// Names where the command's own is the decomp's, or says something else.
const TITLES: Record<string, string> = {
  CameraToView: "Camera view",
  CameraToPoint: "Move camera",
  OrbitCamera: "Turn camera",
  CameraShake: "Shake camera",
  SpriteLayoutMode: "Flat or 3D sprites",
  ParticleEffect: "Particles",
  ParticleEffectAtPoint: "Particles at a point",
  ParticleEffectScreenSpace: "Particles over the screen",
  AllParticleEffects: "All particles of a file",
  ParticleEffectOnPath: "Particles that travel",
  ParticleEffectOnPathFromPoint: "Particles that travel from a point",
  ParticleEffectOnPathScreenSpace: "Particles that travel over the screen",
  ParticleEffectOnPathFromPointScreenSpace: "Particles that travel over the screen from a point",
  OrbitingParticleEffect: "Particles that circle",
  OrbitingParticleEffectScreenSpace: "Particles that circle over the screen",
  MovePokemon: "Move",
  ShakePokemon: "Sway",
  BouncePokemon: "Bounce",
  ScalePokemon: "Stretch",
  RotatePokemon: "Rotate",
  FadePokemon: "Opacity",
  MosaicPokemon: "Mosaic",
  PokemonEyeBlink: "Blink",
  PausePokemonAnimation: "Pause animation",
  TintPokemon: "Tint",
  ShowOrHidePokemon: "Show or hide",
  ShowOrHideShadow: "Show or hide shadow",
  ScalePokemonDrawScale: "Size",
  RemoveSprites: "Remove",
  EffectBackground: "Show background",
  BG3Priority: "Background order",
  TintStage: "Tint scene",
  HideStagePart: "Hide part of the scene",
  CellActorAtBattler: "Add picture",
  MoveCellActor: "Move picture",
  ScaleCellActor: "Scale picture",
  CellActorAnimation: "Animate picture",
  TintCellActor: "Tint picture",
  RemoveCellActor: "Remove picture",
  BallCellActorAtBattler: "Add Ball picture",
  HPGauges: "HP bars",
  PlaySoundEffect: "Sound",
  StopSoundEffect: "Stop sound",
  PanSoundAcross: "Pan sound",
  RampSound: "Change sound over time",
  PlayCry: "Cry",
  PlaySoundByName: "Sound of a mod",
  ParticleColor: "Tint particles",
  WaitUntilIdle: "Wait until done",
  JumpIfValue: "Jump if",
  JumpIfValuesCompare: "Jump if values compare",
  JumpIfSpritePresent: "Jump if Pokemon is there",
  SetParameter: "Set value",
  ReadValueIntoScriptVariable: "Read value",
};

const SPOT = ["Your side", "Foe's side", "Your side, second", "Foe's side, second", "Your side, third", "Foe's side, third", "Your side, fourth", "Foe's side, fourth"];
const spots = (n: number): [string, string][] => SPOT.slice(0, n).map((s, i) => [String(i), s]);
const TRAINERS: [string, string][] = [8, 9, 10, 11, 12, 13].map((i) => [String(i), `Trainer ${i - 7}`]);
const POKEMON: [string, string][] = [["14", "User"], ["16", "Target"], ["15", "User's ally"], ["17", "Target's ally"], ["18", "Everyone"], ["19", "Your side"], ["20", "Foe's side"], ...spots(8), ...TRAINERS];
const ONE: [string, string][] = [["14", "User"], ["16", "Target"], ["15", "User's ally"], ["17", "Target's ally"], ...spots(8), ...TRAINERS];
const FROM: [string, string][] = [["9", "User"], ["11", "Target"], ["10", "User, mirrored"], ["12", "Target, mirrored"], ["13", "User, on screen"], ...spots(8)];
const TO: [string, string][] = [["8", "Same as start"], ["9", "User"], ["11", "Target"], ["10", "User, mirrored"], ["12", "Target, mirrored"], ...spots(8)];
const TWEEN: [string, string][] = [["0", "At once"], ["1", "Once"], ["2", "There and back"], ["3", "Around its place"]];

/// Choices by command and argument, where the documents give none to read.
const CHOICES: Record<string, [string, string][]> = {
  "CameraToView.view": [["8", "Whole field"], ["9", "User"], ["11", "Target"], ["13", "Saved camera"], ...[14, 15, 16, 17, 18, 19, 20, 21, 10, 12].map((v): [string, string] => [String(v), `View ${v}`]), ...SPOT.map((t, i): [string, string] => [String(i), t])],
  "CameraToView.moveType": [["0", "At once"], ["1", "Over time"]],
  "CameraToPoint.moveType": [["0", "At once"], ["1", "To a point"], ["2", "By an amount"]],
  "OrbitCamera.moveType": [["0", "At once"], ["1", "Over time"]],
  "CameraShake.axis": [["0", "Up and down"], ["1", "Left and right"]],
  "ShakePokemon.mode": [["0", "Depth and height"], ["2", "Width and depth"], ["4", "Width and height"], ["1", "Depth and height, backwards"], ["3", "Width and depth, backwards"], ["5", "Width and height, backwards"]],
  "ShakePokemon.waveStart": [["0", "First quarter"], ["1", "Second quarter"], ["2", "Third quarter"], ["3", "Last quarter"]],
  "ShowOrHidePokemon.mode": [["1", "Hide"], ["0", "Show"], ["2", "Switch"], ["3", "Hide, remember"], ["4", "Undo hide"], ["5", "As in the battle"]],
  "PausePokemonAnimation.mode": [["1", "Pause"], ["0", "Resume"], ["2", "Pause, kept"], ["3", "Resume kept"]],
  "PokemonEyeBlink.kind": [["2", "Blink"], ["3", "Close eyes"], ["4", "Open eyes"]],
  "TintStage.scope": [["4", "Everything"], ["2", "Platforms and field"], ["0", "Platforms"], ["1", "Field"], ["3", "Background"]],
  "HideStagePart.layer": [["0", "Both platforms"], ["1", "Field"], ["2", "Background"], ["3", "First platform"], ["4", "Second platform"]],
  "ScrollBackground.kind": [["4", "Steady"], ["1", "By an amount"], ["2", "There and back"], ["0", "At once"], ["3", "Around its place"]],
  "WindowWipe.direction": [["0", "Open up and down"], ["1", "Close up and down"], ["2", "Open to the sides"], ["3", "Close from the sides"]],
  "HPGauges.action": [["0", "Hide"], ["1", "Show"], ["2", "Slide out"], ["3", "Slide out a little"]],
  "HPGauges.which": [["4", "Target"], ["3", "User"], ["2", "Everyone"], ["0", "Your side"], ["1", "Foe's side"]],
  "RampSound.param": [["0", "Pitch"], ["1", "Volume"], ["2", "Left and right"]],
  "RampSound.mode": [["0", "Once"], ["1", "There and back"]],
  "PanSoundAcross.mode": [["0", "Once"], ["1", "There and back"]],
  "SpriteLayoutMode.mode": [["0", "Flat"], ["1", "3D"]],
  "OrbitingParticleEffect.anchor": [["0", "User"], ["1", "User, other way"], ["2", "Target"], ["3", "Target, other way"], ["4", "Middle"], ["5", "Middle, other way"]],
  "BackgroundBlend.level": [],
  motion: [["1", "Straight"], ["2", "Arc"], ["3", "Arc, slowing down"], ["4", "Away, past the start"], ["5", "Wave, up and down"], ["6", "Wave, to the sides"], ["0", "Stays"]],
};
delete CHOICES["BackgroundBlend.level"];
CHOICES["OrbitingParticleEffectScreenSpace.anchor"] = CHOICES["OrbitingParticleEffect.anchor"];

/// Labels where the argument's name is not plain.
const LABELS: Record<string, string> = {
  moveType: "Moves",
  kind: "Motion",
  source: "From",
  dest: "To",
  offsetX: "Left and right",
  offsetY: "Height",
  offsetZ: "Depth",
  scaleX: "Spread",
  alphaScale: "Lifetime",
  angleScale: "Size",
  posScale: "Speed",
  easeCount: "Slows after",
  delay: "Wait between steps",
  interval: "Wait between steps",
  wait: "Wait between steps",
  repeat: "Repeats",
  from: "From",
  to: "To",
  step: "Wait between steps",
  se: "Sound",
  modDepth: "Vibrato depth",
  modSpeed: "Vibrato speed",
  travelTime: "Travel time",
  arcScale: "Arc height",
  wobble: "Waves",
  key: "Particle file",
  effect: "Emitter",
  dPitch: "Up and down",
  dYaw: "Around",
  amplitudeA: "First distance",
  amplitudeB: "Second distance",
  target: "Pokemon",
};
/// The same names where they mean something else.
const OWN_LABELS: Record<string, string> = {
  "PlaySoundEffect.delay": "Starts after",
  "PlaySoundByName.delay": "Starts after",
  "PlayCry.delay": "Starts after",
  "RampSound.delay": "Starts after",
  "PanSoundAcross.delay": "Starts after",
  "PlaySoundEffect.slot": "Player",
  "ScalePokemon.x": "Width",
  "ScalePokemon.y": "Height",
  "ScalePokemonDrawScale.x": "Width",
  "ScalePokemonDrawScale.y": "Height",
  "CallEffect.effect": "Effect",
  "GoToEffect.effect": "Effect",
  "WaitUntilIdle.mode": "For",
};

const words = (s: string) => {
  const t = s.replace(/([a-z])([A-Z0-9])/g, "$1 $2").toLowerCase();
  return t[0].toUpperCase() + t.slice(1);
};
/// A tooltip without what only the decomp's readers need.
const hint = (a: Arg) => {
  const t = a.meaning.split(/\.? ?Seen:/)[0].split(". ")[0].replace(/`[^`]*`/g, "").trim();
  return /aletheia|BTLV|[a-z][A-Z]/.test(t) || t.length < 4 ? "" : t[0].toUpperCase() + t.slice(1);
};

import { WAITS } from "./model";

/// The fields of a command, in order; numbers nothing reads are left out.
export function fieldsOf(c: Cmd): Field[] {
  const doc = DOCS.get(c.name);
  if (!doc) return c.args.map((_, i) => ({ i, label: `Value ${i + 1}`, hint: "", kind: "text" }));
  const out: Field[] = [];
  doc.args.forEach((a, i) => {
    if (a.unit === "none") return;
    const at = `${c.name}.${a.name}`;
    const base = { i, label: OWN_LABELS[at] ?? LABELS[a.name] ?? words(a.name), hint: hint(a) };
    const choice = (options: [string, string][]) => {
      // A value no choice names stays, as its number.
      const v = c.args[i];
      out.push({ ...base, kind: "choice", options: options.some(([o]) => o === v) ? options : [...options, [v, v]] });
    };
    const number = (scale: number, step: number, suffix = "", slider?: [number, number], min?: number) =>
      out.push({ ...base, kind: "number", scale, step, suffix, slider, min });
    if (!/^-?\d+$/.test(c.args[i] ?? "")) {
      out.push({ ...base, kind: "text" });
      return;
    }
    if (CHOICES[at]) return choice(CHOICES[at]);
    if (a.name === "motion") return choice(CHOICES.motion);
    if (c.name === "WaitUntilIdle") return choice(WAITS.map((w, k) => [String(k), w.label]));
    switch (a.unit) {
      case "selector B":
        return choice(POKEMON);
      case "selector S":
      case "raw position":
        return choice(ONE);
      case "pan selector":
        return choice([["16", "Target"], ["14", "User"], ["2", "Middle"], ["0", "Your side"], ["1", "Foe's side"]]);
      case "PS":
        return choice(FROM);
      case "PD":
        return choice(TO);
      case "SE slot":
        return choice([["5", "Any free"], ["0", "0"], ["1", "1"], ["2", "2"], ["3", "3"], ["4", "4"]]);
      case "tween kind":
        return choice(TWEEN);
      case "compare operator":
        return choice([["0", "is"], ["1", "is not"], ["2", "is less than"], ["3", "is more than"], ["4", "is at most"], ["5", "is at least"]]);
      case "bool":
        return void out.push({ ...base, kind: "flag" });
      case "RGB555":
        return void out.push({ ...base, kind: "color" });
      case "particle key":
        return void out.push({ ...base, kind: "particles" });
      case "level16":
        return number(16 / 100, 6.25, "%", [0, 100], 0);
      case "frames":
      case "frames (plain int)":
        return number(1, 1, "frames", undefined, 0);
      case "fx32 int frames":
        return number(4096, 1, "frames", undefined, 0);
      case "fx32 int":
        return number(4096, 1, "", undefined, 0);
      case "angle16 (signed)":
        return number(65536 / 360, 1, "°", [-180, 180]);
      case "fx32 angle":
        return number(0xffff000 / 360, 1, "°", [-360, 360]);
      case "fx32":
      case "fx32 [I]":
        return number(4096, 0.05, "", slider(a.name));
      case "enum": {
        const options = [...a.allowed.matchAll(/(\d+) = ([^,.(]+)/g)].map((m): [string, string] => [m[1], words(m[2].trim())]);
        return options.length > 1 ? choice(options) : number(1, 1);
      }
    }
    if (a.name === "se") return void out.push({ ...base, kind: "sound" });
    if (a.name === "effect" && doc.args[0]?.unit === "particle key") return void out.push({ ...base, kind: "emitter" });
    if (a.name === "alpha") return number(31 / 100, 1, "%", [0, 100]);
    if (a.name === "volume") return number(127 / 100, 1, "%", [0, 100]);
    if (a.name === "pitch" && c.name !== "PlayCry") return number(1, 50, "", [-3000, 3000]);
    return number(1, 1);
  });
  return out;
}
function slider(name: string): [number, number] | undefined {
  if (/^(alpha|angle|pos)Scale$|^scale[XY]$/.test(name)) return [0, 4];
  if (/^offset|^(src|dst)[XYZ]$|^[xyz]$|^height$|^amplitude|^radius|^arcScale$/.test(name)) return [-8, 8];
  return undefined;
}

/// A field's number as shown, and back.
export const shown = (f: Field & { kind: "number" }, v: string) => +(Number(v) / f.scale).toFixed(f.scale === 1 ? 0 : 2);
export const stored = (f: Field & { kind: "number" }, v: number) => String(Math.round((f.min === undefined ? v : Math.max(f.min, v)) * f.scale));

export const colorHex = (v: string) => {
  const n = Number(v) || 0;
  return `#${[0, 5, 10].map((s) => Math.round((((n >> s) & 31) * 255) / 31).toString(16).padStart(2, "0")).join("")}`;
};
export const colorStored = (hex: string) => {
  const n = parseInt(hex.slice(1), 16);
  const c = (s: number) => Math.round((((n >> s) & 255) * 31) / 255);
  return String(c(16) | (c(8) << 5) | (c(0) << 10));
};

/// What a block on the timeline says after its name.
export function detail(c: Cmd): string {
  const f = fieldsOf(c);
  const say = (x: Field | undefined) => (x?.kind === "choice" ? (x.options.find(([v]) => v === c.args[x.i])?.[1] ?? "") : "");
  switch (c.name) {
    case "CameraToView":
      return say(f[1]);
    case "ShowOrHidePokemon":
    case "PausePokemonAnimation":
      return say(f[1]);
    case "TintStage":
      return say(f[0]);
    case "ParticleEffect":
    case "ParticleEffectAtPoint":
    case "ParticleEffectScreenSpace":
    case "ParticleEffectOnPath":
    case "ParticleEffectOnPathScreenSpace":
    case "ParticleEffectOnPathFromPoint":
    case "ParticleEffectOnPathFromPointScreenSpace":
    case "OrbitingParticleEffect":
    case "OrbitingParticleEffectScreenSpace":
      return `${c.args[0]}, emitter ${Number(c.args[1]) + 1}`;
    default:
      return "";
  }
}

/// The camera moves most animations use, each with its view.
export const CAMERA_VIEWS: [string, string][] = [["Camera to the target", "11"], ["Camera to the user", "9"], ["Camera to the whole field", "8"]];

/// The commands the Add menu offers, by track, with what the game's own
/// animations give them most often.
export const ADD: [Track, string, string[]][] = [
  ["particles", "ParticleEffect", ["0", "0", "11", "8", "8192", "0", "0", "4096", "4096", "4096", "4096"]],
  ["particles", "ParticleEffectOnPath", ["0", "0", "1", "9", "11", "8192", "122880", "2048", "4096", "4096", "0"]],
  ["particles", "ParticleEffectScreenSpace", ["0", "0", "11", "8", "0", "8192", "0", "2048", "4096", "4096", "4096"]],
  ["particles", "OrbitingParticleEffect", ["0", "0", "0", "6144", "6144", "0", "60", "0", "0", "0"]],
  ["particles", "AllParticleEffects", ["0", "11", "8", "8192", "0", "0", "4096", "4096", "4096", "4096"]],
  ["target", "MovePokemon", ["16", "2", "1229", "0", "1", "2", "3"]],
  ["target", "ScalePokemon", ["16", "2", "410", "-410", "2", "0", "1"]],
  ["target", "RotatePokemon", ["16", "3", "11184640", "3", "1", "3"]],
  ["target", "ShakePokemon", ["16", "4", "0", "4096", "0", "40960", "0", "4096", "0"]],
  ["target", "TintPokemon", ["16", "0", "16", "0", "32767"]],
  ["target", "FadePokemon", ["16", "1", "0", "16", "0", "0"]],
  ["target", "MosaicPokemon", ["16", "1", "8", "8", "1", "0"]],
  ["target", "ShowOrHidePokemon", ["16", "3"]],
  ["target", "ShowOrHideShadow", ["16", "1"]],
  ["target", "PausePokemonAnimation", ["16", "1"]],
  ["camera", "CameraToView", ["1", "11", "16", "0", "8"]],
  ["camera", "CameraShake", ["0", "1229", "0", "2", "0", "1"]],
  ["camera", "OrbitCamera", ["1", "0", "8192", "20", "0", "10"]],
  ["camera", "CameraToPoint", ["2", "0", "0", "0", "0", "0", "0", "12", "0", "10"]],
  ["background", "TintStage", ["4", "0", "12", "1", "0"]],
  ["background", "EffectBackground", ["3"]],
  ["background", "ScrollBackground", ["4", "4", "0", "60", "0", "0"]],
  ["background", "HideStagePart", ["0", "1"]],
  ["sound", "PlaySoundEffect", ["1420", "5", "16", "0", "0", "115", "0", "0", "0"]],
  ["sound", "RampSound", ["1", "0", "1", "115", "0", "0", "30", "0", "0"]],
  ["sound", "PanSoundAcross", ["1", "0", "14", "16", "0", "30", "0", "0"]],
  ["sound", "PlayCry", ["14", "0", "0", "0", "0", "0", "0"]],
  ["flow", "HPGauges", ["0", "4"]],
  ["flow", "WaitUntilIdle", ["0"]],
];
