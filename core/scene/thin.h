/* A mesh with fewer triangles that looks the same on the DS: a corner is moved onto a neighbour only when the
 * surface, its edges and its picture move less than a share of a pixel for the nearest camera.
 * Triangles come and go as 3 Corners each, all of one draw. */
#define THIN_FIRST 0.75f
static float g_thin_pixels = THIN_FIRST;
#define THIN_PIXELS g_thin_pixels
#define THIN_COLOR (14.0f / THIN_FIRST * g_thin_pixels)
typedef struct { float n[3], d; } Plane;
typedef struct { int p[3]; Corner c[3]; int live; float n[3]; } Tri;
typedef struct { float x[3], tol, slip; int *tri, nt, ct; Plane *pl; int np, cp, edge; } Spot3;

static void thin_add(int **a, int *n, int *c, int v) { if (*n == *c) { *c = *c ? *c * 2 : 8; *a = realloc(*a, *c * sizeof **a); } (*a)[(*n)++] = v; }
static int thin_plane(const float *a, const float *b, const float *c, float n[3])
{
    const float u[3] = { b[0] - a[0], b[1] - a[1], b[2] - a[2] }, v[3] = { c[0] - a[0], c[1] - a[1], c[2] - a[2] };
    float l;
    n[0] = u[1] * v[2] - u[2] * v[1]; n[1] = u[2] * v[0] - u[0] * v[2]; n[2] = u[0] * v[1] - u[1] * v[0];
    l = sqrtf(n[0] * n[0] + n[1] * n[1] + n[2] * n[2]);
    if (l < 1e-9f) return 0;
    n[0] /= l; n[1] /= l; n[2] /= l;
    return 1;
}
static float thin_same(const Corner *a, const Corner *b)
{
    float m = 0; int k;
    for (k = 3; k < 5; k++) m = fmaxf(m, fabsf(a->p[k] - b->p[k]) * 8);
    for (k = 0; k < 4; k++) m = fmaxf(m, fabsf(a->c[k] - b->c[k]));
    if (a->cls != b->cls) m += 1;
    return m;       /* under 1: the same corner */
}
/* A face of one colour: all of it is one point of the picture. */
static int thin_plain(const Tri *t) { int i, k; for (i = 1; i < 3; i++) for (k = 3; k < 5; k++) if (fabsf(t->c[i].p[k] - t->c[0].p[k]) > 1e-3f) return 0; return 1; }
/* What a triangle's corner is after it moved, by the corners on the edge it moved along; 0: a seam of the picture is
 * there.  A plain face keeps its point of the picture. */
static int thin_to(const Tri *t, int iu, const Corner *from, const Corner *to, int nf, Corner *out)
{
    int m, k, at = -1; float least = 1e9f;
    for (m = 0; m < nf; m++) if (thin_same(&t->c[iu], &from[m]) < 1) { *out = to[m]; return 1; }
    if (!thin_plain(t)) return 0;
    for (m = 0; m < nf; m++) if (from[m].cls == t->c[iu].cls && to[m].cls == t->c[iu].cls) { float d = 0; for (k = 0; k < 4; k++) d = fmaxf(d, fabsf(from[m].c[k] - t->c[iu].c[k])); if (d < least) { least = d; at = m; } }
    if (at < 0) return 0;
    *out = t->c[iu]; memcpy(out->c, to[at].c, sizeof out->c); memcpy(out->p, to[at].p, 12);
    return 2;
}
static int thin_edge(const Spot3 *P, const Tri *T, int u, int v)
{
    int i, k, n = 0;
    for (i = 0; i < P[u].nt; i++) { const Tri *t = &T[P[u].tri[i]]; if (t->live) for (k = 0; k < 3; k++) n += t->p[k] == v; }
    return n;       /* triangles on the edge */
}

/* Whether u may move onto v; `do_it`: it does. */
static int thin_move(Spot3 *P, Tri *T, int u, int v, int do_it)
{
    Corner from[4], to[4], moved;
    int i, k, m, nf = 0, on = 0, facets = 0;
    float slip = 0, best = 1e9f;
    const float tol = fminf(P[u].tol, P[v].tol);
    if (P[u].edge) {        /* the rim: only along itself, and only where it is straight */
        int other = -1;
        float a[3], b[3], ab = 0, bb = 0, far = 0;
        if (!P[v].edge || thin_edge(P, T, u, v) != 1) return 0;
        for (i = 0; i < P[u].nt; i++) { const Tri *t = &T[P[u].tri[i]]; if (t->live) for (k = 0; k < 3; k++) if (t->p[k] != u && t->p[k] != v && thin_edge(P, T, u, t->p[k]) == 1) { if (other >= 0 && other != t->p[k]) return 0; other = t->p[k]; } }
        if (other < 0) return 0;
        for (k = 0; k < 3; k++) { a[k] = P[u].x[k] - P[other].x[k]; b[k] = P[v].x[k] - P[other].x[k]; ab += a[k] * b[k]; bb += b[k] * b[k]; }
        if (bb < 1e-12f || ab < 0 || ab > bb) return 0;
        for (k = 0; k < 3; k++) { const float e = a[k] - b[k] * ab / bb; far += e * e; }
        slip = sqrtf(far) * 2;
        /* (what lies on the other side of the rim does not move with it: strict however thin the rest gets) */
        if (P[u].slip + slip > tol || slip > tol * (THIN_FIRST / g_thin_pixels) * 0.4f) return 0;
    }
    for (i = 0; i < P[u].np; i++) { const Plane *q = &P[u].pl[i]; if (fabsf(q->n[0] * P[v].x[0] + q->n[1] * P[v].x[1] + q->n[2] * P[v].x[2] - q->d) > tol) return 0; }
    for (i = 0; i < P[u].nt; i++) { const Tri *t = &T[P[u].tri[i]]; int iu = -1, iv = -1;
        if (!t->live) continue;
        for (k = 0; k < 3; k++) { if (t->p[k] == u) iu = k; if (t->p[k] == v) iv = k; }
        if (iv < 0) continue;
        on++;
        if (nf == 4) return 0;
        from[nf] = t->c[iu]; to[nf++] = t->c[iv];
    }
    if (on == 0 || on > 2) return 0;
    for (i = 0; i < P[u].nt; i++) { const Tri *t = &T[P[u].tri[i]]; int iu = -1, iv = -1; float n[3]; const float *x[3];
        if (!t->live) continue;
        for (k = 0; k < 3; k++) { if (t->p[k] == u) iu = k; if (t->p[k] == v) iv = k; x[k] = t->p[k] == u ? P[v].x : P[t->p[k]].x; }
        if (iv >= 0) continue;
        { const int how = thin_to(t, iu, from, to, nf, &moved); if (how == 0) return 0; if (how == 2) facets = 1; }
        if (!thin_plane(x[0], x[1], x[2], n) || n[0] * t->n[0] + n[1] * t->n[1] + n[2] * t->n[2] < 0.5f) return 0;
        {   /* the picture and the light where u was, on the triangle that lies there now */
            const Corner c0 = iu == 0 ? moved : t->c[0], c1 = iu == 1 ? moved : t->c[1], c2 = iu == 2 ? moved : t->c[2];
            float e0[3], e1[3], e2[3], d00 = 0, d01 = 0, d11 = 0, d20 = 0, d21 = 0, den, w0, w1, w2, miss, off = 0;
            for (k = 0; k < 3; k++) { e0[k] = x[1][k] - x[0][k]; e1[k] = x[2][k] - x[0][k]; e2[k] = P[u].x[k] - x[0][k]; d00 += e0[k] * e0[k]; d01 += e0[k] * e1[k]; d11 += e1[k] * e1[k]; d20 += e2[k] * e0[k]; d21 += e2[k] * e1[k]; }
            den = d00 * d11 - d01 * d01;
            if (fabsf(den) < 1e-14f) return 0;
            w1 = (d11 * d20 - d01 * d21) / den; w2 = (d00 * d21 - d01 * d20) / den; w0 = 1 - w1 - w2;
            miss = fmaxf(0, -fminf(w0, fminf(w1, w2)));
            if (miss < best) {
                const Corner *o = &t->c[iu]; float uv = 0, len, texel;
                best = miss;
                for (k = 0; k < 4; k++) off = fmaxf(off, fabsf(w0 * c0.c[k] + w1 * c1.c[k] + w2 * c2.c[k] - o->c[k]));
                if (off > THIN_COLOR) return 0;
                for (k = 3; k < 5; k++) uv = fmaxf(uv, fabsf(w0 * c0.p[k] + w1 * c1.p[k] + w2 * c2.p[k] - o->p[k]));
                len = sqrtf(d00); texel = hypotf(c1.p[3] - c0.p[3], c1.p[4] - c0.p[4]);
                slip = fmaxf(slip, texel > 1e-3f ? uv * len / texel / 2 : 0);     /* the slip of the picture, half as strict */
            }
        }
    }
    if (facets) { float d = 0; for (k = 0; k < 3; k++) d += (P[u].x[k] - P[v].x[k]) * (P[u].x[k] - P[v].x[k]); slip = fmaxf(slip, sqrtf(d) / 2); }   /* the border of two faces' colours moves */
    if (P[u].slip + slip > tol) return 0;
    if (!do_it) return 1;
    for (i = 0; i < P[u].nt; i++) { const int id = P[u].tri[i]; Tri *t = &T[id]; int iu = -1, iv = -1;
        if (!t->live) continue;
        for (k = 0; k < 3; k++) { if (t->p[k] == u) iu = k; if (t->p[k] == v) iv = k; }
        if (iv >= 0) { t->live = 0; continue; }
        thin_to(t, iu, from, to, nf, &moved);
        t->c[iu] = moved; t->p[iu] = v; thin_add(&P[v].tri, &P[v].nt, &P[v].ct, id);
    }
    for (i = 0; i < P[u].np; i++) { if (P[v].np == P[v].cp) { P[v].cp = P[v].cp ? P[v].cp * 2 : 8; P[v].pl = realloc(P[v].pl, P[v].cp * sizeof(Plane)); } P[v].pl[P[v].np++] = P[u].pl[i]; }
    P[v].slip = fmaxf(P[v].slip, P[u].slip + slip);
    P[u].nt = 0;
    return 1;
}

/* `c`: n triangles, in place; `eyes`: the cameras.  Returns how many are left. */
static unsigned thin(Corner *c, unsigned n, const float (*eyes)[3], int ne)
{
    Spot3 *P = calloc(n * 3 + 1, sizeof *P);
    Tri *T = calloc(n + 1, sizeof *T);
    unsigned size = 1, i, np = 0, left = 0; int k, j, pass, *hash;
    while (size < n * 6) size *= 2;
    hash = malloc(size * sizeof *hash);
    for (i = 0; i < size; i++) hash[i] = -1;
    for (i = 0; i < n; i++) { Tri *t = &T[i];
        for (k = 0; k < 3; k++) {
            const float *x = c[i * 3 + k].p; const int q[3] = { (int)lroundf(x[0] * 2048), (int)lroundf(x[1] * 2048), (int)lroundf(x[2] * 2048) };
            unsigned h = ((unsigned)q[0] * 73856093u ^ (unsigned)q[1] * 19349663u ^ (unsigned)q[2] * 83492791u) & (size - 1);
            while (hash[h] >= 0) { const float *y = P[hash[h]].x; if (lroundf(y[0] * 2048) == q[0] && lroundf(y[1] * 2048) == q[1] && lroundf(y[2] * 2048) == q[2]) break; h = (h + 1) & (size - 1); }
            if (hash[h] < 0) { float near = 1e9f; hash[h] = (int)np; memcpy(P[np].x, x, 12);
                for (j = 0; j < ne; j++) near = fminf(near, sqrtf((x[0] - eyes[j][0]) * (x[0] - eyes[j][0]) + (x[1] - eyes[j][1]) * (x[1] - eyes[j][1]) + (x[2] - eyes[j][2]) * (x[2] - eyes[j][2])));
                P[np].tol = THIN_PIXELS * near * 2 * tanf(13.0f * 0.01745329f) / 192; np++; }
            t->p[k] = hash[h]; t->c[k] = c[i * 3 + k];
        }
        t->live = t->p[0] != t->p[1] && t->p[1] != t->p[2] && t->p[0] != t->p[2] && thin_plane(P[t->p[0]].x, P[t->p[1]].x, P[t->p[2]].x, t->n);
        if (!t->live) continue;
        for (k = 0; k < 3; k++) { Spot3 *s = &P[t->p[k]]; Plane q; thin_add(&s->tri, &s->nt, &s->ct, (int)i); memcpy(q.n, t->n, 12); q.d = t->n[0] * s->x[0] + t->n[1] * s->x[1] + t->n[2] * s->x[2];
            if (s->np == s->cp) { s->cp = s->cp ? s->cp * 2 : 8; s->pl = realloc(s->pl, s->cp * sizeof(Plane)); } s->pl[s->np++] = q; }
    }
    for (i = 0; i < np; i++) for (j = 0; j < P[i].nt; j++) for (k = 0; k < 3; k++) { const int v = T[P[i].tri[j]].p[k]; if (v != (int)i && thin_edge(P, T, (int)i, v) != 2) P[i].edge = 1; }
    for (pass = 0; pass < 12; pass++) {
        int moved = 0;
        for (i = 0; i < np; i++) if (P[i].nt) {
            int to = -1; float least = 1e9f;
            for (j = 0; j < P[i].nt; j++) { const Tri *t = &T[P[i].tri[j]]; if (t->live) for (k = 0; k < 3; k++) if (t->p[k] != (int)i) {
                const float *a = P[i].x, *b = P[t->p[k]].x, d = (a[0] - b[0]) * (a[0] - b[0]) + (a[1] - b[1]) * (a[1] - b[1]) + (a[2] - b[2]) * (a[2] - b[2]);
                if (d < least && thin_move(P, T, (int)i, t->p[k], 0)) { least = d; to = t->p[k]; } } }
            if (to >= 0) moved += thin_move(P, T, (int)i, to, 1);
        }
        if (!moved) break;
    }
    for (i = 0; i < n; i++) if (T[i].live) { memcpy(&c[left * 3], T[i].c, sizeof T[i].c); left++; }
    for (i = 0; i < np; i++) { free(P[i].tri); free(P[i].pl); }
    free(P); free(T); free(hash);
    return left;
}
