# Changelog

## 0.4.3

### Templates
- **Battle Effects**: Fixed 63 move and ability effects from the templates being left out when adding them to a mod. These effects require eidos 0.3.2.
- **Battle Rules**: Updated the rule checker and battle moments to eidos 0.3.2.

### Evolutions
- **Evolution Conditions**: Fixed `Knows a move of type` and `With a type in the party` failing in-game for the 17 original types (e.g., Pancham requiring a Dark type in the party).

## 0.4.2

### Black 2 and White 2
- **Mods for Black 2 and White 2**: `New project` asks which games a mod is for: Black and White, Black 2 and White 2, or both. A mod for both has a part for each pair, edited with its own ROM. Requires eidos 0.3.1.
- **Editing**: Added editing for Pokémon, moves, items, abilities, trainers, wild encounters, trades, sprites, icons, characters, walking sprites, textures, particles, music, sound effects and text. Maps, scripts, shops, starters, types, battle gimmicks, 3D models, new entries and `.nds` export are for Black and White only.
- **ROM Hacks**: `Open a project` reads Black 2 and White 2 hacks, and hacks shared as a whole `.nds` ROM for all four games.

### Templates
- **Later Generations**: Added `Templates`: 376 Pokémon, their forms, Mega Evolutions and Gigantamax forms, 375 moves, 151 abilities and 275 items from generations 6 to 9, with stats, learnsets, evolutions, sprites, icons, walking sprites, cries, animations and names in five languages. Pick single entries or whole lists, for a new project or an open one.
- **Conflicts**: Added a check that lists names and numbers the mod already uses before anything is added.
- **Fixed Numbers**: Gave template entries the same number in every mod.
- **Walking Sprites**: Added walking sprites for Victini to Genesect to Templates.

### Move Animations
- **Timeline**: Added `Moves > Animations`: camera, Pokémon, particles, background and sound on separate tracks, with settings by name, undo, and the script as text beside it. Each row has a `+` with what it can hold, from camera moves to particles.
- **Live Battle**: Added in-page animation playback with any two Pokémon, place, hour, season, weather and terrain, plus frame-by-frame steps on one screen or two. Requires eidos 0.3.2.

### History
- **One Line of Saves**: Added `History` beside the change count: every save is a point with the changes it made, and you can go back to any of them. Works for existing mods from the first time they open.

### Sidebar and Top Bar
- **One Row per Subject**: Grouped battle sprites, icons, walking sprites, footprints and cries as tabs under `Pokémon`, animations and particles under `Moves`, and sprites under `Trainers`. Related pages sit together in one order, and change lists follow the same order.
- **Changing Things Where They Are**: Added a `Change` button to trainer sprites, put walking sprites on each Pokémon's `Pictures` tab, and made wild encounters open on their map and go back.
- **Find a Page**: Added a sidebar search (`Ctrl+K`) that also matches words like "shiny" or "tileset".
- **Top Bar**: Reduced to one slim line. `History` is beside the change count, `Export` holds both formats, and the text language, theme and menu sounds are under `Preferences`.

### Docs
- **Beginner Guides**: Added `Guides` to the top bar. It opens to the guide for the current page. Nineteen guides cover Pokémon, Mega Evolution, effects, groups of moves, move animations, wild and shiny Pokémon, trainers, boss battles, maps, scripts, flags, textures, options, a Nuzlocke, field moves, common questions, testing and sharing.
- **Rules Guide**: Added `docs/rules.md` and the pages `Your first rule` and `When a rule does nothing` in `Rules > Docs`. Removed limits from `Not possible yet` that no longer apply.

### World
- **Footprints of Following Pokémon**: Added a footprints editor to `Walking sprites`, with a still and a moving preview on sand, snow and mud. Requires eidos 0.3.2.
- **New Trainers**: Added `New` on the Trainers page to create a trainer with its own party, speech and sprite, up to 364 of them.
- **Flags**: Added a page with every flag, its name, the scripts and people that use it, and the free ones. Flags 1 to 99 are marked as cleared each time a map is entered.
- **People on Other Maps**: Added pasting people, signs and triggers on any map, with their own script and its text. Pasting on another map used to copy a different person.
- **Invisible Characters**: Added `Invisible` to the character list to place a person the player cannot see but can talk to.
- **Pickup and Hidden Finds**: Added a page for Pickup items by level, items from dust clouds and bridge shadows, how often shaking grass and the other spots appear, and what Hidden Grottoes hold and how often they refill. Requires eidos 0.3.2.

### ROM Export
- **Protected Program Area**: Fixed exported `.nds` ROMs changing bytes in the secure area when a mod has new Pokémon or needs a larger save. Every export now checks that this area, the signature and the sealed code are the same as in your ROM.

### ROM Hack Import
- **Code Changes**: Converts TM and HM moves, item icons, Pokémon icon palettes, the type chart, added types, battle music by trainer class, moves with another move's effect or none, shiny odds, shiny locks, forgettable HMs, Triple Kick's power, Pickup items, special spots and Hidden Grottoes into the mod's own tables and rules. Works with hacks of every language.
- **Left-Out Code**: Lists what the import cannot convert by what it is about, such as the summary screen, and marks code the hack's author added.
- **Added Trainers**: Trainers, encounters and trades a hack adds are listed and can be edited.
- **Archives and Overlays**: Fixed hacks with wrong archive sizes or padded overlays failing to import.

### Pokémon and Moves
- **Battle Terrains**: Added a page for terrains of your own: turns, power by type, healing or damage each turn, what they block, background and messages. Requires eidos 0.3.2.
- **Ability Items**: Items can change a Pokémon to its other ability or its hidden one. Requires eidos 0.3.2.
- **In Battle Values**: The value an effect has without a change names the move, ability or item it comes from, and general effects such as `Stat multiplier` no longer show one.
- **More Ways to Evolve**: Added level, item and trade evolutions with conditions: friendship, held item, known move, time, rain, place, party, gender, nature and chance. Forms have their own on their `Forms` tab. Requires eidos 0.3.2.
- **Longer Level-Up Lists**: Raised the level-up learnset limit from 25 to 63 moves per Pokémon. More than 25 require eidos 0.3.2, and an exported `.nds` ROM keeps the last 25.
- **Trainer Animations**: Trainer front sprites take a GIF or separate frames, as Pokémon do.
- **Terrain Pictures**: Terrains take one of the game's effect backgrounds or a PNG.
- **Removing Entries**: Removing a Pokémon, move, item or ability no longer renumbers the ones after it.
- **Footprints**: Renamed the `Pokedex icons` page.
- **Moves of the Earlier Stage**: Added `Copy from` to fill a Pokémon's empty level-up list or empty TM and HM list from its pre-evolution.
- **Moves Without an Effect**: Added `None (no battle effect)` under `In battle`.

### Editing
- **Paste**: Fixed the right-click `Paste` asking for permission to read the clipboard.

### Testing
- **Test Options**: Added `Options` beside `Test in game` to set up the test save: the party with forms, moves and items, a wild or trainer battle to start in, the Bag, money, badges, the National Pokédex, flags, and the date and time.

### Mods
- **Messages in Rules**: Messages can hold names, such as the Pokémon, move or item, and replace the game's own line when a rule refuses. Requires eidos 0.3.2.
- **Rules and Tables by Name**: Added a picker view where you choose events, conditions, actions, Pokémon, moves, items, areas and settings from lists. `Pick` and `Text` switch between both views of the same file at any time.
- **Choice Settings**: Each value shows the number a rule reads, from 0.

## 0.4.1

Adds walking sprites for following Pokémon, static Pokémon icons and field moves in the party menu.

### Pokémon
- **Walking Sprites**: Added `Walking sprites`: a switch that makes the first party Pokémon follow the player, every walking sprite the game has, and PNG import per Pokémon, form, sex and shiny. Requires eidos 0.3.1.
- **Static Icons**: A single 32x32 PNG can be imported as a Pokémon icon. It fills every frame, so the icon stands still.

### Mods
- **Field Moves in the Party Menu**: Mods with API version 8 can add Fly, Dig, Teleport and the other field moves to the party menu of Pokémon that do not know them (`move.known`, site 2). Works in the exported ROM too. Requires eidos 0.3.1.
- **Rule Checker**: Added a warning for party menu rules in mods with an older API version.

## 0.4.0

Adds painting on the game's textures, mesh editing and import, terrain editing, battle music for single trainers and experimental export to a `.nds` ROM.

### 3D Models
- **Mesh Editing**: Added `3D models`: move, scale, extrude, duplicate and delete vertices, faces and parts, with normals and material colors.
- **Mesh Import and Export**: Added `.glb` and `.obj` import with their textures, and `.glb` export.
- **New Models from Old Ones**: Added `Make a copy`, which adds a building or prop as a new model and leaves the original as it is.

### Textures
- **Texture Painting**: 3D textures open in the pixel editor. `Pick on the map` opens the texture of the ground, wall or tree you click.
- **PNG Import and Export**: Added for every 3D texture, with a list of the maps that use it.

### Maps
- **Terrain**: Added `Paint ground`, `Copy ground` and `Paste ground here` for the selected tiles, and raising or lowering them.

### Trainers
- **Battle Music**: Added a battle song for a single trainer. Requires eidos 0.3.1.

### Export
- **DS ROM (experimental)**: Added `Export > ROM (.nds)`. New Pokémon, moves, items, abilities, types, TMs and overworld characters go into the game's own code. The dialog lists what the ROM leaves out.
- **Rules in the ROM**: Rules run in the exported game. A rule that sends a Pokémon to a closed PC box opens the boxes.
- **Mega Evolution, Terastallization, Dynamax and Z-Moves in the ROM**: `R` arms one on the move menu.
- **Mod Code in the ROM**: C code in `src/` is compiled for the DS, custom script commands included. The dialog names the calls that do nothing in a ROM. Requires the compiler from the Code page.
- **Battle Animations in the ROM**: Animated sprites of any length, new sounds, particle colors and six cell actors work as in eidos.
- **Settings in the ROM**: Added instant text, move and effect colors, the EV and IV summary, and map transitions as settings on the Options screen. The export dialog picks which ones and their defaults.
- **Real-Map Battles in the ROM**: Added eidos's real-map battles as the `Battle backdrop` setting: trainer and wild battles take place on the map where they start, with its time of day, season and weather. Water and flowers move, Pokémon stand in water, snow and sand, and caves are dark until Flash is used. Black City and White Forest keep the original backdrops. The first export can take several hours, later ones only redo changed maps.
- **Sun Shadows in the ROM**: Added the `Shadows` setting: shadows of people outdoors, and of Pokémon and trainers in real-map battles, take the shape of the sprite and follow the sun and the moon. Trees and buildings keep the shadows painted on the map, and shadows lie flat on slopes.
- **Starter Screen in the ROM**: The sprite, background color and type line follow the new starters.
- **Saves**: Extra Pokédex entries, rules and mod code change the save format. Saves of the original game do not load in such a ROM.

### Your changes
- **Undo of Tables**: Fixed undoing a rule's table leaving its line in the mod's manifest.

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
