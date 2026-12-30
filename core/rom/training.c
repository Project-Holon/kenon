/*
 * EV and IV summary (core/rom/options.c): on the page with a Pokemon's stats,
 * L and R turn between the stats, the EVs and the IVs. The HP's row has them
 * with the most there can be.
 * part: options
 */
#include "kenon.h"

struct Summary;

struct Skills {
    u32 open, statsWait, other[8];
    u8 blink, cursor, held, slots;
    u32 more[12];
    void *windows[13];
};
CHECK(skills, sizeof(void *) != 4 || __builtin_offsetof(struct Skills, windows) == 0x5C);

#define KEY_R 0x100
#define KEY_L 0x200
#define NO_CURSOR 0xFF
#define STATS 161 /* the most HP, then the five others, as the EVs and IVs are */
#define EVS 0x0D
#define IVS 0x46

enum { STAT, EV, IV, SHOWN };
static u8 shown;

extern u32 POKE_TOOL_GetPartyValue(void *mon, u32 param, void *out);
extern void P_STA_SKILL_PrintStats(struct Summary *s, struct Skills *skills);
extern void P_STA_SKILL_PrintStatsPage(struct Summary *s, struct Skills *skills);
extern void P_STA_SKILL_UpdateInput(struct Summary *s, struct Skills *skills);
extern void GFL_HEAP_Free(void *p);
extern u32 KEY_GetTrg(void);
extern void *BMP_WIN_GetBmp(void *window);
extern void BG_SYS_DrawTileEx(u32 layer, u32 x, u32 y, u32 w, u32 h, const void *tiles, u32 fromX, u32 fromY, u32 ofW, u32 ofH);
extern void BG_SYS_LoadTileData(int layer, const void *tiles, u32 size, u32 tile);
extern void BG_SYS_SetTileEntry(u32 layer, u32 entry, u32 x, u32 y, u32 w, u32 h, u32 mode);
extern void BMP_Clear(void *bitmap, u8 color);
extern void GFL_USE_PlaySeDefaultVolume(u32 sound);

/* call: ov131 P_STA_SKILL_PrintStats POKE_TOOL_GetPartyValue 2 */
/* call: ov131 P_STA_SKILL_PrintStats POKE_TOOL_GetPartyValue 3 */
/* call: ov131 P_STA_SKILL_PrintStats POKE_TOOL_GetPartyValue 4 */
/* call: ov131 P_STA_SKILL_PrintStats POKE_TOOL_GetPartyValue 5 */
/* call: ov131 P_STA_SKILL_PrintStats POKE_TOOL_GetPartyValue 6 */
/* call: ov131 P_STA_SKILL_PrintStats POKE_TOOL_GetPartyValue 7 */
/* call: ov131 P_STA_SKILL_PrintStats POKE_TOOL_GetPartyValue 8 */
u32 new_StatOrTraining(void *mon, u32 param, void *out)
{
    if (shown != STAT) {
        if (param == STATS) {
            return shown == EV ? 252 : 31;
        }
        param = param < STATS ? 0 : param - STATS;
        param += shown == EV ? EVS : IVS;
    }
    return POKE_TOOL_GetPartyValue(mon, param, out);
}

/*
 * The bar at the top, in its own letters: "L" and "R" beside the page's name,
 * and "EVS" or "IVS" for its name. The bar's picture (a/0/7/8 file 9) has
 * tiles that no page uses, and nothing else draws on this layer. Each column
 * here is two tiles.
 */
#define BAR 5 /* layer */
#define BAR_PALETTE 0x1000
#define BUTTON_TILE 236 /* L, R, nothing */
#define NAME_TILE 160
#define COLUMN_BYTES 64
#define GAME_LANGUAGE (*(const u8 *)0x02FFFE0F) /* last letter of the game code */

static const u32 sButtons[] = {
    /* L */
    0x00000000, 0xaaaaaaaa, 0x22222222, 0xaaaaaaaa,
    0xaaaaaaaa, 0xaaaaaa2a, 0xaaaaaa2a, 0xaaaaaa2a,
    0xaaaaaa2a, 0xaaaaaa2a, 0xaaaaaa2a, 0xaaa2222a,
    0xaaaaaaaa, 0xaaaaaaaa, 0x22222222, 0xaaaaaaaa,
    /* R */
    0x00000000, 0xaaaaaaaa, 0x22222222, 0xaaaaaaaa,
    0xaaaaaaaa, 0xaa222aaa, 0xa2aa2aaa, 0xa2aa2aaa,
    0xaa222aaa, 0xaa2a2aaa, 0xa2aa2aaa, 0xa2aa2aaa,
    0xaaaaaaaa, 0xaaaaaaaa, 0x22222222, 0xaaaaaaaa,
    /* nothing */
    0x00000000, 0xaaaaaaaa, 0x22222222, 0xaaaaaaaa,
    0xaaaaaaaa, 0xaaaaaaaa, 0xaaaaaaaa, 0xaaaaaaaa,
    0xaaaaaaaa, 0xaaaaaaaa, 0xaaaaaaaa, 0xaaaaaaaa,
    0xaaaaaaaa, 0xaaaaaaaa, 0x22222222, 0xaaaaaaaa,
};

static const u32 sNames[] = {
    /* EVS */
    0x00000000, 0xaaaaaaaa, 0x22222222, 0xaaaaaaaa,
    0xaaaaaaaa, 0x2aaaaaaa, 0x2aaaaaaa, 0x2aaaaaaa,
    0x2aaaaaaa, 0x2aaaaaaa, 0x2aaaaaaa, 0x2aaaaaaa,
    0xaaaaaaaa, 0xaaaaaaaa, 0x22222222, 0xaaaaaaaa,
    0x00000000, 0xaaaaaaaa, 0x22222222, 0xaaaaaaaa,
    0xaaaaaaaa, 0xaa2aa222, 0xaa2aaaaa, 0xaa2aaaaa,
    0xaa2aaa22, 0xa2aaaaaa, 0xa2aaaaaa, 0x2aaaa222,
    0xaaaaaaaa, 0xaaaaaaaa, 0x22222222, 0xaaaaaaaa,
    0x00000000, 0xaaaaaaaa, 0x22222222, 0xaaaaaaaa,
    0xaaaaaaaa, 0x1221aa2a, 0x2aa2aa2a, 0xaaa2aa2a,
    0x1221aa2a, 0x2aaaaaa2, 0x2aa2aaa2, 0x1221aaaa,
    0xaaaaaaaa, 0xaaaaaaaa, 0x22222222, 0xaaaaaaaa,
    0x00000000, 0xaaaaaaaa, 0x22222222, 0xaaaaaaaa,
    0xaaaaaaaa, 0xaaaaaaaa, 0xaaaaaaaa, 0xaaaaaaaa,
    0xaaaaaaaa, 0xaaaaaaaa, 0xaaaaaaaa, 0xaaaaaaaa,
    0xaaaaaaaa, 0xaaaaaaaa, 0x22222222, 0xaaaaaaaa,
    /* IVS */
    0x00000000, 0xaaaaaaaa, 0x22222222, 0xaaaaaaaa,
    0xaaaaaaaa, 0xaaaaaaaa, 0xaaaaaaaa, 0xaaaaaaaa,
    0xaaaaaaaa, 0xaaaaaaaa, 0xaaaaaaaa, 0xaaaaaaaa,
    0xaaaaaaaa, 0xaaaaaaaa, 0x22222222, 0xaaaaaaaa,
    0x00000000, 0xaaaaaaaa, 0x22222222, 0xaaaaaaaa,
    0xaaaaaaaa, 0xaa2aa222, 0xaa2aaa2a, 0xaa2aaa2a,
    0xaa2aaa2a, 0xa2aaaa2a, 0xa2aaaa2a, 0x2aaaa222,
    0xaaaaaaaa, 0xaaaaaaaa, 0x22222222, 0xaaaaaaaa,
    0x00000000, 0xaaaaaaaa, 0x22222222, 0xaaaaaaaa,
    0xaaaaaaaa, 0x1221aa2a, 0x2aa2aa2a, 0xaaa2aa2a,
    0x1221aa2a, 0x2aaaaaa2, 0x2aa2aaa2, 0x1221aaaa,
    0xaaaaaaaa, 0xaaaaaaaa, 0x22222222, 0xaaaaaaaa,
    0x00000000, 0xaaaaaaaa, 0x22222222, 0xaaaaaaaa,
    0xaaaaaaaa, 0xaaaaaaaa, 0xaaaaaaaa, 0xaaaaaaaa,
    0xaaaaaaaa, 0xaaaaaaaa, 0xaaaaaaaa, 0xaaaaaaaa,
    0xaaaaaaaa, 0xaaaaaaaa, 0x22222222, 0xaaaaaaaa,
};

/* Half a tile further, for a name with an odd number of columns. */
static const u32 sWideNames[] = {
    /* EVS */
    0x00000000, 0xaaaaaaaa, 0x22222222, 0xaaaaaaaa,
    0xaaaaaaaa, 0xaaaaaaaa, 0xaaaaaaaa, 0xaaaaaaaa,
    0xaaaaaaaa, 0xaaaaaaaa, 0xaaaaaaaa, 0xaaaaaaaa,
    0xaaaaaaaa, 0xaaaaaaaa, 0x22222222, 0xaaaaaaaa,
    0x00000000, 0xaaaaaaaa, 0x22222222, 0xaaaaaaaa,
    0xaaaaaaaa, 0xa2222aaa, 0xaaaa2aaa, 0xaaaa2aaa,
    0xaa222aaa, 0xaaaa2aaa, 0xaaaa2aaa, 0xa2222aaa,
    0xaaaaaaaa, 0xaaaaaaaa, 0x22222222, 0xaaaaaaaa,
    0x00000000, 0xaaaaaaaa, 0x22222222, 0xaaaaaaaa,
    0xaaaaaaaa, 0xaa2aaa2a, 0xaa2aaa2a, 0xaa2aaa2a,
    0xaa2aaa2a, 0xaaa2a2aa, 0xaaa2a2aa, 0xaaaa2aaa,
    0xaaaaaaaa, 0xaaaaaaaa, 0x22222222, 0xaaaaaaaa,
    0x00000000, 0xaaaaaaaa, 0x22222222, 0xaaaaaaaa,
    0xaaaaaaaa, 0xaaaa1221, 0xaaaa2aa2, 0xaaaaaaa2,
    0xaaaa1221, 0xaaaa2aaa, 0xaaaa2aa2, 0xaaaa1221,
    0xaaaaaaaa, 0xaaaaaaaa, 0x22222222, 0xaaaaaaaa,
    0x00000000, 0xaaaaaaaa, 0x22222222, 0xaaaaaaaa,
    0xaaaaaaaa, 0xaaaaaaaa, 0xaaaaaaaa, 0xaaaaaaaa,
    0xaaaaaaaa, 0xaaaaaaaa, 0xaaaaaaaa, 0xaaaaaaaa,
    0xaaaaaaaa, 0xaaaaaaaa, 0x22222222, 0xaaaaaaaa,
    /* IVS */
    0x00000000, 0xaaaaaaaa, 0x22222222, 0xaaaaaaaa,
    0xaaaaaaaa, 0xaaaaaaaa, 0xaaaaaaaa, 0xaaaaaaaa,
    0xaaaaaaaa, 0xaaaaaaaa, 0xaaaaaaaa, 0xaaaaaaaa,
    0xaaaaaaaa, 0xaaaaaaaa, 0x22222222, 0xaaaaaaaa,
    0x00000000, 0xaaaaaaaa, 0x22222222, 0xaaaaaaaa,
    0xaaaaaaaa, 0xa222aaaa, 0xaa2aaaaa, 0xaa2aaaaa,
    0xaa2aaaaa, 0xaa2aaaaa, 0xaa2aaaaa, 0xa222aaaa,
    0xaaaaaaaa, 0xaaaaaaaa, 0x22222222, 0xaaaaaaaa,
    0x00000000, 0xaaaaaaaa, 0x22222222, 0xaaaaaaaa,
    0xaaaaaaaa, 0xaa2aaa2a, 0xaa2aaa2a, 0xaa2aaa2a,
    0xaa2aaa2a, 0xaaa2a2aa, 0xaaa2a2aa, 0xaaaa2aaa,
    0xaaaaaaaa, 0xaaaaaaaa, 0x22222222, 0xaaaaaaaa,
    0x00000000, 0xaaaaaaaa, 0x22222222, 0xaaaaaaaa,
    0xaaaaaaaa, 0xaaaa1221, 0xaaaa2aa2, 0xaaaaaaa2,
    0xaaaa1221, 0xaaaa2aaa, 0xaaaa2aa2, 0xaaaa1221,
    0xaaaaaaaa, 0xaaaaaaaa, 0x22222222, 0xaaaaaaaa,
    0x00000000, 0xaaaaaaaa, 0x22222222, 0xaaaaaaaa,
    0xaaaaaaaa, 0xaaaaaaaa, 0xaaaaaaaa, 0xaaaaaaaa,
    0xaaaaaaaa, 0xaaaaaaaa, 0xaaaaaaaa, 0xaaaaaaaa,
    0xaaaaaaaa, 0xaaaaaaaa, 0x22222222, 0xaaaaaaaa,
};

static void PutColumns(u32 tile, u32 column, u32 count)
{
    u32 i;

    for (i = 0; i < count * 2; i++) {
        BG_SYS_SetTileEntry(BAR, BAR_PALETTE | (tile + i), column + i / 2, 1 + i % 2, 1, 1, 17);
    }
}

/* call: ov131 P_STA_SKILL_ApplyStatsScreen BG_SYS_DrawTileEx 1 */
void new_DrawBarAndButtons(u32 layer, u32 x, u32 y, u32 w, u32 h, const void *tiles, u32 fromX, u32 fromY, u32 ofW, u32 ofH)
{
    /* The columns of the two arrows: "STATS", "FÄHIGKEITEN", "CARACTERÍSTICAS". */
    u32 left = 22, right = 27, width, i;
    const u32 *names = sNames;

    BG_SYS_DrawTileEx(layer, x, y, w, h, tiles, fromX, fromY, ofW, ofH);
    if (!OptionValue(OPTION_TRAINING)) {
        return;
    }
    if (GAME_LANGUAGE == 'D' || GAME_LANGUAGE == 'I') {
        left = 20;
        right = 30;
    } else if (GAME_LANGUAGE == 'S') {
        left = 18;
        right = 30;
    }
    BG_SYS_LoadTileData(BAR, sButtons, sizeof sButtons, BUTTON_TILE);
    PutColumns(BUTTON_TILE, left - 1, 1);
    PutColumns(BUTTON_TILE + 2, right + 1, 1);
    if (shown == STAT) {
        return;
    }
    for (i = left + 1; i < right; i++) {
        PutColumns(BUTTON_TILE + 4, i, 1);
    }
    width = 4;
    if ((right - left - 1) % 2 != 0) {
        width = 5;
        names = sWideNames;
    }
    names += (shown - EV) * width * COLUMN_BYTES / 4;
    BG_SYS_LoadTileData(BAR, names, width * COLUMN_BYTES, NAME_TILE);
    PutColumns(NAME_TILE, left + 1 + (right - left - 1 - width) / 2, width);
}

/* call: ov131 P_STA_SKILL_PrintStatsPage P_STA_SKILL_PrintStats 1 */
void new_PrintStatsOrTraining(struct Summary *s, struct Skills *skills)
{
    if (!OptionValue(OPTION_TRAINING)) {
        shown = STAT;
    }
    P_STA_SKILL_PrintStats(s, skills);
}

/* call: ov131 P_STA_SKILL_Main P_STA_SKILL_UpdateInput 1 */
void new_InputOrTurn(struct Summary *s, struct Skills *skills)
{
    u32 keys = KEY_GetTrg() & (KEY_L | KEY_R);
    int i;

    if (keys == 0 || skills->cursor != NO_CURSOR || !OptionValue(OPTION_TRAINING)) {
        P_STA_SKILL_UpdateInput(s, skills);
        return;
    }
    shown = (shown + (keys & KEY_R ? 1 : SHOWN - 1)) % SHOWN;
    GFL_USE_PlaySeDefaultVolume(0x548);
    for (i = 0; i <= 7; i++) {
        BMP_Clear(BMP_WIN_GetBmp(skills->windows[i]), 0);
    }
    P_STA_SKILL_PrintStatsPage(s, skills);
}

/* The next summary starts with the stats. */
/* replaces: ov131 P_STA_SKILL_Delete */
void new_P_STA_SKILL_Delete(struct Summary *s, struct Skills *skills)
{
    shown = STAT;
    GFL_HEAP_Free(skills);
}
