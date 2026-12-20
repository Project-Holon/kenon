// Monaco, loaded from the app's own files (no CDN), with the two languages
// kenon edits as text: the rule language and the hook lines of the manifest.
// The editor is created in CodeEditor.svelte. This file is loaded on demand
// through loadMonaco in monaco.ts, so the editor costs nothing until used.
import * as monaco from "monaco-editor/editor/editor.api";
import EditorWorker from "monaco-editor/editor/editor.worker?worker";
// The editing features the standalone build wires in; the language packs
// and their services are left out.
import "monaco-editor/editor/contrib/bracketMatching/browser/bracketMatching";
import "monaco-editor/editor/contrib/clipboard/browser/clipboard";
import "monaco-editor/editor/contrib/comment/browser/comment";
import "monaco-editor/editor/contrib/contextmenu/browser/contextmenu";
import "monaco-editor/editor/contrib/cursorUndo/browser/cursorUndo";
import "monaco-editor/editor/contrib/find/browser/findController";
import "monaco-editor/editor/contrib/folding/browser/folding";
import "monaco-editor/editor/contrib/gotoError/browser/gotoError";
import "monaco-editor/editor/contrib/hover/browser/hoverContribution";
import "monaco-editor/editor/contrib/indentation/browser/indentation";
import "monaco-editor/editor/contrib/inlayHints/browser/inlayHintsContribution";
import "monaco-editor/editor/contrib/linesOperations/browser/linesOperations";
import "monaco-editor/editor/contrib/multicursor/browser/multicursor";
import "monaco-editor/editor/contrib/readOnlyMessage/browser/contribution";
import "monaco-editor/editor/contrib/smartSelect/browser/smartSelect";
import "monaco-editor/editor/contrib/snippet/browser/snippetController2";
import "monaco-editor/editor/contrib/suggest/browser/suggestController";
import "monaco-editor/editor/contrib/wordHighlighter/browser/wordHighlighter";
import "monaco-editor/editor/contrib/wordOperations/browser/wordOperations";
import "monaco-editor/editor/browser/coreCommands";
import "monaco-editor/editor/common/standaloneStrings";
import "../../../node_modules/monaco-editor/esm/vs/base/browser/ui/codicons/codicon/codicon.css";
import { EFFECT_LANGUAGE, HOOK_LANGUAGE, RULE_LANGUAGE, TABLE_LANGUAGE, completions } from "./monaco";
import { registerScript } from "./script/language";
import effectDocsJson from "./effectDocs.json";

const effectDocs = effectDocsJson as EffectDoc[];

export { monaco };

let ready = false;

const css = (name: string) => getComputedStyle(document.documentElement).getPropertyValue(name).trim();
const hex = (name: string, fallback = "#808080") => {
  const v = css(name);
  return /^#[0-9a-f]{6}$/i.test(v) ? v.slice(1) : fallback.slice(1);
};

/// Defines the editor theme from kenon's tokens and switches to it.
function applyTheme() {
  const dark = document.documentElement.dataset.theme !== "light";
  const name = dark ? "kenon-dark" : "kenon-light";
  const c = (v: string) => `#${hex(v)}`;
  monaco.editor.defineTheme(name, {
    base: dark ? "vs-dark" : "vs",
    inherit: true,
    rules: [
      { token: "comment", foreground: hex("--faint"), fontStyle: "italic" },
      { token: "keyword", foreground: hex("--accent"), fontStyle: "bold" },
      { token: "keyword.action", foreground: hex("--gold"), fontStyle: "bold" },
      { token: "string", foreground: hex("--ok") },
      { token: "number", foreground: hex("--gold") },
      { token: "number.hex", foreground: hex("--gold") },
      { token: "type", foreground: hex("--accent") },
      { token: "variable.predefined", foreground: hex("--muted"), fontStyle: "bold" },
      { token: "variable.state", foreground: hex("--gold") },
      { token: "constant", foreground: hex("--gold") },
      { token: "attribute.name", foreground: hex("--gold") },
      { token: "delimiter", foreground: hex("--muted") },
      { token: "operator", foreground: hex("--muted") },
    ],
    colors: {
      "editor.background": c("--bg"),
      "editor.foreground": c("--ink"),
      "editorLineNumber.foreground": c("--faint"),
      "editorLineNumber.activeForeground": c("--muted"),
      "editor.lineHighlightBackground": c("--panel-2"),
      "editor.selectionBackground": c("--accent") + "55",
      "editor.inactiveSelectionBackground": c("--accent") + "33",
      "editorCursor.foreground": c("--ink"),
      "editorIndentGuide.background1": c("--rim"),
      "editorWidget.background": c("--panel"),
      "editorWidget.border": c("--rim"),
      "editorSuggestWidget.background": c("--panel"),
      "editorSuggestWidget.selectedBackground": c("--panel-3"),
      "editorHoverWidget.background": c("--panel"),
      "editorError.foreground": c("--bad"),
      "editorWarning.foreground": c("--gold"),
      focusBorder: c("--gold"),
    },
  });
  monaco.editor.setTheme(name);
}

const ACTIONS = ["refuse", "set", "add", "sub", "message", "send", "release", "give"];

function registerRule() {
  monaco.languages.register({ id: RULE_LANGUAGE, extensions: [".rule"] });
  monaco.languages.setLanguageConfiguration(RULE_LANGUAGE, {
    comments: { lineComment: "#" },
    brackets: [
      ["(", ")"],
      ["[", "]"],
    ],
    autoClosingPairs: [
      { open: "(", close: ")" },
      { open: "[", close: "]" },
      { open: '"', close: '"', notIn: ["string"] },
    ],
    indentationRules: {
      increaseIndentPattern: /^\s*rule\b/,
      decreaseIndentPattern: /^\s*$^/,
    },
  });
  monaco.languages.setMonarchTokensProvider(RULE_LANGUAGE, {
    defaultToken: "",
    keywords: ["language", "rule", "on", "when", "do"],
    actions: ACTIONS,
    states: [
      "money",
      "badges",
      "badge",
      "zone",
      "party_count",
      "species",
      "level",
      "hp",
      "max_hp",
      "type1",
      "type2",
      "shiny",
      "held_item",
      "species_type1",
      "species_type2",
      "species_bst",
      "caught",
      "item_count",
      "personality",
      "ot_id",
      "exp",
      "friendship",
      "ability",
      "move1",
      "move2",
      "move3",
      "move4",
      "is_egg",
      "gender",
      "form",
      "nature",
      "has_nickname",
      "place",
      "side",
      "species_stage",
      "gender_ratio",
      "egg_group1",
      "egg_group2",
      "growth",
      "catch_rate",
      "area",
      "area_of",
      "wild_battle",
      "play_seconds",
      "owned",
      "party_max_level",
      "party_alive",
      "party_has_type",
      "item_pocket",
      "move_type",
      "move_power",
      "move_class",
      "battle_style",
      "in_battle",
    ],
    tokenizer: {
      root: [
        [/#.*$/, "comment"],
        [/(\brule\b)(\s+)([\w.-]+)(\s+)(\bon\b)(\s+)([\w.]+)/, ["keyword", "", "identifier", "", "keyword", "", "type"]],
        [/"(?:[^"\\]|\\.)*"/, "string"],
        [/"/, "string.invalid"],
        [/0[xX][0-9a-fA-F]+|\d+/, "number"],
        [/\b(?:true|false)\b/, "constant"],
        [/\b(?:event|state|table|setting)\b(?=\.)/, "variable.predefined"],
        [
          /[A-Za-z_]\w*/,
          { cases: { "@keywords": "keyword", "@actions": "keyword.action", "@states": "variable.state", "@default": "identifier" } },
        ],
        [/[-+*/%<>=!&|]+/, "operator"],
        [/[()[\].]/, "delimiter"],
      ],
    },
  } as monaco.languages.IMonarchLanguage);

  monaco.languages.registerCompletionItemProvider(RULE_LANGUAGE, {
    triggerCharacters: [".", " "],
    provideCompletionItems(model, position) {
      const names = completions.ruleNames;
      if (!names) return { suggestions: [] };
      const before = model.getLineContent(position.lineNumber).slice(0, position.column - 1);
      const word = model.getWordUntilPosition(position);
      const range = new monaco.Range(position.lineNumber, word.startColumn, position.lineNumber, word.endColumn);
      const K = monaco.languages.CompletionItemKind;
      const make = (label: string, kind: monaco.languages.CompletionItemKind, detail = "", insertText = label) => ({
        label,
        kind,
        detail,
        insertText,
        range,
      });
      // After "on": the events.
      if (/^\s*rule\s+\S+\s+on\s+[\w.]*$/.test(before)) {
        return {
          suggestions: names.events.map((e) => make(e.name, K.Event, e.refusable ? "can be refused" : "")),
        };
      }
      // The mod's own tables.
      if (/\btable\.\w*$/.test(before)) {
        return { suggestions: completions.tables.map((t) => make(t, K.Struct, "data table")) };
      }
      // The event of the file, from its "rule ... on" line.
      const header = /^\s*rule\s+\S+\s+on\s+([\w.]+)/m.exec(model.getValue());
      const event = names.events.find((e) => e.name === header?.[1]);
      if (/\bevent\.\w*$/.test(before)) {
        const target = /^\s*do\s+(?:set|add|sub)\s+event\.\w*$/.test(before);
        return {
          suggestions: (event?.fields ?? [])
            .filter((f) => (target ? f.writable : f.kind !== "list"))
            .map((f) => make(f.name, K.Field, `${f.kind}${f.writable ? ", a rule can write it" : ""}`)),
        };
      }
      if (/^\s*do\s+\w*$/.test(before)) {
        return {
          suggestions: ACTIONS.filter((a) => a !== "refuse" || event?.refusable !== false).map((a) =>
            make(a, K.Keyword),
          ),
        };
      }
      if (/^\s*\w*$/.test(before)) {
        return {
          suggestions: [
            make("language", K.Keyword, "", "language 1"),
            make("rule", K.Keyword, "", "rule ${1:name} on ${2:event}"),
            make("when", K.Keyword),
            make("do", K.Keyword),
          ].map((s) => ({ ...s, insertTextRules: monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet })),
        };
      }
      const writing = /^\s*do\s+(?:set|add|sub)\s+\w*$/.test(before);
      return {
        suggestions: [
          make("event", K.Module, "payload of the event", "event."),
          make("state", K.Module, "the mod's own cell", "state."),
          make("table", K.Module, "one of the mod's data tables", "table."),
          make("setting", K.Module, "one of the mod's settings", "setting."),
          ...names.states
            .filter((s) => (writing ? s.writable && s.writableOk : s.readable))
            .map((s) =>
              make(s.name, K.Variable, s.sub === "plain" ? "" : s.sub === "mon" ? "takes a Pokemon" : "takes a number"),
            ),
          ...(writing ? [] : [make("true", K.Constant), make("false", K.Constant)]),
        ],
      };
    },
  });
}

function registerTable() {
  monaco.languages.register({ id: TABLE_LANGUAGE });
  monaco.languages.setLanguageConfiguration(TABLE_LANGUAGE, { comments: { lineComment: "#" } });
  monaco.languages.setMonarchTokensProvider(TABLE_LANGUAGE, {
    defaultToken: "",
    tokenizer: {
      root: [
        [/#.*$/, "comment"],
        [/\bdefault\b/, "keyword"],
        [/[-+]?0[xX][0-9a-fA-F]+|[-+]?\d+/, "number"],
        [/=/, "delimiter"],
      ],
    },
  } as monaco.languages.IMonarchLanguage);
  monaco.languages.registerCompletionItemProvider(TABLE_LANGUAGE, {
    provideCompletionItems(model, position) {
      const before = model.getLineContent(position.lineNumber).slice(0, position.column - 1);
      if (!/^\s*\w*$/.test(before)) return { suggestions: [] };
      const word = model.getWordUntilPosition(position);
      return {
        suggestions: [
          {
            label: "default",
            kind: monaco.languages.CompletionItemKind.Keyword,
            detail: "the value of every key not listed",
            insertText: "default = ",
            range: new monaco.Range(position.lineNumber, word.startColumn, position.lineNumber, word.endColumn),
          },
        ],
      };
    },
  });
}

function registerEffect() {
  monaco.languages.register({ id: EFFECT_LANGUAGE });
  monaco.languages.setLanguageConfiguration(EFFECT_LANGUAGE, { comments: { lineComment: ";" } });
  monaco.languages.setMonarchTokensProvider(EFFECT_LANGUAGE, {
    defaultToken: "",
    tokenizer: {
      root: [
        [/;.*$/, "comment"],
        [/@[\w]+:?/, "type"],
        [/^\s*(variant|end|bytes|pad|text)\b/, "keyword"],
        [/^\s*[A-Za-z]\w*/, "keyword"],
        [/[-+]?0[xX][0-9a-fA-F]+|[-+]?\d+/, "number"],
      ],
    },
  } as monaco.languages.IMonarchLanguage);
  const byName = new Map(effectDocs.map((d) => [d.name.toLowerCase(), d]));
  const argDoc = (a: EffectArg) => `**${a.name}** (${a.unit}): ${a.meaning}${a.allowed && a.allowed !== "any" ? `\n\nValues: ${a.allowed}` : ""}`;
  // The command and argument under a column of a line, if any.
  const at = (line: string, column: number): { cmd: EffectDoc; arg: number } | null => {
    const tokens = [...line.split(";")[0].matchAll(/\S+/g)];
    const cmd = tokens[0] && byName.get(tokens[0][0].toLowerCase());
    if (!cmd) return null;
    const k = tokens.findIndex((t) => column - 1 >= t.index! && column - 1 <= t.index! + t[0].length);
    return k < 0 ? null : { cmd, arg: k - 1 };
  };
  monaco.languages.registerCompletionItemProvider(EFFECT_LANGUAGE, {
    provideCompletionItems(model, position) {
      const before = model.getLineContent(position.lineNumber).slice(0, position.column - 1);
      if (!/^\s*\w*$/.test(before)) return { suggestions: [] };
      const word = model.getWordUntilPosition(position);
      const range = new monaco.Range(position.lineNumber, word.startColumn, position.lineNumber, word.endColumn);
      return {
        suggestions: effectDocs.map((d) => ({
          label: d.name,
          kind: monaco.languages.CompletionItemKind.Function,
          detail: d.title,
          documentation: { value: d.summary },
          // Each argument a placeholder named for what it is.
          insertText: [d.name, ...d.args.map((a, i) => `\${${i + 1}:${a.name}}`)].join(" "),
          insertTextRules: monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet,
          range,
        })),
      };
    },
  });
  monaco.languages.registerHoverProvider(EFFECT_LANGUAGE, {
    provideHover(model, position) {
      const hit = at(model.getLineContent(position.lineNumber), position.column);
      if (!hit) return null;
      const { cmd, arg } = hit;
      if (arg < 0) {
        const list = cmd.args.map((a, i) => `${i + 1}. ${a.name} (${a.unit})`).join("\n");
        return { contents: [{ value: `**${cmd.title}**` }, { value: cmd.summary }, ...(list ? [{ value: list }] : [])] };
      }
      const a = cmd.args[arg];
      return a ? { contents: [{ value: argDoc(a) }] } : null;
    },
  });
  // Each argument's name before its value.
  monaco.languages.registerInlayHintsProvider(EFFECT_LANGUAGE, {
    provideInlayHints(model, range) {
      const hints: monaco.languages.InlayHint[] = [];
      for (let n = range.startLineNumber; n <= range.endLineNumber; n++) {
        const line = model.getLineContent(n);
        const tokens = [...line.split(";")[0].matchAll(/\S+/g)];
        const cmd = tokens[0] && byName.get(tokens[0][0].toLowerCase());
        if (!cmd) continue;
        tokens.slice(1).forEach((t, i) => {
          const a = cmd.args[i];
          if (a)
            hints.push({
              label: `${a.name}:`,
              position: { lineNumber: n, column: t.index! + 1 },
              kind: monaco.languages.InlayHintKind.Parameter,
              paddingRight: true,
            });
        });
      }
      return { hints, dispose() {} };
    },
  });
}

interface EffectArg {
  name: string;
  unit: string;
  allowed: string;
  meaning: string;
}
interface EffectDoc {
  id: number;
  name: string;
  title: string;
  summary: string;
  args: EffectArg[];
}

function registerHooks() {
  monaco.languages.register({ id: HOOK_LANGUAGE });
  monaco.languages.setLanguageConfiguration(HOOK_LANGUAGE, {
    comments: { lineComment: "#" },
    autoClosingPairs: [{ open: '"', close: '"' }],
  });
  monaco.languages.setMonarchTokensProvider(HOOK_LANGUAGE, {
    defaultToken: "",
    tokenizer: {
      root: [
        [/#.*$/, "comment"],
        [/(\barm9|\bov\d+)(:)(0[xX][0-9a-fA-F]+)/, ["type", "delimiter", "number.hex"]],
        [/\b(?:wrap|replace)\b/, "keyword"],
        [/\b(?:sig|switch)(?==)/, "attribute.name"],
        [/"[^"]*"?/, "string"],
        [/=/, "delimiter"],
        [/\w+/, "identifier"],
      ],
    },
  } as monaco.languages.IMonarchLanguage);
  monaco.languages.registerCompletionItemProvider(HOOK_LANGUAGE, {
    triggerCharacters: [" ", ":"],
    provideCompletionItems(model, position) {
      const before = model.getLineContent(position.lineNumber).slice(0, position.column - 1);
      const word = model.getWordUntilPosition(position);
      const K = monaco.languages.CompletionItemKind;
      const at = (from: number) => new monaco.Range(position.lineNumber, from, position.lineNumber, position.column);
      if (/^\s*\S*$/.test(before)) {
        const from = position.column - (/^\s*(\S*)$/.exec(before)?.[1].length ?? 0);
        return {
          suggestions: completions.declared.map(([region, addr, fn, events]) => ({
            label: `${region}:${addr}`,
            kind: K.Function,
            detail: fn,
            documentation: events.length ? `Events: ${events.join(", ")}` : undefined,
            insertText: `${region}:${addr} `,
            filterText: `${region}:${addr} ${fn}`,
            range: at(from),
          })),
        };
      }
      const r = new monaco.Range(position.lineNumber, word.startColumn, position.lineNumber, word.endColumn);
      if (/^\s*\S+\s+\w*$/.test(before)) {
        return {
          suggestions: ["wrap", "replace"].map((m) => ({
            label: m,
            kind: K.Keyword,
            insertText: m + " ",
            range: r,
          })),
        };
      }
      if (/^\s*\S+\s+\S+\s+\S+\s+[\w=]*$/.test(before)) {
        return {
          suggestions: [
            { label: "sig", kind: K.Property, insertText: 'sig="${1:int (int)}"', range: r },
            { label: "switch", kind: K.Property, insertText: "switch=${1:name}", range: r },
          ].map((s) => ({ ...s, insertTextRules: monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet })),
        };
      }
      return { suggestions: [] };
    },
  });
  monaco.languages.registerHoverProvider(HOOK_LANGUAGE, {
    provideHover(model, position) {
      const m = /(arm9|ov\d+):(0[xX][0-9a-fA-F]+)/.exec(model.getLineContent(position.lineNumber));
      if (!m) return null;
      const addr = parseInt(m[2], 16) & ~1;
      const row = completions.declared.find(([r, a]) => r === m[1].replace(/^ov0+(\d)/, "ov$1") && parseInt(a, 16) === addr);
      if (!row) return null;
      return {
        contents: [{ value: `**${row[2]}**` }, ...(row[3].length ? [{ value: `Events: ${row[3].join(", ")}` }] : [])],
      };
    },
  });
}

/// Sets Monaco up once: workers, languages and the theme.
export function ensureMonaco() {
  if (ready) return;
  ready = true;
  (self as unknown as { MonacoEnvironment: monaco.Environment }).MonacoEnvironment = {
    getWorker: () => new EditorWorker(),
  };
  registerRule();
  registerTable();
  registerHooks();
  registerEffect();
  registerScript(monaco);
  applyTheme();
  new MutationObserver(applyTheme).observe(document.documentElement, {
    attributes: true,
    attributeFilter: ["data-theme"],
  });
}
