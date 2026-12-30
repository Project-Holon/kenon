/*
 * A Pokemon that stands in water, snow or sand ends at the ground (eidos,
 * engine/world/sunk/sunk.c and its sprite shader): the game draws a sprite in
 * front of the place, so its picture is cut along the line where the body
 * meets the ground. Under water the rest is seen faintly. The line follows
 * the picture itself, whose texels are kept as one bit each.
 * part: realmap
 */
/* place: wadeOn bodies */
#include "kenon.h"
#include "wade.h"

#define ONE 0x1000
#define UNDER 32       /* rows of the band under the line */
#define MASKS 14
#define MASK_SIZE 0x1000 /* a sheet of 256x128, a bit a texel */
#define SPARE 0x18000  /* what the masks leave of the battle's memory */
#define WET(ground) ((ground) >= 1 && (ground) <= 4)
#define FEET(body) (WET((body)->ground) && (body)->ground != 4 && !(body)->swims)
#define HEAP(ground) ((ground) == 8 ? 3 : 2) /* how far the snow and the sand cover the body */
#define FAINT 14       /* of 31: what is left of the body under water */

struct Body bodies[WADE_SLOTS];
struct Edge *edges;

extern const short FX_SinCosTable_[];
extern void *GFL_HEAP_Alloc(u16 heap, u32 size, u32 clear, const char *name, u16 line);
extern void GFL_HEAP_Free(void *block);
extern u32 GFL_HEAP_GetAllocatableSize(u32 heap);
extern void MIi_CpuClear32(u32 value, void *to, u32 size);
extern void NNSi_G2dLoadVramResourceSub(void *resource, u32 to, int kind, void *out);
extern void G3i_OrthoW_(int top, int bottom, int left, int right, int near, int far, int scale, int draw, void *matrix);

/* --- How deep a flat sprite lies --------------------------------------------- */

/* The game draws a sprite flat, before everything of the place. On a real map it gets the depth of its place, so that
 * grass and rocks before it hide it. Its cells keep their order, each one step of the depth buffer from the last: with
 * less two of them can get the same depth, and the DS then draws them by their height on the screen. The moves' effects
 * keep the game's own depth. */
struct Flat flats[14];
static int cellFar; /* the game's own distance from a cell to the next, 20.12 */
static int cellCount; /* of the sprite the game draws */
#define STEP 4 /* one of the depth buffer's, in 16 times 20.12 */
#define GXM(at) (*(volatile u32 *)(0x04000400 + (at)))

void FlatMatrix(int depth, int tilt, int z)
{
    static int m[16];
    int i, step;

    if (m[15] == 0) {
        G3i_OrthoW_(6 * 0x10000, -6 * 0x10000, -8 * 0x10000, 8 * 0x10000, ONE, 0x400 << 12, ONE, 0, m);
    }
    step = -(STEP << 12) / (cellFar ? cellFar : 0x400);
    GXM(0x40) = 0;
    for (i = 0; i < 16; i++) {
        int v = m[i] * 16;

        v = i == 6 ? (int)((long long)tilt * m[5] >> 12) : i == 10 ? step : i == 14 ? depth - (int)((long long)step * z >> 12) : v;
        GXM(0x58) = v;
    }
}

static const struct Flat *FlatOf(const u8 *work)
{
    int i;

    for (i = 0; i < 14; i++) {
        if (flats[i].work == work) {
            return &flats[i];
        }
    }
    return 0;
}

static const struct Flat *flatNow; /* of the sprite the game draws */

/* call: arm9 MCSS_DrawCell G3i_OrthoW_ 1 */
void new_SpriteMatrix(int top, int bottom, int left, int right, int near, int far, int scale, int draw, void *matrix)
{
    if (flatNow) {
        /* (the last of them is at the sprite's depth) */
        FlatMatrix(flatNow->depth - STEP * cellCount, 0, flatNow->z);
        return;
    }
    G3i_OrthoW_(top, bottom, left, right, near, far, scale, draw, matrix);
}

/* --- The picture's texels ------------------------------------------------- */

static struct { const u8 *work; u32 *bits; } masks[MASKS];
static struct Room { /* in the battle's memory */
    struct Edge edges[WADE_SLOTS];
    u32 solid[WADE_ROWS][8];
    int waves[256];
} *room;
#define solid (room->solid)
#define waves (room->waves)
int wadeOn;     /* a real place is up whose ground some Pokemon stand in */
u16 wadeHeap;

static u32 *MaskOf(const u8 *work)
{
    int i;

    for (i = 0; i < MASKS; i++) {
        if (masks[i].work == work) {
            return masks[i].bits;
        }
    }
    return 0;
}

struct Texels { /* McssTexData */
    u8 a[0x10];
    u32 size;
    const u32 *at;
};

/* call: arm9 MCSS_TransTextureTask NNSi_G2dLoadVramResourceSub 1 */
void new_KeepShape(struct Texels *texels, u32 to, int kind, void *out)
{
    const u8 *work = (const u8 *)out - 0x9C;
    u32 *bits, i, k;

    NNSi_G2dLoadVramResourceSub(texels, to, kind, out);
    if (!wadeOn) {
        return;
    }
    bits = MaskOf(work);
    for (i = 0; !bits && i < MASKS; i++) {
        if (!masks[i].work && GFL_HEAP_GetAllocatableSize(wadeHeap) > MASK_SIZE + SPARE) {
            masks[i].bits = masks[i].bits ? masks[i].bits : GFL_HEAP_Alloc(wadeHeap, MASK_SIZE, 1, "wade", 0);
            masks[i].work = work;
            bits = masks[i].bits;
        }
    }
    for (i = 0; bits && i < MASK_SIZE / 4 && (i + 1) * 16 <= texels->size; i++) {
        u32 all = 0;

        for (k = 0; k < 4; k++) {
            u32 eight = texels->at[i * 4 + k];

            eight |= eight >> 1;
            eight |= eight >> 2;
            eight &= 0x11111111;
            eight = (eight | eight >> 3) & 0x03030303;
            eight = (eight | eight >> 6) & 0x000F000F;
            all |= ((eight | eight >> 12) & 0xFF) << (8 * k);
        }
        bits[i] = all;
    }
}

/* The game takes a sprite's record for another one: its shape goes with it. */
/* wraps: ov094 MCSS_Del */
void around_MCSS_Del(void *system, u8 *work)
{
    extern void MCSS_Del(void *system, u8 *work);
    int i;

    for (i = 0; i < MASKS; i++) {
        if (work && masks[i].work == work) {
            masks[i].work = 0;
        }
    }
    MCSS_Del(system, work);
}

void WadeForget(void)
{
    int i;

    for (i = 0; i < MASKS; i++) {
        if (masks[i].bits) {
            GFL_HEAP_Free(masks[i].bits);
        }
        masks[i].bits = 0;
        masks[i].work = 0;
    }
    for (i = 0; i < WADE_SLOTS; i++) {
        bodies[i].work = 0;
    }
    if (room) {
        GFL_HEAP_Free(room);
    }
    room = 0;
    edges = 0;
    wadeOn = 0;
}

int WadeStart(u16 heap)
{
    WadeForget();
    if (GFL_HEAP_GetAllocatableSize(heap) < sizeof *room + SPARE) {
        return 0;
    }
    wadeHeap = heap;
    room = GFL_HEAP_Alloc(heap, sizeof *room, 1, "wade", 0);
    edges = room->edges;
    wadeOn = 1;
    return 1;
}

/* --- The parts of a picture ------------------------------------------------ */

struct Pose { /* McssPose; kind 2 has its place at a[0], a[1] */
    u16 index, turn;
    int wide, high;
    short x, y;
};
struct Control { /* McssAnimCtrl */
    const struct { const struct Pose *content; } *now;
    u32 a[6];
    const struct { u32 a; u16 kind, b; } *all;
};
struct Rect {
    int x, y, w, h, s, t; /* x and y in 256ths of a texel, the others 20.12 */
};
struct Head { /* McssCellHeader */
    u32 count;
    u16 wide, high;
    short x, y;
    struct { struct Rect body, eyes; } cell[1];
};
struct Cells {
    u32 count;
    const struct {
        u16 count, a;
        const struct { short id, x, y; u16 node; } *cell;
    } *frame;
};

static int Mul(int a, int b)
{
    return (int)((long long)a * b >> 12);
}

static void PoseOf(const struct Control *control, struct Pose *out)
{
    const struct Pose *from = control->now->content;

    out->index = from->index;
    out->turn = 0;
    out->wide = out->high = ONE;
    out->x = out->y = 0;
    if (control->all->kind == 1) {
        *out = *from;
    } else if (control->all->kind == 2) {
        out->x = ((const short *)from)[2];
        out->y = ((const short *)from)[3];
    }
}

/* --- Where the body meets the ground ---------------------------------------- */


static int Sine(int angle) /* 65536 all round */
{
    return FX_SinCosTable_[(angle >> 4 & 0xFFF) * 2];
}

static void Put(u32 (*rows)[8], int row, int column, u32 bits, int count)
{
    int word;

    if (row < 0 || row >= WADE_ROWS || !bits || column <= -count || column >= 256) {
        return;
    }
    if (column < 0) {
        bits >>= -column;
        column = 0;
    }
    word = column >> 5;
    rows[row][word] |= bits << (column & 31);
    if ((column & 31) + count > 32 && word < 7) {
        rows[row][word + 1] |= bits >> (32 - (column & 31));
    }
}

static int Has(u32 (*rows)[8], int row, int column)
{
    return row >= 0 && row < WADE_ROWS && column >= 0 && column < 256 ? rows[row][column >> 5] >> (column & 31) & 1 : 0;
}

/* The first row a part `level` far forward is seen in: nearer parts come down lower (sunk_rows). */
static int RowOf(int slope, int level)
{
    return level ? (ONE / 2 - slope * (2 * level - 26)) >> 12 : 0;
}

/* One cell of the picture into the band; `first` is the band's first row, texels over the sprite's place. */
static void Lay(const struct Body *body, const u32 *mask, const struct Rect *r, int left, int top, const struct Pose *pose, int first, int slope, u32 (*seen)[8])
{
    int wide = r->w >> 12, high = r->h >> 12, s = r->s >> 12, t = r->t >> 12, i, k, heap = WET(body->ground) ? 0 : HEAP(body->ground);

    if (pose->turn == 0 && pose->wide == ONE && pose->high == ONE) {
        int column = ((left + r->x + 128) >> 8) + 128, row = ((top + r->y + 128) >> 8) - 1 - first;

        for (k = 0; k < high; k++, row--) {
            if (row < 0) {
                break;
            }
            if (row >= WADE_ROWS || t + k >= 128) {
                continue;
            }
            for (i = s & ~7; i < s + wide && i < 256; i += 8) {
                u32 bits = ((const u8 *)mask)[(t + k) * 32 + (i >> 3)], fresh = bits;
                int at = column + i - s, level = body->levels ? body->levels[((t + k) >> 3) * 32 + (i >> 3)] : 0, b;

                if (i < s) {
                    bits &= 0xFF << (s - i);
                }
                if (i + 8 > s + wide) {
                    bits &= 0xFF >> (i + 8 - s - wide);
                }
                if (!bits) {
                    continue;
                }
                if (body->levels) { /* what lies in front of it counts, not what is behind */
                    for (b = 0, fresh = bits; b < 8; b++) {
                        if (bits >> b & 1 && Has(solid, row, at + b)) {
                            fresh &= ~(1u << b);
                        }
                    }
                    if (row - UNDER >= RowOf(slope, level) + heap) {
                        Put(seen, row, at, fresh, 8);
                    }
                }
                Put(solid, row, at, bits, 8);
            }
        }
        return;
    }
    {   /* turned or stretched: texel by texel over the band */
        int sin = Sine(pose->turn), cos = FX_SinCosTable_[(pose->turn >> 4) * 2 + 1], x, y, reach = ((r->w + r->h) >> 12) + 2, cx, cy;
        int sx = pose->wide ? pose->wide : 1, sy = pose->high ? pose->high : 1;

        x = Mul(r->x + (r->w >> 5), pose->wide);
        y = Mul(r->y - (r->h >> 5), pose->high);
        cx = (left + Mul(cos, x) + Mul(sin, y)) >> 8;
        cy = (top - Mul(sin, x) + Mul(cos, y)) >> 8;
        for (k = cy - reach < first ? first : cy - reach; k <= cy + reach && k < first + WADE_ROWS; k++) {
            for (i = cx - reach; i <= cx + reach; i++) {
                int dx = i * 256 + 128 - left, dy = k * 256 + 128 - top;
                int u = Mul(cos, dx) - Mul(sin, dy), v = Mul(sin, dx) + Mul(cos, dy);

                u = (sx == ONE ? u : (u << 12) / sx) - r->x;
                v = r->y - (sy == ONE ? v : (v << 12) / sy);
                if (u < 0 || v < 0 || u >> 8 >= wide || v >> 8 >= high) {
                    continue;
                }
                u = s + (u >> 8);
                v = t + (v >> 8);
                if (u < 256 && v < 128 && ((const u8 *)mask)[v * 32 + (u >> 3)] >> (u & 7) & 1) {
                    if (body->levels && !Has(solid, k - first, i + 128) && k - first - UNDER >= RowOf(slope, body->levels[(v >> 3) * 32 + (u >> 3)]) + heap) {
                        Put(seen, k - first, i + 128, 1, 1);
                    }
                    Put(solid, k - first, i + 128, 1, 1);
                }
            }
        }
    }
}

/* The surface's row at a column of a line without depth: lower before the body than beside it, in waves. */
static int LineRow(int line, int arc, int middle, int half, int column)
{
    int c = (column - 128) * ONE + ONE / 2 - middle, u;

    half = half < ONE ? ONE : half;
    c = c < 0 ? -c : c;
    u = c >= half ? ONE : (int)(((long long)c << 12) / half);
    return (line + Mul(arc, Mul(u, u) - ONE) + waves[column] + ONE / 2) >> 12;
}

/* The pieces in which the picture crosses that line. */
static int Pieces(int line, int arc, int middle, int half, int from, int to, struct Edge *out)
{
    int c, first = -1, last = 0, n = 0;

    for (c = from; c <= to + 1; c++) {
        int row = c <= to ? LineRow(line, arc, middle, half, c) + UNDER : -1;

        if (c <= to && Has(solid, row, c) && Has(solid, row - 1, c)) {
            first = first < 0 ? c : first;
            last = c;
        } else if (first >= 0 && (c - last > 3 || c == to + 1)) {
            if (n < WADE_PIECES && last - first >= 2) {
                out->from[n] = first - 128;
                out->to[n++] = last - 127;
            }
            first = -1;
        }
    }
    return n;
}

static void Widths(struct Edge *e, int n)
{
    e->count = n;
    if (n > 0) {
        e->middle = (e->from[0] + e->to[n - 1]) * (ONE / 2);
        e->half = (e->to[n - 1] - e->from[0]) * (ONE / 2);
        e->arc = e->half * 3 / 20;
        e->arc = e->arc < ONE ? ONE : e->arc > 5 * ONE ? 5 * ONE : e->arc;
    }
}

/* The feet in shallow water (eidos, sunk.c feet): low points of the outline, each with a line of its own. */
static void Feet(const struct Body *body, struct Edge *e, const struct Head *head)
{
    static short low[256];
    static u8 used[256];
    int reach = head->high * ONE / 6, lowest = 0x7FFF, i, k, r, turn, n = 0, deep = (body->texels + ONE / 2) >> 12;

    reach = reach < 5 * ONE ? 5 : reach > 14 * ONE ? 14 : reach >> 12;
    for (k = 0; k < 256; k++) {
        low[k] = 0x7FFF;
        used[k] = 0;
        for (r = 0; r + 1 < WADE_ROWS; r++) {
            if (Has(solid, r, k) && Has(solid, r + 1, k)) {
                low[k] = r - UNDER;
                break;
            }
        }
        lowest = low[k] < lowest ? low[k] : lowest;
    }
    if (body->up >= ONE || lowest == 0x7FFF) {
        e->feet = 0;
        return;
    }
    for (turn = 0; turn < 32 && n < WADE_PIECES; turn++) {
        int best = -1, a, b, y, rise, rises = 0, slope = 0, side;
        struct Foot *f;
        struct Edge span;

        for (k = 0; k < 256; k++) {
            if (!used[k] && low[k] <= lowest + reach && (best < 0 || low[k] < low[best])) {
                best = k;
            }
        }
        if (best < 0) {
            break;
        }
        rise = low[best] <= lowest + 3 ? 2 : 3;
        y = low[best] + (deep - 2 > 2 ? deep - 2 : 2);
        for (a = best; a > 0 && !used[a - 1] && low[a - 1] <= y; a--) {
        }
        for (b = best; b < 255 && !used[b + 1] && low[b + 1] <= y; b++) {
        }
        for (side = -1; side <= 1; side += 2) {
            for (k = best; k > 0 && k < 255 && low[k] < low[best] + rise && low[k] >= low[best]; k += side) {
            }
            rises += low[k] >= low[best] + rise;
            slope |= k != best && low[k] < low[best] && low[k - side] - low[k] < 3;
        }
        for (i = 0; rises == 1 && !slope && i < e->feet; i++) {
            /* one that was seen whole before, now half hidden */
            rises += best - 128 >= e->foot[i].from && best - 128 < e->foot[i].to;
        }
        for (k = a; k <= b; k++) {
            used[k] = 1;
        }
        if (slope || rises < 2 || b - a < 2) {
            continue;
        }
        for (k = 0; k < 4 && a > 0 && !used[a - 1] && low[a - 1] < low[best] + deep; k++) {
            a--;
        }
        for (k = 0; k < 4 && b < 255 && !used[b + 1] && low[b + 1] < low[best] + deep; k++) {
            b++;
        }
        f = &e->foot[n++];
        f->from = a - 128;
        f->to = b - 127;
        f->low = low[best] * ONE;
        f->arc = (f->to - f->from) * ONE / 10;
        f->arc = f->arc > 4 * ONE ? 4 * ONE : f->arc;
        for (i = 0; i < n - 1; i++) { /* a line that bends up at its end makes a step where the next foot begins */
            if (e->foot[i].from < f->to + 4 && e->foot[i].to > f->from - 4) {
                f->arc = f->arc > ONE ? ONE : f->arc;
            }
        }
        f->line = f->low + body->texels + f->arc;
        f->middle = (f->from + f->to) * (ONE / 2);
        f->half = 0;
        for (i = 0; i < 2; i++) {
            int q = Pieces(f->line, f->arc, f->middle, f->half ? f->half : (f->to - f->from) * (ONE / 2), a, b, &span);

            f->middle = q ? (span.from[0] + span.to[q - 1]) * (ONE / 2) : f->middle;
            f->half = q ? (span.to[q - 1] - span.from[0]) * (ONE / 2) : 0;
        }
    }
    e->feet = n;
}

void WadeMeasure(struct Body *body, u32 clock)
{
    static u32 seen[WADE_ROWS][8];
    const struct Head *head = *(const struct Head *const *)(body->work + 0x2C);
    const struct Control *all = (const struct Control *)(body->work + 0x34);
    const struct Control *nodes = *(const struct Control *const *)(body->work + 0x74);
    const struct Cells *cells = *(const struct Cells *const *)(body->work + 0x78);
    const u32 *mask = MaskOf(body->work);
    struct Edge *e = &edges[body->slot];
    struct Pose pose, part;
    int texels = (body->line + ONE / 2) >> 12, first = texels - UNDER, i, k, r, wet = WET(body->ground), heap = wet ? 0 : HEAP(body->ground);
    int wave = wet ? FEET(body) ? 2867 : ONE : 9011, t, slope = 0;

    MIi_CpuClear32(0, solid, sizeof solid);
    MIi_CpuClear32(0, seen, sizeof seen);
    /* the waves of eidos's line: water moves, snow and sand lie unevenly and still, in steps of two texels */
    t = wet ? (int)(clock & 0xFFFFF) : 37 * body->slot + (int)(((u32)head >> 4) % 97) * 11;
    for (i = 0; i < 256; i++) {
        int x = wet ? 2 * (i - 128) + 1 : 2 * (i / 2 * 2 - 127);

        waves[i] = Mul(wave, Sine(x * 2868 + t * 521) + Sine(x * 1095 - t * 323)) / 2;
    }
    PoseOf(all, &pose);
    if (body->levels) {
        extern int WadeSlope(const struct Spot *at);

        slope = WadeSlope(&body->at);
    }
    for (i = 0; mask && pose.index < cells->count && i < cells->frame[pose.index].count; i++) {
        const struct Rect *r;

        k = cells->frame[pose.index].cell[i].node >> 8;
        PoseOf((const struct Control *)((const u8 *)nodes + 0x5C * k), &part);
        if (part.index >= head->count) {
            continue;
        }
        r = &head->cell[part.index].body;
        if (r->w > 0) {
            Lay(body, mask, r, (cells->frame[pose.index].cell[i].x + part.x + pose.x) * 256, -(cells->frame[pose.index].cell[i].y + part.y + pose.y) * 256, &part, first,
                slope, seen);
        }
    }
    if (!mask) { /* no memory for its shape: a line as wide as a body is */
        e->from[0] = -(int)head->wide * 35 / 100 + head->x / 2;
        e->to[0] = (int)head->wide * 35 / 100 + head->x / 2;
        Widths(e, 1);
    }
    for (i = 0; i < 256; i++) {
        e->row[i] = WADE_NONE;
    }
    if (body->levels && mask && !FEET(body)) {
        /* each column's lowest texel over the highest that is under */
        u32 done[8] = {0};
        int from = -1, last = 0, n = 0;

        for (r = WADE_ROWS - 1; r > 0; r--) {
            for (k = 0; k < 8; k++) {
                u32 cross = seen[r][k] & solid[r - 1][k] & ~seen[r - 1][k] & ~done[k];

                done[k] |= cross;
                for (i = 0; cross; i++, cross >>= 1) {
                    if (cross & 1) {
                        e->row[k * 32 + i] = r - UNDER + (wet ? (waves[k * 32 + i] + ONE / 2) >> 12 : 0);
                    }
                }
            }
        }
        for (k = 0; k <= 256; k++) {
            if (k < 256 && e->row[k] != WADE_NONE) {
                from = from < 0 ? k : from;
                last = k;
            } else if (from >= 0 && (k - last > 3 || k == 256)) {
                if (n < WADE_PIECES && last - from >= 2) {
                    e->from[n] = from - 128;
                    e->to[n++] = last - 127;
                }
                from = -1;
            }
        }
        Widths(e, n);
        /* a column that does not meet the ground ends where the nearest one does */
        for (k = 1; k < 256; k++) {
            e->row[k] = e->row[k] == WADE_NONE ? e->row[k - 1] : e->row[k];
        }
        for (k = 254; k >= 0; k--) {
            e->row[k] = e->row[k] == WADE_NONE ? e->row[k + 1] : e->row[k];
        }
    } else {
        if (!e->half) {
            e->middle = head->x * (ONE / 2);
            e->half = head->wide * (ONE * 35 / 100);
            e->arc = 0;
        }
        for (i = 0; mask && i < 3; i++) {
            r = Pieces(heap * ONE, e->arc, e->middle, e->half, 0, 255, e);
            if (r == 0) {
                break;
            }
            Widths(e, r);
        }
        if (mask) {
            e->count = Pieces(heap * ONE, e->arc, e->middle, e->half, 0, 255, e);
        }
        for (k = 0; k < 256; k++) {
            e->row[k] = LineRow(heap * ONE, e->arc, e->middle, e->half, k);
        }
        if (FEET(body)) {
            Feet(body, e, head);
            for (k = 0; k < 256; k++) {
                e->row[k] = 0;
            }
            for (i = 0; i < e->feet; i++) {
                for (k = e->foot[i].from + 128; k < e->foot[i].to + 128; k++) {
                    e->row[k] = LineRow(e->foot[i].line, e->foot[i].arc, e->foot[i].middle, e->foot[i].half, k);
                }
            }
        }
    }
    for (k = 0; k < 256; k++) {
        if (e->row[k] == WADE_NONE) {
            e->row[k] = heap;
        }
    }
    for (r = 0; r < WADE_ROWS; r++) {
        for (k = 0; k < 8; k++) {
            u32 out = solid[r][k];

            for (i = 0; out && r < UNDER + 12 && i < 32; i++) {
                if (r - UNDER < e->row[k * 32 + i]) {
                    out &= ~(1u << i);
                }
            }
            e->over[r][k] = out;
        }
    }
}

/* --- Drawing ----------------------------------------------------------------- */

#define GX(at) (*(volatile u32 *)(0x04000400 + (at)))

struct Corner {
    int x, y, s, t; /* 256ths of a texel; a texture's 16ths */
};

/* What of a shape lies on one side: a * x + b * y >= c. */
static int Clip(const struct Corner *in, int n, struct Corner *out, int a, int b, int c)
{
    int i, m = 0;

    for (i = 0; i < n; i++) {
        const struct Corner *p = &in[i], *q = &in[(i + 1) % n];
        int d = a * p->x + b * p->y - c, e = a * q->x + b * q->y - c;

        if (d >= 0) {
            out[m++] = *p;
        }
        if ((d > 0 && e < 0) || (d < 0 && e > 0)) {
            int part = (int)(((long long)d << 12) / (d - e));

            out[m].x = p->x + Mul(q->x - p->x, part);
            out[m].y = p->y + Mul(q->y - p->y, part);
            out[m].s = p->s + Mul(q->s - p->s, part);
            out[m++].t = p->t + Mul(q->t - p->t, part);
        }
    }
    return m;
}

static void Corner(const struct Corner *p)
{
    GX(0x88) = (p->s & 0xFFFF) | (u32)p->t << 16;
    GX(0x8C) = (p->x & 0xFFFF) | (u32)p->y << 16;
    GX(0x8C) = 0;
}

static void Shape(const struct Corner *p, int n)
{
    int i;

    if (n < 3) {
        return;
    }
    GX(0x100) = n == 4 ? 1 : 0;
    if (n == 4) {
        for (i = 0; i < 4; i++) {
            Corner(&p[i]);
        }
    } else {
        for (i = 1; i + 1 < n; i++) {
            Corner(&p[0]);
            Corner(&p[i]);
            Corner(&p[i + 1]);
        }
    }
    GX(0x104) = 0;
}

/* The shape over (side 1) or under (-1) the line, column by column. */
static void Cut(const struct Corner *p, int n, const struct Edge *e, int texels, int side)
{
    struct Corner a[10], b[10];
    int low = 0x7FFFFFFF, high = -0x7FFFFFFF, down = 0x7FFFFFFF, up = -0x7FFFFFFF, i, from, to, m;

    for (i = 0; i < n; i++) {
        low = p[i].x < low ? p[i].x : low;
        high = p[i].x > high ? p[i].x : high;
        down = p[i].y < down ? p[i].y : down;
        up = p[i].y > up ? p[i].y : up;
    }
    from = (low >> 8) + 128;
    to = ((high + 255) >> 8) + 128;
    from = from < 0 ? 0 : from > 255 ? 255 : from;
    to = to > 256 ? 256 : to <= from ? from + 1 : to;
    while (from < to) {
        int row = e->row[from], next = from + 1, line = texels + row * 256;

        while (next < to && e->row[next] == row) {
            next++;
        }
        if (side > 0 ? up > line : down < line) {
            /* A texel into the neighbour that goes on past this one's line: the DS softens the edge between two
             * shapes, and what is behind would show there. */
            int left = from > 0 && side * (row - e->row[from - 1]) > 0, right = next < 256 && side * (row - e->row[next]) > 0;

            m = Clip(p, n, a, 1, 0, from == 0 ? -0x7FFF : (from - left - 128) * 256);
            m = Clip(a, m, b, -1, 0, next == 256 ? -0x7FFF : -(next + right - 128) * 256);
            m = Clip(b, m, a, 0, side, side * line);
            Shape(a, m);
        }
        from = next;
    }
}

#define PALETTE_OF(at, format) ((at) >> (4 - ((format) == 2)))

extern void MCSS_DrawCell(void *system, const u8 *work, int x, int y, int w, int h, int s, int t, const struct Pose *pose, const u16 *frame,
                          const u32 *shadow, int cell, int flat, int *depth, u8 flip);

/* wraps: arm9 MCSS_DrawCell */
void around_MCSS_DrawCell(void *system, const u8 *work, int x, int y, int w, int h, int s, int t, const struct Pose *pose, const u16 *frame,
                          const u32 *shadow, int cell, int flat, int *depth, u8 flip)
{
    const struct Cells *cells;
    const struct Edge *e;
    const struct Body *body = 0;
    u32 flags = *(const u32 *)(work + 0x140), alpha = flags & 0xFF, dark = flags >> 14 & 0x1FF, id;
    struct Corner p[4], q[8];
    int i, left, top, sin, cos, near = *(const u32 *)((const u8 *)system + 0x2C) >> 1 & 1, texels, step, n;

    flatNow = FlatOf(work);
    cellFar = near ? 0x100 : 0x400;
    cells = *(const struct Cells *const *)(work + 0x78);
    cellCount = cells->frame[*frame].count + 4; /* (its eyes) */
    for (i = 0; i < WADE_SLOTS; i++) {
        if (bodies[i].work == work && bodies[i].line > 0) {
            body = &bodies[i];
        }
    }
    if (!body) {
        MCSS_DrawCell(system, work, x, y, w, h, s, t, pose, frame, shadow, cell, flat, depth, flip);
        return;
    }
    e = &edges[body->slot];
    texels = body->line >> 4;
    left = (cells->frame[*frame].cell[cell].x + pose->x) * 256;
    top = -(cells->frame[*frame].cell[cell].y + pose->y) * 256;
    sin = FX_SinCosTable_[(pose->turn >> 4) * 2];
    cos = FX_SinCosTable_[(pose->turn >> 4) * 2 + 1];
    for (i = 0; i < 4; i++) {
        int u = x + (i >> 1 ? w >> 4 : 0), v = y - (i == 1 || i == 2 ? h >> 4 : 0);

        u = Mul(u, pose->wide);
        v = Mul(v, pose->high);
        p[i].x = left + Mul(cos, u) + Mul(sin, v);
        p[i].y = top - Mul(sin, u) + Mul(cos, v);
        p[i].s = (s + (i >> 1 ? w : 0)) >> 8;
        p[i].t = (t + (i == 1 || i == 2 ? h : 0)) >> 8;
    }
    if (flat) {
        new_SpriteMatrix(6 * 0x10000, -6 * 0x10000, -8 * 0x10000, 8 * 0x10000, ONE, (near ? 0x200 : 0x400) << 12, ONE, 1, 0);
        GX(0x40) = 2;
    }
    GX(0x50) = 29;
    GX(0xAC) = PALETTE_OF(*(const u32 *)(work + 0xC8), *(const int *)(work + 0xC0));
    GX(0x70) = 0;
    GX(0x70) = 0;
    GX(0x70) = *depth;
    id = alpha == 31 || flags >> 31 ? 0 : cell > 63 ? 63 : cell;
    GX(0xA4) = alpha << 16 | 0xC0 | id << 24;
    if (!flatNow) {
        SplashOver(&body->at);
        GX(0x40) = 2;
    }
    Cut(p, 4, e, texels, 1);
    if (WET(body->ground) && alpha) {
        SplashUnder(&body->at, flatNow);
        GX(0x40) = 2;
        GX(0xA4) = (alpha * FAINT / 31 ? alpha * FAINT / 31 : 1) << 16 | 0x8C0 | (u32)(2 + body->slot) << 24;
        Cut(p, 4, e, texels, -1);
    }
    GX(0x40) = 0;
    GX(0x50) = 0;
    GX(0x40) = 2;
    GX(0x50) = 30;
    dark = dark == 0x20 ? alpha >> 1 : dark & 0xFF;
    if (!(flags >> 23 & 1) && dark) {
        /* the shadow starts where the body meets the ground */
        GX(0xAC) = PALETTE_OF(shadow[2], shadow[0]);
        GX(0xA4) = dark << 16 | 0x010000C0;
        n = Clip(p, 4, q, 0, 1, texels);
        for (i = 0; i < n; i++) {
            q[i].y -= texels;
        }
        Shape(q, n);
    }
    step = alpha != 31 || flags >> 30 & 1 ? -1 : 1;
    if (flat) {
        *depth -= step * (near ? 0x100 : 0x400);
    } else {
        i = *(const int *)((const u8 *)system + 0x48);
        *depth -= step * (i ? i : 0x100);
    }
}
