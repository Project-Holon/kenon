/* A place within what the DS draws at once: 2,048 polygons and 6,144 corners a picture, the sprites and the effects
 * included.  In a place over it the plants of tall grass that look smallest are each one card, a picture of the plant. */
#define FIT_POLYGONS 1700u
#define FIT_CORNERS 5000u       /* (in play the sprites take up to 1,000 and the heaviest effects 200 more) */
#define FIT_POLYGONS_MOST 1800u /* a place that cannot get down to that is still shown up to here: the heaviest effects lack parts */
#define FIT_CORNERS_MOST 5300u
static int g_fit_most;
#define FIT_POSES 64
static unsigned char *g_in[FIT_POSES];                          /* what each camera holds, by triangle */

static int paired(const BmapScene *s, const BmapDraw *dr, unsigned k)   /* are triangles k and k+1 one flat piece of four corners? */
{
    const BmapVertex *a = &s->v[k * 3], *b = a + 3; unsigned i, j, same = 0;
    if (dr->leafy) return 1;
    for (i = 0; i < 3; i++) for (j = 0; j < 3; j++) if (a[i].x == b[j].x && a[i].y == b[j].y && a[i].z == b[j].z && a[i].u == b[j].u && a[i].v == b[j].v) { same++; break; }
    if (same != 2) return 0;
    {   float n[2][3], d = 0, l = 0, m = 0;
        for (i = 0; i < 2; i++) { const BmapVertex *v = a + 3 * i; const float p[3] = { v[1].x - v->x, v[1].y - v->y, v[1].z - v->z }, q[3] = { v[2].x - v->x, v[2].y - v->y, v[2].z - v->z };
            n[i][0] = p[1] * q[2] - p[2] * q[1]; n[i][1] = p[2] * q[0] - p[0] * q[2]; n[i][2] = p[0] * q[1] - p[1] * q[0]; }
        for (i = 0; i < 3; i++) { d += n[0][i] * n[1][i]; l += n[0][i] * n[0][i]; m += n[1][i] * n[1][i]; }
        return d > 0.999f * sqrtf(l * m); }
}
/* The next piece from triangle k on: 1 or 2 triangles. */
#define PIECES(d, k, two) for (d = 0; d < s->nd; d++) for (k = s->d[d].first / 3u; k < (s->d[d].first + s->d[d].count) / 3u && ((two = k + 1 < (s->d[d].first + s->d[d].count) / 3u && paired(s, &s->d[d], k)), 1); k += 1 + two)

static unsigned g_less[FIT_POSES][2];           /* what thinning the meshes takes off each camera */
static void load(const BmapScene *s, unsigned cam, const unsigned char *seen, unsigned *polygons, unsigned *corners)
{
    unsigned d, k, two; const unsigned char *in = g_in[cam];
    *polygons = *corners = 0;
    PIECES(d, k, two) { const int a = seen[k] && in[k], b = two && seen[k + 1] && in[k + 1]; if (a || b) { ++*polygons; *corners += a && b ? 4 : 3; } }
    *polygons -= g_less[cam][0]; *corners -= g_less[cam][1];
}
static int in_one(const Kept *a, const Kept *b)     /* one flat piece of four corners? */
{
    unsigned i, j, same = 0; float n[2][3], d = 0, l = 0, m = 0;
    if (a->tex != b->tex || a->move != b->move || a->b[0] != b->b[0] || (a->b[1] & ~SIDE_FIRST) != b->b[1] || memcmp(a->b + 2, b->b + 2, 2) != 0) return 0;   /* (`b` starts no piece of its own) */
    for (i = 0; i < 3; i++) for (j = 0; j < 3; j++) if (memcmp(a->c[i].p, b->c[j].p, sizeof a->c[i].p) == 0 && memcmp(a->c[i].c, b->c[j].c, sizeof a->c[i].c) == 0 && a->c[i].cls == b->c[j].cls) { same++; break; }
    if (same != 2) return 0;
    if (a->b[3]) return 1;
    for (i = 0; i < 2; i++) { const Corner *v = i ? b->c : a->c; const float p[3] = { v[1].p[0] - v->p[0], v[1].p[1] - v->p[1], v[1].p[2] - v->p[2] }, q[3] = { v[2].p[0] - v->p[0], v[2].p[1] - v->p[1], v[2].p[2] - v->p[2] };
        n[i][0] = p[1] * q[2] - p[2] * q[1]; n[i][1] = p[2] * q[0] - p[0] * q[2]; n[i][2] = p[0] * q[1] - p[1] * q[0]; }
    for (i = 0; i < 3; i++) { d += n[0][i] * n[1][i]; l += n[0][i] * n[0][i]; m += n[1][i] * n[1][i]; }
    return d > 0.999f * sqrtf(l * m);
}
/* What each camera holds of the meshes as the file gets them, against the scene's own triangles. */
static unsigned cut_of(const Kept *t, const float eye[3], const float R[3][3])
{
    float e[3][3]; int k, m; unsigned n;
    for (k = 0; k < 3; k++) for (m = 0; m < 3; m++) e[k][m] = (t->c[k].p[0] - eye[0]) * R[m][0] + (t->c[k].p[1] - eye[1]) * R[m][1] + (t->c[k].p[2] - eye[2]) * R[m][2];
    n = cut_corners((const float (*)[3])e);
    return n < 3 ? 3 : n;
}
static void weigh(const BmapScene *s, unsigned cams, const unsigned char *seen)
{
    unsigned was, k, i, j; const unsigned n = gather(s, seen, &was); int *with = malloc((n + 1u) * sizeof *with);
    for (i = 0; i < n; i++) with[i] = -1;
    for (i = 0; i < n; i++) if (with[i] < 0) for (j = i + 1; j < n && j < i + 400 && g_list[j].tex == g_list[i].tex; j++) if (with[j] < 0 && in_one(&g_list[i], &g_list[j])) { with[i] = (int)j; with[j] = (int)i; break; }
    for (k = 0; k < cams; k++) if (g_in[k]) {
        float eye[3], R[3][3], z; unsigned p = 0, c = 0, raw[2]; camera(s, &k_pose[k], eye, R);
        g_less[k][0] = g_less[k][1] = 0; load(s, k, seen, &raw[0], &raw[1]);
        for (i = 0; i < n; i++) if (list_held(&g_list[i], eye, (const float (*)[3])R, &z)) {
            const int o = with[i], both = o >= 0 && list_held(&g_list[o], eye, (const float (*)[3])R, &z);
            if (both && (unsigned)o < i) continue;
            p++; c += cut_of(&g_list[i], eye, (const float (*)[3])R) + (both ? cut_of(&g_list[o], eye, (const float (*)[3])R) - 2 : 0);
        }
        g_less[k][0] = raw[0] - p; g_less[k][1] = raw[1] - c;
    }
    free(with);
}
/* The DS draws a corner at a whole pixel, so a side that another's corner lies on opens by a pixel there.  Those sides get
 * the corner too, those that look longest first, as many as the place's load allows. */
#define JOIN_NEAR 0.02f
typedef struct { float p[3]; } Point;
static int by_x(const void *a, const void *b) { const float x = ((const Point *)a)->p[0], y = ((const Point *)b)->p[0]; return x < y ? -1 : x > y; }
static int point_on(const Point *all, unsigned n, const float *a, const float *b, float *q)     /* the first corner on a side, or -1 */
{
    const float lo = fminf(a[0], b[0]) - JOIN_NEAR, hi = fmaxf(a[0], b[0]) + JOIN_NEAR; float d[3], l = 0; unsigned x = 0, y = n; int k;
    for (k = 0; k < 3; k++) { d[k] = b[k] - a[k]; l += d[k] * d[k]; }
    if (l < 16 * JOIN_NEAR * JOIN_NEAR) return -1;
    while (x < y) { const unsigned m = (x + y) / 2; if (all[m].p[0] < lo) x = m + 1; else y = m; }
    for (; x < n && all[x].p[0] <= hi; x++) {
        const float *p = all[x].p; float t = 0, r = 0;
        if (p[1] < fminf(a[1], b[1]) - JOIN_NEAR || p[1] > fmaxf(a[1], b[1]) + JOIN_NEAR || p[2] < fminf(a[2], b[2]) - JOIN_NEAR || p[2] > fmaxf(a[2], b[2]) + JOIN_NEAR) continue;
        for (k = 0; k < 3; k++) t += (p[k] - a[k]) * d[k];
        t /= l; if (t * t * l < 4 * JOIN_NEAR * JOIN_NEAR || (1 - t) * (1 - t) * l < 4 * JOIN_NEAR * JOIN_NEAR || t < 0 || t > 1) continue;
        for (k = 0; k < 3; k++) r += (a[k] + t * d[k] - p[k]) * (a[k] + t * d[k] - p[k]);
        if (r < JOIN_NEAR * JOIN_NEAR) { *q = t; return (int)x; }
    }
    return -1;
}
static float side_pixels(const BmapScene *s, const Kept *t)     /* the triangle's longest side in any picture */
{
    float l = 0, most = 0; unsigned k; int i, j;
    for (i = 0; i < 3; i++) { float d = 0; for (j = 0; j < 3; j++) d += (t->c[i].p[j] - t->c[(i + 1) % 3].p[j]) * (t->c[i].p[j] - t->c[(i + 1) % 3].p[j]); l = fmaxf(l, sqrtf(d)); }
    for (k = 0; k < sizeof k_pose / sizeof k_pose[0]; k++) { float eye[3], R[3][3], near; camera(s, &k_pose[k], eye, R); if (list_held(t, eye, (const float (*)[3])R, &near)) most = fmaxf(most, l * 96 / tanf(13.0f * 0.01745329f) / fmaxf(near, 1)); }
    return most;
}
static float dist(const float *a, const float *b) { return sqrtf((a[0] - b[0]) * (a[0] - b[0]) + (a[1] - b[1]) * (a[1] - b[1]) + (a[2] - b[2]) * (a[2] - b[2])); }
static Kept *g_join; static unsigned g_join_room;
static unsigned join_one(Kept t, const Point *all, unsigned n, unsigned out, int deep)
{
    int i, k, at; float q, longest = 0;
    for (i = 0; i < 3; i++) longest = fmaxf(longest, dist(t.c[i].p, t.c[(i + 1) % 3].p));
    if (n && 2 * tri_area(t.c[0].p, t.c[1].p, t.c[2].p, 3) < 4 * JOIN_NEAR * longest) deep = 99;      /* (a sliver: its corners are all on one line) */
    for (i = 0; i < 3 && deep < 12; i++) if ((at = point_on(all, n, t.c[i].p, t.c[(i + 1) % 3].p, &q)) >= 0) {
        Corner m = t.c[i]; const Corner *to = &t.c[(i + 1) % 3]; Kept a = t, b = t;
        for (k = 3; k < 5; k++) m.p[k] += (to->p[k] - m.p[k]) * q;
        for (k = 0; k < 4; k++) m.c[k] += (to->c[k] - m.c[k]) * q;
        memcpy(m.p, all[at].p, sizeof all[at].p);
        a.c[(i + 1) % 3] = m; b.c[i] = m; b.b[1] &= ~SIDE_FIRST;
        out = join_one(a, all, n, out, deep + 1);
        return join_one(b, all, n, out, deep + 1);
    }
    if (out == g_join_room) { g_join_room = out * 2 + 1024; g_join = realloc(g_join, g_join_room * sizeof *g_join); }
    g_join[out++] = t;
    return out;
}
/* Behind each triangle the one it makes a piece of four corners with, turned as the writer wants them (core/src/nsbmd_write.rs,
 * quad: a0 a1 a2, a0 a2 b2). */
static void mated(unsigned n)
{
    unsigned i, j, m = 0; unsigned char *done = calloc(n + 1u, 1);
    if (n + 1u > g_join_room) { g_join_room = n + 1024; g_join = realloc(g_join, g_join_room * sizeof *g_join); }
    for (i = 0; i < n; i++) if (!done[i]) {
        Kept a = g_list[i]; int x, y, k, got = 0;
        done[i] = 1;
        for (j = i + 1; j < n && j < i + 400 && !got && g_list[j].tex == a.tex; j++) if (!done[j] && in_one(&a, &g_list[j])) {
            Kept b = g_list[j];
            for (x = 0; x < 3 && !got; x++) for (y = 0; y < 3 && !got; y++) if (!memcmp(a.c[x].p, b.c[y].p, sizeof a.c[x].p) && !memcmp(a.c[(x + 2) % 3].p, b.c[(y + 1) % 3].p, sizeof a.c[x].p)) {
                Kept p = a, q = b; for (k = 0; k < 3; k++) { p.c[k] = a.c[(x + k) % 3]; q.c[k] = b.c[(y + k) % 3]; }
                g_join[m++] = p; g_join[m++] = q; done[j] = 1; got = 1;
            }
        }
        if (!got) g_join[m++] = a;
    }
    memcpy(g_list, g_join, n * sizeof *g_list); free(done);
}
static int list_fits(const BmapScene *s, const Kept *l, unsigned n)
{
    unsigned k, i;
    for (k = 0; k < sizeof k_pose / sizeof k_pose[0]; k++) if (!far_pose(k)) {
        float eye[3], R[3][3], z; unsigned p = 0, c = 0; int before = 0; camera(s, &k_pose[k], eye, R);
        for (i = 0; i < n; i++) {
            const int in = list_held(&l[i], eye, (const float (*)[3])R, &z), one = in && before && in_one(&l[i - 1], &l[i]); unsigned m;
            if (!in) { before = 0; continue; }
            m = cut_of(&l[i], eye, (const float (*)[3])R);
            if (one) { c += m - 2; before = 0; } else { p++; c += m; before = 1; }
        }
        if (p > FIT_POLYGONS || c > FIT_CORNERS) return 0;
    }
    return 1;
}
static int longest_first(const void *a, const void *b) { const float x = *(const float *)a, y = *(const float *)b; return x > y ? -1 : x < y; }
static unsigned joined(const BmapScene *s, unsigned n)
{
    Point *all = malloc((n * 3u + 1u) * sizeof *all); float *px = malloc((n + 1u) * sizeof *px); float *order; unsigned i, k, m = 0, u = 0, out = n, to = 0, lo = 0, hi, best = 0, first = 1; float least = 0;
    mated(n);
    for (i = 0; i < n; i++) if (!g_list[i].b[3]) for (k = 0; k < 3; k++) memcpy(all[m++].p, g_list[i].c[k].p, sizeof all->p);
    qsort(all, m, sizeof *all, by_x);
    for (i = 0; i < m; i++) { for (k = u; k > 0 && all[k - 1].p[0] == all[i].p[0] && memcmp(&all[k - 1], &all[i], sizeof *all); k--) ; if (k == 0 || all[k - 1].p[0] != all[i].p[0]) all[u++] = all[i]; }
    for (i = 0; i < n; i++) { float q; px[i] = -1; if (g_list[i].b[3]) continue; for (k = 0; k < 3; k++) if (point_on(all, u, g_list[i].c[k].p, g_list[i].c[(k + 1) % 3].p, &q) >= 0) { px[i] = side_pixels(s, &g_list[i]); break; } }
    order = malloc((n + 1u) * sizeof *order);
    for (i = 0; i < n; i++) if (px[i] >= 0) order[to++] = px[i];
    qsort(order, to, sizeof *order, longest_first);
    for (hi = to; hi > 0 && lo < hi;) {      /* all of them, or the most that fit */
        const unsigned mid = first ? hi : (lo + hi + 1) / 2;
        for (i = out = 0; i < n; i++) out = join_one(g_list[i], all, px[i] >= order[mid - 1] ? u : 0, out, 0);
        first = 0;
        if (out < 21000 && list_fits(s, g_join, out)) { lo = mid; least = order[mid - 1]; } else hi = mid - 1;
    }
    best = lo; out = n;
    if (best) {
        for (i = out = 0; i < n; i++) out = join_one(g_list[i], all, px[i] >= least ? u : 0, out, 0);
        if (out > g_list_room) { g_list_room = out; g_list = realloc(g_list, out * sizeof *g_list); }
        memcpy(g_list, g_join, out * sizeof *g_list);
    }
    printf("joined %u triangles to %u, sides in %u of %u\n", n, out, best, to);
    free(order);
    free(all); free(px);
    return out;
}
/* The heaviest camera's load. */
static int over(const BmapScene *s, unsigned cams, const unsigned char *seen, unsigned *polygons, unsigned *corners, unsigned *at, unsigned char *bad)
{
    unsigned k, n = 0; *polygons = *corners = *at = 0;
    for (k = 0; k < cams; k++) { unsigned p, c; if (g_in[k] == NULL) continue; load(s, k, seen, &p, &c); bad[k] = p > (g_fit_most ? FIT_POLYGONS_MOST : FIT_POLYGONS) || c > (g_fit_most ? FIT_CORNERS_MOST : FIT_CORNERS); n += bad[k]; if (c > *corners) { *polygons = p; *corners = c; *at = k; } }
    return (int)n;
}

/* A plant of tall grass: its leaves, one after another in the scene's list. */
typedef struct { unsigned leaf, n; float size, col[3]; int out; } Plant;
static int plant_less(const void *a, const void *b) { const float x = ((const Plant *)a)->size, y = ((const Plant *)b)->size; return x < y ? -1 : x > y; }
#define CARD_KINDS 4
#define FINE 3

static Plant *plants(const BmapScene *s, unsigned cams, const unsigned char *seen, unsigned *count)
{
    Plant *p = calloc(s->n_leaf + 1u, sizeof *p); unsigned i, k, c, n = 0;
    for (i = 0; i < s->n_leaf; i = k) {
        const BmapLeaf *l = &s->leaf[i]; unsigned held_ = 0; float col[3] = { 0 }, w = 0;
        for (k = i; k < s->n_leaf && s->leaf[k].heart[0] == l->heart[0] && s->leaf[k].heart[1] == l->heart[1]; k++) {
            unsigned t; for (t = s->leaf[k].first / 3u; t < (s->leaf[k].first + s->leaf[k].count) / 3u; t += 2) held_ += seen[t] || seen[t + 1];
            for (t = s->leaf[k].first; t < s->leaf[k].first + s->leaf[k].count; t++) { col[0] += s->v[t].r; col[1] += s->v[t].g; col[2] += s->v[t].b; w++; }
        }
        if (held_ < 2) continue;
        p[n].leaf = i; p[n].n = k - i; p[n].size = 0;
        for (c = 0; c < 3; c++) p[n].col[c] = col[c] / w;
        for (c = 0; c < cams; c++) if (!far_pose(c)) {
            float eye[3], R[3][3], z, x; camera(s, &k_pose[c], eye, R);
            x = (l->heart[0] - eye[0]) * R[0][0] + (l->heart[1] - eye[2]) * R[0][2];
            z = (l->heart[0] - eye[0]) * R[2][0] + (s->v[l->first].y - eye[1]) * R[2][1] + (l->heart[1] - eye[2]) * R[2][2];
            if (z > 1 && fabsf(x) < z * 0.31f + l->reach) p[n].size = fmaxf(p[n].size, l->reach / z * 96 / tanf(13.0f * 0.01745329f) * 2);
        }
        n++;
    }
    qsort(p, n, sizeof *p, plant_less);
    *count = n;
    return p;
}
/* Would it fit with the first m plants as cards? */
static int fits(const BmapScene *s, const Plant *p, unsigned m, unsigned cams, const unsigned char *seen)
{
    unsigned char *left = malloc(s->nv / 3u + 1u); unsigned c, i, k, t; int ok = 1;
    memcpy(left, seen, s->nv / 3u + 1u);
    for (i = 0; i < m; i++) for (k = p[i].leaf; k < p[i].leaf + p[i].n; k++) memset(left + s->leaf[k].first / 3u, 0, s->leaf[k].count / 3u);
    for (c = 0; c < cams && ok; c++) if (g_in[c]) {
        unsigned a, b; load(s, c, left, &a, &b);
        for (i = 0; i < m; i++) { int in = 0; for (k = p[i].leaf; k < p[i].leaf + p[i].n && !in; k++) for (t = s->leaf[k].first / 3u; t < (s->leaf[k].first + s->leaf[k].count) / 3u && !in; t++) in = g_in[c][t] && seen[t]; a += in; b += 4 * in; }
        ok = a <= FIT_POLYGONS && b <= FIT_CORNERS;
    }
    free(left);
    return ok;
}
/* A plant's point on its card: an upright board across the resting camera's view, at the foot of the plant's front
 * leaves; `o`: right, up, depth. */
static void on_card(const BmapLeaf *l, float foot, const float R[3][3], float x, float y, float z, float o[3])
{
    const float g = sqrtf(R[2][0] * R[2][0] + R[2][2] * R[2][2]), dx = x - l->heart[0], dz = z - l->heart[1];
    o[0] = dx * R[0][0] + dz * R[0][2]; o[2] = (dx * R[2][0] + dz * R[2][2]) / g; o[1] = y - foot - (o[2] + l->reach) * R[2][1] / g;
}
static float foot_of(const BmapScene *s, const Plant *p)
{
    float y = 1e9f; unsigned k, i; for (k = p->leaf; k < p->leaf + p->n; k++) for (i = 0; i < s->leaf[k].count; i++) y = fminf(y, s->v[s->leaf[k].first + i].y); return y;
}
static float reach_of(const BmapScene *s, const Plant *p) { float r = 0; unsigned k; for (k = p->leaf; k < p->leaf + p->n; k++) r = fmaxf(r, s->leaf[k].reach); return r; }

static unsigned cards(BmapScene *s, unsigned cams, unsigned char **seen, unsigned *of, float *px, float largest)
{
    unsigned n, lo = 0, hi, i, k, c, t, d, done = 0; Plant *p = plants(s, cams, *seen, &n); float eye[3], R[3][3];
    *of = n; for (hi = 0; hi < n && p[hi].size <= largest; hi++) ; *px = 0;
    while (lo < hi) { const unsigned m = (lo + hi) / 2; if (fits(s, p, m, cams, *seen)) hi = m; else lo = m + 1; }
    if (lo == 0) { free(p); return 0; }
    camera(s, &k_pose[0], eye, R); *px = p[lo - 1].size;
    s->v = realloc(s->v, (s->nv + lo * 6u) * sizeof *s->v); *seen = realloc(*seen, (s->nv + lo * 6u) / 3u + 1u);
    for (c = 0; c < cams; c++) if (g_in[c]) g_in[c] = realloc(g_in[c], (s->nv + lo * 6u) / 3u + 1u);
    for (i = 0; i < lo; i++) if (!p[i].out) {      /* every picture of leaves its own cards */
        const BmapDraw from = s->d[s->leaf[p[i].leaf].draw]; const BmapTexture *leaf = &s->t[from.tex];
        unsigned who[CARD_KINDS], all = 0, m, kinds, first = s->nv; float span[CARD_KINDS][2], most = 0, tall = 0, wide = 0; int w = 16, h = 16; BmapTexture *pic; Card *card; float white[3] = { 1, 1, 1 };
        #define MINE(q) (!p[q].out && s->d[s->leaf[p[q].leaf].draw].tex == from.tex && s->d[s->leaf[p[q].leaf].draw].alpha == from.alpha)
        for (k = i; k < lo; k++) all += MINE(k);
        kinds = all < CARD_KINDS ? all : CARD_KINDS;
        for (k = i, m = 0; k < lo; k++) if (MINE(k)) { for (c = 0; c < kinds; c++) if (m == (2 * c + 1) * all / (2 * kinds)) who[c] = k; m++; most = fmaxf(most, p[k].size); }
        for (c = 0; c < kinds; c++) { const Plant *q = &p[who[c]]; const float foot = foot_of(s, q), reach = reach_of(s, q); BmapLeaf l = s->leaf[q->leaf]; l.reach = reach; span[c][0] = span[c][1] = 0;
            for (k = q->leaf; k < q->leaf + q->n; k++) for (t = 0; t < s->leaf[k].count; t++) { const BmapVertex *v = &s->v[s->leaf[k].first + t]; float o[3]; on_card(&l, foot, (const float (*)[3])R, v->x, v->y, v->z, o); span[c][0] = fmaxf(span[c][0], fabsf(o[0])); span[c][1] = fmaxf(span[c][1], o[1]); white[0] = fmaxf(white[0], v->r); white[1] = fmaxf(white[1], v->g); white[2] = fmaxf(white[2], v->b); }
            wide = fmaxf(wide, most * span[c][0] / reach); tall = fmaxf(tall, most * span[c][1] / reach / 2); }
        while (w < 64 && w * 1.4f < wide) w *= 2;
        while (h < 64 && h * 1.4f < tall) h *= 2;
        s->t = realloc(s->t, (s->nt + 1u) * sizeof *s->t); leaf = &s->t[from.tex]; pic = &s->t[s->nt]; memset(pic, 0, sizeof *pic);
        pic->w = w * (kinds > 2 ? 4 : kinds); pic->h = h; pic->rgba = calloc(pic->w * h, 4); w *= FINE; h *= FINE; card = &g_card[g_ncard++]; free(card->src); card->tex = s->nt; card->from = (unsigned)from.tex; card->w = pic->w; card->h = pic->h; card->n = FINE * FINE; card->src = malloc((size_t)pic->w * pic->h * FINE * FINE * sizeof *card->src); for (t = 0; t < (unsigned)(pic->w * pic->h * FINE * FINE); t++) card->src[t].at = -1;
        for (c = 0; c < kinds; c++) { const Plant *q = &p[who[c]]; const float foot = foot_of(s, q); BmapLeaf l = s->leaf[q->leaf]; float *z = malloc(w * h * sizeof *z); l.reach = reach_of(s, q);
            for (t = 0; t < (unsigned)(w * h); t++) z[t] = 1e9f;
            for (k = q->leaf; k < q->leaf + q->n; k++) for (t = 0; t + 2 < s->leaf[k].count; t += 3) {
                const BmapVertex *v = &s->v[s->leaf[k].first + t]; float o[3][3], ar; int x, y, j;
                for (j = 0; j < 3; j++) { on_card(&l, foot, (const float (*)[3])R, v[j].x, v[j].y, v[j].z, o[j]); o[j][0] = (o[j][0] / span[c][0] + 1) / 2 * w; o[j][1] = (1 - o[j][1] / span[c][1]) * h; }
                ar = (o[1][0] - o[0][0]) * (o[2][1] - o[0][1]) - (o[1][1] - o[0][1]) * (o[2][0] - o[0][0]);
                if (fabsf(ar) < 1e-6f) continue;
                for (y = 0; y < h; y++) for (x = 0; x < w; x++) {
                    const float e = x + 0.5f, f = y + 0.5f, b = ((e - o[0][0]) * (o[2][1] - o[0][1]) - (f - o[0][1]) * (o[2][0] - o[0][0])) / ar, g = ((o[1][0] - o[0][0]) * (f - o[0][1]) - (o[1][1] - o[0][1]) * (e - o[0][0])) / ar, a = 1 - b - g;
                    int at, sub = ((y / FINE) * pic->w + (c * w + x) / FINE) * FINE * FINE + y % FINE * FINE + x % FINE; float dz;
                    if (a < 0 || b < 0 || g < 0 || (dz = a * o[0][2] + b * o[1][2] + g * o[2][2]) >= z[y * w + x]) continue;
                    at = (int)((a * v[0].v + b * v[1].v + g * v[2].v) * leaf->h + leaf->h) % leaf->h * leaf->w + (int)((a * v[0].u + b * v[1].u + g * v[2].u) * leaf->w + leaf->w) % leaf->w;
                    if (leaf->rgba[4 * at + 3] < 128) continue;
                    z[y * w + x] = dz; card->src[sub].at = at;
                    card->src[sub].k[0] = (unsigned char)(255 * (a * v[0].r + b * v[1].r + g * v[2].r) / white[0] + 0.5f); card->src[sub].k[1] = (unsigned char)(255 * (a * v[0].g + b * v[1].g + g * v[2].g) / white[1] + 0.5f); card->src[sub].k[2] = (unsigned char)(255 * (a * v[0].b + b * v[1].b + g * v[2].b) / white[2] + 0.5f);
                }
            }
            free(z);
        }
        w /= FINE; h /= FINE;       /* (card_paint: each pixel the mean of the finer ones, there when half of them are) */
        free(pic->rgba); pic->rgba = card_paint(card, leaf->rgba);
        for (k = i; k < lo; k++) if (MINE(k)) {
            const Plant *q = &p[k]; BmapLeaf l = s->leaf[q->leaf]; const unsigned hash = (unsigned)(q->leaf * 2654435761u) >> 8, kind = hash % kinds, flip = hash >> 5 & 1; const Plant *as = &p[who[kind]];
            const float foot = foot_of(s, q), reach = reach_of(s, q), as_reach = reach_of(s, as), wd = span[kind][0] / as_reach * reach, ht = span[kind][1] / as_reach * reach, g = sqrtf(R[2][0] * R[2][0] + R[2][2] * R[2][2]);
            static const int cx[6] = { 0, 1, 1, 0, 1, 0 }, cy[6] = { 0, 0, 1, 0, 1, 1 }; BmapVertex *v = &s->v[s->nv];
            for (t = 0; t < 6; t++) { float col; int a; memset(&v[t], 0, sizeof v[t]);
                v[t].x = l.heart[0] - R[2][0] / g * reach + R[0][0] * wd * (cx[t] * 2 - 1); v[t].z = l.heart[1] - R[2][2] / g * reach + R[0][2] * wd * (cx[t] * 2 - 1); v[t].y = foot + ht * (1 - cy[t]);
                v[t].u = (kind + (cx[t] ^ flip)) * (float)w / pic->w; v[t].v = (float)cy[t];
                for (a = 0; a < 3; a++) { col = white[a] * q->col[a] / fmaxf(as->col[a], 1); (&v[t].r)[a] = (unsigned char)(col > 255 ? 255 : col); }
                v[t].a = 0; v[t].obj = 0; v[t].cls = s->v[l.first].cls; }
            for (t = 0; t < 2; t++) { (*seen)[s->nv / 3u + t] = 1; for (c = 0; c < cams; c++) if (g_in[c]) { int in = 0; unsigned j, x; for (j = q->leaf; j < q->leaf + q->n && !in; j++) for (x = s->leaf[j].first / 3u; x < (s->leaf[j].first + s->leaf[j].count) / 3u && !in; x++) in = g_in[c][x] && (*seen)[x]; g_in[c][s->nv / 3u + t] = (unsigned char)in; } }
            s->nv += 6; done++;
        }
        for (k = i; k < lo; k++) if (MINE(k)) { for (t = p[k].leaf; t < p[k].leaf + p[k].n; t++) memset(*seen + s->leaf[t].first / 3u, 0, s->leaf[t].count / 3u); }
        s->d = realloc(s->d, (s->nd + 1u) * sizeof *s->d); d = s->nd++; s->d[d] = from; s->d[d].tex = (int)s->nt++; s->d[d].first = first; s->d[d].count = s->nv - first; s->d[d].cull = 0; s->d[d].leaf0 = s->d[d].nleaf = 0;
        {   const int tex = from.tex, alpha = from.alpha; for (k = lo; k-- > i;) if (!p[k].out && s->d[s->leaf[p[k].leaf].draw].tex == tex && s->d[s->leaf[p[k].leaf].draw].alpha == alpha) p[k].out = 1; }
    }
    free(p);
    return done;
}
