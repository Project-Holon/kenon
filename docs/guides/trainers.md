# A trainer from start to finish

## Make the trainer

1. Open `Trainers` and click one that is close to what you want.
2. Press `New` and type a name. The new one starts with the same class, party
   and lines.
3. Under `Trainers`, pick the class. It sets the sprite, the title and the
   music.
4. Under `Party`, set the Pokémon and their levels, moves and held items.
5. Choose what the AI looks at, such as `Avoid useless moves`. `Expert` and
   `Prefer strong attacks` make a trainer harder.

A mod can have 364 new trainers.

## Put them on a map

1. Open `Map`, go to the map and add a `Person`, or click an existing one.
2. Under `Battles`, pick the trainer.
3. Pick what they look like, which way they face, and how far they see.

They now walk up to the player, battle once and talk afterwards. The game
remembers that they were beaten, so you do not need a flag.

## What they say

Click the trainer on the map and open `What it says`. `Add a line` has the other
moments: before the battle, when they lose, afterwards and at their last
Pokémon.

## The sprite

Click `Change` on the trainer's picture. `Import PNG...` takes a still picture.
`Battle animation...` takes a GIF or separate frames. All trainers of one class
have the same sprite, so a new look for one trainer needs a class that nobody
else uses.

## Two trainers at once

Two trainers who see the player at the same time battle together. For a pair
that always battles together, set `Battle format` to Double.

## A battle from a script

`TrainerBattle` starts a battle at any point in a script:

```script
script 1 {
    LockCharacters()
    temp0 = IsTrainerBeaten(616)
    if temp0 == 1 {
        Say(1)
        WaitKey()
        CloseSpeech()
    } else {
        Say(0)
        WaitKey()
        CloseSpeech()
        TrainerBattle(616)
        result = WonTrainerBattle()
        if result == 1 {
            SetTrainerBeaten(616)
            ReturnFromTrainerBattle()
        } else {
            WhiteOut()
        }
    }
    CleanUp()
    ReleaseCharacters()
    end
}
```

616 is the first new trainer. Here the script has to mark them as beaten itself.

## Test the battle

Use `Options` beside `Test in game` to start a test in the battle with this
trainer.
