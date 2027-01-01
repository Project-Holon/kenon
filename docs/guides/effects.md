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
