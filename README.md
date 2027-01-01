<h1><img src="docs/banner.png" alt="kenon"></h1>

The modding suite for the native port of Pokémon Black, White, Black 2 and White 2.

[![Discord](https://img.shields.io/badge/Discord-Join-5865F2?style=for-the-badge&logo=discord&logoColor=white)](https://discord.gg/5s46T9XbZm)

## Download

[![Windows](https://img.shields.io/badge/Windows-Download-0078D6?style=for-the-badge&logo=windows11&logoColor=white)](https://github.com/Project-Holon/kenon/releases/latest/download/kenon-windows-setup.exe)
[![macOS](https://img.shields.io/badge/macOS-Download-000000?style=for-the-badge&logo=apple&logoColor=white)](https://github.com/Project-Holon/kenon/releases/latest/download/kenon-macos.dmg)
[![Linux AppImage](https://img.shields.io/badge/Linux-AppImage-FCC624?style=for-the-badge&logo=linux&logoColor=black)](https://github.com/Project-Holon/kenon/releases/latest/download/kenon-linux.AppImage)
[![Linux deb](https://img.shields.io/badge/Linux-.deb-A81D33?style=for-the-badge&logo=debian&logoColor=white)](https://github.com/Project-Holon/kenon/releases/latest/download/kenon-linux.deb)
[![Linux rpm](https://img.shields.io/badge/Linux-.rpm-51A2DA?style=for-the-badge&logo=fedora&logoColor=white)](https://github.com/Project-Holon/kenon/releases/latest/download/kenon-linux.rpm)

Click your system to download. The builds are not signed: on Windows, choose
"More info" then "Run anyway"; on macOS, right-click the app and choose Open
the first time.

## Status

kenon opens the user's own ROM (`.nds`) and reads everything from it at run
time; it ships no game data. Edits are saved as a mod folder that
[eidos](https://github.com/Project-Holon/eidos) loads.

## Milestones

- [x] **Milestone 1**: App, ROM reading and mod folders
  - [x] Desktop app (Tauri + Svelte), dark and light themes
  - [x] ROM check, NitroFS, archives, compression
  - [x] Mod folders: changes saved as member overrides, list of changes with undo
- [x] **Milestone 2**: Graphics
  - [x] Sprites, palettes, screens and animations
  - [x] Pixel editor (also per animation frame)
  - [x] Pictures named from the ROM (Pokémon, items, trainers)
  - [x] Battle, trainer and back sprite animations, including from a GIF
  - [x] Walking sprites for Pokémon that follow the player
  - [x] Move animations: a timeline beside a live battle, with the script as text
  - [x] Blank battle sprites of any size for new Pokémon
  - [x] 3D textures
- [x] **Milestone 3**: Data and text
  - [x] Tables: Pokémon, moves, items, trainers and parties, wild encounters, in-game trades, experience curves
  - [x] Wild encounters by Pokémon
  - [x] New Pokémon, moves, abilities, items, types and trainers
  - [x] Templates: Pokémon, moves, abilities and items from generations 6 to 9
  - [x] Evolutions with conditions, such as the time, a held item or a known move
  - [x] Pickup items, special encounter spots and Hidden Grottoes
  - [x] Starters: the three Pokémon and their level
  - [x] Battle gimmicks: Mega Evolution, Z-Moves, Dynamax and Terastallization tables, trainer Pokémon's Tera type, Dynamax level and Gigantamax, and items that change them
  - [x] Text banks
  - [x] Trainer speech
- [x] **Milestone 4**: Map editor
  - [x] World map with every place
  - [x] 3D map view (lighting, time of day, seasons, camera preview)
  - [x] Tile kinds: paint, fill, select, move, copy
  - [x] People, trainers, signs, hidden items, warps and triggers, copied between maps
  - [x] Flags: their names, what uses them, and which are free
  - [x] New interiors: a door's own copy of the interior behind it
  - [x] What events say and do, editable
  - [x] Script editor: any field script as blocks and as text side by side, with messages edited in place
  - [x] Script commands of your own, each a C function of the mod's code
  - [x] Buildings and props: move, turn, add, remove
  - [x] Music and wild Pokémon per map
- [x] **Milestone 5**: Mod packages and code
  - [x] `.bw` package (zip, lossless)
  - [x] Hook and rule editors (Monaco), checked against eidos
  - [x] Rules and tables by picking names from lists, or as text
  - [x] Mod settings, load order, conflict hints
  - [x] Mods for Black and White, Black 2 and White 2, or all four
  - [x] History: every save, and go back to any of them
  - [x] In-game tests with a chosen party, battle, items and flags
  - [x] Guides inside the app
  - [x] ROM hack patches (xdelta) turned into projects: changed members become editable changes; code changes are shown next to the game's code, with aletheia's function names
- [ ] **Milestone 6**: Full map building
  - [x] Copy map pieces between places
  - [x] Paint, raise and lower the ground
  - [x] Water and other animated textures in the map view
  - [x] Items on maps (item balls, hidden items)
  - [ ] Add new item balls
- [ ] **Milestone 7**: Remaining editors
  - [ ] Sound editing
  - [x] 3D texture editing
  - [x] 3D model editing, import and export
  - [x] Undo for deleted map events
- [ ] **Milestone 8**: Releases
  - [x] Release builds for Windows, Linux and macOS (CI)
  - [ ] App icons
  - [x] First release
  - [x] Automatic updates

## Releases

Pushing a tag `vX.Y.Z` builds the app for Windows, Linux and macOS and
publishes the builds as a GitHub release. Set the version first with
`npm run set-version -- X.Y.Z` (it updates `Cargo.toml`, `package.json`
and `app/tauri.conf.json`), commit, then tag. The builds are not signed by a
certificate. Updates are signed with kenon's own key: [docs/updates.md](docs/updates.md).
To build an installer without that key, run
`npm run tauri -- build --config '{"bundle":{"createUpdaterArtifacts":false}}'`.

## Guides

- [Step-by-step guides](docs/guides/README.md): new Pokémon, Mega Evolution, scripts,
  flags, maps, trainers, boss battles, a Nuzlocke and more, also under `Guides` in the app
- [Rules](docs/rules.md): change the game without code
- [Scripts](docs/script-editor.md): what people say and do on maps
- [Move animations](docs/move-animations.md)
- [Templates](docs/templates.md): the Pokémon, moves and items of later games
- [History](docs/history.md): go back to an earlier save of a mod

## Community

Join the [Project Holon Discord](https://discord.gg/5s46T9XbZm) to share custom mods, report editor bugs, request features, or get help with modding.

## Relationship to the other repositories

- [aletheia](https://github.com/Project-Holon/aletheia): the decompilation
  and the asset format knowledge kenon reuses.
- [eidos](https://github.com/Project-Holon/eidos): the engine kenon targets.

## License and legal

kenon is licensed under the GNU General Public License, version 3 (`LICENSE`). Versions up to 0.3.0 are under the MIT License (`LICENSE-MIT`). Kenon contains no game data and no reverse-engineered game
source; see `LEGAL.md`.
