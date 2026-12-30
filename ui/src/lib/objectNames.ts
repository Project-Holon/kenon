// Readable names for the models of a building set, from the names in their
// files: the words the map editor shows for the objects on a map.

// Whole files: outdoors pc_01 is the building, indoors pc01 is the computer.
const FILES: Record<string, string> = { pc_01: "Pokémon Center" };
// Nothing readable in these names.
const UNREAD = /^pcev|\d.*_dummy$/;
// Whole-name and word replacements.
const OBJECT_NAMES: Record<string, string> = {
  pc: "PC",
  pcdesk: "PC desk",
  pcchair: "PC chair",
  pcmachine: "PC machine",
  pctable: "PC table",
  pcshelf: "PC shelf",
  pcshelf_dummy: "PC shelf",
  ref: "fridge",
  win: "window",
  stair_u: "stairs up",
  stair_d: "stairs down",
  tv: "TV",
  dust: "bin",
  vender: "vending machine",
  chushion: "cushion",
  drock: "cave rock",
  searock: "sea rock",
  outwarp: "exit",
  cashier: "counter",
  door_pc: "Pokémon Center door",
  door_normal: "door",
  elboard: "message board",
  gelboard: "message board",
  mball: "ball",
  ptree: "tree",
  dtree: "dead tree",
  wf_tree: "tree",
  wf_grass: "grass",
  kanban: "sign board",
  wii: "console",
};
const OBJECT_WORDS: Record<string, string> = { pc: "PC", tv: "TV", ref: "fridge", win: "window", dust: "bin", vender: "vending machine", chushion: "cushion", u: "up", d: "down", o: "", out: "", in: "" };
// "stair_u01" -> ["stairs up", 1]; "pc_01" -> ["PC", 1].
function objectBase(file: string): [string, number | null] {
  if (FILES[file]) return [FILES[file], null];
  if (UNREAD.test(file)) return ["", null];
  const digits = file.match(/(\d+)[a-z]*$/);
  let base = file.replace(/(\d+)[a-z]*$/, "").replace(/_+$/, "");
  // Region codes in front (c03_, d4, h5_) say where the model is used.
  const lead = base.match(/^(?:bc|[a-z]{1,2})\d{1,2}(?:_|(?=[a-z]))/);
  if (lead && base.length > lead[0].length) base = base.slice(lead[0].length);
  const whole = OBJECT_NAMES[base] ?? OBJECT_NAMES[base.replace(/^(?:out|in|o)_/, "")];
  let text = whole;
  if (!text) {
    const words = base
      .split("_")
      .filter(Boolean)
      .map((w) => OBJECT_WORDS[w] ?? w)
      .filter((w) => w !== "");
    text = words.join(" ");
  }
  return [text, digits ? Number(digits[1]) : null];
}

/// The names of the models of one set, in its order: numbered when several
/// share a name, and the file's own name when nothing readable is in it.
export function objectNames(files: string[]): string[] {
  const parts = files.map(objectBase);
  const count = new Map<string, number>();
  for (const [text] of parts) count.set(text, (count.get(text) ?? 0) + 1);
  return parts.map(([text, n], i) => {
    if (/^.?( |$)/.test(text)) return files[i];
    const label = text.charAt(0).toUpperCase() + text.slice(1);
    return count.get(text)! > 1 && n !== null ? `${label} ${n}` : label;
  });
}
