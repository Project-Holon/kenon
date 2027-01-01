# Flags and variables

A flag is a yes or no that the game remembers, like whether an item was taken, a
trainer was beaten, or a person left. Scripts set and read flags. `Flags` lists
all of them, with the scripts and people that use each one.

## Which flag to use

| Flags | What happens to them |
|---|---|
| 1 to 99 | Turned off every time the player enters a map. Each map uses them for its own things |
| 2500 to 2719 | Free. Nothing in the game uses them. Take these for anything that has to last |
| 2765 to 2911 | Free, and turned off once a day |
| all others | Used by the game, or kept for trainers |

2911 is the last flag a save holds.

Use flags 1 to 99 only for something that may come back when the player leaves
and returns. A legendary with one of them can be caught again and again.

If many people each need a flag, write down which person has which, or give the
flag a name. In a script, click the number and type a name. The name then shows
up in every script and on the `Flags` page.

## A person's flag

Every person on a map can have a flag. The person is there while the flag is off
and gone while it is on. So a one-time battle sets the flag in its script, and
the person has the same flag in the map editor.

It works the other way around too. To make someone appear later, turn their flag
on when the game starts and off when they should appear.

## Trainers

A trainer does not need a flag from you. Trainer 20 has flag 1440, which is 1420
plus the trainer number. The game turns it on when they are beaten. New trainers
have theirs too, up to 2399.

## Coming back

| How often | What to do |
|---|---|
| Every visit | A flag from 1 to 99 |
| Every day | A flag from 2765 to 2911 |
| Every week | The same, and `GetWeekday` in the script ([example](scripts.md#a-pokémon-every-monday)) |
| Never | A flag from 2500 to 2719 |

## Variables

A variable holds a number instead of a yes or no.

| Name | How long it lasts |
|---|---|
| `temp0` to `temp63` | While the script runs |
| `save_40e8` and others | In the save |
| `state.<name>` | In the save. Only [rules](../rules.md) can use them |

`result` is where most commands put their answer. The next command may overwrite
it, so check it right away or copy it to a `temp`.
