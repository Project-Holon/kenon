# The field script editor

The design of the editor for the game's field scripts: what NPCs, signs, triggers and map events say and do
(archive `a/0/5/7`). The file layout is in `game-data-map.md`, "Field scripts".

Status, 2026-12-20: the command table and the instruction form exist (`core/src/fieldscript.rs`), with the first two
checks below passing on every script file. The tree, the text and the blocks are not built yet.

## Two views of one script

A script has a text view and a block view. Neither is made from the other. Both show the same tree, and an edit in
either one changes that tree.

```text
game file  <->  instructions with labels  <->  script tree  <->  text
                                                            <->  blocks
```

- **Instructions with labels.** The file in its own order: commands, movement lists, warp lists, and bytes that
  nothing reaches. Every distance in the file is a label here, so a command can be added anywhere.
- **Script tree.** Statements: a command, an `if`, a loop, a section, a call. Every statement has an id, its place in
  the text and its comment. There are no labels and no jumps in it.
- **Text** is the tree printed, and is read back into it. It is what the mod stores.
- **Blocks** are the tree drawn. A block edit is an edit of the tree (insert, move, delete, set an argument), and the
  text changes only on the lines of that statement. Comments and blank lines elsewhere stay.

Rules that follow from this:

1. A feature is finished when it works in both views. A statement that only one view can show is a bug.
2. Both views share the selection, undo and error list. Switching views keeps the place.
3. Text with an error keeps the last good tree on the block side, with the error shown there too. Blocks cannot be
   edited until the text reads again.

## What the game's scripts look like

Measured on the Black ROM, over all 471 script files (3,206 scripts, 75,385 commands):

| Fact | Count |
|---|---|
| `if`, with or without `else` | about 3,470 |
| `switch` | 338, with 1,776 cases |
| `while` | 71 |
| Scripts with jumps written by hand, to endings that branches share (file 859, script 2) | 1 |
| Jumps from one script into another, or back into the middle of something | 0 |
| Conditional jumps that follow a known condition pattern | 8,017 of 8,017 |
| Commands the game's scripts use | 551 of 600 |
| Uses covered by the 50 most common commands | 92 % |
| Bytes that no script reaches, without padding | 12,037 of 416,510 |

Movement and warp lists always start on a multiple of 4 (2,489 of 2,489), as the game reads their halfwords in place.
The writer adds the zero bytes for that, so a command of an odd size does not move a list to a bad place.

The scripts were compiled from structured source, and the jumps have one fixed layout for each statement. So both views
nest, and every script of the game is shown the same way. A flow graph, labels and jumps are not needed.

A **section** is a named group of statements that can be left early. It stands for the jumps written by hand:

```text
section done {
    if answer == 0 {
        leave done
    }
    ...
}
```

A command after a `return` that closes a case is never reached, but the compiler wrote it. The tree leaves it out, and
the writer puts it back.

## The command table

`core/src/script_commands.json` holds each command's number, its name in aletheia, and its arguments in the order the
game reads them. `tools/script-commands.py` makes it from the aletheia source and stops if a command's arguments do
not add up to its known size.

| Argument kind | Size | Meaning |
|---|---|---|
| `value` | 2 | A number, or a variable read for its value |
| `var` | 2 | A variable the command uses, usually for its result |
| `u8`, `u16`, `u32` | 1, 2, 4 | A plain number |
| `code` | 4 | A place in the script: 4, 30, 31, 32 |
| `data` | 4 | A movement list (100) or a warp list (459) |

A second table, written by hand, adds what an editor needs on top: a short name, one line of help, a group, and what
each argument means (item, species, move, trainer, flag, message, character, sound, zone, direction, yes or no). The
text editor's completion and help, the block pickers and the checks all read these two tables. A command with no entry
there still shows, saves and runs, under its aletheia name with plain numbers.

## Text

```text
script 3 {
    call CheckPass
    if result != 1 {
        Say "It is small compared to a luxury liner, ..."
        end
    }
    ...
}

sub CheckPass {
    if HasItem(Liberty Pass, 1) == 1 {
        result = HasMysteryGiftRecord(1)
    } else {
        result = 0
    }
    return
}
```

The syntax is settled when the printer is written, against real scripts. Fixed now:

- Conditions print as one expression, with `and` and `or`.
- Names are used for anything the game or the mod names. A number is always accepted too.
- `;` starts a comment, as in the animation scripts.

## What has to pass before editing is allowed

1. **Same bytes.** Every one of the 471 files, read and written with no change, is identical. This holds for the
   instruction form and again for the text.
2. **Shift.** One `Nop` added at the start of each file, written, and read again gives the same commands and the same
   targets. The first check does not find a distance that was taken for a plain number. This one does.
3. **Both views.** Every tree goes through the block form and back with no change.
4. **In the game.** The Liberty Pass change made in the editor, and an NPC with a longer script of its own.

These are for all 3,206 scripts. A script that does not pass is a missing form in the tree, and the form is added.

## Storage

The mod keeps the text (`scripts/<file>.txt`) beside the file made from it (`a/0/5/7/<file>`). The text holds the names
and comments, which the game's file cannot. If the game file was changed by something else, the editor shows the game
file and says so.

To check before this is built: that eidos ignores a `scripts` folder in a mod, and what a longer script does to the
memory the game loads it into.

## Shared scripts

Some files serve many places (863 is every trainer, and the ranges table names 45 more). The editor says what a script
is used by before it is changed, and offers a copy for this NPC only.

## Order of work

1. Instruction form, with checks 1 and 2. Done.
2. Tree, text and block form together, with checks 1 and 3.
3. The editor page with both views, opened from an NPC, a sign, a trigger or a map event.
4. Names and help for the 100 most common commands (97 % of uses), then the rest.
5. The in-game check.
6. Ready-made pieces (give an item once, ask yes or no, a trainer with lines), then commands the game never had.
