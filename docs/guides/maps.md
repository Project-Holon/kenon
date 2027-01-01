# Maps, doors and people

## Open a map

Open `Map` and click a city, route or place. The list at the top has its other
maps: houses, floors, gates. The mouse wheel zooms, and dragging with the middle
button moves the view.

## Move someone to another map

1. Click the person and press Ctrl+C.
2. Open the other map.
3. Point at a tile and press Ctrl+V.
4. Go back and delete the first one if they should not be in both places.

Their own script and text go with them. If the script moves other people too,
check it: on the new map those numbers belong to someone else. A trainer keeps
their battle and lines.

Signs, triggers and hidden items are copied the same way.

## A new house or room

kenon makes new maps by copying an existing interior.

1. Click a door that leads into a house.
2. Press `Make its own copy`. The door now leads to the copy.
3. Change the copy. The original house stays as it was.

To use the interior somewhere else, add a warp there and pick the copy under
`Leads to`. Then click the warp at the copy's exit and pick where it leads back
to.

Players must leave a new map and save before they turn the mod off. Without the
mod the map does not exist.

There are no new outdoor maps yet. Edit an existing one.

## Walls and ground

`Tile kinds` shows what each tile does: grass, water, a ledge, blocked. Pick a
kind under `Paint with` and paint. This does not change what the map looks like.

To change the look, drag over some tiles with `Select`. The panel on the right
has:

- `Paint ground...`: then click a tile with the ground you want.
- `Copy ground` and `Paste ground here`: a whole piece of another map, with its
  height.
- `Ground textures`: a different set of textures for the map.

`Paint the tile kind too` changes the look and the kind together.

## Objects

`Object` adds a building, a tree or a rock from the models in the map's set.
Your own models go in under `3D models`.

## Places that share a map piece

Some places share pieces of ground. kenon says so in the panel when you select
one. Any change shows up in every place that uses it.
