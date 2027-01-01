// Names for the cartridges kenon reads, from their game codes.

export type GameKind = "black" | "white" | "black2" | "white2" | "other";

/// The two pairs of games (core pair.rs).
export type Pair = "bw" | "bw2";
export const PAIRS: { pair: Pair; name: string; games: [GameKind, GameKind] }[] = [
  { pair: "bw", name: "Black and White", games: ["black", "white"] },
  { pair: "bw2", name: "Black 2 and White 2", games: ["black2", "white2"] },
];

const NAMES: Record<GameKind, string> = { black: "Black", white: "White", black2: "Black 2", white2: "White 2", other: "" };
/// "Black 2".
export const shortName = (kind: GameKind) => NAMES[kind];

/// The game of a game code (IRB*: Black, IRA*: White, IRE*: Black 2, IRD*:
/// White 2) or of a manifest's name for it.
export function gameOf(code: string): GameKind {
  if (code === "black" || code.startsWith("IRB")) return "black";
  if (code === "white" || code.startsWith("IRA")) return "white";
  if (code === "black2" || code.startsWith("IRE")) return "black2";
  if (code === "white2" || code.startsWith("IRD")) return "white2";
  return "other";
}

const LANGUAGES: Record<string, { short: string; name: string }> = {
  O: { short: "EN", name: "English" },
  E: { short: "EN", name: "English" },
  P: { short: "EN", name: "English" },
  F: { short: "FR", name: "Français" },
  D: { short: "DE", name: "Deutsch" },
  I: { short: "IT", name: "Italiano" },
  S: { short: "ES", name: "Español" },
  J: { short: "JA", name: "日本語" },
};

/// The language of a game code, in that language.
export function languageOf(code: string): { short: string; name: string } | null {
  return LANGUAGES[code[3] ?? ""] ?? null;
}

/// "Pokémon White" and the like.
export function gameName(kind: GameKind): string {
  return kind === "other" ? "Another game" : `Pokémon ${NAMES[kind]}`;
}

/// A short badge: "WHITE · FR".
export function gameBadge(code: string): string {
  const kind = gameOf(code);
  if (kind === "other") return code;
  const lang = languageOf(code);
  return `${NAMES[kind].toUpperCase()}${lang ? ` · ${lang.short}` : ""}`;
}

/// The legendary on each game's box: Zekrom (644) on Black, Reshiram (643)
/// on White, Kyurem (646) on both of the second pair.
export function legendaryOf(kind: GameKind): number | null {
  return { black: 644, white: 643, black2: 646, white2: 646, other: null }[kind];
}

/// "2 h ago", "Yesterday", "Oct 18"; empty when not known.
export function since(seconds: number, now = Date.now() / 1000): string {
  if (!seconds) return "";
  const d = Math.max(0, now - seconds);
  if (d < 60) return "Just now";
  if (d < 3600) return `${Math.floor(d / 60)} min ago`;
  if (d < 86400) return `${Math.floor(d / 3600)} h ago`;
  if (d < 2 * 86400) return "Yesterday";
  if (d < 7 * 86400) return `${Math.floor(d / 86400)} days ago`;
  return new Date(seconds * 1000).toLocaleDateString(undefined, { month: "short", day: "numeric" });
}
