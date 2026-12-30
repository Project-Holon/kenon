/*
 * Battles on the real map (eidos, sdk/battle_view.c): the scenery model is the
 * place itself, the platforms are not drawn, and the foe's side stands where
 * the place has room for it. The cameras follow it.
 * part: realmap
 */
#include "kenon.h"
#include "sun.h"
#include "sunk.h"
#include "wade.h"

struct Vec {
    int x, y, z;
};
struct Camera { /* G3dCamera */
    u32 a[5];
    int near, far;
    u32 flags;
    struct Vec eye, up, target;
};
struct Stage;
struct Work { /* McssWork */
    u32 a[56];
    struct Vec at, scale, rotate, shape, shadow; /* shadow: only its shadow's size */
    struct Vec offset, size; /* size: what a script does to it */
    u32 c[3];
    u32 flags;
    u32 d[13];
    u16 shadowBack, shadowTurn; /* its shadow: how far it is laid back, and turned on the ground */
    struct Vec shadowFrom;
};
CHECK(work_shadow, __builtin_offsetof(struct Work, shadow) == 0x110);
CHECK(work_shadow_back, __builtin_offsetof(struct Work, shadowBack) == 0x178);
CHECK(work_at, __builtin_offsetof(struct Work, at) == 0xE0);
CHECK(work_offset, __builtin_offsetof(struct Work, offset) == 0x11C);
CHECK(work_flags, __builtin_offsetof(struct Work, flags) == 0x140);
struct System { /* McssSys */
    u32 a[11];
    u32 flat : 1; /* the sprites' size does not go by their distance */
};
struct Sprite { /* BtlvMcssSprite */
    struct Work *work;
    u32 a[10], species, form, b0[3], doll, b1; /* doll: bit 2 */
    int slot;
    u32 b[4];
};
CHECK(sprite, sizeof(struct Sprite) == 0x5C);
#define SPRITES 14
struct Sprites { /* BtlvMcssWork */
    void *tasks;
    struct System *system;
    struct Sprite all[SPRITES];
    u32 threes : 1, wheel : 1, turning : 1;
};
CHECK(sprites, __builtin_offsetof(struct Sprites, all[SPRITES]) == 0x510);

#define ONE 0x1000
#define FOE 0xA000   /* how far back the game's foe stands: 10.0 */
#define OWN 0x7000   /* and your Pokemon in front: 7.0 */
#define NEAR -0x8000 /* the foe's side is drawn in no more than this */
#define TRAINERS 8   /* their first slot */

extern void BTLV_STAGE_DrawLayers(struct Stage *stage);
extern void BTLV_MCSS_CalcSlotPosition(struct Sprites *work, struct Vec *out, int slot);
extern void BTLV_MCSS_GetSlotPosition(struct Sprites *work, struct Vec *out, int slot);
extern void BTLV_MCSS_GetSlotPositionForRule(const struct Vec *def, struct Vec *out, int slot, int rule);
extern void BTLV_MCSS_StartPositionTween(struct Sprites *work, int slot, int kind, struct Vec *to, int frames, int wait, int repeat);
extern void BTLV_MCSS_Draw(struct Sprites *work);
extern const short FX_SinCosTable_[];
extern void G3D_CAMERA_Reset(struct Camera *camera);
extern void MIi_CpuCopy32(const void *from, void *to, u32 size);

typedef signed char s8;
#define SCENERY 0xB /* a/0/1/1 */

/* A zone's file: rows, views, and for each row the letters: the view for the
 * player's tile and facing, worked out at export. */
struct Row {
    s8 wild, dir;
    short range;
    short x, z;    /* the trainer */
    u32 trainer;
    u16 trainers;  /* so many numbers from it (a rival's, by the starter) */
    u16 first;     /* its first view */
    short box[4];  /* the wild area */
    short left, top;
    u16 wide, high, step, pad;
    u32 letters;   /* from the start of the file */
};
CHECK(row, sizeof(struct Row) == 40);
struct View {
    u16 season[4];                /* the view it is in each season */
    u16 work, value, told, pad;   /* an event work, or 0: with this value, view `told` is there instead */
    u32 model;                    /* the place's file */
    struct RealMap at;
};
CHECK(view, sizeof(struct View) == 148);
struct Zone {
    u16 rows, views;
    struct Row row[1];
};
struct Player {
    u16 zone;
    int x, z; /* tiles */
    int facing;
};
#define WILD 0
#define TRAINER 1
#define LESSON 4
#define LESSON_TRAINER 102504 /* eidos, BMAP_SPOT_CATCH_LESSON */

struct BtlMain;
struct GameData;
struct GameSystem;
struct PlayerWork;
struct Field;
extern struct { u8 a[0x1E4]; struct BtlMain *battle; } *gBtlvEff;
extern u32 BTL_MAIN_GetCompetitor(struct BtlMain *battle);
extern u16 BTL_MAIN_GetTrainerId(struct BtlMain *battle, int slot);
extern struct GameSystem *_GameSystemGlobal;
extern struct GameData *GAMESYSTEM_GetGameData(const struct GameSystem *system);
extern struct PlayerWork *GAME_DATA_GetMyPlayerWork(struct GameData *game);
extern u8 GAME_DATA_GetSeason(const struct GameData *game);
extern struct EventWork *GAME_DATA_GetEventWork(struct GameData *game);
extern u16 *ZONEDATA_GetEventWorkAddress(struct EventWork *work, u32 id);
extern struct FieldStatus *GAME_DATA_GetMoveModelSys(const struct GameData *game);
extern u16 FIELD_STATUS_GetMapEffectMask(struct FieldStatus *status);
extern u16 GAME_DATA_GetPlayerZoneId(const struct PlayerWork *player);
extern const struct Vec *GAME_DATA_GetPlayerPosition(struct PlayerWork *player);
extern u16 GAME_DATA_GetPlayerDirection(const struct PlayerWork *player);
extern void *ARC_TOOL_LoadMember(u32 archive, u32 member, u16 heap);
extern void GFL_HEAP_Free(void *p);
extern struct Field *BTLV_FIELD_Create(int unused, int group, u8 variant, u16 heap);
extern void BTLV_EFFECT_Exit(void);

#define DARK 0xFFFF /* a view's `work`: `told` is the place before Flash is used in it */

static struct View view;
static u32 splashes, falls; /* the files of what Pokemon do to the ground, and of the weather */
extern void WeatherStart(int id, u32 archive, u32 tables, u16 heap);
extern void WeatherForget(void);
static struct Tone tones[2];
extern int wadeOn;
static int group, seasonNow;
static int lows[SUNK_SLOTS]; /* how much lower each Pokemon is drawn */

/* The place this battle stands on; 0: the game's own scenery. */
static const struct RealMap *Here(void)
{
    return view.model ? &view.at : 0;
}

static int Off(int a)
{
    return a < 0 ? -a : a;
}

/* The row of a trainer by number, the nearest; 0: the nearest story one. */
static const struct Row *ByTrainer(const struct Zone *zone, const struct Player *player, u32 trainer)
{
    const struct Row *best = 0;
    int i, least = 0;

    for (i = 0; i < zone->rows; i++) {
        const struct Row *row = &zone->row[i];
        int x = player->x - row->x, z = player->z - row->z, far = x * x + z * z;

        if (row->wild || (trainer ? row->trainer == 0 || trainer - row->trainer >= row->trainers : row->range > 0)) {
            continue;
        }
        if (best == 0 || far < least) {
            best = row;
            least = far;
        }
    }
    return best;
}

/* The trainer who sees the player, or the smallest wild area round them
 * (eidos, bmap_spots_find). */
static const struct Row *ByPlace(const struct Zone *zone, const struct Player *player, int wild)
{
    static const s8 way[4][2] = {{0, -1}, {0, 1}, {-1, 0}, {1, 0}};
    const struct Row *best = 0;
    int i, least = 0;

    for (i = 0; i < zone->rows; i++) {
        const struct Row *row = &zone->row[i];
        int far;

        if (row->wild != wild) {
            continue;
        }
        if (wild) {
            if (player->x < row->box[0] - 1 || player->x > row->box[2] + 1 || player->z < row->box[1] - 1 || player->z > row->box[3] + 1) {
                continue;
            }
            far = (row->box[2] - row->box[0] + 1) * (row->box[3] - row->box[1] + 1);
        } else {
            int x = player->x - row->x, z = player->z - row->z;

            far = Off(x) + Off(z);
            if (far == 0 || (x && z) || far > (row->range > 0 ? row->range : 1)) {
                continue;
            }
            far = 2 * far + (row->dir < 0 || row->dir > 3 || x * way[row->dir][0] + z * way[row->dir][1] <= 0);
        }
        if (best == 0 || far < least) {
            best = row;
            least = far;
        }
    }
    return best;
}

static int Within(int at, int from, int step, int count)
{
    at = at < from ? 0 : (at - from) / step;
    return at < count ? at : count - 1;
}

static void Choose(u16 heap)
{
    struct BtlMain *battle = gBtlvEff->battle;
    struct GameData *game = GAMESYSTEM_GetGameData(_GameSystemGlobal);
    struct PlayerWork *work;
    const struct Vec *at;
    struct Player player;
    const struct Row *row = 0;
    struct Zone *zone;
    u16 *zones;
    u32 kind, file;

    view.model = 0;
    kind = battle ? BTL_MAIN_GetCompetitor(battle) : 2;
    if (OptionValue(OPTION_BACKDROP) == 0 || (kind != WILD && kind != TRAINER && kind != LESSON)) {
        return;
    }
    work = GAME_DATA_GetMyPlayerWork(game);
    at = GAME_DATA_GetPlayerPosition(work);
    player.zone = GAME_DATA_GetPlayerZoneId(work);
    player.x = at->x >> 16;
    player.z = at->z >> 16;
    player.facing = (GAME_DATA_GetPlayerDirection(work) + 0x2000) >> 14 & 3;
    heap = (heap & 0x7FFF) | 0x8000;
    zones = ARC_TOOL_LoadMember(SCENERY, kenon.realMaps[0], heap);
    file = player.zone < zones[0] ? zones[1 + player.zone] : 0;
    splashes = zones[1 + zones[0]];
    falls = zones[2 + zones[0]];
    GFL_HEAP_Free(zones);
    if (file == 0) {
        return;
    }
    zone = ARC_TOOL_LoadMember(SCENERY, file, heap);
    if (kind == TRAINER) {
        u32 trainer = BTL_MAIN_GetTrainerId(battle, 1);

        row = trainer ? ByTrainer(zone, &player, trainer) : 0;
        row = row ? row : ByPlace(zone, &player, 0);
        row = row ? row : ByTrainer(zone, &player, 0);
    } else {
        row = kind == LESSON ? ByTrainer(zone, &player, LESSON_TRAINER) : ByPlace(zone, &player, 1);
    }
    if (row) {
        const u8 *letters = (const u8 *)zone + row->letters;
        int x = Within(player.x, row->left, row->step, row->wide), z = Within(player.z, row->top, row->step, row->high);

        const struct View *views = (const struct View *)&zone->row[zone->rows];
        const struct View *seen = views + row->first + letters[(z * row->wide + x) * 4 + player.facing];

        if (seen->work == DARK ? FIELD_STATUS_GetMapEffectMask(GAME_DATA_GetMoveModelSys(game)) & 1
                : seen->work && *ZONEDATA_GetEventWorkAddress(GAME_DATA_GetEventWork(game), seen->work) == seen->value) {
            seen = views + seen->told;
        }
        MIi_CpuCopy32(views + seen->season[GAME_DATA_GetSeason(game) & 3], &view, sizeof view);
    }
    GFL_HEAP_Free(zone);
}

/* wraps: ov094 BTLV_FIELD_Create */
struct Field *around_BTLV_FIELD_Create(int unused, int which, u8 variant, u16 heap)
{
    group = which;
    return BTLV_FIELD_Create(unused, which, variant, heap);
}

/* The table of the sceneries' models and moving parts. */
/* call: ov094 BTLV_FIELD_Create ARC_TOOL_LoadMember 1 */
void *new_SceneryTable(u32 archive, u32 member, u16 heap)
{
    int (*table)[4][4] = ARC_TOOL_LoadMember(archive, member, heap);
    int i;

    Choose(heap);
    for (i = 0; view.model && i < 16; i++) {
        table[group][i >> 2][i & 3] = i < 4 ? 0 : -1;
    }
    return table;
}

/* --- A place's file (core/src/maprender/battle.rs) -------------------- */

struct Place {
    u16 pictures, colors, lights, skyColors, lists, hazes;
    u32 sky;            /* where the sky's palette goes */
    u32 moves, steps, spots, kept; /* after the hazes: Moves, then bytes for them; the file's end: more pictures */
    u32 textures;
    u32 sides;          /* after the moves' bytes */
    u8 when[4][48];     /* the light by season and half hour */
};
struct Light {
    u8 clear[4], clouds[4]; /* the last of each: the fog's colour, low and high */
};
struct Picture {
    u32 at, size, from[4];
};
struct List {
    u32 at, size;
};
struct Resource;
struct ArcHandle;
extern struct { struct { u8 a[0x18]; u16 heapId; } *work; } _G3dSystem;
extern struct Resource *G3D_SYSTEM_CreateResourceArc(u32 archive, u32 member);
extern void G3D_SYSTEM_InitResourceByFile(struct Resource *resource, void *file);
extern void MI_UncompressLZ8(const void *from, void *to);
extern struct ArcHandle *ARC_TOOL_CreateHandle(u32 archive, u32 heap);
extern void ARC_TOOL_DeleteHandle(struct ArcHandle *archive);
extern void ARC_TOOL_ReadHandleMemberRange(struct ArcHandle *archive, u32 member, u32 offset, u32 size, void *to);
extern void *GFL_HEAP_Alloc(u16 heap, u32 size, int clear, const char *file, u16 line);
extern int GF_STANDARD_GetSecondsOfDay(void);

/* The colors of a display list are numbers in the file: the light's row of
 * the table takes their place. */
static void Paint(u32 *list, u32 size, const u16 *colors, int lights)
{
    static const u8 words[] = {1, 1, 1, 2};   /* COLOR, NORMAL, TEXCOORD, VTX_16 */
    u32 *end = list + (size >> 2);

    while (list < end) {
        u32 commands = *list++;

        for (; commands; commands >>= 8) {
            u32 command = commands & 0xFF;

            if (command == 0x20) {
                *list = colors[*list * lights];
            }
            list += command == 0x40 || command == 0x10 || command == 0x12 || command == 0x29 ? 1 : command == 0x17 ? 12 : command == 0x18 ? 16 : command - 0x20 < 4 ? words[command - 0x20] : 0;
        }
    }
}

/* How this battle's shadows lie; back 0: as the game's do. */
static struct { u16 back, turn; int longer; } laid;
#define LAID_TURN 0x13E9  /* 28 degrees: a picture turned further than that is no shape */
#define ACROSS 0xF0C      /* the resting camera looks a little to the left */

/* Each shadow is the sprite's picture on the ground, turned by the light, and before the feet when the light comes
 * from behind the scene (eidos, engine/platform/plat_sun.c, lay). */
static void LayShadows(const struct RealMap *at, int season, int half)
{
    u16 angle;
    int side, front;

    laid.back = 0;
    if (at->sun < 0 || OptionValue(OPTION_SHADOWS) == 0) {
        return;
    }
    angle = (sun[season][half][0] << 8) - at->sun - ACROSS;
    side = LAID_TURN * FX_SinCosTable_[(angle >> 4) * 2] >> 12;
    front = FX_SinCosTable_[(angle >> 4) * 2 + 1] < 0;
    laid.back = front ? 0x3C00 : 0xC400;
    laid.turn = -side - (front ? -ACROSS : ACROSS);
    laid.longer = sun[season][half][1] * 32;
    laid.longer = laid.longer < ONE ? ONE : laid.longer;
}

struct Shore { /* the end of a place's file: the ground under the two sides */
    u16 light[2];
    struct { u8 tones[3][3], none[3]; u32 same; } at[4][2];
};

static const struct Shore *ShoreOf(const u16 *colors, int count, int lights)
{
    return (const struct Shore *)(((u32)(colors + count * lights) + 3) & ~3u);
}

static void ReadTones(const u16 *colors, int count, int lights, int row, int season)
{
    const struct Shore *shore = ShoreOf(colors, count, lights);
    int side, k;

    for (side = 0; side < 2; side++) {
        u32 light = colors[shore->light[side] * lights + row];
        const u8 (*from)[3] = shore->at[season][side].tones;

        for (k = 0; k < 3; k++) {
            int lit = light >> (5 * k) & 31;

            tones[side].light[k] = lit;
            tones[side].color[k] = (from[0][k] * lit + 127) / 255;
            tones[side].top[k] = (from[1][k] * lit + 127) / 255;
            tones[side].shade[k] = (from[2][k] * lit + 127) / 255;
        }
        tones[side].same = shore->at[season][side].same;
    }
}

const struct Tone *ToneOf(int slot)
{
    return &tones[slot & 1];
}

/* A weather the place can have, after its Shore (0: a clear sky with the zone's own fog): its light, and its fog (scene.c,
 * haze).  A point's fog is the thicker of two measures: along the field camera's line of sight from the player on, and a
 * weather's by the battle camera's depth. */
struct Haze {
    u32 weather;
    int line[3], from; /* 1 << 24; ONE */
    int start, by;     /* ONE; 1 << 24 */
    int curve;         /* ONE; 0: even */
    int ground;
    u8 when[4][48];
};
CHECK(haze, sizeof(struct Haze) == 228);
extern u8 GAME_DATA_GetWeatherId(const struct GameData *game);
extern void G3X_SetFog(int on, int mode, int shift, int offset);
extern void G3X_SetFogTable(const void *table);
#define FOG_COLOR (*(volatile u32 *)0x04000358)

#define FOG_SHIFT 5 /* the table's steps reach from 30 before the camera to the end */
static struct {
    u32 weather;
    int line[3], from, start, by, curve, ground;
} fogNow;
static int fogOn;

/* The weather the field had (WEATHER_GetZoneWeatherId); 0: a clear sky. */
static const struct Haze *WeatherOf(const struct Place *place, const struct Haze *haze)
{
    int i, weather = GAME_DATA_GetWeatherId(GAMESYSTEM_GetGameData(_GameSystemGlobal));

    for (i = 0; i < place->hazes; i++) {
        if (haze[i].weather == weather) {
            return &haze[i];
        }
    }
    return 0;
}

/* What moves there (eidos, plat_g3d.c, bd_next): a picture slides over its surface, 30 steps a second, or others take its
 * place. */
struct Move {
    u32 list;                      /* the texture matrix in the file; 0: pictures */
    u16 steps, by;                 /* s16 pairs, a texel is 64 */
    u16 frames, rate;
    u32 vram;                      /* from the model's first picture on */
    u16 size, order;
    u32 spot;
};
static struct {
    struct Move *move;             /* a copy: the game cuts the file off at its pictures */
    u8 *steps, *pictures, *file;
    u32 count, textures;
    u8 now[32];
} moving;
extern void DC_FlushRange(const void *p, u32 size);
extern int NNS_GfdRegisterNewVramTransferTask(int kind, u32 to, void *from, u32 size);

static void LoadMoves(const struct Place *place, const struct Move *from, u8 *file, u16 heap)
{
    u32 size = place->moves * sizeof *from + place->steps;

    if (place->moves == 0) {
        return;
    }
    moving.move = GFL_HEAP_Alloc(heap, size + place->kept, 0, "realmap", 2);
    MIi_CpuCopy32(from, moving.move, size);
    moving.steps = (u8 *)(moving.move + place->moves);
    moving.pictures = (u8 *)moving.move + size;
    if (place->kept) {
        MIi_CpuCopy32(file + place->spots, moving.pictures, place->kept);
        DC_FlushRange(moving.pictures, place->kept);
    }
    moving.file = file;
    moving.count = place->moves;
    moving.textures = place->textures;
    for (size = 0; size < sizeof moving.now; size++) {
        moving.now[size] = 0xFF;
    }
}

static void Move(void)
{
    static u32 clock, last;
    u32 now = *(volatile u32 *)0x02FFFC3C, i;

    clock += now - last;           /* (60 a second) */
    last = now;
    for (i = 0; i < moving.count; i++) {
        const struct Move *m = &moving.move[i];

        if (m->list) {
            const short *by = (const short *)moving.steps + (m->by + clock / 2 % m->steps) * 2;
            int *shift = (int *)(moving.file + m->list) + 9;

            shift[0] = by[0] * 0x400;
            shift[1] = by[1] * 0x400;
            DC_FlushRange(shift, 8);
        } else {
            int picture = moving.steps[m->order + clock * m->rate / 60 % m->frames];
            u32 key = *(u32 *)(moving.file + moving.textures + 8);

            if (key && i < sizeof moving.now && moving.now[i] != picture
                && NNS_GfdRegisterNewVramTransferTask(0, ((key & 0xFFFF) << 3) + m->vram, moving.pictures + m->spot + picture * m->size, m->size)) {
                moving.now[i] = picture;
            }
        }
    }
}

static void ForgetMoves(void)
{
    if (moving.count) {
        GFL_HEAP_Free(moving.move);
    }
    moving.count = 0;
}

/* The camera's clearance (eidos, sdk/battle_view.c, camera_clearance, and its backdrop's shader): of an upright face
 * nearer to the camera than half the way to the nearest sprite, and between it and the battle or seen nearly edge-on,
 * nothing is drawn; nor of a level one seen edge-on well over the ground.  Here a wall goes by pieces. */
struct Side {
    u32 list;                      /* its polygon settings in the file */
    short at[3];                   /* its middle, 64 to a unit */
    signed char way[3];
    u8 level;
    u8 out, set;                   /* the frames it stays out; the bits its settings had */
};
CHECK(side, sizeof(struct Side) == 16);
#define SIDE_STAYS 120
#define SIDE_CUT (3 * 64)          /* a camera further than that in a frame is a new shot's */
static struct {
    struct Side *side;
    u8 *file;
    u32 count, sprites, still, clock;
    int near[14][3];               /* the sprites */
    int eye[3];
} walls;

static void LoadSides(u32 count, const void *from, u8 *file, u16 heap)
{
    if (count == 0) {
        return;
    }
    walls.side = GFL_HEAP_Alloc(heap, count * sizeof *walls.side, 0, "realmap", 3);
    MIi_CpuCopy32(from, walls.side, count * sizeof *walls.side);
    walls.file = file;
    walls.count = count;
    walls.sprites = 0;
}

static void ForgetSides(void)
{
    if (walls.count) {
        GFL_HEAP_Free(walls.side);
    }
    walls.count = 0;
}

static u32 Square(const int *a, const int *b)
{
    int x = a[0] - b[0], y = a[1] - b[1], z = a[2] - b[2];

    if (x > 0x4000 || x < -0x4000 || y > 0x4000 || y < -0x4000 || z > 0x4000 || z < -0x4000) {
        return 0xFFFFFFFF;
    }
    return x * x + y * y + z * z;
}

/* Before the place is drawn: `seen` is the camera. */
static void ClearSides(const struct Vec *seen)
{
    u32 now = *(volatile u32 *)0x02FFFC3C, passed = now - walls.clock, i, k, r = 0xFFFFFFFF;
    int eye[3], mid[3] = {0, 0, 0}, cut, still;

    if (walls.count == 0) {
        return;
    }
    walls.clock = now;
    eye[0] = seen->x >> 6;
    eye[1] = seen->y >> 6;
    eye[2] = seen->z >> 6;
    k = Square(eye, walls.eye);
    cut = k > SIDE_CUT * SIDE_CUT;
    walls.still = k ? 0 : walls.still + passed;
    still = walls.still >= 2;
    for (k = 0; k < 3; k++) {
        walls.eye[k] = eye[k];
    }
    for (i = 0; i < walls.sprites; i++) {
        u32 far = Square(eye, walls.near[i]);

        r = far < r ? far : r;
        for (k = 0; k < 3; k++) {
            mid[k] += walls.near[i][k];
        }
    }
    r = walls.sprites ? r >> 2 : 0;    /* (half the way, squared) */
    for (k = 0; k < 3 && walls.sprites; k++) {
        mid[k] /= (int)walls.sprites;
    }
    for (i = 0; i < walls.count; i++) {
        struct Side *s = &walls.side[i];
        int at[3], out = 0;
        u32 far;

        for (k = 0; k < 3; k++) {
            at[k] = s->at[k];
        }
        far = Square(eye, at);
        if (far < r) {
            int e = 0, m = 0, on;

            for (k = 0; k < 3; k++) {
                e += s->way[k] * (eye[k] - at[k]);
                m += s->way[k] * (mid[k] - at[k]);
            }
            /* seen edge-on: under 0.35 of its direction (127 long) */
            on = (long long)e * e < (long long)far * 1976;
            out = s->level ? on && at[1] > mid[1] + 96 : on || (e < 0) != (m < 0);
        }
        if (out) {
            s->out = SIDE_STAYS;
        } else {
            s->out = cut || still || s->out <= passed ? 0 : s->out - passed;
        }
        {
            u32 *word = (u32 *)(walls.file + s->list);
            u32 will = s->out ? *word & ~0xC0u : *word | s->set;

            if (*word & 0xC0) {
                s->set = *word & 0xC0;
            }
            if (will != *word) {
                *word = will;
                DC_FlushRange(word, 4);
            }
        }
    }
}

/* The battle's sprites have their palettes at fixed addresses (MCSS_Init), and the allocator does not know: the game's
 * own sceneries never reach them, a place does. So the allocator gives them away first. */
#define SPRITE_COLORS 0x1000
#define SPRITE_COLORS_SIZE 0x300 /* fourteen sprites; their shadow, 512 bytes from 0x1100 */
extern u32 (*NNS_GfdDefaultFuncAllocPlttVram)(u32 size, int is4, u32 opt);
extern int (*NNS_GfdDefaultFuncFreePlttVram)(u32 key);
static u32 kept;

static u32 AddressOf(u32 key)
{
    return (key & 0xFFFF) << 3;
}

static void KeepSpriteColors(void)
{
    u32 first, rest = 0;

    if (kept || !(first = NNS_GfdDefaultFuncAllocPlttVram(16, 0, 0))) {
        return;
    }
    if (AddressOf(first) + 16 < SPRITE_COLORS) {
        rest = NNS_GfdDefaultFuncAllocPlttVram(SPRITE_COLORS - 16 - AddressOf(first), 0, 0);
    }
    kept = NNS_GfdDefaultFuncAllocPlttVram(SPRITE_COLORS_SIZE, 0, 0);
    if (kept && AddressOf(kept) != SPRITE_COLORS) {
        NNS_GfdDefaultFuncFreePlttVram(kept);
        kept = 0;
    }
    if (rest) {
        NNS_GfdDefaultFuncFreePlttVram(rest);
    }
    NNS_GfdDefaultFuncFreePlttVram(first);
}

/* call: ov094 BTLV_FIELD_Create G3D_SYSTEM_CreateResourceArc 1 */
struct Resource *new_PlaceModel(u32 archive, u32 member)
{
    u16 heap = _G3dSystem.work->heapId;
    int season = GAME_DATA_GetSeason(GAMESYSTEM_GetGameData(_GameSystemGlobal)) & 3;
    struct Resource *resource;
    struct ArcHandle *files;
    const struct Place *place;
    const struct Light *light;
    const struct Picture *picture;
    const u8 (*sky)[4];
    const struct List *list;
    const struct Haze *haze;
    u8 *file, *packed;
    u16 *palette;
    int i, k, row;

    if (view.model == 0) {
        return G3D_SYSTEM_CreateResourceArc(archive, member);
    }
    KeepSpriteColors();
    seasonNow = season;
    packed = ARC_TOOL_LoadMember(SCENERY, view.model, (heap & 0x7FFF) | 0x8000);
    file = GFL_HEAP_Alloc(heap, *(u32 *)packed >> 8, 0, "realmap", 0);
    MI_UncompressLZ8(packed, file);
    GFL_HEAP_Free(packed);

    place = (const struct Place *)(file + *(u32 *)(file + 8));
    light = (const struct Light *)(place + 1);
    picture = (const struct Picture *)(light + place->lights);
    sky = (const u8 (*)[4])(picture + place->pictures);
    list = (const struct List *)(sky + place->skyColors);
    k = GF_STANDARD_GetSecondsOfDay() / 1800 % 48;
    haze = WeatherOf(place, (const struct Haze *)(ShoreOf((const u16 *)(list + place->lists), place->colors, place->lights) + 1));
    row = (haze ? haze->when : place->when)[season][k];
    if (haze) {
        MIi_CpuCopy32(haze, &fogNow, sizeof fogNow);
        fogOn = 1;
        G3X_SetFog(1, 0, FOG_SHIFT, 0x7FFF - 32 * (0x400 >> FOG_SHIFT));
    }
    LayShadows(&view.at, season, k);
    files = ARC_TOOL_CreateHandle(SCENERY, (heap & 0x7FFF) | 0x8000);
    for (i = 0; i < place->pictures; i++) {
        ARC_TOOL_ReadHandleMemberRange(files, kenon.realMaps[0] + 1, picture[i].from[season], picture[i].size, file + picture[i].at);
    }
    ARC_TOOL_DeleteHandle(files);
    light += row;
    FOG_COLOR = 31 << 16 | light->clear[3] | light->clouds[3] << 8;
    palette = (u16 *)(file + place->sky);
    for (i = 0; i < place->skyColors; i++) {
        u32 color = 0;

        for (k = 0; k < 3; k++) {
            int under = light->clear[k], over = sky[i][k] * light->clouds[k] >> 8;

            color |= (under + (over - under) * sky[i][3] / 255) >> 3 << (5 * k);
        }
        palette[i] = color;
    }
    for (i = 0; i < place->lists; i++) {
        Paint((u32 *)(file + list[i].at), list[i].size, (const u16 *)(list + place->lists) + row, place->lights);
    }
    ReadTones((const u16 *)(list + place->lists), place->colors, place->lights, row, season);
    {
        const struct Haze *all = (const struct Haze *)(ShoreOf((const u16 *)(list + place->lists), place->colors, place->lights) + 1);

        const struct Move *moves = (const struct Move *)(all + place->hazes);

        LoadMoves(place, moves, file, heap);
        LoadSides(place->sides, (const u8 *)(moves + place->moves) + place->steps, file, heap);
    }
    if (splashes && view.at.ground[season] != 0 && WadeStart(heap)) {
        SplashLoad(SCENERY, splashes, heap);
    }
    WeatherStart(GAME_DATA_GetWeatherId(GAMESYSTEM_GetGameData(_GameSystemGlobal)), SCENERY, falls, heap);
    resource = GFL_HEAP_Alloc(heap, 8, 0, "realmap", 1);
    G3D_SYSTEM_InitResourceByFile(resource, file);
    return resource;
}

/* wraps: all BTLV_EFFECT_Exit */
void around_BTLV_EFFECT_Exit(void)
{
    SunkForget();
    WadeForget();
    SplashForget();
    WeatherForget();
    ForgetMoves();
    ForgetSides();
    if (kept) {
        NNS_GfdDefaultFuncFreePlttVram(kept);
        kept = 0;
    }
    BTLV_EFFECT_Exit();
    if (view.model) {
        G3X_SetFog(0, 0, 0, 0);
        fogOn = 0;
    }
    view.model = 0;
}

static struct Vec eyeNow, targetNow;   /* the camera on the map */

/* wraps: ov094 BTLV_STAGE_DrawLayers */
void around_BTLV_STAGE_DrawLayers(struct Stage *stage)
{
    if (!Here()) {
        BTLV_STAGE_DrawLayers(stage);
        return;
    }
    ClearSides(&eyeNow);
}

static int Mul(int a, int b)
{
    return (int)((long long)a * b >> 12);
}

static int Part(int a, int b)
{
    return (int)((long long)a * ONE / b);
}

/* Whose trainer stands at a slot: the foe's, yours, your partner's. */
static int Whose(const struct RealMap *at, int slot)
{
    return slot & 1 ? 0 : slot == 12 && at->partner ? 2 : 1;
}

static void MoveTrainer(const struct RealMap *at, struct Vec *p, int slot, int way)
{
    const int *by = at->trainers[Whose(at, slot)];

    p->x += way * by[0];
    p->y += way * by[1];
    p->z -= way * by[2];
}

/* The foe's slots are the odd ones, its trainers' too. */
static void MoveSlot(const struct RealMap *at, struct Vec *p, int slot, int way)
{
    if (slot & 1) {
        p->y += way * at->rise;
        p->z -= way * at->back;
    }
    if (slot >= TRAINERS) {
        MoveTrainer(at, p, slot, way);
    }
}

/* wraps: ov094 BTLV_MCSS_CalcSlotPosition */
void around_BTLV_MCSS_CalcSlotPosition(struct Sprites *work, struct Vec *out, int slot)
{
    const struct RealMap *at = Here();

    BTLV_MCSS_CalcSlotPosition(work, out, slot);
    if (at) {
        MoveSlot(at, out, slot, 1);
    }
}

/* wraps: ov094 BTLV_MCSS_GetSlotPositionForRule */
void around_BTLV_MCSS_GetSlotPositionForRule(const struct Vec *def, struct Vec *out, int slot, int rule)
{
    const struct RealMap *at = Here();

    BTLV_MCSS_GetSlotPositionForRule(def, out, slot, rule);
    if (at && slot < TRAINERS) {
        MoveSlot(at, out, slot, 1);
    }
}

/* Moves and the camera aim at the middle of what is over the ground. */
/* wraps: ov094 BTLV_MCSS_GetSlotPosition */
void around_BTLV_MCSS_GetSlotPosition(struct Sprites *work, struct Vec *out, int slot)
{
    BTLV_MCSS_GetSlotPosition(work, out, slot);
    if (Here() && slot >= 0 && slot < SUNK_SLOTS) {
        out->y -= lows[slot] / 2;
    }
}

/* The foe's side of the battle is drawn out or in with the foe; a foe very
 * near draws in all that is in front of your Pokemon (eidos,
 * bmap_battle_warp). */
static void Warp(const struct RealMap *at, struct Vec *p)
{
    int back = at->back < NEAR ? NEAR : at->back;

    if (p->z < 0) {
        int share = Part(-p->z, FOE);

        p->y += Mul(at->rise, share < ONE ? share : ONE);
        p->z -= Mul(back, share);
    }
    if (at->back < NEAR && p->z < OWN) {
        p->z = OWN - Mul(OWN - p->z, Part(OWN + FOE + at->back, OWN + FOE + NEAR));
    }
}

static void Unwarp(const struct RealMap *at, struct Vec *p)
{
    int back = at->back < NEAR ? NEAR : at->back, share;

    if (at->back < NEAR && p->z < OWN && OWN + FOE + at->back > 0) {
        p->z = OWN - Mul(OWN - p->z, Part(OWN + FOE + NEAR, OWN + FOE + at->back));
    }
    if (p->z >= 0) {
        return;
    }
    p->z = Mul(p->z, Part(FOE, FOE + back));
    share = Part(-p->z, FOE);
    p->y -= Mul(at->rise, share < ONE ? share : ONE);
}

/* A point an effect script names. */
/* call: ov094 BTLV_EFFVM_CmdSetPokePosition BTLV_MCSS_StartPositionTween 1 */
void new_ScriptPoint(struct Sprites *work, int slot, int kind, struct Vec *to, int frames, int wait, int repeat)
{
    const struct RealMap *at = Here();

    if (at && kind == 0) {
        Warp(at, to);
        if (slot >= TRAINERS) {
            MoveTrainer(at, to, slot, 1);
        }
    }
    BTLV_MCSS_StartPositionTween(work, slot, kind, to, frames, wait, repeat);
}

static u32 Root(unsigned long long v)
{
    unsigned long long root = 0, bit = 1ull << 40;

    for (; bit; bit >>= 2) {
        if (v >= root + bit) {
            v -= root + bit;
            root = (root >> 1) + bit;
        } else {
            root >>= 1;
        }
    }
    return (u32)root;
}

static int Length(int a, int b)
{
    return (int)Root((unsigned long long)((long long)a * a) + (unsigned long long)((long long)b * b));
}

/* Turned by an angle: x towards y. */
static void Turn(int *x, int *y, int angle)
{
    const short *at = &FX_SinCosTable_[(angle & 0xFFF0) >> 3];
    int a = *x;

    *x = Mul(a, at[1]) - Mul(*y, at[0]);
    *y = Mul(*y, at[1]) + Mul(a, at[0]);
}

static const struct Vec rest_eye = {0x6B33, 0x6B33, 0x114CD}, far_eye = {0x10B33, 0x7B33, 0x214CD}, far_target = {0x6000, 0x499A, 0x10000};

/* A place's own settings on a camera, by the part of them it gets (eidos,
 * camera_shift). */
static void Shift(struct Vec *eye, struct Vec *target, const struct CameraShift *by, int part, struct Vec to, int keepLook)
{
    int pull = Mul(by->pull, part), side = Mul(by->side, part), lift = Mul(by->lift, part), flat, long_, x, z;
    struct Vec look;

    eye->x += Mul(pull, to.x);
    eye->y += Mul(pull, to.y);
    eye->z += Mul(pull, to.z);
    if (keepLook) {
        target->x += Mul(pull, to.x);
        target->y += Mul(pull, to.y);
        target->z += Mul(pull, to.z);
    }
    if (by->turn) {
        Turn(&eye->z, &eye->x, Mul(by->turn, part));
        Turn(&target->z, &target->x, Mul(by->turn, part));
    }
    eye->y += lift;
    look.x = target->x - eye->x;
    look.y = target->y + lift - eye->y;
    look.z = target->z - eye->z;
    flat = Length(look.x, look.z);
    if (flat) {
        x = (int)((long long)-look.z * side / flat);
        z = (int)((long long)look.x * side / flat);
        eye->x += x;
        eye->z += z;
        long_ = flat;
        Turn(&long_, &look.y, Mul(by->tilt, part));
        look.x = (int)((long long)look.x * long_ / flat);
        look.z = (int)((long long)look.z * long_ / flat);
        Turn(&look.z, &look.x, -Mul(by->aim, part));
    }
    target->x = eye->x + look.x;
    target->y = eye->y + look.y;
    target->z = eye->z + look.z;
}

/* How far the camera is on its way out to the opening's place. */
static int Far(const struct Vec *eye)
{
    int x = far_eye.x - rest_eye.x, y = far_eye.y - rest_eye.y, z = far_eye.z - rest_eye.z;
    long long way = (long long)(eye->x - rest_eye.x) * x + (long long)(eye->y - rest_eye.y) * y + (long long)(eye->z - rest_eye.z) * z;
    int all = Mul(x, x) + Mul(y, y) + Mul(z, z), part = (int)(way / all);

    return part < 0 ? 0 : part > ONE ? ONE : part;
}

/* The game's camera and the one drawn with, for the sprites. */
static struct Vec gameEye, gameTarget;

extern struct { int m[4][3]; } g_renderStateDrawParams;

static int Along(const int *line, int x, int y, int z)
{
    return (int)(((long long)line[0] * x + (long long)line[1] * y + (long long)line[2] * z) >> 24);
}

/* The DS fogs by the depth before the camera: each step of its table gets the fog of the ground there. */
static void Fog(void)
{
    const int (*v)[3] = (const int (*)[3])g_renderStateDrawParams.m;
    int up = v[1][1] > ONE / 8 ? v[1][1] : ONE / 8, i;
    int eye = Along(fogNow.line, eyeNow.x, eyeNow.y, eyeNow.z) - fogNow.from;
    int on = -Along(fogNow.line, v[0][2], v[1][2], v[2][2]), high = Along(fogNow.line, v[0][1], v[1][1], v[2][1]);
    u8 table[32];

    for (i = 0; i < 32; i++) {
        /* (near 1, far 512: the buffer has 32830 - 32830 / depth) */
        int far = Part(32830, 32830 - 0x7FFF + (31 - i) * (0x400 >> FOG_SHIFT)), t, by;

        far = far > 512 * ONE ? 512 * ONE : far;
        t = eye + Mul(on, far) + Mul(high, Part(fogNow.ground - eyeNow.y + Mul(v[1][2], far), up));
        by = (int)((long long)(far - fogNow.start) * fogNow.by >> 24);
        t = t < by ? by : t;
        t = t < 0 ? 0 : t;
        if (fogNow.curve) {
            t = Mul(fogNow.curve, Part(t, ONE + t));
        }
        table[i] = t >= ONE ? 127 : t * 127 >> 12;
    }
    G3X_SetFogTable(table);
}

#define HORIZON 0x1000000 /* the map goes on further than the 512 the game draws */

/* A camera that turns to one Pokemon goes down as far as that one is sunk, so
 * that its head stays where it was on the screen (eidos, sunk_camera). */
static struct Vec homes[SUNK_SLOTS];

extern int DepthAt(int far);
extern struct { int m[4][4]; } SCREENTEX_ProjectionMatrix;

static int Lower(const struct RealMap *at, const struct Vec *target)
{
    int i, most = 0;

    for (i = 0; i < SUNK_SLOTS; i++) {
        int far = Length(homes[i].x, homes[i].z), part;

        if (lows[i] <= 0 || far < ONE / 2) {
            continue;
        }
        part = ONE - Part(Length(target->x - homes[i].x, target->z - homes[i].z), far);
        part = (part - 614) * 5 / 3; /* nothing at 0.15, the whole way at 0.75 */
        part = part < 0 ? 0 : part > ONE ? ONE : part;
        part = Mul(lows[i], part);
        most = part > most ? part : most;
    }
    return most;
}

/* The camera keeps where the game has it, only the view differs. */
/* wraps: ov094 G3D_CAMERA_Reset */
void around_G3D_CAMERA_Reset(struct Camera *camera)
{
    const struct RealMap *at = Here();
    struct Vec to;
    int part, far;

    if (!at) {
        G3D_CAMERA_Reset(camera);
        return;
    }
    gameEye = camera->eye;
    gameTarget = camera->target;
    Warp(at, &camera->eye);
    Warp(at, &camera->target);
    part = Far(&camera->eye);
    to.x = camera->target.x - camera->eye.x;
    to.y = camera->target.y - camera->eye.y;
    to.z = camera->target.z - camera->eye.z;
    Shift(&camera->eye, &camera->target, &at->rest, ONE - part, to, 0);
    to.x = far_target.x - far_eye.x;
    to.y = far_target.y - far_eye.y;
    to.z = far_target.z - far_eye.z;
    Shift(&camera->eye, &camera->target, &at->far, part, to, 1);
    part = Lower(at, &camera->target);
    camera->eye.y -= part;
    camera->target.y -= part;
    far = camera->far;
    camera->far = HORIZON;
    G3D_CAMERA_Reset(camera);
    camera->far = far;
    eyeNow = camera->eye;
    targetNow = camera->target;
    camera->eye = gameEye;
    camera->target = gameTarget;
}

/* How far before a camera a point is. */
static int Depth(const struct Vec *eye, const struct Vec *target, const struct Vec *p)
{
    int x = target->x - eye->x, y = target->y - eye->y, z = target->z - eye->z;
    int all = Length(Length(x, y), z);
    long long way = (long long)(p->x - eye->x) * x + (long long)(p->y - eye->y) * y + (long long)(p->z - eye->z) * z;

    return all ? (int)(way / all) : 0;
}

/*
 * The game draws a sprite in one size wherever the camera is, and its scripts
 * shrink it when the camera goes back. On the map a Pokemon has one size, as
 * a thing there has: the game's at the resting camera, drawn by its distance
 * (eidos, sdk/battle_view.c draw_sized). What a script does to the size
 * while the camera stands still is its own (a faint, a ball).
 */
#define STILL 6 /* a change of size ends a step after its camera */

static int rests[SPRITES], restFar, still, farStill;
static u32 clock;
static struct Vec lastEye;

static void Frame(void)
{
    still = gameEye.x != lastEye.x || gameEye.y != lastEye.y || gameEye.z != lastEye.z ? 0 : still + 1;
    lastEye = gameEye;
    if (restFar <= 0) {
        restFar = ONE / 2;
    }
    farStill = Far(&gameEye) > 0xFD7 && still >= STILL ? farStill + 1 : 0;
}

/* The size a script leaves the sprite at. */
static int Rest(int i, int size)
{
    if (size <= 0) {
        rests[i] = 0;
    } else if (still < STILL) {
        rests[i] = size;
    } else if (rests[i] <= 0) {
        rests[i] = ONE + Mul(Far(&gameEye), restFar - ONE);
    }
    if (farStill > 30 && size > 0xCD && size == rests[i]) {
        restFar = size;
    }
    return rests[i];
}

/* Your own trainer comes in from a point of its own: moved as its slot is. */
static int ComesIn(struct Sprites *work, const struct RealMap *at, const struct Vec *p, int slot)
{
    struct Vec there;
    int x, y, z;

    if (slot < TRAINERS || slot & 1) {
        return 0;
    }
    BTLV_MCSS_CalcSlotPosition(work, &there, slot);
    MoveSlot(at, &there, slot, 1);
    x = p->x - there.x;
    y = p->y - there.y;
    z = p->z - there.z;
    if (Mul(x, x) + Mul(y, y) + Mul(z, z) <= ONE / 4) {
        return 0;
    }
    /* the script's point as it is, or moved already (new_ScriptPoint) */
    there.x = -0xF000;
    there.y = -0xB000;
    there.z = 0;
    x = Length(Length(p->x - there.x, p->y - there.y), p->z - there.z);
    MoveTrainer(at, &there, slot, 1);
    return Length(Length(p->x - there.x, p->y - there.y), p->z - there.z) >= x;
}

/* Where the game itself has a sprite. */
static void GamePlace(struct Sprites *work, const struct RealMap *at, const struct Vec *p, struct Vec *q, int slot)
{
    struct Vec there;
    int i, x, y, z;

    if (slot >= TRAINERS) {
        MoveSlot(at, q, slot, -1);
        return;
    }
    if (!(slot & 1)) {
        return;
    }
    for (i = 1; i < TRAINERS; i += 2) {
        if (i == 1 ? slot != 1 : slot == 1) {
            continue;
        }
        BTLV_MCSS_CalcSlotPosition(work, &there, i);
        MoveSlot(at, &there, i, 1);
        x = p->x - there.x;
        y = p->y - there.y;
        z = p->z - there.z;
        if (Mul(x, x) + Mul(y, y) + Mul(z, z) <= ONE / 4) {
            MoveSlot(at, q, i, -1);
            return;
        }
    }
    Unwarp(at, q);
}

#define SLOPE 0x3B2 /* half of the 26 degrees the camera sees */

int WadeDepth(const struct Spot *at)
{
    return Depth(&eyeNow, &targetNow, (const struct Vec *)at);
}

/* How much of a circle on the ground its height on the screen is. */
int WadePitch(void)
{
    int y = eyeNow.y - targetNow.y, all = Length(Length(eyeNow.x - targetNow.x, y), eyeNow.z - targetNow.z);

    y = all ? Part(y, all) : 0;
    return y < ONE / 20 ? ONE / 20 : y;
}

/* A part of the picture a texel nearer to the camera is seen over a lower point of the ground: how much lower. */
int WadeSlope(const struct Spot *at)
{
    int depth = WadeDepth(at), pitch = WadePitch(), n;

    n = Part(eyeNow.y - at->y, depth > ONE ? depth : ONE);
    n = Part(n, (int)Root((unsigned long long)(ONE * ONE - Mul(pitch, pitch) * ONE)));
    return n < 0 ? 0 : n > ONE ? ONE : n;
}

/* How much lower a Pokemon is drawn, by the size its picture has here. */
static struct Vec lastAt[SUNK_SLOTS];

static int Low(struct Sprites *work, int i, int depth)
{
    struct Sprite *sprite = &work->all[i];
    struct Work *w = sprite->work;
    struct Body *body = &bodies[sprite->slot];
    int slot = sprite->slot, n, x, y, z, lift, size;
    long long unit;

    body->work = 0;
    body->slot = slot;
    body->ground = view.at.ground[seasonNow] >> (4 * slot) & 15;
    if (!wadeOn || !body->ground || w->flags >> 11 & 1 || !(w->flags >> 13 & 1) || w->size.y == 0) {
        return 0;
    }
    body->work = (const u8 *)w;
    n = body->texels = SunkTexels(body, sprite->species, sprite->form, sprite->doll >> 2 & 1, clock);
    size = Mul(w->scale.y, w->size.y);
    size = size < 0 ? -size : size;
    unit = (long long)size * 64; /* 20.18 */
    if (depth) {
        unit = (unit * Mul(depth, SLOPE) >> 12) / 96;
    }
    body->unit = (int)(unit / 16);
    if (body->unit < 16) {
        body->work = 0;
        return 0;
    }
    body->grown = depth ? Part(w->size.y, rests[i] > 0 ? rests[i] : ONE) : ONE;
    body->full = body->grown > ONE / 20 ? Part(body->unit, body->grown) : body->unit;
    body->alpha = w->flags & 0xFF;
    x = targetNow.x - eyeNow.x;
    y = targetNow.y - eyeNow.y;
    z = targetNow.z - eyeNow.z;
    lift = Part(Length(x, z), Length(Length(x, z), y));
    BTLV_MCSS_CalcSlotPosition(work, &homes[slot], slot);
    MoveSlot(&view.at, &homes[slot], slot, 1);
    body->at.x = w->at.x + w->offset.x;
    body->at.y = homes[slot].y;
    body->at.z = w->at.z + w->offset.z;
    y = w->at.y + w->offset.y;
    body->up = (int)(((long long)(y - homes[slot].y) << 18) / body->unit);
    body->line = body->texels - (body->up > 0 ? body->up : 0);
    x = Length(Length(body->at.x - lastAt[slot].x, body->at.z - lastAt[slot].z), body->up < 3 * ONE ? y - lastAt[slot].y : 0);
    lastAt[slot].x = body->at.x;
    lastAt[slot].y = y;
    lastAt[slot].z = body->at.z;
    body->moved = x > 0x8000 ? 100 * ONE : (int)(((long long)x << 18) / body->unit);
    if (n == 0) {
        return 0;
    }
    return Part((int)((long long)body->unit * n >> 18), lift > ONE / 5 ? lift : ONE);
}

/* The picture's cut and its effects, before and after the sprites. */
static void DrawWading(struct Sprites *work, int flat)
{
    static u32 last;
    u32 now = *(volatile u32 *)0x02FFFC3C, frames = now - last;
    int i;

    last = now;
    if (!wadeOn) {
        BTLV_MCSS_Draw(work);
        return;
    }
    frames = frames > 6 ? 6 : frames;
    for (i = 0; i < SUNK_SLOTS; i++) {
        if (bodies[i].work) {
            WadeMeasure(&bodies[i], clock);
        }
    }
    SplashStep(frames, clock);
    clock += frames;
    SplashDraw(1, flat, clock);
    BTLV_MCSS_Draw(work);
    SplashDraw(0, flat, clock);
}

/* Down its own picture, which faces the camera: so the line where it is cut comes to lie on the ground. Its shadow stays. */
static void Sink(struct Work *w, int by)
{
    int x = Mul(by, g_renderStateDrawParams.m[0][1]), z = Mul(by, g_renderStateDrawParams.m[2][1]);

    w->offset.x -= x;
    w->offset.y -= Mul(by, g_renderStateDrawParams.m[1][1]);
    w->offset.z -= z;
    w->shadowFrom.x += x;
    w->shadowFrom.z += z;
}

/* wraps: ov094 BTLV_MCSS_Draw */
void around_BTLV_MCSS_Draw(struct Sprites *work)
{
    const struct RealMap *at = Here();
    struct Vec places[SPRITES], scales[SPRITES], p, q;
    struct { u16 back, turn; struct Vec size; } shadows[SPRITES];
    struct Work *w;
    int i, slot, rest, now, share, comes = 0, low[SPRITES];

    if (!at) {
        BTLV_MCSS_Draw(work);
        return;
    }
    for (i = 0; i < SPRITES; i++) {
        low[i] = 0;
    }
    for (i = 0; i < SUNK_SLOTS; i++) {
        lows[i] = 0;
        bodies[i].work = 0;
    }
    if (!work->system->flat) {
        for (i = 0; i < SPRITES; i++) {
            slot = work->all[i].slot;
            if (work->all[i].work && slot >= 0 && slot < SUNK_SLOTS) {
                low[i] = lows[slot] = Low(work, i, 0);
                /* (put back as they were: the game hides a sprite that is off its place by the least) */
                places[i] = work->all[i].work->offset;
                scales[i] = work->all[i].work->shadowFrom;
                Sink(work->all[i].work, low[i]);
            }
        }
        DrawWading(work, 0);
        for (i = 0; i < SPRITES; i++) {
            slot = work->all[i].slot;
            if (work->all[i].work && slot >= 0 && slot < SUNK_SLOTS) {
                work->all[i].work->offset = places[i];
                work->all[i].work->shadowFrom = scales[i];
            }
        }
        return;
    }
    Frame();
    if (fogOn) {
        Fog();
    }
    Move();
    for (i = 0; i < SPRITES; i++) {
        flats[i].work = 0;
        w = work->all[i].work;
        slot = work->all[i].slot;
        if (!w) {
            rests[i] = 0;
            continue;
        }
        places[i] = w->at;
        scales[i] = w->scale;
        shadows[i].back = w->shadowBack;
        shadows[i].turn = w->shadowTurn;
        shadows[i].size = w->shadow;
        if (laid.back) {
            w->shadowBack = laid.back;
            w->shadowTurn = laid.turn;
            w->shadow.y = Mul(w->shadow.y, laid.longer);
        }
        if (ComesIn(work, at, &w->at, slot)) {
            MoveTrainer(at, &w->at, slot, 1);
            comes |= 1 << i;
        }
        rest = Rest(i, w->size.x);
        if (!(w->flags >> 29 & 1) || slot < 0 || slot >= SPRITES) {
            continue;
        }
        /* a turning wheel goes round the game's own place */
        if (slot < TRAINERS && work->turning) {
            MoveSlot(at, &w->at, slot, 1);
        }
        p.x = w->at.x + w->offset.x;
        p.y = w->at.y + w->offset.y;
        p.z = w->at.z + w->offset.z;
        q = p;
        GamePlace(work, at, &w->at, &q, slot);
        if (slot < TRAINERS) {
            static const struct Vec target = {0, 0x299A, 0};

            now = Part(Depth(&rest_eye, &target, &q), rest > 0xCD ? rest : ONE);
        } else {
            now = Mul(Depth(&gameEye, &gameTarget, &q), at->sizes[Whose(at, slot)]);
        }
        share = Depth(&eyeNow, &targetNow, &p);
        if (now < ONE / 2 || share < ONE / 2) {
            continue;
        }
        rest = share;
        share = Part(now, share);
        share = share < ONE / 4 ? ONE / 4 : share > 6 * ONE ? 6 * ONE : share;
        w->scale.x = Mul(w->scale.x, share);
        w->scale.y = Mul(w->scale.y, share);
        if (slot < SUNK_SLOTS) {
            low[i] = lows[slot] = Low(work, i, rest);
            /* (so many of its texels on the screen, where the camera looks down too) */
            if (g_renderStateDrawParams.m[1][1] > ONE / 2) {
                low[i] = Part(low[i], g_renderStateDrawParams.m[1][1]);
            }
            w->offset.y -= low[i];
        }
        /* 0.3 nearer, so that the ground at its feet stays behind it; nothing hides your own trainers */
        if (rest > 3 * ONE / 2 && (slot < TRAINERS || slot & 1)) {
            const int *back = SCREENTEX_ProjectionMatrix.m[2];

            p.y -= slot < SUNK_SLOTS ? low[i] : 0;
            share = Mul(p.x, g_renderStateDrawParams.m[0][2]) + Mul(p.y, g_renderStateDrawParams.m[1][2]) + Mul(p.z, g_renderStateDrawParams.m[2][2]) + g_renderStateDrawParams.m[3][2];
            flats[i].work = (const u8 *)w;
            flats[i].depth = DepthAt(rest - 0x4CD);
            flats[i].z = -(Mul(share, back[2]) + SCREENTEX_ProjectionMatrix.m[3][2]);
        }
    }
    DrawWading(work, 1);
    walls.sprites = 0;
    for (i = 0; i < SPRITES; i++) {
        w = work->all[i].work;
        if (w && !(comes >> i & 1) && work->all[i].slot >= 0 && work->all[i].slot < SPRITES) {
            int *near = walls.near[walls.sprites++];

            near[0] = w->at.x >> 6;
            near[1] = w->at.y >> 6;
            near[2] = w->at.z >> 6;
        }
        if (w) {
            w->at = places[i];
            w->offset.y += low[i];
            w->scale = scales[i];
            w->shadowBack = shadows[i].back;
            w->shadowTurn = shadows[i].turn;
            w->shadow = shadows[i].size;
        }
        flats[i].work = 0;
    }
}
