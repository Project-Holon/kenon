// Opens the battle animation dialog of a Pokemon or form, or of a trainer sprite.
import { mount, unmount } from "svelte";
import BattleAnimation from "./BattleAnimation.svelte";

export function editAnimation(slot: number, name: string, onDone: () => void, trainer = false) {
  const host = mount(BattleAnimation, {
    target: document.body,
    props: { slot, name, trainer, onDone, onClose: () => unmount(host) },
  });
}
