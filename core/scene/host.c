/* The files eidos's scene code reads, from an extracted game folder. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "port.h"

static char root[1024];
static u8 *arm9;
static u32 arm9n;
typedef struct { FILE *f; char name[24]; } H;

/* What was read, for the export's store of finished places: "a/0/0/8 12" a member,
 * "zone 12" and "area 12" a record of the two tables every place reads. */
static char (*reads)[40];
static unsigned nreads, nroom;
void scene_note(const char *name, unsigned member)
{
    char line[40];
    unsigned i;
    snprintf(line, sizeof line, "%s %u", name, member);
    for (i = nreads; i-- > 0;) if (strcmp(reads[i], line) == 0) return;
    if (nreads == nroom) reads = realloc(reads, (nroom = nroom ? nroom * 2 : 256) * sizeof *reads);
    memcpy(reads[nreads++], line, sizeof line);
}
int scene_reads(const char *path)
{
    FILE *f = fopen(path, "w");
    unsigned i;
    if (f == NULL) return -1;
    for (i = 0; i < nreads; i++) fprintf(f, "%s\n", reads[i]);
    return fclose(f);
}

static u32 r32(const u8 *p) { return p[0] | p[1] << 8 | p[2] << 16 | (u32)p[3] << 24; }

void bw_set_data_root(const char *p) { snprintf(root, sizeof root, "%s", p); }
const char *bw_data_root(void) { return root; }
u32 bw_data_generation(void) { return 1; }
void bw_shared_lock(void) {}
void bw_shared_unlock(void) {}
int bw_data_path(char *out, size_t n, const char *rel) { return snprintf(out, n, "%s/%s", root, rel) < (int)n ? 0 : -1; }

const void *bw_arm9_rodata(u32 a, u32 n)
{
    if (arm9 == NULL) {
        char p[1100];
        FILE *f;
        snprintf(p, sizeof p, "%s/../arm9_dec.bin", root);
        if ((f = fopen(p, "rb")) == NULL) return NULL;
        fseek(f, 0, SEEK_END); arm9n = (u32)ftell(f); rewind(f);
        arm9 = malloc(arm9n);
        if (fread(arm9, 1, arm9n, f) != arm9n) exit(3);
        fclose(f);
    }
    a -= BW_ARM9_LOAD_ADDRESS;
    return a > arm9n || n > arm9n - a ? NULL : arm9 + a;
}

static int at(BwArcFile *a, u32 pos, void *d, u32 n)
{
    H *h = (H *)a->file;
    return h->f != NULL && fseek(h->f, (long)pos, SEEK_SET) == 0 && fread(d, 1, n, h->f) == n ? 0 : -1;
}

int bw_arc_open(BwArcFile *a, const char *rel)
{
    char p[1100];
    u8 b[16];
    u32 pos = 16, i;
    memset(a, 0, sizeof *a);
    bw_data_path(p, sizeof p, rel);
    snprintf(((H *)a->file)->name, sizeof ((H *)0)->name, "%s", rel);
    if ((((H *)a->file)->f = fopen(p, "rb")) == NULL) return -1;
    for (i = 0; i < 3; i++) {
        if (at(a, pos, b, 12) != 0) break;
        if (memcmp(b, "BTAF", 4) == 0) { a->fatOffset = (u16)pos; a->count = (u16)(b[8] | b[9] << 8); }
        if (memcmp(b, "GMIF", 4) == 0) { a->imageBase = pos; return 0; }
        pos += r32(b + 4);
    }
    bw_arc_close(a);
    return -1;
}

void bw_arc_close(BwArcFile *a) { H *h = (H *)a->file; if (h->f) fclose(h->f); h->f = NULL; }

static int ext(BwArcFile *a, u32 m, u32 e[2])
{
    u8 b[8];
    if (strcmp(((H *)a->file)->name, "a/0/1/2") != 0) scene_note(((H *)a->file)->name, m);
    if (m >= a->count || at(a, a->fatOffset + 12u + m * 8u, b, 8) != 0) return -1;
    e[0] = r32(b); e[1] = r32(b + 4);
    return e[1] < e[0] ? -1 : 0;
}
long bw_arc_member_size(BwArcFile *a, u32 m) { u32 e[2]; return ext(a, m, e) ? -1 : (long)(e[1] - e[0]); }
long bw_arc_read_member(BwArcFile *a, u32 m, void *d, u32 n)
{
    u32 e[2];
    if (ext(a, m, e) || e[1] - e[0] > n || at(a, a->imageBase + 8u + e[0], d, e[1] - e[0])) return -1;
    return (long)(e[1] - e[0]);
}

int g3d_hw_gpu_draws(int w) { return w & 0x100; }   /* G3D_SNAP_SUNK: the map keeps what each tile is made of (scene.c, grounds) */
