/* The placed scene as a battle camera sees it, and which triangles it sees. */
#include <math.h>
#include <float.h>
typedef struct { float eye[3], at[3]; } Pose;
static const Pose k_pose[] = {
#include "poses.inc"
};
typedef struct { int w, h; float *z; unsigned *id; unsigned char *c; } Shot;
typedef struct { float x, y, z, u, v, r, g, b; } P;

static unsigned char *g_gone;           /* draws left out */

/* The camera's clearance (eidos, sdk/battle_view.c, camera_clearance, and the backdrop's shader): an upright face nearer
 * to the camera than half the way to the nearest sprite, and between it and the battle or seen nearly edge-on, is not
 * drawn. */
typedef struct { float eye[3], mid[3], r, alone, steep; } Clear;    /* `alone`: with only the foe there, before yours is out */
static const Clear *g_clear;            /* the shot's; NULL: every wall is drawn */
static unsigned char *g_cleared;        /* the triangles it took a pixel of */
static struct { int on, between, top; float n[3], p[3]; } g_side;       /* the triangle being drawn */
static float g_ray[3][3], g_focal;      /* the camera, for a pixel's place */

static void side_of(const float a[3], const float b[3], const float c[3], int may)
{
    float u[3], v[3], n[3], l; int k;
    g_side.on = 0;
    if (g_clear == NULL || !may) return;
    for (k = 0; k < 3; k++) { u[k] = b[k] - a[k]; v[k] = c[k] - a[k]; }
    n[0] = u[1] * v[2] - u[2] * v[1]; n[1] = u[2] * v[0] - u[0] * v[2]; n[2] = u[0] * v[1] - u[1] * v[0];
    l = sqrtf(n[0] * n[0] + n[1] * n[1] + n[2] * n[2]);
    if (l < 1e-9f) return;
    for (k = 0; k < 3; k++) { g_side.n[k] = n[k] / l; g_side.p[k] = a[k]; }
    {   float e = 0, m = 0; for (k = 0; k < 3; k++) { e += g_side.n[k] * (g_clear->eye[k] - a[k]); m += g_side.n[k] * (g_clear->mid[k] - a[k]); }
        g_side.between = e * m < 0; }
    g_side.on = fabsf(g_side.n[1]) < g_clear->steep ? 1 : fabsf(g_side.n[1]) >= 0.7f ? 2 : 0;
}
/* Is the face left out at the pixel (px, py) of the picture, z before the camera? */
static int cleared(float px, float py, float z, const float c[2])
{
    const float a = (px - c[0]) / g_focal, b = -(py - c[1]) / g_focal; float d[3], l, on = 0; int k;
    for (k = 0; k < 3; k++) d[k] = g_ray[2][k] + a * g_ray[0][k] + b * g_ray[1][k];
    l = sqrtf(d[0] * d[0] + d[1] * d[1] + d[2] * d[2]);
    if (z * l >= g_clear->alone) return 0;
    for (k = 0; k < 3; k++) on += g_side.n[k] * d[k] / l;
    on = fabsf(on);
    if (g_side.on == 1 ? !g_side.between && on >= 0.35f : g_clear->eye[1] + z * d[1] <= g_clear->mid[1] + 1.5f || on >= 0.35f) return 0;
    return z * l < g_clear->r ? 1 : 3;
}

static void tri(Shot *s, const P *a, const P *b, const P *c, const BmapTexture *t, float alpha, unsigned id)
{
    /* x, y pixels; z the camera depth (positive); u v rgb already over z */
    float area = (b->x - a->x) * (c->y - a->y) - (b->y - a->y) * (c->x - a->x);
    int x0, x1, y0, y1, x, y;
    if (fabsf(area) < 1e-6f) return;
    x0 = (int)floorf(fminf(a->x, fminf(b->x, c->x))); x1 = (int)ceilf(fmaxf(a->x, fmaxf(b->x, c->x)));
    y0 = (int)floorf(fminf(a->y, fminf(b->y, c->y))); y1 = (int)ceilf(fmaxf(a->y, fmaxf(b->y, c->y)));
    if (x0 < 0) x0 = 0; if (y0 < 0) y0 = 0; if (x1 > s->w) x1 = s->w; if (y1 > s->h) y1 = s->h;
    for (y = y0; y < y1; y++) for (x = x0; x < x1; x++) {
        const float px = x + 0.5f, py = y + 0.5f;
        float k0 = ((b->x - px) * (c->y - py) - (b->y - py) * (c->x - px)) / area;
        float k1 = ((c->x - px) * (a->y - py) - (c->y - py) * (a->x - px)) / area, k2 = 1.0f - k0 - k1, iz, z, r, g, bl, al = alpha;
        const int i = y * s->w + x;
        if (k0 < 0 || k1 < 0 || k2 < 0) continue;
        iz = k0 / a->z + k1 / b->z + k2 / c->z; z = 1.0f / iz;
        if (z >= s->z[i]) continue;
        if (g_side.on) { const float at[2] = { s->w / 2.0f, s->h / 2.0f }; const int c = cleared(px, py, z, at); if (c) { if (g_cleared) g_cleared[id] |= c; continue; } }
        r = (k0 * a->r + k1 * b->r + k2 * c->r) * z; g = (k0 * a->g + k1 * b->g + k2 * c->g) * z; bl = (k0 * a->b + k1 * b->b + k2 * c->b) * z;
        if (t != NULL && t->rgba != NULL) {
            float u = (k0 * a->u + k1 * b->u + k2 * c->u) * z * t->w, v = (k0 * a->v + k1 * b->v + k2 * c->v) * z * t->h;
            int tu = (int)floorf(u), tv = (int)floorf(v), m;
            const unsigned char *q;
            if (t->repeat_s) { m = tu / t->w - (tu % t->w < 0); tu -= m * t->w; if (t->flip_s && (m & 1)) tu = t->w - 1 - tu; } else tu = tu < 0 ? 0 : tu >= t->w ? t->w - 1 : tu;
            if (t->repeat_t) { m = tv / t->h - (tv % t->h < 0); tv -= m * t->h; if (t->flip_t && (m & 1)) tv = t->h - 1 - tv; } else tv = tv < 0 ? 0 : tv >= t->h ? t->h - 1 : tv;
            q = t->rgba + 4 * (tv * t->w + tu);
            if (q[3] < 8) continue;
            al *= q[3] / 255.0f; r *= q[0]; g *= q[1]; bl *= q[2];
        } else { r *= 255; g *= 255; bl *= 255; }
        s->c[i * 3] = (unsigned char)(s->c[i * 3] * (1 - al) + r * al); s->c[i * 3 + 1] = (unsigned char)(s->c[i * 3 + 1] * (1 - al) + g * al);
        s->c[i * 3 + 2] = (unsigned char)(s->c[i * 3 + 2] * (1 - al) + bl * al);
        s->id[i] = id;
        if (al > 0.95f) s->z[i] = z;
    }
}

static void camera(const BmapScene *s, const Pose *p, float eye[3], float R[3][3])
{
    float at[3], l; int i;
    memcpy(eye, p->eye, 12); memcpy(at, p->at, 12);
    bmap_battle_camera(eye, at, s);
    for (i = 0; i < 3; i++) R[2][i] = at[i] - eye[i];
    l = sqrtf(R[2][0] * R[2][0] + R[2][1] * R[2][1] + R[2][2] * R[2][2]); for (i = 0; i < 3; i++) R[2][i] /= l;
    l = sqrtf(R[2][0] * R[2][0] + R[2][2] * R[2][2]);
    R[0][0] = -R[2][2] / l; R[0][1] = 0; R[0][2] = R[2][0] / l;
    R[1][0] = R[0][1] * R[2][2] - R[0][2] * R[2][1]; R[1][1] = R[0][2] * R[2][0] - R[0][0] * R[2][2]; R[1][2] = R[0][0] * R[2][1] - R[0][1] * R[2][0];
}

static float corner(const BmapScene *s, const BmapDraw *d, const float R[3][3], const BmapVertex *v, float o[3])
{   /* a picture that turns to the camera: its triangles face +z round the pivot */
    float x = v->x, y = v->y, z = v->z;
    (void)s;
    if (d->billboard) {
        const float dx = x - d->pivot[0], dy = y - d->pivot[1];
        x = d->pivot[0] + R[0][0] * dx; z = d->pivot[2] + R[0][2] * dx; y = d->pivot[1] + dy;
        if (d->billboard == 1) { x += R[1][0] * dy; z += R[1][2] * dy; y = d->pivot[1] + R[0][1] * dx + R[1][1] * dy; }
    }
    o[0] = x; o[1] = y; o[2] = z;
    return y;
}

static unsigned g_under[256 * 192];
static void shoot(const BmapScene *s, const Pose *p, Shot *o)
{
    float eye[3], R[3][3], f = o->h / 2.0f / tanf(13.0f * 0.01745329f);
    unsigned pass, d, i, k;
    camera(s, p, eye, R);
    memcpy(g_ray, R, sizeof g_ray); g_focal = f;
    for (i = 0; i < (unsigned)(o->w * o->h); i++) { o->z[i] = 1e9f; o->id[i] = ~0u; memcpy(o->c + i * 3, s->clear, 3); }
    if (s->sky_count && s->sky_tex >= 0) {      /* the clouds */
        const BmapTexture *t = &s->t[s->sky_tex];
        for (i = 0; i < (unsigned)(o->w * o->h); i++) {
            const float a = ((int)(i % o->w) + 0.5f - o->w / 2.0f) / f, b = -((int)(i / o->w) + 0.5f - o->h / 2.0f) / f;
            float q[3], e, l, u, v; int n;
            for (n = 0; n < 3; n++) q[n] = R[2][n] + a * R[0][n] + b * R[1][n];
            l = sqrtf(q[0] * q[0] + q[1] * q[1] + q[2] * q[2]); e = q[1] / l + s->sky_tilt;
            if (e <= 0.004f) continue;
            { const float h = s->sky_h * s->place_k, x = eye[0] + q[0] / l / e * h, z = eye[2] + q[2] / l / e * h; const unsigned char *c;
              u = s->sky_u[0] * x + s->sky_u[1] * z + s->sky_u[2]; v = s->sky_v[0] * x + s->sky_v[1] * z + s->sky_v[2];
              u -= floorf(u); v -= floorf(v);
              c = t->rgba + 4 * ((int)(v * t->h) % t->h * t->w + (int)(u * t->w) % t->w);
              for (n = 0; n < 3; n++) o->c[i * 3 + n] = (unsigned char)(o->c[i * 3 + n] + (c[n] - o->c[i * 3 + n]) * c[3] / 255.0f * 26 / 31); }
        }
    }
    for (pass = 0; pass < 2; pass++) for (d = 0; d < s->nd; d++) {
        if (pass == 1 && d == 0) memcpy(g_under, o->id, sizeof(unsigned) * o->w * o->h);     /* (what lies under water and shadows shows too) */
        const BmapDraw *dr = &s->d[d];
        const BmapTexture *t = dr->tex >= 0 ? &s->t[dr->tex] : NULL;
        if (dr->translucent != pass || (g_gone && g_gone[d]) || dr->mount) continue;
        for (i = dr->first; i + 2 < dr->first + dr->count; i += 3) {
            P v[3], q[4]; int n = 0, inside = 0; float at[3][3];
            for (k = 0; k < 3; k++) {
                const BmapVertex *b = &s->v[i + k]; float w[3], e[3]; int m;
                corner(s, dr, (const float (*)[3])R, b, w); memcpy(at[k], w, sizeof w);
                for (m = 0; m < 3; m++) e[m] = (w[0] - eye[0]) * R[m][0] + (w[1] - eye[1]) * R[m][1] + (w[2] - eye[2]) * R[m][2];
                v[k] = (P){ e[0], e[1], e[2], b->u, b->v, b->r / 255.0f, b->g / 255.0f, b->b / 255.0f };
                inside += e[2] >= 1.0f;
            }
            if (!inside) continue;
            for (k = 0; k < 3; k++) {
                const P *a = &v[k], *b = &v[(k + 1) % 3];
                if (a->z >= 1.0f) q[n++] = *a;
                if ((a->z >= 1.0f) != (b->z >= 1.0f)) { const float *x = &a->x, *y = &b->x; float *r = &q[n++].x, g = (1.0f - a->z) / (b->z - a->z); int m; for (m = 0; m < 8; m++) r[m] = x[m] + (y[m] - x[m]) * g; }
            }
            for (k = 0; k < (unsigned)n; k++) { P *a = &q[k]; const float z = a->z; a->x = o->w / 2.0f + a->x / z * f; a->y = o->h / 2.0f - a->y / z * f; a->u /= z; a->v /= z; a->r /= z; a->g /= z; a->b /= z; }
            {
                float ar = (q[1].x - q[0].x) * (q[2].y - q[0].y) - (q[1].y - q[0].y) * (q[2].x - q[0].x);
                if (!dr->billboard && ((dr->cull == 1 && ar > 0) || (dr->cull == 2 && ar < 0))) continue;
            }
            side_of(at[0], at[1], at[2], !dr->grass && !dr->leafy && s->v[i].a == 0);
            for (k = 2; k < (unsigned)n; k++) tri(o, &q[0], &q[k - 1], &q[k], t, dr->alpha / 31.0f, i / 3);
        }
    }
}
/* How many corners a triangle has once the DS has cut it off at the picture's edges and before the camera; `e`: its corners
 * as the camera sees them. */
static unsigned cut_corners(const float e[3][3])
{
    const float ty = tanf(13.0f * 0.01745329f), tx = ty * 4 / 3; float a[2][12][3]; unsigned n = 3, m, i, q, at = 0;
    memcpy(a[0], e, 3 * sizeof *e);
    for (q = 0; q < 5 && n; q++) {
        for (i = m = 0; i < n; i++) {
            const float *u = a[at][i], *v = a[at][(i + 1) % n]; float d[2], g; int k;
            for (k = 0; k < 2; k++) { const float *w = k ? v : u; d[k] = q == 0 ? w[2] - 1 : q == 1 ? tx * w[2] - w[0] : q == 2 ? tx * w[2] + w[0] : q == 3 ? ty * w[2] - w[1] : ty * w[2] + w[1]; }
            if (d[0] >= 0) memcpy(a[!at][m++], u, sizeof(float) * 3);
            if ((d[0] >= 0) != (d[1] >= 0)) { g = d[0] / (d[0] - d[1]); for (k = 0; k < 3; k++) a[!at][m][k] = u[k] + (v[k] - u[k]) * g; m++; }
        }
        n = m; at = !at;
    }
    return n;
}
/* What the DS would hold of the kept triangles for a camera: those at least partly on its picture and turned to it,
 * hidden behind others or not.  A leaf's two halves are one piece. */
static unsigned held(const BmapScene *s, const Pose *p, const unsigned char *seen, unsigned char *in)
{
    float eye[3], R[3][3]; const float ty = tanf(13.0f * 0.01745329f), tx = ty * 4 / 3;
    unsigned d, i, k, n = 0;
    camera(s, p, eye, R);
    for (d = 0; d < s->nd; d++) { const BmapDraw *dr = &s->d[d]; unsigned got = 0;
        for (i = dr->first; i + 2 < dr->first + dr->count; i += 3) if (seen[i / 3]) {
            int out = 15 | 16, m; float e[3][3];
            for (k = 0; k < 3; k++) {
                float w[3];
                corner(s, dr, (const float (*)[3])R, &s->v[i + k], w);
                for (m = 0; m < 3; m++) e[k][m] = (w[0] - eye[0]) * R[m][0] + (w[1] - eye[1]) * R[m][1] + (w[2] - eye[2]) * R[m][2];
                out &= (e[k][0] < -tx * e[k][2]) | (e[k][0] > tx * e[k][2]) << 1 | (e[k][1] < -ty * e[k][2]) << 2 | (e[k][1] > ty * e[k][2]) << 3 | (e[k][2] < 1) << 4;
            }
            if (out) continue;
            if (!dr->billboard && dr->cull) {       /* the side of the triangle the eye is on */
                float t = e[0][0] * (e[1][1] * e[2][2] - e[1][2] * e[2][1]) - e[0][1] * (e[1][0] * e[2][2] - e[1][2] * e[2][0]) + e[0][2] * (e[1][0] * e[2][1] - e[1][1] * e[2][0]);
                if (dr->cull == 1 ? t < 0 : t > 0) continue;
            }
            got++; if (in) in[i / 3] = 1;
        }
        n += dr->leafy ? (got + 1) / 2 : got;
    }
    return n;
}
static Shot shot_new(int w, int h) { Shot s = { w, h, malloc(w * h * 4), malloc(w * h * 4), malloc(w * h * 3) }; return s; }
