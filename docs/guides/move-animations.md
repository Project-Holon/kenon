# Your first move animation

Open `Moves`, then the `Animations` tab. Requires eidos 0.3.2.

## Look at one first

Pick a move such as Pound. It plays in the preview, and below it is the
timeline. Each row holds one kind of thing: camera, the user, the target,
effects, background, sound. The red line is where the animation is now. Drag it,
or use `-1` and `+1` to go one frame at a time.

## Start from one that is close

On a new move, pick a move under `Replace with the animation of` and press
`Replace`. Changing a few blocks is much faster than starting with nothing.

## Add something

1. Put the red line where it should start.
2. Press the **+** on a row and pick what to add. You can also right-click an
   empty spot on the row.
3. The new block is selected. Its settings are on the right.

| Row | What it can hold |
|---|---|
| Camera | Go to the target, the user or the whole field, shake, turn |
| User, Target | Move, stretch, rotate, sway, tint, fade, hide |
| Effects | Particles: on the spot, travelling, circling, or over the whole screen |
| Background | Tint the scene, another background, hide the platforms |
| Sound | Sound effects, cries, volume and side |

Drag a block to move it. Drag the end of its solid part to change how long it
takes.

## Particles

A particles block names a file and an emitter in it. The list says which moves
use each file, so type the name of a move that has the look you want. The `Particles`
tab shows them and changes their colors and pictures.

## Waits

The grey bars in the `Waits` row hold everything after them until something is
done: the camera, the particles, the sound. If a part starts too early, it is on
the wrong side of a wait. If the animation never ends, a wait is waiting for
something that does not stop.

## Test it

The preview plays with any two Pokémon. Change the side that attacks and look
again, since an animation that looks right from one side can go the wrong way
from the other. `You attack` switches sides.

The timing in detail is in [move-animations.md](../move-animations.md).
