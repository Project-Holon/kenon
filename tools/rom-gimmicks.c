/*
 * What eidos's battle_gimmick.c says in battle and for its items, and the
 * icons of its button, as core/src/rom_gimmicks.json. tools/rom-code.py runs it.
 */
#include <stdio.h>

#include "battle_gimmick.c"

/* engine/ui/kit.h, as much as the icons ask of it */
typedef struct UiImage {
    int w, h;
    const u8 *rgba;
} UiImage;
#include "gimmick_icons.c"

u32 bw_mod_count(void) { return 0; }
const char *bw_mod_root_at(u32 i) { return ""; }
int bw_mod_text_get(u32 a, u32 b, u32 c, u32 d, u16 *e, u32 f) { return 0; }
int bw_mod_text_set_for(const char *r, u32 a, u32 b, u32 c, u32 d, const u16 *u, u32 n) { return 0; }
u32 bw_mod_text_language(void) { return 2; }
int bw_bh_move_in(int move, const u16 *list, int count) { return 0; }

/* English, French, Italian, German, Spanish: a list of lines each. */
static void all(const char *key, const char *const *lines, int count, const char *end)
{
    printf(" \"%s\": [", key);
    for (int k = 0; k < 5; k++) {
        printf(k ? ",\n  [" : "\n  [");
        for (int i = 0; i < count; i++) {
            printf("%s\"%s\"", i ? ", " : "", lines[k * count + i]);
        }
        printf("]");
    }
    printf("\n ]%s\n", end);
}

static u32 rgb555(const u8 *p)
{
    return p[0] >> 3 | (p[1] >> 3) << 5 | (p[2] >> 3) << 10;
}

/* An icon as sprites of the DS, 16 tiles from the top, and its colors on and off. */
static void icon(int kind)
{
    const UiImage *on = ui_gimmick_icon(kind, 1), *off = ui_gimmick_icon(kind, 0);
    u32 colors[16] = {0}, greys[16] = {0};
    u8 dots[32 * 32] = {0};
    int count = 1, i, k;

    for (i = 0; i < 32 * 32; i++) {
        const u8 *p = on->rgba + i * 4;

        if (p[3] == 0) {
            continue;
        }
        for (k = 1; k < count && colors[k] != rgb555(p); k++) {
        }
        if (k == count) {
            if (++count > 16) {
                exit(1);
            }
            colors[k] = rgb555(p);
            greys[k] = rgb555(off->rgba + i * 4);
        }
        dots[i] = k;
    }
    printf("  {\"tiles\": [");
    for (i = 0; i < 32 * 32; i += 2) {
        int tile = i / 64, at = (tile / 4 * 8 + i % 64 / 8) * 32 + tile % 4 * 8 + i % 8;

        printf("%s%d", i ? ", " : "", dots[at] | dots[at + 1] << 4);
    }
    for (k = 0; k < 2; k++) {
        printf("], \"%s\": [", k ? "off" : "on");
        for (i = 0; i < 16; i++) {
            printf("%s%u", i ? ", " : "", (k ? greys : colors)[i]);
        }
    }
    printf("]}%s\n", kind < GIM_KINDS ? "," : "");
}

int main(void)
{
    printf("{\n");
    all("battle", &k_battle_lines[0][0][0], BW_GIMMICK_LINE_COUNT * 3, ",");
    all("items", &k_item_lines[0][0], LINE_COUNT, ",");
    printf(" \"icons\": [\n");
    for (int kind = 1; kind <= GIM_KINDS; kind++) {
        icon(kind);
    }
    printf(" ]\n}\n");
    return 0;
}
