// The moments of a battle a mod's own rule can answer (eidos
// docs/battle-code.md): their name in the handler tables, their number, what
// happens then, and whose Pokemon it is about.
export interface Point {
  name: string;
  id: number;
  label: string;
  /// The battle value that names the Pokemon: the one itself, the attacker
  /// or the defender.
  who: 2 | 3 | 4;
}
const P = (name: string, id: number, label: string, who: 2 | 3 | 4): Point => ({ name, id, label, who });
export const POINTS: Point[] = [
  P("entry", 0x55, "Enters the field", 2),
  P("switch_out", 0x54, "Switches out", 2),
  P("leave", 0xa3, "Leaves the field", 2),
  P("turn_end", 0x76, "End of turn", 2),
  P("turn_end_late", 0x77, "End of turn, late (Flame Orb)", 2),
  P("turn_forms", 0x78, "Very end of the turn", 2),
  P("priority", 0x11, "Move priority", 3),
  P("move_used", 0x81, "Uses a move", 3),
  P("move_done", 0x88, "A move is done", 3),
  P("move_type", 0xa2, "Type of a move", 3),
  P("status_move", 0xa0, "Status move on its targets", 3),
  P("status_move_all", 0xa1, "Status move without a target", 3),
  P("speed", 0x13, "Speed", 2),
  P("accuracy", 0x34, "Accuracy", 3),
  P("critical", 0x36, "Critical hit chance", 3),
  P("hit_count", 0x35, "Number of hits", 3),
  P("power", 0x37, "Base power of a move", 3),
  P("power_ratio", 0x38, "Power multiplier", 3),
  P("attack_stat", 0x39, "Attacking stat", 3),
  P("defense_stat", 0x3a, "Defending stat", 4),
  P("same_type", 0x41, "Same-type bonus", 2),
  P("affinity", 0x3e, "Type matchup", 4),
  P("damage_ratio", 0x47, "Damage multiplier", 3),
  P("fixed_damage", 0x46, "Fixed damage", 3),
  P("hit", 0x45, "A move hits", 3),
  P("damaged", 0x4b, "Takes damage from a move", 4),
  P("damage_dealt", 0x4d, "Has dealt damage", 3),
  P("endure", 0x74, "Would faint from a hit", 4),
  P("flinch_chance", 0x6c, "Flinch chance", 3),
  P("status_block", 0x65, "Is about to get a status condition", 4),
  P("status_added", 0x69, "Got a status condition", 4),
  P("stat_block", 0x5b, "A stat is about to change", 2),
  P("stat_changed", 0x5d, "A stat has changed", 2),
  P("item_use", 0x72, "Uses its held item", 2),
  P("terrain", 0x100, "The terrain changes", 2),
];

/// The values of a battle moment by their number (EIDOS_BVAR_*).
export const BATTLE_VALUES: [number, string][] = [
  [2, "Pokémon it is about"],
  [3, "Attacker"],
  [4, "Defender"],
  [5, "Number of targets"],
  [6, "Target"],
  [18, "Move"],
  [21, "Defender's type"],
  [22, "Move's type"],
  [24, "Priority"],
  [26, "Damage class"],
  [29, "Status condition"],
  [30, "Status turns"],
  [31, "Stat"],
  [32, "Stages"],
  [38, "Effect chance"],
  [42, "Number of hits"],
  [43, "Accuracy"],
  [44, "Critical hit stage"],
  [45, "New item"],
  [48, "Power"],
  [49, "Power multiplier"],
  [50, "Damage"],
  [53, "Multiplier"],
  [55, "Fixed damage"],
  [56, "Type matchup"],
  [57, "Weather"],
  [58, "Endures"],
  [64, "Fails"],
  [65, "Is blocked"],
  [68, "Is the same type"],
  [69, "Is a critical hit"],
  [70, "Hits a substitute"],
  [75, "Ignores the immunity"],
  [81, "Result"],
  [256, "Terrain"],
  [257, "Terrain before"],
];

/// A rule for an entry's battle code: who and when are written, what it does
/// is left to say.
export function ruleFor(name: string, id: number, kind: "moves" | "abilities" | "items", points: string[]): string {
  const at = POINTS.filter((p) => points.includes(p.name));
  const number = { moves: 0, abilities: 4, items: 5 }[kind];
  const lines = ["language 1", `rule ${name} on battle.code`, `    when event.id == ${id} && event.kind == ${number}`];
  if (at.length === 1) lines.push(`    when event.point == ${at[0].id}`);
  const whose = new Set(at.map((p) => p.who));
  if (whose.size === 1) lines.push(`    when battle_value[${at[0].who}] == event.owner`);
  return [...lines, "    # do <action>", ""].join("\n");
}
