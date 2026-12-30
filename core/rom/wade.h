#define WADE_SLOTS 8
#define WADE_ROWS 64  /* the rows of a picture round its line */
#define WADE_NONE 127 /* no edge in this column */
#define WADE_PIECES 6

struct Spot {
    int x, y, z;
};
struct Edge { /* where a body meets the ground, in texels from its place, 20.12 but for whole columns and rows */
    signed char row[256];  /* by column: the first row of the picture that is over it */
    int middle, half, arc;
    int count, from[WADE_PIECES], to[WADE_PIECES]; /* its pieces, in columns */
    int feet;
    struct Foot {
        int from, to, low;   /* its columns; its sole's row, 20.12 */
        int line, arc, middle, half;
    } foot[WADE_PIECES];
    u32 over[WADE_ROWS][8];  /* the texels over the ground, row 0 is 32 under it */
};
struct Body { /* a Pokemon as it is drawn on this frame */
    const u8 *work;        /* McssWork; 0: none */
    const u8 *levels;      /* how far forward its picture's parts lie, by 8x8 texels; 0: not known */
    int slot, ground, swims, hovers;
    int texels;            /* how deep it stands, 20.12 */
    int line;              /* the same less how high it is in the air: where its picture meets the ground; 0 or less: nowhere */
    int over;              /* how high it hovers, texels */
    int unit, full;        /* a texel in the battle's units (20.12 of a 64th): now, at its full size */
    int up;                /* how far over its place it is, texels, 20.12 */
    int grown;             /* its size now to its size at rest */
    int alpha;
    struct Spot at;        /* its place on the ground */
    int moved;             /* since the last frame, texels, 20.12 */
};
struct Tone { /* the ground at a slot, with the light on it: 0 to 31, red first */
    u8 color[3], top[3], shade[3], light[3];
    u32 same; /* the same ground, 4 texels a bit, from 64 left of the place */
};

extern struct Body bodies[WADE_SLOTS];
extern struct Edge *edges; /* WADE_SLOTS, there after WadeStart */

/* wade.c: the flat matrix, 16 times as large, of a sprite whose place is at `depth` (16 times the depth buffer's own,
 * 20.12): what lies at `z` before it gets that depth, and `tilt` more a half screen up. */
void FlatMatrix(int depth, int tilt, int z);
extern struct Flat { const u8 *work; int depth, z; } flats[14]; /* the sprites', this frame; work 0: the game's own */

/* wade.c: the picture is cut at the ground */
void WadeMeasure(struct Body *body, u32 clock);
int WadeStart(u16 heap); /* 0: no memory for it */
void WadeForget(void);
/* splash.c: what it does to the ground */
void SplashLoad(u32 archive, u32 member, u16 heap);
/* How far forward the parts of a sprite lie (512 bytes), or 0. */
const u8 *SplashLevels(int slot, const void *head, u32 species, u32 form);
void SplashStep(u32 frames, u32 clock);
void SplashDraw(int before, int flat, u32 clock);
void SplashForget(void);
void SplashOver(const struct Spot *at);
void SplashUnder(const struct Spot *at, const struct Flat *flat);
const struct Tone *ToneOf(int slot);
