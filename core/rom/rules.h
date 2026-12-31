/* A mod's rules in the ROM (rules.c). The numbers are core/src/romrules.rs's. */
#ifndef RULES_H
#define RULES_H

#include "events.h"

#define NO_NODE 0xFFFFu

enum {
    OP_NUMBER, /* value */
    OP_EVENT,  /* value: the field's place, more: its size, or FIELD_... */
    OP_STATE,  /* more: STATE_..., left: the subscript, value: it is a Pokemon */
    OP_CELL,   /* value: the name, left: the key */
    OP_SETTING, /* value: the row */
    OP_TABLE,  /* value: the row, left: the key */
    OP_NEG, OP_NOT, /* left */
    OP_ADD, OP_SUB, OP_MUL, OP_DIV, OP_MOD, /* left, value: the right one */
    OP_EQ, OP_NE, OP_LT, OP_LE, OP_GT, OP_GE, OP_AND, OP_OR,
    OP_VALUE /* left: one of a message's, in a row */
};
#define FIELD_SIGNED 0x80
#define FIELD_MON 0x40

enum { ACT_WHEN, ACT_REFUSE, ACT_SET, ACT_ADD, ACT_SUB, ACT_MESSAGE, ACT_RELEASE, ACT_BOX, ACT_WITHDRAW, ACT_GIVE, ACT_BATTLE, ACT_ASK, ACT_GIFT };
/* What `battle` does, in the order of romrules.rs's VERBS. */
enum {
    DO_HEAL, DO_DAMAGE, DO_STAT, DO_STATUS, DO_CURE, DO_TYPES, DO_WEATHER, DO_FLINCH, DO_COUNTER, DO_ITEM, DO_LINE,
    DO_BANNER, DO_FIELD_ADD, DO_FIELD_REMOVE, DO_TERRAIN, DO_TERRAIN_END
};
#define DO_MOST 27 /* the values of field_add: three and 24 battle events */
enum { TO_EVENT, TO_STATE, TO_CELL };

/* A Pokemon as a number: place, side, box and slot, a byte each. */
#define MON(place, side, box, slot) ((place) | (side) << 8 | (box) << 16 | (slot) << 24)

extern void *SaveBlock(u32 block);
extern s32 StoreRead(u32 name, s32 key);
extern int StoreWrite(u32 name, s32 key, s32 value);

/* Whether the mod has something at this event. */
extern int Wants(u32 kind);
/* Runs what it has: 1 when one refused. The rest of the event is filled in. */
extern int Fire(u32 kind, void *event, u32 size);

/* What a rule on battle.code can read, write and do (battlecode.c). The writes
 * and actions say whether they worked. */
struct BattleCode {
    s32 (*read)(u32 state, s32 sub);
    int (*write)(u32 state, s32 sub, s32 value);
    int (*act)(u32 verb, const s32 *values, u32 count);
};

/* The battle that runs, as far as the rules have seen it. */
struct Battle {
    void *main; /* 0 until something happened in it */
    void *side;
    void *flow; /* the part of it that works the turns out, 0 before the first */
    const u32 *steps; /* what the turn has the screen do, as far as it is worked out: how long it is */
    u16 trainers[2];
    u8 on, wild;
    u8 fixed; /* it waited there or was a gift, as eidos's catch.attempt says */
    const struct BattleCode *code; /* while battle.code runs */
};
extern struct Battle battle;
#define IN_BATTLE(now) (battle.main = (now)->main, battle.flow = (now), battle.side = (now)->side, battle.steps = (now)->commands)
struct BtlPokeParam;
struct PokemonParam;
/* Name a Pokemon in an event: one of the battle, and one of the player's party. */
extern void NameInBattle(struct MonRef *ref, struct BtlPokeParam *poke);
extern void NameInParty(struct MonRef *ref, struct PokemonParam *mon);
/* move.known: whether it knows the move, or the mod says so (choices.c). */
extern int KnowsMove(struct PokemonParam *mon, u32 slot, u32 move, u32 site);
/* An item for Terastallization and the like (gimmicks.c), and what it does to
 * the number of a Pokemon that keeps them. */
#define GIMMICKS 0x72
extern int bw_gimmick_item(u32 item);
extern u32 bw_gimmick_item_apply(u32 item, u32 gimmicks);
/* A script command's reader. */
struct ScrcmdWork;
struct ScriptVm {
    u8 spare00[0x14];
    const u8 *at;
};
extern u16 *SCRIPT_WORK_ReadWorkPointer(struct ScriptVm *vm, struct ScrcmdWork *work);
extern u32 SCRIPT_WORK_ReadWorkValue(struct ScriptVm *vm, struct ScrcmdWork *work);
extern u8 encounterRolled;
extern struct GameData *GameNow(void);

/* Texts (message.c). A window's has room for MESSAGE with its end. */
#define MESSAGE 257
struct GfFont;
extern void MessageAdd(u32 text, const s32 *values);
/* One with a yes/no choice after it: its ticket. The answer comes as confirm.done. */
extern u32 MessageAsk(u32 text, const s32 *values, u32 tag);
/* Whether the first that waits is one, and whether the last taken was. */
extern int MessageAsks(void);
extern int MessageAsked(void);
extern void MessageAnswer(int yes);
/* Whether one does, for a screen that is this far with the turn's steps. */
extern int MessageWaits(u32 step);
#define ANY_STEP 0xFFFFFFFFu
extern void MessageTake(struct GfFont *font, u32 width, u16 *out);
extern void MessageBattleStarts(void);

/* Pokemon that go somewhere (moves.c), by ACT_RELEASE, ACT_BOX or ACT_WITHDRAW. */
extern int MoveAdd(u32 kind, u32 personality, u32 box, u32 slot);
extern void MovesNow(void);

/* A Wonder Card for the album (gift.c). */
extern int GiftAdd(u32 at);

/* What an item heals, by the game's codes for a part of the most. */
extern u32 HealedHp(u32 most, u32 amount);

/* A place in the field as a tile. */
#define CELL(at) ((short)((s32)(at) / 65536))

extern s32 StateRead(u32 state, s32 sub, int mon);
/* The personality of a party's or a battle's own Pokemon, 0 for another. */
extern u32 StatePersonality(s32 sub, int mon);
extern int StateWrite(u32 state, s32 sub, int mon, s32 value);

#endif
