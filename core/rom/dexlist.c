/*
 * The Pokedex's list and search with the species a project adds. Taken from
 * eidos (stubs/ov/patch_ov209_zukan_list.c, patch_ov212_zukan_search_engine.c),
 * with one difference: the lists are not made while the game runs. The
 * exporter puts them in the search's archive (core/src/romdex.rs):
 *
 *   10       every species in National order, u16
 *   11       those with a Unova number, in its order, u16
 *   12..17   a search's six orders, u32: the species, and the form << 16
 *
 * uses: ov067
 */
#include "kenon.h"

#define SEARCH_ARCHIVE 98
#define NATIONAL 10
#define SORTED 12

struct Dex;
struct List;
struct Text;
struct Personal;

extern void *GFL_HEAP_Alloc(u32 heap, u32 size, int clear, const char *site, u16 line);
extern u32 GFL_HEAP_Free(void *block);
extern void *ARC_TOOL_CreateHandle(u32 archive, u32 heap);
extern void ARC_TOOL_DeleteHandle(void *handle);
extern void *ARC_UTIL_LoadHandleMemberWithSize(void *handle, int file, int unpack, u32 heap, u32 *size);
extern void *ARC_UTIL_LoadMemberWithSize(u32 archive, u32 file, int unpack, u32 heap, u32 *size);
extern u32 ZUKAN_SAVE_IsCaught(struct Dex *dex, u16 species);
extern u32 ZUKAN_SAVE_IsSeen(struct Dex *dex, u16 species);
extern u16 ZUKAN_SAVE_GetLastViewedSpecies(struct Dex *dex);
extern void ZUKAN_SAVE_GetViewGenderAndForm(struct Dex *dex, u16 species, u32 *gender, u32 *shiny, u32 *form, u16 heap);
extern struct Personal *POKE_PERSONAL_Create(u16 species, u16 form, u16 heap);
extern u32 POKE_PERSONAL_GetParam(struct Personal *personal, int what);
extern void POKE_PERSONAL_Delete(struct Personal *personal);
extern struct Text *MSGDATA_AllocString(void *bank, u32 line);
extern struct Text *STRBUF_Clone(struct Text *text, u32 heap);
extern void STRBUF_Delete(struct Text *text);
extern void *gSpeciesNameBank;

/* overlay 67 */
extern struct List *FRAME_LIST_Create(const void *params, u32 heap);
extern void FRAME_LIST_Delete(struct List *list);
extern void FRAME_LIST_AddItem(struct List *list, u32 map, u32 value);
extern void FRAME_LIST_CopyMapToBuffer(struct List *list, void *source, u32 file, u32 member, u32 slot);
extern void FRAME_LIST_LoadPalettes(struct List *list, void *source, u32 first, u32 from, u32 count);
extern u32 FRAME_LIST_GetItemValue(struct List *list, int index);

/* overlays 209 and 212 */
struct ListScreen;
extern void ZUKAN_LIST_PrintListRow(struct ListScreen *p, u8 *to, struct Text *text, u32 species);
extern void ZUKAN_LIST_ShowSpeciesActor(struct ListScreen *p, u16 species, int pos, int mode);
extern u8 ZUKAN_SEARCH_ENGINE_FinalTest(const u8 *shapes, const u16 *chain, u32 species, u32 form);
extern void ZUKAN_SEARCH_ENGINE_LoadTables(void *archive, u32 heap, u16 *n1, u16 **t1, u16 *n2, u8 **t2, u16 *n3,
                                           u8 **t3, u16 *n4, u16 **t4);

#define LIST_HEAP 107

struct ListParams {
    u8 look[20];
    u16 items, maps;
    u8 cursor, rows;
    u16 scroll;
    u32 callbacks[2];
    void *work;
};
CHECK(list_params, sizeof(struct ListParams) == 0x28);

struct ListArgs {
    void *data;
    struct Dex *dex;
    u16 unknown, count;
    u16 *species;
};

struct ListScreen {
    struct ListArgs *args;
    u8 a[0x38];
    void *messages; /* 0x3C */
    u8 b[0xC];
    /* The game's array of 649 names. Its first place holds a longer one. */
    struct Text **names; /* 0x4C */
    u8 c[0xC2C - 0x50];
    struct List *list; /* 0xC2C */
    u32 phase;
    int rows; /* 0xC34 */
};
CHECK(list_names, __builtin_offsetof(struct ListScreen, names) == 0x4C);
CHECK(list_rows, __builtin_offsetof(struct ListScreen, rows) == 0xC34);

extern const struct ListParams gZukanListFrameListParams;

/* replaces: ov209 ZUKAN_LIST_CreateFrameList */
void new_ZUKAN_LIST_CreateFrameList(struct ListScreen *p)
{
    struct ListArgs *args = p->args;
    struct ListParams params = gZukanListFrameListParams;
    void *archive = ARC_TOOL_CreateHandle(159, LIST_HEAP | 0x8000);
    u32 last = ZUKAN_SAVE_GetLastViewedSpecies(args->dex), count = args->count, i;

    params.items = count > 649 ? count : 649;
    params.work = p;
    for (i = 0; i < count; i++) {
        if (args->species[i] != last) {
            continue;
        }
        if (count > 7 && i > count - 7) {
            params.cursor = i - (count - 7);
            params.scroll = count - 7;
        } else if (i < 7) {
            params.cursor = i;
        } else {
            params.scroll = i;
        }
        break;
    }
    p->list = FRAME_LIST_Create(&params, LIST_HEAP);
    p->rows = count < 7 ? count : 7;
    for (i = 0; i < 3; i++) {
        FRAME_LIST_CopyMapToBuffer(p->list, archive, 66 + i, 0, i);
    }
    FRAME_LIST_LoadPalettes(p->list, archive, 48, 2, 3);
    ARC_TOOL_DeleteHandle(archive);
    p->names = GFL_HEAP_Alloc(LIST_HEAP, (count + 1) * sizeof(*p->names), 1, "kenon", 0);
    for (i = 0; i < count; i++) {
        u16 species = args->species[i];
        u32 kind = ZUKAN_SAVE_IsCaught(args->dex, species) ? 0 : ZUKAN_SAVE_IsSeen(args->dex, species) ? 1 : 2;

        if (kind < 2) {
            struct Text *name = MSGDATA_AllocString(gSpeciesNameBank, species);
            p->names[i] = STRBUF_Clone(name, LIST_HEAP);
            STRBUF_Delete(name);
        } else {
            p->names[i] = MSGDATA_AllocString(p->messages, 7);
        }
        FRAME_LIST_AddItem(p->list, kind, (2 - kind) << 28 | species);
    }
}

/* replaces: ov209 ZUKAN_LIST_DeleteFrameList */
void new_ZUKAN_LIST_DeleteFrameList(struct ListScreen *p)
{
    u32 i;

    FRAME_LIST_Delete(p->list);
    if (p->names) {
        for (i = 0; p->names[i]; i++) {
            STRBUF_Delete(p->names[i]);
        }
        GFL_HEAP_Free(p->names);
        p->names = 0;
    }
}

/* replaces: ov209 ZUKAN_LIST_FrameListMoveCallback */
void new_ZUKAN_LIST_FrameListMoveCallback(struct ListScreen *p, int index, u8 *to, u16 pos, int mode)
{
    u32 value = FRAME_LIST_GetItemValue(p->list, index);
    u32 species = value & 0x0FFFFFFF;

    ZUKAN_LIST_PrintListRow(p, to, p->names[index], species);
    if (value >> 28) {
        ZUKAN_LIST_ShowSpeciesActor(p, species, pos, mode);
    }
}

struct Query {
    u8 mode, rule, letter, type1, type2, color, shape;
};

struct Search {
    struct Dex *dex;
    struct Query *query;
    u16 state;
    void *archive;
    u16 index, count;
    u32 *ids;
    u8 *reject;
    u16 numberCount;
    u16 *numbers;
    u16 letterCount;
    u8 *letters;
    u16 shapeCount;
    u8 *shapes;
    u16 chainCount;
    u16 *chain;
    struct Personal *personal;
    u16 found;
    u16 *result;
};
CHECK(search, sizeof(struct Search) == 0x48);

#define ANY 0xFF
#define NOT_IN_UNOVA 999

/* replaces: ov212 ZUKAN_SEARCH_ENGINE_LoadSpeciesIds */
u32 new_ZUKAN_SEARCH_ENGINE_LoadSpeciesIds(u32 mode, u16 heap, u16 **out)
{
    u32 size;

    *out = ARC_UTIL_LoadMemberWithSize(SEARCH_ARCHIVE, NATIONAL + (mode != 0), 0, heap, &size);
    return size / 2;
}

static int types_fit(const struct Query *q, u32 type1, u32 type2)
{
    if (q->type1 != ANY && q->type2 != ANY) {
        return (type1 == q->type1 && type2 == q->type2) || (type1 == q->type2 && type2 == q->type1);
    }
    return (q->type1 == ANY || type1 == q->type1 || type2 == q->type1)
        && (q->type2 == ANY || type1 == q->type2 || type2 == q->type2);
}

static int fits(struct Search *p, u32 id, u16 heap)
{
    const struct Query *q = p->query;
    u32 species = id & 0xFFFF, form = id >> 16, gender, shiny, shown = 0;

    if (!ZUKAN_SAVE_IsSeen(p->dex, species)) {
        return 0;
    }
    ZUKAN_SAVE_GetViewGenderAndForm(p->dex, species, &gender, &shiny, &shown, heap);
    if (q->rule < 2) {
        /* a list of species alone: the form the Pokedex shows */
        form = shown;
    }
    if (form != shown) {
        return 0;
    }
    if (((q->rule >= 2 && q->rule <= 5) || q->type1 != ANY || q->type2 != ANY)
        && !ZUKAN_SAVE_IsCaught(p->dex, species)) {
        return 0;
    }
    if ((q->mode == 1 && p->numbers[species] == NOT_IN_UNOVA)
        || (q->letter != ANY && q->letter != p->letters[species])) {
        return 0;
    }
    if (p->personal) {
        POKE_PERSONAL_Delete(p->personal);
    }
    p->personal = POKE_PERSONAL_Create(species, form, heap);
    return types_fit(q, POKE_PERSONAL_GetParam(p->personal, 6), POKE_PERSONAL_GetParam(p->personal, 7))
        && (q->color == ANY || (u8)POKE_PERSONAL_GetParam(p->personal, 33) == q->color)
        && (q->shape == ANY || ZUKAN_SEARCH_ENGINE_FinalTest(p->shapes, p->chain, species, form) == q->shape);
}

/* replaces: ov212 ZUKAN_SEARCH_ENGINE_Filter */
int new_ZUKAN_SEARCH_ENGINE_Filter(struct Search *p, u16 heap, u16 *count, u16 **out)
{
    u32 i, n, size;

    switch (p->state) {
    case 0:
        p->archive = ARC_TOOL_CreateHandle(SEARCH_ARCHIVE, heap);
        break;
    case 1:
        p->ids = ARC_UTIL_LoadHandleMemberWithSize(p->archive, SORTED + p->query->rule, 0, heap, &size);
        p->count = size / 4;
        p->reject = GFL_HEAP_Alloc(heap, p->count, 1, "kenon", 0);
        break;
    case 2:
        ZUKAN_SEARCH_ENGINE_LoadTables(p->archive, heap, &p->numberCount, &p->numbers, &p->letterCount, &p->letters,
                                       &p->shapeCount, &p->shapes, &p->chainCount, &p->chain);
        break;
    case 3:
        /* seven a frame, as the game does */
        for (i = 0; i < 7 && p->index < p->count; i++, p->index++) {
            p->reject[p->index] = !fits(p, p->ids[p->index], heap);
        }
        if (p->index < p->count) {
            return 0;
        }
        break;
    case 4:
        if (p->personal) {
            POKE_PERSONAL_Delete(p->personal);
        }
        for (i = n = 0; i < p->count; i++) {
            n += !p->reject[i];
        }
        p->found = n;
        p->result = n ? GFL_HEAP_Alloc(heap, n * 2, 0, "kenon", 0) : 0;
        for (i = n = 0; i < p->count; i++) {
            if (!p->reject[i]) {
                p->result[n++] = p->ids[i];
            }
        }
        GFL_HEAP_Free(p->ids);
        GFL_HEAP_Free(p->reject);
        GFL_HEAP_Free(p->numbers);
        GFL_HEAP_Free(p->letters);
        GFL_HEAP_Free(p->shapes);
        GFL_HEAP_Free(p->chain);
        ARC_TOOL_DeleteHandle(p->archive);
        break;
    default:
        *count = p->found;
        *out = p->result;
        return 1;
    }
    p->state++;
    return 0;
}
