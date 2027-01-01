# A new ability, move or item that does something

`New` on the `Moves`, `Abilities` or `Items` page copies the selected one with a
new name. What it does in battle is under `In battle`.

## Like one the game has

1. Press `New`, give it a name, and open `In battle`.
2. Under `Works like`, pick the move, ability or item that is closest.
3. Change its values below, such as the chance or the stat.
4. Press `Save`.

You can make an ability like Blaze for another type this way, or a Leftovers
that heals more. `Not set` keeps the original value.

`Add another effect...` puts a second effect on the same entry. They run in the
order listed. `Only while` limits an effect to a weather, terrain or side.

Set the move's power, type, accuracy and targets under `Data` and press `Save`.
Those do not come from `Works like`.

## With a rule of your own

When nothing in the game is close, pick `My own rule`. Under `Runs when`, pick
the moments in battle, then press `Make the rule`. The rule opens under `Rules`.

This one heals the holder 10 HP at the end of each turn:

```rule
language 1
rule slow_heal on battle.code
    when event.point == 118 && battle_value[2] == event.owner
    do battle heal event.owner, 10
```

`event.point` is the moment. `event.owner` is the Pokémon that has the ability
or item. You need the second condition because the rule runs at the end of every
Pokémon's turn, and only the owner should heal. In `Pick`, the moments and
values have names. The `battle` line stays as text there.

A rule of your own can heal, damage, change stats, give or cure a status, change
types, start weather or terrain, and change power, accuracy and damage.

## Damage and Leech Seed in one move

1. On the `Moves` page, click an attack such as Razor Leaf and press `New`.
2. Under `Data`, set the effect category to `Damage, may cause a condition`, the
   condition to Leech Seed, the chance to 100 and the duration to `Until cured`.
3. Under `In battle`, set `Works like` to Leech Seed. Without this, the drained
   HP does not go to the user.
4. Under `Data`, open `Advanced` and set the trainer AI effect. 0 is for a move
   with good damage. 84 is for a weak one, so trainers do not use it on Grass
   types or on a Pokémon that is already seeded.
5. Give the move to a Pokémon and press `Save`.

## Abilities with a rule

For each of these, pick `My own rule` on the ability. Under `Runs when`, pick
`Takes damage from a move` and press `Make the rule`. 165 is the number of the
first new ability. Replace it with yours.

Stamina raises Defense each time the holder is hit:

```rule
language 1
rule stamina on battle.code
    when event.id == 165 && event.kind == 4
    when event.point == 75 && battle_value[4] == event.owner
    do battle stat event.owner, 2, 1
```

75 is right after damage, and `battle_value[4]` is the Pokémon that was hit.
In the last line, 2 is Defense and 1 is how many stages.

Cotton Down lowers the attacker's Speed instead. `battle_value[3]` is the
attacker and 5 is Speed:

```rule
language 1
rule cotton_down on battle.code
    when event.id == 165 && event.kind == 4
    when event.point == 75 && battle_value[4] == event.owner
    do battle stat battle_value[3], 5, -1
```

Berserk raises Sp. Atk once when the holder drops to half its HP. It has to
track whether it already triggered, and `battle_work[0]` stores that:

```rule
language 1
rule berserk on battle.code
    when event.id == 165 && event.kind == 4
    when event.point == 75 && battle_value[4] == event.owner && battle_work[0] == 0
    when hp[event.mon] * 2 <= max_hp[event.mon]
    do battle stat event.owner, 3, 1
    do set battle_work[0] 1
```

A second rule resets it after the holder is healed:

```rule
language 1
rule berserk_again on battle.code
    when event.id == 165 && event.kind == 4
    when event.point == 75 && battle_value[4] == event.owner
    when hp[event.mon] * 2 > max_hp[event.mon]
    do set battle_work[0] 0
```

## A new move needs an animation

Without one, it plays the animation of the move under `Works like`, or Pound.
See [your first move animation](move-animations.md).

## A new item needs a way to get it

Add it to a shop, put it on a map or give it in a script. `New icon...` takes a
32 x 32 PNG.

## A new ability needs a Pokémon

On the Pokémon's page, `Stats` has `Ability 1`, `Ability 2` and
`Hidden ability`.

## Later generations

Look in `Templates` first. It has the moves, abilities and items from
generations 6 to 9. `Effect incomplete` marks the ones that do not do everything
yet.
