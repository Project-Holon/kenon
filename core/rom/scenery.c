/*
 * A terrain's `background` (move_handlers.txt, ability_handlers.txt): the
 * battle's client shows the picture in the place of the 3D field until the
 * terrain ends. The picture is one of a/0/9/5, three files as the game's moves
 * load them. The messages, the plates and a move's own picture have the
 * screen's other layers, so each tile is a small square of the 3D picture,
 * farther away than all else.
 * part: effects
 */
#include "kenon.h"

typedef signed char s8;

#define ARCHIVE 0x5F
#define COLORS 128
#define TILES_SIZE 0x8000
#define NO_CELL 0xFFFF
#define COMMAND 0x60 /* eidos's own (BW_GIMMICK_CMD), its sub-op 6 */
#define COMMAND_BACKGROUND 6
#define COMMAND_NONE 0x5E
#define COMMANDS 0x5D

struct Fade { /* BtlvPalFade */
    void **resources;
    u16 **palettes;
    u8 enabled, count, level, target, wait, interval;
    u16 color;
};

struct Field { /* BtlvField */
    u8 a[0x18];
    void *object;
    u8 status[0x3C];
    struct Fade fade;
    u32 hidden : 1, : 31;
    u16 heap;
};
CHECK(field, __builtin_offsetof(struct Field, fade) == 0x58 && __builtin_offsetof(struct Field, heap) == 0x6C);

struct Picture {
    u16 map[4096]; /* 64 rows of 64 */
    u16 colors[COLORS], shown[COLORS];
    u32 tiles, palette; /* keys of the texture memory */
    void *file;         /* the tiles, until they are there */
    u32 since;
    int id;
    s8 x, y;
};

static struct Picture *held, *next;

extern struct { u8 a[0x198]; struct Field *field; } *gBtlvEff;
extern void *GFL_HEAP_Alloc(u16 heap, u32 size, u32 clear, const char *file, u16 line);
extern void GFL_HEAP_Free(void *p);
extern void *ARC_TOOL_LoadMember(u32 archive, u32 member, u16 heap);
extern u32 ARC_TOOL_GetArchiveFileCount(u32 archive);
extern void DC_FlushRange(const void *p, u32 size);
extern u32 (*NNS_GfdDefaultFuncAllocTexVram)(u32 size, int is4x4, u32 opt);
extern int (*NNS_GfdDefaultFuncFreeTexVram)(u32 key);
extern u32 (*NNS_GfdDefaultFuncAllocPlttVram)(u32 size, int is4, u32 opt);
extern int (*NNS_GfdDefaultFuncFreePlttVram)(u32 key);
extern int NNS_GfdRegisterNewVramTransferTask(int kind, u32 to, void *from, u32 size);
extern void NNS_G3dGeFlushBuffer(void);
extern void PALANM_BlendColors(const u16 *from, u16 *to, u16 count, int level, u16 color);
extern void G3D_SYSTEM_DrawObject(void *object, void *status);
extern void BTLV_EFFECT_UpdateTexturePaletteFade(struct Fade *fade);
extern void BTLV_FIELD_Delete(struct Field *field);
extern void BTLV_EFFECT_SetStageFieldTint(u32 scope, u8 from, u8 to, u8 interval, u16 color);
extern int BTLV_EFFECT_IsStageFieldBusy(u32 scope);

#define FRAMES (*(volatile u32 *)0x02FFFC3C)

/* --- Loading -------------------------------------------------------- */

/* A 2D file's section, past its header. */
static const u8 *section(const u8 *file, u32 tag, u32 *size)
{
    const u8 *p = file + *(const u16 *)(file + 12);
    u32 i;

    for (i = *(const u16 *)(file + 14); i; i--) {
        *size = *(const u32 *)(p + 4);
        if (*(const u32 *)p == tag) {
            *size -= 8;
            return p + 8;
        }
        p += *size;
    }
    return 0;
}

static void drop(struct Picture *p)
{
    if (p) {
        if (p->tiles) {
            NNS_GfdDefaultFuncFreeTexVram(p->tiles);
        }
        if (p->palette) {
            NNS_GfdDefaultFuncFreePlttVram(p->palette);
        }
        if (p->file) {
            GFL_HEAP_Free(p->file);
        }
        GFL_HEAP_Free(p);
    }
}

static void show_colors(struct Picture *p, int level, u16 color)
{
    PALANM_BlendColors(p->colors, p->shown, COLORS, level, color);
    DC_FlushRange(p->shown, sizeof p->shown);
    NNS_GfdRegisterNewVramTransferTask(1, (p->palette & 0xFFFF) << 3, p->shown, sizeof p->shown);
}

static int blank(const u32 *tile)
{
    u32 i, all = 0;

    for (i = 0; i < 8; i++) {
        all |= tile[i];
    }
    return all == 0;
}

/* The cells of the map: NO_CELL where nothing is drawn, for a tile with nothing
 * in it and for the message window's palettes. */
static int read_map(struct Picture *p, const u8 *screen, const u8 *tiles, u32 size)
{
    u32 wide = *(const u16 *)screen >> 3, high = *(const u16 *)(screen + 2) >> 3, col, row, narrow = 1;
    const u16 *cells = (const u16 *)(screen + 12);

    if ((wide != 32 && wide != 64) || (high != 32 && high != 64)) {
        return 0;
    }
    for (row = 0; row < 64; row++) {
        for (col = 0; col < 64; col++) {
            u32 c = col & (wide - 1), r = row & (high - 1);
            u16 cell = cells[((r >> 5) * (wide >> 5) + (c >> 5)) * 1024 + (r & 31) * 32 + (c & 31)];
            u32 tile = cell & 0x3FF;

            if (!(cell & 0x8000) || (tile + 1) * 32 > size || blank((const u32 *)(tiles + tile * 32))) {
                cell = NO_CELL;
            } else if (col >= 32 && row < 24) {
                narrow = 0;
            }
            p->map[row * 64 + col] = cell;
        }
    }
    /* A picture one screen wide goes round that screen as it moves. */
    for (row = 0; narrow && p->x && row < 64; row++) {
        for (col = 32; col < 64; col++) {
            p->map[row * 64 + col] = p->map[row * 64 + col - 32];
        }
    }
    return 1;
}

static struct Picture *load(int id, int x, int y)
{
    struct Field *field = gBtlvEff->field;
    u16 heap = field->heap & 0x7FFF, low = heap | 0x8000;
    struct Picture *p;
    u8 *file;
    const u8 *tiles, *part;
    u32 size, n;
    int fits = 0;

    if (id < 0 || id + 2 >= (int)ARC_TOOL_GetArchiveFileCount(ARCHIVE)) {
        return 0;
    }
    p = GFL_HEAP_Alloc(heap, sizeof *p, 1, "scenery", 0);
    p->id = id;
    p->x = x;
    p->y = y;
    p->file = ARC_TOOL_LoadMember(ARCHIVE, id + 1, low);
    tiles = section(p->file, 0x43484152, &size); /* CHAR */
    if (tiles && *(const u32 *)(tiles + 4) == 3) {
        tiles += 24;
        size -= 24;
        if (size > TILES_SIZE) {
            size = TILES_SIZE;
        }
        file = ARC_TOOL_LoadMember(ARCHIVE, id, low);
        part = section(file, 0x5343524E, &n); /* SCRN */
        fits = part && read_map(p, part, tiles, size);
        GFL_HEAP_Free(file);
    }
    if (fits) {
        file = ARC_TOOL_LoadMember(ARCHIVE, id + 2, low);
        part = section(file, 0x504C5454, &n); /* PLTT */
        for (n = (n - 16) / 2, n = part && n < COLORS ? n : COLORS; part && n--;) {
            p->colors[n] = ((const u16 *)(part + 16))[n];
        }
        GFL_HEAP_Free(file);
        p->tiles = NNS_GfdDefaultFuncAllocTexVram(TILES_SIZE, 0, 0);
        p->palette = p->tiles ? NNS_GfdDefaultFuncAllocPlttVram(sizeof p->shown, 0, 0) : 0;
    }
    if (!p->palette) {
        drop(p);
        return 0;
    }
    DC_FlushRange(tiles, size);
    NNS_GfdRegisterNewVramTransferTask(0, (p->tiles & 0xFFFF) << 3, (void *)tiles, size);
    show_colors(p, field->fade.level, field->fade.color);
    p->since = FRAMES;
    return p;
}

/* --- Drawing -------------------------------------------------------- */

#define GX(at) (*(volatile u32 *)(0x04000400 + (at)))
#define FAR 0x400000 /* the game sorts by distance: 1024.0 */

static void draw(const struct Picture *p)
{
    static const int screen[16] = {FAR * 2, 0, 0, 0, 0, -11184811, 0, 0, 0, 0, 0, 0, -FAR + FAR / 512, FAR - FAR / 384, FAR - FAR / 128, FAR};
    u32 frames = FRAMES - p->since, left = (int)frames * p->x / 60 & 511, up = (int)frames * p->y / 60 & 511;
    u32 tiles = (p->tiles & 0xFFFF) | 3u << 26 | 1u << 29, palette = (p->palette & 0xFFFF) >> 1, i, last = 0;
    int x, y;

    NNS_G3dGeFlushBuffer();
    GX(0x40) = 0;
    GX(0x44) = 0;
    for (i = 0; i < 16; i++) {
        GX(0x58) = screen[i];
    }
    GX(0x40) = 2;
    GX(0x44) = 0;
    GX(0x54) = 0;
    GX(0xA4) = 31 << 16 | 3 << 6;
    GX(0x80) = 0x7FFF;
    GX(0x100) = 1;
    for (y = -(int)(up & 7), up >>= 3; y < 192; y += 8, up++) {
        const u16 *row = p->map + (up & 63) * 64;
        u32 col = left >> 3, top = (u32)(y << 4) << 16, bottom = (u32)((y + 8) << 4) << 16;

        for (x = -(int)(left & 7); x < 256; x += 8, col++) {
            u32 cell = row[col & 63], a = (x << 4) & 0xFFFF, b = ((x + 8) << 4) & 0xFFFF, s, t;

            if (cell == NO_CELL) {
                continue;
            }
            if (cell >> 12 != last) {
                last = cell >> 12;
                GX(0xAC) = palette + (last - 8) * 2;
            }
            GX(0xA8) = tiles + (cell & 0x3FF) * 4;
            s = cell & 0x400 ? 128 : 0;
            t = cell & 0x800 ? 128 << 16 : 0;
            GX(0x88) = s | t;
            GX(0x8C) = a | top;
            GX(0x8C) = 0;
            GX(0x88) = s | (t ^ 128 << 16);
            GX(0x94) = a | bottom;
            GX(0x88) = (s ^ 128) | (t ^ 128 << 16);
            GX(0x94) = b | bottom;
            GX(0x88) = (s ^ 128) | t;
            GX(0x94) = b | top;
        }
    }
    GX(0x104) = 0;
    GX(0x40) = 0;
    GX(0x48) = 1;
    GX(0x40) = 2;
    GX(0x48) = 1;
}

/* replaces: ov094 BTLV_FIELD_Draw */
void new_BTLV_FIELD_Draw(struct Field *field)
{
    if (field->hidden) {
        return;
    }
    if (held) {
        draw(held);
    } else {
        G3D_SYSTEM_DrawObject(field->object, field->status);
    }
}

/* A move that darkens or colours the field does so to the picture. */
/* call: ov094 BTLV_FIELD_UpdateAnims BTLV_EFFECT_UpdateTexturePaletteFade 1 */
void new_FadeFieldAndPicture(struct Fade *fade)
{
    if (held && fade->enabled && fade->wait == 0) {
        show_colors(held, fade->level, fade->color);
    }
    BTLV_EFFECT_UpdateTexturePaletteFade(fade);
}

/* call: ov094 BTLV_EFFECT_Exit BTLV_FIELD_Delete 1 */
void new_DeleteFieldAndPicture(struct Field *field)
{
    drop(held);
    drop(next);
    held = next = 0;
    BTLV_FIELD_Delete(field);
}

/* --- The command ---------------------------------------------------- */

struct Client { /* BtlClient */
    void *main;
    u8 a[0x14];
    u8 counter[0x38];
    void *net;
    void *view;
    u8 b[0x48];
    void *server;
    u8 c[0x90];
    struct { u32 end, at; u8 bytes[3000]; } *commands;
    int args[16];
    int code;
    int (*step)(struct Client *client, int *state, int *args);
    int state;
    u8 d[0x25];
    u8 locked;
    u8 e[4];
    u8 request;
    u8 f[3];
    u8 flags;
};
CHECK(client, __builtin_offsetof(struct Client, view) == 0x54 && __builtin_offsetof(struct Client, server) == 0xA0 &&
              __builtin_offsetof(struct Client, commands) == 0x134 && __builtin_offsetof(struct Client, state) == 0x180 &&
              __builtin_offsetof(struct Client, locked) == 0x1A9 && __builtin_offsetof(struct Client, request) == 0x1AE &&
              __builtin_offsetof(struct Client, flags) == 0x1B2);

extern const struct { int code; int (*step)(struct Client *, int *, int *); } gServerCommandHandlers[];
extern int BTL_ADAPTER_GetRecvData(void *net, u8 **packet);
extern int BTL_SERVER_CompareFlowOutput(void *server, u32 id, const u8 *packet, int size);
extern void BTL_MAIN_SetRecordInvalid(void *main);
extern u32 BTL_MAIN_CheckSceneOff(void *main); /* 0: battle animations are off */
extern void MIi_CpuCopy32(const void *from, void *to, u32 size);
extern void BTLV_CORE_EndWaitMessage(void *view);
extern int BTL_CLIENT_IsCounterFadeDone(void *counter);
extern int BTL_SERVER_CMD_ReadNext(void *commands, int *args);

#define BOTH 2 /* the platforms and the field */

static void change(void)
{
    drop(held);
    held = next;
    next = 0;
}

/* Black, the picture, and back; at once with battle animations off. The tiles
 * reach the texture memory in the frame after the one that loads them. */
int StepBackground(struct Client *client, int *state, int *args)
{
    int id = args[2] - 1, quick = BTL_MAIN_CheckSceneOff(client->main) == 0;

    switch (*state) {
    case 0:
        if (!client->view || (held ? held->id : -1) == id) {
            return 1;
        }
        if (!quick) {
            BTLV_EFFECT_SetStageFieldTint(BOTH, 0, 16, 1, 0);
        }
        break;
    case 1:
        if (BTLV_EFFECT_IsStageFieldBusy(BOTH)) {
            return 0;
        }
        next = load(id, (s8)args[3], (s8)(args[3] >> 8));
        break;
    case 2:
    case 3:
        break;
    case 4:
        if (next) {
            GFL_HEAP_Free(next->file);
            next->file = 0;
        }
        change();
        if (quick) {
            return 1;
        }
        BTLV_EFFECT_SetStageFieldTint(BOTH, 16, 0, 1, 0);
        break;
    default:
        return !BTLV_EFFECT_IsStageFieldBusy(BOTH);
    }
    ++*state;
    return 0;
}

/* The game's, with one command more. */
/* replaces: ov093 BTL_CLIENT_StepRunServerCommands */
int new_BTL_CLIENT_StepRunServerCommands(struct Client *client, int *state, void *view)
{
    u8 *packet;
    int size;
    u32 i;

    if (*state == 0) {
        size = BTL_ADAPTER_GetRecvData(client->net, &packet);
        if (client->server && client->request && (client->flags & 8)) {
            if (BTL_SERVER_CompareFlowOutput(client->server, client->request, packet, size)) {
                BTL_MAIN_SetRecordInvalid(client->main);
                client->flags &= ~8;
            }
            client->request = 0;
        }
        MIi_CpuCopy32(packet, client->commands->bytes, (u16)size);
        client->commands->end = (u16)size;
        client->commands->at = 0;
        if (client->locked) {
            client->locked = 0;
            BTLV_CORE_EndWaitMessage(client->view);
        }
        *state = 1;
    }
    while (*state < 4) {
        if (*state == 1) {
            if (client->commands->at == client->commands->end) {
                *state = 4;
                break;
            }
            if (BTL_CLIENT_IsCounterFadeDone(client->counter)) {
                return 1;
            }
            *state = 2;
        }
        if (*state == 2) {
            client->code = BTL_SERVER_CMD_ReadNext(client->commands, client->args);
            if (client->code == COMMAND_NONE) {
                return 1;
            }
            *state = 1;
            if (client->code == COMMAND) {
                if (client->args[0] != COMMAND_BACKGROUND) {
                    continue;
                }
                client->step = StepBackground;
            } else {
                for (i = 0; i < COMMANDS && client->code != gServerCommandHandlers[i].code; i++) {
                }
                if (i == COMMANDS) {
                    continue;
                }
                client->step = gServerCommandHandlers[i].step;
            }
            client->state = 0;
            *state = 3;
        }
        if (!client->step(client, &client->state, client->args)) {
            return 0;
        }
        *state = 1;
    }
    return 1;
}
