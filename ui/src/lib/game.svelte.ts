// The pair of games at hand, for the views that name a file of the game by
// its number. kenon uses Black and White's numbers; most are translated by
// the core (core pair.rs), and the ones below are not archives.
import type { Status } from "./backend";
import type { Pair } from "./games";

export const game = $state<{ pair: Pair; texts: Record<number, number> }>({ pair: "bw", texts: {} });

export function setGame(status: Status) {
  game.pair = status.pair;
  game.texts = status.texts;
}

/// The bank of a/0/0/2 that is bank `first` of Black and White.
export const textBankOf = (first: number) => game.texts[first] ?? first;

/// The first Pokemon icon's member of a/0/0/7; its cells and animations come
/// before it.
export const firstIcon = () => (game.pair === "bw2" ? 8 : 7);
