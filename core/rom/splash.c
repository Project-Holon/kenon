/*
 * What Pokemon do to the water, the snow and the sand they stand in (eidos,
 * engine/world/sunk/effects.c): rings, foam, spray, the water's line at the
 * feet, the heap of snow or sand round a body, puffs, crumbs, sand that slides
 * in. The pictures are the field's own, on one sheet the exporter makes
 * (core/scene/scene.c, splash); their size is that of the sprite's texels.
 * part: realmap
 */
#include "kenon.h"
#include "wade.h"

#define ONE 0x1000
#define N(thousandths) ((thousandths) * ONE / 1000)
#define WET(ground) ((ground) >= 1 && (ground) <= 4)
#define SNOW(ground) ((ground) == 5 || (ground) == 6)
#define QUICKSAND 8
#define FEET(body) (WET((body)->ground) && (body)->ground != 4 && !(body)->swims)
#define SHEET 0x1000
#define UNDER 32

typedef signed char s8;
struct Matrix43 {
    int m[4][3];
};
struct Matrix44 {
    int m[4][4];
};
extern struct Matrix43 g_renderStateDrawParams;
extern struct Matrix44 SCREENTEX_ProjectionMatrix;
extern const short FX_SinCosTable_[];
extern void *ARC_TOOL_LoadMemberRange(u32 archive, u32 member, u16 heap, u32 offset, u32 size);
extern void GFL_HEAP_Free(void *p);
extern void DC_FlushRange(const void *p, u32 size);
extern u32 (*NNS_GfdDefaultFuncAllocTexVram)(u32 size, int is4x4, u32 opt);
extern int (*NNS_GfdDefaultFuncFreeTexVram)(u32 key);
extern u32 (*NNS_GfdDefaultFuncAllocPlttVram)(u32 size, int is4, u32 opt);
extern int (*NNS_GfdDefaultFuncFreePlttVram)(u32 key);
extern int NNS_GfdRegisterNewVramTransferTask(int kind, u32 to, void *from, u32 size);
extern void NNS_G3dGeFlushBuffer(void);

/* --- The sheet -------------------------------------------------------------- */

struct Sheet {
    u16 colors[2][16];  /* the field's own, and the greys that take the ground's color */
    u8 ends[3][2][2];   /* the foam's first column and the one after its last: with the drops, without */
    u8 none[4];
    u32 texels[SHEET / 4];
};
#define BITS 72
struct Bit {
    u8 on, slot, kind, pic, count, wait, age, life;
    struct Spot at;
    int unit, x, y, right, up, fall, wide, more, strength;
    u32 color;
    s8 behind;
    short place[WADE_PIECES][3]; /* a ring: the places it goes out from: x, height, half width */
};
static struct Room { /* in the battle's memory */
    struct Bit bits[BITS];
    struct { int stir, mostUp, still, landed, seen; } states[WADE_SLOTS];
    u8 levels[WADE_SLOTS][512];
} *room;
#define bits (room->bits)
#define states (room->states)
#define levels (room->levels)
extern void *GFL_HEAP_Alloc(u16 heap, u32 size, u32 clear, const char *name, u16 line);
static struct Sheet *sheet;
static u32 file, sprites;
static struct { u16 species; u8 form, back; u32 sum; } *known;
static u32 texels, palette, from;
extern void ARC_TOOL_ReadMemberRange(void *to, u32 archive, u32 member, u32 offset, u32 size);

enum { RING, FOAM = 4, SPRAY = 7, PUFF = 9, CRUMB = 13, FLAT = 16, LINE = 17 };
static const u8 places[][2] = { /* scene.c has the same */
    {32, 0}, {48, 0}, {64, 0}, {80, 0}, {0, 32}, {32, 32}, {64, 32}, {96, 32}, {0, 0},
    {32, 16}, {48, 16}, {64, 16}, {80, 16}, {96, 0}, {104, 0}, {112, 0}, {120, 0}, {120, 8},
};

void SplashLoad(u32 archive, u32 member, u16 heap)
{
    SplashForget();
    texels = NNS_GfdDefaultFuncAllocTexVram(SHEET, 0, 0);
    palette = texels ? NNS_GfdDefaultFuncAllocPlttVram(sizeof sheet->colors, 0, 0) : 0;
    if (!palette) {
        SplashForget();
        return;
    }
    sheet = ARC_TOOL_LoadMemberRange(archive, member, heap, 0, sizeof *sheet);
    file = member;
    from = archive;
    ARC_TOOL_ReadMemberRange(&sprites, archive, member, sizeof *sheet, 4);
    known = ARC_TOOL_LoadMemberRange(archive, member, heap, sizeof *sheet + 4, sprites * sizeof *known);
    room = GFL_HEAP_Alloc(heap, sizeof *room, 1, "splash", 0);
    DC_FlushRange(sheet, sizeof *sheet);
    NNS_GfdRegisterNewVramTransferTask(0, (texels & 0xFFFF) << 3, sheet->texels, SHEET);
    NNS_GfdRegisterNewVramTransferTask(1, (palette & 0xFFFF) << 3, sheet->colors, sizeof sheet->colors);
}

const u8 *SplashLevels(int slot, const void *head, u32 species, u32 form)
{
    const u8 *p = head;
    u32 i, sum = 0x811C9DC5, size = 12 + 48 * *(const u32 *)head;

    for (i = 0; known && i < sprites; i++) {
        if (known[i].species == species && known[i].form == form && known[i].back == !(slot & 1)) {
            break;
        }
    }
    if (!known || i == sprites || size > 12 + 48 * 256) {
        return 0;
    }
    while (size--) {
        sum = (sum ^ *p++) * 0x01000193;
    }
    if (sum != known[i].sum) {
        return 0; /* a mod's own picture */
    }
    ARC_TOOL_ReadMemberRange(levels[slot], from, file, sizeof *sheet + 4 + sprites * sizeof *known + i * 512, 512);
    return levels[slot];
}

/* --- Pieces of pictures ------------------------------------------------------ */

#define GX(at) (*(volatile u32 *)(0x04000400 + (at)))
#define T(n) ((n) * 256) /* texels to the vertices' unit */
#define MOST 420         /* pieces in a frame: the DS holds 2048 shapes */

static int flatNow, pieces;
static u32 attributeNow, colorNow;
static int paletteNow, slotNow;

static int Mul(int a, int b)
{
    return (int)((long long)a * b >> 12);
}

static int Sine(int angle)
{
    return FX_SinCosTable_[(angle >> 4 & 0xFFF) * 2];
}

#define RADIANS(thousandths) ((thousandths) * 10430 / 1000) /* to 65536 all round */

static int Floor(int n)
{
    return n >> 12;
}

extern int WadeDepth(const struct Spot *at);

/* 16 times the depth buffer's own at a distance before the camera. */
int DepthAt(int far)
{
    const struct Matrix44 *p = &SCREENTEX_ProjectionMatrix;

    return -16 * p->m[2][2] + (int)(((long long)p->m[3][2] << 16) / far);
}

/* The flat matrix for what lies round a place `row` up the screen: before the body, or on the level ground there, where
 * 1 / distance goes evenly with the height on the screen. */
static void Lay(const struct Spot *at, int depth, int row, int behind, const struct Flat *flat)
{
    const struct Matrix43 *v = &g_renderStateDrawParams;
    const struct Matrix44 *p = &SCREENTEX_ProjectionMatrix;
    int over = -at->y, tilt = 0, i, z = flat ? flat->z : 0;

    if (!behind) {
        FlatMatrix(DepthAt(depth > 5 * ONE ? depth - 5 * ONE / 2 : depth / 2), 0, z);
        return;
    }
    for (i = 0; i < 3; i++) {
        over -= Mul(v->m[3][i], v->m[1][i]);
    }
    if (over > ONE / 4) {
        tilt = (int)((((long long)-p->m[3][2] * 16 * v->m[1][1] / p->m[1][1]) << 12) / over);
    }
    depth = DepthAt(depth - depth / 80) - Mul(tilt, row);
    if (flat) {
        FlatMatrix(depth, tilt, z);
        return;
    }
    /* the camera's own matrix, 16 times as large, with that depth */
    GX(0x40) = 0;
    for (i = 0; i < 16; i++) {
        const int *m = p->m[i >> 2];

        GX(0x58) = (i & 3) == 2 ? Mul(depth, m[3]) + Mul(tilt, m[1]) : m[i & 3] * 16;
    }
}

/* What of a body that stands in the place is over the ground: 0.3 nearer, as the flat ones (realmap.c). The depths of the
 * DS are too coarse to tell it from the ground at the line. */
void SplashOver(const struct Spot *at)
{
    int i, depth = WadeDepth(at), nearer;

    if (depth < ONE) {
        return;
    }
    nearer = DepthAt(depth - 0x4CD) - DepthAt(depth);
    GX(0x40) = 0;
    for (i = 0; i < 16; i++) {
        const int *m = SCREENTEX_ProjectionMatrix.m[i >> 2];

        GX(0x58) = m[i & 3] * 16 + ((i & 3) == 2 ? Mul(nearer, m[3]) : 0);
    }
}
#define SLOPE 0x3B2 /* half of the 26 degrees the camera sees */

/* What of a body lies under the water gets the water's own depth, a little nearer. `flat`: the sprite's, or 0 for one
 * that stands in the place. */
void SplashUnder(const struct Spot *at, const struct Flat *flat)
{
    const struct Matrix43 *v = &g_renderStateDrawParams;
    int eye[3], i, depth = WadeDepth(at);

    for (i = 0; i < 3; i++) {
        eye[i] = Mul(at->x, v->m[0][i]) + Mul(at->y, v->m[1][i]) + Mul(at->z, v->m[2][i]) + v->m[3][i];
    }
    if (depth < ONE || eye[2] > -ONE) {
        return;
    }
    Lay(at, depth, (int)(((long long)Mul(eye[1], SCREENTEX_ProjectionMatrix.m[1][1]) << 12) / -eye[2]), 1, flat);
}

/* Texels lie round a place on the ground from here on, before or behind the sprites. */
static int Round(const struct Spot *at, int unit, int nearer)
{
    static const struct Flat none;
    const struct Matrix43 *v = &g_renderStateDrawParams;
    const struct Matrix44 *p = &SCREENTEX_ProjectionMatrix;
    int eye[3], i, depth = WadeDepth(at), scale;

    for (i = 0; i < 3; i++) {
        eye[i] = Mul(at->x, v->m[0][i]) + Mul(at->y, v->m[1][i]) + Mul(at->z, v->m[2][i]) + v->m[3][i];
    }
    if (depth < ONE || eye[2] > -ONE) {
        return 0;
    }
    if (flatNow) {
        Lay(at, depth, (int)(((long long)Mul(eye[1], p->m[1][1]) << 12) / -eye[2]), nearer < 0, &none);
    }
    GX(0x40) = 2;
    GX(0x54) = 0;
    if (flatNow) {
        GX(0x70) = (u32)(((long long)Mul(eye[0], p->m[0][0]) * (128 << 12)) / -eye[2]);
        GX(0x70) = (u32)(((long long)Mul(eye[1], p->m[1][1]) * (96 << 12)) / -eye[2]);
        GX(0x70) = 0;
        scale = (int)(((long long)unit * 24 << 12) / Mul(depth, SLOPE));
    } else {
        GX(0x70) = eye[0];
        GX(0x70) = eye[1];
        GX(0x70) = eye[2] + nearer / 16;
        scale = unit / 4;
    }
    GX(0x6C) = scale;
    GX(0x6C) = scale;
    GX(0x6C) = ONE;
    return 1;
}

static void Paint(int grey, u32 color, int alpha)
{
    u32 attribute = (u32)(alpha < 1 ? 1 : alpha > 31 ? 31 : alpha) << 16 | 0xC0 | (u32)(12 + slotNow) << 24;

    if (attribute != attributeNow) {
        GX(0xA4) = attributeNow = attribute;
    }
    if (grey != paletteNow) {
        paletteNow = grey;
        GX(0xAC) = ((palette & 0xFFFF) >> 1) + grey * 2;
    }
    if (color != colorNow) {
        GX(0x80) = colorNow = color;
    }
}

/* A part of a picture (sixteenths of a texel) with its top left at (x, y), w wide and h high, in 256ths. */
static void Piece(int pic, int s0, int t0, int s1, int t1, int x, int y, int w, int h)
{
    int s = places[pic][0] * 16, t = places[pic][1] * 16;

    if (w <= 0 || h <= 0 || pieces >= MOST || x < -0x7FFF || x + w > 0x7FFF || y > 0x7FFF || y - h < -0x7FFF) {
        return;
    }
    pieces++;
    GX(0x100) = 1;
    GX(0x88) = ((s + s0) & 0xFFFF) | (u32)(t + t0) << 16;
    GX(0x8C) = (x & 0xFFFF) | (u32)y << 16;
    GX(0x8C) = 0;
    GX(0x88) = ((s + s0) & 0xFFFF) | (u32)(t + t1) << 16;
    GX(0x94) = (x & 0xFFFF) | (u32)(y - h) << 16;
    GX(0x88) = ((s + s1) & 0xFFFF) | (u32)(t + t1) << 16;
    GX(0x94) = ((x + w) & 0xFFFF) | (u32)(y - h) << 16;
    GX(0x88) = ((s + s1) & 0xFFFF) | (u32)(t + t0) << 16;
    GX(0x94) = ((x + w) & 0xFFFF) | (u32)y << 16;
    GX(0x104) = 0;
}

/* A color of 0 to 31 a part, times a brightness. */
static u32 Tint(const u8 *c, int bright)
{
    u32 all = 0;
    int k;

    for (k = 0; k < 3; k++) {
        int v = (c[k] * bright + ONE / 2) >> 12;

        all |= (u32)(v > 31 ? 31 : v) << (5 * k);
    }
    return all;
}

static u32 WaterTint(const struct Body *b)
{
    const struct Tone *tone = ToneOf(b->slot);
    u8 c[3];
    int k;

    for (k = 0; k < 3; k++) {
        c[k] = FEET(b) ? (tone->light[k] * 7 + tone->color[k] * 3) / 10 : tone->light[k];
    }
    return Tint(c, ONE);
}

static int Strength(int n)
{
    return (n * 31 + ONE / 2) >> 12;
}

/* --- What stays with a body ---------------------------------------------------- */

static int RowAt(const struct Edge *e, int column)
{
    column += 128;
    return e->row[column < 0 ? 0 : column > 255 ? 255 : column];
}

static u32 Scatter(u32 a, u32 b)
{
    a = (a * 0x9E3779B1u) ^ (b * 0x85EBCA77u);
    a = (a ^ (a >> 15)) * 0x2C1B3C6Du;
    return a ^ (a >> 13);
}

/* The foam before one piece of a body: the picture's ends, and between them its flat middle again and again before your
 * own, bits of all three pictures before a foe; each as low as the line is there. */
static void Foam(const struct Body *b, const struct Edge *e, int beat, int from, int to, int drops)
{
    int top = drops ? 16 : 24, high = 30 - top, wide = to - from + 2, end = wide / 2 < 9 ? wide / 2 : 9, c, k = 0, left = -64, right = -64;
    struct { int pic, way, row, from, n, s; } run = {0, 0, 0, 0, 0, 0};

    from -= 1;
    for (c = from; c <= from + wide; c++) {
        int row = RowAt(e, c), pic = beat % 3, way = 1, s;
        const u8 *ends;

        while (c >= right) {
            left = right;
            right += 4 + (int)(Scatter((u32)++k, 3u * (u32)b->slot) % 6u);
        }
        if (c < from + end) {
            s = sheet->ends[pic][!drops][0] + c - from;
        } else if (c >= from + wide - end) {
            pic = b->slot & 1 ? (beat + 1) % 3 : pic;
            s = sheet->ends[pic][!drops][1] - (from + wide - c);
        } else if (b->slot & 1) {
            u32 r = Scatter((u32)k, 3u * (u32)b->slot + 1u);

            pic = (beat + (int)(r % 3u)) % 3;
            ends = sheet->ends[pic][!drops];
            way = r >> 12 & 1 ? -1 : 1;
            s = ends[0] + (int)((r >> 4) % (u32)(ends[1] - ends[0] - (right - left) + 1)) + (way < 0 ? right - 1 - c : c - left);
        } else {
            s = 12 + (c - from - end) % 8;
        }
        if (run.n && c < from + wide && pic == run.pic && way == run.way && row == run.row && s == run.s + way * run.n) {
            run.n++;
            continue;
        }
        if (run.n) {
            int at = run.way < 0 ? run.s + 1 : run.s;

            Piece(FOAM + run.pic, at * 16, top * 16, (at + run.way * run.n) * 16, 30 * 16, T(run.from), T(high - 2 + run.row), T(run.n), T(high));
        }
        run.pic = pic;
        run.way = way;
        run.row = row;
        run.from = c;
        run.n = 1;
        run.s = s;
    }
}

/* The water's line on one foot in the shallows: a texel high, it comes and goes along the line. */
static void Waterline(const struct Body *b, const struct Edge *e, int foot, u32 clock)
{
    const struct Foot *f = &e->foot[foot];
    int from = (f->middle - f->half - ONE) >> 12, wide = ((2 * f->half + ONE / 2) >> 12) + 2, i, start = -1, row = 0, t = (int)(clock & 0xFFFFF);

    for (i = 0; i <= wide; i++) {
        int c = 2 * (from + i) + 1, r = RowAt(e, from + i);
        int on = i < wide && Sine(c * RADIANS(830) / 2 + t * RADIANS(21) + foot * RADIANS(2100)) + Sine(c * RADIANS(370) / 2 - t * RADIANS(34) + b->slot * 10430) > -N(750);

        if (start >= 0 && (!on || r != row)) {
            Piece(LINE, 32, 32, 96, 96, T(from + start), T(row), T(i - start), T(1));
            start = -1;
        }
        if (on && start < 0) {
            start = i;
            row = r;
        }
    }
}

/* The snow or the sand pushed up round one piece of a body, in the ground's two tones: its top is the line the body
 * ends at and runs out beside it in steps, its foot is in the shade. */
static void Heap(const struct Body *b, const struct Edge *e, int from, int to)
{
    const struct Tone *tone = ToneOf(b->slot);
    u32 light = Tint(tone->top, ONE), shade = Tint(tone->shade, ONE);
    int high = b->ground == QUICKSAND ? 3 : 2, x, pass, clock = b->slot * 37;

    for (pass = 0; pass < 2; pass++) { /* (all of one color at a time) */
        int start = 0, a = 0, z = 0, open = 0;

        Paint(1, pass ? shade : light, 31);
        for (x = (from - 6) & ~1; ; x += 2) {
            int c = x + 1, out = c < from ? from - c : c > to ? c - to : 0, top = 0, foot = 0, dark, row, done = x >= to + 6;

            if (!done) {
                row = RowAt(e, x) > RowAt(e, x + 1) ? RowAt(e, x) : RowAt(e, x + 1);
                top = row - out * 3 / 5;
                foot = Floor((row - high) * ONE - ONE * 3 / 2 + Mul(N(800), Sine(c * RADIANS(800) + clock * 10430)) + out * N(350));
                dark = out > 5 ? 1 : 2;
                dark = top - foot < dark ? top - foot : dark;
                row = (c + 64) >> 2;
                if (top <= foot || (row >= 0 && row < 32 && !(tone->same >> row & 1))) { /* none on the grass beside the snow */
                    top = foot = 0;
                } else if (pass) {
                    top = foot + dark;
                } else {
                    foot += dark;
                }
            }
            if (open && (done || top != a || foot != z)) {
                Piece(FLAT, 32, 32, 96, 96, T(start), T(a), T(x - start), T(a - z));
                open = 0;
            }
            if (done) {
                break;
            }
            if (!open && top > foot) {
                open = 1;
                start = x;
                a = top;
                z = foot;
            }
        }
    }
}

/* --- What goes its own way ------------------------------------------------------- */

enum { OUT, SMOKE, BREAK, JET, SINK };
static u32 seed = 0x2545F491;


static int Dice(void)
{
    seed ^= seed << 13;
    seed ^= seed >> 17;
    seed ^= seed << 5;
    return (int)(seed & 0xFFF);
}

static struct Bit *New(const struct Body *b, int kind, int life)
{
    struct Bit *q;
    u32 *p;
    int i, old = 0;

    for (i = 0; i < BITS && bits[i].on; i++) {
        old = bits[i].age > bits[old].age ? i : old;
    }
    q = &bits[i < BITS ? i : old];
    for (p = (u32 *)q; p < (u32 *)(q + 1); p++) {
        *p = 0;
    }
    q->on = 1;
    q->slot = b->slot;
    q->kind = kind;
    q->life = life;
    q->at = b->at;
    q->unit = b->full;
    return q;
}

/* A ring from every place where the body meets the water; from one that hovers, from the point under it. */
static void Ring(const struct Body *b, int more, int strength, int life, int wait)
{
    const struct Edge *e = &edges[b->slot];
    struct Bit *q = New(b, OUT, life);
    int i;

    q->wait = wait;
    q->more = more * ONE;
    q->strength = strength;
    q->color = WaterTint(b);
    if (b->over > 0) {
        q->count = 1;
        q->place[0][0] = e->middle >> 12;
        q->place[0][2] = 3;
    } else if (FEET(b)) {
        for (i = 0; i < e->feet; i++) {
            q->place[i][0] = e->foot[i].middle >> 12;
            q->place[i][1] = e->foot[i].line >> 12;
            q->place[i][2] = e->foot[i].half >> 12;
        }
        q->count = e->feet;
    } else {
        for (i = 0; i < e->count; i++) {
            q->place[i][0] = (e->from[i] + e->to[i]) / 2;
            q->place[i][2] = (e->to[i] - e->from[i]) / 2;
        }
        q->count = e->count;
    }
}

static void Smoke(const struct Body *b, int x, int right, int up, int strength)
{
    struct Bit *q = New(b, SMOKE, 20 + Dice() * 8 / ONE);

    q->x = x;
    q->y = ONE + 2 * Dice();
    q->right = right;
    q->up = up;
    q->behind = Dice() >= N(650);
    q->strength = strength;
    q->color = Tint(ToneOf(b->slot)->color, SNOW(b->ground) ? N(1250) : N(1120));
}

static void Crumb(const struct Body *b, int x, int right, int up)
{
    struct Bit *q = New(b, BREAK, 60);

    q->x = x;
    q->right = right;
    q->up = up;
    q->fall = N(160);
    q->pic = CRUMB + Dice() * 3 / ONE;
    q->strength = ONE;
    q->color = Tint(ToneOf(b->slot)->color, SNOW(b->ground) ? N(1250) : N(920));
}

static void Burst(const struct Body *b, int n)
{
    const struct Edge *e = &edges[b->slot];
    int i, count;

    if (WET(b->ground)) {
        for (i = 0; i < (n > N(800) ? 2 : 1); i++) {
            struct Bit *q = New(b, JET, 18 + 5 * i);

            q->x = e->middle;
            q->wide = 2 * e->half + 6 * i * ONE;
            q->up = N(550) + Mul(N(700), n);
            q->fall = N(95);
            q->wait = 4 * i;
            q->y = -7 * ONE;
            q->strength = N(950);
            q->color = Tint(ToneOf(b->slot)->light, ONE);
        }
        Ring(b, 8, N(900), 26, 0);
        if (n > ONE / 2) {
            Ring(b, 13, N(700), 30, 9);
        }
        return;
    }
    count = 3 + (8 * n >> 12);
    for (i = 0; i < count; i++) {
        int side = (2 * i + 1) * ONE / count - ONE;

        Smoke(b, e->middle + Mul(side, e->half), Mul(side, N(350) + n / 2) + (Dice() - ONE / 2) / 5, N(100) + Mul(Mul(N(220), Dice()), ONE / 2 + n), N(950));
    }
    count = 6 * n >> 12;
    for (i = 0; i < count; i++) {
        int side = 2 * Dice() - ONE;

        Crumb(b, e->middle + Mul(side, e->half) * 4 / 5, Mul(side, N(900)), N(800) + Mul(Mul(N(1100), Dice()), N(600) + n / 2));
    }
}

/* What goes on while nothing happens, and while it moves. */
static void Idle(const struct Body *b, u32 clock, int stir)
{
    const struct Edge *e = &edges[b->slot];
    u32 t = clock + 37u * (u32)b->slot;

    if (b->over > 0) {
        int near = ONE - b->over * ONE / 48;

        near = near < N(300) ? N(300) : near;
        if (t % 84u == 0 && WET(b->ground)) {
            Ring(b, 5 + (5 * near >> 12), Mul(N(180), near) + N(70), 26, 0);
        }
        return;
    }
    if (WET(b->ground)) {
        if (t % (b->swims ? 96u : 120u) == 0) {
            if (FEET(b)) {
                Ring(b, 5, N(700), 40, 0);
            } else {
                Ring(b, 7, N(750), 26, 0);
            }
        }
        if (stir > ONE / 4 && clock % 7u == 0) {
            Ring(b, 6, N(400) + stir / 2, 26, 0);
        }
        return;
    }
    if (b->ground == QUICKSAND && t % 65u == 0) {
        struct Bit *q = New(b, SINK, 130);

        q->x = e->middle;
        q->wide = 2 * e->half + 22 * ONE;
        q->strength = N(700);
        q->color = Tint(ToneOf(b->slot)->shade, ONE);
    }
    if (stir > ONE / 4 && clock % 3u == 0) {
        int side = Dice() < ONE / 2 ? -1 : 1;

        Smoke(b, e->middle + side * Mul(e->half, Dice()), side * N(400), N(120) + Mul(N(150), Dice()), N(900));
        if (stir > N(600)) {
            Crumb(b, e->middle + side * Mul(e->half, Dice()) * 4 / 5, side * N(700), N(900) + Dice());
        }
    }
}

/* How it has moved since the last frame, and what that does. */
static void Stir(const struct Body *b, u32 frames)
{
    int slot = b->slot, fast = b->moved / (int)frames;
    u32 i;

    if (!states[slot].seen) {
        states[slot].stir = 0;
        states[slot].mostUp = b->up > 0 ? b->up : 0;
        states[slot].landed = b->grown > N(950);
        states[slot].still = 0;
    } else {
        for (i = 0; i < frames; i++) {
            states[slot].stir = states[slot].stir * 9 / 10;
        }
        if (fast > N(600) && fast < 60 * ONE && b->up < 4 * ONE) {
            i = states[slot].stir + fast * 6 / 100 * (int)frames;
            states[slot].stir = (int)i > ONE ? ONE : (int)i;
        }
        states[slot].mostUp = b->up > states[slot].mostUp ? b->up : states[slot].mostUp;
        if (!states[slot].landed && b->grown > N(950) && b->up < ONE * 3 / 2) {
            states[slot].landed = 1; /* out of its Ball, at its full size on the ground */
            states[slot].mostUp = 0;
            Burst(b, N(900));
        } else if (states[slot].mostUp > 4 * ONE && b->up < ONE * 3 / 2) {
            int n = N(350) + states[slot].mostUp / 40;

            Burst(b, n > ONE ? ONE : n);
            states[slot].mostUp = 0;
        } else if (fast > 5 * ONE && fast < 60 * ONE && b->up < 4 * ONE && states[slot].still > 12) {
            Burst(b, N(450)); /* a lunge, a blow: from rest */
            states[slot].still = 0;
        }
        states[slot].still = fast < N(400) ? states[slot].still + (int)frames : 0;
    }
    states[slot].seen = 1;
}

void SplashStep(u32 frames, u32 clock)
{
    u32 k;
    int i;

    if (!sheet || !frames) {
        return;
    }
    for (i = 0; i < WADE_SLOTS; i++) {
        const struct Body *b = &bodies[i];

        if (!b->work) {
            states[i].seen = 0;
            continue;
        }
        Stir(b, frames);
        if (b->alpha > 8 && b->up < 6 * ONE && b->grown > N(900)) {
            for (k = 0; k < frames; k++) {
                Idle(b, clock + k, b->texels > 0 ? states[i].stir : 0);
            }
        }
    }
    for (i = 0; i < BITS; i++) {
        struct Bit *q = &bits[i];

        for (k = 0; q->on && k < frames; k++) {
            if (q->wait) {
                q->wait--;
                continue;
            }
            q->x += q->right;
            q->y += q->up;
            q->up -= q->fall;
            if (q->kind == SMOKE) {
                q->right = q->right * 94 / 100;
                q->up = q->up * 95 / 100;
            }
            if (++q->age >= q->life || (q->kind == BREAK && q->y < -ONE && q->up < 0) || (q->kind == SINK && !bodies[q->slot].work)) {
                q->on = 0;
            }
        }
    }
}

/* --- Rings ------------------------------------------------------------------------ */

#define STEPS 24
extern int WadePitch(void); /* how much of the ground's depth the camera sees */

static int Inside(const struct Bit *q, int self, int grow, int low, int x, int y)
{
    int i;

    for (i = 0; i < q->count; i++) {
        int a = q->place[i][2] * ONE + grow, dx = x - q->place[i][0] * ONE, dy = y - q->place[i][1] * ONE;
        int b = Mul(a, low);

        if (i == self || a < ONE) {
            continue;
        }
        b = b < 2 * ONE ? 2 * ONE : b;
        dx = (int)(((long long)dx << 12) / a);
        dy = (int)(((long long)dy << 12) / b);
        if (dx > -ONE && dx < ONE && dy > -ONE && dy < ONE && Mul(dx, dx) + Mul(dy, dy) < N(970)) {
            return 1;
        }
    }
    return 0;
}

/* One oval round each place, those that meet are one: only the outline is drawn, a texel thick. The far half is behind
 * the sprites, the near half leaves out what is over the water of the body itself. */
static void Rings(const struct Bit *q, int before, int grow)
{
    const struct Edge *e = &edges[q->slot];
    int low = WadePitch(), i, k;

    for (i = 0; i < q->count; i++) {
        int a = q->place[i][2] * ONE + grow, b, last[4] = {0, 0, 0, 0};

        a = a < 3 * ONE ? 3 * ONE : a;
        b = Mul(a, low);
        b = b < 2 * ONE ? 2 * ONE : b;
        for (k = 0; k <= STEPS; k++) {
            int angle = k * 65536 / STEPS, sin = Sine(angle), cos = Sine(angle + 16384), now[4], x, y, far = k <= STEPS / 2 && k > 0;

            now[0] = q->place[i][0] * ONE + Mul(a, cos);
            now[1] = q->place[i][1] * ONE + Mul(b, sin);
            now[2] = q->place[i][0] * ONE + Mul(a - ONE, cos);
            now[3] = q->place[i][1] * ONE + Mul(b - ONE, sin);
            if (k > 0 && far == before && pieces < MOST) {
                x = (now[0] + last[0]) / 2;
                y = (now[1] + last[1]) / 2;
                if (!Inside(q, i, grow, low, x, y)) {
                    int column = (x >> 12) + 128, row = (y >> 12) + UNDER;

                    if (far || !bodies[q->slot].work || column < 0 || column > 255 || row < 0 || row >= WADE_ROWS || !(e->over[row][column >> 5] >> (column & 31) & 1)) {
                        pieces++;
                        GX(0x100) = 1;
                        GX(0x88) = (u32)(places[LINE][0] * 16 + 64) | (u32)(places[LINE][1] * 16 + 64) << 16;
#define POINT(px, py) (GX(0x8C) = (((px) >> 4) & 0xFFFF) | (u32)((py) >> 4) << 16, GX(0x8C) = 0)
                        POINT(last[0], last[1]);
                        POINT(last[2], last[3]);
                        POINT(now[2], now[3]);
                        POINT(now[0], now[1]);
                        GX(0x104) = 0;
                    }
                }
            }
            last[0] = now[0];
            last[1] = now[1];
            last[2] = now[2];
            last[3] = now[3];
        }
    }
}

/* The ring of the sand that goes down: the field's round picture, each column as wide as an oval of that width needs. */
static void Slide(int pic, int middle, int wide)
{
    int half = wide / 2 > 8 ? wide / 2 : 8, c, x = 0;

    for (c = 0; c < 8; c++) {
        int to = c < 3 ? c + 1 : 3 + ((half - 3) * (c - 2) * 2 + 5) / 10;

        if (to > x) {
            Piece(pic, c * 16, 0, (c + 1) * 16, 256, T(middle - half + x), T(8), T(to - x), T(16));
            Piece(pic, (15 - c) * 16, 0, (16 - c) * 16, 256, T(middle + half - to), T(8), T(to - x), T(16));
        }
        x = to;
    }
}

static void Bits(int before)
{
    int i, k;

    for (i = 0; i < BITS; i++) {
        struct Bit *q = &bits[i];
        int a, x, y, half, cut, pic;

        if (!q->on || q->wait || before != (q->kind == SINK || (q->kind == SMOKE && q->behind) ? 1 : 0)) {
            if (!q->on || q->wait || q->kind != OUT) {
                continue;
            }
        }
        if (!Round(&q->at, q->unit, before ? -20 * ONE : 2 * ONE)) {
            continue;
        }
        slotNow = q->slot;
        a = q->age * ONE / q->life;
        x = Floor(q->x + ONE / 2);
        y = Floor(q->y + ONE / 2);
        switch (q->kind) {
        case OUT:
            Paint(0, q->color, Strength(a < N(750) ? q->strength : a < N(880) ? q->strength * 3 / 5 : q->strength * 3 / 10));
            for (k = 0, half = 0; k < q->count; k++) {
                half = q->place[k][2] > half ? q->place[k][2] : half;
            }
            Rings(q, before, ONE + Mul(q->more + half * ONE / 4, Mul(a, N(1600) - Mul(N(600), a))));
            break;
        case SINK:
            Paint(0, q->color, Strength(a < N(200) ? q->strength * a / N(200) : q->strength));
            Slide(RING + 3 - (4 * a >> 12), x, Mul(q->wide, ONE - Mul(N(450), a)) >> 12);
            break;
        case SMOKE:
            Paint(1, q->color, Strength(q->strength));
            Piece(PUFF + (4 * a >> 12), 0, 0, 256, 256, T(x - 8), T(y + 9), T(16), T(16));
            break;
        case BREAK:
            Paint(1, q->color, 31);
            Piece(q->pic, 0, 0, 128, 128, T(x - 4), T(y + 4), T(8), T(8));
            break;
        default: /* the spray: its two ends and its middle, up and down again behind the line */
            Paint(0, q->color, Strength(q->strength));
            half = Floor(q->wide / 2) + 2;
            half = half < 15 ? 15 : half;
            cut = y + 10 < 0 ? 0 : y + 10 > 16 ? 16 : y + 10;
            pic = SPRAY + (q->age / 4) % 2;
            Piece(pic, 0, 112, 256, 112 + cut * 16, T(x - half), T(y + 10), T(16), T(cut));
            Piece(pic, 240, 112, 272, 112 + cut * 16, T(x - half + 16), T(y + 10), T(2 * half - 32), T(cut));
            Piece(pic, 256, 112, 512, 112 + cut * 16, T(x + half - 16), T(y + 10), T(16), T(cut));
        }
    }
}

void SplashDraw(int before, int flat, u32 clock)
{
    int i, k;

    if (!sheet) {
        return;
    }
    NNS_G3dGeFlushBuffer();
    flatNow = flat;
    pieces = before ? 0 : pieces;
    GX(0x40) = 0;
    GX(0x44) = 0;
    if (flat) {
        GX(0x40) = 0; /* (Lay loads one for each place) */
    }
    GX(0x40) = 2;
    GX(0x44) = 0;
    GX(0xA8) = (texels & 0xFFFF) | 4u << 20 | 3u << 23 | 3u << 26 | 1u << 29 | 1u << 30;
    attributeNow = 0;
    colorNow = 0xFFFFFFFF;
    paletteNow = -1;
    Bits(before);
    for (i = 0; !before && i < WADE_SLOTS; i++) {
        const struct Body *b = &bodies[i];
        const struct Edge *e = &edges[i];
        int stir = states[i].stir, beat;

        if (!b->work || b->texels <= 0 || b->up >= b->texels || b->grown <= ONE / 2 || b->alpha <= 8 || !Round(&b->at, b->unit, ONE)) {
            continue;
        }
        slotNow = i;
        if (!WET(b->ground)) {
            for (k = 0; k < e->count; k++) {
                Heap(b, e, e->from[k], e->to[k]);
            }
            continue;
        }
        if (FEET(b)) {
            Paint(0, WaterTint(b), Strength(N(700)));
            for (k = 0; k < e->feet; k++) {
                if (e->foot[k].half > 0) {
                    Waterline(b, e, k, clock);
                }
            }
            continue;
        }
        beat = (int)(clock / (stir > ONE / 4 ? 5u : 14u) + (u32)i) % 3;
        k = stir * 3 / 2 > ONE ? ONE : stir * 3 / 2;
        Paint(0, Tint(ToneOf(i)->light, ONE), Strength(N(800) + k / 5));
        for (k = 0; k < e->count; k++) {
            Foam(b, e, beat, e->from[k], e->to[k], stir > ONE / 5);
        }
    }
    GX(0x80) = 0x7FFF;
    GX(0x40) = 0;
    GX(0x48) = 1;
    GX(0x40) = 2;
    GX(0x48) = 1;
}

void SplashForget(void)
{
    if (texels) {
        NNS_GfdDefaultFuncFreeTexVram(texels);
    }
    if (palette) {
        NNS_GfdDefaultFuncFreePlttVram(palette);
    }
    if (sheet) {
        GFL_HEAP_Free(sheet);
    }
    if (known) {
        GFL_HEAP_Free(known);
    }
    texels = palette = 0;
    sheet = 0;
    known = 0;
    if (room) {
        GFL_HEAP_Free(room);
    }
    room = 0;
}
