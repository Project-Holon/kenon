/*
 * Battle effects with settings, several on one entry, or made by eidos
 * (move_handlers.txt, ability_handlers.txt, item_handlers.txt), the kinds of
 * move and exact healing. The code is eidos's own: this file and kinds.c,
 * heals.c, terrain.c, guards.c and battlecode.c each hold one of its sdk files, and
 * tools/rom-code.py adds its functions for the battle. The exporter reads the
 * lines and fills in the variables below as eidos has them in memory.
 */
#pragma clang diagnostic ignored "-Weverything"
#define g_count bh_count
#include "battle_handlers.c"

/* place: g_entries bh_count g_conds g_named_line_ok g_named_line_move joined joined_end */
typedef char check_entry[sizeof(Entry) == 44 && sizeof(Part) == 24 && offsetof(Entry, joined) == 20 && offsetof(Part, params) == 12 ? 1 : -1];

/* Room for the joined lists of handlers. */
char *joined, *joined_end;

void *malloc(size_t n)
{
    char *p = joined;

    if (n > (size_t)(joined_end - p)) {
        return 0;
    }
    joined = p + ((n + 3) & ~3u);
    return p;
}

/* More than 31 forms are not here. */
u32 bw_bpp_base_form(const void *p, u32 form) { return form; }
void bw_bpp_base_form_set(const void *p, u32 form) {}
