/*
 * Mega Evolution, Z-Moves, Dynamax and Terastallization (a mod's mega.txt,
 * z_moves.txt, max_moves.txt and tera.txt). The code is eidos's own: its
 * battle_gimmick.c here, and the functions tools/rom-code.py adds. The
 * exporter reads the lines (core/src/romgimmicks.rs).
 */
#pragma clang diagnostic ignored "-Weverything"
#include "battle_gimmick.c"
#include "rules.h"

/* place: g_look g_megas g_zs g_maxes g_teras g_tera_on g_battle_line_ok gimmicks */
/* place: icons */
/* place: g_items g_item_count itemLines */
typedef char check_line[sizeof(Line) == 24 && sizeof(ItemLine) == 6 && sizeof(Table) == 12 && sizeof(Look) == 6 && sizeof g_look == 30 && sizeof g_battle_line_ok == 5 ? 1 : -1];
typedef char check_state[sizeof(struct Gimmicks) == 4888 ? 1 : -1];

/* The DS has only the game's own screens. */
int bw_ui_battle_auto(void) { return 0; }
void bw_ui_battle_auto_set(int on) {}
/* The exporter leaves out an animation the mod has no script for. */
int bw_move_anim_has(u32 move) { return 1; }

struct Flow {
    void *server, *main;
    struct BtlSide *side;
    const u32 *commands;
};
extern u16 BTL_POKEPARAM_GetSpecies(struct BtlPokeParam *poke);

int bw_mod_battle_gimmick(struct Flow *flow, struct BtlPokeParam *poke, u32 kind, u32 *value, int ending)
{
    struct Event_battle_gimmick e = {{0}};
    int refused;

    if (flow == 0 || !Wants(ending ? EVENT_battle_gimmick_end : EVENT_battle_gimmick)) {
        return 0;
    }
    IN_BATTLE(flow);
    NameInBattle(&e.mon, poke);
    e.kind = kind;
    e.species = BTL_POKEPARAM_GetSpecies(poke);
    e.value = value != 0 ? *value : 0;
    e.side = e.mon.side;
    if (ending) {
        Fire(EVENT_battle_gimmick_end, &e, sizeof e);
        return 0;
    }
    refused = Fire(EVENT_battle_gimmick, &e, sizeof e);
    if (!refused && value != 0) {
        *value = e.value;
    }
    return refused;
}

extern void *BTL_FIELD_Create(u32 heap);

/* Every battle starts with none. */
/* call: ov093 BTL_MAIN_ProcInit BTL_FIELD_Create 1 */
void *new_NoGimmicks(u32 heap)
{
    bw_gimmick_battle_reset();
    return BTL_FIELD_Create(heap);
}

/* Animations have one command more, 80 ShowNewForm: the Pokemon takes its new
 * look there, or at the end of one without it. */
typedef int (*Command)(struct ScriptVm *vm, u8 *work);
struct Commands {
    u16 calls, registers;
    const Command *list;
    u32 count;
};
extern const struct Commands d_02209DCC;
extern struct ScriptVm *VM_Create(u32 heap, const struct Commands *commands);

#define END 77
#define SHOW_NEW_FORM 80

static Command commands[SHOW_NEW_FORM + 1];

static int ShowNewForm(struct ScriptVm *vm, u8 *work)
{
    bw_gimmick_change_now();
    return *(int *)(work + 0x23C);
}

static int End(struct ScriptVm *vm, u8 *work)
{
    if (*(u32 *)(work + 0x1EC) == 0) {
        bw_gimmick_change_now(); /* not when the Substitute has left, which comes first */
    }
    return d_02209DCC.list[END](vm, work);
}

/* call: ov094 BTLV_EFFVM_Create VM_Create 1 */
struct ScriptVm *new_AnimationCommands(u32 heap, const struct Commands *game)
{
    struct Commands all = *game;
    u32 i;

    for (i = 0; i <= SHOW_NEW_FORM; i++) {
        commands[i] = i < END ? game->list[i] : i < SHOW_NEW_FORM ? End : ShowNewForm;
    }
    all.list = commands;
    all.count = SHOW_NEW_FORM + 1;
    bw_gimmick_size_reset();
    return VM_Create(heap, &all);
}

/*
 * Items that change a Pokemon's Tera type, Dynamax level or Gigantamax
 * (gimmick_items.txt), as eidos's sdk/mod_event_items.c. care.c and growth.c
 * have the check and the use.
 */
struct Party;
struct PokemonParam;

extern u32 POKE_TOOL_GetPartyValue(struct PokemonParam *mon, u32 field, u32 arg);
extern struct PokemonParam *POKEPARTY_GetMember(struct Party *party, u32 slot);
extern int PLIST_MENU_StartItemUse(u8 *screen, int value);
extern void PLIST_MENU_ShowMonMessage(u8 *screen, int line);

/* By item, the first of its lines: one for each thing it can do to a Pokemon
 * (core/src/romgimmicks.rs `item_lines`). */
const u16 *itemLines;

/* wraps: ov091 PLIST_MENU_StartItemUse */
int around_PLIST_MENU_StartItemUse(u8 *screen, int value)
{
    u8 *asked = *(u8 **)(screen + 0x280);
    u32 item = *(u16 *)(asked + 0x44), i;

    for (i = 0; i < g_item_count; i++) {
        const ItemLine *it = &g_items[i];
        struct PokemonParam *mon;
        u32 before, after, line;

        if (it->item != item) {
            continue;
        }
        mon = POKEPARTY_GetMember(*(struct Party **)asked, *(int *)(screen + 0x2C));
        before = POKE_TOOL_GetPartyValue(mon, BW_GIMMICK_SPARE_WORD, 0);
        after = bw_gimmick_item_apply(item, before);
        line = bw_gimmick_mon_gmax(after) == bw_gimmick_mon_gmax(before) ? 0 : bw_gimmick_mon_gmax(after) ? 1 : 2;
        line = line * (it->dynamax + 1) + bw_gimmick_mon_dynamax(after) - bw_gimmick_mon_dynamax(before);
        line = line * (it->has_tera + 1) + (bw_gimmick_mon_tera(after) != bw_gimmick_mon_tera(before));
        PLIST_MENU_ShowMonMessage(screen, itemLines[i] + line);
        return 0;
    }
    return PLIST_MENU_StartItemUse(screen, value);
}

/*
 * The button on the move menu, as eidos's: the icon of what the Pokemon can
 * use, grey while off. R or a tap changes it.
 */
struct Icon {
    u8 tiles[2][256];
    u16 colors[2][16]; /* on, off */
};
const struct Icon *icons;

struct Menu {
    void *tasks;
    u8 spare04[0x4C];
    int rule; /* 0x50 */
    u8 spare54[0x10];
    void *palettes; /* 0x64 */
    u32 busy;       /* 0x68: bit 0, and which Pokemon of a rotation from bit 19 */
    u8 spare6C[0x184];
    int typePalette, typeCells; /* 0x1F0 */
    u8 spare1F8[0x28];
    int struggle; /* 0x220 */
    u8 spare224[0x1C];
    u16 heap; /* 0x240 */
    u8 spare242[0x62];
    u8 *rotation[3]; /* 0x2A4 */
};
CHECK(menu_cells, __builtin_offsetof(struct Menu, typeCells) == 0x1F4);
CHECK(menu_struggle, __builtin_offsetof(struct Menu, struggle) == 0x220);
CHECK(menu_rotation, __builtin_offsetof(struct Menu, rotation) == 0x2A4);

struct View {
    u8 spare00[0x6C];
    u8 *poke; /* 0x6C */
    u8 spare70[0x40];
    struct Menu *menu; /* 0xB0 */
};
CHECK(view_menu, __builtin_offsetof(struct View, menu) == 0xB0);

struct Place {
    short x, y;
};
struct ActorStart {
    short x, y;
    u16 sequence;
    u8 order, layer;
};

extern int BTLV_SCD_WaitMoveTouchStep(int *state, struct View *view);
extern int BTLV_SCD_WaitRotateTouchStep(int *state, struct View *view);
extern void BTLV_INPUT_DeleteWazaActors(struct Menu *menu);
extern void BTLV_INPUT_PlayCursorSe(struct Menu *menu);
extern u32 BTL_POKEPARAM_GetMoveCount(const u8 *poke);
extern u32 BTL_POKEPARAM_GetMoveId(const u8 *poke, u32 slot);
extern u32 BTL_POKEPARAM_IsTransformed(const u8 *poke);
extern u32 WAZA_TOOL_GetParam(u32 move, u32 what);
extern u32 KEY_GetTrg(void);
extern u32 TOUCHPANEL_GetPointTrg(u32 *x, u32 *y);
extern u32 APP_ICON_GetArchiveId(void);
extern u32 APP_ICON_GetTypeCellFileId(u32 type);
extern void *ARC_TOOL_CreateHandle(u32 archive, u16 heap);
extern void ARC_TOOL_DeleteHandle(void *archive);
extern int CLACT_RegisterCharacter(void *archive, u32 file, u32 packed, u32 screen, u16 heap);
extern void CLACT_ReleaseCharacter(int id);
extern void *CLACT_CreateUnit(int count, u8 priority, u32 heap);
extern void CLACT_DeleteUnit(void *unit);
extern void *CLACT_CreateActor(void *unit, int tiles, int palette, int cells, const struct ActorStart *start, int screen, u16 heap);
extern void CLACT_DeleteActor(void *actor);
extern void CLACT_AddActorSurfacePos(void *actor, const struct Place *place, int screen);
extern void CLACT_SetActorPaletteOffset(void *actor, u32 row, u32 how);
extern void CLACT_GetActorImageProxy(void *actor, u32 *where);
extern void *PALANM_GetDefaultWork(void *palettes, int which);
extern void PALANM_CopyToSlot(void *palettes, const void *from, u32 which, u32 at, u16 size);

enum { SINGLE, DOUBLE, TRIPLE, ROTATION, BY_TYPE = 0, BY_KIND = 2, KEY_R = 0x100, NAMED = 0x1E };
enum { SPECIES = 0x0C, ITEM = 0x12, ID = 0x19, FORM = 0x141 };
enum { SPRITES = 3, TYPE_ROW = 8, ROW = 11, ACTOR_SCREEN = 1 };
#define SPRITE_TILES ((volatile u16 *)0x06600000)
#define SPRITE_COLORS ((volatile u16 *)0x05000600)

/* The palette row is the Pokemon icons', which the menu does not show. */
static struct {
    struct Menu *menu; /* 0: it is not there */
    void *unit, *halves[2];
    int tiles[2];
    u16 before[16];
    u8 kind, on;
} button;

static void Colors(const u16 *colors)
{
    u32 i;

    PALANM_CopyToSlot(button.menu->palettes, colors, SPRITES, ROW * 16, 32);
    for (i = 0; i < 16; i++) {
        SPRITE_COLORS[ROW * 16 + i] = colors[i];
    }
}

/* wraps: ov094 BTLV_INPUT_DeleteWazaActors */
void around_BTLV_INPUT_DeleteWazaActors(struct Menu *menu)
{
    u32 i;

    if (button.menu != 0) {
        for (i = 0; i < 2; i++) {
            CLACT_DeleteActor(button.halves[i]);
            CLACT_ReleaseCharacter(button.tiles[i]);
        }
        CLACT_DeleteUnit(button.unit);
        Colors(button.before);
        button.menu = 0;
    }
    BTLV_INPUT_DeleteWazaActors(menu);
}

static void Place(struct Menu *menu, struct Place at)
{
    static const struct ActorStart start = {0};
    void *archive = ARC_TOOL_CreateHandle(APP_ICON_GetArchiveId(), menu->heap);
    const u16 *colors = (const u16 *)PALANM_GetDefaultWork(menu->palettes, SPRITES) + ROW * 16;
    u32 i;

    button.menu = menu;
    button.unit = CLACT_CreateUnit(2, 1, menu->heap);
    for (i = 0; i < 16; i++) {
        button.before[i] = colors[i];
    }
    for (i = 0; i < 2; i++) {
        struct Place half = {at.x + 16, at.y + 8 + 16 * i};

        button.tiles[i] = CLACT_RegisterCharacter(archive, APP_ICON_GetTypeCellFileId(0), 0, ACTOR_SCREEN, menu->heap);
        button.halves[i] = CLACT_CreateActor(button.unit, button.tiles[i], menu->typePalette, menu->typeCells, &start, ACTOR_SCREEN, menu->heap);
        CLACT_AddActorSurfacePos(button.halves[i], &half, ACTOR_SCREEN);
        CLACT_SetActorPaletteOffset(button.halves[i], ROW - TYPE_ROW, 1);
    }
    ARC_TOOL_DeleteHandle(archive);
}

static void Show(u32 kind, int on)
{
    const struct Icon *icon = &icons[kind - 1];
    u32 where[9], half, i;

    for (half = 0; half < 2; half++) {
        const u16 *from = (const u16 *)icon->tiles[half];

        CLACT_GetActorImageProxy(button.halves[half], where);
        for (i = 0; i < 128; i++) {
            SPRITE_TILES[where[2] / 2 + i] = from[i];
        }
    }
    Colors(icon->colors[!on]);
    button.kind = kind;
    button.on = on;
}

static u32 Next(u32 kinds, u32 kind)
{
    while (++kind <= BW_GIMMICK_TERA) {
        if (kinds >> kind & 1) {
            return kind;
        }
    }
    return 0;
}

/* Whether a press was the button's. */
static int Button(struct Menu *menu, u8 *poke, int rule)
{
    static const struct Place places[] = {{12, 154}, {12, 154}, {112, 156}, {146, 127}};
    struct Place at = places[rule];
    u16 moves[4] = {0};
    u8 types[4] = {0}, damaging[4] = {0};
    u32 kinds, kind, i, x, y, count;

    if ((menu->busy & 1) || menu->struggle == 1) {
        return 0;
    }
    count = BTL_POKEPARAM_GetMoveCount(poke);
    for (i = 0; i < count && i < 4; i++) {
        moves[i] = BTL_POKEPARAM_GetMoveId(poke, i);
        types[i] = WAZA_TOOL_GetParam(moves[i], BY_TYPE);
        damaging[i] = WAZA_TOOL_GetParam(moves[i], BY_KIND) != 0;
    }
    kinds = bw_gimmick_offer(poke[ID], *(u16 *)(poke + SPECIES), poke[FORM], *(u16 *)(poke + ITEM), moves, types, damaging, 4,
                             BTL_POKEPARAM_IsTransformed(poke)) & NAMED;
    kind = bw_gimmick_ui(poke[ID]);
    if (kind != 0 && !(kinds >> kind & 1)) {
        kind = 0;
        bw_gimmick_ui_set(poke[ID], 0);
    }
    if (kinds == 0) {
        return 0;
    }
    if (button.menu == 0) {
        Place(menu, at);
        button.kind = 0;
    }
    i = (KEY_GetTrg() & KEY_R) != 0 ||
        (TOUCHPANEL_GetPointTrg(&x, &y) && x + 4 - at.x < 32 + 8 && y + 4 - at.y < 32 + 8);
    if (i) {
        kind = Next(kinds, kind);
        bw_gimmick_ui_set(poke[ID], kind);
        BTLV_INPUT_PlayCursorSe(menu);
    }
    x = kind != 0 ? kind : Next(kinds, 0);
    if (button.kind != x || button.on != (kind != 0)) {
        Show(x, kind != 0);
    }
    return i;
}

/* wraps: ov095 BTLV_SCD_WaitMoveTouchStep */
int around_BTLV_SCD_WaitMoveTouchStep(int *state, struct View *view)
{
    if (Button(view->menu, view->poke, view->menu->rule == TRIPLE ? TRIPLE : SINGLE)) {
        return 0;
    }
    return BTLV_SCD_WaitMoveTouchStep(state, view);
}

/* wraps: ov095 BTLV_SCD_WaitRotateTouchStep */
int around_BTLV_SCD_WaitRotateTouchStep(int *state, struct View *view)
{
    u32 slot = view->menu->busy >> 19 & 3;

    if (slot < 3 && Button(view->menu, view->menu->rotation[slot], ROTATION)) {
        return 0;
    }
    return BTLV_SCD_WaitRotateTouchStep(state, view);
}
