# Options for the player

An option is a setting in your mod that the player changes on the game's
settings screen. Make it under `Settings > Options`. The key is the name rules
use, so `repel` becomes `setting.repel`.

## On or off

Repel as a switch instead of an item. Make an `On or off` option with the key
`repel`:

```rule
language 1
rule repel on encounter.wild
    when setting.repel == 1 && event.level < level[0]
    do refuse
```

On is 1 and off is 0. `level[0]` is the level of the first Pokémon in the party.

## A number

Make a `Number` option with the key `exp`, from 0 to 300, with 100 as its
default:

```rule
language 1
rule exp_rate on mon.exp
    do set event.amount event.amount * setting.exp / 100
```

Now 50 is half the experience, 200 is double and 0 is none.

## A choice

Make a `Choice` option with the key `difficulty` and the choices Normal, Hard
and Very hard. They count from 0, so Hard is 1 and Very hard is 2:

```rule
language 1
rule harder on battle.trainer_mon
    when setting.difficulty == 1
    do add event.level 3
```

```rule
language 1
rule hardest on battle.trainer_mon
    when setting.difficulty == 2
    do add event.level 3 + badges
```

Very hard adds one more level for each badge. Put new choices at the end of the
list. Adding one in the middle shifts the numbers of the choices after it.

## Defaults and old saves

A default is only for players who have not chosen yet. If you change it later,
any value already in a save stays the same.
