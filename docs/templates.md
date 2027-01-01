# Templates

A template is a list of ready-made Pokémon, forms, moves, abilities, items,
types and evolutions. kenon adds the picked entries to a mod through the same
code as its own pages, so each one can be edited like any other.

The app reads templates from a repository (`HOME` in `app/src/templates.rs`).
`KENON_TEMPLATES` names a local folder instead.

    index.json            the templates: id, name, description, tags, color, cover, counts
    <id>.json             one template
    <id>.png              its icons in one picture, 32 a row, 32x32 each:
                          the Pokémon, the forms, then the items
    <id>-cover.png        the picture on its card, 320x120, see-through
    pics/<key>/<file>     an entry's pictures and cry
    pics/walking/<file>   walking sprites for Pokémon of the game

## Numbers

Every entry has a fixed number, the same in every mod, so two mods with the
same Pokémon agree on it. A released number never changes.

| List | Number | Kept for templates |
|---|---|---|
| Pokémon | National number + 65 | 715 to 1299 |
| Forms | a run for each Pokémon from 1300 | to 1899 |
| Moves | the later games' number, G-Max Moves from 1000 | 560 to 1199 |
| Abilities | the later games' number, one more from 255 on | 165 to 499 |
| Items | a fixed list from 627 | to 1699 |

A modder's own entry goes after the kept numbers once the mod has template
entries in that list. A taken number gives the template's entry the next free
one, and kenon says so before adding. Numbers can have gaps: removing an entry
does not move the others.

## Adding

`plan` works out what the picks need (a Pokémon's moves, abilities and types, a
Mega Evolution's stone, a Z-Crystal's Z-Move), the numbers and the conflicts.
`apply` writes it. An entry of the mod with the same name is a conflict: the
mod's own stays unless the modder picks the template's.

`~templates.kenon` in the mod notes which number each template entry got.
Packages leave it out.

## Format

JSON, `"format": 1`. A reference is a number (an entry of the game) or a key
(an entry of the template).

| Field | |
|---|---|
| `types`, `items`, `abilities`, `moves` | `key`, `id`, `name` and `text` by language, `like` (the game's entry it starts as), `values`, `refs`, `kinds`, `effect`, `rules`, `todo` |
| `moves[].animation` | its animation as text (`docs/move-animations.md`) |
| `species` | also `number`, `kind`, `level`, `machine`, `egg`, `from` (how it evolves) |
| `forms` | `species`, `kind` (`mega`, `gmax`, `region`, `form`), its own `level` and `machine`, `item` or `move` for a Mega Evolution, `gmax` for a G-Max Move |
| `evolutions` | evolutions from or into one form |
| `lines` | lines of eidos's gimmick tables, with `{key}` for an entry and `{key@}` for a form |
| `walking` | walking sprites for the game's own Pokémon |
| `chart` | a change to the game's type chart, offered on its own |

`effect` is a line of eidos's battle tables and `rules` are bodies of
`battle.code` rules, both with `{key}` for an entry. `todo` says what an entry
should do and does not yet. kenon lists those after adding.

Text in a template is data: keys are checked before they name a file, and a
value cannot add lines of its own to the mod's files.
