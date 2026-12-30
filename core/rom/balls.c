/*
 * Poke Balls a project adds or changes (balls.txt, eidos sdk/balls.c). The
 * exporter gives a row for every ball, the game's 25 too, with each number
 * filled in. eidos's own functions for the battle ask the ones below.
 * uses: ov095
 */
#include "kenon.h"

struct PokemonParam;

extern u32 POKE_TOOL_GetPartyValue(struct PokemonParam *mon, u32 field, u32 arg);
extern void POKE_TOOL_SetPartyValue(struct PokemonParam *mon, u32 field, u32 value);
extern u32 FILE_UTIL_GetItemParam(u32 item, u32 field, u32 heap);
extern u32 ZONEDATA_GetPlaceNameId(u32 zone);
extern int GPOWER_ApplyFriendshipBonus(int friendship);

#define POKE_BALL 4
#define ONE 0x1000
#define NO_FILE 0xFFFF

static const struct Ball *OfItem(u32 item)
{
    u32 i;

    for (i = 0; i < kenon.ballCount; i++) {
        if (kenon.balls[i].item == item) {
            return &kenon.balls[i];
        }
    }
    return 0;
}

static const struct Ball *OfId(u32 id)
{
    u32 i;

    for (i = 0; i < kenon.ballCount; i++) {
        if (kenon.balls[i].id == id) {
            return &kenon.balls[i];
        }
    }
    return 0;
}

static int File(u32 file)
{
    return file == NO_FILE ? -1 : (int)file;
}

int bw_ball_catch_base(int item)
{
    const struct Ball *ball = OfItem(item);

    return ball ? ball->base : item;
}

/* which: as in eidos sdk/balls.h */
int bw_ball_catch_value(int item, int which)
{
    const struct Ball *ball = OfItem(item);

    if (ball == 0) {
        return which == 0 ? ONE : 0;
    }
    switch (which) {
    case 0: return ball->ratio;
    case 1: return ball->perTurn;
    case 2: return ball->type[0];
    case 3: return ball->type[1];
    case 4: return ball->level;
    case 5: return ball->turns;
    }
    return 0;
}

int bw_ball_heals(int id)
{
    const struct Ball *ball = OfId(id);

    return ball != 0 && ball->heals;
}

/* -1: the Pokemon's own. */
int bw_ball_catch_friendship(int id)
{
    const struct Ball *ball = OfId(id);

    return ball ? ball->friendship : -1;
}

/* The ball of the game whose files an id shows. */
int bw_ball_shown(int id)
{
    const struct Ball *ball = OfId(id);

    return ball ? ball->shown : id == 0 ? 0 : POKE_BALL;
}

int bw_ball_particle(int id, int key)
{
    const struct Ball *ball = OfId(id);

    if (ball == 0) {
        return -1;
    }
    switch (key) {
    case 0x03: return File(ball->particles[0]);
    case 0x1D: return File(ball->particles[1]);
    case 0x2E: case 0x2F: case 0x30: case 0x31: return File(ball->particles[key - 0x2E + 2]);
    }
    return -1;
}

int bw_ball_sprite(int id, int which)
{
    const struct Ball *ball = OfId(id);

    return ball ? File(ball->sprite[which]) : -1;
}

/* replaces: arm9 ITEM_LookupBallIdPair */
u16 new_ITEM_LookupBallIdPair(int value, int byId)
{
    const struct Ball *ball = byId ? OfId(value) : OfItem(value);

    return ball == 0 ? 0 : byId ? ball->item : ball->id;
}

/* both: arm9 APP_ICON_GetBallThrowCellFileId APP_ICON_GetBallThrowAnimFileId */
int new_BallIcon(int id, int which)
{
    const struct Ball *ball = OfId(id);

    if (ball != 0 && ball->icon[which] != NO_FILE) {
        return ball->icon[which];
    }
    id = bw_ball_shown(id);
    return (id ? id : POKE_BALL) + (which ? 0x6F : 0x56);
}

/* replaces: arm9 NATSUKI_Apply */
void new_NATSUKI_Apply(struct PokemonParam *mon, const signed char *gains, int zone, u16 heap)
{
    u32 place = ZONEDATA_GetPlaceNameId(zone);
    u32 species = POKE_TOOL_GetPartyValue(mon, 0xAB, 0);
    const struct Ball *ball;
    int friendship, gain;
    u32 held;

    if (species == 0 || species == 650) {
        return;
    }
    held = FILE_UTIL_GetItemParam(POKE_TOOL_GetPartyValue(mon, 6, 0), 1, heap);
    friendship = POKE_TOOL_GetPartyValue(mon, 9, 0);
    gain = gains[(friendship >= 100) + (friendship >= 200)];
    if (gain > 0) {
        ball = OfId(POKE_TOOL_GetPartyValue(mon, 0x98, 0));
        gain += ball ? ball->bonus : 0;
        if (place != 0 && place == POKE_TOOL_GetPartyValue(mon, 0x96, 0)) {
            gain++;
        }
        if (held == 0x35) { /* Soothe Bell */
            gain = gain * 150 / 100;
        }
    }
    friendship += GPOWER_ApplyFriendshipBonus(gain);
    POKE_TOOL_SetPartyValue(mon, 9, friendship < 0 ? 0 : friendship > 255 ? 255 : friendship);
}
