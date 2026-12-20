// Field scripts in the text editor: colours, completion, help on hover, and
// the message or name a line's numbers stand for beside it. What a command
// takes comes from core (scripthelp.rs) through monaco.ts.
import type * as M from "monaco-editor/editor/editor.api";
import { SCRIPT_LANGUAGE, script } from "../monaco";
import type { ArgHelp, Help, Named, Node } from "./doc.svelte";
import { OWN_COMMAND, meansOf, numbersOf, resultOf } from "./doc.svelte";
import { toLine } from "../msgtokens";

const KEYWORDS = [
  "script",
  "sub",
  "moves",
  "warps",
  "unused",
  "if",
  "else",
  "while",
  "switch",
  "case",
  "default",
  "section",
  "leave",
  "break",
  "continue",
  "goto",
  "call",
  "end",
  "return",
  "flag",
  "not",
  "and",
  "or",
];
const CONSTANTS = ["up", "down", "left", "right", "yes", "no", "player", "zoneText", "ownText"];

export const KINDS: Record<string, string> = {
  item: "Item",
  species: "Pokémon",
  move: "Move",
  trainer: "Trainer",
  zone: "Map",
  flag: "Flag",
  character: "Person",
  look: "Look",
  script: "Shared script",
  subway: "Battle Subway job",
  music: "Sound",
  sound: "Sound",
};

const byName = () => new Map(script.catalogue.commands.map((c) => [c.name, c]));

/// The arguments that the text has in order, without the result.
const placed = (h: Help) => h.args.filter((a, i) => i !== resultOf(h) && a.usual === undefined);

function signature(h: Help, shared = false): string {
  const result = shared ? -1 : resultOf(h);
  const args = h.args.flatMap((a, i) => (i === result ? [] : [a.usual === undefined ? a.label : `${a.label}: ${a.usual}`]));
  if (shared) return `RunScript(${[h.op, ...args].join(", ")})`;
  return `${result >= 0 ? `${h.args[result].label} = ` : ""}${h.name}(${args.join(", ")})`;
}

/// The shared script of `RunScript`'s first argument: its number, or its
/// name in quotes.
function sharedOf(text: string): Help | undefined {
  const t = text.trim();
  const named = /^"(.*)"$/.exec(t);
  const n = named ? script.named?.scripts.find((s) => s.name === named[1])?.number : Number(t);
  return script.catalogue.shared.find((h) => h.op === n);
}

/// The open call at the end of a text, with what stands in each of its
/// arguments. Names in quotes have commas and brackets of their own.
function openCall(before: string): { name: string; args: string[] } | null {
  const open: { name: string; from: number; commas: number[] }[] = [];
  for (let i = 0; i < before.length; i++) {
    const c = before[i];
    if (c === '"') {
      const end = before.indexOf('"', i + 1);
      if (end < 0) break;
      i = end;
    } else if (c === "(") open.push({ name: /([A-Za-z_]\w*)$/.exec(before.slice(0, i))?.[1] ?? "", from: i + 1, commas: [] });
    else if (c === ")") open.pop();
    else if (c === "," && open.length) open[open.length - 1].commas.push(i);
  }
  const last = open.pop();
  if (!last?.name) return null;
  const starts = [last.from, ...last.commas.map((c) => c + 1)];
  return { name: last.name, args: starts.map((a, k) => before.slice(a, last.commas[k] ?? before.length)) };
}

/// The call around a column: its command, and which argument that is.
function callAt(before: string): { help: Help; arg: ArgHelp | undefined; shared: boolean } | null {
  const call = openCall(before);
  if (!call) return null;
  const n = call.args.length - 1;
  const help = byName().get(call.name);
  if (call.name === "RunScript" && n > 0) {
    const shared = sharedOf(call.args[0]);
    return shared ? { help: shared, arg: shared.args[n - 1], shared: true } : null;
  }
  if (!help) return null;
  const label = /^\s*(\w+)\s*:/.exec(call.args[n])?.[1];
  return { help, arg: label ? help.args.find((a) => a.label === label) : placed(help)[n], shared: false };
}

/// The names that can stand in quotes for a kind of value.
function quotedNames(meaning: string | undefined): Named[] {
  const { lists, named } = script;
  const plain = (l: string[]) => {
    const twice = new Set(l.filter((n, i) => l.indexOf(n) !== i));
    return l.flatMap((name, number) => (name && !twice.has(name) ? [{ name, number }] : []));
  };
  switch (meaning) {
    case "item":
    case "species":
    case "move":
      return plain(lists[meaning]);
    case "trainer":
      return lists.trainer.filter(([n]) => n > 0).map(([number, name]) => ({ number, name: `${name} (${number})` }));
    case "zone":
      return lists.zone.map(([number, name]) => ({ number, name }));
    case "flag":
      return named?.flags ?? [];
    case "character":
      return named?.people ?? [];
    case "look":
      return named?.looks ?? [];
    case "script":
      return named?.scripts ?? [];
    case "subway":
      return named?.subway ?? [];
    case "music":
    case "sound":
      return named?.sounds ?? [];
    case "command":
      return (named?.commands ?? []).map((h) => ({ name: h.name, number: h.op - OWN_COMMAND, help: h.help || undefined }));
  }
  return [];
}

/// What kind of part a line is in.
function partOf(model: M.editor.ITextModel, line: number): string {
  for (let n = line; n >= 1; n--) {
    const m = /^(script|sub|moves|warps|unused)\b/.exec(model.getLineContent(n));
    if (m) return n === line ? "" : m[1];
    if (/^\}/.test(model.getLineContent(n)) && n < line) return "";
  }
  return "";
}

export function registerScript(monaco: typeof M) {
  const K = monaco.languages.CompletionItemKind;
  const asSnippet = monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet;
  monaco.languages.register({ id: SCRIPT_LANGUAGE });
  monaco.languages.setLanguageConfiguration(SCRIPT_LANGUAGE, {
    comments: { lineComment: "//" },
    brackets: [
      ["{", "}"],
      ["(", ")"],
    ],
    autoClosingPairs: [
      { open: "{", close: "}" },
      { open: "(", close: ")" },
      { open: '"', close: '"', notIn: ["string", "comment"] },
    ],
    indentationRules: { increaseIndentPattern: /\{\s*(\/\/.*)?$/, decreaseIndentPattern: /^\s*\}/ },
    onEnterRules: [
      {
        beforeText: /\{\s*$/,
        afterText: /^\s*\}/,
        action: { indentAction: monaco.languages.IndentAction.IndentOutdent },
      },
    ],
  });
  const tokens = (saved: string[]) => ({
    defaultToken: "",
    keywords: KEYWORDS,
    constants: CONSTANTS,
    saved,
    tokenizer: {
      root: [
        [/\/\/.*$/, "comment"],
        [/"(?:[^"\\]|\\.)*"/, "string"],
        [/"/, "string.invalid"],
        [/(\b(?:goto|call|leave|section)\b)(\s+)(\w+)/, ["keyword", "", "type"]],
        [/-?\b(?:0[xX][0-9a-fA-F]+|\d+(?:\.\d+)?)\b/, "number"],
        [/\b(?:result|speaker|arg\d+|temp\d+|save_[0-9a-f]+|var_[0-9a-f]+)\b/, "variable.state"],
        [/[A-Za-z_]\w*(?=\()/, "type"],
        [/\w+(?=\s*:)/, "variable.predefined"],
        [/[A-Za-z_]\w*/, { cases: { "@keywords": "keyword", "@constants": "constant", "@saved": "variable.state", "@default": "identifier" } }],
        [/[-+*/%<>=!&|]+/, "operator"],
        [/[(){},:]/, "delimiter"],
      ],
    },
  });
  // The names of the saved variables depend on the file and the project.
  script.recolour = () => {
    const saved = (script.named?.variables ?? []).map((v) => v.name);
    monaco.languages.setMonarchTokensProvider(SCRIPT_LANGUAGE, tokens(saved) as M.languages.IMonarchLanguage);
  };
  script.recolour();

  monaco.languages.registerCompletionItemProvider(SCRIPT_LANGUAGE, {
    triggerCharacters: ['"', "(", ",", " "],
    provideCompletionItems(model, position) {
      const line = model.getLineContent(position.lineNumber);
      const before = line.slice(0, position.column - 1);
      if (/\/\//.test(before)) return { suggestions: [] };
      const word = model.getWordUntilPosition(position);
      const here = new monaco.Range(position.lineNumber, word.startColumn, position.lineNumber, word.endColumn);
      const item = (label: string, kind: M.languages.CompletionItemKind, detail = "", insertText = label, help = "") => ({
        label,
        kind,
        detail,
        documentation: help ? { value: help } : undefined,
        insertText,
        range: here,
      });

      // A name in quotes, by what the argument takes.
      const quoted = /"([^"]*)$/.exec(before);
      if (quoted) {
        const ahead = before.slice(0, quoted.index);
        // Within a name that is closed already there is nothing to add.
        if ((ahead.match(/"/g)?.length ?? 0) % 2) return { suggestions: [] };
        const meaning = /\bflag\s+$/.test(ahead) ? "flag" : callAt(ahead)?.arg?.meaning;
        const from = position.column - quoted[1].length;
        const closed = line[position.column - 1] === '"';
        const range = new monaco.Range(position.lineNumber, from, position.lineNumber, position.column + (closed ? 1 : 0));
        return { suggestions: quotedNames(meaning).map((n) => ({ ...item(n.name, K.Constant, "", `${n.name}"`, n.help), range })) };
      }

      // A number is complete as it is, unless the argument has a list for it.
      if (/^\d/.test(word.word) && !callAt(before)?.arg?.choices?.length) return { suggestions: [] };
      const part = partOf(model, position.lineNumber);
      if (part === "moves") {
        if (!/^\s*\w*$/.test(before)) return { suggestions: [] };
        return { suggestions: script.catalogue.steps.map((s) => item(s, K.EnumMember)) };
      }
      const names = (kinds: string[]) => script.nodes.filter((n) => kinds.includes(n.kind) && n.head).map((n) => n.head!);
      const variables = () => [
        item("result", K.Variable, "the result of the last command"),
        item("speaker", K.Variable, "the character the player talks to"),
        ...Array.from({ length: 10 }, (_, i) => item(`temp${i}`, K.Variable, "kept while the script runs")),
        ...Array.from({ length: 7 }, (_, i) => item(`arg${i}`, K.Variable, "a value given by RunScript")),
        ...(script.named?.variables ?? []).map((v) => item(v.name, K.Variable, "saved", v.name, v.help)),
      ];
      if (/\bflag\s+$/.test(before)) return { suggestions: quotedNames("flag").map((n) => item(n.name, K.Constant, "", `"${n.name}"`, n.help)) };
      if (/\b(goto|call)\s+\w*$/.test(before)) return { suggestions: names(["script", "sub"]).map((n) => item(n, K.Function)) };
      if (part === "") {
        if (!/^\s*\w*$/.test(before)) return { suggestions: [] };
        const next = 1 + Math.max(0, ...script.nodes.flatMap(numbersOf));
        return {
          suggestions: [
            item("script", K.Keyword, "a script that a person, sign or trigger runs", `script ${next} {\n    \${0}\n    end\n}`),
            item("sub", K.Keyword, "statements that other scripts call", "sub ${1:name} {\n    ${0}\n    return\n}"),
            item("moves", K.Keyword, "a movement list", "moves ${1:name} {\n    ${0}\n}"),
          ].map((s) => ({ ...s, insertTextRules: asSnippet })),
        };
      }

      const call = callAt(before);
      if (call) {
        const { arg } = call;
        // What the argument is for comes first, variables after it.
        const out: M.languages.CompletionItem[] = variables().map((v) => ({ ...v, sortText: `~${v.label}` }));
        out.unshift(...(arg?.choices ?? []).map(([n, words]) => ({ ...item(`${n}`, K.EnumMember, words), filterText: `${n} ${words}`, sortText: `${n}`.padStart(5, "0") })));
        if (/^\d/.test(word.word)) return { suggestions: out.slice(0, arg?.choices?.length) };
        if (arg?.meaning === "direction") out.unshift(...["up", "down", "left", "right"].map((n) => item(n, K.Constant)));
        if (arg?.meaning === "yesno") out.unshift(item("yes", K.Constant), item("no", K.Constant));
        if (arg?.meaning === "character") out.unshift(item("player", K.Constant), item("speaker", K.Constant));
        if (arg?.meaning === "bank") out.unshift(item("ownText", K.Constant));
        if (arg?.kind === "data") out.unshift(...names(["moves", "warps"]).map((n) => item(n, K.Function)));
        if (arg?.kind === "code") out.unshift(...names(["script", "sub"]).map((n) => item(n, K.Function)));
        out.unshift(...quotedNames(arg?.meaning).map((n) => item(n.name, K.Constant, "", `"${n.name}"`, n.help)));
        return { incomplete: true, suggestions: out };
      }

      const gives = /=\s*\w*$/.test(before) && !/[<>=!]=\s*\w*$/.test(before);
      if (gives || /^\s*\w*$/.test(before)) {
        const commands = script.catalogue.commands
          .filter((c) => !gives || resultOf(c) >= 0)
          .map((c) => {
            let n = 1;
            const result = resultOf(c);
            const to = result >= 0 && !gives ? `\${${n++}:result} = ` : "";
            const args = placed(c).map((a) => `\${${n++}:${a.label}}`);
            return { ...item(c.name, K.Function, c.group, `${to}${c.name}(${args.join(", ")})`, `\`${signature(c)}\`\n\n${c.help}`), insertTextRules: asSnippet };
          });
        if (gives) return { incomplete: true, suggestions: [...variables(), ...commands] };
        const shared = script.catalogue.shared.map((h) => {
          const args = h.args.map((a, i) => (a.meaning === "bank" ? "ownText" : `\${${i + 1}:${a.label}}`));
          const name = script.named?.scripts.find((s) => s.number === h.op)?.name;
          const first = name ? `"${name}"` : h.op;
          return {
            ...item(`RunScript(${first})`, K.Module, "", `RunScript(${[first, ...args].join(", ")})`, `\`${signature(h, true)}\`\n\n${h.help}`),
            insertTextRules: asSnippet,
          };
        });
        const flow = [
          item("if", K.Keyword, "", "if ${1:result == 1} {\n    ${0}\n}"),
          item("while", K.Keyword, "", "while ${1:temp0 < 3} {\n    ${0}\n}"),
          item("switch", K.Keyword, "", "switch ${1:result} {\n    case ${2:0} {\n        ${0}\n    }\n}"),
          item("section", K.Keyword, "statements that leave can end early", "section ${1:name} {\n    ${0}\n}"),
          item("goto", K.Keyword, "goes on with another part", "goto ${1:name}"),
          item("call", K.Keyword, "runs a sub and comes back", "call ${1:name}"),
          ...["break", "continue", "end", "return"].map((k) => item(k, K.Keyword)),
        ].map((s) => ({ ...s, insertTextRules: asSnippet }));
        return { incomplete: true, suggestions: [...flow, ...commands, ...shared, ...variables()] };
      }
      return {
        suggestions: [...variables(), item("flag", K.Keyword, "true when the flag is on"), ...["not", "and", "or"].map((k) => item(k, K.Keyword))],
      };
    },
  });

  monaco.languages.registerHoverProvider(SCRIPT_LANGUAGE, {
    provideHover(model, position) {
      const line = model.getLineContent(position.lineNumber);
      // A name in quotes: its number, and what is known of it.
      for (const m of line.matchAll(/"([^"]*)"/g)) {
        const [from, to] = [m.index + 1, m.index + m[0].length + 1];
        if (position.column < from || position.column > to) continue;
        const ahead = line.slice(0, m.index);
        const meaning = /\bflag\s+$/.test(ahead) ? "flag" : callAt(ahead)?.arg?.meaning;
        const n = quotedNames(meaning).find((x) => x.name === m[1]);
        if (!n) return null;
        const range = new monaco.Range(position.lineNumber, from, position.lineNumber, to);
        return { range, contents: [{ value: `${KINDS[meaning!] ?? ""} ${n.number}`.trim() }, ...(n.help ? [{ value: n.help }] : [])] };
      }
      const word = model.getWordAtPosition(position);
      if (!word) return null;
      const saved = script.named?.variables.find((v) => v.name === word.word);
      if (saved) return { contents: [{ value: `Variable 0x${saved.number.toString(16)}` }, ...(saved.help ? [{ value: saved.help }] : [])] };
      if (word.word === "RunScript") {
        const h = sharedOf(/RunScript\(\s*("[^"]*"|\d+)/.exec(line.slice(word.startColumn - 1))?.[1] ?? "");
        if (h) return { contents: [{ value: `\`${signature(h, true)}\`` }, { value: h.help }] };
      }
      const h = byName().get(word.word);
      if (!h) return null;
      return { contents: [{ value: `\`${signature(h)}\`` }, ...(h.help ? [{ value: h.help }] : [])] };
    },
  });

  const changed = new monaco.Emitter<void>();
  script.redraw = () => changed.fire();
  monaco.languages.registerInlayHintsProvider(SCRIPT_LANGUAGE, {
    onDidChangeInlayHints: changed.event,
    provideInlayHints(model, range) {
      const hints: M.languages.InlayHint[] = [];
      // While the text has a problem the nodes are of an older one: a line
      // above or below the change keeps its hint, at its new place.
      const now = model.getLinesContent();
      const then = now.join("\n") === script.text ? now : script.text.split("\n");
      const moved = now.length - then.length;
      let top = 0;
      while (top < Math.min(now.length, then.length) && now[top] === then[top]) top++;
      let end = 0;
      while (end < Math.min(now.length, then.length) - top && now[now.length - 1 - end] === then[then.length - 1 - end]) end++;
      const lineOf = (line: number) => (line <= top ? line : line > then.length - end ? line + moved : 0);
      const tell = (line: number, all: string[]) => {
        if (!all.length || line < 1 || line > model.getLineCount()) return;
        const text = all.join(" / ");
        hints.push({
          label: text.length > 60 ? `${text.slice(0, 58)}...` : text,
          tooltip: all.join("\n\n"),
          position: { lineNumber: line, column: model.getLineMaxColumn(line) },
          paddingLeft: true,
        });
      };
      const add = (nodes: Node[]) => {
        for (const n of nodes) {
          const [a, b] = n.lines.map(lineOf);
          if (a && b && (b < range.startLineNumber || a > range.endLineNumber)) continue;
          for (const block of n.blocks ?? []) {
            // A case is the line before its first statement.
            const first = block.nodes[0] && lineOf(block.nodes[0].lines[0]);
            if (block.means && first) tell(first - 1, [toLine(block.means)]);
            add(block.nodes);
          }
          if (a) tell(a, meansOf(n));
          const does = n.kind === "script" && script.does(n);
          if (does && a) tell(a, [does]);
          if (!a || a > model.getLineCount() || n.blocks?.length) continue;
          const says = n.fields?.some((f) => f.meaning === "message");
          const told = (n.fields ?? [])
            // Where a message shows matters less than the message.
            .filter((f) => !f.options || !(says || f.usual))
            .filter((f) => (f.meaning || f.shown) && f.meaning !== "script" && !f.text.startsWith('"'))
            .flatMap((f) =>
              f.number !== undefined ? [script.shown(f)] : (f.choices ?? []).map(([n, text]) => script.shown({ ...f, number: n, shown: text ?? undefined })),
            )
            .filter((t): t is string => !!t);
          if (!told.length) continue;
          tell(a, told.map(toLine));
        }
      };
      add(script.nodes);
      return { hints, dispose() {} };
    },
  });
}
