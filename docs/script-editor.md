# The field script editor

The design of the editor for the game's field scripts: what NPCs, signs, triggers and map events say and do
(archive `a/0/5/7`). The file layout is in `game-data-map.md`, "Field scripts".

| Part | Where |
|---|---|
| Reading and writing the file, command sizes | `core/src/fieldscript.rs`, `script_commands.json` |
| Names, help, usual values | `core/src/scripthelp.rs`, `script_help.txt`, `script_steps.json` |
| Statements, from and to instructions | `core/src/scripttree.rs` |
| Text | `core/src/scripttext.rs` |
| Blocks and their edits | `core/src/scriptview.rs` |
| Names of flags, variables, people, subs and scripts | `core/src/scriptnames.rs`, `script_names.txt`, `map_names.txt` |
| What a number means where it is compared | `core/src/scriptflow.rs` |
| Commands of the mod, and their C code | `core/src/scriptcode.rs` |
| Files, saving, a copy for one event | `core/src/scriptfiles.rs` |
| The page | `ui/src/views/ScriptEditor.svelte`, `ui/src/lib/script/` |

## Two views of one script

A script has a text view and a block view. The text is the script. The block view is drawn from it, and an edit of a
block is an edit of the text: core reads the text, changes the statements, prints them, and the text editor takes the
lines that differ. So both views have one undo history and one form, and neither can hold something the other cannot.

```text
game file  <->  instructions with labels  <->  statements  <->  text  ->  blocks
                                                                 ^          |
                                                                 +-- edits -+
```

- **Instructions with labels.** The file in its own order: commands, movement lists, warp lists, and bytes that
  nothing reaches. Every distance in the file is a label here, so a command can be added anywhere.
- **Statements.** A command, an `if`, a loop, a section, a call, with their comments. There are no labels and no jumps.
- **Text** is the statements printed. Comments and blank lines are statements too, so an edit of a block keeps them.
- **Blocks** name a statement by its path: the part of the file, the statement in it, the block of that statement, and
  so on.

Rules that follow from this:

1. A feature is finished when it works in both views. A statement that only one view can show is a bug.
2. Both views share the selection, undo and error list. Switching views keeps the place.
3. Text with an error keeps the last good blocks, with the error shown there too. Blocks cannot be edited until the
   text reads again.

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

`core/src/script_help.txt`, written by hand, adds what an editor needs on top: a short name, one line of help, a group, and what
each argument means (item, species, move, trainer, flag, message, character, sound, zone, direction, yes or no). The
text editor's completion and help, the block pickers and the checks all read these two files. A command with no entry
there still shows, saves and runs, under its aletheia name with plain numbers.

Two more kinds of lines say what plain numbers mean. They are shown beside the number and offered in lists. The text
keeps the number.

| Line | Meaning |
|---|---|
| `gives AskYesNo \| 0 Yes \| 1 No` | What the results of a command stand for |
| `choice PlayScene scene \| 3 Ferris wheel \| ...` | What the numbers of an argument stand for |

A command named Is, Has, Can, Won, Knows, Needs or Was gives 0 for no and 1 for yes without a line.

## Names

Everything a script points at has a name, in both views and in the map editor.

| What | Name from |
|---|---|
| Flags, saved variables, shared scripts, sounds, subs | `script_names.txt`, written by hand from what the game's scripts do with them |
| Flags of item balls, hidden items and trainers | The item or the trainer |
| People | Their look: `Pilot`, `Cheren`. Two with one look get their number: `Policeman (7)` |
| Movement lists | Their steps: `walk_down_2_left` |
| Maps | `map_names.txt` where the game gives several maps one name, so each has its own |
| Scripts in the list | Who runs them: a person, a sign, a trigger, the map when it is entered, or `Arriving from Liberty Garden` |
| Numbers of a saved variable | Its line in `script_names.txt`: `0 not visited, 1 to 4 Team Plasma is there` |

A script that another map starts (`RunOnArrival`) is found through the warp that comes after it. In one place the
player walks to the next map and no warp says so: that map is written by hand (an `arrival` line).

A modder's own names for flags, variables and people are in `a/0/5/7/names.script.txt` of the mod. Renaming one changes
the name in every script of the mod. The names are not in the game file.

`scriptflow.rs` follows each variable from the command that set it to the place that compares it, through branches,
loops and subs. So `if result == 1` after `HasItem` shows `Yes`. When two ways lead there with different commands, the
number stays a number.

## Text

```text
// The guard at the pier.
script 3 Guard {
    LockCharacters()
    result = HasItem("Liberty Pass")
    if result == 1 and not flag 615 {
        Say(4)
        MoveCharacter(player, walk)
        WaitMovement()
    } else if temp0 > 2 {
        call refuse
    }
    end
}

sub refuse {
    Say(5) // the long one
    return
}

moves walk {
    WalkUp8F 2
}
```

| Form | Meaning |
|---|---|
| `script 3 Name {`, `script 2, 3 {`, `script 1 to 615 {` | What an event runs, by number. One script can have several numbers |
| `sub`, `moves`, `warps`, `unused` | Statements that others call, a movement list, a warp list, bytes no script reaches |
| `if`, `else if`, `else`, `while`, `switch` with `case 1, 2` and `default` | `and` binds before `or` |
| `section name {` with `leave name` | Statements that can be left early |
| `goto name`, `call name`, `break`, `continue`, `end`, `return` | |
| `flag "Got the Pokédex"`, `flag 12`, `not flag temp0` | Whether a flag is on. The number can be a variable |
| `temp0 = 5`, `temp0 = temp1`, `temp0 = Value(arg1)`, `+= -= *= /= %= &= |=` | Commands 40, 41 and 42, and the sums |
| `result = HasItem("Potion")` | A command that gives one result |
| `Say(4)`, `Say(4, window: 2)` | An argument with its usual value is left out, others are named |
| `RunScript(2805, "Potion", 1)` | A shared script with values for its arguments. `ownText` is this script's text bank |

Variables: `result`, `speaker` (the character spoken to), `arg0` to `arg15`, `temp0` to `temp63` (they last as long as
the script), `save_4091` (kept in the save, the number in hex). Words for numbers: `up down left right`, `yes no`,
`player`. Flags, people, sounds, maps, shared scripts, items, Pokémon and moves are written by name in quotes when only
one has that name. A number is always accepted too.

## Commands of the mod

A mod can add script commands. Each one is a C function of the mod's code, and reads like a command of the game:

```text
temp0 = ChoosePrize("Rare Candy", "Master Ball")
RunScript("Give an item", temp0, 3)
```

**Commands** in the editor makes and changes them: a name, up to eight values with a kind each (number, item, Pokémon,
person, flag and so on), and a result or none. The result counts as one of the eight. A command named Is, Has, Can, Won,
Knows, Needs or Was gives 1 for yes and 0 for no, like the game's. A mod has 64 commands at most.

A new command gets an empty function in `src/commands.c`:

```c
uint16_t ChoosePrize(uint16_t first, uint16_t other)
{
    return eidos_item_count(first) > eidos_item_count(other) ? other : first;
}
```

A command marked **Runs over several frames** gets the call's state first and its result last. The function gives 1
when it is done and 0 to run again the next frame. The script waits on the command until then:

```c
int WaitFrames(const EidosScriptCmd *cmd, uint16_t frames, uint16_t *result)
{
    if (cmd->call < frames) {
        return 0;
    }
    *result = cmd->call;
    return 1;
}
```

`cmd->call` is 0 at the first call and counts the frames waited. `cmd->vm` tells apart two scripts that run the command
at the same time.

| File | Written by |
|---|---|
| `src/commands.c` | The modder. kenon adds the empty function of a new command |
| `include/script_commands.h`, `src/script_commands.c` | kenon, after each change of the list |
| `a/0/5/7/names.script.txt` | kenon: `command \| 1 \| ChoosePrize first:item other:item result \| What it does` |
| `eidos_mod.txt` | kenon adds `state`, the mod's namespace, with the first command |

kenon also puts `script_commands_start();` at the start of `eidos_mod_start`.

A change of a command changes its calls in every saved and open script, its name and the first line of its function in
the mod's C files. A value that is new in a call is 0. What the function does with a renamed or removed value is for the
modder to change: the build shows the lines. A command that a saved script uses cannot be deleted.

**How a call works.** A call is eidos's command 1000, which needs eidos 0.2.14 or later:

| Bytes | Holds |
|---|---|
| 2 | 1000 |
| 2 | The length of the rest: 4, and 2 for each value |
| 4 | The command's key: FNV-1a 32 of `<namespace>:<name>`, as in `script-test:ChoosePrize` |
| 2 each | The values, then the variable for the result (0 for none) |

The namespace is the `state` line of `eidos_mod.txt`. kenon writes it once, from the mod's name, and keeps it when the
name changes: the keys of the saved calls come from it. A copy of a project keeps it too, so a mod and its copy cannot
run together. eidos keeps the first one's commands and names both mods in its log.

A value follows the game's rule: 16384 and up stands for a variable. So a number in a call is 16383 at most.

- A call takes 8 bytes, and 2 for each value or result.
- Without the mod's code, or before it is built, eidos steps over the call and the result keeps its old value.
- `temp0` to `temp63` are the script's own. A command changes only the variable it is given for its result.

**Commands of other mods.** `ModCommand` runs another mod's command by its namespace and name, with the values after
it. `HasCommand` gives 1 when a loaded mod has the command, so a script can do without it:

```text
temp0 = HasCommand("henosis:SetLevelCap")
if temp0 == 1 {
    ModCommand("henosis:SetLevelCap", 50)
}
```

A saved script keeps only the key. kenon keeps each such name it saves in `a/0/5/7/names.script.txt` (`other |
henosis:SetLevelCap`), so the text shows it again. A call that no name matches shows its key as a number, for example
`ModCommand(0x5FCEEB68, 1, 50, temp0)`.

**Mods from before command 1000.** Their calls went through command 1 of the game, after `temp53` to `temp62` were set.
kenon reads those calls. When the mod's commands are first listed, it writes every one as command 1000, and writes the
mod's code again to bind each command by its key. Build the mod after that.

## Size

The game loads the map's whole script file into memory when the map opens. The game's largest file has 33 KB. In eidos
a file of 47 KB works and one of 62 KB stops the game when the map opens. The editor warns above 46,000 bytes.

## Checks

`core/tests/fieldscript.rs` runs them on every script file of a ROM (`KENON_ROM`):

1. **Same bytes.** Every one of the 471 files, read and written with no change, is identical, as instructions, as
   statements and as text.
2. **Shift.** One `Nop` added at the start of each file, written, and read again gives the same commands and the same
   targets. The first check does not find a distance that was taken for a plain number. This one does.
3. **Edits.** Random changes of the statements, written and read again, give the same statements.
4. **Both views.** A block given its own values, or taken out and put back from its own text, changes nothing.
5. **Names.** Every flag, variable, sound and map in a script has a name, and every number that picks from a list has
   its words.
6. **Commands of the mod.** A call reads back as it was written, and another mod's call stays as it is.
7. **Copies.** A script copied into a map's own file shows the same messages, and the first one stays as it was.

A script that does not pass is a missing form, and the form is added.

## Storage

The mod keeps the text beside the file made from it: `a/0/5/7/72` and `a/0/5/7/72.script.txt`. eidos takes no member
from a name with a second dot. The text is there only when it holds something the file cannot (comments, names). It has
numbers where the editor shows the names of items, Pokémon and moves, so a new name in the mod does not change a script.
If the text no longer gives the mod's file, something else changed the file: the editor shows the file and says so.

## Shared scripts

Some files serve many places (863 is every trainer, and the ranges table names 45 more). The editor says who runs a
script, and offers a copy for this person, sign or trigger. The copy goes into the map's own file with the subs and
lists it uses. Its messages are copied into the map's text, so a change to the copy changes nothing else. A message
whose number is only known while playing keeps coming from its old bank when the command can name one.

A trainer's script id names the trainer. With a script of their own the game cannot tell who they are from it, so the
copy names the trainer itself and the battle starts only when the player talks to them.
