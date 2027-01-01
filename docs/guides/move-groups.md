# Groups of moves

The game has no list for kicks, slices, or healing moves, so you put them in a
table. A rule can then treat every move in it the same way. Each level below
adds to the one before.

## Level 1: make the list

On the `Tables` page, make a table named `kicks`. Each line is a move number and
a 1:

| Move | Number |
|---|---|
| Double Kick | 24 |
| Mega Kick | 25 |
| Jump Kick | 26 |
| Rolling Kick | 27 |
| Low Kick | 67 |
| High Jump Kick | 136 |
| Triple Kick | 167 |
| Blaze Kick | 299 |
| Low Sweep | 490 |

A move that is not in the table counts as 0. Add your own new moves by number.

## Level 2: every kick is stronger

```rule
language 1
rule kicks on battle.damage
    when table.kicks[event.move] == 1
    do set event.amount event.amount * 120 / 100
```

This is 20% more damage for everyone. Multiply before you divide, because rules
only have whole numbers. An amount of 0 is a hit that takes no
HP. Up to eidos 0.3.1, 0 is ignored and the move does its normal damage.

## Level 3: only with an ability

Make a new ability on the `Abilities` page and look at its number. The first new
one is 165.

```rule
language 1
rule kicks on battle.damage
    when table.kicks[event.move] == 1 && ability[event.attacker] == 165
    do set event.amount event.amount * 120 / 100
```

## Level 4: only when hurt

Kicks do 50% more when the attacker has a third of its HP or less:

```rule
language 1
rule kicks on battle.damage
    when table.kicks[event.move] == 1 && hp[event.attacker] * 3 <= max_hp[event.attacker]
    do set event.amount event.amount * 150 / 100
```

## Level 5: the group goes first

Priority is decided before any damage, so this needs a rule on the ability
itself.

1. On the ability's page, open `In battle` and pick `My own rule`.
2. Under `Runs when`, pick `Move priority`.
3. Press `Make the rule` and use this text:

```rule
language 1
rule kicks_first on battle.code
    when event.id == 165 && event.kind == 4 && event.point == 17
    when battle_value[3] == event.owner && table.kicks[battle_value[18]] == 1
    do add battle_value[24] 1
```

`battle_value[3]` is the attacker, `battle_value[18]` is the move, and
`battle_value[24]` is its priority. For Triage, use a table of healing moves
and add 3.

## Another number for each move

The table can hold a percentage instead of a 1. Set the table's `default` to
100, so a move that is not in it stays the same:

```rule
language 1
rule boosted_moves on battle.damage
    when table.boost[event.move] != 100
    do set event.amount event.amount * table.boost[event.move] / 100
```
