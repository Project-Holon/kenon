# A Nuzlocke from start to finish

Each part below works alone. Add only the ones you want, and put an
[option](options.md) in front of any of them.

## Level 1: one catch in each area

Two rules. The first remembers where the player caught something:

```rule
language 1
rule mark_area on catch.result
    when event.caught == 1
    do set state.caught_in[area] 1
```

The second blocks the ball there from then on:

```rule
language 1
rule one_per_area on catch.attempt
    when state.caught_in[area] == 1
    do refuse
    do message "You already caught a Pokémon here."
```

`area` is the place name the game shows, so all floors of a cave are one area.
`state.caught_in` is in the save. A blocked ball stays in the Bag, but the turn
is used.

To allow shiny Pokémon anyway, add `&& event.shiny == 0` to the condition of the
second rule.

## Level 2: a Pokémon that faints is gone

This one moves it to box 24. Boxes count from 0:

```rule
language 1
rule graveyard on battle.faint
    when event.side == 0
    do box event.mon 23
```

To release it instead, use `do release event.mon`. If the box is full, the
Pokémon stays in the party.

## Level 3: no revives

```rule
language 1
rule no_revives on mon.revive
    do refuse
```

## Level 4: a level cap

Make a table named `caps`: the number of badges, and the highest level with that
many. Set its `default` to 100.

```rule
language 1
rule level_cap on mon.exp
    when level[event.mon] >= table.caps[badges]
    do set event.amount 0
```

Rare Candy needs its own rule:

```rule
language 1
rule candy_cap on item.use
    when event.item == 50 && level[event.target] >= table.caps[badges]
    do refuse
    do message "It cannot grow past the cap yet."
```

## Level 5: no duplicates

If the player already has the Pokémon, the game rolls again:

```rule
language 1
rule dupes on encounter.wild
    when owned[event.species] == 1
    do set event.reroll 1
```

`owned` looks at the party and the boxes.

## Level 6: let the player choose

Make an `On or off` option with the key `caps` and add it to the rule:

```rule
language 1
rule level_cap on mon.exp
    when setting.caps == 1 && level[event.mon] >= table.caps[badges]
    do set event.amount 0
```

Do the same for the others. A rule with an option that is off does nothing.
