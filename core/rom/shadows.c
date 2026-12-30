/*
 * part: options
 * Shadows by the sun and moon in the field, as eidos draws them (sdk/field_sun.c,
 * engine/platform/plat_sun.c): each person's own picture, black, on the
 * ground and turned from the light, in place of the round shadow.
 */
#include "kenon.h"
#include "sun.h"

struct Vec {
    int x, y, z;
};
struct FieldMap { /* fieldmap_types.h */
    u32 a[2];
    struct GameData *game;
    struct AreaData *area;
    u32 b[0x94 / 4];
    struct Camera *camera;
};
CHECK(field_camera, __builtin_offsetof(struct FieldMap, camera) == 0xA4);
struct Image { /* BbImage */
    void *file;
    u16 width, height;
    u8 cellWidth, cellHeight, columns, rows;
    u32 texels, palette, format, sizeS, sizeT, a[2];
};
struct Element { /* BbElem */
    u16 image : 14, facing : 2, a;
    struct Vec at;
    u16 cell;
    short wide, high;
    u16 turn;
    u16 alpha : 5, id : 4, visible : 1, flipS : 1, flipT : 1, light : 4;
    u16 b;
};
struct Board { /* BbBoard */
    u32 a;
    struct Image *images;
    struct Element *elements;
    u16 imageCount, count;
    int scale;
    u32 b[4];
    u8 firstId, shape;
};
struct Quad {
    short top, bottom, left, right;
};
CHECK(image, sizeof(struct Image) == 0x28);
CHECK(element, sizeof(struct Element) == 0x1C);
CHECK(board, __builtin_offsetof(struct Board, shape) == 0x25);
struct Mmdl;
struct Boards;
struct Shadow {
    void *effects;
    struct Vec a;
    struct Boards *boards;
    struct Board *board;
};
struct Round { /* FldeffShadowWork */
    int hidden;
    struct Shadow *shadow;
    struct Mmdl *mmdl;
    u16 check[4];
    u32 entry;
};
struct Code { /* MmdlObjCodeParam */
    u16 code;
    u8 drawn; /* 1: a sprite */
    u8 draws, shadow, prints, reflects, size, a[5];
    signed char shift[3];
};

extern const struct Quad gBillboardQuad[];
extern const short FX_SinCosTable_[];
extern struct FieldMap *FIELD_EFFECT_GetFieldMap(void *effects);
extern void FIELD_EFFECT_Draw(void *effects);
extern void FLDMMDL_GetPos(struct Mmdl *mmdl, struct Vec *out);
extern void FLDMMDL_GetModelOffset(struct Mmdl *mmdl, struct Vec *out);
extern struct Boards *FLDMMDL_BLACT_GetBbActSys(void *boards);
extern void *FLDMMDL_GetBlActCont(struct Mmdl *mmdl);
extern const struct Code *FLDMMDL_GetObjCodeParam(struct Mmdl *mmdl);
extern const u16 *FLDMMDL_GetDrawProcWork(struct Mmdl *mmdl);
extern void FLDMMDL_GetDrawOffset(struct Mmdl *mmdl, struct Vec *out);
extern struct Board *BILLBOARD_ACT_GetBoard(struct Boards *boards);
extern void BILLBOARD_ACT_Draw(struct Boards *boards, struct Camera *camera, void *lights);
extern void BILLBOARD_SetElemVisible(struct Board *board, u32 element, const u32 *visible);
extern void BILLBOARD_SetElemPos(struct Board *board, u32 element, const struct Vec *at);
extern u8 ZONEDATA_GetAreaInnerOuter(const struct AreaData *area);
extern u16 FIELDMAP_GetZoneId(struct FieldMap *map);
extern struct Weather *FIELDMAP_GetWeather(struct FieldMap *map);
extern u16 WEATHER_GetWeatherId(struct Weather *weather);
extern u8 GAME_DATA_GetSeason(const struct GameData *game);
extern u8 TIMEZONE_GetLight(int season, int zone);
extern int GF_STANDARD_GetSecondsOfDay(void);
extern void G3D_CAMERA_GetEye(struct Camera *camera, struct Vec *out);
extern void G3D_CAMERA_GetCamTarget(struct Camera *camera, struct Vec *out);
extern void VEC_Normalize(const struct Vec *from, struct Vec *to);
extern int FX_Div(int a, int b);

#define ONE 0x1000
#define MOST 24
#define REG(at) *(volatile u32 *)(0x04000000 + (at))
#define POINT(x, y, z) (REG(0x48C) = ((x) & 0xFFFF) | (y) << 16, REG(0x48C) = (z) & 0xFFFF)

/* The people of this frame, and where each has its feet. */
static struct {
    struct Element *of;
    struct Board *board;
    struct Vec at;
} people[MOST];
static int count, drawing;
static struct FieldMap *field;

static int Mul(int a, int b)
{
    return (int)((long long)a * b >> 12);
}

/* call: ov021 FIELDMAP_Draw3dNormal FIELD_EFFECT_Draw 1 */
void new_FieldEffects(void *effects)
{
    drawing = 1;
    count = 0;
    FIELD_EFFECT_Draw(effects);
    drawing = 0;
}

/* replaces: ov021 FLDEFF_SHADOW_Draw */
void new_FLDEFF_SHADOW_Draw(void *effect, struct Round *work)
{
    const struct Code *code = FLDMMDL_GetObjCodeParam(work->mmdl);
    struct Board *board = work->shadow->board;
    struct Vec at, shift;
    u32 show = !work->hidden;

    if (show) {
        FLDMMDL_GetPos(work->mmdl, &at);
        FLDMMDL_GetModelOffset(work->mmdl, &shift);
        at.x += shift.x;
        at.y += shift.y + ONE;
        at.z += shift.z;
        if ((u8)(code->draws - 10) <= 1) {
            FLDMMDL_GetDrawOffset(work->mmdl, &shift);
            at.x += shift.x;
            at.y += code->size == 0 ? -ONE / 2 : shift.y;
            at.z += shift.z;
        }
        field = FIELD_EFFECT_GetFieldMap(work->shadow->effects);
        if (drawing && OptionValue(OPTION_SHADOWS) && ZONEDATA_GetAreaInnerOuter(field->area) && code->drawn == 1 && count < MOST) {
            u32 element = *FLDMMDL_GetDrawProcWork(work->mmdl);

            if (element != 0xFFFF) {
                people[count].board = BILLBOARD_ACT_GetBoard(FLDMMDL_BLACT_GetBbActSys(FLDMMDL_GetBlActCont(work->mmdl)));
                people[count].of = &people[count].board->elements[element];
                people[count++].at = at;
                show = 0;
            }
        }
        BILLBOARD_SetElemPos(board, work->entry, &at);
    }
    BILLBOARD_SetElemVisible(board, work->entry, &show);
}

/* Where up on the map points, for the zones that are turned to the compass
 * (eidos, sdk/field_sun.c, k_turned). */
static void North(struct Vec *north)
{
    u32 zone = FIELDMAP_GetZoneId(field);
    struct Vec eye;

    north->x = north->y = 0;
    north->z = -ONE;
    if (zone == 254 || zone == 302) { /* Tubeline Bridge */
        north->x = -ONE;
        north->z = 0;
    } else if (zone == 249) { /* Skyarrow Bridge */
        north->x = ONE;
        north->z = 0;
    } else if (zone == 28 || zone == 30) { /* Castelia City's harbor and plaza: up on the screen */
        G3D_CAMERA_GetEye(field->camera, &eye);
        G3D_CAMERA_GetCamTarget(field->camera, north);
        north->x -= eye.x;
        north->y = 0;
        north->z -= eye.z;
        VEC_Normalize(north, north);
    }
}

/* One picture on the ground: `up` is where its top is, `tall` how long it gets. */
static void Lay(const struct Element *of, const struct Image *image, const struct Quad *quad, const struct Vec *up, int tall)
{
    int left = of->cell % image->columns * image->cellWidth, top = of->cell / image->columns * image->cellHeight;
    int right = left + image->cellWidth, bottom = top + image->cellHeight, i;
    /* a quarter, as the matrix makes it four times as large */
    int wide[2] = {Mul(quad->left, of->wide) >> 2, Mul(quad->right, of->wide) >> 2};
    int high = Mul(Mul(quad->top - quad->bottom, of->high), tall) >> 2;

    if (of->flipS) {
        i = left;
        left = right;
        right = i;
    }
    REG(0x4A8) = image->texels >> 3 | image->sizeS << 20 | image->sizeT << 23 | image->format << 26 | 1 << 29;
    REG(0x4AC) = image->palette >> (image->format == 2 ? 3 : 4);
    REG(0x500) = 1;
    REG(0x480) = 0;
    for (i = 0; i < 4; i++) {
        int x = wide[i >> 1], y = i == 0 || i == 3 ? high : 0;
        int s = i < 2 ? left : right, t = y ? top : bottom;

        REG(0x488) = (s << 4 & 0xFFFF) | t << 20;
        POINT((x * -up->z + y * up->x) >> 12, 0, (x * up->x + y * up->z) >> 12);
    }
    REG(0x504) = 0;
}

/* call: ov021 FIELDMAP_Draw3dNormal BILLBOARD_ACT_Draw 3 */
void new_EffectSprites(struct Boards *boards, struct Camera *camera, void *lights)
{
    int scale = BILLBOARD_ACT_GetBoard(boards)->scale, all = count, half, season, i, dark;
    struct Vec north, up;
    const u8 *light;
    int east, south, weather;

    BILLBOARD_ACT_Draw(boards, camera, lights);
    count = 0;
    if (all == 0) {
        return;
    }
    half = GF_STANDARD_GetSecondsOfDay() / 1800 % 48;
    season = GAME_DATA_GetSeason(field->game) & 3;
    light = sun[season][half];
    east = FX_SinCosTable_[light[0] << 5];
    south = FX_SinCosTable_[(light[0] << 5) + 1];
    North(&north);
    up.x = Mul(east, north.z) + Mul(south, north.x);
    up.z = Mul(south, north.z) - Mul(east, north.x);
    /* as the maps' painted shadows, deeper by the moon, faint in rain and snow */
    dark = half < TIMEZONE_GetLight(season, 0) * 2 || half >= TIMEZONE_GetLight(season, 3) * 2 ? 11 : 8;
    weather = WEATHER_GetWeatherId(FIELDMAP_GetWeather(field));
    if (weather != 0 && weather != 8) {
        dark = dark * 5 >> 3;
    }
    /* the matrix is still the board's: the camera's, and its size */
    REG(0x4A4) = dark << 16 | 0x80C0 | 2 << 24;
    for (i = 0; i < all; i++) {
        const struct Element *of = people[i].of;

        if (of->image == 0x3FFF || !of->visible) {
            continue;
        }
        REG(0x444) = 0;
        REG(0x470) = FX_Div(people[i].at.x, scale);
        REG(0x470) = FX_Div(people[i].at.y, scale);
        REG(0x470) = FX_Div(people[i].at.z, scale);
        REG(0x46C) = 4 * ONE;
        REG(0x46C) = 4 * ONE;
        REG(0x46C) = 4 * ONE;
        Lay(of, &people[i].board->images[of->image], &gBillboardQuad[people[i].board->shape], &up, light[1] << 5);
        REG(0x448) = 1;
    }
}
