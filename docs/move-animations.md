# Move animations

`Battle > Move animations` edits a move's animation script (`a/0/6/6`) on a
timeline, beside the battle playing it.

## The timeline

`ui/src/lib/anim/model.ts` turns a script into sections and back. A section
ends at a command that waits or jumps. Inside one, each command has a frame,
and moving it writes the waits again. Sections nobody changed keep their lines
as they were.

The clock is the game's:

| Line | Frames |
|---|---|
| a command | 1, or 0 after `FramePacing 0` |
| `FramePacing 1` | 1 |
| `WaitFrames n` | n + 1, then the pacing is 1 |
| `WaitUntilIdle` | at least 2, then the pacing is 1 |
| `LoadParticles` | 2 |

A wait that depends on particles or sound is an estimate (striped) until the
preview has played the animation.

`model.test.mjs` checks that scripts come back unchanged and that every command
keeps its frame:

    cd ui
    node --experimental-strip-types src/lib/anim/model.test.mjs <scripts.json>

## The preview

`app/src/live.rs` starts one eidos with `--preview-serve` for as long as the
page is open. Commands go to its stdin and events come from its stdout, a JSON
object a line. Pictures come through shared memory. The format is in eidos's
`docs/preview-serve.md`. It needs eidos 0.3.2.

kenon compiles the script itself and maps the byte offsets in eidos's events to
lines. A script that does not compile is never sent.
