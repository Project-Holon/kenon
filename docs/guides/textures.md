# Map tiles and textures

Black and White maps are 3D models. What looks like a tile is a texture on a
model, and there is no tileset like in older games.

| You want | Where |
|---|---|
| Another ground on some tiles | `Map`, select the tiles, `Paint ground...` |
| A piece of another map | `Map`, `Copy ground` and `Paste ground here` |
| Another picture on a ground everywhere | `Map textures` |
| Other walls of a house | `Map textures`, `Exteriors` or `Interiors` |
| Water, flowers and other moving things | `Map textures`, `Animated` |
| A new building | `3D models` |

## Change a texture

1. Open `Map textures`.
2. Press `Pick on the map` and click what you want to change. Or search for the
   place by name.
3. Paint on the texture, or import a PNG.
4. Press `Save`.

The change shows up wherever the texture is used. Several places often share
one set of textures.

## What a picture must be

A texture keeps its size and its number of colors. A 64 x 64 PNG with 200
colors does not fit in a 16-color texture. kenon reduces the colors, but you
get a better result if you do it yourself first.

Make the edges match. Most ground textures repeat next to themselves.

## New ground

You cannot add a new texture to a set yet. Take one that the map does not need
and draw over it, or switch the map to a set that has what you want under
`Ground textures`.

## It looks right, but the player walks through it

The look and the behavior are separate. Set what a tile does under
`Tile kinds`. See [maps, doors and people](maps.md#walls-and-ground).
