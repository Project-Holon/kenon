// What the views share with the code editor without loading Monaco: the
// language names, the problem shape, and the names the editor completes.
// Monaco itself (monacoSetup.ts) loads when the first editor opens.
import type { RuleNames } from "./modApi";
import type { Catalogue, Field, Names, Node, Option } from "./script/doc.svelte";

export const RULE_LANGUAGE = "eidos-rule";
export const HOOK_LANGUAGE = "eidos-hooks";
export const TABLE_LANGUAGE = "eidos-table";
/// Battle effect (move animation) scripts, core effscript.rs.
export const EFFECT_LANGUAGE = "battle-effect";

/// Field scripts, core scripttext.rs.
export const SCRIPT_LANGUAGE = "field-script";

/// A problem to draw in the editor (lines and columns start at 1).
export interface Marker {
  line: number;
  start: number;
  end: number;
  severity: "error" | "warning";
  message: string;
}

/// `[region, address, function, events]` per hookable function.
export type DeclaredRow = [string, string, string, string[]];

export const completions: { ruleNames: RuleNames | null; declared: DeclaredRow[]; tables: string[] } = {
  ruleNames: null,
  declared: [],
  tables: [],
};

/// The names the rule language completes (events, payload fields, state).
export function setRuleNames(names: RuleNames) {
  completions.ruleNames = names;
}

/// The mod's table names, which `table.` completes.
export function setTables(names: string[]) {
  completions.tables = names;
}

/// The hookable functions the hook lines complete.
export function setDeclared(rows: DeclaredRow[]) {
  completions.declared = rows;
}

/// What the field script editor knows of the open file, for completion and
/// the texts beside its lines.
export const script: {
  catalogue: Catalogue;
  nodes: Node[];
  /// The text that the nodes' lines are of.
  text: string;
  shown: (f: Field) => string | undefined;
  /// What a script does, or who runs it.
  does: (p: Node) => string | undefined;
  lists: { item: string[]; species: string[]; move: string[]; trainer: Option[]; zone: Option[] };
  named: Names | null;
  /// Colours the names of the saved variables.
  recolour: () => void;
  /// Draws the texts beside the lines again.
  redraw: () => void;
} = {
  catalogue: { commands: [], shared: [], steps: [] },
  nodes: [],
  text: "",
  shown: () => undefined,
  does: () => undefined,
  lists: { item: [], species: [], move: [], trainer: [], zone: [] },
  named: null,
  recolour: () => {},
  redraw: () => {},
};

export function setScriptNodes(nodes: Node[], shown: typeof script.shown, does: typeof script.does, lists: typeof script.lists, named: Names, text: string, catalogue: Catalogue) {
  script.catalogue = catalogue;
  script.text = text;
  script.nodes = nodes;
  script.shown = shown;
  script.does = does;
  script.lists = lists;
  if (script.named !== named) {
    script.named = named;
    script.recolour();
  }
  script.redraw();
}

export const loadMonaco = () => import("./monacoSetup");
