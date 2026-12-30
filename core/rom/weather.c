/*
 * The rain, the snow and the sand of the field, over a battle on the real map
 * (eidos, engine/world/bweather.c, which follows the game's own weather tasks:
 * aletheia ov021 weather_task.c, ov025 to ov027). The pictures are the field's
 * (a/0/5/6); the tables of its overlays come from the exporter.
 * part: realmap
 */
#include "kenon.h"

typedef signed char s8;
#define GX(at) (*(volatile u32 *)(0x04000400 + (at)))
#define FILES 0x38 /* a/0/5/6 */
#define MOST 32
#define SCREEN_W 256
#define SCREEN_H 192

extern void *GFL_HEAP_Alloc(u16 heap, u32 size, u32 clear, const char *name, u16 line);
extern void GFL_HEAP_Free(void *p);
extern void *ARC_TOOL_LoadMember(u32 archive, u32 member, u16 heap);
extern void DC_FlushRange(const void *p, u32 size);
extern u32 (*NNS_GfdDefaultFuncAllocTexVram)(u32 size, int is4x4, u32 opt);
extern int (*NNS_GfdDefaultFuncFreeTexVram)(u32 key);
extern u32 (*NNS_GfdDefaultFuncAllocPlttVram)(u32 size, int is4, u32 opt);
extern int (*NNS_GfdDefaultFuncFreePlttVram)(u32 key);
extern int NNS_GfdRegisterNewVramTransferTask(int kind, u32 to, void *from, u32 size);
extern void NNS_G3dGeFlushBuffer(void);
extern void PARTICLE_Main(void);

enum { NONE, SNOW, SAND, RAIN, BLIZZARD, DOWNPOUR, THUNDER, STORM, DUST };
enum { CALM = 1, GUST, RISE, FADE };
enum { SLOW, FALL, FAST };

/* The tables, as they lie in overlays 25, 26 and 27 (battle_places.rs). */
struct Tables {
    s8 stepY[9], stepX[9], none[2]; /* the blizzard's sheet */
    int windX[4], windY[4];
    s8 wobble[340];
    int thunder[5], gap[8], scale[14], storm[6][3];
    int gustX[8], gustY[8];
};
CHECK(weather_tables, sizeof(struct Tables) == 636);

/* A kind: its pictures, cells and palette, and its sheets. */
static const struct {
    u8 id, kind, picture, colors, cells, sheets[2], count, wait;
    u8 first[3]; /* how the screen fills at the start: pieces, every, steps */
} kinds[] = {
    {1, SNOW, 23, 24, 22, {0, 0}, 1, 16, {20, 1, 18}},
    {2, RAIN, 13, 14, 12, {0, 0}, 2, 0, {20, 10, 1}},
    {3, SAND, 34, 35, 33, {0, 0}, 1, 2, {24, 2, 2}},
    {4, BLIZZARD, 31, 24, 30, {42, 0}, 1, 2, {20, 2, 2}},
    {5, DOWNPOUR, 2, 3, 1, {0, 0}, 1, 1, {20, 10, 1}},
    {6, THUNDER, 17, 14, 16, {41, 0}, 2, 0, {20, 5, 1}},
    {7, STORM, 6, 7, 5, {40, 39}, 1, 1, {20, 5, 1}},
    {8, DUST, 27, 28, 26, {0, 0}, 20, 2, {20, 10, 1}},
    {12, SAND, 34, 35, 33, {43, 0}, 1, 2, {24, 2, 2}},
};

#define KINDS (int)(sizeof kinds / sizeof kinds[0])

struct Piece {
    u8 linked, next, prev, drawn;
    short x, y;
    int image;
    int w[7]; /* the kind's own */
};
struct Sheet {
    u32 texels, palette;
    u8 shown, size; /* 8 << size */
    int x, y, scaleX, scaleY;
};
static struct Weather {
    struct Piece piece[MOST];
    struct Tables *tables;
    void *files[8];
    u8 *cells;
    u32 texels, palette, seed, clock;
    int kind, head, count, timer, wait, images;
    int stagger, wind, scroll, intensity;
    int x0, y0, x1, y1, time, length, phase, windX, windY, layer;
    struct Sheet sheet[2];
    u16 heap;
} *weather;
#define W (*weather)

static u32 Random(u32 range)
{
    W.seed = W.seed * 0x41C64E6D + 0x3039;
    W.seed ^= W.seed >> 15;
    return range ? (u32)(((unsigned long long)W.seed * range) >> 32) : W.seed;
}

/* --- The ring of pieces (WEATHER_TASK_AddParticle and after) ----------------- */

static struct Piece *Add(void)
{
    struct Piece *p;
    int i, k, image;

    for (i = 0; i < MOST && W.piece[i].linked; i++) {
    }
    if (i == MOST) {
        return 0;
    }
    p = &W.piece[i];
    image = p->image;
    for (k = 0; k < 7; k++) {
        p->w[k] = 0;
    }
    p->image = image;
    p->linked = 1;
    p->drawn = 0;
    if (W.head < 0) {
        W.head = p->next = p->prev = i; /* (the game never draws this one) */
    } else {
        int tail = W.piece[W.head].prev;

        p->prev = tail;
        p->next = W.head;
        W.piece[W.head].prev = i;
        W.piece[tail].next = i;
        p->drawn = 1;
    }
    return p;
}

static void Remove(struct Piece *p)
{
    int i = p - W.piece;

    if (!p->linked) {
        return;
    }
    if (W.head == i) {
        W.head = p->next == i ? -1 : p->next;
    }
    W.piece[p->next].prev = p->prev;
    W.piece[p->prev].next = p->next;
    p->linked = p->drawn = 0;
}

static void Set(struct Piece *p, int x, int y)
{
    p->x = x;
    p->y = y;
}

static void Place(struct Piece *p, int x, int y) /* goes round the screen */
{
    p->x = x > 320 ? x % 320 : x < -64 ? x + 320 : x;
    p->y = y > 256 ? y % 256 : y < -64 ? y + 256 : y;
}

static void Show(struct Piece *p, u32 image)
{
    if (image < (u32)W.images) {
        p->image = image;
    }
}

/* --- The kinds ------------------------------------------------------------------ */

static void StormDrop(struct Piece *p, int type)
{
    u32 r = Random(0);
    int x, y;

    p->w[0] = type;
    if (type == FALL) {
        p->w[3] = r % 43 + 0x56;
        p->w[4] = r % 43 * 2 + 0x102;
        x = (int)(r % 336) - 0x50;
        y = (int)(r % 40) - 0x50;
    } else {
        p->w[3] = r % 24 + (type == SLOW ? 0x10 : 0x50);
        p->w[4] = r % 24 + (type == SLOW ? 8 : 0xE);
        p->w[5] = W.windX + (type == SLOW ? 0 : p->w[3]);
        p->w[6] = W.windY + (type == SLOW ? 0 : p->w[4]);
        x = (int)(r & 7) - 8;
        y = (int)(r % 160) - 16;
    }
    Set(p, x, y);
    p->w[1] = x * 8;
    p->w[2] = y * 8;
    Show(p, type);
}

static int Spawn(int i, int count, u32 whole)
{
    struct Tables *t = W.tables;
    struct Piece *p;
    u32 r;
    int size, more, wind;

    if (W.kind == STORM && (W.phase == 0 || (W.phase == GUST && (whole & 1)))) {
        return 0;
    }
    p = Add();
    if (!p) {
        return 0;
    }
    switch (W.kind) {
    case SNOW: /* fallen, wobble, dying, ending, slowness */
        Show(p, Random(4));
        p->w[4] = Random(8) + 12;
        size = Random(0x19E) - 0x20;
        Place(p, size, -8 - (W.stagger && i >= count / 2 ? 0x20 : 0) - (int)Random(0x14));
        break;
    case SAND: /* age, life, down, over, right, more right */
        wind = W.wind / 40;
        p->w[1] = Random(20) + 15;
        size = 3 - (p->w[1] - 15) / 6;
        p->w[2] = (size + 1) * t->gustY[wind];
        p->w[4] = (size + 1) * t->gustX[wind];
        p->w[5] = t->gustX[wind];
        if (Random(1000) == 777) {
            size = 4;
            p->w[2] += p->w[2] / 2;
        }
        Show(p, size);
        size = -6 - (int)Random(24);
        Place(p, size, (int)Random(192) - 64);
        break;
    case RAIN: /* age, life, down, state, right, splash */
        r = Random(0);
        size = r % 3;
        more = r % 20;
        Show(p, size);
        p->w[2] = (more + (size + 1) * 16 + (size == 2 ? 16 : 0)) * 2;
        p->w[4] = (more / 8 + (size + 1) * 8 + (size == 2 ? 8 : 0)) * 2;
        p->w[1] = (r & 1) + 1;
        Set(p, (int)(r & 0xFF) + size * 15 - 0x48, -0x60);
        p->w[5] = Random(10);
        break;
    case BLIZZARD: /* age, life, down, over, right, more right */
        wind = W.wind / 256;
        p->w[1] = Random(3) + 9;
        size = Random(4);
        Show(p, 3 - size); /* (its animation has the cells the other way) */
        more = size + 1 + (size == 3);
        p->w[4] = more * t->windX[wind];
        p->w[2] = more * t->windY[wind];
        p->w[5] = t->windX[wind];
        size = -(int)Random(0x18);
        Set(p, size, (int)Random(0xA8) - 0x20);
        break;
    case DOWNPOUR: /* age, fall, down, state, right, seed */
        r = Random(0);
        size = r % 100 < 30 ? 0 : r % 100 < 95 ? 1 : 2;
        more = r % 23;
        Show(p, 2 - size);
        p->w[2] = more + (size + 1) * 10 + (size == 2 ? 3 : 0);
        p->w[4] = more / 4 + (size + 1) * 4 - (size == 2 ? 2 : 0);
        p->w[1] = (r & 3) + 1;
        Place(p, (int)(r % 270) + size * 15 - 0x40, (int)(r & 15) - 8);
        p->w[5] = r & 3;
        break;
    case THUNDER: /* down, over, right */
        r = Random(0);
        size = r % 3;
        Show(p, size);
        p->w[0] = p->w[2] = t->thunder[W.intensity / 60] * ((int)(r & 15) + (size + 1) * 14) / 10;
        Set(p, (int)(r % 0x180) - 0x80, (int)(r % 0x28) - 0x50);
        break;
    case STORM:
        whole %= 100;
        StormDrop(p, W.phase == CALM ? FALL : W.phase == GUST ? (whole <= 0x32 ? FAST : SLOW) : whole <= 0x50 ? FALL : FAST);
        break;
    default: { /* diamond dust: age, life */
        int a = (int)Random(0), b = (int)Random(0), x = a % 384 - 64, y = b % 256 - 8, top = 50 - x / 3, span = 206 - x / 3;
        int bottom = span < 0 ? top - b % -span : span ? top + b % span : top, image = a % 20;

        p->w[1] = a % 5 + 7;
        Place(p, x, y);
        if (top <= y && bottom >= y) {
            p->w[1] *= 2;
        } else {
            image = a % 4;
        }
        Show(p, image);
        break;
    }
    }
    return 1;
}

static void SpawnAll(int count)
{
    u32 whole = W.kind == STORM ? Random(0) : 0;
    int i;

    if (W.kind == SAND) {
        W.wind = (W.wind + 1) % 320;
    } else if (W.kind == BLIZZARD) {
        W.wind = (W.wind + 1) % 0x400;
    }
    for (i = 0; i < count && Spawn(i, count, whole); i++) {
    }
}

static void Update(struct Piece *p)
{
    int *w = p->w, x = p->x, y = p->y, k;

    switch (W.kind) {
    case SNOW:
        x += W.tables->wobble[w[1]];
        if (w[0] > w[4]) {
            y++;
            w[0] %= w[4];
        }
        Place(p, x, y);
        w[0] += 8;
        w[1] = (w[1] + 1) % 337;
        if ((y < -284 && y > -296) || (y > 212 && y < 232)) {
            W.stagger = 1;
            Remove(p);
        }
        break;
    case SAND:
        if (w[3]) {
            Remove(p);
            break;
        }
        x += w[4];
        y += w[2];
        if (w[0] % 5 == 0) {
            w[4] += w[5];
        }
        w[3] = w[0]++ > w[1];
        Place(p, x, y);
        break;
    case RAIN:
        if (w[3] == 0) {
            w[0] += 2;
            if (w[0] > w[1]) {
                w[3] = 2;
                if (w[5] >= 7) {
                    w[3] = 1;
                    w[0] = 4;
                    Show(p, 3);
                }
            }
            Set(p, x + w[4], y + w[2]);
        } else if (w[3] == 1) {
            w[3] = w[0]-- <= 0 ? 2 : 1;
        } else {
            Remove(p);
        }
        break;
    case BLIZZARD:
        if (w[3]) {
            Remove(p);
            break;
        }
        x += w[4];
        y += w[2];
        w[3] = w[0]++ > w[1];
        if (w[0] % 4 == 0) {
            w[4] += w[5];
            w[2] -= w[2] > 1;
        }
        Set(p, x, y);
        break;
    case DOWNPOUR:
        if (w[3] == 0) {
            if (++w[0] > w[1]) {
                w[3] = 1;
                w[0] = w[5] * 2 + 8;
                w[4] = w[2] = 2;
                Show(p, p->image + 3);
                break;
            }
            Place(p, x + w[4], y + w[2]);
        } else if (w[3] == 1) {
            x += w[4];
            y += w[0] % 2 ? -w[2] : w[2];
            if (w[0] % 4 == 0) {
                w[2] -= w[2] > 0;
                w[4] -= w[4] > 0;
            }
            Set(p, x, y);
            if (w[0]-- <= 0) {
                w[3] = 2;
            }
        } else {
            Remove(p);
        }
        break;
    case THUNDER:
        if (w[1]) {
            Remove(p);
            break;
        }
        y += w[0];
        w[1] = y >= SCREEN_H;
        Set(p, x + w[2], y);
        break;
    case STORM:
        if (w[0] == FALL) {
            x = w[3] + W.windX;
            y = w[4] + W.windY;
        } else if (w[0] == SLOW) {
            if (W.windX) {
                w[5] = W.windX;
                w[6] = W.windY;
            }
            x = w[3] + w[5];
            y = w[4] + w[6];
        } else {
            if (W.windX) {
                w[5] = w[3] + W.windX;
                w[6] = w[4] + W.windY;
            }
            x = w[5];
            y = w[6];
        }
        w[1] = (short)(w[1] + x);
        w[2] = (short)(w[2] + y);
        x = w[1] / 8;
        y = w[2] / 8;
        k = w[0] == FALL ? 160 : SCREEN_H;
        if (x >= SCREEN_W || y >= k) {
            Remove(p);
        } else {
            Set(p, x, y);
        }
        break;
    default: /* (a sparkle stays where it is) */
        if (++w[0] >= w[1]) {
            Remove(p);
        }
        break;
    }
}

/* The screen is full from the start (WEATHER_TASK_PrewarmParticles). */
static void Fill(int count, int every, int by)
{
    int now, next, steps = 0, i, k;

    SpawnAll(count);
    now = W.head;
    if (now < 0) {
        return;
    }
    next = W.piece[now].next;
    for (i = 0; i < count; i++) {
        for (k = 0; k < steps && W.piece[now].linked; k++) {
            Update(&W.piece[now]);
        }
        now = next;
        next = W.piece[now].next;
        if (i >= every && i % every == 0) {
            steps += by;
        }
        if (now == W.head) {
            break;
        }
    }
}

static void Calm(void)
{
    W.phase = CALM;
    W.length = Random(0) % 400 + 0x3C;
    W.time = 0;
    W.sheet[1].shown = 0;
}

static void Storm(void) /* WEATHER_STORM_UpdateGust */
{
    int k;

    if (++W.time >= W.length) {
        W.time = 0;
        if (W.phase == CALM) {
            W.phase = RISE;
            W.length = 16;
        } else if (W.phase == RISE) {
            W.phase = GUST;
            W.length = Random(0) % 400 + 0x3C;
            W.sheet[1].shown = 1;
            W.sheet[0].scaleX = 0x800;
            W.sheet[0].scaleY = 0x1800;
        } else if (W.phase == GUST) {
            W.phase = FADE;
            W.length = 16;
            W.sheet[1].shown = 0;
            W.sheet[0].scaleX = W.sheet[0].scaleY = 0x1000;
        } else {
            Calm();
        }
    }
    if (W.phase == CALM) {
        k = W.length - W.time < 9;
        W.windX = k ? 0xA0 : 0;
        W.windY = k ? 0x10 : 0;
    } else if (W.phase == GUST) {
        k = W.time % 0x48 * 6 / 0x48;
        W.windX = W.tables->storm[k][0];
        W.windY = W.tables->storm[k][1];
        W.layer = W.tables->scale[W.time % 0xE0 * 14 / 0xE0];
    } else {
        W.windX = 0xA0;
        W.windY = 0x10;
        W.layer = 0x800;
    }
    if (W.windX) {
        W.x0 = (W.x0 + 9) % 256;
        W.y0 = (W.y0 + 3) % 256;
        W.x1 = (W.x1 + 9) % 256;
        W.y1 = (W.y1 + 2) % 256;
    } else {
        W.x0 = (W.x0 + 3) % 256;
        W.y0 = (W.y0 + 8) % 256;
    }
    W.sheet[1].x = -W.x1;
    W.sheet[1].y = -W.y1;
    W.sheet[1].scaleX = W.sheet[1].scaleY = W.layer;
}

static void Step(void) /* a frame of the field: two of the battle's */
{
    int fired = 0, now, next, k;

    if (W.kind == THUNDER) {
        W.intensity = (W.intensity + 1) % 300;
    }
    if (--W.timer <= 0) {
        SpawnAll(W.count);
        W.timer = W.wait;
        fired = 1;
    }
    switch (W.kind) {
    case SAND:
        if (fired && W.tables->gustX[W.wind / 40] <= -6) {
            SpawnAll(1);
        }
        W.scroll = (W.scroll + 6) % 256;
        W.x0 = W.y0 = W.scroll * 2;
        break;
    case BLIZZARD:
        if (fired && W.tables->windX[W.wind / 256] <= -8) {
            SpawnAll(1);
        }
        W.x0 = (W.x0 + W.tables->stepX[W.scroll / 28] + 256) % 256;
        W.y0 = (W.y0 + W.tables->stepY[W.scroll / 28] + 256) % 256;
        W.scroll = (W.scroll + 1) % 252;
        break;
    case THUNDER:
        W.x0 = W.y0 = (W.x0 + 9) % 256;
        break;
    case STORM:
        Storm();
        break;
    }
    W.sheet[0].x = -W.x0;
    W.sheet[0].y = -W.y0;
    now = W.head;
    for (k = 0; now >= 0 && k < MOST; k++) {
        next = W.piece[now].next;
        Update(&W.piece[now]);
        now = next;
        if (now == W.head || W.head < 0) {
            break;
        }
    }
}

/* --- The pictures ------------------------------------------------------------------ */

static u32 Half(const u8 *p)
{
    return p[0] | p[1] << 8;
}

static u32 Word(const u8 *p)
{
    return Half(p) | Half(p + 2) << 16;
}

/* An OBJ's attributes: where it lies, its size (8 << n) and where its tiles are, in 32 bytes. */
struct Part {
    int x, y, wide, high, tiles, colors, turned, upside;
};
static const u8 sizes[3][4][2] = {{{0, 0}, {1, 1}, {2, 2}, {3, 3}}, {{1, 0}, {2, 0}, {2, 1}, {3, 2}}, {{0, 1}, {0, 2}, {1, 2}, {2, 3}}};

static int PartsOf(int cell, const u8 **from)
{
    const u8 *head = W.cells + 0x18;
    u32 size = Half(head + 2) & 1 ? 16 : 8;
    const u8 *at = head + Word(head + 4) + cell * size;

    *from = head + Word(head + 4) + Half(head) * size + Word(at + 4);
    return Half(at);
}

static void PartOf(const u8 *o, struct Part *p)
{
    u32 a = Half(o), b = Half(o + 2), c = Half(o + 4);

    p->y = (s8)a;
    p->x = (int)(b << 23) >> 23;
    p->wide = sizes[a >> 14][b >> 14][0];
    p->high = sizes[a >> 14][b >> 14][1];
    p->tiles = (c & 0x3FF) << Word(W.cells + 0x20);
    p->colors = c >> 12;
    p->turned = b >> 12 & 1;
    p->upside = b >> 13 & 1;
}

/* The tiles of each OBJ, eight wide one after the other, become the rows of a picture, in place. */
static int Rows(u8 *tiles, u32 size, u8 *was)
{
    u32 done[4] = {0, 0, 0, 0};
    int i, k, x, y, count = Half(W.cells + 0x18);

    for (i = 0; i < count; i++) {
        const u8 *from;
        int parts = PartsOf(i, &from);

        for (k = 0; k < parts; k++) {
            struct Part p;
            u32 bytes, *to, *old = (u32 *)was;

            PartOf(from + 6 * k, &p);
            bytes = 32 << p.wide << p.high;
            if (p.tiles * 32 + bytes > size || p.tiles >= 128) {
                return 0;
            }
            if (p.wide == 0 || done[p.tiles >> 5] >> (p.tiles & 31) & 1) {
                continue;
            }
            done[p.tiles >> 5] |= 1u << (p.tiles & 31);
            to = (u32 *)(tiles + p.tiles * 32);
            for (y = 0; y < (int)bytes / 4; y++) {
                old[y] = to[y];
            }
            for (y = 0; y < 8 << p.high; y++) {
                for (x = 0; x < 1 << p.wide; x++) {
                    to[(y << p.wide) + x] = old[(((y >> 3) << p.wide) + x) * 8 + (y & 7)];
                }
            }
        }
    }
    return 1;
}

static u8 *Load(int i, int member)
{
    return W.files[i] = ARC_TOOL_LoadMember(FILES, member, W.heap);
}

static void Send(int kind, u32 key, void *from, u32 size)
{
    DC_FlushRange(from, size);
    NNS_GfdRegisterNewVramTransferTask(kind, (key & 0xFFFF) << 3, from, size);
}

static int LoadSheet(struct Sheet *s, int i, int member)
{
    const u8 *file = Load(i, member), *tex = file + Word(file + 0x10);
    u32 size = Half(tex + 0xC) << 3, colors = Half(tex + 0x30) << 3;

    s->texels = NNS_GfdDefaultFuncAllocTexVram(size, 0, 0);
    s->palette = NNS_GfdDefaultFuncAllocPlttVram(colors, 1, 0);
    if (!s->texels || !s->palette) {
        return 0;
    }
    Send(0, s->texels, (void *)(tex + Word(tex + 0x14)), size);
    Send(1, s->palette, (void *)(tex + Word(tex + 0x38)), colors);
    s->size = size > 256 ? 3 : 2;
    s->scaleX = s->scaleY = 0x1000;
    return 1;
}

void WeatherForget(void)
{
    int i;

    if (!weather) {
        return;
    }
    for (i = -1; i < 2; i++) {
        u32 texels = i < 0 ? W.texels : W.sheet[i].texels, palette = i < 0 ? W.palette : W.sheet[i].palette;

        if (texels) {
            NNS_GfdDefaultFuncFreeTexVram(texels);
        }
        if (palette) {
            NNS_GfdDefaultFuncFreePlttVram(palette);
        }
    }
    for (i = 0; i < 8; i++) {
        if (W.files[i]) {
            GFL_HEAP_Free(W.files[i]);
        }
    }
    GFL_HEAP_Free(weather);
    weather = 0;
}

/* The weather the field had, by its number; `tables`: the exporter's file. */
void WeatherStart(int id, u32 archive, u32 tables, u16 heap)
{
    u8 *file, *was;
    u32 size;
    int i, k, ok;

    WeatherForget();
    for (i = 0; i < KINDS && kinds[i].id != id; i++) {
    }
    if (i == KINDS || !tables) {
        return;
    }
    weather = GFL_HEAP_Alloc(heap, sizeof *weather, 1, "weather", 0);
    W.heap = heap;
    W.seed = *(volatile u32 *)0x02FFFC3C * 0x9E3779B1u + 1;
    W.head = -1;
    W.tables = W.files[0] = ARC_TOOL_LoadMember(archive, tables, heap);
    W.cells = Load(1, kinds[i].cells);
    W.images = Half(W.cells + 0x18);
    file = Load(2, kinds[i].picture);
    size = Word(file + 0x28);
    was = GFL_HEAP_Alloc(heap, 0x800, 0, "weather", 1);
    ok = Rows(file + 0x30, size, was);
    GFL_HEAP_Free(was);
    W.texels = NNS_GfdDefaultFuncAllocTexVram(size, 0, 0);
    W.palette = NNS_GfdDefaultFuncAllocPlttVram(0x200, 0, 0);
    file = Load(3, kinds[i].colors);
    for (k = 0; k < 2 && kinds[i].sheets[k]; k++) {
        ok &= LoadSheet(&W.sheet[k], 4 + k, kinds[i].sheets[k]);
    }
    if (!ok || !W.texels || !W.palette) {
        WeatherForget();
        return;
    }
    Send(0, W.texels, (u8 *)W.files[2] + 0x30, size);
    Send(1, W.palette, file + 0x28, 0x200);
    W.kind = kinds[i].kind;
    W.count = kinds[i].count;
    W.wait = kinds[i].wait;
    W.stagger = 1;
    Fill(kinds[i].first[0], kinds[i].first[1], kinds[i].first[2]);
    if (W.kind == STORM) {
        Calm();
    }
    W.sheet[0].shown = kinds[i].sheets[0] != 0;
    W.clock = *(volatile u32 *)0x02FFFC3C / 2;
}

/* --- Drawing ------------------------------------------------------------------------ */

/* A picture over (x, y) to (right, down) of the screen, from s and t in sixteenths of a texel. */
static void Quad(int x, int y, int right, int down, int s0, int t0, int s1, int t1, int near)
{
    int i;

    GX(0x100) = 1;
    for (i = 0; i < 4; i++) {
        int r = i >> 1, b = (i == 1 || i == 2);

        GX(0x88) = ((r ? s1 : s0) & 0xFFFF) | (u32)(b ? t1 : t0) << 16;
        GX(0x8C) = (((r ? right : x) * 32 - 0x1000) & 0xFFFF) | (u32)(0x1000 - (b ? down : y) * 0x2000 / SCREEN_H) << 16;
        GX(0x8C) = (u32)(near - 0x1000) & 0xFFFF;
    }
    GX(0x104) = 0;
}

static void Draw(void)
{
    int i, k;

    NNS_G3dGeFlushBuffer();
    GX(0x40) = 0;
    GX(0x44) = 0;
    GX(0x54) = 0;
    GX(0x40) = 2;
    GX(0x44) = 0;
    GX(0x54) = 0;
    GX(0xA4) = 31 << 16 | 0xC0 | 63u << 24;
    GX(0x80) = 0x7FFF;
    for (i = 0; i < 2; i++) { /* the sheets: each dot of the screen its texel */
        const struct Sheet *s = &W.sheet[i];

        if (s->shown && s->texels) {
            int s0 = s->x * s->scaleX >> 8, t0 = s->y * s->scaleY >> 8;

            GX(0xA8) = (s->texels & 0xFFFF) | 3u << 16 | (u32)s->size << 20 | (u32)s->size << 23 | 2u << 26 | 1u << 29;
            GX(0xAC) = s->palette & 0xFFFF;
            Quad(0, 0, SCREEN_W, SCREEN_H, s0, t0, s0 + (SCREEN_W * s->scaleX >> 8), t0 + (SCREEN_H * s->scaleY >> 8), 8 - 4 * i);
        }
    }
    for (i = 0; i < MOST; i++) {
        const struct Piece *p = &W.piece[i];
        const u8 *from;
        int parts;

        if (!p->linked || !p->drawn) {
            continue;
        }
        parts = PartsOf(p->image, &from);
        for (k = 0; k < parts; k++) {
            struct Part o;
            int w, h, x, y;

            PartOf(from + 6 * k, &o);
            w = 8 << o.wide;
            h = 8 << o.high;
            x = p->x + o.x;
            y = p->y + o.y;
            if (x >= SCREEN_W || y >= SCREEN_H || x + w <= 0 || y + h <= 0) {
                continue;
            }
            GX(0xA8) = ((W.texels & 0xFFFF) + o.tiles * 4) | (u32)o.wide << 20 | (u32)o.high << 23 | 3u << 26 | 1u << 29;
            GX(0xAC) = ((W.palette & 0xFFFF) >> 1) + o.colors * 2;
            Quad(x, y, x + w, y + h, o.turned ? w * 16 : 0, o.upside ? h * 16 : 0, o.turned ? 0 : w * 16, o.upside ? 0 : h * 16, 1);
        }
    }
    GX(0x40) = 0;
    GX(0x48) = 1;
    GX(0x40) = 2;
    GX(0x48) = 1;
}

/* Over the map, the Pokemon and the moves, under the gauges. */
/* call: ov094 BTLV_EFFECT_Main PARTICLE_Main 1 */
void new_WeatherAfterParticles(void)
{
    u32 now;

    PARTICLE_Main();
    if (!weather) {
        return;
    }
    now = *(volatile u32 *)0x02FFFC3C / 2;
    if (now - W.clock > 4) {
        W.clock = now - 4;
    }
    while (W.clock != now) {
        W.clock++;
        Step();
    }
    Draw();
}
