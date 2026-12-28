# Changelog

## 0.3.1

Fixes the game freezing when an added form of one of its own Pokémon levels up.

### Pokémon
- **Level-Up Moves of Added Forms**: Fixed forms added to the game's own Pokémon having no level-up moves, which froze the game when they leveled up. They start with the moves of their species. Projects made with 0.2.5 to 0.3.0 are repaired when opened. Export the mod again to include the fix.

## 0.3.0

Adds custom interiors for any door, and fixes trainer sprites in battle, imported summary pictures and false errors in rules.

### Maps
- **New Interiors**: Added `Make its own copy` to a door's warp. The door gets its own copy of the interior behind it, with its own objects, people, scripts and text, and an exit back to the same door. Before turning the mod off, players must leave an added map and save.
- **Warp Exits**: A door's warp now shows where the exit of its interior leads, with a `Go there` button.
- **Warp Position**: Fixed new warps being placed half a tile off.
- **Object Model**: The next object added to a map uses the model chosen last.
- **Selection**: Fixed the panel still displaying a selected object after clicking a person, sign or warp.

### Battle Sprites
- **Summary Pictures from GIFs**: Fixed the summary and Pokédex picture of an imported animation having scrambled tiles. Projects made with 0.2.9 are repaired when opened. Export the mod again to include the fix.

### Trainers
- **Front Sprites in Battle**: Fixed edits to a trainer's front sprite not appearing in battle. Projects made with earlier versions are updated when opened. Export the mod again to include the fix.

### Rules
- **Rule Checker**: Fixed false errors on fields and actions added in eidos 0.3.0: `shiny_odds` and `shiny_mode` on `mon.create`, and `battle.code` rules.
- **Mod API Docs**: Added the battle code calls, the `battle` rule action and the events of eidos 0.3.0 to the built-in docs.
- **Required Version**: Fixed features of eidos 0.3.0 being listed as requiring 0.2.14, a version that was never released.

## 0.2.9

Adds GIF import for battle sprites and battle effects that depend on terrain or weather, and fixes the Linux AppImage freezing when kenon plays a sound.

### Battle Sprites
- **GIF Import**: Added `Battle animation...` to a Pokémon's `Pictures` tab. It imports a GIF for the front or back sprite, with an optional shiny GIF. Front and back share 15 colors. Animations too large for one sprite sheet require eidos 0.3.1.
- **Blank Sprites**: Fixed blank battle sprites from kenon 0.2.6 to 0.2.8, which could crash the game at the start of a battle. Open the project in 0.2.9 and export the mod again.
- **Animations from Scratch**: The same window adds PNG or blank frames, duplicates, reorders and deletes them, and sets the time of each one.

### Battle Effects
- **Conditions**: Added `Only while` to the effects of abilities, moves and items. An effect can depend on a terrain, the weather, Trick Room or Gravity. Requires eidos 0.3.1.
- **New Ability Effects**: Added `Stat multiplier` and `Start a terrain`. Surge Surfer is a Speed multiplier of 2 while Electric Terrain is up. Requires eidos 0.3.1.
- **Custom Code Lines**: Fixed saving an effect deleting other entries' hand-written `code` lines from the handler tables. `In battle` now displays those lines.
- **HP Amounts**: Fixed `HP amount` listing only 1/1 and 1/16.

### Linux
- **Freeze at the First Sound**: Fixed the AppImage freezing after adding a ROM or clicking `New project` with sound on. The AppImage now includes the audio plugins it needs, and the deb package installs them. If the update does not install itself, download the AppImage by hand.

### ROM Hacks
- **Patches for Other Games**: Importing an xdelta patch now displays an error message when the open ROM is not Black or White.

## 0.2.8

Adds automatic updates and double battles with one trainer. Install this version by hand. Later versions install themselves.

### Updates
- **Automatic Updates**: kenon now checks for a new version at start, installs it, and restarts. It asks first when a project is open. Turn it off with `Update automatically` on the start screen.
- **Linux Packages**: The deb and rpm packages show a download link when a new version is out. The AppImage updates itself.

### Trainers
- **Double Battles with One Trainer**: Added a note to Double trainers that stand alone on a map. Requires an eidos version after 0.3.0. Older versions freeze when the trainer spots the player.
- **Trainer Lines**: The `Says` tab now offers only the lines a trainer can say, including `Too few Pokémon` for Double, Triple, and Rotation battles.

## 0.2.7

Adds a script editor and pages for overworld characters, starters, and battle gimmicks.

### Scripts
- **Script Editor**: Added a `Scripts` page showing any field script side by side as blocks and text. Both views edit the same script and share one undo history. Messages are edited in place, and people, flags, variables, sounds, and maps appear by name.
- **Scripts from the Map Editor**: Added a `Scripts` button to maps and `Edit script` to people and signs. Scripts shared across maps can be copied for a single map, including their messages.
- **Custom Script Commands**: Mods can define custom script commands as C functions in the mod's code. Requires eidos 0.2.14.

### Characters
- **Characters Page**: Added a page listing every overworld character and its sprite frames. Sprites can be saved as a PNG sheet, replaced from a PNG, or restored. Images with more than 15 colors are reduced to 15. Replacing a sprite that several characters share requires eidos 0.2.14.
- **New Characters**: New characters are based on an existing one, each with its own sprite and name. Requires eidos 0.2.14.

### Pokémon & Battles
- **Starters**: Added a `Starters` page to set the three starter Pokémon and their level, with a warning when rival teams still use the original starters. Mod-added starters require eidos 0.2.10.
- **Battle Gimmicks**: Added a `Battle gimmicks` page for Mega Evolution, Z-Moves, Dynamax, and Terastallization. Trainer Pokémon can have a Tera type, Dynamax level, and Gigantamax. Items can change these when used. Requires eidos 0.2.10.
- **New Forms**: Base-game Pokémon without forms can now be given new forms, such as Mega and Gigantamax.

### Fixes
- **Trainer Parties**: Fixed the `Extras` and remove buttons overflowing the `Party` tab in windows narrower than about 1400 pixels.
- **Top Bar**: Fixed the project name disappearing and the change count overlapping `Text language` at the default window size.
- **Pokédex Height and Weight**: Fixed Pokédex entries keeping the old height and weight after changes in `Stats and moves`. Entries now update in every language using each language's units.
- **Translations of Added Pokémon**: Fixed translated names and Pokédex text shifting to the wrong Pokémon after removing an added Pokémon or renumbering a form.
