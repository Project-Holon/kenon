/*
 * How deep a Pokemon stands in the water, snow or sand of a real place
 * (eidos, engine/world/sunk/rule.h): from its size, its weight and what it
 * is. The ground itself hides what is under it.
 * part: realmap
 */
#include "kenon.h"
#include "sunk.h"
#include "wade.h"

#define ONE 0x1000
#define TEXELS(n) ((n) * ONE)
#define SHARE(n) (((n) * ONE + 500) / 1000) /* thousandths */

enum { NONE, PUDDLE, MARSH, SHALLOW, DEEP, SNOW, DEEP_SNOW, SAND, QUICKSAND, MUD, GROUNDS };
enum { WALK, SWIM, FLOAT, ROOTED };
enum { FINS = 2, TENTACLES = 7, NO_LEGS = 8, WINGS = 11, SNAKE = 12 }; /* the Pokedex's classes of bodies */
#define FLYING 2
#define WATER 10
#define BIRDS 4
#define LEVITATE 26
#define LAPRAS 131
#define LAST_SPECIES 649
#define BODIES 98 /* a/0/9/8 */

extern void POKE_PERSONAL_LoadData(u32 species, int form, void *to);
extern u32 POKE_PERSONAL_GetParam(const void *data, u32 field);
extern void ARC_TOOL_ReadMemberRange(void *to, u32 archive, u32 member, u32 offset, u32 size);
extern const short FX_SinCosTable_[];

/* The depth in millimetres, then the least and the most share of the body. */
static const short grounds[GROUNDS][3] = {
    {0, 0, 0},
    {80, SHARE(40), SHARE(100)},
    {150, SHARE(60), SHARE(120)},
    {350, SHARE(120), SHARE(280)},
    {1500, SHARE(340), SHARE(520)},
    {100, SHARE(50), SHARE(80)},
    {200, SHARE(70), SHARE(100)},
    {80, SHARE(40), SHARE(70)},
    {280, SHARE(90), SHARE(150)},
    {130, SHARE(50), SHARE(90)},
};

/* The most of the body under deep water for those whose mouth, trunk or
 * tusks hang low: eidos's own list, by the side of the picture. */
static const struct { u16 species, back, most; } hung[] = {
    {108, 0, SHARE(420)}, {232, 0, SHARE(380)}, {294, 0, SHARE(320)}, {295, 0, SHARE(260)},
    {303, 0, SHARE(380)}, {303, 1, SHARE(380)}, {319, 0, SHARE(300)}, {367, 0, SHARE(270)},
    {450, 0, SHARE(370)}, {473, 0, SHARE(420)}, {485, 0, SHARE(420)},
};

struct Head { /* McssCellHeader: the parts of a sprite's picture */
    u32 count;
    u16 wide, high;
    short x, y;
    struct { struct { int x, y, w, h, s, t; } body, eyes; } cell[1];
};
CHECK(head, __builtin_offsetof(struct Head, cell[1]) == 0x3C);

static struct Mon {
    const struct Head *head;
    const u8 *levels;
    u16 species, form;
    u8 kind, ground, body, type1, type2, doll;
    int height, weight; /* tenths */
    int eyes;
    int texels;
} mons[SUNK_SLOTS];

static int Mul(int a, int b)
{
    return (int)((long long)a * b >> 12);
}

static u32 Root(u32 v)
{
    u32 root = 0, bit = 1u << 30;

    for (; bit; bit >>= 2) {
        if (v >= root + bit) {
            v -= root + bit;
            root = (root >> 1) + bit;
        } else {
            root >>= 1;
        }
    }
    return root;
}

static int Between(int n, int least, int most)
{
    return n < least ? least : n > most ? most : n;
}

struct Player { /* McssAnimCtrl */
    const struct { const void *content; } *now;
    u32 a[6];
    const struct { u32 a; u16 kind, b; } *all;
};
struct Part { /* McssPose, or with two places alone */
    u16 index;
    short a[7];
};
struct Pose { /* the parts of one pose, in their places */
    u16 count, a;
    const struct { short x, y; u16 a, node; } *parts;
};
struct Poses {
    u32 count;
    const struct Pose *pose;
};

/* The lowest edge of the eyes over the sprite's place, in the pose it is in
 * now; 0: none marked. */
static int Eyes(const u8 *work)
{
    const struct Head *head = *(const struct Head *const *)(work + 0x2C);
    const struct Player *all = (const struct Player *)(work + 0x34);
    const u8 *nodes = *(const u8 *const *)(work + 0x74);
    const struct Poses *poses = *(const struct Poses *const *)(work + 0x78);
    const struct Pose *pose;
    int low = 0x7FFFFFFF, i, at;

    if (!nodes || !poses || !all->now || !all->now->content) {
        return 0;
    }
    at = *(const u16 *)all->now->content;
    if ((u32)at >= poses->count) {
        return 0;
    }
    pose = &poses->pose[at];
    for (i = 0; i < pose->count; i++) {
        const struct Player *own = (const struct Player *)(nodes + 0x5C * (pose->parts[i].node >> 8));
        const struct Part *part;
        int up;

        if (!own->now || !own->all) {
            continue;
        }
        part = own->now->content;
        if (!part || part->index >= head->count || head->cell[part->index].eyes.w == 0) {
            continue;
        }
        up = -pose->parts[i].y - (own->all->kind == 1 ? part->a[6] : own->all->kind == 2 ? part->a[2] : 0);
        up = up * ONE + head->cell[part->index].eyes.y * 16 - head->cell[part->index].eyes.h;
        low = up < low ? up : low;
    }
    return low == 0x7FFFFFFF ? 0 : low;
}

static int Gap(const struct Head *head)
{
    return head->y > 1 ? 0 : TEXELS(3 - head->y); /* the picture ends that much over the box's foot */
}

static int Swims(int body)
{
    switch (body) {
    case FINS:
        return SHARE(600);
    case SNAKE:
        return SHARE(400);
    case NO_LEGS:
    case TENTACLES:
        return SHARE(420);
    case WINGS:
        return SHARE(220);
    default:
        return SHARE(300);
    }
}

/* How much of the picture lies under the surface, in its texels. */
static int Texels(const struct Mon *m, int slot)
{
    const short *ground = grounds[m->ground];
    int gap = Gap(m->head), body = TEXELS(m->head->high - m->head->y) - TEXELS(5) / 2 - gap;
    int deep = m->ground == DEEP, share, n;
    u32 i;

    if (m->ground == NONE || body < TEXELS(4) || m->kind == FLOAT || (m->kind == ROOTED && !deep)) {
        return 0;
    }
    if (m->kind == SWIM) {
        share = !deep ? ground[2] : m->species == LAPRAS ? SHARE(340) : Swims(m->body);
    } else {
        share = ground[0] * ONE / (m->height * 100);
        if (m->ground >= SNOW) {
            /* heavy for its height: deeper */
            u32 w = (u32)m->weight * 10 * ONE / (u32)(m->height * m->height * 22) + SHARE(10);

            w = Root(Root(w > 0xFFFFF ? 0xFFFFFFFF : w << 12) << 12);
            share = Mul(share, Between(w, SHARE(800), SHARE(1250)));
        }
        share = Between(share, ground[1], ground[2]);
        if (deep && (m->type1 == FLYING || m->type2 == FLYING) && share > SHARE(300)) {
            share = SHARE(300); /* a bird sits on the water */
        }
    }
    for (i = 0; deep && i < sizeof hung / sizeof hung[0]; i++) {
        if (hung[i].species == m->species && hung[i].back == !(slot & 1) && m->form == 0 && share > hung[i].most) {
            share = hung[i].most;
        }
    }
    i = !deep ? SHARE(300) : m->kind == SWIM ? SHARE(640) : SHARE(550);
    n = Mul(share < (int)i ? share : (int)i, body);
    if (m->eyes > 0 && gap + n > m->eyes - TEXELS(2)) {
        n = m->eyes - TEXELS(2) - gap; /* never the eyes */
    } else if (m->eyes <= 0 && n > Mul(SHARE(350), body)) {
        n = Mul(SHARE(350), body);
    }
    n = n < TEXELS(2) ? TEXELS(2) : n;
    if (m->kind == SWIM || deep) {
        n += gap; /* a picture that hovers comes down to the water first */
    }
    return (n + ONE / 2) & -ONE;
}

static void Meet(struct Mon *m)
{
    const u8 *after = (const u8 *)&m->head->cell[m->head->count];
    u32 data[15];
    int hovers = after[1] != 0, water, flies = 0, floats = 0, bird = 0;

    m->body = m->type1 = m->type2 = 0;
    m->height = 10;
    m->weight = 220;
    m->kind = WALK;
    if (!m->doll && m->species) {
        POKE_PERSONAL_LoadData(m->species, m->form, data);
        m->type1 = POKE_PERSONAL_GetParam(data, 6);
        m->type2 = POKE_PERSONAL_GetParam(data, 7);
        m->height = POKE_PERSONAL_GetParam(data, 37);
        m->weight = POKE_PERSONAL_GetParam(data, 38);
        m->height = m->height < 1 ? 1 : m->height;
        flies = m->type1 == FLYING || m->type2 == FLYING;
        floats = POKE_PERSONAL_GetParam(data, 26) == LEVITATE;
        bird = POKE_PERSONAL_GetParam(data, 24) == BIRDS || POKE_PERSONAL_GetParam(data, 25) == BIRDS;
        if (POKE_PERSONAL_GetParam(data, 16)) {
            m->kind = ROOTED;
        }
        if (m->species <= LAST_SPECIES) {
            u32 four = 0;

            ARC_TOOL_ReadMemberRange(&four, BODIES, 2, m->species, 1);
            m->body = four;
        }
    }
    (void)flies;
    if (m->kind == ROOTED) {
        return;
    }
    water = m->type1 == WATER || m->type2 == WATER;
    if (water && !(hovers && bird) && (m->ground == DEEP || (hovers && (m->ground == MARSH || m->ground == SHALLOW)))) {
        m->kind = SWIM;
    } else if (hovers || floats) {
        m->kind = FLOAT;
    }
}

int SunkTexels(struct Body *body, u32 species, u32 form, int doll, u32 clock)
{
    const u8 *work = body->work;
    u32 ground = body->ground;
    int slot = body->slot;
    const struct Head *head = *(const struct Head *const *)(work + 0x2C);
    struct Mon *m = &mons[slot];
    int n, eyes;

    if (!head || ground == NONE || ground >= GROUNDS) {
        m->head = 0;
        return 0;
    }
    if (m->head != head || m->species != species || m->form != form || m->doll != doll || m->ground != ground) {
        m->head = head;
        m->species = species;
        m->form = form;
        m->doll = doll;
        m->ground = ground;
        m->eyes = Eyes(work);
        Meet(m);
        m->texels = Texels(m, slot);
        m->levels = doll ? 0 : SplashLevels(slot, head, species, form);
    }
    n = m->texels;
    body->levels = m->levels;
    body->swims = m->kind == SWIM;
    body->over = 0;
    if (n <= 0 && m->kind != ROOTED) {
        body->over = Gap(head) >> 12 > 1 ? Gap(head) >> 12 : 1;
    }
    if (m->kind == SWIM && n > 0) {
        /* its eyes are over the water in every pose, and it bobs */
        eyes = Eyes(work);
        if (eyes > 0) {
            m->eyes += m->eyes == 0 ? eyes : (eyes - m->eyes) / 10;
            n = Texels(m, slot);
            n = n < eyes - TEXELS(3) ? n : eyes - TEXELS(3);
        }
        n -= n > 0 ? 3 * FX_SinCosTable_[((clock * 874 + slot * 0x28BE) >> 4 & 0xFFF) * 2] / 2 : 0;
    }
    return n > 0 ? n : 0;
}

void SunkForget(void)
{
    int i;

    for (i = 0; i < SUNK_SLOTS; i++) {
        mons[i].head = 0;
    }
}
