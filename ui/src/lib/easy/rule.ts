// A rule file as parts to pick: its conditions and actions, over the same
// text the text view edits. Each edit changes the one line it is about; every
// other line, its spacing and its comments stay as they are. What this does
// not know (`||`, brackets, more than one operator, `battle`...) is kept and
// shown as text. Whether a rule is right is for the checker (mod_check_rule).

/// A value: a number, or something a rule can read.
export type Ref =
  | { k: "num"; v: number }
  | { k: "event"; name: string }
  | { k: "game"; name: string; sub?: Ref }
  | { k: "state"; name: string; sub?: Ref }
  | { k: "setting"; name: string }
  | { k: "table"; name: string; sub: Ref };
export type MathOp = "+" | "-" | "*" | "/" | "%";
export interface Value {
  a: Ref;
  op?: MathOp;
  b?: Ref;
}
export type Cmp = "==" | "!=" | "<" | "<=" | ">" | ">=";
export interface Cond {
  left: Value;
  cmp: Cmp;
  right: Value;
}
export type Action =
  /// quiet: without the game's own line about it.
  | { do: "refuse"; quiet?: true }
  | { do: "set" | "add" | "sub"; target: Ref; value: Value }
  | { do: "message"; text: string }
  | { do: "give"; item: Value; count: Value }
  | { do: "release"; mon: Value }
  | { do: "box"; mon: Value; box: Value };

/// One condition of a `when` line; `cond` is null for what is only text.
export interface Part {
  text: string;
  cond: Cond | null;
}
export type Row =
  | { kind: "when"; line: number; parts: Part[] }
  | { kind: "do"; line: number; text: string; action: Action | null };

interface Token {
  t: "num" | "word" | "text" | "op";
  s: string;
  at: number;
}

const TOKEN = /\s*(?:(0[xX][0-9a-fA-F]+|\d+)|([A-Za-z_]\w*)|("[^"]*")|(==|!=|<=|>=|&&|\|\||[<>!+\-*/%()[\].,]))/y;

function tokens(s: string): Token[] | null {
  const out: Token[] = [];
  TOKEN.lastIndex = 0;
  while (s.slice(TOKEN.lastIndex).trim()) {
    const from = TOKEN.lastIndex;
    const m = TOKEN.exec(s);
    if (!m) return null;
    const text = m[1] ?? m[2] ?? m[3] ?? m[4];
    const t = m[1] !== undefined ? "num" : m[2] !== undefined ? "word" : m[3] !== undefined ? "text" : "op";
    out.push({ t, s: text, at: from + m[0].length - text.length });
  }
  return out;
}

class Reader {
  i = 0;
  list: Token[];
  constructor(list: Token[]) {
    this.list = list;
  }
  get done() {
    return this.i >= this.list.length;
  }
  is(s: string) {
    return !this.done && this.list[this.i].t === "op" && this.list[this.i].s === s;
  }
  take(s: string) {
    if (!this.is(s)) return false;
    this.i++;
    return true;
  }
  word(): string | null {
    if (this.done || this.list[this.i].t !== "word") return null;
    return this.list[this.i++].s;
  }
  name(): string | null {
    return this.take(".") ? this.word() : null;
  }
  /// `[ref]`: undefined when there is none, null when it is not a plain one.
  sub(): Ref | null | undefined {
    if (!this.take("[")) return undefined;
    const r = this.ref();
    return r && this.take("]") ? r : null;
  }
  ref(): Ref | null {
    const minus = this.take("-");
    const tok = this.list[this.i];
    if (tok?.t === "num") {
      this.i++;
      const v = Number(tok.s);
      return { k: "num", v: minus ? -v : v };
    }
    const word = minus ? null : this.word();
    if (!word || word === "true" || word === "false") return null;
    if (word === "event") {
      const name = this.name();
      return name ? { k: "event", name } : null;
    }
    if (word === "setting") {
      let name = this.name();
      while (name && this.is(".")) {
        const more = this.name();
        name = more && `${name}.${more}`;
      }
      return name ? { k: "setting", name } : null;
    }
    if (word === "state" || word === "table") {
      const name = this.name();
      const sub = this.sub();
      if (!name || sub === null) return null;
      if (word === "table") return sub ? { k: "table", name, sub } : null;
      return sub ? { k: "state", name, sub } : { k: "state", name };
    }
    const sub = this.sub();
    if (sub === null) return null;
    return sub ? { k: "game", name: word, sub } : { k: "game", name: word };
  }
  value(): Value | null {
    const a = this.ref();
    if (!a) return null;
    const op = (["+", "-", "*", "/", "%"] as const).find((o) => this.take(o));
    if (!op) return { a };
    const b = this.ref();
    return b ? { a, op, b } : null;
  }
}

const CMPS: Cmp[] = ["==", "!=", "<=", ">=", "<", ">"];

function readCond(list: Token[]): Cond | null {
  const r = new Reader(list);
  const left = r.value();
  const cmp = left && CMPS.find((c) => r.take(c));
  const right = cmp ? r.value() : null;
  return left && cmp && right && r.done ? { left, cmp, right } : null;
}

/// The conditions of a guard, parted at the `&&` outside every bracket.
function readGuard(text: string): Part[] {
  const whole = [{ text: text.trim(), cond: null }];
  const list = tokens(text);
  if (!list) return whole;
  const parts: Part[] = [];
  let depth = 0;
  let from = 0;
  let start = 0;
  const close = (to: number, end: number) => {
    parts.push({ text: text.slice(start, end).trim(), cond: readCond(list.slice(from, to)) });
  };
  for (const [i, t] of list.entries()) {
    if (t.t !== "op") continue;
    if (t.s === "(" || t.s === "[") depth++;
    else if (t.s === ")" || t.s === "]") depth--;
    else if (depth === 0 && t.s === "||") return whole;
    else if (depth === 0 && t.s === "&&") {
      close(i, t.at);
      from = i + 1;
      start = t.at + 2;
    }
  }
  close(list.length, text.length);
  return parts.every((p) => p.text) ? parts : whole;
}

function readAction(text: string): Action | null {
  const m = /^\s*(\w+)(.*)$/.exec(text);
  if (!m) return null;
  const [, verb, rest] = m;
  if (verb === "refuse") return !rest.trim() ? { do: "refuse" } : rest.trim() === "quiet" ? { do: "refuse", quiet: true } : null;
  if (verb === "message") {
    const t = /^\s*"([^"]*)"\s*$/.exec(rest);
    return t ? { do: "message", text: t[1] } : null;
  }
  const list = tokens(rest);
  if (!list) return null;
  const r = new Reader(list);
  if (verb === "set" || verb === "add" || verb === "sub") {
    const target = r.ref();
    // (`set a -1` reads as "a" and then "-1")
    const value = target && target.k !== "num" ? r.value() : null;
    return target && value && r.done ? { do: verb, target, value } : null;
  }
  if (verb === "release") {
    const mon = r.value();
    return mon && r.done ? { do: "release", mon } : null;
  }
  if (verb === "give" || verb === "box") {
    const a = r.value();
    const b = a && r.value();
    if (!a || !b || !r.done) return null;
    return verb === "give" ? { do: "give", item: a, count: b } : { do: "box", mon: a, box: b };
  }
  return null;
}

/// A message in parts: text, and names the game fills in, `{move:event.move}`.
/// `{{` is a brace of the text.
export type NameKind = "mon" | "species" | "move" | "item" | "ability" | "type" | "trainer" | "number";
export type NamePart = { t: "name"; kind: NameKind; value: Value };
export type MessagePart = { t: "text"; s: string } | NamePart;
const NAME_KINDS = ["mon", "species", "move", "item", "ability", "type", "trainer", "number"];

/// Always text, name, text, ...: a place to type around each name. A name
/// this does not know stays in the text as it is written (`raw`).
export function readMessage(text: string): MessagePart[] {
  const out: MessagePart[] = [];
  let s = "";
  for (const m of text.matchAll(/\{\{|\{(\w+):([^{}]*)\}|[^{]+|\{/g)) {
    const list = m[1] && NAME_KINDS.includes(m[1]) ? tokens(m[2]) : null;
    const r = list && new Reader(list);
    const value = r?.value();
    if (r?.done && value) {
      out.push({ t: "text", s }, { t: "name", kind: m[1] as NameKind, value });
      s = "";
    } else s += m[0];
  }
  return [...out, { t: "text", s }];
}
export const printMessage = (parts: MessagePart[]) => parts.map((p) => (p.t === "text" ? p.s : `{${p.kind}:${printValue(p.value)}}`)).join("");

/// A line without its comment: what stands before it, the code, the rest.
/// The port cuts at the first `#`, even inside a text.
function cut(line: string): { lead: string; code: string; tail: string } {
  const at = line.indexOf("#");
  const body = at < 0 ? line : line.slice(0, at);
  const lead = /^\s*/.exec(body)![0];
  const code = body.slice(lead.length).trimEnd();
  return { lead, code, tail: line.slice(lead.length + code.length) };
}

const linesOf = (text: string) => text.split("\n");

export function read(text: string): Row[] {
  const out: Row[] = [];
  linesOf(text).forEach((raw, line) => {
    const { code } = cut(raw);
    const m = /^(when|do)\b(.*)$/.exec(code);
    if (!m) return;
    if (m[1] === "when") out.push({ kind: "when", line, parts: readGuard(m[2]) });
    else out.push({ kind: "do", line, text: m[2].trim(), action: readAction(m[2]) });
  });
  return out;
}

/// The event the rule is on.
export function eventOf(text: string): string | null {
  for (const raw of linesOf(text)) {
    const m = /^rule\s+\S+\s+on\s+(\S+)/.exec(cut(raw).code);
    if (m) return m[1];
  }
  return null;
}

// Writing.

export function printRef(r: Ref): string {
  switch (r.k) {
    case "num":
      return String(r.v);
    case "event":
      return `event.${r.name}`;
    case "setting":
      return `setting.${r.name}`;
    case "table":
      return `table.${r.name}[${printRef(r.sub)}]`;
    case "state":
      return `state.${r.name}${r.sub ? `[${printRef(r.sub)}]` : ""}`;
    case "game":
      return `${r.name}${r.sub ? `[${printRef(r.sub)}]` : ""}`;
  }
}
export const printValue = (v: Value) => (v.op && v.b ? `${printRef(v.a)} ${v.op} ${printRef(v.b)}` : printRef(v.a));
export const printCond = (c: Cond) => `${printValue(c.left)} ${c.cmp} ${printValue(c.right)}`;
export function printAction(a: Action): string {
  switch (a.do) {
    case "refuse":
      return a.quiet ? "refuse quiet" : "refuse";
    case "message":
      // (a quote would end the text, a # the line)
      return `message "${a.text.replace(/["#\r\n]/g, "")}"`;
    case "give":
      return `give ${printValue(a.item)} ${printValue(a.count)}`;
    case "release":
      return `release ${printValue(a.mon)}`;
    case "box":
      return `box ${printValue(a.mon)} ${printValue(a.box)}`;
    default:
      return `${a.do} ${printRef(a.target)} ${printValue(a.value)}`;
  }
}

/// Changes the code of one line; its indent and its comment stay.
function withLine(text: string, line: number, code: string): string {
  const all = linesOf(text);
  const { lead, tail } = cut(all[line]);
  all[line] = lead + code + tail;
  return all.join("\n");
}

function withoutLine(text: string, line: number): string {
  const all = linesOf(text);
  const { tail } = cut(all[line]);
  // A comment on the line is the author's: it stays, alone.
  if (tail.includes("#")) return withLine(text, line, "");
  all.splice(line, 1);
  return all.join("\n");
}

const partsAt = (text: string, line: number) => {
  const row = read(text).find((r) => r.line === line);
  return row?.kind === "when" ? row.parts.map((p) => p.text) : [];
};

export function setCond(text: string, line: number, part: number, cond: Cond): string {
  const parts = partsAt(text, line);
  parts[part] = printCond(cond);
  return withLine(text, line, `when ${parts.join(" && ")}`);
}

export function removeCond(text: string, line: number, part: number): string {
  const parts = partsAt(text, line).filter((_, i) => i !== part);
  return parts.length ? withLine(text, line, `when ${parts.join(" && ")}`) : withoutLine(text, line);
}

export const setAction = (text: string, line: number, a: Action) => withLine(text, line, `do ${printAction(a)}`);
export const removeAction = withoutLine;

/// Puts a new line after the last of its kind: conditions before actions. A
/// new rule's placeholder comment makes room for it.
function insert(text: string, kind: "when" | "do", code: string): string {
  const all = linesOf(text);
  const end = all.some((l) => l.endsWith("\r")) ? "\r" : "";
  const hint = all.findIndex((l) => l.trim() === (kind === "when" ? "# when <condition>" : "# do <action>"));
  if (hint >= 0) {
    all[hint] = /^\s*/.exec(all[hint])![0] + `${kind} ${code}${end}`;
    return all.join("\n");
  }
  const rows = read(text);
  const same = rows.filter((r) => r.kind === kind);
  const header = all.findIndex((l) => /^\s*rule\b/.test(l));
  const whens = rows.filter((r) => r.kind === "when");
  const after = same.at(-1)?.line ?? (kind === "do" ? whens.at(-1)?.line : undefined) ?? header;
  const near = rows[0]?.line;
  const indent = near === undefined ? "    " : cut(all[near]).lead;
  all.splice(after + 1, 0, `${indent}${kind} ${code}${end}`);
  return all.join("\n");
}
export const addCond = (text: string, c: Cond) => insert(text, "when", printCond(c));
export const addAction = (text: string, a: Action) => insert(text, "do", printAction(a));

/// Swaps an action with the one before (-1) or after it (1).
export function moveAction(text: string, line: number, by: -1 | 1): string {
  const does = read(text).filter((r) => r.kind === "do");
  const at = does.findIndex((r) => r.line === line);
  const other = does[at + by];
  if (!other) return text;
  const all = linesOf(text);
  [all[line], all[other.line]] = [all[other.line], all[line]];
  return all.join("\n");
}
