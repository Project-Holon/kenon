# Field moves without teaching them

The game checks if a Pokémon knows Surf, Cut, and other field moves. A rule on
`move.known` can say yes even when the Pokémon doesn't.

## Level 1: every Water type can Surf

```rule
language 1
rule surf_for_water on move.known
    when event.move == 57
    when species_type1[event.species] == 10 || species_type2[event.species] == 10
    do set event.known 1
```

57 is Surf and 10 is Water. In `Pick`, choose both by name.

## Level 2: every Pokémon, after a badge

Make a table named `hm_badges` with each move's number and how many badges it
needs.

| Move | Number |
|---|---|
| Cut | 15 |
| Fly | 19 |
| Surf | 57 |
| Strength | 70 |
| Waterfall | 127 |
| Dive | 291 |

Set the table's `default` to 99. Without it, every other move counts as 0 badges
and the rule says yes to all of them. That breaks NPCs who ask about a move.

```rule
language 1
rule hm_by_badge on move.known
    when event.slot != 255 && badges >= table.hm_badges[event.move]
    do set event.known 1
```

`event.slot` is 255 when the Pokémon is not in the party.

## Fly, Dig and Teleport

You use these from the party menu. Starting in eidos 0.3.1, a rule can add their
button there. The menu has eight entries, and the moves the Pokémon actually
knows come first.
