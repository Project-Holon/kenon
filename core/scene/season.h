static unsigned long long tex_key(const BmapTexture *t)
{
    unsigned long long h = 1469598103934665603ull; const unsigned char *b = t->rgba; size_t i, n = b ? (size_t)t->w * t->h * 4 : 0;
    for (i = 0; t->name[i]; i++) h = (h ^ (unsigned char)t->name[i]) * 1099511628211ull;
    for (i = 0; i < n; i++) h = (h ^ (b[i | 3] ? b[i] : 0)) * 1099511628211ull;
    return (h ^ (unsigned)t->w << 16 ^ t->h) * 1099511628211ull;
}

/* The pictures over the year.  A picture is known by its name and its pixels in the season it was first seen in; the
 * same place built in another season has its pictures in the same order. */
typedef struct { unsigned long long key; int season; unsigned char gone; unsigned char *rgba[4]; char name[17]; } Year;
static Year *g_year; static unsigned g_nyear, g_year_room, *g_year_hash;
static unsigned long long *g_keys; static unsigned g_nkeys;     /* the scene's own pictures, before the cards */
static const char *g_name; static unsigned g_nv0;
static int g_season0; static unsigned g_seasons = 1, g_own;
typedef struct { unsigned tex, from; int w, h, n; struct { int at; unsigned char k[4]; } *src; } Card;      /* a card's picture: each fine pixel's place in the leaves', and its shade */
static Card g_card[64]; static unsigned g_ncard;

static Year *year_get(unsigned long long key, int season, int make)
{
    unsigned h, i;
    if (g_year_hash == NULL) g_year_hash = calloc(1u << 17, 4);
    for (h = (unsigned)(key ^ season * 77u) & 0x1FFFF; (i = g_year_hash[h]) != 0; h = (h + 1) & 0x1FFFF) if (g_year[i - 1].key == key && g_year[i - 1].season == season) return &g_year[i - 1];
    if (!make) return NULL;
    if (g_nyear == g_year_room) { g_year_room = g_year_room ? g_year_room * 2 : 1024; g_year = realloc(g_year, g_year_room * sizeof *g_year); }
    memset(&g_year[g_nyear], 0, sizeof *g_year); g_year[g_nyear].key = key; g_year[g_nyear].season = season; g_year_hash[h] = ++g_nyear;
    return &g_year[g_nyear - 1];
}
static void season_mark(const BmapScene *s, int season)
{
    unsigned i;
    g_keys = realloc(g_keys, (s->nt + 1u) * sizeof *g_keys); g_nkeys = s->nt; g_ncard = 0;
    for (i = 0; i < s->nt; i++) { const BmapTexture *t = &s->t[i]; const size_t n = t->rgba ? (size_t)t->w * t->h * 4 : 0; Year *y;
        g_keys[i] = tex_key(t); y = year_get(g_keys[i], season, 1);
        if (y->rgba[season] == NULL) { y->rgba[season] = malloc(n + 1); if (n) memcpy(y->rgba[season], t->rgba, n); memcpy(y->name, t->name, sizeof y->name); } }
}
/* Where a scene's corners are: a season in which the game puts other maps in has its own model when they are elsewhere. */
extern unsigned bmap_swapped, bmap_seasonal;
static unsigned g_swapped0, g_seasonal0; static unsigned long long g_shape0;
static unsigned long long shape_of(const BmapScene *s)
{
    unsigned long long h = 1469598103934665603ull; unsigned i, k, w[3];
    for (i = 0; i < s->nv; i++) { const float p[3] = { s->v[i].x, s->v[i].y, s->v[i].z }; memcpy(w, p, sizeof w); for (k = 0; k < 3; k++) h = (h ^ w[k]) * 1099511628211ull; }
    return h;
}
/* Builds the place in the seasons whose pictures are not all known.  Returns the seasons with other things there. */
static unsigned season_all(const BmapScene *s, const BmapSpot *r, float px, float pz, unsigned facing)
{
    const int on = bmap_columns_on; int q; unsigned own = 0, i, j;
    for (q = 0; q < 4; q++) if (q != g_season0 && (g_seasons >> q & 1)) {
        int known = !g_seasonal0, gone = 0, other;
        for (i = 0; i < g_nkeys; i++) { const Year *y = year_get(g_keys[i], g_season0, 0); gone |= y->gone >> q & 1; known &= y->rgba[q] != NULL; }
        if (!known && !gone) {
            static BmapScene t; BmapPlaceSpec sp; unsigned nv0 = g_nv0;
            memset(&t, 0, sizeof t); bmap_columns_on = 0;
            if (bmap_build(&t, r->zone, px, pz, q, 12, 0) == 0) { stand(&t, r, px, pz);
                bmap_spots_spec(r, px, pz, facing, &sp); bmap_place_spec(&t, &sp);
                for (i = 0; i < t.nt && i < g_nkeys && t.t[i].w == s->t[i].w && t.t[i].h == s->t[i].h && strcmp(t.t[i].name, s->t[i].name) == 0; i++) ;
                other = bmap_swapped != g_swapped0 && shape_of(&t) != g_shape0;
                if (!other && t.nt == g_nkeys && i == g_nkeys && t.nv == nv0) {
                    for (i = 0; i < g_nkeys; i++) { Year *y = year_get(g_keys[i], g_season0, 0); const size_t n = t.t[i].rgba ? (size_t)t.t[i].w * t.t[i].h * 4 : 0;
                        if (y->rgba[q] == NULL) { y->rgba[q] = malloc(n + 1); if (n) memcpy(y->rgba[q], t.t[i].rgba, n); } }
                } else {
                    unsigned lost = 0;
                    for (i = 0; i < g_nkeys; i++) { for (j = 0; j < t.nt && strcmp(t.t[j].name, s->t[i].name); j++) ; if (j == t.nt) { if (bmap_swapped == g_swapped0) year_get(g_keys[i], g_season0, 0)->gone |= 1u << q; lost++; } }
                    gone = 1; printf("%s\tseason %d has its own: pictures %u for %u, corners %u for %u, %u not there\n", g_name, q, t.nt, g_nkeys, t.nv, nv0, lost);
                }
            }
            bmap_free(&t); bmap_columns_on = on;
        }
        if (gone) own |= 1u << q;
    }
    return own;
}
static unsigned char *card_paint(const Card *c, const unsigned char *leaf)
{
    unsigned char *px = calloc((size_t)c->w * c->h, 4); int t, k, a;
    for (t = 0; t < c->w * c->h; t++) { unsigned sum[4] = { 0 };
        for (k = 0; k < c->n; k++) if (c->src[t * c->n + k].at >= 0 && leaf[c->src[t * c->n + k].at * 4 + 3] >= 128) { for (a = 0; a < 3; a++) sum[a] += leaf[c->src[t * c->n + k].at * 4 + a] * c->src[t * c->n + k].k[a] / 255; sum[3]++; }
        if (sum[3] * 2 >= (unsigned)c->n) { for (a = 0; a < 3; a++) px[4 * t + a] = (unsigned char)(sum[a] / sum[3]); px[4 * t + 3] = 255; } }
    return px;
}
/* Picture i in every season (the season it was built in where another does not use this model). */
static void year_of(const BmapScene *s, unsigned i, const unsigned char *out[4])
{
    static unsigned char *made[4]; int q; unsigned c;
    for (q = 0; q < 4; q++) out[q] = s->t[i].rgba;
    if (!g_name) return;
    for (c = 0; c < g_ncard && g_card[c].tex != i; c++) ;
    for (q = 0; q < 4; q++) {
        const Year *y = year_get(g_keys[c < g_ncard ? g_card[c].from : i], g_season0, 0);
        if (q == g_season0 || y == NULL || y->rgba[q] == NULL || (y->gone >> q & 1)) continue;
        if (c < g_ncard) { free(made[q]); out[q] = made[q] = card_paint(&g_card[c], y->rgba[q]); } else out[q] = y->rgba[q];
    }
}
