/*
 * part: rules
 * A Wonder Card a rule puts in the album (ACT_GIFT), once in a save, as eidos's
 * mod_v7.c. The deliveryman hands its gift over. The card is in kenon.ruleTexts.
 */
#include "rules.h"

#define CARD 0xCC
#define DATE 0xAC
#define ID 0xB0
#define FLAGS 0xB4
#define HANDED_OVER 2

struct Mystery {
    void *spare[4];
};
struct Date {
    u32 year, month, day, week; /* the year from 2000 */
};

extern void *GAME_DATA_GetSaveControl(struct GameData *data);
extern void MYSTERY_DATA_Load(struct Mystery *album, void *save, int from, int heap);
extern void MYSTERY_DATA_Unload(struct Mystery *album);
extern u32 MYSTERY_DATA_GetCardMax(struct Mystery *album);
extern int MYSTERY_DATA_GetCard(struct Mystery *album, u32 slot, void *card);
extern int MYSTERY_DATA_AddCard(struct Mystery *album, const void *card);
extern int MYSTERY_DATA_IsEventFlag(struct Mystery *album, u32 flag);
extern void MYSTERY_DATA_SetEventFlag(struct Mystery *album, u32 flag);
extern void GF_STANDARD_GetCachedDate(struct Date *date);

/* 0 when the album is full. A card the save has or had is not a fault: the
 * rule may run at every load. */
int GiftAdd(u32 at)
{
    struct Mystery album = {{0}};
    struct Date date = {0};
    u16 card[CARD / 2] __attribute__((aligned(4)));
    u16 held[CARD / 2] __attribute__((aligned(4)));
    u32 i, id, year;
    int known, done;

    for (i = 0; i < CARD / 2; i++) {
        card[i] = kenon.ruleTexts[at + i];
    }
    id = card[ID / 2];
    MYSTERY_DATA_Load(&album, GAME_DATA_GetSaveControl(GameNow()), 0, 0);
    known = MYSTERY_DATA_IsEventFlag(&album, id);
    for (i = 0; !known && i < MYSTERY_DATA_GetCardMax(&album); i++) {
        known = MYSTERY_DATA_GetCard(&album, i, held) && held[ID / 2] == id;
    }
    done = known;
    if (!known) {
        GF_STANDARD_GetCachedDate(&date);
        year = 2000 + date.year;
        card[FLAGS / 2] &= ~HANDED_OVER;
        card[DATE / 2] = date.day | date.month << 8;
        card[DATE / 2 + 1] = year;
        done = MYSTERY_DATA_AddCard(&album, card) != 0;
        if (done) {
            MYSTERY_DATA_SetEventFlag(&album, id);
        }
    }
    MYSTERY_DATA_Unload(&album);
    return done;
}
