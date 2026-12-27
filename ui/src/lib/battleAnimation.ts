// Opens the battle animation dialog of a Pokemon or form.
import { mount, unmount } from "svelte";
import BattleAnimation from "./BattleAnimation.svelte";

export function editAnimation(slot: number, name: string, onDone: () => void) {
  const host = mount(BattleAnimation, {
    target: document.body,
    props: { slot, name, onDone, onClose: () => unmount(host) },
  });
}
