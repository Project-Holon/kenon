// The copied piece of ground, kept while the user moves to another map.

export interface Before {
  chunk: number;
  bytes: number[];
}

export interface Outcome {
  also: string[];
  repeats: boolean;
  skipped: number;
  before: Before[];
}

export interface GroundClip {
  zone: number;
  name: string;
  x: number;
  z: number;
  w: number;
  h: number;
}

/// A refusal as a sentence.
export function sentence(e: unknown): string {
  const s = String(e);
  return s.charAt(0).toUpperCase() + s.slice(1) + (/[.!?]$/.test(s) ? "" : ".");
}

export const ground = $state<{ clip: GroundClip | null; kindToo: boolean; up: number }>({ clip: null, kindToo: true, up: 0 });
