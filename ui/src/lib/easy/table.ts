// A table file as rows to pick, over the same text the text view edits. What
// the keys and the values are (species, moves, zones...) is the mod's own
// business: it is written in one comment line, which the game skips.

export type Kind = string;
export interface TableRow {
  line: number;
  key: number;
  value: string;
}
export interface TableView {
  key: Kind;
  value: Kind;
  rows: TableRow[];
  /// The value of every key without a row: its line, when it has one.
  fallback: { line: number | null; value: string };
}

const NUMBER = /^[+-]?(0[xX][0-9a-fA-F]+|\d+)$/;
const KINDS = /^#\s*kenon: keys are (\w+), values are (\w+)\s*$/;

export const numberOf = (s: string) => (NUMBER.test(s) ? (s.startsWith("-") ? -Number(s.slice(1)) : Number(s.replace("+", ""))) : null);

function cut(line: string) {
  const at = line.indexOf("#");
  const body = (at < 0 ? line : line.slice(0, at)).trimEnd();
  const eq = body.indexOf("=");
  if (eq < 0) return null;
  return { head: body.slice(0, eq).trim(), lead: /^\s*/.exec(body)![0], value: body.slice(eq + 1).trim(), tail: line.slice(body.length) };
}

export function read(text: string): TableView {
  const out: TableView = { key: "number", value: "number", rows: [], fallback: { line: null, value: "0" } };
  text.split("\n").forEach((raw, line) => {
    const kinds = KINDS.exec(raw.trim());
    if (kinds) [, out.key, out.value] = kinds;
    const c = cut(raw);
    if (!c) return;
    const key = numberOf(c.head);
    if (c.head === "default") out.fallback = { line, value: c.value };
    else if (key !== null) out.rows.push({ line, key, value: c.value });
  });
  return out;
}

const join = (all: string[]) => all.join("\n");
const eol = (all: string[]) => (all.some((l) => l.endsWith("\r")) ? "\r" : "");

export function setKinds(text: string, key: Kind, value: Kind): string {
  const all = text.split("\n");
  const line = `# kenon: keys are ${key}, values are ${value}${eol(all)}`;
  const at = all.findIndex((l) => KINDS.test(l.trim()));
  // A new table's only line says what every table looks like.
  const hint = all.findIndex((l) => l.trim() === "# key = value");
  if (at >= 0) all[at] = line;
  else if (hint >= 0) all[hint] = line;
  else all.unshift(line);
  return join(all);
}

/// Changes a row; what the line says after it stays. A key written in hex
/// stays so unless it changes.
export function setRow(text: string, line: number, key: number, value: string): string {
  const all = text.split("\n");
  const c = cut(all[line]);
  if (!c) return text;
  const head = numberOf(c.head) === key ? c.head : String(key);
  all[line] = `${c.lead}${head} = ${value}${c.tail}`;
  return join(all);
}

export function setFallback(text: string, value: string): string {
  const all = text.split("\n");
  const { line } = read(text).fallback;
  if (line !== null) {
    const c = cut(all[line])!;
    all[line] = `${c.lead}default = ${value}${c.tail}`;
    return join(all);
  }
  return append(all, `default = ${value}`);
}

function append(all: string[], code: string): string {
  const end = eol(all);
  while (all.length && !all[all.length - 1].trim()) all.pop();
  return join([...all, code + end, ""]);
}

export const addRow = (text: string, key: number, value: string) => append(text.split("\n"), `${key} = ${value}`);

export function removeRow(text: string, line: number): string {
  const all = text.split("\n");
  const at = all[line].indexOf("#");
  if (at >= 0) all[line] = all[line].slice(at);
  else all.splice(line, 1);
  return join(all);
}
