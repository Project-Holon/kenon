/*
 * engine/world/map/columns.h -- a DS bake: every light a zone has over a
 * year.  A column is one light (a keyframe of a season's table); a class is
 * the colour of one surface in every column.
 */
#pragma once
#define COLUMNS 192
#define CLASSES 4096
extern int bmap_columns_on, bmap_ncolumn, bmap_column_now;          /* now: the column the scene was built in */
extern unsigned char bmap_when[4][48];                              /* the column by season and half hour */
/* The weathers a zone can have: the column of each, and its fog as the field's camera has it (bmap_fog_set), from the
 * camera on: where it begins, over how much, and how it bends; none when `span` is 0.  `past`: where it begins from the
 * player on, along that camera's line of sight (pitch, yaw).  Id 0 is the zone's own fog, which only a clear sky shows. */
#define HAZES 8
typedef struct { int id; unsigned char when[4][48]; float start, past, span, curve, pitch, yaw; } BmapHaze;
extern BmapHaze bmap_haze[HAZES];
extern int bmap_nhaze;
extern unsigned char bmap_column_clear[COLUMNS][3], bmap_column_cloud[COLUMNS][3], bmap_column_fog[COLUMNS][3];
extern unsigned char bmap_class[CLASSES][COLUMNS][3];
extern int bmap_nclass;
