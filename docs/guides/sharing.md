# Share your mod

`Export` has two formats.

| | `.bw` | `.nds` |
|---|---|---|
| What it is | The mod alone | Your whole ROM with the mod in it |
| Who can play it | Anyone with eidos and their own ROM | DS emulators and flash cards |
| What works | Everything | What the DS game can hold |
| May you share it | Yes | No. It holds the game |

## `.bw`

Players open it with the eidos launcher. Before you export, fill in `Settings`:
name, author, version, a description and an icon. Raise the version each time.

## `.nds`

The export lists what it leaves out before it writes the ROM. Code mods, some
rules, mod settings and eidos interface text are the usual ones. `In the ROM,
not checked` marks what is in the ROM but has not been tested there.

The export is experimental. Back up your save before you use it with a new
version.

To share a ROM hack, share a patch, not the ROM.

## The mod list of the launcher

Mods in the launcher come from katalogos. Put the mod in a GitHub repository,
make a release, and add one line to the list. The steps are in
[publishing.md](https://github.com/Project-Holon/katalogos/blob/main/docs/publishing.md).

## Credits

Name the people whose sprites, music or maps you use, in the description or in
the repository. Ask first when they want to be asked.

## New versions

Players keep their saves, so do not change the meaning of a flag or a `state`
number that an older version used. Use a new one.
