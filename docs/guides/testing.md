# Test your mod

`Test in game` starts eidos with the mod and a separate save. It never changes
your own saves.

## The test save

The first test copies your save. After that the mod keeps its own, so you pick
up where you left off. To start over, close the game and delete the mod's folder
in `kenon-tests`, inside the eidos user folder (`%APPDATA%\eidos` on Windows).
The next test copies your save again.

## Get there faster

`Options`, next to `Test in game`, sets up the next test:

- a party, with level, moves and held items
- a wild or trainer battle that starts right away
- items and money
- all badges and Fly destinations, the National Pokédex, the C-Gear
- flags to turn on
- the date and time, which also sets the season

## My change does not show

| What you changed | Why it may not show |
|---|---|
| Anything | It is not saved. Look for `Save` in red |
| A person, item or event | Its flag is already on in the test save. Delete the test save, or use another flag |
| A Pokémon's stats, ability or moves | One already in the party keeps its moves and ability. Get a new one |
| A wild Pokémon | Some maps have different ones for each season. Check all four |
| A map | You are standing on it. Leave and come back |
| Text | `Text language` under `Preferences` is set to another language |
| An option's default | The save already has a value. Change it on the game's settings screen |
| A rule | See [when a rule does nothing](../rules.md#when-a-rule-does-nothing) |

## Find out which change broke it

`History`, next to the change count, has every save of the mod. Go back to one
that worked and test it. Then go forward until it breaks. Going back does not
lose anything, since the newest state stays in the list.

The change count opens the list of changes. You can undo each one on its own.

## Before you share it

- Start a new game once. Your test save is past the beginning.
- Play with only this mod on.
- Check `Settings > Conflicts` for other mods that change the same things.
