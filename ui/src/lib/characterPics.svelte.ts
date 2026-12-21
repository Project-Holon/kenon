// The pictures of overworld characters (bridge `character/<code>/<frame>`):
// one counter for every view that shows them, bumped when the Characters
// view changes a sprite, so no view keeps an old picture.
import { asset } from "./backend";

export const characterPics = $state({ version: 0 });

/// A frame of a character's sprite as the field draws it.
export const characterFrame = (code: number, frame: number) =>
  asset(`character/${code}/${frame}`, characterPics.version);
