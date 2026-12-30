/*
 * Functions of the game an exported ROM needs in another form, compiled for
 * the DS by tools/rom-code.py and put in by core/src/romblock.rs.
 *
 * "replaces: <region> <name>" above a function new_<name>: the game's
 * function starts with a jump to it. "call: <region> <name> <callee> <n>":
 * the n-th call of <callee> in <name> goes to the function below instead.
 */
#include "kenon.h"

extern u16 *gBtlCalcWork; /* its first member is the work table */
extern int BTL_CALC_ContainsU16(const u16 *list, u32 count, u32 value);
extern u32 BTL_CALC_Random(u32 limit);

/*
 * replaces: ov093 BTL_CALC_PickRandomMoveExcluding
 * The game's loop ends at a number its instructions cannot give exactly for
 * every count. A move past the last one must never come out.
 */
u16 new_BTL_CALC_PickRandomMoveExcluding(const u16 *excluded, int excludedCount)
{
    u16 *list = gBtlCalcWork;
    u32 count = 0, move;

    for (move = 1; move <= kenon.lastMove; move++) {
        if (!BTL_CALC_ContainsU16(excluded, excludedCount, move)) {
            list[count++] = move;
        }
    }
    return list[(u16)BTL_CALC_Random(count)];
}

/*
 * replaces: arm9 PM_VOICE_GetCryIndex
 * A new Pokemon's number is not a cry in the sound archive.
 */
void new_PM_VOICE_GetCryIndex(u32 species, u32 form, u32 *cry)
{
    const struct Cry *row = kenon.cries;
    u32 i;

    *cry = species == 492 && form == 1 ? 650 : species;
    for (i = 0; i < kenon.cryCount; i++, row++) {
        if (row->species == species && (row->form == form || row->form == ANY_FORM)) {
            *cry = row->wave;
            if (row->form == form) {
                return;
            }
        }
    }
}

struct WazaRequest {
    u16 move;
    int attacker, defender;
    u8 turns, repeats;
    int sequence;
};

struct Scu {
    u8 head[0xE0];
    void *before;
    int (*run)(int *state, struct Scu *scu);
    struct Scu *self;
    int state;
    struct WazaRequest move;
};
CHECK(scu, __builtin_offsetof(struct Scu, move) == 0xF0 && __builtin_offsetof(struct Scu, move.sequence) == 0x100);

extern int BTLV_SCU_ProcWazaEffect(int *state, struct Scu *scu);

/*
 * The game takes a battle effect's number for a move's below 0x231, and its
 * last move is 559. A move with a script of its own past that goes in as
 * OWN_SCRIPT, and ownScript says which.
 */
#define OWN_SCRIPT 560

static u16 ownScript;
u32 shownMove;

/*
 * replaces: ov093 BTLV_SCU_StartWazaEffect
 * The one place a move's number becomes a battle effect.
 */
void new_BTLV_SCU_StartWazaEffect(struct Scu *scu, int attacker, int defender, u32 move, u32 sequence, int turns, u8 repeats)
{
    u32 script = move < kenon.animCount ? kenon.anims[move] : move;

    shownMove = move;
    if (script >= OWN_SCRIPT) {
        ownScript = script;
        script = OWN_SCRIPT;
    }
    scu->move.move = script;
    scu->move.attacker = attacker;
    scu->move.defender = defender;
    scu->move.turns = turns;
    scu->move.repeats = repeats;
    scu->move.sequence = sequence;
    scu->before = 0;
    scu->run = BTLV_SCU_ProcWazaEffect;
    scu->self = scu;
    scu->state = 0;
}

extern void *ARC_TOOL_LoadMember(int archive, int member, u16 heap);

/* call: ov094 BTLV_EFFVM_StartScript ARC_TOOL_LoadMember 1 */
void *new_LoadMoveScript(int archive, int member, u16 heap)
{
    return ARC_TOOL_LoadMember(archive, member == OWN_SCRIPT ? ownScript : member, heap);
}
