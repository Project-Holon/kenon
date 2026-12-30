/*
 * Battle sprites whose pictures fill more than one sheet of 256x128. The game
 * has texture memory for one, so the page of the picture shown comes from the
 * cartridge when it is another one.
 *
 * The exporter (core/src/romsheets.rs) leaves the first page in the sprite's
 * own file and puts all of them, unpacked, in one file behind the
 * archive's. (The game's MI_UncompressLZ8 takes longer for a page than
 * reading it does.) Which of them a cell is on stands in its rectangle for the eye,
 * which these sprites do not have (struct Eye).
 *
 * A page read before the sprites are drawn goes to the texture memory in the
 * same vertical blank that shows them: the game's main loop swaps the 3D
 * buffers, waits for the blank and runs its tasks. One page a frame has room.
 * Another sprite that needs one keeps its last picture for that frame.
 *
 * The page's room comes from the heap of the scene that shows the sprites
 * (a battle has over 300 KB free) and goes with them. Without any, the sprite
 * stays on its first page.
 */
#include "kenon.h"

struct Eye {
    u32 mark; /* MARK, and 1 in it when the female sheet has a file of its own, the next one */
    u32 at;   /* the page's place in its file */
    u32 none; /* the width, always 0 */
    u32 high;  /* always 0 */
    u32 shown; /* of the first cell: the cell drawn last and 1 more, 0 before the first */
    u32 file;
};
struct Quad {
    int x, y, w, h, s, t;
};
struct Cell {
    struct Quad body;
    struct Eye eye;
};
struct Cells {
    u32 count;
    u16 size[2];
    short offset[2];
    struct Cell cells[1];
};

/* What the animation is on: every kind of its frames begins with an index. */
struct Now {
    const u16 *index;
};
struct Piece {
    struct Now *now;
    u8 rest[0x58];
};
struct Part {
    short x, y;
    u16 cell, node; /* the node's number in the upper half */
};
struct Group {
    u32 count;
    const struct Part *parts;
};
struct Groups {
    u16 count, fill;
    const struct Group *list;
};

struct Sprite {
    u8 files[0x2C];
    struct Cells *cells;
    u8 *stops;
    struct Now *now; /* 0x34 */
    u8 control[0x3C];
    struct Piece *nodes;           /* 0x74 */
    const struct Groups *groups; /* 0x78 */
    u8 between[0x20];
    u32 texture; /* 0x9C */
    u8 more[0xA0];
    u32 flags; /* 0x140 */
    u8 after[0x0C];
    int archive; /* 0x150 */
    int sheet;
};
CHECK(sprite, __builtin_offsetof(struct Sprite, now) == 0x34 && __builtin_offsetof(struct Sprite, nodes) == 0x74 &&
                  __builtin_offsetof(struct Sprite, texture) == 0x9C && __builtin_offsetof(struct Sprite, flags) == 0x140 &&
                  __builtin_offsetof(struct Sprite, archive) == 0x150 && sizeof(struct Piece) == 0x5C &&
                  sizeof(struct Cell) == 0x30);

struct Sprites {
    u32 archive[4];
    int most;
    struct Sprite **list;
    u8 more[0x28];
    u32 heap; /* 0x40 */
};
CHECK(sprites, __builtin_offsetof(struct Sprites, heap) == 0x40);

#define MARK 0x53454750u
#define FEMALE 1u /* the lowest bit of MARK */
#define HIDDEN 0x800u
#define LOADED 0x2000u
#define MOSAIC(flags) ((flags) >> 24 & 15)
#define SET 20 /* files of a Pokemon: the female sheets are 3 and 12 */
#define PAGE 0x4000u
#define ROW 128 /* bytes */
#define BLANK_START 192
#define BLANK_END 240

extern void ARC_TOOL_ReadMemberRange(void *to, u32 archive, u32 member, u32 at, u32 size);
extern void *GFL_HEAP_Alloc(u16 heap, u32 size, u32 clear, const char *name, u16 line);
extern void GFL_HEAP_Free(void *block);
extern u32 GFL_HEAP_GetAllocatableSize(u32 heap);
extern void DC_FlushRange(const void *from, u32 size);
extern void GX_BeginLoadTex(void);
extern void GX_LoadTex(const void *from, u32 to, u32 size);
extern void GX_EndLoadTex(void);
extern void *GFL_USE_AddMainTask(void (*task)(void *self, void *work), void *work, u32 priority);
extern void TCB_DeleteTask(void *task);
extern void MCSS_Draw(struct Sprites *sprites);
extern void MCSS_Exit(struct Sprites *sprites);

#define SCANLINE *(volatile u16 *)0x04000006

/* What the page's room must leave: the rest of the scene asks for memory
 * without a look. */
#define SPARE 0x8000u

static struct {
    void *block;
    struct Sprites *of;
} room;

/* The page in the room is for this texture. */
static u32 to;
static int waits;

static u8 *Room(void)
{
    return (u8 *)(((u32)room.block + 31) & ~31u);
}

static int HasRoom(struct Sprites *sprites)
{
    u32 heap = (sprites->heap & 0x7FFF) | 0x8000;

    if (room.block == 0 && GFL_HEAP_GetAllocatableSize(heap) >= PAGE + SPARE) {
        room.block = GFL_HEAP_Alloc(heap, PAGE + 32, 0, "sheets", 0);
        room.of = sprites;
    }
    return room.block != 0 && room.of == sprites;
}

static void Send(void *self, void *work)
{
    if (waits) {
        if (SCANLINE < BLANK_START || SCANLINE > BLANK_END) {
            return;
        }
        GX_BeginLoadTex();
        GX_LoadTex(Room(), to, PAGE);
        GX_EndLoadTex();
        waits = 0;
    }
    TCB_DeleteTask(self);
}

/* As the game does it for a sheet of one page (MCSS_ApplyMosaic): each block
 * takes the first color in it that is not transparent. */
static void Blocks(u8 *page, const struct Quad *at, int size)
{
    int left = at->s >> 12, top = at->t >> 12, width = at->w >> 12, height = at->h >> 12, x, y, i, k;

    for (y = 0; y < height; y += size) {
        for (x = 0; x < width; x += size) {
            int wide = x + size > width ? width - x : size, high = y + size > height ? height - y : size;
            u32 color = 0;

            for (k = 0; k < high && color == 0; k++) {
                for (i = 0; i < wide && color == 0; i++) {
                    color = page[(top + y + k) * ROW + (left + x + i) / 2] >> ((i & 1) * 4) & 15;
                }
            }
            for (k = 0; k < high; k++) {
                for (i = 0; i < wide; i++) {
                    u8 *two = &page[(top + y + k) * ROW + (left + x + i) / 2];

                    *two = (left + x + i) & 1 ? (*two & 15) | color << 4 : (*two & 0xF0) | color;
                }
            }
        }
    }
}

static void Read(struct Sprite *sprite, const struct Cell *cell)
{
    struct Cells *cells = sprite->cells;
    u32 female = sprite->sheet % SET == 3 || sprite->sheet % SET == 12, i;
    u8 *page = Room();

    ARC_TOOL_ReadMemberRange(page, sprite->archive, cell->eye.file + (cell->eye.mark & female), cell->eye.at, PAGE);
    if (MOSAIC(sprite->flags) != 0) {
        for (i = 0; i < cells->count; i++) {
            if (cells->cells[i].eye.at == cell->eye.at) {
                Blocks(page, &cells->cells[i].body, MOSAIC(sprite->flags) + 1);
            }
        }
    }
    DC_FlushRange(page, PAGE);
    to = sprite->texture;
    waits = 1;
    GFL_USE_AddMainTask(Send, 0, 0);
}

/* The cell a sprite is on, as MCSS_Draw finds it. */
static u32 CellNow(const struct Sprite *sprite)
{
    const struct Part *part = sprite->groups->list[*sprite->now->index].parts;

    return *sprite->nodes[part->node >> 8].now->index;
}

/* wraps: all MCSS_Draw */
void around_MCSS_Draw(struct Sprites *sprites)
{
    static int next; /* the sprites take turns */
    struct {
        struct Quad *at, was;
    } held[8];
    int i, helds = 0, start = next;

    for (i = 0; i < sprites->most; i++) {
        int turn = start + i < sprites->most ? start + i : (start + i) % sprites->most;
        struct Sprite *sprite = sprites->list[turn];
        struct Cell *first, *cell;
        u32 now, shown;

        if (sprite == 0 || (sprite->flags & (HIDDEN | LOADED)) != LOADED) {
            continue;
        }
        first = sprite->cells->cells;
        if (sprite->cells->count == 0 || (first->eye.mark | FEMALE) != (MARK | FEMALE)) {
            continue;
        }
        now = CellNow(sprite);
        if (now >= sprite->cells->count) {
            continue;
        }
        cell = &first[now];
        shown = first->eye.shown;
        if (cell->body.w != 0 && (shown == 0 ? cell->eye.at != first->eye.at || MOSAIC(sprite->flags) != 0
                                             : cell->eye.at != first[shown - 1].eye.at)) {
            if (!waits && HasRoom(sprites)) {
                Read(sprite, cell);
                next = turn + 1;
            } else {
                if (helds < 8) {
                    held[helds].at = &cell->body;
                    held[helds++].was = cell->body;
                    cell->body = first[shown == 0 ? 0 : shown - 1].body;
                }
                continue;
            }
        }
        if (cell->body.w != 0) {
            first->eye.shown = now + 1;
        }
    }
    MCSS_Draw(sprites);
    while (helds-- > 0) {
        *held[helds].at = held[helds].was;
    }
}

/* wraps: all MCSS_Exit */
void around_MCSS_Exit(struct Sprites *sprites)
{
    if (room.of == sprites) {
        waits = 0;
        GFL_HEAP_Free(room.block);
        room.block = 0;
        room.of = 0;
    }
    MCSS_Exit(sprites);
}
