<script lang="ts">
  import { onMount } from "svelte";
  import { loadMonaco, SCRIPT_LANGUAGE, type Marker } from "./monaco";

  // A text editor (Monaco) for code: syntax colours, completion, and
  // problems drawn on the lines. It follows the day and night themes.
  // Monaco loads when the first editor opens.
  let {
    value = $bindable(""),
    language = "plaintext",
    markers = [],
    readOnly = false,
    onSave,
    onCursor,
    wrap = true,
    label = "Editor",
  }: {
    value?: string;
    language?: string;
    markers?: Marker[];
    readOnly?: boolean;
    /// Called on Ctrl+S inside the editor.
    onSave?: () => void;
    /// Called with the line when the user moves the text cursor.
    onCursor?: (line: number) => void;
    wrap?: boolean;
    label?: string;
  } = $props();

  type Monaco = typeof import("./monacoSetup").monaco;

  let host = $state<HTMLDivElement | null>(null);
  let mon = $state.raw<Monaco | null>(null);
  let editor: ReturnType<Monaco["editor"]["create"]> | undefined;
  let model: ReturnType<Monaco["editor"]["createModel"]> | undefined;
  // Keeps the editor and `value` from echoing into each other.
  let own = false;
  let quiet = false;

  onMount(() => {
    let gone = false;
    loadMonaco().then(({ monaco, ensureMonaco }) => {
      if (gone || !host) return;
      ensureMonaco();
      model = monaco.editor.createModel(value, language);
      editor = monaco.editor.create(host, {
        model,
        automaticLayout: true,
        minimap: { enabled: false },
        scrollBeyondLastLine: false,
        wordWrap: wrap ? "on" : "off",
        bracketPairColorization: { enabled: false },
        fontSize: 13,
        fontFamily: "ui-monospace, Consolas, monospace",
        tabSize: 4,
        insertSpaces: true,
        renderWhitespace: "selection",
        readOnly,
        ariaLabel: label,
        fixedOverflowWidgets: true,
        // Names of the script stand in quotes.
        ...(language === SCRIPT_LANGUAGE && { quickSuggestions: { other: true, comments: false, strings: true }, wordBasedSuggestions: "off" as const }),
        padding: { top: 6, bottom: 6 },
      });
      editor.onDidChangeModelContent(() => {
        if (own) return;
        own = true;
        value = model!.getValue();
        own = false;
      });
      editor.addCommand(monaco.KeyMod.CtrlCmd | monaco.KeyCode.KeyS, () => onSave?.());
      editor.onDidChangeCursorPosition((e) => {
        if (own || quiet || !editor?.hasTextFocus()) return;
        onCursor?.(e.position.lineNumber);
      });
      mon = monaco;
    });
    return () => {
      gone = true;
      editor?.dispose();
      model?.dispose();
    };
  });

  /// Takes a new text as one change that undo takes back. Only the lines
  /// that differ are written.
  export function apply(text: string) {
    if (!model || !editor) {
      value = text;
      return;
    }
    const old = model.getLinesContent();
    const next = text.split("\n");
    let top = 0;
    while (top < old.length && top < next.length && old[top] === next[top]) top++;
    if (top === old.length && top === next.length) return;
    let end = 0;
    while (end < old.length - top && end < next.length - top && old[old.length - 1 - end] === next[next.length - 1 - end]) end++;
    const last = old.length - end;
    const middle = next.slice(top, next.length - end);
    // Whole lines: up to the start of the line after, or from the end of
    // the line before when nothing comes after.
    const to = last < old.length;
    const range = {
      startLineNumber: to || top === 0 ? top + 1 : top,
      startColumn: to || top === 0 ? 1 : old[top - 1].length + 1,
      endLineNumber: to ? last + 1 : Math.max(last, 1),
      endColumn: to ? 1 : (old[last - 1]?.length ?? 0) + 1,
    };
    const put = middle.map((l) => (to ? `${l}\n` : top === 0 ? l : `\n${l}`)).join(to || top > 0 ? "" : "\n");
    editor.pushUndoStop();
    editor.executeEdits("blocks", [{ range, text: put }]);
    editor.pushUndoStop();
  }
  export function undo() {
    quietly("undo");
  }
  export function redo() {
    quietly("redo");
  }
  // Asked for from outside: the focus stays there, and the cursor that the
  // history puts back is no move of the user's.
  function quietly(what: string) {
    const had = document.activeElement as HTMLElement | null;
    quiet = true;
    editor?.trigger("blocks", what, null);
    quiet = false;
    had?.focus({ preventScroll: true });
  }
  /// Shows lines, and puts the cursor on the first.
  export function reveal(from: number, to: number) {
    if (!editor || !model || from > model.getLineCount()) return;
    own = true;
    editor.setPosition({ lineNumber: from, column: model.getLineFirstNonWhitespaceColumn(from) || 1 });
    own = false;
    editor.revealLinesInCenterIfOutsideViewport(from, Math.min(to, from + 20), 0);
  }

  $effect(() => {
    const next = value;
    if (!mon || !model || own || next === model.getValue()) return;
    own = true;
    model.setValue(next);
    own = false;
  });

  $effect(() => {
    if (mon && model) mon.editor.setModelLanguage(model, language);
  });

  $effect(() => {
    editor?.updateOptions({ readOnly });
  });

  $effect(() => {
    if (!mon || !model) return;
    const text = model;
    mon.editor.setModelMarkers(
      text,
      "kenon",
      markers
        .filter((m) => m.line >= 1 && m.line <= text.getLineCount())
        .map((m) => ({
          startLineNumber: m.line,
          endLineNumber: m.line,
          startColumn: m.start,
          endColumn: m.end,
          message: m.message,
          severity: m.severity === "error" ? mon!.MarkerSeverity.Error : mon!.MarkerSeverity.Warning,
        })),
    );
  });
</script>

<div class="code" bind:this={host}></div>

<style>
  .code {
    width: 100%;
    height: 100%;
    min-height: 8rem;
    border: 2px solid var(--outline);
    border-radius: var(--radius-s);
    overflow: hidden;
  }
</style>
