# History

`History`, beside the change count, is one line of the mod's states, a point for each save. Saves of
the same page within five minutes are one point. Going back writes the files as
they were and adds that as the newest point, after the state it replaces.

Opening a mod for the first time makes its first point from the files as they
are.

The states are a git repository in kenon's app data (`history/<id>`), written by
`core/src/history.rs`, so git does not have to be installed. `git --git-dir
<folder> log` reads it. `~history.kenon` in the mod names its repository.
Packages leave it out. A moved mod keeps its history, a copied one starts its
own.
