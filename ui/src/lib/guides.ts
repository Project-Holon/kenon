// The beginner guides of docs/guides, read into the app when it is built, and
// the little Markdown they use (GuidesDialog.svelte draws it).
import type { CodeKind } from "./colorize";

const files = import.meta.glob<string>(["../../../docs/guides/*.md", "../../../docs/rules.md"], { query: "?raw", import: "default", eager: true });

export type Inline =
  | { t: "text" | "code" | "b" | "i"; s: string }
  | { t: "link"; s: string; to: string };
export type Block =
  | { t: "h"; level: number; text: string; id: string }
  | { t: "p"; text: Inline[] }
  | { t: "ul"; items: Inline[][] }
  | { t: "ol"; items: Inline[][] }
  | { t: "table"; head: Inline[][]; rows: Inline[][][] }
  | { t: "code"; text: string; kind: CodeKind };
export interface Guide {
  name: string;
  title: string;
  blocks: Block[];
  /// Every word of it, for the search.
  words: string;
}

const SPAN = /`([^`]+)`|\*\*([^*]+)\*\*|\*([^*]+)\*|\[([^\]]+)\]\(([^)]+)\)/g;
export function inline(s: string): Inline[] {
  const out: Inline[] = [];
  let at = 0;
  for (const m of s.matchAll(SPAN)) {
    if (m.index > at) out.push({ t: "text", s: s.slice(at, m.index) });
    if (m[1] !== undefined) out.push({ t: "code", s: m[1] });
    else if (m[2] !== undefined) out.push({ t: "b", s: m[2] });
    else if (m[3] !== undefined) out.push({ t: "i", s: m[3] });
    else out.push({ t: "link", s: m[4], to: m[5] });
    at = m.index + m[0].length;
  }
  if (at < s.length) out.push({ t: "text", s: s.slice(at) });
  return out;
}

/// GitHub's name for a heading, which the links use.
const anchor = (s: string) => s.toLowerCase().replace(/[^\p{L}\p{N}_\- ]/gu, "").replaceAll(" ", "-");
const cells = (line: string) => line.trim().replace(/^\||\|$/g, "").split("|").map((c) => inline(c.trim()));

export function parse(text: string): Block[] {
  const lines = text.replaceAll("\r\n", "\n").split("\n");
  const out: Block[] = [];
  let i = 0;
  while (i < lines.length) {
    const line = lines[i];
    const item = /^(-|\d+\.) /.exec(line);
    if (!line.trim()) i++;
    else if (line.startsWith("```")) {
      const kind = line.slice(3).trim();
      const from = ++i;
      while (i < lines.length && !lines[i].startsWith("```")) i++;
      out.push({ t: "code", text: lines.slice(from, i++).join("\n"), kind: kind === "rule" || kind === "script" ? kind : null });
    } else if (line.startsWith("#")) {
      const level = line.search(/[^#]/);
      const words = line.slice(level).trim();
      out.push({ t: "h", level, text: words.replaceAll("`", ""), id: anchor(words) });
      i++;
    } else if (line.startsWith("|")) {
      const rows: string[] = [];
      while (lines[i]?.startsWith("|")) rows.push(lines[i++]);
      const head = cells(rows[0]);
      out.push({ t: "table", head: head.every((c) => !c.length) ? [] : head, rows: rows.slice(2).map(cells) });
    } else if (item) {
      const kind = item[1] === "-" ? "ul" : "ol";
      const items: string[] = [];
      for (; i < lines.length; i++) {
        const next = /^(?:-|\d+\.) (.*)$/.exec(lines[i]);
        if (next) items.push(next[1]);
        else if (/^ +\S/.test(lines[i])) items[items.length - 1] += ` ${lines[i].trim()}`;
        else break;
      }
      out.push({ t: kind, items: items.map(inline) });
    } else {
      const words: string[] = [];
      while (lines[i]?.trim() && !/^(#|\||```|- |\d+\. )/.test(lines[i])) words.push(lines[i++].trim());
      out.push({ t: "p", text: inline(words.join(" ")) });
    }
  }
  return out;
}

const name = (path: string) => path.split("/").pop()!.replace(/\.md$/, "");
/// The order of the sidebar: Pokémon, items and effects, trainers, the world,
/// then the mod.
const ORDER = [
  "pokemon", "mega-evolution", "effects", "move-groups", "move-animations",
  "encounters", "shiny-and-static", "trainers", "boss-battles",
  "maps", "scripts", "flags", "textures",
  "rules", "options", "nuzlocke", "field-moves",
  "questions", "testing", "sharing",
];
export const GUIDES: Guide[] = Object.entries(files)
  .filter(([path]) => name(path) !== "README")
  .map(([path, text]) => {
    const blocks = parse(text);
    const title = blocks.find((b) => b.t === "h");
    return { name: name(path), title: title?.t === "h" ? title.text : name(path), blocks: blocks.filter((b) => b !== title), words: text.toLowerCase() };
  })
  .sort((a, b) => (ORDER.indexOf(a.name) + 99) % 99 - ((ORDER.indexOf(b.name) + 99) % 99));

/// The guide for a page of the sidebar, by its id.
const BY_PAGE: Record<string, string> = {
  species: "pokemon",
  "battle-sprites": "pokemon",
  "walking-sprites": "pokemon",
  "pokemon-icons": "pokemon",
  "dex-icons": "pokemon",
  cries: "pokemon",
  moves: "effects",
  animations: "move-animations",
  particles: "move-animations",
  abilities: "effects",
  items: "effects",
  gimmicks: "mega-evolution",
  encounters: "encounters",
  trainers: "trainers",
  "trainer-sprites": "trainers",
  "trainer-sprites-back": "trainers",
  "world-map": "maps",
  "overworld-objects": "maps",
  scripts: "scripts",
  flags: "flags",
  "map-textures": "textures",
  "map-textures-animated": "textures",
  "building-out": "textures",
  "building-in": "textures",
  "field-effects": "textures",
  models: "textures",
  "mod-settings": "options",
  "mod-rules": "rules",
  "mod-tables": "rules",
  history: "testing",
};
export const guideFor = (page: string) => BY_PAGE[page] ?? GUIDES[0].name;
