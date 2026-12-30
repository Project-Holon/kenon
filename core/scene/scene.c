/* The places battles stand on, for a ROM: eidos's own scene code (src/, https://github.com/Project-Holon/eidos,
 * engine/world at 32052038, GPL-3.0) builds each one from the game's maps, and what the battle cameras see of it is
 * written for core/src/maprender/battle.rs.
 *
 *   scene_bake  the places of a list
 *   scene_plan  which place a battle gets, for core/scene/plan.txt */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include "bmap.h"
#include "bmap_place.h"
#include "bmap_spots.h"
#include "port.h"
#include "view.h"

#include <time.h>
extern int bmap_grass_ds, rock_coarse;

static void put(FILE *f, const void *p, size_t n) { fwrite(p, 1, n, f); }

static int pow2(int n) { int k = 8; while (k < n) k *= 2; return k; }

#define DOME_A 72       /* round, */
#define DOME_E 12       /* and up from the horizon, 3 degrees each */
#define DOME_R 150.0f

static void dome_at(const BmapScene *s, int a, int e, float o[5])
{
    const float az = a * 6.2831853f / DOME_A, el = asinf(-s->sky_tilt) + (e * 3.0f + 0.6f) * 0.01745329f, h = s->sky_h * s->place_k / (sinf(el) + s->sky_tilt);
    const float d[3] = { sinf(az) * cosf(el), sinf(el), -cosf(az) * cosf(el) };
    int k;
    float x, z;
    for (k = 0; k < 3; k++) o[k] = k_pose[0].eye[k] + d[k] * DOME_R;
    x = k_pose[0].eye[0] + d[0] * h; z = k_pose[0].eye[2] + d[2] * h;
    o[3] = s->sky_u[0] * x + s->sky_u[1] * z + s->sky_u[2]; o[4] = s->sky_v[0] * x + s->sky_v[1] * z + s->sky_v[2];
}

static unsigned color_of(const float c[4], unsigned cls);
/* The clouds, as pieces of a dome: those a camera sees.  Returns the triangles. */
static unsigned dome(const BmapScene *s, FILE *f, const unsigned char *skyseen, int tex)
{
    unsigned n = 0;
    int a, e, k, j;
    if (!s->sky_count || s->sky_tex < 0) return 0;
    for (a = 0; a < DOME_A; a++) for (e = 0; e < DOME_E; e++) if (skyseen[a * DOME_E + e]) {
        static const int k_at[6][2] = { {0,0}, {1,0}, {1,1}, {0,0}, {1,1}, {0,1} };
        const BmapTexture *t = &s->t[s->sky_tex];
        float base[2] = { 0, 0 };
        n += 2;
        if (f == NULL) continue;
        for (k = 0; k < 6; k++) {
            const unsigned char b[4] = { 31, 0, 0, 0 }; const float white[4] = { 255, 255, 255, 0 }; unsigned col;
            float o[5];
            dome_at(s, a + k_at[k][0], e + k_at[k][1], o);
            if (k == 0) for (j = 0; j < 2; j++) base[j] = floorf(o[3 + j]);
            o[3] = (o[3] - base[0]) * t->w; o[4] = (o[4] - base[1]) * t->h;
            if (k % 3 == 0) { put(f, &tex, 4); put(f, b, 4); }
            put(f, o, 20); col = color_of(white, 0); put(f, &col, 4);
        }
    }
    return n;
}

/* Where the camera sees past the map: the dome's pieces there. */
static void sky_note(const BmapScene *s, const Pose *p, const Shot *o, unsigned char *skyseen)
{
    float eye[3], R[3][3], f = o->h / 2.0f / tanf(13.0f * 0.01745329f);
    int i, k;
    camera(s, p, eye, R);
    for (i = 0; i < o->w * o->h; i++) if (o->id[i] == ~0u) {
        const float a = (i % o->w + 0.5f - o->w / 2.0f) / f, b = -(i / o->w + 0.5f - o->h / 2.0f) / f;
        float q[3], l, az, el;
        for (k = 0; k < 3; k++) q[k] = R[2][k] + a * R[0][k] + b * R[1][k];
        /* (the dome stands round the resting eye) */
        for (k = 0; k < 3; k++) q[k] = eye[k] - k_pose[0].eye[k] + q[k] * DOME_R;
        l = sqrtf(q[0] * q[0] + q[1] * q[1] + q[2] * q[2]);
        az = atan2f(q[0], -q[2]) / 6.2831853f * DOME_A; el = (asinf(q[1] / l) - asinf(-s->sky_tilt)) / 0.01745329f / 3.0f - 0.2f;
        if (el >= 0 && el < DOME_E) skyseen[((int)floorf(az) + DOME_A) % DOME_A * DOME_E + (int)el] = 1;
    }
}

/* And the pieces beside them: between two of the cameras the battle's looks a little past the edge of what hid them. */
static void sky_round(unsigned char *skyseen)
{
    static unsigned char was[DOME_A * DOME_E];
    int a, e, x, y;
    memcpy(was, skyseen, sizeof was);
    for (a = 0; a < DOME_A; a++) for (e = 0; e < DOME_E; e++) if (was[a * DOME_E + e])
        for (x = -1; x <= 1; x++) for (y = -1; y <= 1; y++) if (e + y >= 0 && e + y < DOME_E) skyseen[(a + x + DOME_A) % DOME_A * DOME_E + e + y] = 1;
}

/* What the battle's slots stand in, by season (core/rom/sunk.c), 4 bits a slot.  The slots are where bcam_sim_slot has
 * them, the foe's moved as the place says. */
static unsigned g_ground[4];
static const float k_slot[8][3] = {
    { 0.5f, 0.4f, 7.0f }, { 0.3f, 0.4f, -10.0f }, { -1.688f, 0.4f, 6.375f }, { 2.425f, 0.4f, -10.375f },
    { 2.5f, 0.4f, 7.625f }, { -2.2f, 0.4f, -11.562f }, { -4.0f, 0.4f, 7.0f }, { 4.5f, 0.4f, -12.0f },
};
static void grounds(const BmapScene *s)
{
    extern int sunk_ground_at(const struct BmapScene *s, const float place[3], float unit, int season);
    int i, q;
    for (q = 0; q < 4; q++) for (i = 0, g_ground[q] = 0; i < 8; i++) {
        const float at[3] = { k_slot[i][0], k_slot[i][1] + (i & 1 ? s->foe_dy : 0), k_slot[i][2] - (i & 1 ? s->foe_dz : 0) };
        g_ground[q] |= (unsigned)sunk_ground_at(s, at, i & 1 ? 0.069f : 0.033f, q) << (4 * i);   /* (a texel at the resting camera) */
    }
}

/* The place's row for the game's code (core/rom/kenon.h, struct RealMap). */
static void row(const BmapScene *s, const char *path, unsigned zone)
{
    const BmapIntro *in[2] = { &s->intro, &s->cam };
    char to[620];
    int o[32], i, k;
    FILE *f;
    o[0] = (int)(s->foe_dy * 4096); o[1] = (int)(s->foe_dz * 4096);
    for (i = 0; i < 2; i++) {
        const float zoom = in[i]->zoom > 0 ? in[i]->zoom : 1.0f, deg = 65536.0f / 360.0f;
        int *q = o + 2 + i * 6;
        q[0] = (int)((1 - 1 / zoom) * 4096); q[1] = (int)(in[i]->yaw * deg); q[2] = (int)(in[i]->lift * 4096);
        q[3] = (int)(in[i]->side * 4096); q[4] = (int)(in[i]->tilt * deg); q[5] = (int)(in[i]->aim * deg);
    }
    {
        const float *t[3] = { s->trainer_foe, s->trainer_own, s->trainer_ally };
        const float size[3] = { s->trainer_size, s->trainer_own_size, s->trainer_ally_size };
        for (i = 0; i < 3; i++) {
            for (k = 0; k < 3; k++) o[14 + i * 3 + k] = s->view_set ? (int)(t[i][k] * 4096) : 0;
            o[23 + i] = (int)((size[i] > 0 ? size[i] : 1) * 4096);
        }
        o[26] = s->has_ally;
        /* (the zones whose map is turned to the compass: eidos, sdk/field_sun.c, k_turned) */
        k = zone == 254 || zone == 302 ? 1 : zone == 249 ? 3 : 0;
        o[27] = s->outdoors ? ((int)lroundf(s->place_a * 32768.0f / 3.14159265f) - k * 0x4000) & 0xFFFF : -1;
        for (i = 0; i < 4; i++) o[28 + i] = (int)g_ground[i];
    }
    snprintf(to, sizeof to, "%s.row", path);
    if ((f = fopen(to, "wb")) != NULL) { put(f, o, sizeof o); fclose(f); }
}

#include "map/columns.h"
typedef struct { float p[5]; float c[4]; unsigned short cls; } Corner;
/* The colours a place's corners have, each in every light: a corner is written with its colour's number. */
static unsigned char (*g_col)[COLUMNS][3]; static unsigned g_ncol, g_col_room, g_odd;
static unsigned color_of(const float c[4], unsigned cls)
{
    static unsigned hash[65536]; unsigned char e[COLUMNS][3] = { { 0 } }; unsigned h = 2166136261u, i; int j, k;
    if (g_ncol == 0) memset(hash, 0, sizeof hash);
    for (j = 0; j < bmap_ncolumn; j++) for (k = 0; k < 3; k++) {
        const float now = cls ? bmap_class[cls][bmap_column_now][k] : 0, to = cls ? bmap_class[cls][j][k] : 0;
        float v = c[k];
        if (cls && now > 0) v = v * to / now; else if (cls) v = to;
        e[j][k] = (unsigned char)(v > 255 ? 255 : v + 0.5f);
        h = (h ^ e[j][k] >> 3) * 16777619u; e[j][k] &= 0xF8;
    }
    if (cls && c[0] > bmap_class[cls][bmap_column_now][0] + 1.0f) g_odd++;
    for (h &= 65535; hash[h]; h = (h + 1) & 65535) if (memcmp(g_col[hash[h] - 1], e, sizeof e) == 0) return hash[h] - 1;
    if (g_ncol == g_col_room) { g_col_room = g_col_room ? g_col_room * 2 : 256; g_col = realloc(g_col, g_col_room * sizeof *g_col); }
    i = g_ncol++; memcpy(g_col[i], e, sizeof e); hash[h] = i + 1;
    return i;
}
#include "thin.h"
static int g_thin = 1;

/* A triangle, its picture's coordinates moved by whole repeats to near 0; cut in four when it still repeats more
 * than the DS's numbers hold.  Returns how many were written. */
static unsigned piece(FILE *f, int tex, const unsigned char b[4], unsigned char move, const Corner in[3], const BmapTexture *t, int deep)
{
    Corner c[3];
    int k, a, far = 0;
    memcpy(c, in, sizeof c);
    for (a = 0; a < 2 && t != NULL; a++) if (a ? t->repeat_t : t->repeat_s) {
        const float size = (float)(a ? t->h : t->w) * ((a ? t->flip_t : t->flip_s) ? 2 : 1);
        float lo = c[0].p[3 + a], hi = lo, base;
        for (k = 1; k < 3; k++) { lo = fminf(lo, c[k].p[3 + a]); hi = fmaxf(hi, c[k].p[3 + a]); }
        base = floorf((lo + hi) / 2 / size) * size;
        for (k = 0; k < 3; k++) c[k].p[3 + a] -= base;
        far |= hi - lo > 1900.0f;
    }
    if (far && deep < 5) {
        static const int k_of[4][3] = { { 0, 3, 5 }, { 3, 1, 4 }, { 5, 4, 2 }, { 3, 4, 5 } };
        Corner q[6];
        unsigned n = 0;
        memcpy(q, c, sizeof c);
        for (k = 0; k < 3; k++) { q[3 + k].cls = c[k].cls; for (a = 0; a < 5; a++) q[3 + k].p[a] = (c[k].p[a] + c[(k + 1) % 3].p[a]) / 2; for (a = 0; a < 4; a++) q[3 + k].c[a] = (c[k].c[a] + c[(k + 1) % 3].c[a]) / 2; }
        for (k = 0; k < 4; k++) { const Corner w[3] = { q[k_of[k][0]], q[k_of[k][1]], q[k_of[k][2]] }; n += piece(f, tex, b, move, w, t, deep + 1); }
        return n;
    }
    { const unsigned char look[4] = { b[0], b[1], move, b[3] }; put(f, &tex, 4); put(f, look, 4); }
    for (k = 0; k < 3; k++) { const unsigned col = color_of(c[k].c, c[k].cls); put(f, c[k].p, 20); put(f, &col, 4); }
    return 1;
}

/* The triangles the file gets: those a camera sees, the meshes thinned. */
typedef struct { int tex; unsigned char b[4], move; Corner c[3]; } Kept;
/* What moves on a surface (eidos, bmap.h: BmapUvAnim, BmapPatAnim): the picture slides, or others take its place. */
static struct { unsigned uv, pat; int tex; } g_moves[255]; static int g_nmoves;
/* Each placed model brings its own copy of an animation: the first of its like. */
static unsigned first_uv(const BmapScene *s, unsigned uv)
{
    const BmapUvAnim *a, *b = &s->uva[uv - 1]; unsigned i, k;
    for (i = 1; i < uv; i++) {
        a = &s->uva[i - 1];
        if (a->frames != b->frames) continue;
        for (k = 0; k < a->frames * 6 && fabsf((a->m[k] - a->m[k % 6]) - (b->m[k] - b->m[k % 6])) < 1e-4f; k++) ;
        if (k == a->frames * 6) return i;
    }
    return uv;
}
static unsigned first_pat(const BmapScene *s, unsigned pat)
{
    const BmapPatAnim *b = &s->pat[pat - 1]; unsigned i;
    for (i = 1; i < pat; i++) if (s->pat[i - 1].frames == b->frames && s->pat[i - 1].rate == b->rate && !memcmp(s->pat[i - 1].tex, b->tex, b->frames * sizeof *b->tex)) return i;
    return pat;
}
static unsigned char move_of(const BmapScene *s, const BmapDraw *d)
{
    const unsigned uv = d->uvanim && d->uvanim <= s->nuva && s->uva[d->uvanim - 1].frames > 1 ? first_uv(s, d->uvanim) : 0;
    const unsigned pat = d->patanim && d->patanim <= s->npat && s->pat[d->patanim - 1].frames > 1 ? first_pat(s, d->patanim) : 0;
    const int tex = pat ? d->tex : -1;
    int i;
    if (!uv && !pat) return 0;
    for (i = 0; i < g_nmoves; i++) if (g_moves[i].uv == uv && g_moves[i].pat == pat && g_moves[i].tex == tex) return (unsigned char)(i + 1);
    if (g_nmoves == 255) return 0;
    g_moves[g_nmoves].uv = uv; g_moves[g_nmoves].pat = pat; g_moves[g_nmoves].tex = tex;
    return (unsigned char)++g_nmoves;
}
static Kept *g_list; static unsigned g_list_room;
static int far_pose(unsigned k);
/* A cave that is dark until Flash is used (eidos, sdk/battle_view.c, battle_dark, and the backdrop's shader): light
 * round the middle of the battle, and little beyond.  It is the place's second version, as the story has them, with
 * DARK_WORK in the event work's place (core/rom/realmap.c, Choose). */
#define DARK_WORK 0xFFFFu
#define DARK_LEAST 0.03f
static int g_dark;
static float ease(float a, float b, float x) { x = (x - a) / (b - a); x = x < 0 ? 0 : x > 1 ? 1 : x; return x * x * (3 - 2 * x); }
static float lit_at(const float p[3])
{
    const float z = p[2] + 1.5f;
    return DARK_LEAST + (1 - DARK_LEAST) * (1 - ease(6, 15, sqrtf(p[0] * p[0] + z * z))) * (1 - ease(1.2f, 4, p[1]));
}
/* The light over an edge against the line between its ends, the most it is off. */
static float bent(const float a[3], const float b[3])
{
    const float la = lit_at(a), lb = lit_at(b); float most = 0, m[3]; int i, k;
    for (i = 1; i < 8; i++) { for (k = 0; k < 3; k++) m[k] = a[k] + (b[k] - a[k]) * i / 8; most = fmaxf(most, fabsf(lit_at(m) - (la + (lb - la) * i / 8))); }
    return most;
}
/* The list in that light.  Edges it bends along are halved, whichever triangle they are met in, so neighbours still
 * meet: the longest first, and none of a triangle under a third of a unit (the most bent first cuts slivers without
 * end).  A leaf stays whole. */
static float tri_area(const float *a, const float *b, const float *c, int n);
static unsigned darkened(unsigned n)
{
    unsigned i, k, a;
    for (i = 0; i < n; i++) for (;;) {
        Kept *t = &g_list[i], *u; float most = 0; int at = -1; Corner m;
        if (!t->b[3] && tri_area(t->c[0].p, t->c[1].p, t->c[2].p, 3) > 0.3f) for (k = 0; k < 3; k++) {
            const float *p = t->c[k].p, *q = t->c[(k + 1) % 3].p, far = (p[0] - q[0]) * (p[0] - q[0]) + (p[1] - q[1]) * (p[1] - q[1]) + (p[2] - q[2]) * (p[2] - q[2]);
            if (far > most && bent(p, q) > 0.12f) { most = far; at = (int)k; }
        }
        if (at < 0) break;
        if (n == g_list_room) { g_list_room = n * 2; g_list = realloc(g_list, g_list_room * sizeof *g_list); t = &g_list[i]; }
        m = t->c[at];
        for (a = 0; a < 5; a++) m.p[a] = (t->c[at].p[a] + t->c[(at + 1) % 3].p[a]) / 2;
        for (a = 0; a < 4; a++) m.c[a] = (t->c[at].c[a] + t->c[(at + 1) % 3].c[a]) / 2;
        u = &g_list[n++]; *u = *t; t->c[(at + 1) % 3] = m; u->c[at] = m;
    }
    for (i = 0; i < n; i++) for (k = 0; k < 3; k++) { const float l = lit_at(g_list[i].c[k].p); for (a = 0; a < 3; a++) g_list[i].c[k].c[a] *= l; }
    return n;
}
/* The zone's effects (a/1/4/9 0, a zone and a mask at a time): the first is this darkness. */
static int dark_zone(unsigned zone)
{
    static unsigned short table[256]; static long n = -1; BwArcFile a; long i;
    if (n < 0) {
        n = 0;
        if (bw_arc_open(&a, "a/1/4/9") == 0) { i = bw_arc_member_size(&a, 0); if (i > 0 && i <= (long)sizeof table && bw_arc_read_member(&a, 0, table, sizeof table) == i) n = i / 4; bw_arc_close(&a); }
    }
    for (i = 0; i < n; i++) if (table[i * 2] == zone) return table[i * 2 + 1] & 1;
    return 0;
}
/* The faces the clearance takes for some cameras and leaves for others are switched by the game (core/rom/realmap.c,
 * Clearance): SIDE in b[1] marks them.  It takes a ball out of a wall, so a wall is pieces of SIDE_CELL a side here. */
#define SIDE 128
#define SIDE_FIRST 64           /* the first triangle of a piece */
#define SIDE_CELL 4.0f
static unsigned g_nsides; static unsigned char *g_sides;          /* by triangle of the scene; NULL: none */
static int in_one(const Kept *a, const Kept *b);
typedef struct { Corner c[24]; unsigned n; } Cell;
static Cell cell_cut(const Cell *p, const float dir[3], float at, int over)
{
    Cell o; unsigned i; int k; o.n = 0;
    for (i = 0; i < p->n; i++) {
        const Corner *u = &p->c[i], *v = &p->c[(i + 1) % p->n]; float a = -at, b = -at;
        for (k = 0; k < 3; k++) { a += u->p[k] * dir[k]; b += v->p[k] * dir[k]; }
        if (!over) { a = -a; b = -b; }
        if (a >= 0 && o.n < 24) o.c[o.n++] = *u;
        if (((a > 1e-4f && b < -1e-4f) || (a < -1e-4f && b > 1e-4f)) && o.n < 24) {
            const float g = a / (a - b); Corner m = *u;
            for (k = 0; k < 5; k++) m.p[k] = u->p[k] + (v->p[k] - u->p[k]) * g;
            for (k = 0; k < 4; k++) m.c[k] = u->c[k] + (v->c[k] - u->c[k]) * g;
            o.c[o.n++] = m;
        }
    }
    return o;
}
static unsigned put_cell(const Kept *of, const Cell *p, unsigned n)
{
    unsigned i; unsigned char first = SIDE_FIRST;
    for (i = 1; i + 1 < p->n; i++) {
        Kept *q; float u[3], v[3], a, b, c; int k;
        for (k = 0; k < 3; k++) { u[k] = p->c[i].p[k] - p->c[0].p[k]; v[k] = p->c[i + 1].p[k] - p->c[0].p[k]; }
        a = u[1] * v[2] - u[2] * v[1]; b = u[2] * v[0] - u[0] * v[2]; c = u[0] * v[1] - u[1] * v[0];
        if (a * a + b * b + c * c < 1e-6f) continue;
        if (n == g_list_room) { g_list_room = n * 2 + 64; g_list = realloc(g_list, g_list_room * sizeof *g_list); }
        q = &g_list[n++]; *q = *of; q->b[1] |= first; first = 0; q->c[0] = p->c[0]; q->c[1] = p->c[i]; q->c[2] = p->c[i + 1];
    }
    return n;
}
/* The corners of the flat piece two triangles make, in order; 0: none. */
static int whole(const Kept *a, const Kept *b, Cell *o)
{
    int i, j, k;
    if (!in_one(a, b)) return 0;
    for (i = 0; i < 3; i++) for (j = 0; j < 3; j++) {       /* the corner of `b` that `a` has not, between the two both have */
        const Corner *p = &a->c[i], *q = &a->c[(i + 1) % 3], *l = &b->c[j];
        if (memcmp(p->p, b->c[(j + 2) % 3].p, sizeof p->p) || memcmp(q->p, b->c[(j + 1) % 3].p, sizeof q->p)) continue;
        for (o->n = 0, k = 0; k < 3; k++) { o->c[o->n++] = a->c[(i + 1 + k) % 3]; }
        o->c[o->n++] = *l;
        return 1;
    }
    return 0;
}
static unsigned in_cells(unsigned from, unsigned n)
{
    unsigned i, k, m = n; unsigned char *done = calloc(n - from + 1u, 1);
    for (i = from; i < n; i++) if (!done[i - from]) {
        const Kept t = g_list[i]; Cell all; float up[3] = { 0, 1, 0 }, side[3], u[3], v[3], f[3], l, lo[2] = { 1e9f, 1e9f }, hi[2] = { -1e9f, -1e9f }; int a, b;
        for (k = 0; k < 3; k++) all.c[k] = t.c[k];
        all.n = 3;
        for (k = i + 1; k < n && k < i + 40; k++) if (!done[k - from] && whole(&t, &g_list[k], &all)) { done[k - from] = 1; break; }
        for (k = 0; k < 3; k++) { u[k] = t.c[1].p[k] - t.c[0].p[k]; v[k] = t.c[2].p[k] - t.c[0].p[k]; }
        f[0] = u[1] * v[2] - u[2] * v[1]; f[1] = u[2] * v[0] - u[0] * v[2]; f[2] = u[0] * v[1] - u[1] * v[0];
        l = sqrtf(f[0] * f[0] + f[2] * f[2]);
        if (l < 1e-6f) { side[0] = 1; side[1] = side[2] = 0; up[1] = 0; up[2] = 1; } else { side[0] = f[2] / l; side[1] = 0; side[2] = -f[0] / l; }
        for (k = 0; k < all.n; k++) for (a = 0; a < 2; a++) { const float *d = a ? up : side; const float w = all.c[k].p[0] * d[0] + all.c[k].p[1] * d[1] + all.c[k].p[2] * d[2]; lo[a] = fminf(lo[a], w); hi[a] = fmaxf(hi[a], w); }
        {   int cells[2]; for (a = 0; a < 2; a++) { cells[a] = (int)ceilf((hi[a] - lo[a]) / SIDE_CELL - 0.25f); if (cells[a] < 1) cells[a] = 1; if (cells[a] > 64) cells[a] = 64; }
            for (a = 0; a < cells[0]; a++) {
                Cell strip = all; const float wide = (hi[0] - lo[0]) / cells[0], high = (hi[1] - lo[1]) / cells[1];
                if (a > 0) strip = cell_cut(&strip, side, lo[0] + a * wide, 1);
                if (a + 1 < cells[0]) strip = cell_cut(&strip, side, lo[0] + (a + 1) * wide, 0);
                for (b = 0; b < cells[1]; b++) {
                    Cell one = strip;
                    if (b > 0) one = cell_cut(&one, up, lo[1] + b * high, 1);
                    if (b + 1 < cells[1]) one = cell_cut(&one, up, lo[1] + (b + 1) * high, 0);
                    m = put_cell(&t, &one, m);
                }
            } }
    }
    memmove(&g_list[from], &g_list[n], (m - n) * sizeof *g_list);
    free(done);
    return from + (m - n);
}
static float g_speck;       /* the last way to fit: no pieces under so many pixels for every camera */
static unsigned no_specks(const BmapScene *s, unsigned n);
static struct { float y; int by; } g_deep[1024]; static unsigned g_ndeep;       /* the heights to draw deeper (part_layers) */
static int deep_of(const Corner *c)
{
    unsigned i;
    for (i = 0; i < g_ndeep; i++) if (fabsf(c->p[1] - g_deep[i].y) < 0.003f && fabsf(c[1].p[1] - g_deep[i].y) < 0.003f && fabsf(c[2].p[1] - g_deep[i].y) < 0.003f) return g_deep[i].by;
    return 0;
}
static unsigned gather(const BmapScene *s, const unsigned char *seen, unsigned *was)
{
    static Corner *c; static unsigned room;
    float eyes[64][3], R[3][3], turn[3][3], eye[3]; int ne = 0; unsigned d, i, k, all = 0;
    unsigned char *done = calloc(s->nd + 1u, 1);
    *was = 0; camera(s, &k_pose[0], eye, R);
    for (k = 0; k < sizeof k_pose / sizeof k_pose[0]; k++) camera(s, &k_pose[k], eyes[ne++], turn);
    /* the draws of one look are one mesh: a model's parts and pieces meet there */
    for (d = 0; d < s->nd; d++) if (!done[d]) {
        const BmapDraw *dr = &s->d[d];
        const int tex = dr->tex >= 0 && s->t[dr->tex].rgba ? dr->tex : -1;
        const unsigned char b[4] = { dr->alpha, dr->billboard ? 0 : dr->cull, dr->translucent, dr->leafy };
        const unsigned char move = move_of(s, dr);
        const float *turned = dr->uvanim && dr->uvanim <= s->nuva && s->uva[dr->uvanim - 1].frames ? s->uva[dr->uvanim - 1].m : NULL;
        unsigned e, m; int side;
        for (side = 0; side < (g_sides ? 2 : 1); side++) {      /* (the faces to switch are a mesh of their own) */
        m = 0;
        for (e = d; e < s->nd; e++) { const BmapDraw *q = &s->d[e];
            if (done[e] > side || q->tex != dr->tex || move_of(s, q) != move || q->alpha != dr->alpha || (q->billboard ? 0 : q->cull) != b[1] || q->translucent != dr->translucent || q->leafy != dr->leafy || !!q->billboard != !!dr->billboard || (dr->translucent && e != d)) continue;
            done[e] = side ? 2 : g_sides ? 1 : 2;
            for (i = q->first; i < q->first + q->count; i += 3) if (seen[i / 3] && (g_sides && i / 3 < g_nsides && g_sides[i / 3]) == side) {
                if (m == room) { room = room ? room * 2 : 4096; c = realloc(c, room * 3 * sizeof *c); }
                for (k = 0; k < 3; k++) {
                    const BmapVertex *v = &s->v[i + k]; Corner *o = &c[m * 3 + k];
                    corner(s, q, (const float (*)[3])R, v, o->p);
                    o->p[3] = tex >= 0 ? v->u * s->t[q->tex].w : 0; o->p[4] = tex >= 0 ? v->v * s->t[q->tex].h : 0;
                    if (turned && tex >= 0) { o->p[3] = (turned[0] * v->u + turned[1] * v->v + turned[2]) * s->t[q->tex].w; o->p[4] = (turned[3] * v->u + turned[4] * v->v + turned[5]) * s->t[q->tex].h; }
                    for (int a = 0; a < 4; a++) o->c[a] = (&v->r)[a];
                    o->cls = v->cls < bmap_nclass ? v->cls : 0;
                }
                m++;
            }
        }
        *was += m;
        if (g_thin && m > 8 && !side && !dr->leafy && !dr->billboard) m = thin(c, m, (const float (*)[3])eyes, ne);
        if (all + m > g_list_room) { g_list_room = (all + m) * 2; g_list = realloc(g_list, g_list_room * sizeof *g_list); }
        for (i = 0; i < m; i++) { Kept *q = &g_list[all++]; q->tex = tex; q->move = move; memcpy(q->b, b, 4); memcpy(q->c, &c[i * 3], sizeof q->c); if (side) q->b[1] |= SIDE; if (!dr->billboard) q->b[0] |= (unsigned char)(deep_of(q->c) << 5); }
        if (side) all = in_cells(all - m, all);
        }
    }
    free(done);
    if (g_speck > 0) all = no_specks(s, all);
    return g_dark ? darkened(all) : all;
}
/* Which of the triangles of the list a camera holds, and how large a texel of each picture gets on it. */
static int list_held(const Kept *t, const float eye[3], const float R[3][3], float *near)
{
    const float ty = tanf(13.0f * 0.01745329f), tx = ty * 4 / 3; float e[3][3]; int out = 31, k, m;
    *near = 1e9f;
    for (k = 0; k < 3; k++) {
        for (m = 0; m < 3; m++) e[k][m] = (t->c[k].p[0] - eye[0]) * R[m][0] + (t->c[k].p[1] - eye[1]) * R[m][1] + (t->c[k].p[2] - eye[2]) * R[m][2];
        out &= (e[k][0] < -tx * e[k][2]) | (e[k][0] > tx * e[k][2]) << 1 | (e[k][1] < -ty * e[k][2]) << 2 | (e[k][1] > ty * e[k][2]) << 3 | (e[k][2] < 1) << 4;
        *near = fminf(*near, e[k][2]);
    }
    if (out) return 0;
    if (t->b[1] & 3) {
        const float v = e[0][0] * (e[1][1] * e[2][2] - e[1][2] * e[2][1]) - e[0][1] * (e[1][0] * e[2][2] - e[1][2] * e[2][0]) + e[0][2] * (e[1][0] * e[2][1] - e[1][1] * e[2][0]);
        if ((t->b[1] & 3) == 1 ? v < 0 : v > 0) return 0;
    }
    return 1;
}
static float tri_area(const float *a, const float *b, const float *c, int n)
{
    float p = 0, q = 0, r = 0; int k; for (k = 0; k < n; k++) { const float u = b[k] - a[k], v = c[k] - a[k]; p += u * u; q += v * v; r += u * v; }
    return sqrtf(fmaxf(p * q - r * r, 0)) / 2;
}
static unsigned no_specks(const BmapScene *s, unsigned n)
{
    unsigned k, i, m = 0; float *most = calloc(n + 1u, sizeof *most); const float f = 96 / tanf(13.0f * 0.01745329f);
    for (k = 0; k < sizeof k_pose / sizeof k_pose[0]; k++) {
        float eye[3], R[3][3], near, a; camera(s, &k_pose[k], eye, R);
        for (i = 0; i < n; i++) if (g_list[i].b[1] & SIDE) most[i] = 1e9f; else if (most[i] < g_speck && list_held(&g_list[i], eye, (const float (*)[3])R, &near)) {
            const Kept *t = &g_list[i]; float p[3][2]; int c;
            if (near < 1) { most[i] = 1e9f; continue; }
            for (c = 0; c < 3; c++) { float e[3]; int q; for (q = 0; q < 3; q++) e[q] = (t->c[c].p[0] - eye[0]) * R[q][0] + (t->c[c].p[1] - eye[1]) * R[q][1] + (t->c[c].p[2] - eye[2]) * R[q][2]; p[c][0] = e[0] / e[2] * f; p[c][1] = e[1] / e[2] * f; }
            a = tri_area(p[0], p[1], p[2], 2); most[i] = fmaxf(most[i], a);
        }
    }
    for (i = 0; i < n; i++) if (most[i] >= g_speck) g_list[m++] = g_list[i];
    free(most);
    return m;
}
/* The most screen pixels a texel of each picture covers. */
static void texel_sizes(const BmapScene *s, unsigned n, float *most)
{
    unsigned k, i;
    for (i = 0; i < s->nt; i++) most[i] = 0;
    for (k = 0; k < sizeof k_pose / sizeof k_pose[0]; k++) if (!far_pose(k)) {
        float eye[3], R[3][3]; camera(s, &k_pose[k], eye, R);
        for (i = 0; i < n; i++) if (g_list[i].tex >= 0) { const Kept *t = &g_list[i]; float near, a;
            if (!list_held(t, eye, (const float (*)[3])R, &near) || (a = tri_area(t->c[0].p + 3, t->c[1].p + 3, t->c[2].p + 3, 2)) < 1e-6f) continue;
            a = sqrtf(tri_area(t->c[0].p, t->c[1].p, t->c[2].p, 3) / a) * 96 / tanf(13.0f * 0.01745329f) / fmaxf(near, 16);
            most[t->tex] = fmaxf(most[t->tex], a); }
    }
}
static void stand(BmapScene *s, const BmapSpot *r, float px, float pz);
#include "place/place.h"
#include "season.h"
/* A fog for the ROM (core/rom/realmap.c, struct Haze), which makes the DS's table of it for each frame's camera.  eidos
 * has two measures (bmap_fog_at): from the player along the field camera's line of sight (place_fog), and for a weather
 * from the battle's camera too. */
static void haze(const BmapScene *s, FILE *f, const BmapHaze *z)
{
    const float span = z->span * s->place_k, one = 1 << 24, ca = cosf(s->place_a), sa = sinf(s->place_a), cp = cosf(z->pitch);
    const float vx = -cp * sinf(z->yaw), vy = -sinf(z->pitch), vz = -cp * cosf(z->yaw), ground = GROUND_Y - GROUND_LIFT;
    const float line[3] = { ca * vx - sa * vz, vy, sa * vx + ca * vz };
    const unsigned char head[4] = { (unsigned char)z->id };
    int out[8] = { 0 }, i;

    if (span > 0) {
        for (i = 0; i < 3; i++) out[i] = (int)(line[i] / span * one);
        out[3] = (int)((PLACE_SX * line[0] + ground * line[1] + PLACE_SZ * line[2] + z->past * s->place_k) / span * 4096);
        out[4] = (int)(z->start * s->place_k * 4096);
        out[5] = z->id ? (int)(one / span) : 0;
        out[6] = (int)(z->curve * 4096);
        out[7] = (int)(ground * 4096);
    }
    put(f, head, sizeof head); put(f, out, sizeof out); put(f, z->when, sizeof z->when);
}
/* What the cameras see, for kenon's model writer: "KBS1", textures, triangles in battle units (texture places in
 * texels). */
static unsigned joined(const BmapScene *s, unsigned n);
static void save(const BmapScene *s, const unsigned char *seen, const unsigned char *skyseen, const char *path)
{
    FILE *f = fopen(path, "wb");
    int *at = malloc((s->nt + 1u) * sizeof *at);
    unsigned d, i, k, nt = 0, n = 0;
    float eye[3], R[3][3];
    long count_at;
    float *most = calloc(s->nt + 1u, sizeof *most);

    g_nmoves = 0;
    texel_sizes(s, gather(s, seen, &i), most);
    camera(s, &k_pose[0], eye, R);
    for (i = 0; i < s->nt; i++) at[i] = -1;
    for (d = 0; d < s->nd; d++) for (i = s->d[d].first; i < s->d[d].first + s->d[d].count; i += 3) if (seen[i / 3]) {
        if (s->d[d].tex >= 0 && s->t[s->d[d].tex].rgba && at[s->d[d].tex] < 0) at[s->d[d].tex] = (int)nt++;
        if (s->d[d].patanim && s->d[d].patanim <= s->npat) { const BmapPatAnim *a = &s->pat[s->d[d].patanim - 1]; for (k = 0; k < a->frames; k++) if (a->tex[k] >= 0 && s->t[a->tex[k]].rgba && at[a->tex[k]] < 0) at[a->tex[k]] = (int)nt++; }
    }
    if (s->sky_count && s->sky_tex >= 0) nt++;
    { const int sky = s->sky_count && s->sky_tex >= 0 ? (int)nt - 1 : -1; put(f, "KBS8", 4); put(f, &sky, 4); } g_ncol = 0; g_odd = 0;
    put(f, &s->foe_dy, 4); put(f, &s->foe_dz, 4); put(f, &nt, 4);
    for (k = 0; k < nt; k++) for (i = 0; i < s->nt; i++) if (at[i] == (int)k) {
        const BmapTexture *t = &s->t[i];
        const int w = pow2(t->w), h = pow2(t->h), wh[2] = { w, h };
        const unsigned char b[4] = { t->repeat_s, t->repeat_t, t->flip_s, t->flip_t };
        unsigned char *px = calloc((size_t)w * h, 4), of[4];
        const unsigned char *year[4];
        int y, q, m, n_ = 0;
        year_of(s, i, year);
        for (q = 0; q < 4; q++) { for (m = 0; m < q && year[m] != year[q] && memcmp(year[m], year[q], (size_t)t->w * t->h * 4); m++) ; of[q] = m < q ? of[m] : (unsigned char)n_++; }
        put(f, wh, 8); put(f, b, 4); put(f, &most[i], 4); put(f, of, 4);     /* (the picture of each season, then the pictures) */
        for (q = 0; q < 4; q++) { for (m = 0; m < q && of[m] != of[q]; m++) ; if (m < q) continue;
            for (y = 0; y < t->h; y++) memcpy(px + y * w * 4, year[q] + y * t->w * 4, (size_t)t->w * 4);
            put(f, px, (size_t)w * h * 4); }
        free(px);
    }
    if (s->sky_count && s->sky_tex >= 0) {
        const BmapTexture *t = &s->t[s->sky_tex];
        const int wh[2] = { t->w, t->h };
        const unsigned char b[4] = { 1, 1, 0, 0 };
        put(f, wh, 8); put(f, b, 4); { const float all_ = 1e9f; put(f, &all_, 4); } put(f, "\0\0\0", 4);
        for (i = 0; i < (unsigned)(t->w * t->h); i++) {
            unsigned char q[4];
            memcpy(q, &t->rgba[i * 4], 3); q[3] = (unsigned char)(t->rgba[i * 4 + 3] * 26 / 31);      /* (over the zone's clear colour, by the light) */
            put(f, q, 4);
        }
    }
    /* what moves: frames of the slide (30 a second), of the pictures and their rate; the slide in widths and heights */
    put(f, &g_nmoves, 4);
    for (i = 0; i < (unsigned)g_nmoves; i++) {
        const BmapUvAnim *u = g_moves[i].uv ? &s->uva[g_moves[i].uv - 1] : NULL; const BmapPatAnim *p = g_moves[i].pat ? &s->pat[g_moves[i].pat - 1] : NULL;
        const unsigned head[3] = { u ? u->frames : 0, p ? p->frames : 0, p ? p->rate : 0 }; int turns = 0;
        put(f, head, sizeof head);
        for (k = 0; k < head[0]; k++) { const float *m = u->m + k * 6, by[2] = { m[2] - u->m[2], m[5] - u->m[5] }; put(f, by, 8); turns |= fabsf(m[0] - u->m[0]) + fabsf(m[1] - u->m[1]) + fabsf(m[3] - u->m[3]) + fabsf(m[4] - u->m[4]) > 1e-3f; }
        for (k = 0; k < head[1]; k++) { const int t = p->tex[k] >= 0 && at[p->tex[k]] >= 0 ? at[p->tex[k]] : g_moves[i].tex >= 0 ? at[g_moves[i].tex] : 0; put(f, &t, 4); }
        printf("moves %u slides %u%s pictures %u\n", i, head[0], turns ? " TURNS" : "", head[1]);
    }
    count_at = ftell(f); put(f, &n, 4);
    n = dome(s, f, skyseen, (int)nt - 1);
    {   unsigned was, now = joined(s, gather(s, seen, &was));
        for (i = 0; i < now; i++) { const int tex = g_list[i].tex; n += piece(f, tex >= 0 ? at[tex] : -1, g_list[i].b, g_list[i].move, g_list[i].c, tex >= 0 ? &s->t[tex] : NULL, 0); }
        printf("thinner %u to %u\n", was, now);
    }
    /* the lights: the column by season and half hour, each one's clear and cloud colours, the colours in each */
    put(f, &bmap_ncolumn, 4); put(f, bmap_when, sizeof bmap_when);
    if (g_dark) for (i = 0; i < (unsigned)bmap_ncolumn * 3; i++) { unsigned char *of[3] = { &bmap_column_clear[0][0], &bmap_column_cloud[0][0], &bmap_column_fog[0][0] }; for (k = 0; k < 3; k++) of[k][i] = (unsigned char)(of[k][i] * DARK_LEAST); }
    put(f, bmap_column_clear, bmap_ncolumn * 3); put(f, bmap_column_cloud, bmap_ncolumn * 3); put(f, bmap_column_fog, bmap_ncolumn * 3);
    {   /* the ground at the two sides of the battle: its light's colour, its tones by season (core/rom/splash.c) */
        extern int sunk_tone_at(const struct BmapScene *s, const float place[3], float unit, int season, float tone[3][3], float light[4], unsigned *cls, unsigned *same);
        unsigned char *had = malloc(s->nt * sizeof(unsigned char *) + 1u), tones[4][2][12] = { { { 0 } } }; unsigned number[2] = { 0, 0 }, same[4][2] = { { 0 } }; int q, side, k_;
        for (i = 0; i < s->nt; i++) ((unsigned char **)had)[i] = s->t[i].rgba;
        for (q = 0; q < 4; q++) {
            for (i = 0; i < s->nt; i++) if (((unsigned char **)had)[i]) { const unsigned char *year[4]; ((BmapScene *)s)->t[i].rgba = ((unsigned char **)had)[i]; if (strcmp(s->t[i].name, "ki03dx") && strcmp(s->t[i].name, "yamagrs01") && at[i] < 0) continue; year_of(s, i, year); ((BmapScene *)s)->t[i].rgba = (unsigned char *)year[q]; }
            for (side = 0; side < 2; side++) {
                const float place[3] = { k_slot[side][0], k_slot[side][1] + (side ? s->foe_dy : 0), k_slot[side][2] - (side ? s->foe_dz : 0) };
                float tone[3][3], light[4]; unsigned cls;
                sunk_tone_at(s, place, side ? 0.069f : 0.033f, q, tone, light, &cls, &same[q][side]);
                if (g_dark) for (k_ = 0; k_ < 3; k_++) light[k_] *= lit_at(place);
                if (q == 0) number[side] = color_of(light, cls);
                for (k_ = 0; k_ < 9; k_++) tones[q][side][k_] = (unsigned char)fminf(fmaxf(tone[k_ / 3][k_ % 3], 0) * 255 + 0.5f, 255);
            }
        }
        for (i = 0; i < s->nt; i++) ((BmapScene *)s)->t[i].rgba = ((unsigned char **)had)[i];
        free(had);
        put(f, number, sizeof number);
        for (q = 0; q < 4; q++) for (side = 0; side < 2; side++) { put(f, tones[q][side], 12); put(f, &same[q][side], 4); }
    }
    put(f, &bmap_nhaze, 4); for (i = 0; i < (unsigned)bmap_nhaze; i++) haze(s, f, &bmap_haze[i]);
    put(f, &g_ncol, 4); for (i = 0; i < g_ncol; i++) put(f, g_col[i], bmap_ncolumn * 3);
    printf("lights %d classes %d colours %u brighter %u\n", bmap_ncolumn, bmap_nclass, g_ncol, g_odd);
    fseek(f, count_at, SEEK_SET); put(f, &n, 4);
    fclose(f); free(at); free(most);
}

/* The trees and objects eidos leaves out whole, because a still camera stands in them: their triangles go. */
typedef struct { BmapVertex v[16]; unsigned n; } Patch;
/* The part of a patch where `at` holds: the side of a line on the ground, or of a place in the picture's width. */
static Patch patch_cut(const Patch *p, const float to[3], float past, int picture)
{
    Patch o; unsigned i; int k; o.n = 0;
    for (i = 0; i < p->n; i++) {
        const BmapVertex *u = &p->v[i], *v = &p->v[(i + 1) % p->n];
        const float a = (picture ? u->u * to[0] : u->x * to[0] + u->z * to[2]) - past, b = (picture ? v->u * to[0] : v->x * to[0] + v->z * to[2]) - past;
        if (a >= 0 && o.n < 16) o.v[o.n++] = *u;
        if (((a > 1e-4f && b < -1e-4f) || (a < -1e-4f && b > 1e-4f)) && o.n < 16) {
            const float g = a / (a - b); BmapVertex m = *u;
            m.x += (v->x - u->x) * g; m.y += (v->y - u->y) * g; m.z += (v->z - u->z) * g; m.u += (v->u - u->u) * g; m.v += (v->v - u->v) * g;
            for (k = 0; k < 3; k++) (&m.r)[k] = (unsigned char)((&u->r)[k] + ((&v->r)[k] - (&u->r)[k]) * g + 0.5f);
            o.v[o.n++] = m;
        }
    }
    if (o.n < 3) o.n = 0;
    return o;
}
static BmapVertex *g_more; static unsigned g_nmore, g_more_room;
static void patch_add(const Patch *p)
{
    unsigned i;
    for (i = 1; i + 1 < p->n; i++) {
        if (g_nmore + 3 > g_more_room) { g_more_room = g_more_room * 2 + 3072; g_more = realloc(g_more, g_more_room * sizeof *g_more); }
        g_more[g_nmore++] = p->v[0]; g_more[g_nmore++] = p->v[i]; g_more[g_nmore++] = p->v[i + 1];
    }
}
/* What stays of a tree's upright card: it goes by whole repeats of its picture (a forest's wall has a tree a repeat), each
 * by its nearest point (the shader's rule).  0: all of it. */
static int card_left(const BmapVertex *v, const float out[][4], unsigned n)
{
    float ab[3] = { v[1].x - v->x, v[1].y - v->y, v[1].z - v->z }, ac[3] = { v[2].x - v->x, v[2].y - v->y, v[2].z - v->z }, along[3], sd[2] = { 0, 0 }, sh = 0, lo, hi;
    const float su = v[1].u - v->u, tu = v[1].v - v->v, sv = v[2].u - v->u, tv = v[2].v - v->v, det = su * tv - sv * tu; int k, r, from, to, first = -1, any = 0, ok = 0; Patch all, keep;
    memcpy(all.v, v, 3 * sizeof *v); all.n = 3;
    if (fabsf(det) > 1e-9f) {
        for (k = 0; k < 3; k++) along[k] = (ab[k] * tv - ac[k] * tu) / det;
        if (sqrtf(along[0] * along[0] + along[1] * along[1] + along[2] * along[2]) < 200) { ok = 1; sh = 0.5f * sqrtf(along[0] * along[0] + along[2] * along[2]); if (sh > 1e-6f) { sd[0] = along[0] / (2 * sh); sd[1] = along[2] / (2 * sh); } }
    }
    lo = fminf(v->u, fminf(v[1].u, v[2].u)); hi = fmaxf(v->u, fmaxf(v[1].u, v[2].u));
    from = ok ? (int)floorf(lo + 1e-3f) : 0; to = ok ? (int)ceilf(hi - 1e-3f) : 1; if (to <= from) to = from + 1;
    if (to - from > 200) return 0;
    g_nmore = 0;
    for (r = from; r <= to; r++) {
        int gone = r == to; unsigned q;
        if (!gone) {
            const float g = ok ? r + 0.5f - v->u : 0; float c[2] = { (v->x + v[1].x + v[2].x) / 3, (v->z + v[1].z + v[2].z) / 3 };
            if (ok) {   /* the repeat's middle, on the card's line */
                const float m[2] = { v->x + along[0] * g, v->z + along[2] * g }; const float t = (c[0] - m[0]) * sd[0] + (c[1] - m[1]) * sd[1];
                c[0] -= t * sd[0]; c[1] -= t * sd[1];
            }
            for (q = 0; q < n && !gone; q++) if (out[q][3] < 0 && v->a == (unsigned char)(out[q][1] + 0.5f)) {
                const float rel[2] = { c[0] - out[q][0], c[1] - out[q][2] }, al = rel[0] * sd[0] + rel[1] * sd[1], x = fmaxf(fabsf(al) - sh, 0), y0 = rel[0] - al * sd[0], y1 = rel[1] - al * sd[1];
                gone = sqrtf(x * x + y0 * y0 + y1 * y1) < -out[q][3];
            }
            any |= gone;
        }
        if (gone && first >= 0) {       /* (the repeats before it stay, as one) */
            const float up[3] = { 1, 0, 0 }, down[3] = { -1, 0, 0 }; keep = all;
            if (first > from) keep = patch_cut(&keep, up, (float)first, 1);
            if (r < to) keep = patch_cut(&keep, down, (float)-r, 1);
            patch_add(&keep); first = -1;
        } else if (!gone && first < 0) first = r;
    }
    return any;
}
/* What stays of a tree's level faces, which go whole round each tree that is out (and of the forest's roof, a little wider
 * than the tree).  0: all of it. */
static int level_left(const BmapVertex *v, const float out[][4], unsigned n)
{
    unsigned q, i, j, lost = 0; int any = 0; static Patch now[4096], next[4096]; unsigned nn = 1, mm;
    memcpy(now[0].v, v, 3 * sizeof *v); now[0].n = 3;
    for (q = 0; q < n; q++) if (out[q][3] < 0 && (v->a == 255 || v->a == (unsigned char)(out[q][1] + 0.5f))) {
        const float r = v->a == 255 ? -out[q][3] + 1.5f : 40;
        for (i = mm = 0; i < nn; i++) {
            Patch in = now[i]; const unsigned was = mm;
            for (j = 0; j < 8 && in.n; j++) {
                const float t = j * 0.785398163f, to[3] = { cosf(t), 0, sinf(t) }, from[3] = { -to[0], 0, -to[2] }, past = to[0] * out[q][0] + to[2] * out[q][2] + r;
                const Patch o = patch_cut(&in, to, past, 0);
                if (o.n && mm < 4096) next[mm++] = o; else if (o.n) lost++;
                in = patch_cut(&in, from, -past, 0);
            }
            if (in.n) any = 1; else { mm = was; if (mm < 4096) next[mm++] = now[i]; else lost++; }      /* (untouched: as it was) */
        }
        memcpy(now, next, mm * sizeof *now); nn = mm;
    }
    if (lost) printf("%s\tleaves lost %u\n", g_name, lost);
    g_nmore = 0;
    if (any) for (i = 0; i < nn; i++) patch_add(&now[i]);
    return any;
}
static unsigned take_out(BmapScene *s)
{
    float out[26][4];
    const unsigned n = bmap_place_trees(s, out, 26u), nd = s->nd;
    unsigned d, i, k, gone = 0, first;

    for (d = 0; n && d < nd; d++) for (first = s->nv, i = s->d[d].first; i < s->d[d].first + s->d[d].count || (s->nv > first && i != ~0u); i += 3) {
        BmapVertex *v; float a[3], b[3], c[3]; int part;
        if (i >= s->d[d].first + s->d[d].count) {       /* the pieces that stay of its cut cards: a draw of their own */
            s->d = realloc(s->d, (s->nd + 1u) * sizeof *s->d); s->d[s->nd] = s->d[d]; s->d[s->nd].first = first; s->d[s->nd].count = s->nv - first; s->d[s->nd].leaf0 = s->d[s->nd].nleaf = 0; s->nd++;
            break;
        }
        v = &s->v[i];
        if (v->a == 0) continue;
        if (s->d[d].billboard) {
            for (k = 0; k < n; k++) {
                const float dx = s->d[d].pivot[0] - out[k][0], dz = s->d[d].pivot[2] - out[k][2];
                if (out[k][3] < 0 && v->a == (unsigned char)(out[k][1] + 0.5f) && sqrtf(dx * dx + dz * dz) < -out[k][3]) { v[1] = v[0]; v[2] = v[0]; gone++; break; }
            }
            continue;
        }
        for (k = 0; k < 3; k++) { a[k] = (&v[1].x)[k] - (&v->x)[k]; b[k] = (&v[2].x)[k] - (&v->x)[k]; }
        c[0] = a[1] * b[2] - a[2] * b[1]; c[1] = a[2] * b[0] - a[0] * b[2]; c[2] = a[0] * b[1] - a[1] * b[0];
        if (c[0] * c[0] + c[1] * c[1] + c[2] * c[2] < 1e-12f) continue;
        part = fabsf(c[1]) > 0.7f * sqrtf(c[0] * c[0] + c[1] * c[1] + c[2] * c[2]) || v->a == 255 ? level_left(v, (const float (*)[4])out, n) : card_left(v, (const float (*)[4])out, n);
        if (!part) continue;
        gone++; v[1] = v[0]; v[2] = v[0];
        if (g_nmore) { s->v = realloc(s->v, (s->nv + g_nmore) * sizeof *s->v); memcpy(&s->v[s->nv], g_more, g_nmore * sizeof *g_more); s->nv += g_nmore; }
    }
    return gone;
}

/* Level layers that lie over one another closer than the DS's depths tell apart (the sea's sheet 0.005 under the tiles of
 * the shallows) show through each other in stripes: the lower one goes down to LAYERS, with all that ends at its height.
 * The DS also draws a corner at a whole pixel, so where the corners of two layers differ, either can come out a pixel nearer.
 * The lower one of two within DEEP of each other is drawn that much deeper (core/src/nsbmd_write.rs, ShapeOut::deep), the
 * one under it twice as much. */
#define LAYERS 0.03f
#define DEEP 0.4f
#define LAYER_SAME 0.002f
typedef struct { float y, low[2], high[2]; const BmapVertex *v; } Level;
static int level_order(const void *a, const void *b)
{
    const float d = ((const Level *)b)->y - ((const Level *)a)->y;
    return (d > 0) - (d < 0);
}
static int in_level(const BmapVertex *v, float x, float z)
{
    int k, pos = 0, neg = 0;
    for (k = 0; k < 3; k++) {
        const BmapVertex *a = &v[k], *b = &v[(k + 1) % 3]; const float c = (b->x - a->x) * (z - a->z) - (b->z - a->z) * (x - a->x);
        pos |= c > -1e-4f; neg |= c < 1e-4f;
        if (c > -1e-4f && c < 1e-4f) return 0;
    }
    return !(pos && neg);
}
/* One lies over the other: a point well inside of either is in both. */
static int levels_meet(const Level *a, const Level *b)
{
    int s, i, k;
    for (k = 0; k < 2; k++) if (a->low[k] > b->high[k] - 0.01f || b->low[k] > a->high[k] - 0.01f) return 0;
    for (s = 0; s < 2; s++) {
        const BmapVertex *v = s ? b->v : a->v, *w = s ? a->v : b->v;
        for (i = 0; i < 4; i++) {
            const float p = i < 3 ? 0.9f : 1 / 3.0f, q = (1 - p) / 2; const BmapVertex *u = &v[i % 3], *m = &v[(i + 1) % 3], *n = &v[(i + 2) % 3];
            if (in_level(w, u->x * p + m->x * q + n->x * q, u->z * p + m->z * q + n->z * q)) return 1;
        }
    }
    return 0;
}
#define NEAR_BY 80      /* what the cameras see up close, in cells of 5 */
typedef struct { unsigned level, first; int next; } InCell;
static int cell_of(float v) { v = (v + NEAR_BY) / 5; return v < 0 ? 0 : v > NEAR_BY * 2 / 5 - 1 ? NEAR_BY * 2 / 5 - 1 : (int)v; }
static unsigned part_layers(BmapScene *s)
{
    static int at[NEAR_BY * 2 / 5][NEAR_BY * 2 / 5];    /* the levels done over each cell, the lowest first: one more than its number, or 0 */
    InCell *in = NULL; unsigned nin = 0, room = 0; float *over; unsigned char *more; int x, z, e;
    Level *l = malloc((s->nv / 3 + 1) * sizeof *l); float (*to)[2] = NULL; unsigned d, i, j, k, n = 0, nto = 0;

    for (d = 0; d < s->nd; d++) if (!s->d[d].billboard && s->d[d].alpha) for (i = s->d[d].first; i < s->d[d].first + s->d[d].count; i += 3) {
        const BmapVertex *v = &s->v[i]; Level *o = &l[n];
        const float low = fminf(v->y, fminf(v[1].y, v[2].y)), high = fmaxf(v->y, fmaxf(v[1].y, v[2].y));
        if (high - low > LAYER_SAME || fabsf((v[1].x - v->x) * (v[2].z - v->z) - (v[1].z - v->z) * (v[2].x - v->x)) < 1e-4f) continue;
        o->y = (v->y + v[1].y + v[2].y) / 3; o->v = v;
        o->low[0] = fminf(v->x, fminf(v[1].x, v[2].x)); o->high[0] = fmaxf(v->x, fmaxf(v[1].x, v[2].x));
        o->low[1] = fminf(v->z, fminf(v[1].z, v[2].z)); o->high[1] = fmaxf(v->z, fmaxf(v[1].z, v[2].z));
        n += o->low[0] < NEAR_BY && o->high[0] > -NEAR_BY && o->low[1] < NEAR_BY && o->high[1] > -NEAR_BY;
    }
    qsort(l, n, sizeof *l, level_order);
    g_ndeep = 0;
    memset(at, 0, sizeof at); over = malloc((n + 1) * sizeof *over); more = calloc(n + 1, 1);       /* (by a height's first level) */
    for (i = 0; i < n; i = j) {         /* a height at a time, from the top */
        float down = l[i].y; int deep = 0;
        for (j = i; j < n && l[i].y - l[j].y < LAYER_SAME; j++) {}
        for (k = i; k < j; k++) for (x = cell_of(l[k].low[0]); x <= cell_of(l[k].high[0]); x++) for (z = cell_of(l[k].low[1]); z <= cell_of(l[k].high[1]); z++)
            for (e = at[x][z]; e; e = in[e - 1].next) {
                const unsigned q = in[e - 1].level, g = in[e - 1].first;
                if (l[g].y - l[i].y > DEEP) break;
                if ((over[g] - LAYERS < down - 1e-5f || (deep < 3 && more[g] >= deep)) && levels_meet(&l[k], &l[q])) { down = fminf(down, over[g] - LAYERS); if (more[g] + 1 > deep) deep = more[g] < 2 ? more[g] + 1 : 3; }
            }
        over[i] = down; more[i] = (unsigned char)deep;
        for (k = i; k < j; k++) for (x = cell_of(l[k].low[0]); x <= cell_of(l[k].high[0]); x++) for (z = cell_of(l[k].low[1]); z <= cell_of(l[k].high[1]); z++) {
            if (nin == room) { room = room * 2 + 4096; in = realloc(in, room * sizeof *in); }
            in[nin].level = k; in[nin].first = i; in[nin].next = at[x][z]; at[x][z] = (int)++nin;
        }
        if (down < l[i].y - 1e-5f) { to = realloc(to, (nto + 1) * sizeof *to); to[nto][0] = l[i].y; to[nto++][1] = down; }
        if (deep && g_ndeep < sizeof g_deep / sizeof g_deep[0]) { g_deep[g_ndeep].y = down; g_deep[g_ndeep++].by = deep; }
    }
    for (i = 0; nto && i < s->nv; i++) for (k = 0; k < nto; k++) {
        const float by = s->v[i].y - to[k][0];
        if (by < 1e-4f && by > -LAYER_SAME) { s->v[i].y = to[k][1] + by; break; }
    }
    if (nto) { printf("%s\tlayers", g_name ? g_name : ""); for (k = 0; k < nto; k++) printf(" %.3f>%.3f", to[k][0], to[k][1]); printf("\n"); }
    free(l); free(to); free(in); free(over); free(more);
    return nto;
}

/* Fusion Flare's and Fusion Bolt's camera flies far back: 20 to the side and 30 behind. */
/* The height the player stands at, for the ground of a place where floors lie over one another (eidos,
 * tools/spot-editor/eidos_spots.c row_height): a trainer's own, a wild area's tile's. */
#include "bmap_npc.h"
#include "bmap_gimmick.h"
static BmapNpc *g_npc; static int g_nnpc; static unsigned g_npc_zone = ~0u;
static float settle_height(const BmapScene *s, unsigned zone, int gx, int gz, float y)
{
    BmapGimmickFloor fl[24]; float c[2 + 48], best = y; unsigned i, n = (unsigned)bmap_tile_planes(s, gx * 16.0f + 8.0f, gz * 16.0f + 8.0f, c); const unsigned nfl = bmap_gimmick_floors(zone, fl, 24);
    for (i = 0; i < nfl; i++) if (gx >= fl[i].tx && gx < fl[i].tx + fl[i].w && gz >= fl[i].tz && gz < fl[i].tz + fl[i].d) { c[n++] = fl[i].y[0]; c[n++] = fl[i].y[1]; }
    for (i = 0; i < n; i++) if (i == 0 || fabsf(c[i] - y) < fabsf(best - y)) best = c[i];
    return best;
}
static void stand(BmapScene *s, const BmapSpot *r, float px, float pz)
{
    int i, best = -1, bd = 8 * 8 + 1; float y;
    if (r->kind != 'T') { if (bmap_tile_height(s, px, pz, &y)) bmap_set_ref(s, y); else bmap_clear_ref(s); return; }
    if (g_npc_zone != r->zone) { bmap_npc_free(g_npc, g_nnpc); g_npc = NULL; g_nnpc = 0; if (bmap_npc_load(r->zone, &g_npc, &g_nnpc) != 0) { g_npc = NULL; g_nnpc = 0; } (void)bmap_npc_add_residents(r->zone, &g_npc, &g_nnpc); g_npc_zone = r->zone; }
    for (i = 0; i < g_nnpc && best < 0; i++) if (g_npc[i].is_trainer && !g_npc[i].resident && g_npc[i].gx == r->tx && g_npc[i].gz == r->tz) best = i;
    for (i = 0; i < g_nnpc && best < 0; i++) if ((!g_npc[i].resident || strstr(r->id, ".r") != NULL) && g_npc[i].gx == r->tx && g_npc[i].gz == r->tz) best = i;
    if (best < 0) for (i = 0; i < g_nnpc; i++) { const int dx = g_npc[i].gx - r->tx, dz = g_npc[i].gz - r->tz; if (!g_npc[i].resident && dx * dx + dz * dz < bd) { bd = dx * dx + dz * dz; best = i; } }
    if (best < 0) { bmap_clear_ref(s); return; }
    bmap_set_ref(s, g_npc[best].rail ? g_npc[best].y : settle_height(s, r->zone, g_npc[best].gx, g_npc[best].gz, g_npc[best].y));
}

static int far_pose(unsigned k) { return k == 29 || k == 33; }
#include "fit.h"
/* A triangle smaller than a pixel can miss every pixel's middle: those beside a seen one, on two of its corners and
 * turned to a camera, count as seen too, or the surface has holes. */
static unsigned spot_of(const BmapScene *s, const unsigned *hash, unsigned size, const BmapVertex *v)
{
    const int x = (int)lroundf(v->x * 2048), y = (int)lroundf(v->y * 2048), z = (int)lroundf(v->z * 2048);
    unsigned h = ((unsigned)x * 73856093u ^ (unsigned)y * 19349663u ^ (unsigned)z * 83492791u) & (size - 1);
    for (; hash[h] != ~0u; h = (h + 1) & (size - 1)) { const BmapVertex *w = &s->v[hash[h]]; if ((int)lroundf(w->x * 2048) == x && (int)lroundf(w->y * 2048) == y && (int)lroundf(w->z * 2048) == z) break; }
    return h;
}
static unsigned close_up(const BmapScene *s, unsigned char *seen)
{
    const unsigned nt = s->nv / 3u; unsigned size = 1, d, i, k, turn, got = 0, cams = sizeof k_pose / sizeof k_pose[0];
    unsigned *hash; unsigned char *all = malloc(nt + 1u), *in = calloc(nt + 1u, 1); float (*eyes)[3] = malloc(cams * sizeof *eyes), R[3][3];
    memset(all, 1, nt + 1u);
    for (k = 0; k < cams; k++) { camera(s, &k_pose[k], eyes[k], R); if (!far_pose(k)) held(s, &k_pose[k], all, in); }
    while (size < s->nv * 2) size *= 2;
    hash = malloc(size * sizeof *hash);
    for (turn = 0; turn < 5; turn++) {
        unsigned now = 0;
        memset(hash, 255, size * sizeof *hash);
        for (d = 0; d < s->nd; d++) if (!s->d[d].leafy && !s->d[d].billboard) for (i = s->d[d].first; i + 2 < s->d[d].first + s->d[d].count; i += 3) if (seen[i / 3] == 1) for (k = 0; k < 3; k++) { hash[spot_of(s, hash, size, &s->v[i + k])] = i + k; }
        for (d = 0; d < s->nd; d++) if (!s->d[d].leafy && !s->d[d].billboard) for (i = s->d[d].first; i + 2 < s->d[d].first + s->d[d].count; i += 3) if (!seen[i / 3] && in[i / 3]) {
            unsigned on = 0; float len = 0, near = 1e9f;
            for (k = 0; k < 3; k++) { const BmapVertex *a = &s->v[i + k]; on += hash[spot_of(s, hash, size, a)] != ~0u; }
            if (on < 2) continue;
            for (k = 0; k < cams; k++) { const BmapVertex *a = &s->v[i]; near = fminf(near, sqrtf((a->x - eyes[k][0]) * (a->x - eyes[k][0]) + (a->y - eyes[k][1]) * (a->y - eyes[k][1]) + (a->z - eyes[k][2]) * (a->z - eyes[k][2]))); }
            { const float g = 96 / tanf(13.0f * 0.01745329f) / near; len = tri_area(&s->v[i].x, &s->v[i + 1].x, &s->v[i + 2].x, 3) * g * g; }
            if (len < 12) { seen[i / 3] = 2; now++; }
        }
        for (i = 0; i < nt; i++) if (seen[i] == 2) seen[i] = 1;
        got += now;
        if (!now) break;
    }
    free(hash); free(all); free(in); free(eyes);
    return got;
}

/* The clearance of a camera, with your Pokemon and the foe there (the game's own takes every sprite of the moment). */
static Clear clear_of(const BmapScene *s, const Pose *p)
{
    Clear c; float R[3][3], own[3] = { 0.5f, 0.4f, 7.0f }, foe[3] = { 0.3f, 0.4f, -10.0f }, a = 0, b = 0; int k;
    camera(s, p, c.eye, R);
    bmap_battle_warp(foe, s->foe_dy, s->foe_dz); bmap_battle_warp(own, s->foe_dy, s->foe_dz);
    for (k = 0; k < 3; k++) { a += (own[k] - c.eye[k]) * (own[k] - c.eye[k]); b += (foe[k] - c.eye[k]) * (foe[k] - c.eye[k]); c.mid[k] = (own[k] + foe[k]) / 2; }
    c.r = 0.5f * sqrtf(fminf(a, b)); c.alone = 0.5f * sqrtf(b); c.steep = BMAP_STEEP(s);
    return c;
}

/* A row's scene, seen by the first `poses` battle cameras; its picture from the first, and what they see. */
static int leafy_at(const BmapScene *s, unsigned id)
{
    unsigned a = 0, b = s->nd;
    while (b - a > 1) { const unsigned m = (a + b) / 2; if (s->d[m].first / 3u <= id) a = m; else b = m; }
    return s->d[a].leafy;
}

static float g_px, g_pz;
static unsigned g_face;

extern int bmap_white, bmap_story;
extern unsigned bmap_story_work, bmap_story_value;
static unsigned g_work, g_value;   /* the story's (bmap_story_work) */
static int g_heavy;     /* a place no step made light enough for the DS */
static int one_at(int i, const char *dir, int season, int hour, int poses)
{
    const BmapSpot *r = bmap_spots_get(i);
    static BmapScene s;
    BmapPlaceSpec sp;
    char path[600];
    FILE *f;
    unsigned k, d, n[4] = { 0 }, all = 0, worst = 0, worstk = 0;
    int again;
    unsigned char *seen, *skyseen = calloc(DOME_A * DOME_E, 1);
    Shot o = shot_new(256, 192);
    const unsigned facing = g_name ? g_face : (unsigned)((double)r->pf * 65536.0 / 360.0 + 0.5) & 0xFFFFu;
    const float px = g_name ? g_px : r->px, pz = g_name ? g_pz : r->pz;

    memset(&s, 0, sizeof s);
    if (bmap_build(&s, r->zone, px, pz, season, hour, 0) != 0) { printf("%s\tno map\n", r->id); return -1; }
    stand(&s, r, px, pz);
    bmap_spots_spec(r, px, pz, facing, &sp);
    bmap_place_spec(&s, &sp);
    if (g_name) grounds(&s);
    g_nv0 = s.nv; g_swapped0 = bmap_swapped; g_seasonal0 = bmap_seasonal; g_work = bmap_story_work; g_value = bmap_story_value; if (g_name) g_shape0 = shape_of(&s);
    part_layers(&s);
    n[3] = 0; d = take_out(&s); if (d) printf("%s_%d\tleft out %u\n", r->id, r->view, d);
    seen = calloc(s.nv / 3u + 1u, 1); g_cleared = calloc(s.nv / 3u + 1u, 1);
    for (k = (unsigned)poses; k-- > 0;) {
        int x;
        { const Clear c = clear_of(&s, &k_pose[k]); g_clear = &c; shoot(&s, &k_pose[k], &o); g_clear = NULL; }
        { static unsigned mark[1000000]; static unsigned turn; unsigned n1 = 0, dd = 0; turn++;
          for (x = 0; x < o.w * o.h; x++) if (o.id[x] != ~0u && o.id[x] < 1000000u && mark[o.id[x]] != turn) { mark[o.id[x]] = turn; n1++; }
          if (n1 > worst) { worst = n1; worstk = k; } (void)dd; }
        if (far_pose(k)) {      /* the ground goes on there, the grass does not */
            for (x = 0; x < o.w * o.h; x++) { if (o.id[x] != ~0u && !leafy_at(&s, o.id[x])) seen[o.id[x]] = 1; if (g_under[x] != ~0u && !leafy_at(&s, g_under[x])) seen[g_under[x]] = 1; }
        } else
        for (x = 0; x < o.w * o.h; x++) { if (o.id[x] != ~0u) seen[o.id[x]] = 1; if (g_under[x] != ~0u) seen[g_under[x]] = 1; }
        sky_note(&s, &k_pose[k], &o, skyseen);
    }
    sky_round(skyseen);
    {   unsigned took = 0, both = 0; float area = 0;
        for (k = 0; k < s.nv / 3u; k++) if (g_cleared[k]) { took++; if (seen[k]) { both++; area += tri_area(&s.v[3 * k].x, &s.v[3 * k + 1].x, &s.v[3 * k + 2].x, 3); } }
        printf("%s\tclearance takes %u, %u of them seen elsewhere, %.0f units\n", g_name ? g_name : r->id, took, both, area);
        g_nsides = s.nv / 3u; free(g_sides); g_sides = NULL;
        for (k = 0; k < g_nsides; k++) { if (g_cleared[k] & 2) seen[k] = 1; g_cleared[k] = g_cleared[k] && seen[k]; if (g_cleared[k]) g_sides = g_cleared; }
        if (g_sides == NULL) free(g_cleared);
        g_cleared = NULL; }
    close_up(&s, seen);
    if (g_name) season_mark(&s, season);
    /* (a leaf's strip is drawn as one piece of four corners: both its halves) */
    for (d = 0; d < s.nd; d++) if (s.d[d].leafy) for (k = 0; k + 1 < s.d[d].count / 3u; k += 2) { unsigned char *q = seen + s.d[d].first / 3u + k; q[0] = q[1] = q[0] | q[1]; }
    for (d = 0; d < s.nd; d++) for (k = s.d[d].first / 3u; k < (s.d[d].first + s.d[d].count) / 3u; k++) if (seen[k]) { n[s.d[d].leafy ? 1 : s.d[d].grass ? 2 : s.d[d].painted ? 3 : 0]++; all++; }
    {   const unsigned cams = sizeof k_pose / sizeof k_pose[0]; unsigned p = 0, c = 0, at = 0, gone = 0, of = 0; float px = 0; unsigned char bad[FIT_POSES];
        for (k = 0; k < cams; k++) if (!far_pose(k)) { g_in[k] = calloc(s.nv / 3u + 1u, 1); held(&s, &k_pose[k], seen, g_in[k]); }
        /* bigger blocks in the rocks first, then small plants as cards and meshes that keep their shape less closely */
        static const float px_of[] = { THIN_FIRST, 1.5f, 1.5f, 2.5f, 4.0f, 4.0f, 4.0f, 4.0f }, plant_of[] = { 0, 0, 64, 64, 64, 1e9f, 0, 0 }, speck_of[] = { 0, 0, 0, 0, 0, 0, 2, 5 };
        unsigned try_; const unsigned tries = rock_coarse < 3 ? 2 : rock_coarse == 3 ? 4 : sizeof px_of / sizeof px_of[0];
        for (try_ = 0, again = 1; try_ < tries && again; try_++) {
            if (try_ == 0 || px_of[try_] != px_of[try_ - 1] || speck_of[try_] != speck_of[try_ - 1]) { g_thin_pixels = px_of[try_]; g_speck = speck_of[try_]; weigh(&s, cams, seen); }
            again = over(&s, cams, seen, &p, &c, &at, bad) != 0;
            if (again && plant_of[try_] > 0) { float big = 0; unsigned some = 0; gone += cards(&s, cams, &seen, &some, &big, plant_of[try_]); of += some; px = fmaxf(px, big); again = over(&s, cams, seen, &p, &c, &at, bad) != 0; }
        }
        if (again && rock_coarse == 4) { g_fit_most = 1; again = over(&s, cams, seen, &p, &c, &at, bad) != 0; g_fit_most = 0; if (!again) printf("%s\tnear the limit\n", g_name ? g_name : r->id); }
        if (!again || rock_coarse == 4) {
            printf("%s\tholds %u polygons %u corners (%u) blocks %d shape %.2f specks %.0f cards %u up to %.0f px%s\n", g_name ? g_name : r->id, p, c, at, rock_coarse, g_thin_pixels, g_speck, gone, px, again ? " OVER" : "");
            g_heavy |= again;
            again = 0;
        }
        for (k = 0; k < cams; k++) { free(g_in[k]); g_in[k] = NULL; } }
    if (again) { free(seen); free(skyseen); free(o.z); free(o.id); free(o.c); bmap_free(&s); return 1; }
    printf("%s_%d\tseen %u\tmap %u leaves %u tufts %u shade %u worst view %u (%u)\n", r->id, r->view, all, n[0], n[1], n[2], n[3], worst, worstk);
    snprintf(path, sizeof path, "%s/%s.kbs", dir, g_name);
    if (bmap_grass_ds) { const unsigned own = g_name ? season_all(&s, r, px, pz, facing) : 0; save(&s, seen, skyseen, path); row(&s, path, r->zone); g_own = own; }
    free(seen); free(skyseen); free(o.z); free(o.id); free(o.c);
    bmap_free(&s);
    return 0;
}
/* (bigger blocks in the rocks where the place is too heavy with the drawing's own) */
static int one(int i, const char *dir, int season, int hour, int poses)
{
    int r = 1;
    for (rock_coarse = 1; rock_coarse <= 4 && r == 1; rock_coarse++) r = one_at(i, dir, season, hour, poses);
    return r;
}

#define MAX_ASK 40000

/* What the game needs to choose a place, worked out for a whole area: which of the place's views (or of at most KEEP
 * of the spots eidos's search finds) a battle gets for the player's tile and facing.  Text, no game data:
 *   R id zone kind tx tz dir range trainer trainers x0 z0 x1 z1   the row, as bmap_spots_find reads it
 *   L x z w h step                                               the tiles the letters are for
 *   V row px pz facing                                           a view: the call that places it
 *   M letters                                                    for each tile, north west south east: the view */
#define KEEP 8
typedef struct { int row; float px, pz, o[4]; unsigned face; int used; } Answer;
static Answer g_answer[MAX_ASK];
static int g_asked[MAX_ASK], g_kept[MAX_ASK];

static float apart(const Answer *a, const Answer *b)
{
    float turn = fabsf(a->o[2] - b->o[2]);
    const float x = (a->o[0] - b->o[0]) / 16, z = (a->o[1] - b->o[1]) / 16;
    while (turn > 6.2831853f) turn -= 6.2831853f;
    if (turn > 3.14159265f) turn = 6.2831853f - turn;
    return a->row == b->row ? sqrtf(x * x + z * z) + 4 * turn : 1e6f;      /* 90 degrees count as six tiles */
}

static void plan(int i)
{
    const BmapSpot *r = bmap_spots_get(i);
    static BmapScene s;
    const int trainer = r->kind == 'T', views = bmap_spots_view_count(i);
    int x0, z0, x1, z1, w, h, step = 1, x, z, f, n = 0, asked = 0, k, a, kept = 0, search = 0, last[4] = { -1, -1, -1, -1 };
    for (k = 0; k < views; k++) search |= bmap_spots_get(bmap_spots_view_at(i, k))->mode != BMAP_SPOT_FIXED;
    if (trainer) { const int q = r->range > 0 ? r->range : 6; x0 = r->tx - q; x1 = r->tx + q; z0 = r->tz - q; z1 = r->tz + q; }
    else { x0 = r->rx0; x1 = r->rx1; z0 = r->rz0; z1 = r->rz1; }
    if (views == 1 && !search) { x1 = x0; z1 = z0; }
    while ((x1 - x0 + step) / step * ((z1 - z0 + step) / step) > (search ? 150 : 900)) step++;
    w = (x1 - x0 + step) / step; h = (z1 - z0 + step) / step;
    memset(&s, 0, sizeof s);
    if (search && bmap_build(&s, r->zone, r->px, r->pz, 0, 12, 0) != 0) { printf("X %s no map\n", r->id); return; }
    for (z = 0; z < h; z++) for (x = 0; x < w; x++) {
        const float px = (x0 + x * step + step / 2) * 16.0f + 8, pz = (z0 + z * step + step / 2) * 16.0f + 8;
        const int open = !search || bmap_tile(&s, px, pz) >= BMAP_TILE_WATER;
        for (f = 0; f < 4; f++, asked++) {
            Answer q;
            g_asked[asked] = -1;
            if (!open || (search && !trainer && !bmap_tile_encounter(&s, px, pz))) continue;
            memset(&q, 0, sizeof q);
            q.row = bmap_spots_pick_view(i, px, pz, (unsigned)f << 14); q.px = px; q.pz = pz; q.face = (unsigned)f << 14;
            {   const BmapSpot *o = bmap_spots_get(q.row);      /* a fixed place is laid out from where its player stands */
                if (o->mode == BMAP_SPOT_FIXED) { q.px = o->px; q.pz = o->pz; q.face = (unsigned)((double)o->pf * 65536.0 / 360.0 + 0.5) & 0xFFFFu; } }
            if (bmap_spots_get(q.row)->mode != BMAP_SPOT_FIXED) {
                BmapPlaceSpec sp;
                stand(&s, bmap_spots_get(q.row), px, pz);
                bmap_spots_spec(bmap_spots_get(q.row), px, pz, q.face, &sp);
                bmap_place_where(&s, &sp, q.o);
            }
            for (k = 0; k < n; k++) if (g_answer[k].row == q.row && fabsf(g_answer[k].o[0] - q.o[0]) < 1 && fabsf(g_answer[k].o[1] - q.o[1]) < 1 && fabsf(g_answer[k].o[2] - q.o[2]) < 0.02f) break;
            if (k == n) g_answer[n++] = q;
            g_answer[k].used++; g_asked[asked] = k;
        }
    }
    if (search) bmap_free(&s);
    if (n == 0) {       /* nowhere the player can stand was found: the row's own place */
        memset(&g_answer[0], 0, sizeof g_answer[0]);
        g_answer[0].row = i; g_answer[0].px = r->px; g_answer[0].pz = r->pz; g_answer[0].face = (unsigned)((double)r->pf * 65536.0 / 360.0 + 0.5) & 0xFFFFu; n = 1;
    }
    /* the spots that leave the player the least way from the one the search gives */
    { static float best[MAX_ASK]; const int most = search ? (KEEP > views ? KEEP : views) : n;
      for (k = 0; k < n; k++) best[k] = 2e6f;
      while (kept < n && kept < most) {
        int pick = -1; float gain = 0;
        for (a = 0; a < n; a++) { float g = 0; for (k = 0; k < n; k++) { const float d = apart(&g_answer[a], &g_answer[k]); if (d < best[k]) g += (best[k] - d) * g_answer[k].used; } if (g > gain) { gain = g; pick = a; } }
        if (pick < 0) break;
        for (k = 0; k < n; k++) best[k] = fminf(best[k], apart(&g_answer[pick], &g_answer[k]));
        g_kept[kept++] = pick;
      } }
    printf("R %s %u %c %d %d %d %d %d %d %d %d %d %d\n", r->id, r->zone, r->kind, r->tx, r->tz, r->dir, r->range, r->trainer_id, r->trainer_n, r->rx0, r->rz0, r->rx1, r->rz1);
    printf("L %d %d %d %d %d\n", x0, z0, w, h, step);
    for (k = 0; k < kept; k++) printf("V %d %.0f %.0f %u\n", g_answer[g_kept[k]].row, g_answer[g_kept[k]].px, g_answer[g_kept[k]].pz, g_answer[g_kept[k]].face);
    printf("M ");
    for (a = 0; a < asked; a++) {
        int to = -1; float d = 1e9f;
        if (g_asked[a] >= 0) { for (k = 0; k < kept; k++) { const float e = apart(&g_answer[g_kept[k]], &g_answer[g_asked[a]]); if (e < d) { d = e; to = k; } } last[a & 3] = to; }
        else to = last[a & 3] >= 0 ? last[a & 3] : 0;   /* no battle starts here: the tile before */
        putchar('A' + to);
    }
    printf("\n"); fflush(stdout);
}

/* A place over the year: one model with a set of pictures a season; a season that has other things there gets its own
 * (NAME.1 to NAME.3).  NAME.year: the model of each season.  A place the story changes has a second one, NAME~, and there
 * the event work and its value that say so. */
static void bake_year(int row_, const char *dir, int hour, int poses)
{
    char own[80], path[600]; const char *name = g_name; int q, of[4] = { 0 }; unsigned left, work; FILE *f;
    g_season0 = 0; g_seasons = 15; g_heavy = 0;
    if (one(row_, dir, 0, hour, poses) != 0) return;
    work = g_dark ? DARK_WORK : bmap_story ? g_work : 0;
    for (left = g_own; left; left = g_own) {
        for (q = 1; !(left >> q & 1); q++) ;
        for (int k = q; k < 4; k++) if (left >> k & 1) of[k] = q;
        snprintf(own, sizeof own, "%s.%d", name, q); g_name = own; g_season0 = q; g_seasons = left; g_own = 0;
        if (one(row_, dir, q, hour, poses) != 0) break;
    }
    g_name = name; snprintf(path, sizeof path, "%s/%s.year", dir, name);
    if ((f = fopen(path, "w")) != NULL) { fprintf(f, g_heavy ? "heavy\n" : "%d %d %d %d %u %u\n", of[0], of[1], of[2], of[3], work, work ? g_value : 0); fclose(f); }
}

/* The places of `list` (lines "name row x z facing", facing in 65536ths of a turn) into the folder `dir`: NAME.kbs,
 * NAME.kbs.row, NAME.year, and reads.txt, the files of the game that went into them (host.c). */
/* The sheet of the battles' water, snow and sand (core/rom/splash.c, struct Sheet): the field's own pictures, 128x64
 * with sixteen colours, the puffs and crumbs in greys. */
#include "src/engine/world/sunk/sunk.h"
static int splash(const char *path)
{
    static const unsigned char place[18][2] = { { 32, 0 }, { 48, 0 }, { 64, 0 }, { 80, 0 }, { 0, 32 }, { 32, 32 }, { 64, 32 }, { 96, 32 }, { 0, 0 },
        { 32, 16 }, { 48, 16 }, { 64, 16 }, { 80, 16 }, { 96, 0 }, { 104, 0 }, { 112, 0 }, { 120, 0 }, { 120, 8 } };
    static unsigned char sheet[64][64], ends[16]; unsigned short colors[2][16] = { { 0 } }; int n = 1, i, k, x, y, w, h, c; FILE *f;
    for (i = 0; i < 16; i++) colors[1][i] = (unsigned short)((i * 31 + 7) / 15 * 0x421);
    for (i = 0; i < 18; i++) {
        const int grey = i >= 9 && i < 17; const unsigned char *p = i == 17 ? sunk_pic(2, &w, &h) : sunk_pic(i, &w, &h), *line = NULL;
        if (p == NULL) return 1;
        if (i == 17) { for (y = 0; y < h && !line; y++) if (p[4 * (y * w + w / 2) + 3] >= 128) line = p + 4 * (y * w + w / 2); if (!line) return 1; }
        for (y = 0; y < (i > 15 ? 8 : h); y++) for (x = 0; x < (i > 15 ? 8 : w); x++) {
            const unsigned char *q = i == 16 ? p : i == 17 ? line : p + 4 * (y * w + x);
            if (q[3] < 128) continue;
            if (grey) c = q[0] * 15 / 255 ? q[0] * 15 / 255 : 1;
            else {
                const unsigned short v = (unsigned short)(q[0] >> 3 | q[1] >> 3 << 5 | q[2] >> 3 << 10); int best = 1, bd = 1 << 30;
                for (c = 1; c < n && colors[0][c] != v; c++) ;
                if (c == n && n < 16) colors[0][n++] = v;
                else if (c == n) { for (k = 1; k < 16; k++) { const int a = colors[0][k], r = (a & 31) - (v & 31), g = (a >> 5 & 31) - (v >> 5 & 31), b = (a >> 10) - (v >> 10), d = r * r + g * g + b * b; if (d < bd) { bd = d; best = k; } } c = best; }
            }
            { const int X = place[i][0] + x, Y = place[i][1] + y; if (X < 128 && Y < 64) sheet[Y][X / 2] |= (unsigned char)(c << (X & 1) * 4); }
        }
        if (i >= 4 && i < 7) for (k = 0; k < 2; k++) {
            unsigned char *e = &ends[(i - 4) * 4 + k * 2]; e[0] = 32; e[1] = 0;
            for (y = k ? 24 : 16; y < 30; y++) for (x = 0; x < w; x++) if (p[4 * (y * w + x) + 3] >= 128) { if (x < e[0]) e[0] = (unsigned char)x; if (x + 1 > e[1]) e[1] = (unsigned char)(x + 1); }
        }
    }
    if ((f = fopen(path, "wb")) == NULL) return 1;
    put(f, colors, sizeof colors); put(f, ends, sizeof ends); put(f, sheet, sizeof sheet); fclose(f);
    printf("splash colours %d\n", n);
    return 0;
}

int scene_bake(const char *root, const char *dir, const char *list)
{
    extern int scene_reads(const char *path);
    static char name[64];
    char path[600];
    FILE *f = fopen(list, "r");
    int row_, hour = 12;

    if (f == NULL || fscanf(f, "white %d", &bmap_white) != 1) return 1;
    { const char *h = getenv("KENON_BAKE_HOUR"); if (h) hour = atoi(h); }   /* (tests: a place is the same made at any hour) */
    bw_set_data_root(root);
    bmap_grass_ds = 2; bmap_columns_on = 1;
    bmap_spots_count();
    g_name = name;
    while (fscanf(f, "%63s %d %f %f %u", name, &row_, &g_px, &g_pz, &g_face) == 5) {
        g_work = 0; bake_year(row_, dir, hour, sizeof k_pose / sizeof k_pose[0]);
        if (g_work) { bmap_story = 1; strcat(name, "~"); bake_year(row_, dir, hour, sizeof k_pose / sizeof k_pose[0]); bmap_story = 0; }
        else if (dark_zone(bmap_spots_get(row_)->zone)) { g_dark = 1; strcat(name, "~"); bake_year(row_, dir, hour, sizeof k_pose / sizeof k_pose[0]); g_dark = 0; }
    }
    fclose(f);
    snprintf(path, sizeof path, "%s/splash.bin", dir);
    if (splash(path) != 0) return 1;
    snprintf(path, sizeof path, "%s/reads.txt", dir);
    return scene_reads(path) != 0;
}

/* Every `parts`th area from `part` on, to the standard output. */
int scene_plan(const char *root, int part, int parts)
{
    int i, n = 0;

    bw_set_data_root(root);
    for (i = 0; i < bmap_spots_count(); i++) if (bmap_spots_get(i)->view == 0 && n++ % parts == part) plan(i);
    return 0;
}
