/*
 * part: partymoves
 * uses: ov091
 * The party menu's field moves for a mod of API version 8 (move.known, site
 * 2), as eidos's sdk/party_moves.c: each move the Pokemon does not have and
 * the mod answers known for gets a button after the ones it has.
 */
#include "rules.h"

enum { PARTY_MENU = 2, MOVES = 13, MOST_ENTRIES = 8 };
/* The menu's commands: a move slot's is 16 and up, ours are past all others. */
enum { MOVE_SLOTS = 0x36, FIRST_SLOT = 16, SLOTS = 4, FIRST_OURS = 64, LIST_END = 16, FIELD_MOVES = 1 };
enum { MOVE_NAMES = 203, MOVE_NAMES_JAPANESE = 204, JAPANESE = 1, MOVE_COLOR = 0x35E0 };
/* What the list leaves with for the first move (POKELIST_GetFieldMoveMenuIndex). */
enum { FIRST_ANSWER = 11 };

/* Cut, Surf, Waterfall, Strength, Fly, Flash, Teleport, Dig, Sweet Scent,
 * Chatter, Dive, Milk Drink, Soft-Boiled: in the order of the answers. */
static const u16 moves[MOVES] = {15, 57, 127, 70, 19, 148, 100, 91, 230, 448, 291, 208, 135};

struct Text;
struct Entry {
    struct Text *label;
    u16 color;
    int disabled;
};
struct PartyMenu {
    u8 count;
    u16 ids[MOST_ENTRIES];
    struct Entry entries[MOST_ENTRIES];
};
CHECK(party_menu, sizeof(struct PartyMenu) == 0x74);
struct PartyList {
    u16 heap;
    u8 pad[0x36];
    struct PokemonParam *chosen;
};
CHECK(party_list, sizeof(struct PartyList) == 0x3C);

extern const u32 g_pm_language;
extern u32 POKE_TOOL_GetPartyValue(struct PokemonParam *mon, u32 field, u32 more);
extern void *MSGDATA_CreateFromArchive(u32 kind, u32 archive, u32 file, u32 heap);
extern struct Text *MSGDATA_AllocString(void *bank, u32 line);
extern void MSGDATA_Delete(void *bank);
extern void PLIST_MENU_BuildCommandList(struct PartyList *list, struct PartyMenu *menu, int *items);
extern u32 PLIST_MENU_GetSelectedCommand(struct PartyList *list, struct PartyMenu *menu);
extern int POKELIST_GetFieldMoveMenuIndex(struct PokemonParam *mon, int slot);

/* The answer of our move that was chosen last, 0 for none. */
static int answer;

static int Has(struct PokemonParam *mon, u32 move)
{
    u32 i;

    for (i = 0; i < SLOTS; i++) {
        if (POKE_TOOL_GetPartyValue(mon, MOVE_SLOTS + i, 0) == move) {
            return 1;
        }
    }
    return 0;
}

/* wraps: ov091 PLIST_MENU_BuildCommandList */
void around_PLIST_MENU_BuildCommandList(struct PartyList *list, struct PartyMenu *menu, int *items)
{
    struct MonRef ref = {0, MON_PARTY, 0, 0, 0xFF};
    void *names = 0;
    int at = 0, i, k;

    answer = 0;
    PLIST_MENU_BuildCommandList(list, menu, items);
    /* Only the list's plain menu shows field moves. */
    while (items[at] != FIELD_MOVES) {
        if (items[at] == LIST_END || ++at == MOST_ENTRIES) {
            return;
        }
    }
    if (!Wants(EVENT_move_known)) {
        return;
    }
    while (at < menu->count && menu->ids[at] >= FIRST_SLOT && menu->ids[at] < FIRST_SLOT + SLOTS) {
        at++;
    }
    NameInParty(&ref, list->chosen);
    for (i = 0; i < MOVES && menu->count < MOST_ENTRIES; i++) {
        if (Has(list->chosen, moves[i]) || !KnowsMove(list->chosen, ref.slot, moves[i], PARTY_MENU)) {
            continue;
        }
        for (k = menu->count++; k > at; k--) {
            menu->ids[k] = menu->ids[k - 1];
            menu->entries[k] = menu->entries[k - 1];
        }
        if (names == 0) {
            names = MSGDATA_CreateFromArchive(0, 2, g_pm_language == JAPANESE ? MOVE_NAMES_JAPANESE : MOVE_NAMES, list->heap);
        }
        menu->ids[at] = FIRST_OURS + i;
        menu->entries[at].label = MSGDATA_AllocString(names, moves[i]);
        menu->entries[at].color = MOVE_COLOR;
        menu->entries[at++].disabled = 0;
    }
    if (names != 0) {
        MSGDATA_Delete(names);
    }
}

/* One of ours goes on as the first move slot's. */
/* wraps: ov091 PLIST_MENU_GetSelectedCommand */
u32 around_PLIST_MENU_GetSelectedCommand(struct PartyList *list, struct PartyMenu *menu)
{
    u32 id = PLIST_MENU_GetSelectedCommand(list, menu);

    if (id < FIRST_OURS || id >= FIRST_OURS + MOVES) {
        return id;
    }
    answer = FIRST_ANSWER + id - FIRST_OURS;
    return FIRST_SLOT;
}

/* wraps: ov091 POKELIST_GetFieldMoveMenuIndex */
int around_POKELIST_GetFieldMoveMenuIndex(struct PokemonParam *mon, int slot)
{
    return answer != 0 ? answer : POKELIST_GetFieldMoveMenuIndex(mon, slot);
}
