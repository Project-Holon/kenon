# A new Pokémon from start to finish

Make a Pokémon with its own stats, sprites, ability and move, and put it in the
grass. Do the steps in any order after the first one. The mod works after each
step, since a new Pokémon starts as a copy.

Need a Pokémon that is already in a later game? Look in `Templates` first.

## 1. Make it

1. Open `Pokémon` and click one that is close to yours: the same kind of stats
   and the same growth.
2. Press `New`, type the name and pick a sprite size. `Copy` starts with the
   sprites of the first one. Picking a size starts with empty sprites.

It now has a copy of everything: stats, moves, sprites and cry.

## 2. Stats, types and text

- `Stats`: the six base stats, one or two types, abilities, catch rate, growth
  rate, gender ratio, Egg Groups and held items.
- `Name and Pokedex`: the name, category, height, weight and the Pokédex text.
  `Unova Pokédex` gives it a place in the regional list.

A base stat total of 300 is a first stage, 500 a final stage and 600 a
legendary.

## 3. Moves

- `Learnset`: moves by level. Level 1 moves are the ones it starts with.
- `TMs and tutors`: tick what it can learn.
- `Egg moves`: what it can get by breeding.

For a move of its own, see
[a new ability, move or item](effects.md) and
[your first move animation](move-animations.md).

## 4. An ability

1. Open `Abilities`, press `New` and give it a name and a description.
2. Under `In battle`, pick what it works like and change the values, or make a
   rule of your own.
3. Go back to the Pokémon and pick it under `Ability 1`, `Ability 2` or `Hidden
   ability`.

[The effects guide](effects.md) has an example.

## 5. Battle sprites

Open `Pictures` and press `Battle animation...`.

| | |
|---|---|
| Files | A GIF, or one PNG for each frame |
| Sides | Front and back, each with its own animation |
| Size | At most 256 x 128. Most Pokémon of the game fit in 96 x 96 |
| Colors | 15 for the front and the back together, and see-through |
| Shiny | A second GIF with the same frames in other colors |

The feet belong at the bottom of the picture. `Height above ground (px)` lifts
one that floats. Long animations need more room than a DS sprite has. Those play
in eidos, and an exported `.nds` keeps the sprite the Pokémon had before.

A still picture works too. Add two or three frames with small changes and it
already looks alive.

## 6. The small pictures

All of them are on the `Pictures` tab. Click one to change it.

| Picture | Size |
|---|---|
| Icon | 32 x 64: two frames under each other. It uses one of the game's icon palettes |
| Walking sprite | Frames of 32 x 32, six or eight of them, for following the player |
| Footprint | 16 x 16, one color |

## 7. The cry

Open `Forms and cry`. Use another Pokémon's cry, or import a WAV up to 2.9
seconds long.

## 8. Evolution

Open `Evolutions` on the Pokémon it evolves *from* and pick yours under `Evolves
into`. `More ways to evolve` has conditions such as the time of day, a known
move or a place. Those need eidos 0.3.2.

For a three-stage line, make all three first and connect them after.

## 9. Forms

`Add form` under `Forms and cry` makes another form with its own stats, sprites
and ability. A Mega Evolution is a form too. Connect it with its stone under
`Battle gimmicks`.

## 10. Put it in the game

- In the grass: `Wild encounters`, pick the area and give it a slot. Or open the
  map and use `Wild Pokemon`.
- As a gift or a battle: [your first scripts](scripts.md).
- For a trainer: `Trainers`, `Party`.
- As a starter: `Starters`.

## 11. Look at it in the game

`Options`, next to `Test in game`, puts it in the party or starts a wild battle
with it. Check these:

- the front and the back in battle, normal and shiny
- the summary screen and the Pokédex
- the icon in the party and the box
- evolving, and the moves it learns

## Later

Do not remove a Pokémon from a mod that people already play. A save that holds
one would have nothing to show.
