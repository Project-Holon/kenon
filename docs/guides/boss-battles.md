# Harder trainers and boss battles

To change one trainer, use the `Trainers` page ([guide](trainers.md)). These
rules change many at once, or change a trainer while the game runs.

## Level 1: everyone is stronger

Make a `Number` [option](options.md) with the key `boost`:

```rule
language 1
rule stronger_trainers on battle.trainer_mon
    do add event.level setting.boost
```

The rule runs once for each of the trainer's Pokémon before the battle.

## Level 2: only one trainer

Trainer 616 is the first new one:

```rule
language 1
rule stronger_boss on battle.trainer_mon
    when event.trainer_id == 616
    do add event.level 5
```

## Level 3: a different Pokémon later in the game

With four badges or more, trainer 616's sixth Pokémon is a level 40 Lucario
with Leftovers and Aura Sphere:

```rule
language 1
rule boss_team on battle.trainer_mon
    when event.trainer_id == 616 && event.index == 5 && badges >= 4
    do set event.species 448
    do set event.level 40
    do set event.item 234
    do set event.move1 396
```

Up to eidos 0.3.1, the new Pokémon shows the name of the one it replaced.

`event.index` counts from 0, so 5 is the sixth. The trainer needs six Pokémon on
the `Trainers` page, since a rule cannot add one. `do refuse` takes the Pokémon
out of the party instead.

## Level 4: a bonus for winning

```rule
language 1
rule trainer_bonus on battle.end
    when event.outcome == 0 && event.wild == 0
    do add money 500
```

`event.outcome` is 0 after a win.
