// One open field script file, shared by the two views of it. The text is the
// script: a block's change goes to core (scriptview.rs) as an edit of the
// text, and the text editor takes the result, so both views have one undo
// history (docs/script-editor.md).
import { tick } from "svelte";
import { SvelteMap } from "svelte/reactivity";
import { invoke } from "@tauri-apps/api/core";
import { once } from "morphe/cache.svelte";
import { enumValues, tableEntries } from "../tables";
import { fromEditText, toLine } from "../msgtokens";
import { setScriptNodes } from "../monaco";

export type Path = number[];

export interface Field {
  label: string;
  text: string;
  kind: "value" | "var" | "u8" | "u16" | "u32" | "code" | "data";
  meaning?: string;
  /// The text leaves this one out.
  usual?: boolean;
  /// The variable that takes the result.
  result?: boolean;
  /// The message, the trainer's name...
  shown?: string;
  /// The number, when it is one and no variable.
  number?: number;
  /// The numbers a variable can hold here, with what they stand for.
  choices?: [number, string | null][];
  /// What each number does, when it picks from a short list.
  options?: Option[];
  bank?: number;
}
export interface TestItem {
  kind: "compare" | "flag";
  left?: string;
  how?: string;
  right?: string;
  /// What the number stands for, and every answer there can be.
  means?: string;
  answers?: [number, string][];
  flag?: string;
  number?: number;
  set?: boolean;
}
export interface Block {
  path: Path;
  kind: "then" | "else" | "case" | "default" | "body";
  head?: string;
  /// What the values of a case stand for.
  means?: string;
  nodes: Node[];
}
export interface Node {
  path: Path;
  lines: [number, number];
  kind: string;
  head?: string;
  test?: { join: "" | "and" | "or"; items: TestItem[] };
  op?: number;
  fields?: Field[];
  note?: string;
  blocks?: Block[];
}
export interface ArgHelp {
  label: string;
  kind: Field["kind"];
  meaning?: string;
  usual?: number;
  /// What each number does, when it picks from a short list.
  choices?: Option[];
}
export interface Help {
  op: number;
  name: string;
  group: string;
  help: string;
  args: ArgHelp[];
}
export interface Catalogue {
  commands: Help[];
  shared: Help[];
  steps: string[];
}
export interface ScriptUse {
  file: number;
  /// The script's index in the file.
  script: number;
  kind: string;
  zone: number;
  index: number;
  /// The number that scripts know the person by.
  person?: number;
}
export interface ScriptFile {
  file: number;
  bank: number;
  zones: number[];
  shared: [number, number][];
  /// What a file that every map can run is for.
  name: string | null;
  changed: boolean;
}
export interface Opened extends ScriptFile {
  text: string;
  foreign: boolean;
  messages: string[];
  uses: ScriptUse[];
  /// What the scripts of a file that every map can run do, by their number.
  titles: Record<number, string>;
}
export interface NewScript {
  file: number;
  id: number;
  loose: number;
  trainer: number | null;
}
interface Checked {
  parts: Node[];
  error: { line: number; message: string } | null;
  size: number;
}
export type Edit =
  | { edit: "field"; path: Path; field: number; text: string }
  | { edit: "head"; path: Path; text: string }
  | { edit: "note"; path: Path; text: string | null }
  | { edit: "insert"; path: Path; text: string }
  | { edit: "remove"; paths: Path[] }
  | { edit: "move" | "copy"; from: Path; to: Path }
  | { edit: "addBlock"; path: Path; kind: string }
  | { edit: "removeBlock"; path: Path };

/// What the text editor of the page offers (CodeEditor.svelte).
export interface TextView {
  apply(text: string): void;
  undo(): void;
  redo(): void;
  reveal(from: number, to: number): void;
}

/// What runs a script, next to the people.
const EVENTS: Record<string, string> = {
  npc: "person",
  bg: "sign",
  pos: "trigger",
  zoneChange: "when the map is entered",
  recover: "when the map comes back",
  fieldInit: "when the map is drawn",
  scene: "scene",
  arrival: "arriving from",
};

/// The text bank number that stands for the file's own text.
export const OWN_BANK = 1024;

export const same = (a: Path | null, b: Path | null) => !!a && !!b && a.length === b.length && a.every((n, i) => n === b[i]);
export const starts = (a: Path, b: Path) => a.length >= b.length && b.every((n, i) => n === a[i]);

/// Unsaved text of files left behind, by file.
export const drafts = new SvelteMap<number, { from: string; text: string; lines: Record<number, string> }>();

export type Option = [number, string];

/// A name of core/src/scriptnames.rs, or one the user gave.
export interface Named {
  number: number;
  name: string;
  /// What its numbers mean, or when the game clears it.
  help?: string;
}
export interface Names {
  flags: Named[];
  variables: Named[];
  people: Named[];
  scripts: Named[];
  subway: Named[];
  looks: Named[];
  sounds: Named[];
  /// The commands that the mod adds.
  commands: Help[];
  /// Nothing in the game uses these.
  free_flags: number[];
  free_variables: number[];
}
const NO_NAMES: Names = { flags: [], variables: [], people: [], scripts: [], subway: [], looks: [], sounds: [], commands: [], free_flags: [], free_variables: [] };
/// A command of the mod as its panel edits it (core/src/scriptcode.rs).
export interface OwnCommand {
  /// 0 for a new one.
  number: number;
  name: string;
  help: string;
  /// Label and kind of each value.
  values: [string, string][];
  result: boolean;
  /// Runs over several frames: the script waits until it is done.
  waits: boolean;
}
/// Their numbers in a script start here.
export const OWN_COMMAND = 0x8000;
export interface NameUse {
  file: number | null;
  part: string;
  zone: number | null;
  writes: boolean;
}
/// What has a name of its own that the user can change.
export type Nameable = "flag" | "variable";

/// The variables every script has, by number.
const BUILT_IN: [number, string][] = [
  [0x8010, "result"],
  [0x8011, "speaker"],
  ...Array.from({ length: 12 }, (_, i): [number, string] => [0x8020 + i, `temp${i}`]),
  ...Array.from({ length: 8 }, (_, i): [number, string] => [0x8000 + i, `arg${i}`]),
];
export const isSaved = (variable: number) => variable >= 0x4000 && variable < 0x8000;

// Names of people, Pokémon and places in the names of parts and variables.
const PROPER = new Set(
  `alder anville accumula aickman bianca black burgh caitlin castelia cedric celebi celestial chargestone charles cheren clay cresselia cynthia deerling
  deoxys derleth draco dragonspiral dreamyard driftveil elesa entralink fennel ghetsis hawes icirrus iris juniper keldeo koontz kyurem lacunosa landorus
  lenora liberty loblolly looker magikarp marvelous mistralton munna n nacrene nimbasa nuvema opelucid patrat pinwheel plasma reshiram rotom royal russo
  ryoku shauntal skyla striaton tubeline undella unity unova victini zekrom zoroark zorua`.split(/\s+/),
);
// Words that are part of a place's name behind one of those.
const PLACE = /^(bridge|castle|cave|city|desert|forest|garden|gym|meteor|resort|tower|town|train)$/;
const OWN: Record<string, string> = { pokemon: "Pokémon", pokedex: "Pokédex", pc: "PC", wifi: "Wi-Fi", gts: "GTS", tv: "TV", bp: "BP", tm: "TM", hm: "HM", xtransceiver: "Xtransceiver" };
function proper(text: string): string {
  let after = false;
  return text.replace(/[A-Za-zé]+/g, (w) => {
    const l = w.toLowerCase();
    const is = PROPER.has(l) || (after && PLACE.test(l));
    after = is;
    return OWN[l] ?? (is ? l.charAt(0).toUpperCase() + l.slice(1) : w);
  });
}

/// A value as the blocks show it: without quotes and underscores.
export function plain(text: string): string {
  if (/^".*"$/.test(text)) return text.slice(1, -1);
  return /^[a-z]\w*$/i.test(text) && text.includes("_") && !/^(save|var)_[0-9a-f]+$/.test(text) ? proper(text.replace(/_/g, " ")) : text;
}

/// The lists the pickers show, loaded once per project state.
export class Lists {
  item = $state.raw<string[]>([]);
  species = $state.raw<string[]>([]);
  move = $state.raw<string[]>([]);
  trainer = $state.raw<Option[]>([]);
  zone = $state.raw<Option[]>([]);
  async load() {
    const quiet = <T>(p: Promise<T>, use: (v: T) => void) => p.then(use).catch(() => {});
    await Promise.all([
      quiet(enumValues("item"), (v) => (this.item = v)),
      quiet(enumValues("species"), (v) => (this.species = v)),
      quiet(enumValues("move"), (v) => (this.move = v)),
      quiet(tableEntries("trainers"), (v) => (this.trainer = [[0, "None"], ...v.filter((t) => t.index > 0).map((t): Option => [t.index, t.name])])),
      quiet(
        once("zone-names", () => invoke<{ id: number; name: string }[]>("zones")),
        (v) => (this.zone = v.map((z): Option => [z.id, z.name])),
      ),
    ]);
  }
}

export const catalogue = () => once("script-catalogue", () => invoke<Catalogue>("script_catalogue"));

export class ScriptDoc {
  opened = $state.raw<Opened | null>(null);
  #game = $state.raw<Catalogue>({ commands: [], shared: [], steps: [] });
  named = $state.raw<Names>(NO_NAMES);
  /// What the game has, and the mod's own commands first.
  catalogue = $derived<Catalogue>({ ...this.#game, commands: [...this.named.commands, ...this.#game.commands] });
  /// The open panel of the mod's commands: one of them, 0 for a new one, or
  /// null for the list. `take` gets the name of a new one.
  commanding = $state.raw<{ number: number | null; x: number; y: number; take?: (name: string) => void } | null>(null);
  /// The flag or variable whose name and uses are open. `take` gets the
  /// number of a new one.
  naming = $state.raw<{ meaning: Nameable; number: number | null; x: number; y: number; take?: (text: string) => void } | null>(null);
  readonly lists: Lists;
  readOnly = $state(false);

  text = $state("");
  saved = $state("");
  /// The blocks of the last text without a problem.
  parts = $state.raw<Node[]>([]);
  error = $state.raw<{ line: number; message: string } | null>(null);
  size = $state(0);
  /// Changed and new messages of the file's bank, by number.
  lines = $state<Record<number, string>>({});

  /// The part the block view shows, by place in the file.
  part = $state(0);
  selected = $state.raw<Path | null>(null);
  /// The last of several selected, beside the first.
  until = $state<number | null>(null);
  /// What the pointer drags, and the place it is over.
  drag = $state.raw<Path | null>(null);
  drop = $state.raw<Path | null>(null);
  /// Where a new statement goes, and where its list of commands opens.
  adding = $state.raw<{ path: Path; kind: string; x: number; y: number } | null>(null);
  note = $state("");

  view: TextView | null = null;
  #seq = 0;
  /// The text that the blocks are of.
  #checked = "";

  constructor(lists: Lists) {
    this.lists = lists;
  }

  get bank() {
    return this.opened?.bank ?? 0;
  }
  get dirty() {
    return this.text !== this.saved || Object.keys(this.lines).length > 0;
  }
  /// The blocks show an older text while the text has a problem.
  get locked() {
    return this.readOnly || this.error !== null;
  }

  async open(file: number) {
    const [opened, all, named] = await Promise.all([
      invoke<Opened>("open_script_file", { file }),
      catalogue(),
      invoke<Names>("script_names", { file }),
    ]);
    this.#game = all;
    this.named = named;
    this.needsBuild = named.commands.length > 0 && (await invoke<boolean>("own_commands_need_build"));
    this.opened = opened;
    this.saved = opened.text;
    this.selected = null;
    const draft = drafts.get(file);
    this.lines = draft?.from === opened.text ? { ...draft.lines } : {};
    this.text = draft?.from === opened.text ? draft.text : opened.text;
    await this.check();
  }

  /// Keeps unsaved work for the next time the file opens.
  leave() {
    const file = this.opened?.file;
    if (file === undefined) return;
    if (this.dirty) drafts.set(file, { from: this.saved, text: this.text, lines: $state.snapshot(this.lines) });
    else drafts.delete(file);
  }

  async check() {
    const seq = ++this.#seq;
    const text = this.text;
    const c = await invoke<Checked>("check_script", { file: this.opened?.file, text });
    if (seq !== this.#seq || text !== this.text) return;
    this.error = c.error;
    if (c.error) return;
    this.parts = c.parts;
    this.#checked = text;
    this.size = c.size;
    if (this.part >= c.parts.length) this.part = 0;
    if (this.selected && !this.find(this.selected)) this.selected = null;
    this.hints();
  }

  /// The message texts and names that the text editor shows beside lines.
  hints() {
    setScriptNodes(this.parts, (f) => this.shown(f), (p) => this.does(p), this.lists, this.named, this.#checked, this.catalogue);
  }

  async edit(edits: Edit[], select?: Path | null): Promise<boolean> {
    if (this.locked || !edits.length) return false;
    try {
      const done = await invoke<{ text: string; select: Path | null }>("edit_script", { file: this.opened?.file, text: this.text, edits });
      this.note = "";
      if (done.text !== this.text) {
        if (this.view) this.view.apply(done.text);
        this.text = done.text;
      }
      await this.check();
      const at = select === undefined ? done.select : select;
      if (at) this.select(at);
      // The pressed button can be gone: the keys go on to the blocks.
      await tick();
      if (document.activeElement === document.body) document.querySelector<HTMLElement>(".blocks")?.focus({ preventScroll: true });
      return true;
    } catch (e) {
      this.note = String(e);
      return false;
    }
  }

  async save() {
    const file = this.opened?.file;
    if (file === undefined) return;
    const lines = Object.entries(this.lines).map(([n, text]) => [this.bank, Number(n), text]);
    await invoke("save_script", { file, text: this.text, lines });
    drafts.delete(file);
    const at = this.selected;
    const part = this.part;
    const opened = await invoke<Opened>("open_script_file", { file });
    this.opened = opened;
    this.saved = opened.text;
    this.lines = {};
    if (opened.text !== this.text) this.view?.apply(opened.text);
    this.text = opened.text;
    await this.check();
    this.part = part;
    this.selected = at && this.find(at) ? at : null;
  }

  discard() {
    this.lines = {};
    if (this.view) this.view.apply(this.saved);
    this.text = this.saved;
    this.note = "";
    return this.check();
  }

  // Names.

  /// The variables with their names, for a picker.
  variables = $derived.by((): Option[] => [...BUILT_IN, ...this.named.variables.map((v): Option => [v.number, v.name])]);
  #variable = $derived(new Map(this.variables.map(([n, name]) => [name, n])));
  isVariable(text: string) {
    return VARS.test(text.trim()) || this.#variable.has(text.trim());
  }
  variableNumber(text: string): number | undefined {
    const hex = /^(?:save|var)_([0-9a-f]+)$/.exec(text)?.[1];
    return this.#variable.get(text) ?? (hex ? parseInt(hex, 16) : undefined);
  }
  listOf(meaning: Nameable) {
    return meaning === "flag" ? this.named.flags : this.named.variables;
  }
  nameOf(meaning: Nameable, number: number): Named | undefined {
    return this.listOf(meaning).find((n) => n.number === number);
  }
  /// The map of the file, for the names of new things.
  get place() {
    const zone = this.opened?.zones[0];
    return this.lists.zone.find(([z]) => z === zone)?.[1].split(", ")[0] ?? "";
  }

  /// Names a flag or variable everywhere: here, and in the other scripts
  /// with unsaved work. An empty name gives kenon's name back.
  async setName(meaning: Nameable, number: number, name: string) {
    await this.#everywhere((file, texts) => invoke<string[]>("set_script_name", { file, meaning, number, name, texts }));
  }
  /// A change that touches every open script: `change` gets them, and gives
  /// them back as they read after it.
  async #everywhere(change: (file: number, texts: [number, string][]) => Promise<string[]>) {
    const opened = this.opened;
    if (!opened) return;
    const others = [...drafts].filter(([f]) => f !== opened.file);
    const texts: [number, string][] = [[opened.file, this.text], [opened.file, this.saved], ...others.flatMap(([f, d]): [number, string][] => [[f, d.text], [f, d.from]])];
    const out = await change(opened.file, texts);
    others.forEach(([f, d], i) => drafts.set(f, { ...d, text: out[2 + i * 2], from: out[3 + i * 2] }));
    this.named = await invoke<Names>("script_names", { file: opened.file });
    this.saved = out[1];
    this.opened = { ...opened, text: out[1] };
    // Not through the undo history: the old name means nothing now.
    this.text = out[0];
    await this.check();
    const at = this.find(this.selected ?? [this.part]);
    if (at) this.view?.reveal(at.lines[0], at.lines[1]);
  }
  // The mod's commands.

  async commands(): Promise<OwnCommand[]> {
    this.needsBuild = await invoke<boolean>("own_commands_need_build");
    return invoke<OwnCommand[]>("own_commands");
  }
  /// The mod's code changed after its last build.
  needsBuild = $state(false);
  /// Adds or changes one, in every script and in the mod's code.
  async setCommand(command: OwnCommand): Promise<{ number: number; code: string }> {
    let done = { number: command.number, code: "" };
    await this.#everywhere(async (_, texts) => {
      const put = await invoke<{ number: number; code: string; texts: string[] }>("set_own_command", { command, texts });
      done = put;
      return put.texts;
    });
    return done;
  }
  async removeCommand(number: number) {
    await invoke("remove_own_command", { number });
    if (this.opened) this.named = await invoke<Names>("script_names", { file: this.opened.file });
    await this.check();
  }
  commandUses(number: number) {
    return invoke<{ file: number; part: string }[]>("own_command_uses", { number });
  }
  /// The map of a script file, when the page knows it.
  fileName(file: number): string {
    return file === this.opened?.file ? "This file" : (this.files.get(file) ?? `Script file ${file}`);
  }
  files = $state.raw<Map<number, string>>(new Map());

  /// A flag or variable that nothing uses, under a new name.
  async newName(meaning: Nameable, name: string): Promise<number> {
    const free = meaning === "flag" ? this.named.free_flags : this.named.free_variables;
    const texts = [this.text, ...[...drafts.values()].map((d) => d.text)];
    const typed = (n: number) => {
      const written = new RegExp(meaning === "flag" ? `\\b${n}\\b` : `\\bsave_${n.toString(16)}\\b`);
      return texts.some((t) => written.test(t));
    };
    const number = free.find((n) => !typed(n));
    if (number === undefined) throw `No free ${meaning} is left`;
    await this.setName(meaning, number, name);
    return number;
  }
  /// A flag for a statement that needs one: named now, so that it reads as
  /// something, and given a better name by the user. One that was made this
  /// way and is not used yet is taken again.
  async flagFor(what: string): Promise<string> {
    const base = this.place ? `${what}, ${this.place}` : what;
    const texts = [this.text, this.saved, ...[...drafts.values()].map((d) => d.text)];
    for (let i = 1; ; i++) {
      const name = i === 1 ? base : `${base} (${i})`;
      const has = this.named.flags.find((f) => f.name === name);
      if (!has) return String(await this.newName("flag", name));
      if (texts.some((t) => t.includes(`"${name}"`))) continue;
      if (!(await this.usesOf("flag", has.number)).length) return String(has.number);
    }
  }
  usesOf(meaning: Nameable, number: number) {
    return invoke<NameUse[]>("script_name_uses", { file: this.opened?.file, meaning, number });
  }

  // Messages.

  isOwn(f: Field) {
    return f.bank === OWN_BANK || f.bank === this.bank;
  }
  message(n: number): string | undefined {
    return this.lines[n] ?? this.opened?.messages[n];
  }
  /// What a value stands for, with the messages as edited here.
  shown(f: Field): string | undefined {
    if (f.meaning === "message" && f.number !== undefined && this.isOwn(f)) return this.message(f.number);
    return f.shown;
  }
  /// Whether a message that is not there yet can be written: not for a
  /// number far past the last one.
  canWrite(n: number) {
    return n < (this.opened?.messages.length ?? 0) + 100;
  }
  /// The statements that show a message that is not there.
  get missing(): { line: number; message: string }[] {
    const out: { line: number; message: string }[] = [];
    this.each((node) => {
      for (const f of node.fields ?? [])
        if (f.meaning === "message" && f.number !== undefined && !f.usual && this.shown(f) === undefined)
          out.push({ line: node.lines[0], message: `There is no message ${f.number}.` });
    });
    return out;
  }
  setMessage(n: number, text: string) {
    const given = fromEditText(text);
    if (given === this.opened?.messages[n]) delete this.lines[n];
    else this.lines[n] = given;
    this.hints();
  }
  newMessage(text = ""): number {
    const known = this.opened?.messages.length ?? 0;
    const n = Math.max(known, ...Object.keys(this.lines).map((k) => Number(k) + 1));
    this.lines[n] = fromEditText(text);
    return n;
  }
  /// How many statements of the file show a message.
  messageUses(n: number): number {
    let count = 0;
    this.each((node) => {
      for (const f of node.fields ?? []) {
        if (f.meaning === "message" && this.isOwn(f) && (f.number === n || f.choices?.some(([c]) => c === n))) count++;
      }
    });
    return count;
  }

  // Finding.

  each(use: (n: Node) => void, nodes: Node[] = this.parts) {
    for (const n of nodes) {
      use(n);
      for (const b of n.blocks ?? []) this.each(use, b.nodes);
    }
  }
  find(path: Path): Node | null {
    let nodes = this.parts;
    let node: Node | undefined;
    for (let i = 0; i < path.length; i++) {
      // After a part comes a statement, after that a block of it.
      if (i % 2 === 0 && i > 0) {
        const b: Block | undefined = node?.blocks?.[path[i]];
        if (!b || i === path.length - 1) return null;
        nodes = b.nodes;
      } else {
        node = nodes[path[i]];
        if (!node) return null;
        nodes = node.blocks?.[0]?.nodes ?? [];
      }
    }
    return node ?? null;
  }
  /// The statements beside one, in the list that holds it.
  siblings(path: Path): Node[] {
    const up = path.slice(0, -1);
    if (!up.length) return this.parts;
    if (up.length === 1) return this.parts[up[0]]?.blocks?.[0]?.nodes ?? [];
    return this.find(up.slice(0, -1))?.blocks?.[up[up.length - 1]]?.nodes ?? [];
  }
  zoneName(z: number) {
    return this.lists.zone.find(([v]) => v === z)?.[1] ?? `Map ${z}`;
  }
  /// The people, signs and other events that run a script.
  ranBy(p: Node): ScriptUse[] {
    const n = numbersOf(p);
    return this.opened?.uses.filter((u) => n.includes(u.script + 1)) ?? [];
  }
  who(u: ScriptUse): string {
    if (u.kind === "arrival") return this.opened?.zones.includes(u.zone) ? "when the map opens again" : `${EVENTS.arrival} ${this.zoneName(u.zone)}`;
    const name = u.person === undefined ? undefined : this.named.people.find((p) => p.number === u.person)?.name;
    return name ?? `${EVENTS[u.kind] ?? u.kind}${["npc", "bg", "pos"].includes(u.kind) ? ` ${u.index + 1}` : ""}`;
  }
  /// What a script that every map can run does, or who runs a map's own.
  does(p: Node): string | undefined {
    const n = numbersOf(p);
    if (n.length !== 1) return undefined;
    const by = [...new Set(this.ranBy(p).map((u) => this.who(u)))];
    const text = this.opened?.titles[n[0]] ?? by.slice(0, 2).join(", ") + (by.length > 2 ? ` and ${by.length - 2} more` : "");
    return text ? text.charAt(0).toUpperCase() + text.slice(1) : undefined;
  }
  partNamed(name: string) {
    return this.parts.findIndex((p) => p.head === name);
  }
  partOfScript(n: number) {
    return this.parts.findIndex((p) => numbersOf(p).includes(n));
  }
  names(kinds: string[]) {
    return this.parts.filter((p) => kinds.includes(p.kind) && p.head).map((p) => p.head!);
  }
  /// A name no part has yet.
  freeName(base: string) {
    const used = new Set(this.parts.map((p) => p.head));
    let n = 1;
    while (used.has(`${base}_${n}`)) n++;
    return `${base}_${n}`;
  }

  // Selecting. A selected block is shown in the text, and the other way.

  select(path: Path | null, opts: { reveal?: boolean; extend?: boolean } = {}) {
    if (path && opts.extend && this.selected && same(path.slice(0, -1), this.selected.slice(0, -1))) {
      this.until = path[path.length - 1];
      return;
    }
    this.until = null;
    this.selected = path;
    if (!path) return;
    this.part = path[0];
    const node = this.find(path);
    if (node && opts.reveal !== false) this.view?.reveal(node.lines[0], node.lines[1]);
  }
  isSelected(path: Path) {
    const s = this.selected;
    if (!s) return false;
    if (this.until === null) return same(path, s);
    const at = path[path.length - 1];
    const [a, b] = [s[s.length - 1], this.until].sort((x, y) => x - y);
    return same(path.slice(0, -1), s.slice(0, -1)) && at >= a && at <= b;
  }
  selection(): Path[] {
    const s = this.selected;
    if (!s) return [];
    return this.siblings(s)
      .map((n) => n.path)
      .filter((p) => this.isSelected(p));
  }
  /// Follows the text cursor: the innermost statement on the line.
  atLine(line: number) {
    if (this.error) return;
    let nodes = this.parts;
    let hit: Node | null = null;
    for (;;) {
      const n = nodes.find((x) => line >= x.lines[0] && line <= x.lines[1]);
      if (!n) break;
      hit = n;
      nodes = (n.blocks ?? []).flatMap((b) => b.nodes);
    }
    if (!hit) return;
    this.until = null;
    this.part = hit.path[0];
    this.selected = hit.path;
  }

  // Edits that several places use.

  setField(node: Node, i: number, text: string) {
    if (node.fields?.[i]?.text === text) return;
    this.edit([{ edit: "field", path: node.path, field: i, text }]);
  }
  remove(paths = this.selection()) {
    if (!paths.length) return;
    const first = paths[0];
    this.edit([{ edit: "remove", paths }], null).then((ok) => {
      if (!ok) return;
      const rest = this.siblings(first);
      const at = Math.min(first[first.length - 1], rest.length - 1);
      if (first.length > 1 && at >= 0) this.select([...first.slice(0, -1), at]);
    });
  }
  duplicate(path: Path) {
    const to = [...path.slice(0, -1), path[path.length - 1] + 1];
    this.edit([{ edit: "copy", from: path, to }]);
  }
  /// The text of the selected statements.
  copied(): string {
    const all = this.text.split("\n");
    return this.selection()
      .map((p) => this.find(p)!)
      .map((n) => all.slice(n.lines[0] - 1, n.lines[1]).join("\n").replace(/^\s*\} else /, ""))
      .join("\n");
  }
}

// Text for a new statement.

const VARS = /^(result|speaker|arg\d+|temp\d+|save_[0-9a-f]+|var_[0-9a-f]+)$/;

/// What the numbers of a test stand for: "Yes", "Friday", a step of the story.
export const meansOf = (n: Node): string[] => (n.test?.items ?? []).flatMap((t) => (t.means ? [toLine(t.means)] : []));

/// The numbers of a script: "1 to 3, 7" is 1, 2, 3 and 7.
export function numbersOf(p: Node): number[] {
  if (p.kind !== "script") return [];
  return (p.fields?.[0]?.text ?? "").split(", ").flatMap((each) => {
    const [first, last = first] = each.split(" to ").map(Number);
    return Array.from({ length: last - first + 1 }, (_, i) => first + i);
  });
}

/// `AddItem` as words: "Add item".
export function words(name: string): string {
  const w = name
    .replace(/_/g, " ")
    .replace(/([a-z0-9])([A-Z])/g, "$1 $2")
    .replace(/([A-Z])([A-Z][a-z])/g, "$1 $2")
    .trim();
  const lower = w.replace("Yes No", "yes or no").replace(/\b[A-Z][a-z]+/g, (x, at) => (at === 0 ? x : x.toLowerCase()));
  const own = proper(lower);
  return own.charAt(0).toUpperCase() + own.slice(1);
}

/// A movement step as words: `WalkRight8F` is "Walk right, 8 frames".
export function stepWords(step: string): string {
  const m = /^(.*?)(?:(\d)G)?(\d+)F(.*)$/.exec(step);
  if (!m) return words(step);
  const [, name, tiles, frames, rest] = m;
  const count = (n: string, what: string) => `${n} ${what}${n === "1" ? "" : "s"}`;
  const parts = [words(name), tiles && count(tiles, "tile"), count(frames, "frame")];
  if (rest === "NoSe") parts.push("no sound");
  else if (rest) parts.push(words(rest.replace(/Se$/, "WithSound")).toLowerCase());
  return parts.filter(Boolean).join(", ");
}

/// The place of the argument a command gives its result in.
export function resultOf(h: Help): number {
  const vars = h.args.flatMap((a, i) => (a.kind === "var" ? [i] : []));
  return vars.length === 1 ? vars[0] : -1;
}

/// Stands for a flag that is made when the statement is put in.
const NEW_FLAG = "#flag";
export async function withFlags(doc: ScriptDoc, text: string, what = "New flag"): Promise<string> {
  return text.includes(NEW_FLAG) ? text.replaceAll(NEW_FLAG, await doc.flagFor(what)) : text;
}

/// What a new statement has until the user picks: Youngster, the item
/// jingle, and the rival's music.
const LOOK = 11;
const JINGLE = 1302;
const MUSIC = 1087;

/// A first value for an argument. A list or sub it needs is made too.
function first(doc: ScriptDoc, h: Help, a: ArgHelp, extra: Edit[]): string {
  switch (a.meaning) {
    case "message":
      return String(doc.newMessage("..."));
    case "item":
    case "species":
    case "move":
    case "trainer":
      return "1";
    case "flag":
      return NEW_FLAG;
    case "look":
      return String(LOOK);
    case "script":
      return String(doc.named.scripts[0]?.number ?? 0);
    case "direction":
      return "down";
    case "yesno":
      return "yes";
    case "character":
      // Someone new needs a number that nobody has.
      if (h.name !== "AddCharacter") return "player";
      for (let n = 240; n > 0; n--) if (!doc.named.people.some((p) => p.number === n)) return String(n);
      return "240";
    case "sound":
      return "1351";
    case "zone":
      return String(doc.opened?.zones[0] ?? 0);
    case "music":
      return String(/Jingle/.test(h.name) ? JINGLE : MUSIC);
  }
  if (a.kind === "data" || a.kind === "code") {
    const kind = a.kind === "code" ? "sub" : a.label === "warps" ? "warps" : "moves";
    const name = doc.freeName(kind);
    const body = { sub: "    return", moves: "    FaceDown 1", warps: "    0, 0, 0, 0, 0" }[kind];
    extra.push({ edit: "insert", path: [doc.parts.length], text: `\n${kind} ${name} {\n${body}\n}\n` });
    return name;
  }
  if (a.kind === "var") return "temp0";
  return /count|times|frames/.test(a.label) ? "1" : "0";
}

/// A statement of a command or shared script, and what has to be made for it.
export function statement(doc: ScriptDoc, h: Help, shared: boolean): { text: string; extra: Edit[] } {
  const extra: Edit[] = [];
  if (shared) {
    const args = h.args.map((a) => (a.meaning === "bank" ? "ownText" : first(doc, h, a, extra)));
    return { text: `RunScript(${[h.op, ...args].join(", ")})`, extra };
  }
  const result = resultOf(h);
  const args = h.args.filter((a, i) => i !== result && a.usual === undefined).map((a) => first(doc, h, a, extra));
  return { text: `${result >= 0 ? "result = " : ""}${h.name}(${args.join(", ")})`, extra };
}

/// Whole scenes as the game writes them. `{words}` is a new message.
export interface Piece {
  name: string;
  help: string;
  text: string;
  /// The name of the flag it needs.
  flag?: string;
}
const TALK = ["LockCharacters()", "PlaySound(1351)", "FacePlayer()"];
const DONE = ["CleanUp()", "ReleaseCharacters()", "end"];
const lines = (...l: (string | string[])[]) => l.flat().join("\n");
export const PIECES: Piece[] = [
  { name: "Say something", help: "A speech balloon, a button press, and the balloon closes.", text: lines("Say({Hello!})", "WaitKey()", "CloseSpeech()") },
  {
    name: "Ask yes or no",
    help: "A question with a different reply for each answer.",
    text: lines(
      "Say({Is that so?})",
      "result = AskYesNo()",
      "if result == 0 {",
      "Say({Good!})",
      "} else {",
      "Say({Too bad.})",
      "}",
      "WaitKey()",
      "CloseSpeech()",
    ),
  },
  {
    name: "Give an item once",
    help: "The shared scene of the game: a message before, one after, and one from then on. The flag remembers it.",
    flag: "Item given",
    text: "RunScript(2800, 17, 1, #flag, {Take this!}, {Use it well.}, {Use it well.}, ownText)",
  },
  {
    name: "Give a Pokémon",
    help: "Only with a free place in the party.",
    text: lines(
      "temp1 = GetPartyCount(0)",
      "if temp1 == 6 {",
      "Say({Your party is full.})",
      "WaitKey()",
      "CloseSpeech()",
      "} else {",
      "Say({Take good care of it!})",
      "CloseSpeech()",
      "result = GivePokemon(133, 10)",
      "PlayJingle(1304)",
      "WaitJingle()",
      "}",
    ),
  },
  {
    name: "Trainer battle, whole scene",
    help: "A battle with a line before it, and another line once the trainer is beaten.",
    text: lines(
      "result = IsTrainerBeaten(1)",
      "if result == 0 {",
      "Say({Let's battle!})",
      "WaitKey()",
      "CloseSpeech()",
      "TrainerBattle(1)",
      "result = WonTrainerBattle()",
      "if result == 1 {",
      "ReturnFromTrainerBattle()",
      "SetTrainerBeaten(1)",
      "} else {",
      "WhiteOut()",
      "}",
      "} else {",
      "Say({You are strong!})",
      "WaitKey()",
      "CloseSpeech()",
      "}",
    ),
  },
  {
    name: "Wild battle, whole scene",
    help: "The field comes back after a win.",
    text: lines(
      "WildBattle(133, 10)",
      "result = WonWildBattle()",
      "if result == 1 {",
      "ReturnFromWildBattle()",
      "} else {",
      "WhiteOutFromWildBattle()",
      "}",
    ),
  },
  {
    name: "Heal the party",
    help: "The screen goes dark, the jingle plays, and the party is healed.",
    text: lines(
      "FadeScreen(3, 0, 16, 2)",
      "WaitFade()",
      "HealParty()",
      "PlayJingle(1300)",
      "WaitJingle()",
      "FadeScreen(3, 16, 0, 2)",
      "WaitFade()",
    ),
  },
];
export const FLOW: Piece[] = [
  { name: "If", help: "Runs what is inside when the test is true.", text: "if result == 1 {\n}" },
  { name: "If, otherwise", help: "One of two ways.", text: "if result == 1 {\n} else {\n}" },
  { name: "Switch", help: "A way for each value of a variable.", text: "switch result {\ncase 0 {\n}\ncase 1 {\n}\n}" },
  { name: "While", help: "Runs again as long as the test is true.", text: "while temp0 < 3 {\ntemp0 += 1\n}" },
  { name: "Set a variable", help: "", text: "temp0 = 0" },
  { name: "End", help: "Ends the script.", text: "end" },
  { name: "Return", help: "Goes back to where the sub was called.", text: "return" },
  { name: "Comment", help: "A note for yourself. The game never sees it.", text: "// Note" },
];

/// Puts the new messages of a piece in the file.
export const pieceText = (doc: ScriptDoc, text: string) => text.replace(/\{([^{}\n]+)\}/g, (_, words) => String(doc.newMessage(words)));

/// The whole script of someone or something new, by the kind of its event.
export const STARTS: Record<string, { text: string; message: string }> = {
  npc: { text: lines(TALK, "Say(#)", "WaitKey()", "CloseSpeech()", DONE), message: "Hello!" },
  bg: { text: lines("LockCharacters()", "PlaySound(1351)", "BoardMessage(#, 2)", "CloseBoardMessage()", DONE), message: "..." },
  pos: { text: lines("LockCharacters()", "PlainMessage(#)", "WaitKey()", "ClosePlainMessage()", DONE), message: "..." },
};
